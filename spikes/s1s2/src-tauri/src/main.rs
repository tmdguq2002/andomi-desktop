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

mod hitmask;
mod logger;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{
    AppHandle, DragDropEvent, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow,
    WindowEvent,
};

use hitmask::HitMask;
use logger::Logger;

const POSE: &str = "turn-front";
const SPRITES_JSON: &str = include_str!("../../../../apps/desktop/src/assets/sprites/sprites.json");

/// Expanded layout (logical px): info panel + card row above the sprite.
const EXPANDED_WIDTH: f64 = 481.0;
const EXPANDED_TOP: f64 = 206.0;

const POLL_NEAR: Duration = Duration::from_millis(33); // ~30 Hz (§4.3)
const POLL_FAR: Duration = Duration::from_millis(250); // 4 Hz outside the window
const HOVER_OPEN: Duration = Duration::from_millis(300);
const LEAVE_CLOSE: Duration = Duration::from_millis(1200);

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct Layout {
    width: f64,
    height: f64,
    sprite_x: f64,
    sprite_y: f64,
}

#[derive(Debug, Clone, Copy, Default)]
struct Geom {
    /// Physical screen position of the window's top-left corner.
    x: f64,
    y: f64,
    /// Physical size.
    w: f64,
    h: f64,
    scale: f64,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
struct SavedPos {
    /// Physical screen position of the sprite's top-left corner.
    x: f64,
    y: f64,
}

struct Spike {
    mask: HitMask,
    sprite_w: f64,
    sprite_h: f64,
    geom: Mutex<Geom>,
    /// Extra hit rectangles (panel, cards) reported by the page, logical px.
    extra: Mutex<Vec<Rect>>,
    expanded: AtomicBool,
    pinned: AtomicBool,
    dragging: AtomicBool,
    passthrough: AtomicBool,
    pos_dirty: Mutex<Option<Instant>>,
    last_over_log: Mutex<Option<Instant>>,
    state_path: Option<PathBuf>,
    log: Logger,
}

impl Spike {
    fn layout(&self, expanded: bool) -> Layout {
        if expanded {
            Layout {
                width: EXPANDED_WIDTH,
                height: EXPANDED_TOP + self.sprite_h,
                sprite_x: (EXPANDED_WIDTH - self.sprite_w) / 2.0,
                sprite_y: EXPANDED_TOP,
            }
        } else {
            Layout {
                width: self.sprite_w,
                height: self.sprite_h,
                sprite_x: 0.0,
                sprite_y: 0.0,
            }
        }
    }

    fn geom(&self) -> Geom {
        *self.geom.lock().unwrap()
    }

    /// Sprite top-left in physical screen coordinates.
    fn sprite_screen_pos(&self) -> SavedPos {
        let g = self.geom();
        let l = self.layout(self.expanded.load(Ordering::SeqCst));
        SavedPos {
            x: g.x + l.sprite_x * g.scale,
            y: g.y + l.sprite_y * g.scale,
        }
    }
}

#[cfg(windows)]
fn cursor_pos(_app: &AppHandle) -> Option<(f64, f64)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: GetCursorPos only writes the POINT we pass.
    let ok = unsafe { GetCursorPos(&mut p) };
    (ok != 0).then_some((p.x as f64, p.y as f64))
}

#[cfg(not(windows))]
fn cursor_pos(app: &AppHandle) -> Option<(f64, f64)> {
    app.cursor_position().ok().map(|p| (p.x, p.y))
}

