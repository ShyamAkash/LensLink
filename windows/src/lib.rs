#![cfg(windows)]
#![allow(non_snake_case)]
use std::{
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Media::{KernelStreaming::*, MediaFoundation::*},
        System::Com::{StructuredStorage::PROPVARIANT, *},
    },
};
mod attributes;
#[allow(dead_code)]
mod bridge;
mod directshow;
use bridge::*;

const CLASS: GUID = GUID::from_u128(0x9444f632_0a5d_46c5_b901_c06d469a1e21);
const PERIOD: i64 = 10_000_000 / 30;

fn store() -> Result<IMFAttributes> {
    let mut value = None;
    unsafe {
        MFCreateAttributes(&mut value, 8)?;
    }
    value.ok_or(E_UNEXPECTED.into())
}

#[implement(IClassFactory)]
struct Factory {
    directshow: bool,
}
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> Result<()> {
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        if out.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        if self.directshow {
            return unsafe { directshow::create().query(iid, out).ok() };
        }
        let activation: IMFActivate = Activation {
            attrs: store()?,
            source: Mutex::new(None),
        }
        .into();
        unsafe { activation.query(iid, out).ok() }
    }
    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    class: *const GUID,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if class.is_null() || iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    *out = std::ptr::null_mut();
    if *class != CLASS && *class != directshow::CLASS {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = Factory {
        directshow: *class == directshow::CLASS,
    }
    .into();
    factory.query(iid, out)
}
#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

#[implement(IMFActivate)]
struct Activation {
    attrs: IMFAttributes,
    source: Mutex<Option<IMFMediaSource>>,
}
impl IMFActivate_Impl for Activation_Impl {
    fn ActivateObject(&self, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if out.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        let mut source = self.source.lock().unwrap();
        if source.is_none() {
            *source = Some(make_source(&self.attrs)?)
        }
        unsafe { source.as_ref().unwrap().query(iid, out).ok() }
    }
    fn ShutdownObject(&self) -> Result<()> {
        let source = self.source.lock().unwrap().take();
        if let Some(source) = source {
            unsafe { source.Shutdown()? }
        }
        Ok(())
    }
    fn DetachObject(&self) -> Result<()> {
        self.source.lock().unwrap().take();
        Ok(())
    }
}

struct Link {
    parent: Mutex<Option<IMFMediaSource>>,
    active: AtomicBool,
    events: IMFMediaEventQueue,
}
#[implement(IMFMediaSourceEx, IMFGetService, IKsControl, IMFSampleAllocatorControl)]
struct Source {
    events: IMFMediaEventQueue,
    attrs: IMFAttributes,
    descriptor: IMFStreamDescriptor,
    stream: IMFMediaStream2,
    link: Arc<Link>,
    shutdown: AtomicBool,
    announced: AtomicBool,
}
#[implement(IMFMediaStream2)]
struct Stream {
    events: IMFMediaEventQueue,
    link: Arc<Link>,
    descriptor: IMFStreamDescriptor,
    output: Mutex<Output>,
}
struct Output {
    channel: Option<Channel>,
    next: Instant,
    last: i64,
}

fn make_source(initial: &IMFAttributes) -> Result<IMFMediaSource> {
    unsafe {
        let attrs = store()?;
        initial.CopyAllItems(&attrs)?;
        attrs.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )?;
        let format = MFCreateMediaType()?;
        format.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        format.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        format.SetUINT64(&MF_MT_FRAME_SIZE, ((WIDTH as u64) << 32) | HEIGHT as u64)?;
        format.SetUINT64(&MF_MT_FRAME_RATE, (30 << 32) | 1)?;
        format.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1)?;
        format.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        format.SetUINT32(&MF_MT_DEFAULT_STRIDE, WIDTH as u32)?;
        format.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
        format.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        format.SetUINT32(&MF_MT_SAMPLE_SIZE, SIZE as u32)?;
        let descriptor = MFCreateStreamDescriptor(0, &[Some(format.clone())])?;
        descriptor
            .GetMediaTypeHandler()?
            .SetCurrentMediaType(&format)?;
        descriptor.SetGUID(&MF_DEVICESTREAM_STREAM_CATEGORY, &PINNAME_VIDEO_CAPTURE)?;
        descriptor.SetUINT32(&MF_DEVICESTREAM_STREAM_ID, 0)?;
        descriptor.SetUINT32(
            &MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES,
            MFFrameSourceTypes_Color.0 as u32,
        )?;
        descriptor.SetUINT32(&MF_DEVICESTREAM_FRAMESERVER_SHARED, 1)?;
        let link = Arc::new(Link {
            parent: Mutex::new(None),
            active: AtomicBool::new(false),
            events: MFCreateEventQueue()?,
        });
        let stream: IMFMediaStream2 = Stream {
            descriptor: descriptor.clone(),
            link: link.clone(),
            events: link.events.clone(),
            output: Mutex::new(Output {
                channel: Channel::consumer().ok(),
                next: Instant::now(),
                last: 0,
            }),
        }
        .into();
        let source: IMFMediaSourceEx = Source {
            events: MFCreateEventQueue()?,
            attrs,
            descriptor,
            stream,
            link: link.clone(),
            shutdown: AtomicBool::new(false),
            announced: AtomicBool::new(false),
        }
        .into();
        let source: IMFMediaSource = source.cast()?;
        *link.parent.lock().unwrap() = Some(source.clone());
        Ok(source)
    }
}

