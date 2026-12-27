//! StatBar - tiny always-on-top widget showing CPU %, RAM % and temp
//! in the top-right corner. No taskbar button. Double-click widget ->
//! click-through; right-click -> hide; re-run exe -> show again.
//! Temp needs LibreHardwareMonitorLib.dll next to the exe (shows -- otherwise).

#![windows_subsystem = "windows"]

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, COLORREF, FILETIME, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetStockObject,
    HGDIOBJ, InvalidateRect, LineTo, MoveToEx, SelectObject, SetBkMode, SetTextColor, TextOutW,
    DEFAULT_GUI_FONT, GET_STOCK_OBJECT_FLAGS, HBRUSH, HDC, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, GetSystemTimes, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS,
};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetClientRect,
    GetMessageW, GetWindowLongPtrW, KillTimer, LoadCursorW, PostQuitMessage,
    RegisterClassW, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TranslateMessage, GWL_EXSTYLE, HWND_TOPMOST, IDC_ARROW, LWA_ALPHA, MSG,
    SPI_GETWORKAREA, SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WINDOW_EX_STYLE, WM_CREATE, WM_DESTROY, WM_LBUTTONDBLCLK, WM_PAINT, WM_RBUTTONUP, WM_TIMER,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const ID_TIMER: usize = 1;
const TIMER_MS: u32 = 1000;
const WIDGET_W: i32 = 310;
const WIDGET_H: i32 = 34;
const CLASS_NAME: PCWSTR = w!("StatBar");

#[derive(Clone, Copy)]
struct Stats {
    cpu_pct: f32,
    ram_pct: f32,
    temp_c: f32,
}

fn ft_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

fn total_cpu_time() -> (u64, u64) {
    unsafe {
        let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)).is_ok() {
            return (ft_u64(i), ft_u64(k) + ft_u64(u));
        }
    }
    (0, 0)
}

fn ram_percent() -> f32 {
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m).is_ok() {
            return m.dwMemoryLoad as f32;
        }
    }
    0.0
}

type TempFn = unsafe extern "C" fn() -> f32;

fn load_temp_fn() -> Option<TempFn> {
    unsafe {
        let exe = std::env::current_exe().ok()?;
        let dll = exe.parent()?.join("LibreHardwareMonitorLib.dll");
        if !dll.exists() {
            return None;
        }
        let wide: Vec<u16> = dll
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let h = LoadLibraryW(PCWSTR(wide.as_ptr())).ok()?;
        let proc = GetProcAddress(h, windows::core::PCSTR(b"lapcare_temp_c\0".as_ptr()));
        proc.map(|p| std::mem::transmute::<_, TempFn>(p))
    }
}

static PREV: std::sync::Mutex<Option<(u64, u64)>> = std::sync::Mutex::new(None);
static TEMP_FN: std::sync::OnceLock<Option<TempFn>> = std::sync::OnceLock::new();

fn current_stats() -> Stats {
    let (idle, total) = total_cpu_time();
    let cpu_pct = {
        let mut g = PREV.lock().unwrap();
        let pct = match *g {
            Some((pi, pt)) if total > pt => {
                let di = (idle.saturating_sub(pi)) as f32;
                let dt = (total - pt) as f32;
                if dt > 0.0 { (1.0 - di / dt) * 100.0 } else { 0.0 }
            }
            _ => 0.0,
        };
        *g = Some((idle, total));
        pct.clamp(0.0, 100.0)
    };
    let temp_c = match TEMP_FN.get().copied().flatten() {
        Some(f) => unsafe { f() },
        None => f32::NAN,
    };
    Stats { cpu_pct, ram_pct: ram_percent(), temp_c }
}

fn soft_text(hdc: HDC, x: i32, y: i32, s: &str) {
    unsafe {
        let buf: Vec<u16> = s.encode_utf16().collect();
        let _ = TextOutW(hdc, x, y, &buf);
    }
}

