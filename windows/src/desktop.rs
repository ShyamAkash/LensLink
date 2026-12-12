use super::{bridge::*, video};
use std::{
    net::Ipv4Addr,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    thread,
    time::Duration,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Media::MediaFoundation::*,
        System::{Com::*, LibraryLoader::*},
        UI::WindowsAndMessaging::*,
    },
};

static SESSION: AtomicUsize = AtomicUsize::new(0);
static STATUS: Mutex<String> = Mutex::new(String::new());
const PHONE: i32 = 101;
const CONNECT: i32 = 102;
const CONTROL: i32 = 103;
const INFO: i32 = 104;
const TEST: i32 = 105;

fn register(remove: bool) -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let result = (|| {
            let camera = MFCreateVirtualCamera(
                MFVirtualCameraType_SoftwareCameraSource,
                MFVirtualCameraLifetime_System,
                MFVirtualCameraAccess_AllUsers,
                w!("LensLink"),
                w!("{9444F632-0A5D-46C5-B901-C06D469A1E21}"),
                None,
            )?;
            if remove {
                camera.Remove()
            } else {
                camera.Start(None)
            }
        })();
        let _ = MFShutdown();
        CoUninitialize();
        result
    }
}

fn status(id: usize, text: &str) {
    let mut current = STATUS.lock().unwrap();
    if SESSION.load(Ordering::Acquire) == id && *current != text {
        *current = text.to_owned();
    }
}