macro_rules! event_generator {
    ($ty:ty) => {
        impl IMFMediaEventGenerator_Impl for $ty {
            fn GetEvent(
                &self,
                flags: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS,
            ) -> Result<IMFMediaEvent> {
                unsafe { self.events.GetEvent(flags.0 as u32) }
            }
            fn BeginGetEvent(
                &self,
                callback: Ref<IMFAsyncCallback>,
                state: Ref<IUnknown>,
            ) -> Result<()> {
                unsafe { self.events.BeginGetEvent(callback.ok()?, state.as_ref()) }
            }
            fn EndGetEvent(&self, result: Ref<IMFAsyncResult>) -> Result<IMFMediaEvent> {
                unsafe { self.events.EndGetEvent(result.ok()?) }
            }
            fn QueueEvent(
                &self,
                kind: u32,
                id: *const GUID,
                status: HRESULT,
                value: *const PROPVARIANT,
            ) -> Result<()> {
                unsafe { self.events.QueueEventParamVar(kind, id, status, value) }
            }
        }
    };
}
event_generator!(Source_Impl);
event_generator!(Stream_Impl);

fn timed(queue: &IMFMediaEventQueue, kind: MF_EVENT_TYPE) -> Result<()> {
    unsafe {
        let time = PROPVARIANT::from(MFGetSystemTime());
        queue.QueueEventParamVar(kind.0 as u32, &GUID::zeroed(), S_OK, &time)
    }
}
impl IMFMediaSource_Impl for Source_Impl {
    fn GetCharacteristics(&self) -> Result<u32> {
        Ok(MFMEDIASOURCE_IS_LIVE.0 as u32)
    }
    fn CreatePresentationDescriptor(&self) -> Result<IMFPresentationDescriptor> {
        if self.shutdown.load(Ordering::Acquire) {
            return Err(MF_E_SHUTDOWN.into());
        }
        unsafe {
            let pd = MFCreatePresentationDescriptor(Some(&[Some(self.descriptor.clone())]))?;
            pd.SelectStream(0)?;
            Ok(pd)
        }
    }
    fn Start(
        &self,
        pd: Ref<IMFPresentationDescriptor>,
        time: *const GUID,
        _: *const PROPVARIANT,
    ) -> Result<()> {
        if self.shutdown.load(Ordering::Acquire) {
            return Err(MF_E_SHUTDOWN.into());
        }
        unsafe {
            let mut selected = BOOL::default();
            let mut requested = None;
            pd.ok()?
                .GetStreamDescriptorByIndex(0, &mut selected, &mut requested)?;
            if !selected.as_bool() || requested.ok_or(E_INVALIDARG)?.GetStreamIdentifier()? != 0 {
                return Err(MF_E_INVALIDSTREAMNUMBER.into());
            }
            if !time.is_null() && *time != GUID::zeroed() {
                return Err(MF_E_UNSUPPORTED_TIME_FORMAT.into());
            }
            let kind = if self.announced.swap(true, Ordering::AcqRel) {
                MEUpdatedStream
            } else {
                MENewStream
            };
            self.link.active.store(true, Ordering::Release);
            self.events
                .QueueEventParamUnk(kind.0 as u32, &GUID::zeroed(), S_OK, &self.stream)?;
            timed(&self.link.events, MEStreamStarted)?;
            timed(&self.events, MESourceStarted)
        }
    }
    fn Stop(&self) -> Result<()> {
        self.link.active.store(false, Ordering::Release);
        timed(&self.link.events, MEStreamStopped)?;
        timed(&self.events, MESourceStopped)
    }
    fn Pause(&self) -> Result<()> {
        Err(MF_E_INVALID_STATE_TRANSITION.into())
    }
    fn Shutdown(&self) -> Result<()> {
        if !self.shutdown.swap(true, Ordering::AcqRel) {
            self.link.active.store(false, Ordering::Release);
            self.link.parent.lock().unwrap().take();
            unsafe {
                let _ = self.link.events.Shutdown();
                self.events.Shutdown()?;
            }
        }
        Ok(())
    }
}
impl IMFMediaSourceEx_Impl for Source_Impl {
    fn GetSourceAttributes(&self) -> Result<IMFAttributes> {
        Ok(self.attrs.clone())
    }
    fn GetStreamAttributes(&self, id: u32) -> Result<IMFAttributes> {
        if id != 0 {
            return Err(MF_E_INVALIDSTREAMNUMBER.into());
        }
        self.descriptor.cast()
    }
    fn SetD3DManager(&self, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }
}
impl IMFGetService_Impl for Source_Impl {
    fn GetService(&self, _: *const GUID, _: *const GUID, _: *mut *mut c_void) -> Result<()> {
        Err(MF_E_UNSUPPORTED_SERVICE.into())
    }
}
impl IMFSampleAllocatorControl_Impl for Source_Impl {
    fn SetDefaultAllocator(&self, _: u32, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }
    fn GetAllocatorUsage(
        &self,
        id: u32,
        input: *mut u32,
        usage: *mut MFSampleAllocatorUsage,
    ) -> Result<()> {
        if id != 0 {
            return Err(MF_E_INVALIDSTREAMNUMBER.into());
        }
        if usage.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            if !input.is_null() {
                *input = 0
            }
            *usage = MFSampleAllocatorUsage_UsesCustomAllocator;
        }
        Ok(())
    }
}
impl IKsControl_Impl for Source_Impl {
    fn KsProperty(
        &self,
        _: *const KSIDENTIFIER,
        _: u32,
        _: *mut c_void,
        _: u32,
        _: *mut u32,
    ) -> Result<()> {
        Err(ERROR_SET_NOT_FOUND.to_hresult().into())
    }
    fn KsMethod(
        &self,
        _: *const KSIDENTIFIER,
        _: u32,
        _: *mut c_void,
        _: u32,
        _: *mut u32,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn KsEvent(
        &self,
        _: *const KSIDENTIFIER,
        _: u32,
        _: *mut c_void,
        _: u32,
        _: *mut u32,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}
impl IMFMediaStream2_Impl for Stream_Impl {
    fn SetStreamState(&self, state: MF_STREAM_STATE) -> Result<()> {
        self.GetMediaSource()?;
        match state {
            MF_STREAM_STATE_RUNNING => self.link.active.store(true, Ordering::Release),
            MF_STREAM_STATE_STOPPED => self.link.active.store(false, Ordering::Release),
            _ => return Err(MF_E_INVALID_STATE_TRANSITION.into()),
        }
        Ok(())
    }
    fn GetStreamState(&self) -> Result<MF_STREAM_STATE> {
        self.GetMediaSource()?;
        Ok(if self.link.active.load(Ordering::Acquire) {
            MF_STREAM_STATE_RUNNING
        } else {
            MF_STREAM_STATE_STOPPED
        })
    }
}
impl IMFMediaStream_Impl for Stream_Impl {
    fn GetMediaSource(&self) -> Result<IMFMediaSource> {
        self.link
            .parent
            .lock()
            .unwrap()
            .clone()
            .ok_or(MF_E_SHUTDOWN.into())
    }
    fn GetStreamDescriptor(&self) -> Result<IMFStreamDescriptor> {
        Ok(self.descriptor.clone())
    }
    fn RequestSample(&self, token: Ref<IUnknown>) -> Result<()> {
        let mut output = self.output.lock().unwrap();
        if !self.link.active.load(Ordering::Acquire) {
            return Err(MF_E_INVALIDREQUEST.into());
        }
        std::thread::sleep(output.next.saturating_duration_since(Instant::now()));
        output.next = std::cmp::max(
            Instant::now(),
            output.next + Duration::from_nanos(33_333_333),
        );
        if !self.link.active.load(Ordering::Acquire) {
            return Err(MF_E_INVALIDREQUEST.into());
        }
        unsafe {
            let sample = MFCreateSample()?;
            let buffer = MFCreateMemoryBuffer(SIZE as u32)?;
            let mut raw = std::ptr::null_mut();
            buffer.Lock(&mut raw, None, None)?;
            let frame = std::slice::from_raw_parts_mut(raw, SIZE);
            if output.channel.is_none() {
                output.channel = Channel::consumer().ok()
            }
            let ready = output
                .channel
                .as_ref()
                .is_some_and(|channel| channel.read(frame));
            if !ready {
                frame[..WIDTH * HEIGHT].fill(16);
                frame[WIDTH * HEIGHT..].fill(128);
            }
            buffer.Unlock()?;
            buffer.SetCurrentLength(SIZE as u32)?;
            sample.AddBuffer(&buffer)?;
            let now = MFGetSystemTime().max(output.last + 1);
            output.last = now;
            sample.SetSampleTime(now)?;
            sample.SetSampleDuration(PERIOD)?;
            if let Some(t) = token.as_ref() {
                sample.SetUnknown(&MFSampleExtension_Token, t)?
            }
            self.events
                .QueueEventParamUnk(MEMediaSample.0 as u32, &GUID::zeroed(), S_OK, &sample)
        }
    }
}
