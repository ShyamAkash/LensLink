//! One fixed-format capture pin for desktop clients using DirectShow.
use super::bridge::{Channel, HEIGHT, SIZE as BYTES, WIDTH};
use super::PERIOD;
use std::{
    ffi::c_void,
    mem::{size_of, ManuallyDrop},
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering::*},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::BITMAPINFOHEADER,
        Media::{
            DirectShow::*,
            IReferenceClock,
            KernelStreaming::{IKsPropertySet, IKsPropertySet_Impl},
            MediaFoundation::{
                AMPROPSETID_Pin, CLSID_MemoryAllocator, FORMAT_VideoInfo, MEDIATYPE_Video,
                AM_MEDIA_TYPE, MEDIASUBTYPE_NV12, PIN_CATEGORY_CAPTURE, VIDEOINFOHEADER,
            },
        },
        System::Com::*,
    },
};

pub const CLASS: GUID = GUID::from_u128(0x4235be95_15ca_43bc_9316_1a956da56f7e);
const BITRATE: u32 = BYTES as u32 * 8 * 30;

fn task_alloc<T>(value: T) -> Result<*mut T> {
    unsafe {
        let dest = CoTaskMemAlloc(size_of::<T>()).cast::<T>();
        if dest.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        dest.write(value);
        Ok(dest)
    }
}
fn format() -> Result<AM_MEDIA_TYPE> {
    let header = VIDEOINFOHEADER {
        dwBitRate: BITRATE,
        AvgTimePerFrame: PERIOD,
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: WIDTH as i32,
            biHeight: HEIGHT as i32,
            biPlanes: 1,
            biBitCount: 12,
            biCompression: u32::from_le_bytes(*b"NV12"),
            biSizeImage: BYTES as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    Ok(AM_MEDIA_TYPE {
        majortype: MEDIATYPE_Video,
        subtype: MEDIASUBTYPE_NV12,
        bFixedSizeSamples: true.into(),
        lSampleSize: BYTES as u32,
        formattype: FORMAT_VideoInfo,
        cbFormat: size_of::<VIDEOINFOHEADER>() as u32,
        pbFormat: task_alloc(header)?.cast(),
        ..Default::default()
    })
}
fn owned_format() -> Result<*mut AM_MEDIA_TYPE> {
    let mt = format()?;
    let buffer = mt.pbFormat;
    task_alloc(mt).inspect_err(|_| unsafe { CoTaskMemFree(Some(buffer.cast())) })
}
fn accepts(raw: *const AM_MEDIA_TYPE) -> bool {
    let Some(mt) = (unsafe { raw.as_ref() }) else {
        return true;
    };
    if (mt.majortype != GUID::zeroed() && mt.majortype != MEDIATYPE_Video)
        || (mt.subtype != GUID::zeroed() && mt.subtype != MEDIASUBTYPE_NV12)
    {
        return false;
    }
    if mt.formattype == GUID::zeroed() {
        return true;
    }
    if mt.formattype != FORMAT_VideoInfo
        || mt.pbFormat.is_null()
        || mt.cbFormat < size_of::<VIDEOINFOHEADER>() as u32
    {
        return false;
    }
    let h = unsafe { ptr::read_unaligned(mt.pbFormat.cast::<VIDEOINFOHEADER>()) }.bmiHeader;
    h.biWidth == WIDTH as i32 && h.biHeight == HEIGHT as i32
}

// DirectShow input pins and allocators negotiate streaming on a worker thread.
#[derive(Clone)]
struct Delivery {
    input: IMemInputPin,
    allocator: IMemAllocator,
}
unsafe impl Send for Delivery {}
impl Delivery {
    fn stream(self, running: Arc<AtomicBool>) {
        unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return;
            }
            let channel = Channel::local();
            let start = Instant::now();
            while running.load(Acquire) {
                let tick = (start.elapsed().as_nanos() / 100) as i64;
                if self.deliver(channel.as_ref().ok(), tick).is_err() {
                    break;
                }
                thread::sleep(
                    Duration::from_nanos((tick + PERIOD) as u64 * 100)
                        .saturating_sub(start.elapsed()),
                );
            }
            drop(self);
            CoUninitialize();
        }
    }
    unsafe fn deliver(&self, channel: Option<&Channel>, tick: i64) -> Result<()> {
        let mut sample = None;
        self.allocator.GetBuffer(&mut sample, None, None, 0)?;
        let sample = sample.ok_or(E_POINTER)?;
        if sample.GetSize() < BYTES as i32 {
            return Err(E_OUTOFMEMORY.into());
        }
        let raw = sample.GetPointer()?;
        if raw.is_null() {
            return Err(E_POINTER.into());
        }
        let frame = std::slice::from_raw_parts_mut(raw, BYTES);
        if !channel.is_some_and(|c| c.read(frame)) {
            frame[..WIDTH * HEIGHT].fill(16);
            frame[WIDTH * HEIGHT..].fill(128);
        }
        sample.SetActualDataLength(BYTES as i32)?;
        sample.SetSyncPoint(true)?;
        sample.SetTime(Some(&tick), Some(&(tick + PERIOD)))?;
        self.input.Receive(&sample)
    }
}
struct Connection {
    peer: IPin,
    delivery: Delivery,
    running: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Connection {
    fn stop(&mut self) {
        if let Some(handle) = self.worker.take() {
            self.running.store(false, Release);
            unsafe {
                let _ = self.peer.BeginFlush();
                let _ = self.delivery.allocator.Decommit();
                let _ = handle.join();
                let _ = self.peer.EndFlush();
            }
        }
    }
}
impl Drop for Connection {
    fn drop(&mut self) {
        self.stop()
    }
}
#[implement(IBaseFilter, IPin, IAMStreamConfig, IKsPropertySet)]
pub struct Camera {
    connection: Mutex<Option<Connection>>,
    state: Mutex<FILTER_STATE>,
    clock: Mutex<Option<IReferenceClock>>,
    graph: Mutex<usize>,
}
pub fn create() -> IBaseFilter {
    Camera {
        connection: Mutex::new(None),
        state: Mutex::new(State_Stopped),
        clock: Mutex::new(None),
        graph: Mutex::new(0),
    }
    .into()
}
impl IPersist_Impl for Camera_Impl {
    fn GetClassID(&self) -> Result<GUID> {
        Ok(CLASS)
    }
}
impl IMediaFilter_Impl for Camera_Impl {
    fn Stop(&self) -> Result<()> {
        *self.state.lock().unwrap() = State_Stopped;
        if let Some(c) = self.connection.lock().unwrap().as_mut() {
            c.stop()
        }
        Ok(())
    }
    fn Pause(&self) -> Result<()> {
        self.Stop()?;
        *self.state.lock().unwrap() = State_Paused;
        Ok(())
    }
    fn Run(&self, _: i64) -> Result<()> {
        if let Some(c) = self.connection.lock().unwrap().as_mut() {
            if c.worker.is_none() {
                unsafe { c.delivery.allocator.Commit()? }
                let delivery = c.delivery.clone();
                let active = c.running.clone();
                active.store(true, Release);
                c.worker = Some(
                    thread::Builder::new()
                        .spawn(move || delivery.stream(active))
                        .map_err(|_| E_FAIL)?,
                );
            }
        }
        *self.state.lock().unwrap() = State_Running;
        Ok(())
    }
    fn GetState(&self, _: u32) -> Result<FILTER_STATE> {
        Ok(*self.state.lock().unwrap())
    }
    fn SetSyncSource(&self, c: Ref<IReferenceClock>) -> Result<()> {
        *self.clock.lock().unwrap() = c.cloned();
        Ok(())
    }
    fn GetSyncSource(&self) -> Result<IReferenceClock> {
        self.clock.lock().unwrap().clone().ok_or(E_FAIL.into())
    }
}
fn name(s: &str) -> [u16; 128] {
    let mut dest = [0; 128];
    for (cell, c) in dest.iter_mut().zip(s.encode_utf16()) {
        *cell = c;
    }
    dest
}
impl IBaseFilter_Impl for Camera_Impl {
    fn EnumPins(&self) -> Result<IEnumPins> {
        Ok(Pins {
            pin: self.to_interface(),
            done: AtomicBool::new(false),
        }
        .into())
    }
    fn FindPin(&self, id: &PCWSTR) -> Result<IPin> {
        if id.is_null() || unsafe { id.to_string() }.unwrap_or_default() != "Capture" {
            return Err(VFW_E_NOT_FOUND.into());
        }
        Ok(self.to_interface())
    }
    fn QueryFilterInfo(&self, p: *mut FILTER_INFO) -> Result<()> {
        if p.is_null() {
            return Err(E_POINTER.into());
        }
        // JoinFilterGraph provides a weak reference, released when the graph detaches.
        let graph = self.graph.lock().unwrap();
        unsafe {
            let raw = *graph as *mut c_void;
            let owned = IFilterGraph::from_raw_borrowed(&raw).cloned();
            p.write(FILTER_INFO {
                achName: name("LensLink"),
                pGraph: ManuallyDrop::new(owned),
            });
        }
        Ok(())
    }
    fn JoinFilterGraph(&self, graph: Ref<IFilterGraph>, _: &PCWSTR) -> Result<()> {
        *self.graph.lock().unwrap() = graph.as_ref().map_or(0, |g| g.as_raw() as usize);
        Ok(())
    }
    fn QueryVendorInfo(&self) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }
}
impl IPin_Impl for Camera_Impl {
    fn Connect(&self, other: Ref<IPin>, mt: *const AM_MEDIA_TYPE) -> Result<()> {
        if !accepts(mt) {
            return Err(VFW_E_TYPE_NOT_ACCEPTED.into());
        }
        if self.connection.lock().unwrap().is_some() {
            return Err(VFW_E_ALREADY_CONNECTED.into());
        }
        let peer = other.ok()?;
        let input: IMemInputPin = peer.cast()?;
        unsafe {
            let media = format()?;
            let output: IPin = self.to_interface();
            let accepted = peer.ReceiveConnection(&output, &media);
            CoTaskMemFree(Some(media.pbFormat.cast()));
            accepted?;
            let allocator = (|| -> Result<IMemAllocator> {
                let alloc: IMemAllocator = input.GetAllocator().or_else(|_| {
                    CoCreateInstance(&CLSID_MemoryAllocator, None, CLSCTX_INPROC_SERVER)
                })?;
                let props = alloc.SetProperties(&ALLOCATOR_PROPERTIES {
                    cBuffers: 3,
                    cbBuffer: BYTES as i32,
                    cbAlign: 1,
                    cbPrefix: 0,
                })?;
                if props.cbBuffer < BYTES as i32 {
                    return Err(E_OUTOFMEMORY.into());
                }
                input.NotifyAllocator(&alloc, false)?;
                Ok(alloc)
            })()
            .inspect_err(|_| {
                let _ = peer.Disconnect();
            })?;
            *self.connection.lock().unwrap() = Some(Connection {
                peer: peer.clone(),
                delivery: Delivery { input, allocator },
                running: Arc::new(AtomicBool::new(false)),
                worker: None,
            });
        }
        Ok(())
    }
    fn ReceiveConnection(&self, _: Ref<IPin>, _: *const AM_MEDIA_TYPE) -> Result<()> {
        Err(E_UNEXPECTED.into())
    }
    fn Disconnect(&self) -> Result<()> {
        let old = self.connection.lock().unwrap().take();
        drop(old);
        Ok(())
    }
    fn ConnectedTo(&self) -> Result<IPin> {
        self.connection
            .lock()
            .unwrap()
            .as_ref()
            .map(|c| c.peer.clone())
            .ok_or(VFW_E_NOT_CONNECTED.into())
    }
    fn ConnectionMediaType(&self, mt: *mut AM_MEDIA_TYPE) -> Result<()> {
        if mt.is_null() {
            return Err(E_POINTER.into());
        }
        self.ConnectedTo()?;
        unsafe { mt.write(format()?) }
        Ok(())
    }
    fn QueryPinInfo(&self, p: *mut PIN_INFO) -> Result<()> {
        if p.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            p.write(PIN_INFO {
                pFilter: ManuallyDrop::new(Some(self.to_interface())),
                dir: PINDIR_OUTPUT,
                achName: name("Capture"),
            })
        }
        Ok(())
    }
    fn QueryDirection(&self) -> Result<PIN_DIRECTION> {
        Ok(PINDIR_OUTPUT)
    }
    fn QueryId(&self) -> Result<PWSTR> {
        Ok(PWSTR(task_alloc(name("Capture"))?.cast()))
    }
    fn QueryAccept(&self, mt: *const AM_MEDIA_TYPE) -> HRESULT {
        if accepts(mt) {
            S_OK
        } else {
            S_FALSE
        }
    }
    fn EnumMediaTypes(&self) -> Result<IEnumMediaTypes> {
        Ok(Types {
            done: AtomicBool::new(false),
        }
        .into())
    }
    fn QueryInternalConnections(&self, _: OutRef<IPin>, _: *mut u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn EndOfStream(&self) -> Result<()> {
        Err(E_UNEXPECTED.into())
    }
    fn BeginFlush(&self) -> Result<()> {
        Ok(())
    }
    fn EndFlush(&self) -> Result<()> {
        Ok(())
    }
    fn NewSegment(&self, _: i64, _: i64, _: f64) -> Result<()> {
        Ok(())
    }
}
impl IAMStreamConfig_Impl for Camera_Impl {
    fn SetFormat(&self, mt: *const AM_MEDIA_TYPE) -> Result<()> {
        if accepts(mt) {
            Ok(())
        } else {
            Err(VFW_E_TYPE_NOT_ACCEPTED.into())
        }
    }
    fn GetFormat(&self) -> Result<*mut AM_MEDIA_TYPE> {
        owned_format()
    }
    fn GetNumberOfCapabilities(&self, count: *mut i32, size: *mut i32) -> Result<()> {
        if count.is_null() || size.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            *count = 1;
            *size = size_of::<VIDEO_STREAM_CONFIG_CAPS>() as i32
        }
        Ok(())
    }
    fn GetStreamCaps(&self, index: i32, mt: *mut *mut AM_MEDIA_TYPE, caps: *mut u8) -> Result<()> {
        if index != 0 {
            return Err(E_INVALIDARG.into());
        }
        if mt.is_null() || caps.is_null() {
            return Err(E_POINTER.into());
        }
        let size = SIZE {
            cx: WIDTH as i32,
            cy: HEIGHT as i32,
        };
        unsafe {
            *mt = owned_format()?;
            caps.cast::<VIDEO_STREAM_CONFIG_CAPS>()
                .write_unaligned(VIDEO_STREAM_CONFIG_CAPS {
                    guid: FORMAT_VideoInfo,
                    InputSize: size,
                    MinCroppingSize: size,
                    MaxCroppingSize: size,
                    MinOutputSize: size,
                    MaxOutputSize: size,
                    MinFrameInterval: PERIOD,
                    MaxFrameInterval: PERIOD,
                    MinBitsPerSecond: BITRATE as i32,
                    MaxBitsPerSecond: BITRATE as i32,
                    ..Default::default()
                });
        }
        Ok(())
    }
}
impl IKsPropertySet_Impl for Camera_Impl {
    fn QuerySupported(&self, key: *const GUID, id: u32) -> Result<u32> {
        if unsafe { key.as_ref() } == Some(&AMPROPSETID_Pin) && id == 0 {
            Ok(1)
        } else {
            Err(E_NOTIMPL.into())
        }
    }
    fn Get(
        &self,
        key: *const GUID,
        id: u32,
        _: *const c_void,
        _: u32,
        data: *mut c_void,
        len: u32,
        returned: *mut u32,
    ) -> Result<()> {
        self.QuerySupported(key, id)?;
        unsafe {
            if !returned.is_null() {
                *returned = 16
            }
            if !data.is_null() {
                if len < 16 {
                    return Err(E_INVALIDARG.into());
                }
                data.cast::<GUID>().write_unaligned(PIN_CATEGORY_CAPTURE);
            }
        }
        Ok(())
    }
    fn Set(
        &self,
        _: *const GUID,
        _: u32,
        _: *const c_void,
        _: u32,
        _: *const c_void,
        _: u32,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IEnumPins)]
