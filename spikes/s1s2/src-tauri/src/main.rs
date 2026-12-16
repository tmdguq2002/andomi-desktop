// Release builds must not open a console window next to the pet.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Spike S1/S2 (architecture.md §13, tasks.md BE-05). Throwaway code, kept apart from
//! the product core in `apps/desktop/src-tauri`.
//!
//! S1: transparent always-on-top pet window, Explorer file drag -> coordinates, DPI scale
//!     and which of 4 fake cards is under the cursor; the window grows to show the cards
//!     while the drag is in progress.
//! S2: cursor polling + sprite hit mask toggles click-through, so the transparent area
//!     around the character lets clicks reach desktop icons; the character can be dragged.
//!
//! Every window change runs on the main thread (`apply`) and starts from `anchor`, the
//! sprite's physical screen position. Placement and hit decisions live in `logic.rs`.

mod hitmask;
mod logger;
mod logic;
mod trial;
mod trial_ai;
mod trial_store;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use andomi_drop::{DropEvent, ScreenPoint};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, WindowEvent};

use hitmask::HitMask;
use logger::Logger;
use logic::{Drag, DragInput, LRect, Placement, Point, Press, Rect, Screen};

const POSE: &str = "turn-front";
const SPRITES_JSON: &str = include_str!("../../../../apps/desktop/src/assets/sprites/sprites.json");

/// Wait after failing to read the cursor (lock screen, UAC prompt).
const RETRY: Duration = Duration::from_millis(250);
const HOVER_OPEN: Duration = Duration::from_millis(300);
const LEAVE_CLOSE: Duration = Duration::from_millis(1200);
const SETTLE: Duration = Duration::from_millis(300);

struct State {
    /// Sprite top-left on screen, physical px. Only the user, a reset or startup changes it.
    anchor: Point,
    placed: Placement,
    drag: Drag,
    /// Display scale changed: place the window again once the mouse is released.
    relayout: Option<Instant>,
    /// Anchor not yet written to disk.
    unsaved: Option<Instant>,
    last_over_log: Option<Instant>,
}

struct Spike {
    mask: HitMask,
    sprite: (f64, f64),
    state: Mutex<State>,
    pinned: AtomicBool,
    passthrough: AtomicBool,
    state_path: Option<PathBuf>,
    log: Logger,
}

#[cfg(windows)]
mod native {
    use super::*;
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetWindowRect, SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
    };

    pub fn cursor(_app: &AppHandle) -> Option<Point> {
        let mut p = POINT { x: 0, y: 0 };
        // SAFETY: GetCursorPos only writes the POINT we pass.
        let ok = unsafe { GetCursorPos(&mut p) };
        (ok != 0).then_some(Point { x: p.x, y: p.y })
    }

    fn down(key: u16) -> bool {
        // SAFETY: no pointers involved.
        unsafe { GetAsyncKeyState(key as i32) < 0 }
    }

    pub fn mouse_down() -> bool {
        down(VK_LBUTTON) || down(VK_RBUTTON)
    }

    pub fn escape_down() -> bool {
        down(VK_ESCAPE)
    }

    /// Time since the last mouse or keyboard input of this user.
    pub fn idle_for() -> Duration {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `info` is valid and carries its size.
        let ok = unsafe { GetLastInputInfo(&mut info) };
        if ok == 0 {
            return Duration::ZERO;
        }
        // Both are 32-bit tick counts that wrap together.
        let now = unsafe { GetTickCount() };
        Duration::from_millis(now.wrapping_sub(info.dwTime) as u64)
    }

    /// Where the window really is now; queued Moved events may be out of date.
    pub fn window_rect(win: &WebviewWindow) -> Option<Rect> {
        let hwnd = win.hwnd().ok()?;
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: hwnd is our own window and `r` outlives the call.
        let ok = unsafe { GetWindowRect(hwnd.0 as _, &mut r) };
        (ok != 0).then(|| Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top))
    }

    /// Moves and resizes in one step so the character does not jump.
    pub fn place(win: &WebviewWindow, r: Rect) {
        if let Ok(hwnd) = win.hwnd() {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            // SAFETY: hwnd is our own live top-level window.
            unsafe { SetWindowPos(hwnd.0 as _, std::ptr::null_mut(), r.x, r.y, r.w, r.h, flags) };
        }
    }
}

