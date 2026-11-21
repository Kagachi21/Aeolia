//! Win32 shell adapter for the native island (issues #11/#12/#13, ADR-0005).
//!
//! Owns the HWND, message-loop support, DPI awareness, monitor/DPI queries,
//! topmost z-order, per-mode click-through style, and the real interaction
//! entry points: Pill click, hover timer, Expanded escape/mouse-leave close.
//! All geometry decisions are made by the pure `geometry` module; this module
//! only applies them.
//!
//! Working-tree contract (ADR-0007): click-through is gated on the `mini`
//! state, which is out of scope here. Pill and Expanded keep mouse events, so
//! their ex-style has WS_EX_LAYERED but no WS_EX_TRANSPARENT.

use crate::app_state::{InputEvent, IslandMode};
use crate::geometry::{logical_to_physical, PhysicalRect};
use std::mem;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;
use windows::core::{w, Result};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, KillTimer,
    PostMessageW, PostQuitMessage, RegisterClassW, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, CW_USEDEFAULT, CS_HREDRAW, CS_VREDRAW, GWL_EXSTYLE, GWL_STYLE,
    HWND_TOPMOST, SW_HIDE, SW_SHOW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    WM_APP, WM_CLOSE, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_TIMER,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP, WS_THICKFRAME,
};

/// Custom messages posted from `wnd_proc` and consumed by the message loop in
/// `main.rs`, which is the only place allowed to call `AppState::apply`.
pub const WM_APP_OPEN_CLICK: u32 = WM_APP + 1;
pub const WM_APP_HOVER_OPEN: u32 = WM_APP + 2;
pub const WM_APP_CLOSE: u32 = WM_APP + 3;

/// `openDelayMs` default from `src/settings/settings.ts:746` (150 ms).
const OPEN_DELAY_MS: u32 = 150;
const HOVER_TIMER_ID: u32 = 2;

static MODE: AtomicU8 = AtomicU8::new(0); // 0 = Pill, 1 = Expanded
static INPUT_EVENTS: Mutex<Vec<InputEvent>> = Mutex::new(Vec::new());

/// Keep the window proc's view of the mode in sync with canonical AppState.
pub fn set_mode(mode: IslandMode) {
    MODE.store(if mode == IslandMode::Expanded { 1 } else { 0 }, Ordering::SeqCst);
}

pub fn current_mode() -> IslandMode {
    if MODE.load(Ordering::SeqCst) == 1 {
        IslandMode::Expanded
    } else {
        IslandMode::Pill
    }
}

pub fn queue_input(event: InputEvent) {
    if let Ok(mut events) = INPUT_EVENTS.lock() {
        events.push(event);
    }
}

/// Drain queued Win32 → egui input. Only called on Expanded frames.
pub fn drain_input() -> Vec<InputEvent> {
    INPUT_EVENTS.lock().map(|mut e| std::mem::take(&mut *e)).unwrap_or_default()
}

/// Base style for every island state: layered, topmost, no-activate, toolwindow.
/// Neither Pill nor Expanded is click-through (ADR-0007), so WS_EX_TRANSPARENT
/// is never added; the mouse still reaches the Pill body (click-to-open target).
fn base_ex_style() -> windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE {
    windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(
        WS_EX_LAYERED.0 | WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0,
    )
}

pub fn ex_style_for(mode: IslandMode) -> windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE {
    let base = base_ex_style().0;
    windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(if mode.click_through() {
        base | WS_EX_TRANSPARENT.0
    } else {
        base
    })
}

/// Set Per-Monitor V2 awareness process-wide. A failure means it was already
/// set; either way the process uses one awareness model.
pub fn set_dpi_awareness() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

fn client_point(lparam: LPARAM) -> (f32, f32) {
    let bits = lparam.0 as u64;
    let x = ((bits & 0xffff) as i16) as f32;
    let y = (((bits >> 16) & 0xffff) as i16) as f32;
    (x, y)
}