unsafe fn paint_widget(hwnd: HWND, hdc: HDC) {
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);

    let bg: HGDIOBJ = CreateSolidBrush(COLORREF(0x00121212)).into();
    let _ = FillRect(hdc, &rect, windows::Win32::Graphics::Gdi::HBRUSH(bg.0));
    let _ = DeleteObject(bg);

    let st = current_stats();
    let font: HGDIOBJ = GetStockObject(GET_STOCK_OBJECT_FLAGS(DEFAULT_GUI_FONT.0)).into();
    let old: HGDIOBJ = SelectObject(hdc, font);
    let _ = SetBkMode(hdc, TRANSPARENT);

    let temp_txt = if st.temp_c.is_nan() {
        "--°C".to_string()
    } else {
        format!("{:.0}°C", st.temp_c)
    };
    let cols: [(String, COLORREF); 3] = [
        (format!("CPU {:.0}%", st.cpu_pct), COLORREF(0x0072E65C)),
        (format!("RAM {:.0}%", st.ram_pct), COLORREF(0x00FAA560)),
        (temp_txt, COLORREF(0x005ABEE6)),
    ];
    let seg_w = w / 3;
    for (i, (txt, col)) in cols.iter().enumerate() {
        let _ = SetTextColor(hdc, *col);
        soft_text(hdc, i as i32 * seg_w + 10, 8, txt);
    }
    for i in 1..3 {
        let x = i * seg_w;
        let pen: HGDIOBJ = CreatePen(PS_SOLID, 1, COLORREF(0x00282828)).into();
        let oldp: HGDIOBJ = SelectObject(hdc, pen);
        let _ = MoveToEx(hdc, x, 4, None);
        let _ = LineTo(hdc, x, h - 4);
        let _ = SelectObject(hdc, oldp);
        let _ = DeleteObject(pen);
    }
    let _ = SelectObject(hdc, old);
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let _ = SetTimer(hwnd, ID_TIMER, TIMER_MS, None);
            LRESULT(0)
        }
        WM_TIMER => {
            let _ = InvalidateRect(hwnd, None, true);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_widget(hwnd, hdc);
            EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_TRANSPARENT.0 as isize);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let _ = ShowWindow(hwnd, windows::Win32::UI::WindowsAndMessaging::SW_HIDE);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, ID_TIMER);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn work_area() -> RECT {
    unsafe {
        let mut r = RECT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut r as *mut _ as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if r.right <= r.left || r.bottom <= r.top {
            r.right = 1920;
            r.bottom = 1040;
        }
        r
    }
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let scale = (GetDpiForSystem().max(96) as f32) / 96.0;
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);

        // Single instance: a second run just shows the existing widget.
        match CreateMutexW(None, false, w!("Local\\StatBar_SingleInstance")) {
            Ok(handle) => {
                if windows::Win32::Foundation::GetLastError().0 == 183 {
                    if let Ok(hwnd) = FindWindowW(PCWSTR::null(), w!("StatBar")) {
                        if !hwnd.0.is_null() {
                            let _ = ShowWindow(hwnd, SW_SHOW);
                            let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                        }
                    }
                    let _ = CloseHandle(handle);
                    return;
                }
                std::mem::forget(handle);
            }
            Err(_) => {}
        }

        let _ = TEMP_FN.set(load_temp_fn());
        let hinst = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: HINSTANCE(hinst.0),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let wa = work_area();
        let ww = (WIDGET_W as f32 * scale) as i32;
        let wh = (WIDGET_H as f32 * scale) as i32;
        let x = wa.right - ww - 8;
        let y = wa.top + 8;

        let ex_style = WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0);
        let hwnd = match CreateWindowExW(
            ex_style,
            CLASS_NAME,
            w!("StatBar"),
            WS_POPUP,
            x, y, ww, wh,
            HWND(std::ptr::null_mut()),
            None,
            HINSTANCE(hinst.0),
            None,
        ) {
            Ok(h) => h,
            Err(_) => return,
        };
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, ww, wh, SWP_NOACTIVATE);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = DestroyWindow(hwnd);
    }
}
