use std::fs::File;
use std::io::Write;
use windows::Win32::Media::DirectShow::*;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Media::{KernelStreaming::*, MediaFoundation::*},
        System::Com::*,
    },
};

const CLASS: GUID = GUID::from_u128(0x9444f632_0a5d_46c5_b901_c06d469a1e21);

// Supply concrete category and callback arguments during registration. Some
// camera stacks fail with E_POINTER when optional parameters are omitted.
const CATEGORIES: [GUID; 3] = [
    KSCATEGORY_VIDEO_CAMERA,
    KSCATEGORY_VIDEO,
    KSCATEGORY_CAPTURE,
];

#[implement(IMFAsyncCallback)]
struct CameraEvents;

impl IMFAsyncCallback_Impl for CameraEvents_Impl {
    fn GetParameters(&self, _: *mut u32, _: *mut u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Invoke(&self, event: Ref<IMFAsyncResult>) -> Result<()> {
        unsafe { event.ok()?.GetStatus() }
    }
}

fn directshow(remove: bool) -> Result<()> {
    const FILTER: GUID = GUID::from_u128(0x4235be95_15ca_43bc_9316_1a956da56f7e);
    unsafe {
        let mapper: IFilterMapper2 =
            CoCreateInstance(&CLSID_FilterMapper2, None, CLSCTX_INPROC_SERVER)?;
        if remove {
            return mapper.UnregisterFilter(&CLSID_VideoInputDeviceCategory, None, &FILTER);
        }
        let filter: IBaseFilter = CoCreateInstance(&FILTER, None, CLSCTX_INPROC_SERVER)?;
        filter.FindPin(w!("Capture"))?;
        let media = REGPINTYPES {
            clsMajorType: &MEDIATYPE_Video,
            clsMinorType: &MEDIASUBTYPE_NV12,
        };
        let pin = REGFILTERPINS2 {
            dwFlags: REG_PINFLAG_B_OUTPUT.0 as u32,
            cInstances: 1,
            nMediaTypes: 1,
            lpMediaType: &media,
            clsPinCategory: &PIN_CATEGORY_CAPTURE,
            ..Default::default()
        };
        let info = REGFILTER2 {
            dwVersion: 2,
            dwMerit: MERIT_DO_NOT_USE.0 as u32,
            Anonymous: REGFILTER2_0 {
                Anonymous2: REGFILTER2_0_1 {
                    cPins2: 1,
                    rgPins2: &pin,
                },
            },
        };
        mapper.RegisterFilter(
            &FILTER,
            w!("LensLink"),
            None,
            &CLSID_VideoInputDeviceCategory,
            None,
            &info,
        )
    }
}
struct Report {
    file: Option<File>,
    stage: &'static str,
}

impl Report {
    fn record(&mut self, line: &str) {
        if let Some(file) = &mut self.file {
            let _ = writeln!(file, "{line}");
        }
    }
    fn begin(&mut self, name: &'static str) {
        self.stage = name;
        self.record(name);
    }

    fn check_source(&mut self) -> Result<()> {
        // Exercise the same 64-bit COM server that the Windows Frame Server loads.
        unsafe {
            self.begin("Load the registered camera DLL");
            let activation: IMFActivate = CoCreateInstance(&CLASS, None, CLSCTX_INPROC_SERVER)?;
            self.begin("Activate the LensLink media source");
            let source: IMFMediaSourceEx = activation.ActivateObject()?;
            self.begin("Read the camera stream descriptor");
            let descriptor = source.CreatePresentationDescriptor();
            let _ = source.Shutdown();
            let _ = activation.DetachObject();
            descriptor.map(|_| ())
        }
    }

    fn configure(&mut self, action: &str) -> Result<()> {
        unsafe {
            if action == "--check-source" {
                return self.check_source();
            }
            if action == "--install" {
                self.begin("Check Windows virtual camera support");
                if !MFIsVirtualCameraTypeSupported(MFVirtualCameraType_SoftwareCameraSource)?
                    .as_bool()
                {
                    return Err(ERROR_NOT_SUPPORTED.to_hresult().into());
                }
                self.check_source()?;
            }
            self.begin("Create the Windows virtual camera object");
            let camera = MFCreateVirtualCamera(
                MFVirtualCameraType_SoftwareCameraSource,
                MFVirtualCameraLifetime_System,
                MFVirtualCameraAccess_AllUsers,
                w!("LensLink"),
                w!("{9444F632-0A5D-46C5-B901-C06D469A1E21}"),
                Some(&CATEGORIES),
            )?;
            if action == "--remove" {
                self.begin("Remove the Windows virtual camera");
                camera.Remove()
            } else {
                self.begin("Register the camera with Windows Frame Server");
                let events: IMFAsyncCallback = CameraEvents.into();
                camera.Start(&events)
            }
        }
    }

    fn execute(&mut self, action: &str) -> Result<()> {
        unsafe {
            self.begin("Initialize Windows COM");
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            if action == "--install-dshow" || action == "--remove-dshow" {
                self.begin("Configure the LensLink DirectShow camera");
                let result = directshow(action == "--remove-dshow");
                CoUninitialize();
                return result;
            }
            self.begin("Start Windows Media Foundation");
            let result = MFStartup(MF_VERSION, MFSTARTUP_FULL).and_then(|_| {
                let result = self.configure(action);
                let _ = MFShutdown();
                result
            });
            CoUninitialize();
            result
        }
    }
}

pub fn run(action: &str) -> std::result::Result<(), String> {
    let path = std::env::current_exe()
        .ok()
        .map(|path| path.with_file_name("LensLink-Setup.log"));
    let mut report = Report {
        file: path.as_ref().and_then(|path| {
            File::options()
                .write(true)
                .create(true)
                .append(action == "--install-dshow")
                .truncate(action != "--install-dshow")
                .open(path)
                .ok()
        }),
        stage: "",
    };
    report.record(action);
    match report.execute(action) {
        Ok(()) => {
            report.record("Completed");
            Ok(())
        }
        Err(error) => {
            let code = error.code();
            let hint = match code {
                E_ACCESSDENIED if report.stage == "Load the registered camera DLL" =>
                    "Windows denied access to lenscamera.dll. Check file access or application control policy.",
                E_ACCESSDENIED => "Windows denied access. Check Settings > Privacy & security > Camera, including desktop app access. Run setup with administrator approval.",
                REGDB_E_CLASSNOTREG => "Windows could not find the registered 64-bit camera DLL. Run LensLink Setup again.",
                _ if code == ERROR_NOT_SUPPORTED.to_hresult() => "This Windows installation does not support Media Foundation virtual cameras.",
                _ if code == ERROR_SERVICE_DISABLED.to_hresult() => "A required Windows service is disabled. Check Windows Camera Frame Server in Services.",
                _ if code == ERROR_MOD_NOT_FOUND.to_hresult() => "Windows could not load the camera DLL or a dependency. Check the Windows Media Feature Pack if you have Windows N.",
                _ => "Include this step and code when reporting the problem.",
            };
            let mut text = format!(
                "{} failed\n0x{:08X}  {}\n\n{hint}",
                report.stage,
                code.0 as u32,
                error.message()
            );
            report.record(&text);
            if let Some(path) = path.filter(|_| report.file.is_some()) {
                text.push_str(&format!("\n\nSetup log\n{}", path.display()));
            }
            Err(text)
        }
    }
}