/// Moves and resizes in one step so the character does not jump while the window grows.
#[cfg(windows)]
fn place_window(win: &WebviewWindow, x: i32, y: i32, w: i32, h: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
    if let Ok(hwnd) = win.hwnd() {
        // SAFETY: hwnd is our own live top-level window.
        unsafe {
            SetWindowPos(
                hwnd.0 as _,
                std::ptr::null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        return;
    }
    let _ = win.set_size(tauri::PhysicalSize::new(w as u32, h as u32));
    let _ = win.set_position(PhysicalPosition::new(x, y));
}

#[cfg(not(windows))]
fn place_window(win: &WebviewWindow, x: i32, y: i32, w: i32, h: i32) {
    let _ = win.set_size(tauri::PhysicalSize::new(w as u32, h as u32));
    let _ = win.set_position(PhysicalPosition::new(x, y));
}

/// Grows or shrinks the window while keeping the sprite at the same screen position.
fn set_expanded(app: &AppHandle, spike: &Spike, on: bool, reason: &str) {
    let Some(win) = app.get_webview_window("pet") else {
        return;
    };
    let was = spike.expanded.swap(on, Ordering::SeqCst);
    if was == on {
        return;
    }
    let old = spike.layout(was);
    let new = spike.layout(on);
    if !on {
        spike.extra.lock().unwrap().clear();
    }
    let (x, y, w, h) = {
        let mut g = spike.geom.lock().unwrap();
        g.x = (g.x + (old.sprite_x - new.sprite_x) * g.scale).round();
        g.y = (g.y + (old.sprite_y - new.sprite_y) * g.scale).round();
        g.w = (new.width * g.scale).round();
        g.h = (new.height * g.scale).round();
        (g.x as i32, g.y as i32, g.w as i32, g.h as i32)
    };
    place_window(&win, x, y, w, h);
    spike.log.line(
        "mode",
        format!(
            "{} ({reason}) window=({x},{y}) {w}x{h}px",
            if on { "expanded" } else { "collapsed" }
        ),
    );
    let _ = app.emit(
        "spike://mode",
        serde_json::json!({ "expanded": on, "reason": reason, "layout": new }),
    );
}

fn poll_loop(app: AppHandle, spike: Arc<Spike>) {
    let mut hover_since: Option<Instant> = None;
    let mut outside_since: Option<Instant> = None;
    let mut last_status = Instant::now();
    loop {
        let Some(win) = app.get_webview_window("pet") else {
            std::thread::sleep(POLL_FAR);
            continue;
        };
        let Some((cx, cy)) = cursor_pos(&app) else {
            std::thread::sleep(POLL_FAR);
            continue;
        };
        let g = spike.geom();
        if g.scale <= 0.0 {
            std::thread::sleep(POLL_FAR);
            continue;
        }
        let expanded = spike.expanded.load(Ordering::SeqCst);
        let lay = spike.layout(expanded);
        let inside = cx >= g.x && cy >= g.y && cx < g.x + g.w && cy < g.y + g.h;
        let lx = (cx - g.x) / g.scale;
        let ly = (cy - g.y) / g.scale;
        let on_sprite = inside && spike.mask.hit(lx - lay.sprite_x, ly - lay.sprite_y);
        let on_extra = inside
            && expanded
            && spike
                .extra
                .lock()
                .unwrap()
                .iter()
                .any(|r| r.contains(lx, ly));
        let hit = on_sprite || on_extra;

        let want_passthrough = !hit;
        if spike.passthrough.load(Ordering::SeqCst) != want_passthrough {
            let _ = win.set_ignore_cursor_events(want_passthrough);
            spike.passthrough.store(want_passthrough, Ordering::SeqCst);
            spike.log.line(
                "hit",
                format!(
                    "click-through {} at local=({lx:.1},{ly:.1}) screen=({cx},{cy}) on_sprite={on_sprite} on_card_or_panel={on_extra} dragging={}",
                    if want_passthrough { "ON" } else { "OFF" },
                    spike.dragging.load(Ordering::SeqCst)
                ),
            );
        }

        let now = Instant::now();
        if on_sprite && !expanded {
            let since = *hover_since.get_or_insert(now);
            if now - since >= HOVER_OPEN {
                set_expanded(&app, &spike, true, "hover");
                hover_since = None;
            }
        } else {
            hover_since = None;
        }

        let dragging = spike.dragging.load(Ordering::SeqCst);
        if expanded && !spike.pinned.load(Ordering::SeqCst) && !dragging && !hit {
            let since = *outside_since.get_or_insert(now);
            if now - since >= LEAVE_CLOSE {
                set_expanded(&app, &spike, false, "leave");
                outside_since = None;
            }
        } else {
            outside_since = None;
        }

        if expanded && inside && now - last_status >= Duration::from_millis(100) {
            last_status = now;
            let _ = app.emit(
                "spike://status",
                serde_json::json!({
                    "screenX": cx, "screenY": cy, "x": lx, "y": ly, "scale": g.scale,
                    "onSprite": on_sprite, "hit": hit,
                    "passthrough": spike.passthrough.load(Ordering::SeqCst),
                }),
            );
        }

        save_position_if_idle(&spike);

        std::thread::sleep(if inside || expanded {
            POLL_NEAR
        } else {
            POLL_FAR
        });
    }
}

fn save_position_if_idle(spike: &Spike) {
    let mut dirty = spike.pos_dirty.lock().unwrap();
    let Some(t) = *dirty else { return };
    if t.elapsed() < Duration::from_millis(500) {
        return;
    }
    *dirty = None;
    drop(dirty);
    if let Some(path) = &spike.state_path {
        let pos = spike.sprite_screen_pos();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, serde_json::to_vec(&pos).unwrap_or_default());
        spike.log.line(
            "move",
            format!("saved sprite position ({}, {})", pos.x, pos.y),
        );
    }
}

fn report_drag(
    app: &AppHandle,
    spike: &Spike,
    phase: &str,
    paths: Option<&[PathBuf]>,
    phys: PhysicalPosition<f64>,
    shift: (f64, f64),
) {
    let g = spike.geom();
    let x = phys.x / g.scale + shift.0;
    let y = phys.y / g.scale + shift.1;
    let cursor = cursor_pos(app);
    let (cur_x, cur_y) = cursor
        .map(|(cx, cy)| ((cx - g.x) / g.scale, (cy - g.y) / g.scale))
        .unwrap_or((f64::NAN, f64::NAN));
    let names: Option<Vec<String>> = paths.map(|ps| {
        ps.iter()
            .map(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.to_string_lossy().into_owned())
            })
            .collect()
    });

    let log_it = phase != "over" || {
        let mut last = spike.last_over_log.lock().unwrap();
        let due = last.is_none_or(|t| t.elapsed() >= Duration::from_millis(100));
        if due {
            *last = Some(Instant::now());
        }
        due
    };
    if log_it {
        spike.log.line(
            "drag",
            format!(
                "{phase} event_phys=({:.1},{:.1}) scale={} logical=({x:.1},{y:.1}) cursor_logical=({cur_x:.1},{cur_y:.1}) diff=({:.1},{:.1}){}",
                phys.x,
                phys.y,
                g.scale,
                x - cur_x,
                y - cur_y,
                names
                    .as_ref()
                    .map(|n| format!(" files={} {:?}", n.len(), n))
                    .unwrap_or_default()
            ),
        );
    }
    let _ = app.emit(
        "spike://drag",
        serde_json::json!({
            "phase": phase, "x": x, "y": y, "physX": phys.x, "physY": phys.y,
            "scale": g.scale, "cursorX": cur_x, "cursorY": cur_y,
            "files": names,
        }),
    );
}

