use motionly_core::{CaptureSourceInfo, CaptureSourceKind};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, TRUE};
use windows::core::BOOL;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, WS_EX_TOOLWINDOW,
};
use windows::core::PWSTR;

const MONITORINFOF_PRIMARY: u32 = 1;

pub fn enumerate_capture_sources() -> Vec<CaptureSourceInfo> {
    let mut all = enumerate_monitors();
    all.extend(enumerate_windows());
    all
}

pub fn enumerate_monitors() -> Vec<CaptureSourceInfo> {
    let mut monitors: Vec<CaptureSourceInfo> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(monitor_enum_proc),
            LPARAM(&mut monitors as *mut Vec<CaptureSourceInfo> as isize),
        );
    }
    monitors
}

unsafe extern "system" fn monitor_enum_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = unsafe { &mut *(lparam.0 as *mut Vec<CaptureSourceInfo>) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;

    if unsafe { GetMonitorInfoW(hmonitor, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) }
        .as_bool()
    {
        let r = info.monitorInfo.rcMonitor;
        let w = (r.right - r.left).max(0) as u32;
        let h = (r.bottom - r.top).max(0) as u32;
        let is_primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;
        let idx = list.len() + 1;
        let dev_len = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let dev_name = OsString::from_wide(&info.szDevice[..dev_len])
            .to_string_lossy()
            .into_owned();

        let label = if is_primary {
            format!("Display {idx} (Primary)")
        } else {
            format!("Display {idx}")
        };
        let detail = format!("{w}×{h} • {dev_name}");

        list.push(CaptureSourceInfo {
            id: format!("monitor:{}:{dev_name}", hmonitor.0 as isize),
            display_name: label,
            detail,
            kind: CaptureSourceKind::Monitor {
                id: dev_name,
                hmonitor: hmonitor.0 as isize,
                left: r.left,
                top: r.top,
                width: w,
                height: h,
                is_primary,
            },
        });
    }
    TRUE
}

pub fn enumerate_windows() -> Vec<CaptureSourceInfo> {
    let mut windows_list: Vec<CaptureSourceInfo> = Vec::new();
    let self_pid = unsafe { GetCurrentProcessId() };
    let mut state = WindowEnumState {
        list: &mut windows_list,
        self_pid,
    };
    unsafe {
        let _ = EnumWindows(
            Some(window_enum_proc),
            LPARAM(&mut state as *mut WindowEnumState as isize),
        );
    }
    windows_list
}

struct WindowEnumState<'a> {
    list: &'a mut Vec<CaptureSourceInfo>,
    self_pid: u32,
}

unsafe extern "system" fn window_enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = unsafe { &mut *(lparam.0 as *mut WindowEnumState) };

    if !unsafe { IsWindowVisible(hwnd) }.as_bool() || unsafe { IsIconic(hwnd) }.as_bool() {
        return TRUE;
    }

    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return TRUE;
    }

    let mut cloaked: u32 = 0;
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        )
    };
    if hr.is_ok() && cloaked != 0 {
        return TRUE;
    }

    let mut pid: u32 = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == state.self_pid || pid == 0 {
        return TRUE;
    }

    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return TRUE;
    }

    let mut buf = vec![0u16; (len + 1) as usize];
    let read = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if read <= 0 {
        return TRUE;
    }
    let title = String::from_utf16_lossy(&buf[..read as usize]).trim().to_string();
    if title.is_empty() || title == "Program Manager" {
        return TRUE;
    }

    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return TRUE;
    }
    let w = (rect.right - rect.left).max(0) as u32;
    let h = (rect.bottom - rect.top).max(0) as u32;
    if w < 120 || h < 80 {
        return TRUE;
    }

    let proc_name = get_process_name(pid).unwrap_or_else(|| "Application".to_string());
    state.list.push(CaptureSourceInfo {
        id: format!("window:{}", hwnd.0 as isize),
        display_name: title.clone(),
        detail: format!("{proc_name} • {w}×{h}"),
        kind: CaptureSourceKind::Window {
            hwnd: hwnd.0 as isize,
            title,
            process_name: proc_name,
            width: w,
            height: h,
        },
    });

    TRUE
}

fn get_process_name(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        if !ok || size == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..size as usize]);
        std::path::Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
    }
}