#[cfg(not(windows))]
mod native {
    use super::*;

    pub fn cursor(app: &AppHandle) -> Option<Point> {
        let p = app.cursor_position().ok()?;
        Some(Point {
            x: p.x as i32,
            y: p.y as i32,
        })
    }
    pub fn mouse_down() -> bool {
        false
    }
    pub fn escape_down() -> bool {
        false
    }
    pub fn idle_for() -> Duration {
        Duration::ZERO
    }
    pub fn window_rect(win: &WebviewWindow) -> Option<Rect> {
        let (p, s) = (win.outer_position().ok()?, win.inner_size().ok()?);
        Some(Rect::new(p.x, p.y, s.width as i32, s.height as i32))
    }
    pub fn place(win: &WebviewWindow, r: Rect) {
        let _ = win.set_size(tauri::PhysicalSize::new(r.w as u32, r.h as u32));
        let _ = win.set_position(PhysicalPosition::new(r.x, r.y));
    }
}

fn to_screen(m: &tauri::Monitor) -> Screen {
    let w = m.work_area();
    Screen {
        bounds: Rect::new(
            m.position().x,
            m.position().y,
            m.size().width as i32,
            m.size().height as i32,
        ),
        work: Rect::new(
            w.position.x,
            w.position.y,
            w.size.width as i32,
            w.size.height as i32,
        ),
        scale: m.scale_factor(),
    }
}

fn screens(win: &WebviewWindow) -> Vec<Screen> {
    win.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(to_screen)
        .collect()
}

/// Page coordinates of the sprite and the menu.
fn layout_json(p: &Placement) -> serde_json::Value {
    let l = |q: Point| serde_json::json!({ "x": q.x as f64 / p.scale, "y": q.y as f64 / p.scale });
    serde_json::json!({
        "expanded": p.menu.is_some(), "sprite": l(p.sprite), "menu": p.menu.map(l), "scale": p.scale,
    })
}

/// Opens or closes the menu around `anchor`. Main thread only. The lock is never held across
/// window calls, because they can re-enter the event handler.
fn apply(app: &AppHandle, spike: &Spike, open: bool, reason: &str) {
    let Some(win) = app.get_webview_window("pet") else {
        return;
    };
    let scale = win.scale_factor().unwrap_or(1.0);
    let all = screens(&win);
    let placed = {
        let mut st = spike.state.lock().unwrap();
        let next = match logic::screen_for(st.anchor, spike.sprite, scale, &all) {
            Some(m) if open => logic::expanded(st.anchor, spike.sprite, scale, m.work),
            _ => logic::collapsed(st.anchor, spike.sprite, scale),
        };
        if next == st.placed {
            return;
        }
        st.placed = next;
        next
    };
    native::place(&win, placed.window);
    let w = placed.window;
    let menu = placed
        .menu
        .map(|m| format!(" menu=({},{})", w.x + m.x, w.y + m.y))
        .unwrap_or_default();
    spike.log.line(
        "mode",
        format!(
            "{} ({reason}) sprite=({},{}) window=({},{}) {}x{}px scale={scale}{menu}",
            if open { "expanded" } else { "collapsed" },
            w.x + placed.sprite.x,
            w.y + placed.sprite.y,
            w.x,
            w.y,
            w.w,
            w.h
        ),
    );
    let _ = app.emit("spike://mode", layout_json(&placed));
}