fn post(hwnd: HWND, message: u32) {
    unsafe {
        let _ = PostMessageW(Some(hwnd), message, WPARAM(0), LPARAM(0));
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = client_point(lparam);
            queue_input(InputEvent::PointerButton { pressed: true, x, y });
            // The Pill body is the click-to-open target (working-tree
            // renderer.ts:178-191). Expanded clicks go to egui widgets.
            if current_mode() == IslandMode::Pill {
                post(hwnd, WM_APP_OPEN_CLICK);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = client_point(lparam);
            queue_input(InputEvent::PointerButton { pressed: false, x, y });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = client_point(lparam);
            queue_input(InputEvent::PointerMoved { x, y });
            if current_mode() == IslandMode::Pill {
                // A passing cursor never opens: every move restarts the wait.
                let _ = KillTimer(Some(hwnd), HOVER_TIMER_ID as usize);
                let _ = SetTimer(Some(hwnd), HOVER_TIMER_ID as usize, OPEN_DELAY_MS, None);
            }
            let mut track = TRACKMOUSEEVENT {
                cbSize: mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut track);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSELEAVE => {
            // "Outside click / hover leave" close path for Expanded Mode.
            if current_mode() == IslandMode::Expanded {
                post(hwnd, WM_APP_CLOSE);
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == HOVER_TIMER_ID as usize => {
            let _ = KillTimer(Some(hwnd), HOVER_TIMER_ID as usize);
            if current_mode() == IslandMode::Pill {
                post(hwnd, WM_APP_HOVER_OPEN);
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
            if current_mode() == IslandMode::Expanded {
                queue_input(InputEvent::KeyEscape);
                post(hwnd, WM_APP_CLOSE);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Create the frameless island HWND. `visible = false` is the self-test path.
pub fn create_window(width: u32, height: u32, visible: bool) -> Result<HWND> {
    unsafe {
        let hinstance = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?;
        let class_name = w!("AeoliaNativeShell");
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance.into(),
            hIcon: windows::Win32::UI::WindowsAndMessaging::HICON::default(),
            hCursor: windows::Win32::UI::WindowsAndMessaging::HCURSOR::default(),
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH::default(),
            lpszMenuName: windows::core::PCWSTR::null(),
            lpszClassName: class_name,
        };
        let _ = RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            base_ex_style(),
            class_name,
            w!("Aeolia native shell - Clock Pill"),
            WS_POPUP,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width as i32,
            height as i32,
            None,
            None,
            Some(hinstance.into()),
            None,
        )?;
        let _ = ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
        Ok(hwnd)
    }
}

/// Apply the ex-style for one island mode and re-assert topmost z-order.
/// Pill and Expanded are both non-click-through, so this never sets
/// WS_EX_TRANSPARENT. A SetWindowPos with SWP_FRAMECHANGED is required after
/// changing ex-styles.
pub fn apply_mode_style(hwnd: HWND, mode: IslandMode) -> Result<()> {
    unsafe {
        let style = ex_style_for(mode);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style.0 as isize);
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )?;
    }
    Ok(())
}

/// Apply a physical rectangle. Size is written before position so the
/// top-left never drifts (mirrors geometry.rs::apply_bounds).
pub fn apply_physical_bounds(hwnd: HWND, rect: PhysicalRect) -> Result<()> {
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            rect.width as i32,
            rect.height as i32,
            SWP_NOMOVE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )?;
        SetWindowPos(
            hwnd,
            None,
            rect.x,
            rect.y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )?;
    }
    Ok(())
}

/// DPI scale for the HWND (96 DPI == 1.0).
pub fn dpi_scale(hwnd: HWND) -> f64 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi > 0 {
        f64::from(dpi) / 96.0
    } else {
        1.0
    }
}

/// The monitor the island lives on, expressed in logical/DIP pixels.
pub fn monitor_dip(hwnd: HWND) -> crate::geometry::MonitorRect {
    unsafe {
        let hmonitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let scale = dpi_scale(hwnd);
        if GetMonitorInfoW(hmonitor, &mut info).as_bool() {
            let r = info.rcMonitor;
            crate::geometry::MonitorRect {
                x: (f64::from(r.left) / scale).round() as i32,
                y: (f64::from(r.top) / scale).round() as i32,
                width: (f64::from(r.right - r.left) / scale).round().max(1.0) as i32,
                height: (f64::from(r.bottom - r.top) / scale).round().max(1.0) as i32,
            }
        } else {
            crate::geometry::MonitorRect { x: 0, y: 0, width: 1920, height: 1080 }
        }
    }
}

/// Observable window facts for the self-test log.
pub struct WindowReport {
    pub hwnd: usize,
    pub client_width: i32,
    pub client_height: i32,
    pub ex_style: u32,
    pub style: u32,
    pub thick_frame: bool,
    pub layered: bool,
    pub transparent: bool,
    pub topmost: bool,
    pub no_activate: bool,
    pub tool_window: bool,
    #[allow(dead_code)]
    pub monitor: crate::geometry::MonitorRect,
    #[allow(dead_code)]
    pub dpi_scale: f64,
}

pub fn inspect(hwnd: HWND) -> Result<WindowReport> {
    unsafe {
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect)?;
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let has = |flag: windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE| {
            (ex_style & flag.0) == flag.0
        };
        Ok(WindowReport {
            hwnd: hwnd.0 as usize,
            client_width: rect.right - rect.left,
            client_height: rect.bottom - rect.top,
            ex_style,
            style,
            thick_frame: (style & WS_THICKFRAME.0) == WS_THICKFRAME.0,
            layered: has(WS_EX_LAYERED),
            transparent: has(WS_EX_TRANSPARENT),
            topmost: has(WS_EX_TOPMOST),
            no_activate: has(WS_EX_NOACTIVATE),
            tool_window: has(WS_EX_TOOLWINDOW),
            monitor: monitor_dip(hwnd),
            dpi_scale: dpi_scale(hwnd),
        })
    }
}

/// Convert a logical rect with this window's live DPI (convenience for the
/// interactive path; the self-test injects a deterministic DPI instead).
#[allow(dead_code)]
pub fn physical_for_window(hwnd: HWND, rect: crate::geometry::LogicalRect) -> PhysicalRect {
    logical_to_physical(rect, dpi_scale(hwnd))
}
