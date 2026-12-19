//! 사용하지 않음. rhwp 경로 실기 검증 후 삭제(docs/design/rhwp-migration.md §3.4).
//! Window tracking never touches COM. Out-of-context hooks run only on
//! the installing thread. Polling also covers missed events and dead HWNDs.
use super::*;
use andomi_docfmt::dock::{self, Rect};
use std::{
    cell::Cell,
    mem::{size_of, zeroed},
    ptr::null_mut,
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{
        Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
        Gdi::*,
    },
    UI::{
        Accessibility::*, HiDpi::*, Input::KeyboardAndMouse::IsWindowEnabled,
        WindowsAndMessaging::*,
    },
};
thread_local! {
    static TARGET:Cell<HWND>=const{Cell::new(null_mut())};
    static DIRTY:Cell<bool>=const{Cell::new(true)};
}
unsafe extern "system" fn event(
    _: HWINEVENTHOOK,
    kind: u32,
    hwnd: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if kind == EVENT_SYSTEM_FOREGROUND || (TARGET.get() == hwnd && object == OBJID_WINDOW) {
        DIRTY.set(true)
    }
}
#[derive(Default)]
struct Hooks(Vec<HWINEVENTHOOK>);
impl Hooks {
    fn bind(hwnd: HWND) -> Self {
        TARGET.set(hwnd);
        let mut hooks = Self::default();
        if hwnd.is_null() {
            return hooks;
        }
        // SAFETY: the callback holds no pointers. All hooks are removed by
        // the same thread before that thread exits or changes its target.
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 {
                return hooks;
            }
            for (first, last, process) in [
                (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0),
                (
                    EVENT_OBJECT_LOCATIONCHANGE,
                    EVENT_OBJECT_LOCATIONCHANGE,
                    pid,
                ),
                (EVENT_OBJECT_DESTROY, EVENT_OBJECT_DESTROY, pid),
                (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND, pid),
                (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, pid),
            ] {
                let handle = SetWinEventHook(
                    first,
                    last,
                    null_mut(),
                    Some(event),
                    process,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );
                if !handle.is_null() {
                    hooks.0.push(handle)
                }
            }
        }
        hooks
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        for hook in self.0.drain(..) {
            // SAFETY: handles came from SetWinEventHook on this thread.
            unsafe {
                UnhookWinEvent(hook);
            }
        }
    }
}
pub(super) fn start(win: &WebviewWindow) {
    let win = win.clone();
    let p = panel(win.app_handle());
    let life = p.lifetime.load(SeqCst);
    *lock(&p.dock) = Dock::default();
    let _ = std::thread::Builder::new()
        .name("docpanel-track".into())
        .spawn(move || {
            let p = panel(win.app_handle());
            let mut hooks = Hooks::default();
            let mut previous: Option<(bool, bool, bool)> = None;
            let mut last = Instant::now();
            while p.lifetime.load(SeqCst) == life {
                let target = p.sta.hwnd() as HWND;
                if TARGET.get() != target {
                    hooks = Hooks::bind(target);
                    DIRTY.set(true);
                }
                // SAFETY: only messages for this worker; MSG is writable.
                unsafe {
                    let mut msg = zeroed();
                    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                if DIRTY.replace(false) || last.elapsed() >= Duration::from_millis(250) {
                    last = Instant::now();
                    // SAFETY: queries only, invalid handles are treated as disconnected.
                    let state = unsafe {
                        (
                            !target.is_null() && IsWindow(target) != 0,
                            IsIconic(target) != 0,
                            IsWindowEnabled(target) != 0,
                        )
                    };
                    if state.0 && state.1 {
                        if previous.is_none_or(|(_, hidden, _)| !hidden) {
                            let _ = win.hide();
                        }
                    } else {
                        if previous.is_some_and(|(_, hidden, _)| hidden) {
                            let _ = win.show();
                        }
                        let _ = position(&win, false);
                    }
                    if let Some((valid, hidden, enabled)) = previous {
                        if (valid && !state.0 && !target.is_null())
                            || (state.0 && (hidden != state.1 || enabled != state.2))
                        {
                            refresh(win.app_handle());
                        }
                    }
                    previous = Some(state);
                }
                std::thread::sleep(Duration::from_millis(if hooks.0.is_empty() {
                    100
                } else {
                    16
                }));
            }
        });
}
#[derive(Default)]
pub(super) struct Dock {
    side: Option<&'static str>,
    offset: Option<f64>,
    top: bool,
    pub(super) dragging: bool,
}
pub(super) fn focus(win: &WebviewWindow, target: isize) {
    let Ok(panel) = win.hwnd() else { return };
    // SAFETY: never take focus back if the user has switched applications.
    unsafe {
        if target != 0 && std::ptr::eq(GetForegroundWindow(), panel.0) {
            SetForegroundWindow(target as HWND);
        }
    }
}
fn rect(r: RECT) -> Rect {
    Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}
pub(super) fn position(win: &WebviewWindow, force: bool) -> Result<&'static str> {
    let p = panel(win.app_handle());
    let hwnd = win.hwnd().map_err(|_| "locked")?.0 as HWND;
    let target = p.sta.hwnd() as HWND;
    // SAFETY: only inspect Win32 windows and move our own. All output structs
    // live through their calls. Never activate the palette when tracking.
    unsafe {
        let mut current: RECT = zeroed();
        if GetWindowRect(hwnd, &mut current) == 0 {
            return Err("locked");
        }
        let connected = !target.is_null() && IsWindow(target) != 0;
        let mut dock = lock(&p.dock);
        let front = GetForegroundWindow();
        let top = connected && (front == hwnd || front == target);
        let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS;
        if top != dock.top {
            SetWindowPos(
                hwnd,
                if top { HWND_TOPMOST } else { HWND_NOTOPMOST },
                0,
                0,
                0,
                0,
                flags,
            );
            dock.top = top;
        }
        if connected && !top {
            let above = GetWindow(target, GW_HWNDPREV);
            if above != hwnd
                && !above.is_null()
                && GetWindowLongW(above, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0
            {
                SetWindowPos(hwnd, above, 0, 0, 0, 0, flags);
            }
        }
        if connected && IsIconic(target) != 0 {
            return Ok(dock.side.unwrap_or("inside"));
        }
        if !connected && !force {
            return Ok("inside");
        }
        let monitor = MonitorFromWindow(
            if connected { target } else { hwnd },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return Err("hwp_failed");
        }
        let work = rect(info.rcWork);
        let (mut dx, mut dy) = (96, 96);
        let scale = if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) >= 0 {
            f64::from(dx) / 96.
        } else {
            1.
        };
        let mut bounds = current;
        if connected
            && DwmGetWindowAttribute(
                target,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&mut bounds as *mut RECT).cast(),
                size_of::<RECT>() as u32,
            ) < 0
            && GetWindowRect(target, &mut bounds) == 0
        {
            return Err("hwp_not_running");
        }
        if connected && front == hwnd && crate::native::mouse_down() && dock.dragging {
            dock.dragging = true;
            return Ok(dock.side.unwrap_or("inside"));
        }
        if dock.dragging {
            dock.offset = Some(f64::from(current.top - bounds.top) / scale);
            dock.dragging = false;
        }
        let (w, h) = if p.expanded.load(SeqCst) {
            (400., 660.)
        } else {
            (56., 440.)
        };
        let mut place = dock::place(rect(bounds), work, scale, w, h, dock.offset.unwrap_or(160.));
        if !connected {
            place.x = current.left.clamp(work.left, work.right - place.width);
            place.y = current.top.clamp(work.top, work.bottom - place.height);
            place.side = "inside";
        }
        if (
            current.left,
            current.top,
            current.right - current.left,
            current.bottom - current.top,
        ) != (place.x, place.y, place.width, place.height)
        {
            SetWindowPos(
                hwnd,
                null_mut(),
                place.x,
                place.y,
                place.width,
                place.height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            );
        }
        let changed = dock.side.replace(place.side) != Some(place.side);
        drop(dock);
        if changed {
            emit(
                win.app_handle(),
                "docs://layout",
                json!({"side":place.side}),
            );
        }
        Ok(place.side)
    }
}