/// Runs `apply` on the main thread if `still_wanted` holds by the time it gets there.
fn request(
    app: &AppHandle,
    spike: &Arc<Spike>,
    open: bool,
    reason: &'static str,
    still_wanted: fn(&State) -> bool,
) {
    let (app2, spike) = (app.clone(), spike.clone());
    let _ = app.run_on_main_thread(move || {
        let ok = still_wanted(&spike.state.lock().unwrap());
        if ok {
            apply(&app2, &spike, open, reason);
        }
    });
}

fn set_drag(app: &AppHandle, spike: &Spike, next: impl FnOnce(Drag) -> Drag) {
    let (was, now) = {
        let mut st = spike.state.lock().unwrap();
        let was = st.drag;
        st.drag = next(was);
        (was, st.drag)
    };
    if was.active() != now.active() {
        spike.log.line(
            "drag",
            if now.active() {
                "session start"
            } else {
                "session end"
            },
        );
        let _ = app.emit("spike://session", now.active());
    }
}

fn poll_loop(app: AppHandle, spike: Arc<Spike>) {
    let Some(win) = app.get_webview_window("pet") else {
        return;
    };
    let mut hover_since: Option<Instant> = None;
    let mut outside_since: Option<Instant> = None;
    let mut released_since = Some(Instant::now());
    let mut press = Press::default();
    let mut logged_hit = None;
    let mut last_status = Instant::now();
    loop {
        let Some(cursor) = native::cursor(&app) else {
            if let Some(settings) = app.get_webview_window("trial") {
                let _ = settings.close();
            }
            std::thread::sleep(RETRY);
            continue;
        };
        if native::idle_for() >= Duration::from_secs(300) {
            if let Some(settings) = app.get_webview_window("trial") {
                let _ = settings.close();
            }
        }
        let now = Instant::now();
        released_since = if native::mouse_down() {
            None
        } else {
            released_since.or(Some(now))
        };
        let released_for = released_since.map(|t| now - t);
        let escape = native::escape_down();
        set_drag(&app, &spike, |d| d.on_poll(released_for, escape));

        let (placed, drag, relayout) = {
            let st = spike.state.lock().unwrap();
            (st.placed, st.drag, st.relayout)
        };
        let open = placed.menu.is_some();
        let inside = placed.window.contains(cursor);
        let (sx, sy) = placed.sprite_local(cursor);
        let on_sprite = inside && spike.mask.hit(sx, sy);
        let hit = logic::takes_input(&placed, cursor, on_sprite, drag);
        let armed = press.update(released_since.is_none(), inside);
        let takes = hit || armed;

        if spike.passthrough.load(Ordering::SeqCst) == takes {
            let _ = win.set_ignore_cursor_events(!takes);
            spike.passthrough.store(!takes, Ordering::SeqCst);
        }
        // Drags elsewhere on the desktop are none of the log's business.
        if logged_hit != Some(hit) {
            logged_hit = Some(hit);
            spike.log.line(
                "hit",
                format!(
                    "click-through {} at screen=({},{}) on_sprite={on_sprite} card={} drag={drag:?}",
                    if hit { "OFF" } else { "ON" },
                    cursor.x,
                    cursor.y,
                    placed.card(cursor).unwrap_or("none"),
                ),
            );
        }

        // Never open while a button is down: the user may be about to drag the character.
        let settled = released_for.is_some_and(|t| t >= SETTLE);
        let pinned = spike.pinned.load(Ordering::SeqCst);
        if open || !settled || !(on_sprite || pinned) {
            hover_since = None;
        } else if pinned {
            request(&app, &spike, true, "pin", |st| st.placed.menu.is_none());
        } else if now - *hover_since.get_or_insert(now) >= HOVER_OPEN {
            hover_since = None;
            request(&app, &spike, true, "hover", |st| {
                st.placed.menu.is_none() && !native::mouse_down()
            });
        }

        if open && !pinned && drag != Drag::Over && !hit {
            if now - *outside_since.get_or_insert(now) >= LEAVE_CLOSE {
                outside_since = None;
                request(&app, &spike, false, "leave", |st| st.drag != Drag::Over);
            }
        } else {
            outside_since = None;
        }

        if settled && relayout.is_some_and(|t| t.elapsed() >= SETTLE) {
            spike.state.lock().unwrap().relayout = None;
            let (a, s) = (app.clone(), spike.clone());
            let _ = app.run_on_main_thread(move || relayout_now(&a, &s));
        }

        if open && inside && now - last_status >= Duration::from_millis(100) {
            last_status = now;
            let (x, y) = placed.local(cursor);
            let _ = app.emit(
                "spike://status",
                serde_json::json!({
                    "screenX": cursor.x, "screenY": cursor.y, "x": x, "y": y,
                    "scale": placed.scale, "onSprite": on_sprite, "passthrough": !takes,
                }),
            );
        }

        save_anchor_if_idle(&spike);

        std::thread::sleep(logic::poll_interval(
            inside || open || released_since.is_none(),
            native::idle_for(),
        ));
    }
}