struct Pins {
    pin: IPin,
    done: AtomicBool,
}
#[implement(IEnumMediaTypes)]
struct Types {
    done: AtomicBool,
}

fn one<T>(
    count: u32,
    out: *mut T,
    fetched: *mut u32,
    done: &AtomicBool,
    make: impl FnOnce() -> Result<T>,
) -> HRESULT {
    if out.is_null() || (fetched.is_null() && count > 1) {
        return E_POINTER;
    }
    if !fetched.is_null() {
        unsafe { *fetched = 0 }
    }
    if count == 0 {
        return S_OK;
    }
    if done.swap(true, AcqRel) {
        return S_FALSE;
    }
    match make() {
        Ok(item) => unsafe {
            out.write(item);
            if !fetched.is_null() {
                *fetched = 1
            }
        },
        Err(e) => return e.code(),
    }
    if count == 1 {
        S_OK
    } else {
        S_FALSE
    }
}
impl IEnumPins_Impl for Pins_Impl {
    fn Next(&self, n: u32, p: *mut Option<IPin>, f: *mut u32) -> HRESULT {
        one(n, p, f, &self.done, || Ok(Some(self.pin.clone())))
    }
    fn Skip(&self, n: u32) -> Result<()> {
        if n > 0 {
            self.done.store(true, Release)
        }
        Ok(())
    }
    fn Reset(&self) -> Result<()> {
        self.done.store(false, Release);
        Ok(())
    }
    fn Clone(&self) -> Result<IEnumPins> {
        Ok(Pins {
            pin: self.pin.clone(),
            done: AtomicBool::new(self.done.load(Acquire)),
        }
        .into())
    }
}
impl IEnumMediaTypes_Impl for Types_Impl {
    fn Next(&self, n: u32, p: *mut *mut AM_MEDIA_TYPE, f: *mut u32) -> HRESULT {
        one(n, p, f, &self.done, owned_format)
    }
    fn Skip(&self, n: u32) -> Result<()> {
        if n > 0 {
            self.done.store(true, Release)
        }
        Ok(())
    }
    fn Reset(&self) -> Result<()> {
        self.done.store(false, Release);
        Ok(())
    }
    fn Clone(&self) -> Result<IEnumMediaTypes> {
        Ok(Types {
            done: AtomicBool::new(self.done.load(Acquire)),
        }
        .into())
    }
}