fn receive(ip: Option<Ipv4Addr>, id: usize) {
    let mut frame = vec![128; SIZE];
    let mut channel = None;
    let mut stream = None;
    let mut bar = 0;
    while SESSION.load(Ordering::Acquire) == id {
        if let Some(ip) = ip {
            if stream.is_none() {
                status(id, "Connecting to phone...");
                match video::connect(ip) {
                    Ok(reader) => stream = Some(reader),
                    Err(_) => {
                        status(
                            id,
                            "Cannot reach phone. Check Wi-Fi and the address. Retrying...",
                        );
                        thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                }
            }
            if video::receive(stream.as_mut().unwrap(), &mut frame).is_err() {
                status(id, "Stream interrupted. Reconnecting...");
                stream = None;
                thread::sleep(Duration::from_millis(700));
                continue;
            }
        } else {
            for row in frame[..WIDTH * HEIGHT].chunks_exact_mut(WIDTH) {
                row.fill(42);
                row[bar..bar + 40].fill(225);
            }
            bar = (bar + 8) % (WIDTH - 40);
            thread::sleep(Duration::from_millis(33));
        }
        if SESSION.load(Ordering::Acquire) != id {
            break;
        }
        if channel.is_none() {
            channel = Channel::producer().ok()
        }
        if let Some(shared) = &channel {
            shared.publish(&frame);
            status(
                id,
                if ip.is_some() {
                    "Streaming to LensLink  •  1280 × 720"
                } else {
                    "Test pattern running. Look for a moving white bar."
                },
            );
        } else {
            status(id, "Ready. Select LensLink in your camera app.");
        }
    }
}

unsafe fn label(window: HWND, id: i32, text: &str) {
    if let Ok(child) = GetDlgItem(Some(window), id) {
        let _ = SetWindowTextW(child, &HSTRING::from(text));
    }
}
unsafe fn command(window: HWND, button: i32) -> Result<()> {
    let session = SESSION.load(Ordering::Acquire);
    if session % 2 == 1 && button != CONTROL {
        SESSION.fetch_add(1, Ordering::AcqRel);
        STATUS.lock().unwrap().clear();
        label(window, CONNECT, "Connect");
        label(window, TEST, "Test camera");
        label(window, INFO, "Stopped");
        return Ok(());
    }
    let mut input = [0; 128];
    let n = GetWindowTextW(GetDlgItem(Some(window), PHONE)?, &mut input);
    let ip = video::address(&String::from_utf16_lossy(&input[..n as usize]));
    if button != TEST && ip.is_err() {
        label(window, INFO, "Enter the Wi-Fi address shown on your phone.");
        return Ok(());
    }
    if button == CONTROL {
        let url = format!("http://{}:8080/", ip.unwrap());
        if std::process::Command::new("explorer.exe")
            .arg(url)
            .spawn()
            .is_err()
        {
            label(window, INFO, "Open the phone address in your browser.");
        }
        return Ok(());
    }
    let id = SESSION.fetch_add(1, Ordering::AcqRel) + 1;
    label(window, CONNECT, "Stop");
    label(window, TEST, "Stop");
    let host = if button == TEST { None } else { ip.ok() };
    thread::spawn(move || receive(host, id));
    Ok(())
}
unsafe extern "system" fn callback(window: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = (wp.0 & 65535) as i32;
            if matches!(id, CONNECT | CONTROL | TEST) {
                let _ = command(window, id);
            }
        }
        WM_TIMER => {
            let text = STATUS.lock().unwrap().clone();
            if !text.is_empty() {
                label(window, INFO, &text);
            }
        }
        WM_DESTROY => {
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(window, msg, wp, lp),
    }
    LRESULT(0)
}
unsafe fn show() -> Result<()> {
    let instance: HINSTANCE = GetModuleHandleW(None)?.into();
    let class = w!("LensLinkDesktop");
    let wc = WNDCLASSW {
        hInstance: instance,
        lpszClassName: class,
        lpfnWndProc: Some(callback),
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        hbrBackground: GetSysColorBrush(COLOR_WINDOW),
        ..Default::default()
    };
    if RegisterClassW(&wc) == 0 {
        return Err(Error::from_win32());
    }
    let window = CreateWindowExW(
        WINDOW_EX_STYLE::default(),
        class,
        w!("LensLink"),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        466,
        272,
        None,
        None,
        Some(instance),
        None,
    )?;
    let control = |kind: PCWSTR,
                   text: PCWSTR,
                   id: i32,
                   x,
                   y,
                   width,
                   height,
                   style: WINDOW_STYLE|
     -> Result<()> {
        let child = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            kind,
            text,
            WS_VISIBLE | WS_CHILD | style,
            x,
            y,
            width,
            height,
            Some(window),
            Some(HMENU(id as usize as _)),
            Some(instance),
            None,
        )?;
        SendMessageW(
            child,
            WM_SETFONT,
            Some(WPARAM(GetStockObject(DEFAULT_GUI_FONT).0 as usize)),
            Some(LPARAM(1)),
        );
        Ok(())
    };
    control(
        w!("STATIC"),
        w!("Phone address on Wi-Fi"),
        110,
        22,
        20,
        402,
        22,
        WINDOW_STYLE(0),
    )?;
    control(
        w!("EDIT"),
        w!(""),
        PHONE,
        22,
        45,
        275,
        30,
        WS_BORDER | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
    )?;
    control(
        w!("BUTTON"),
        w!("Connect"),
        CONNECT,
        306,
        44,
        118,
        32,
        WS_TABSTOP,
    )?;
    control(
        w!("BUTTON"),
        w!("Preview and camera controls"),
        CONTROL,
        22,
        91,
        241,
        36,
        WS_TABSTOP,
    )?;
    control(
        w!("BUTTON"),
        w!("Test camera"),
        TEST,
        274,
        91,
        150,
        36,
        WS_TABSTOP,
    )?;
    control(
        w!("STATIC"),
        w!("Start the camera on your phone, then enter its address."),
        INFO,
        22,
        151,
        404,
        52,
        WINDOW_STYLE(0),
    )?;
    SetTimer(Some(window), 1, 300, None);
    let _ = ShowWindow(window, SW_SHOW);
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
        if !IsDialogMessageW(window, &msg).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

pub fn run() {
    let result = match std::env::args().nth(1).as_deref() {
        Some("--install") => register(false),
        Some("--remove") => register(true),
        _ => unsafe { show() },
    };
    if let Err(error) = result {
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(format!("LensLink could not start.\n{error}")),
                w!("LensLink"),
                MB_ICONERROR,
            );
        }
        std::process::exit(1);
    }
}