/// Windows resized the window for a new display scale; put it back around the anchor.
fn relayout_now(app: &AppHandle, spike: &Spike) {
    let Some(win) = app.get_webview_window("pet") else {
        return;
    };
    let open = {
        let mut st = spike.state.lock().unwrap();
        if let Some(r) = native::window_rect(&win) {
            st.placed.window = r;
        }
        st.placed.menu.is_some()
    };
    apply(app, spike, open, "dpi");
}

fn save_anchor_if_idle(spike: &Spike) {
    let anchor = {
        let mut st = spike.state.lock().unwrap();
        match st.unsaved {
            Some(t) if t.elapsed() >= Duration::from_millis(500) => {
                st.unsaved = None;
                st.anchor
            }
            _ => return,
        }
    };
    save_anchor(spike, anchor);
}

fn save_anchor(spike: &Spike, anchor: Point) {
    let Some(path) = &spike.state_path else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, serde_json::to_vec(&anchor).unwrap_or_default());
    spike.log.line(
        "move",
        format!("saved sprite position ({},{})", anchor.x, anchor.y),
    );
}

/// "3 (pdf 2, jpg 1)": file names and folders stay out of the log.
fn describe_files(paths: &[PathBuf]) -> String {
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for p in paths {
        // "name.some words" has an odd extension that may be part of the name.
        let ext = match p.extension().and_then(|e| e.to_str()) {
            None => "no extension".into(),
            Some(e) if e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()) => {
                e.to_lowercase()
            }
            Some(_) => "other".into(),
        };
        *kinds.entry(ext).or_default() += 1;
    }
    let list: Vec<String> = kinds.iter().map(|(k, n)| format!("{k} {n}")).collect();
    format!("{} ({})", paths.len(), list.join(", "))
}

fn report_drag(app: &AppHandle, spike: &Spike, phase: &str, paths: Option<&[PathBuf]>, at: Point) {
    let (placed, log_it) = {
        let mut st = spike.state.lock().unwrap();
        let due = phase != "over"
            || st
                .last_over_log
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(100));
        if due {
            st.last_over_log = Some(Instant::now());
        }
        (st.placed, due)
    };
    let card = placed.card(at).filter(|_| phase != "refused");
    let (x, y) = placed.local(at);
    if log_it {
        let diff = native::cursor(app).map(|c| (at.x - c.x, at.y - c.y));
        spike.log.line(
            "drag",
            format!(
                "{phase} screen=({},{}) logical=({x:.1},{y:.1}) scale={} minus_cursor={diff:?} card={}{}",
                at.x,
                at.y,
                placed.scale,
                card.unwrap_or("none"),
                paths
                    .map(|p| format!(" files={}", describe_files(p)))
                    .unwrap_or_default()
            ),
        );
    }
    // Names are shown on screen only.
    let names: Option<Vec<String>> = paths.map(|ps| {
        ps.iter()
            .filter_map(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .collect()
    });
    let _ = app.emit(
        "spike://drag",
        serde_json::json!({
            "phase": phase, "x": x, "y": y, "screenX": at.x, "screenY": at.y,
            "scale": placed.scale, "card": card,
            "count": paths.map(|p| p.len()), "files": names,
        }),
    );
}