fn on_window_event(app: &AppHandle, spike: &Spike, event: &WindowEvent) {
    match event {
        WindowEvent::Moved(p) => {
            {
                let mut g = spike.geom.lock().unwrap();
                g.x = p.x as f64;
                g.y = p.y as f64;
            }
            *spike.pos_dirty.lock().unwrap() = Some(Instant::now());
        }
        WindowEvent::Resized(s) => {
            let mut g = spike.geom.lock().unwrap();
            g.w = s.width as f64;
            g.h = s.height as f64;
        }
        WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
            spike.geom.lock().unwrap().scale = *scale_factor;
            spike
                .log
                .line("dpi", format!("scale factor changed to {scale_factor}"));
            let _ = app.emit("spike://scale", *scale_factor);
        }
        WindowEvent::DragDrop(ev) => match ev {
            DragDropEvent::Enter { paths, position } => {
                spike.dragging.store(true, Ordering::SeqCst);
                let before = spike.layout(spike.expanded.load(Ordering::SeqCst));
                set_expanded(app, spike, true, "drag-enter");
                let after = spike.layout(true);
                // `position` is relative to the window before it grew.
                let shift = (
                    after.sprite_x - before.sprite_x,
                    after.sprite_y - before.sprite_y,
                );
                report_drag(app, spike, "enter", Some(paths), *position, shift);
            }
            DragDropEvent::Over { position } => {
                report_drag(app, spike, "over", None, *position, (0.0, 0.0));
            }
            DragDropEvent::Drop { paths, position } => {
                spike.dragging.store(false, Ordering::SeqCst);
                report_drag(app, spike, "drop", Some(paths), *position, (0.0, 0.0));
            }
            DragDropEvent::Leave => {
                spike.dragging.store(false, Ordering::SeqCst);
                spike.log.line("drag", "leave");
                let _ = app.emit("spike://drag", serde_json::json!({ "phase": "leave" }));
            }
            _ => {}
        },
        _ => {}
    }
}

#[tauri::command]
fn spike_regions(rects: Vec<Rect>, spike: tauri::State<'_, Arc<Spike>>) {
    if spike.expanded.load(Ordering::SeqCst) {
        *spike.extra.lock().unwrap() = rects;
    }
}

#[tauri::command]
fn spike_log(tag: String, msg: String, spike: tauri::State<'_, Arc<Spike>>) {
    spike.log.line(&format!("page:{tag}"), msg);
}

#[tauri::command]
fn spike_info(app: AppHandle, spike: tauri::State<'_, Arc<Spike>>) -> serde_json::Value {
    let g = spike.geom();
    serde_json::json!({
        "version": app.package_info().version.to_string(),
        "scale": g.scale,
        "webview2": tauri::webview_version().unwrap_or_else(|e| format!("unknown ({e})")),
        "logPath": spike.log.path.as_ref().map(|p| p.display().to_string()),
        "expanded": spike.expanded.load(Ordering::SeqCst),
        "layout": spike.layout(spike.expanded.load(Ordering::SeqCst)),
        "pose": POSE,
    })
}

