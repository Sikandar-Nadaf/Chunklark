//! Windows tray shell for the installed dashboard. The development server
//! remains a console application without the desktop feature.
use super::{
    host, listen,
    manager::{Manager, Shared},
};
use anyhow::{Result, ensure};
use std::{ptr::null_mut, sync::OnceLock, time::Duration};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

static STATE: OnceLock<Shared> = OnceLock::new();
const TRAY: u32 = WM_APP + 1;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn alert(s: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(s).as_ptr(),
            w!("Chunklark"),
            MB_ICONINFORMATION,
        );
    }
}
fn open() {
    let url = wide(&format!("http://{}/", host()));
    unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            url.as_ptr(),
            null_mut(),
            null_mut(),
            SW_SHOWNORMAL,
        );
    }
}
unsafe extern "system" fn events(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // This callback and the window's message loop run on the same thread.
    unsafe {
        match msg {
            TRAY if lp as u32 == WM_LBUTTONUP => open(),
            TRAY if lp as u32 == WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                AppendMenuW(menu, MF_STRING, 1, w!("Open Chunklark"));
                AppendMenuW(menu, MF_STRING, 2, w!("Quit"));
                let mut point = POINT::default();
                GetCursorPos(&mut point);
                SetForegroundWindow(hwnd);
                let choice = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    point.x,
                    point.y,
                    0,
                    hwnd,
                    null_mut(),
                );
                DestroyMenu(menu);
                match choice {
                    1 => open(),
                    2 => {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                    _ => (),
                }
            }
            WM_CLOSE => {
                if STATE
                    .get()
                    .is_some_and(|s| s.lock().is_ok_and(|m| m.busy()))
                {
                    alert("Pause active downloads before quitting Chunklark.");
                } else {
                    DestroyWindow(hwnd);
                }
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    }
}

pub fn run() -> Result<()> {
    let background = std::env::args().any(|arg| arg == "--background");
    let server = match tiny_http::Server::http(host()) {
        Ok(server) => server,
        Err(error) => {
            let health = reqwest::blocking::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(2))
                .build()?
                .get(format!("http://{}/health", host()))
                .send()
                .and_then(|r| r.text());
            ensure!(
                health.is_ok_and(|s| s == "downloader-v1"),
                "Cannot start Chunklark on {}: {error}",
                host()
            );
            if !background {
                open();
            }
            return Ok(());
        }
    };
    let state = Manager::load()?;
    let _ = STATE.set(state.clone());
    std::thread::spawn(move || listen(server, state));
    let icon = std::env::current_exe()?.with_file_name("chunklark.ico");
    let icon = wide(&icon.to_string_lossy());
    // Keep the hidden window and its notification icon alive until WM_QUIT.
    unsafe {
        let class = WNDCLASSW {
            hInstance: GetModuleHandleW(null_mut()),
            lpszClassName: w!("ChunklarkTray"),
            lpfnWndProc: Some(events),
            ..Default::default()
        };
        ensure!(
            RegisterClassW(&class) != 0,
            "Could not register tray window"
        );
        let hwnd = CreateWindowExW(
            0,
            class.lpszClassName,
            w!("Chunklark"),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            class.hInstance,
            null_mut(),
        );
        ensure!(!hwnd.is_null(), "Could not create tray window");
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY,
            hIcon: LoadImageW(
                null_mut(),
                icon.as_ptr(),
                IMAGE_ICON,
                0,
                0,
                LR_LOADFROMFILE | LR_DEFAULTSIZE,
            ),
            ..Default::default()
        };
        if data.hIcon.is_null() {
            data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        let tip = wide(concat!("Chunklark v", env!("CARGO_PKG_VERSION")));
        data.szTip[..tip.len()].copy_from_slice(&tip);
        ensure!(
            Shell_NotifyIconW(NIM_ADD, &data) != 0,
            "Could not add Chunklark to the notification area"
        );
        let restart = RegisterWindowMessageW(w!("TaskbarCreated"));
        if !background {
            open();
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == restart {
                Shell_NotifyIconW(NIM_ADD, &data);
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Shell_NotifyIconW(NIM_DELETE, &data);
    }
    Ok(())
}