fn on_window_event(app: &AppHandle, spike: &Spike, event: &WindowEvent) {
    match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            let Some(r) = app
                .get_webview_window("pet")
                .and_then(|w| native::window_rect(&w))
            else {
                return;
            };
            // Windows parks minimized windows at (-32000, -32000).
            if r.x <= -32000 {
                return;
            }
            let mut st = spike.state.lock().unwrap();
            st.placed.window = r;
            // The user can only move the collapsed window (`spike_begin_move` closes it first),
            // so the open window never feeds back into the anchor.
            let origin = Point { x: r.x, y: r.y };
            if st.placed.menu.is_none() && st.anchor != origin {
                st.anchor = origin;
                st.unsaved = Some(Instant::now());
            }
        }
        WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
            {
                let mut st = spike.state.lock().unwrap();
                st.placed.scale = *scale_factor;
                st.relayout = Some(Instant::now());
            }
            spike
                .log
                .line("dpi", format!("scale factor changed to {scale_factor}"));
        }
        _ => {}
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn point(p: ScreenPoint) -> Point {
    Point { x: p.x, y: p.y }
}

/// Main thread, outside the OLE callback.
#[cfg_attr(not(windows), allow(dead_code))]
fn on_drop_event(app: &AppHandle, spike: &Spike, event: DropEvent) {
    match event {
        DropEvent::Enter { paths, at } => {
            set_drag(app, spike, |d| d.on_event(DragInput::Enter));
            apply(app, spike, true, "drag-enter");
            report_drag(app, spike, "enter", Some(&paths), point(at));
        }
        DropEvent::Over { at } => {
            set_drag(app, spike, |d| d.on_event(DragInput::Over));
            report_drag(app, spike, "over", None, point(at));
        }
        DropEvent::Drop { paths, at } => {
            report_drag(app, spike, "drop", Some(&paths), point(at));
            set_drag(app, spike, |d| d.on_event(DragInput::Drop));
        }
        DropEvent::Refused { at } => {
            report_drag(app, spike, "refused", None, point(at));
            set_drag(app, spike, |d| d.on_event(DragInput::Drop));
        }
        DropEvent::Leave => {
            set_drag(app, spike, |d| d.on_event(DragInput::Leave));
            spike.log.line("drag", "leave");
            let _ = app.emit("spike://drag", serde_json::json!({ "phase": "leave" }));
        }
    }
}

/// Only a point on a card takes a drop. Events go through a thread, because the window must
/// not be resized inside the OLE callback (`run_on_main_thread` from there runs at once).
#[cfg(windows)]
fn install_drops(app: &AppHandle, win: &WebviewWindow, spike: &Arc<Spike>) -> tauri::Result<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    let (to_app, to_spike) = (app.clone(), spike.clone());
    std::thread::Builder::new()
        .name("drop-events".into())
        .spawn(move || {
            for event in rx {
                let (app, spike) = (to_app.clone(), to_spike.clone());
                let _ = to_app.run_on_main_thread(move || on_drop_event(&app, &spike, event));
            }
        })?;
    let (cards, log) = (spike.clone(), spike.clone());
    andomi_drop::install(
        win,
        move |at| cards.state.lock().unwrap().placed.card(point(at)).is_some(),
        move |event| {
            let _ = tx.send(event);
        },
        move |count| {
            let tag = if count == 0 { "error" } else { "app" };
            log.log.line(tag, format!("drop target on {count} windows"));
        },
    )
}

/// Mouse down on the character: close the menu, then let Windows move the small window.
#[tauri::command]
fn spike_begin_move(app: AppHandle, win: WebviewWindow, spike: tauri::State<'_, Arc<Spike>>) {
    apply(&app, &spike, false, "move");
    // A quick click is already over; starting a move now would glue the window to the cursor.
    if native::mouse_down() {
        if let Err(e) = win.start_dragging() {
            spike.log.line("error", format!("start_dragging: {e}"));
        }
    }
}