fn describe_monitors(win: &WebviewWindow) -> String {
    win.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            format!(
                "{} pos=({},{}) size={}x{} scale={}",
                m.name().cloned().unwrap_or_default(),
                m.position().x,
                m.position().y,
                m.size().width,
                m.size().height,
                m.scale_factor()
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Sprite position to start at: saved one if it is still on a monitor, else bottom-right
/// of the primary monitor.
fn initial_sprite_pos(win: &WebviewWindow, spike: &Spike) -> (f64, f64) {
    let monitors = win.available_monitors().unwrap_or_default();
    if let Some(saved) = spike
        .state_path
        .as_ref()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<SavedPos>(&b).ok())
    {
        let visible = monitors.iter().any(|m| {
            let (mx, my) = (m.position().x as f64, m.position().y as f64);
            let (mw, mh) = (m.size().width as f64, m.size().height as f64);
            saved.x >= mx && saved.y >= my && saved.x + 20.0 < mx + mw && saved.y + 20.0 < my + mh
        });
        if visible {
            return (saved.x, saved.y);
        }
        spike
            .log
            .line("move", "saved position is off-screen, using default");
    }
    let m = win
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| monitors.into_iter().next());
    match m {
        Some(m) => {
            let s = m.scale_factor();
            (
                m.position().x as f64 + m.size().width as f64 - (spike.sprite_w + 48.0) * s,
                m.position().y as f64 + m.size().height as f64 - (spike.sprite_h + 72.0) * s,
            )
        }
        None => (100.0, 100.0),
    }
}

fn reset_position(app: &AppHandle, spike: &Spike) {
    if let Some(p) = &spike.state_path {
        let _ = std::fs::remove_file(p);
    }
    if let Some(win) = app.get_webview_window("pet") {
        set_expanded(app, spike, false, "reset");
        let (x, y) = initial_sprite_pos(&win, spike);
        let _ = win.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
        spike
            .log
            .line("move", format!("position reset to ({x}, {y})"));
    }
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
    let open_log = MenuItem::with_id(app, "log", "로그 폴더 열기", true, None::<&str>)?;
    let reset = MenuItem::with_id(app, "reset", "위치 초기화", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&pin, &open_log, &reset, &sep, &quit])?;
    let mut tray = TrayIconBuilder::with_id("spike")
        .tooltip("안도미 스파이크 S1/S2")
        .menu(&menu);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    let pin_item = pin.clone();
    tray.on_menu_event(move |app, event| match event.id().as_ref() {
        "pin" => {
            let on = pin_item.is_checked().unwrap_or(false);
            spike.pinned.store(on, Ordering::SeqCst);
            spike.log.line("tray", format!("pin panel = {on}"));
            if on {
                set_expanded(app, &spike, true, "pin");
            }
        }
        "log" => {
            if let Some(dir) = spike.log.path.as_ref().and_then(|p| p.parent()) {
                let _ = std::process::Command::new("explorer").arg(dir).spawn();
            }
        }
        "reset" => reset_position(app, &spike),
        "quit" => {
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

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            spike_regions,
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
                sprite_w: size.width,
                sprite_h: size.height,
                geom: Mutex::new(Geom::default()),
                extra: Mutex::new(Vec::new()),
                expanded: AtomicBool::new(false),
                pinned: AtomicBool::new(false),
                dragging: AtomicBool::new(false),
                passthrough: AtomicBool::new(false),
                pos_dirty: Mutex::new(None),
                last_over_log: Mutex::new(None),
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
                    size.width,
                    size.height,
                    spike.mask.width,
                    spike.mask.height,
                    spike.mask.opaque_cells()
                ),
            );
            spike
                .log
                .line("app", format!("monitors: {}", describe_monitors(&win)));

            let (sx, sy) = initial_sprite_pos(&win, &spike);
            let _ = win.set_size(LogicalSize::new(size.width, size.height));
            let _ = win.set_position(PhysicalPosition::new(sx.round() as i32, sy.round() as i32));
            {
                let mut g = spike.geom.lock().unwrap();
                g.scale = win.scale_factor().unwrap_or(1.0);
                if let Ok(p) = win.outer_position() {
                    g.x = p.x as f64;
                    g.y = p.y as f64;
                }
                if let Ok(s) = win.inner_size() {
                    g.w = s.width as f64;
                    g.h = s.height as f64;
                }
                spike.log.line(
                    "app",
                    format!(
                        "window at ({},{}) {}x{}px scale={}",
                        g.x, g.y, g.w, g.h, g.scale
                    ),
                );
            }
            let _ = win.show();

            let ev_spike = spike.clone();
            let ev_app = handle.clone();
            win.on_window_event(move |e| on_window_event(&ev_app, &ev_spike, e));

            build_tray(&handle, spike.clone())?;

            let poll_spike = spike.clone();
            std::thread::Builder::new()
                .name("hit-test".into())
                .spawn(move || poll_loop(handle, poll_spike))?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the S1/S2 spike");
}