/// The page reports where it really drew the panel and the cards (menu-local logical px).
#[tauri::command]
fn spike_layout(rects: Vec<LRect>, spike: tauri::State<'_, Arc<Spike>>) {
    let expected: Vec<LRect> = std::iter::once(logic::PANEL)
        .chain((0..logic::CARDS.len()).map(logic::card_rect))
        .collect();
    let same = rects.len() == expected.len()
        && rects.iter().zip(&expected).all(|(a, b)| {
            [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h]
                .iter()
                .all(|d| d.abs() <= 1.0)
        });
    if same {
        spike.log.line("page", "card layout matches the hit test");
    } else {
        spike
            .log
            .line("error", format!("card layout mismatch: page={rects:?}"));
    }
}

#[tauri::command]
fn spike_log(tag: String, msg: String, spike: tauri::State<'_, Arc<Spike>>) {
    spike.log.line(&format!("page:{tag}"), msg);
}

#[tauri::command]
fn spike_info(app: AppHandle, spike: tauri::State<'_, Arc<Spike>>) -> serde_json::Value {
    serde_json::json!({
        "version": app.package_info().version.to_string(),
        "layout": layout_json(&spike.state.lock().unwrap().placed),
    })
}

fn primary_screen(win: &WebviewWindow, all: &[Screen]) -> Option<Screen> {
    win.primary_monitor()
        .ok()
        .flatten()
        .map(|m| to_screen(&m))
        .or_else(|| all.first().copied())
}

/// Puts the collapsed window at `anchor`. The move comes first because it can change the
/// window's display scale, which decides its size.
fn move_anchor(app: &AppHandle, win: &WebviewWindow, spike: &Spike, anchor: Point) {
    let _ = win.set_position(PhysicalPosition::new(anchor.x, anchor.y));
    {
        let mut st = spike.state.lock().unwrap();
        st.anchor = anchor;
        // Forces `apply` to place the window again.
        st.placed.window = Rect::default();
    }
    apply(app, spike, false, "position");
}

fn reset_position(app: &AppHandle, spike: &Spike) {
    let Some(win) = app.get_webview_window("pet") else {
        return;
    };
    let Some(primary) = primary_screen(&win, &screens(&win)) else {
        return;
    };
    apply(app, spike, false, "reset");
    let anchor = logic::default_anchor(spike.sprite, &primary);
    move_anchor(app, &win, spike, anchor);
    save_anchor(spike, anchor);
}

fn build_tray(app: &AppHandle, spike: Arc<Spike>) -> tauri::Result<()> {
    let pin = CheckMenuItem::with_id(
        app,
        "pin",
        "카드·정보 패널 계속 펼치기",
        true,
        false,
        None::<&str>,
    )?;
    let settings = MenuItem::with_id(app, "trial", "일정 및 AI 설정", true, None::<&str>)?;
    let open_log = MenuItem::with_id(app, "log", "로그 폴더 열기", true, None::<&str>)?;
    let reset = MenuItem::with_id(app, "reset", "위치 초기화", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&settings, &pin, &open_log, &reset, &sep, &quit])?;
    let mut tray = TrayIconBuilder::with_id("spike")
        .tooltip("안도미 스파이크 S1/S2")
        .menu(&menu);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    let pin_item = pin.clone();
    tray.on_menu_event(move |app, event| match event.id().as_ref() {
        "trial" => trial::show(app),
        "pin" => {
            let on = pin_item.is_checked().unwrap_or(false);
            spike.pinned.store(on, Ordering::SeqCst);
            spike.log.line("tray", format!("pin panel = {on}"));
            if on {
                apply(app, &spike, true, "pin");
            }
        }
        "log" => {
            if let Some(dir) = spike.log.path.as_ref().and_then(|p| p.parent()) {
                let _ = std::process::Command::new("explorer").arg(dir).spawn();
            }
        }
        "reset" => reset_position(app, &spike),
        "quit" => {
            trial::clear(app);
            spike.log.line("app", "quit from tray");
            app.exit(0);
        }
        _ => {}
    })
    .build(app)?;
    Ok(())
}

fn main() {
    let (mask, size) = hitmask::load(SPRITES_JSON, POSE).expect("sprites.json hit mask");
    let sprite = (size.width, size.height);

    tauri::Builder::default()
        .manage(trial::Trial::default())
        .manage(trial_ai::AiState::default())
        .on_window_event(trial::cleanup)
        .invoke_handler(tauri::generate_handler![
            trial::trial_status,
            trial::trial_create,
            trial::trial_lock,
            trial::trial_unlock,
            trial::trial_add,
            trial::trial_export,
            trial::trial_import,
            trial_ai::exaone_key_status,
            trial_ai::exaone_key_save,
            trial_ai::exaone_key_delete,
            trial_ai::exaone_test,
            spike_begin_move,
            spike_layout,
            spike_log,
            spike_info
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let log_dir = handle
                .path()
                .document_dir()
                .ok()
                .map(|d| d.join("AndomiSpike"));
            let state_path = handle
                .path()
                .app_local_data_dir()
                .ok()
                .map(|d| d.join("spike-position.json"));
            let spike = Arc::new(Spike {
                mask,
                sprite,
                state: Mutex::new(State {
                    anchor: Point::default(),
                    placed: logic::collapsed(Point::default(), sprite, 1.0),
                    drag: Drag::Idle,
                    relayout: None,
                    unsaved: None,
                    last_over_log: None,
                }),
                pinned: AtomicBool::new(false),
                passthrough: AtomicBool::new(false),
                state_path,
                log: Logger::open(log_dir),
            });
            app.manage(spike.clone());

            let win = app
                .get_webview_window("pet")
                .expect("pet window is declared in tauri.conf.json");
            spike.log.line(
                "app",
                format!(
                    "start v{} webview2={} pose={POSE} sprite={}x{} mask={}x{} opaque_cells={}",
                    handle.package_info().version,
                    tauri::webview_version().unwrap_or_else(|e| format!("unknown ({e})")),
                    sprite.0,
                    sprite.1,
                    spike.mask.width,
                    spike.mask.height,
                    spike.mask.opaque_cells()
                ),
            );
            let all = screens(&win);
            for (i, m) in all.iter().enumerate() {
                let (b, w) = (m.bounds, m.work);
                spike.log.line(
                    "app",
                    format!(
                        "monitor {i}: ({},{}) {}x{} work=({},{}) {}x{} scale={}",
                        b.x, b.y, b.w, b.h, w.x, w.y, w.w, w.h, m.scale
                    ),
                );
            }

            let saved = spike
                .state_path
                .as_ref()
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|b| serde_json::from_slice::<Point>(&b).ok());
            let anchor = match primary_screen(&win, &all) {
                Some(primary) => logic::restore(saved, sprite, &all, &primary),
                None => Point { x: 100, y: 100 },
            };
            move_anchor(&handle, &win, &spike, anchor);
            let _ = win.show();

            let ev_spike = spike.clone();
            let ev_app = handle.clone();
            win.on_window_event(move |e| on_window_event(&ev_app, &ev_spike, e));

            #[cfg(windows)]
            install_drops(&handle, &win, &spike)?;
            build_tray(&handle, spike.clone())?;

            std::thread::Builder::new()
                .name("hit-test".into())
                .spawn(move || poll_loop(handle, spike))?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the S1/S2 spike");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_text_has_no_names_or_folders() {
        let files = [
            "C:/Users/hong/a b.PDF",
            "C:/Users/hong/c.pdf",
            "C:/Users/hong/memo",
            "C:/Users/hong/x.홍길동",
        ]
        .map(PathBuf::from);
        assert_eq!(describe_files(&files), "4 (no extension 1, other 1, pdf 2)");
    }
}
