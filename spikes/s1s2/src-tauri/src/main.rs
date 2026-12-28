// Release builds must not open a console window next to the pet.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Click the pet to open the local menu. Only the opaque sprite receives mouse
//! input. The pet and the menu are separate windows, so opening the menu never
//! changes the pet's physical position.

mod account;
mod ai_http;
mod assist;
mod docs_helper;
mod hitmask;
mod logger;
mod logic;
mod prefs;
mod trial;
mod trial_ai;
mod trial_store;
mod update;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewWindow, WindowEvent};

use hitmask::HitMask;
use logger::Logger;
use logic::{Placement, Point, Rect, Screen};

const POSE: &str = "turn-front";
const SPRITES_JSON: &str = include_str!("../../../../apps/desktop/src/assets/sprites/sprites.json");

/// Wait after failing to read the cursor (lock screen, UAC prompt).
const RETRY: Duration = Duration::from_millis(250);
const SETTLE: Duration = Duration::from_millis(300);

struct State {
    /// Sprite top-left on screen, physical px. Only the user, a reset or startup changes it.
    anchor: Point,
    placed: Placement,
    /// Display scale changed: place the window again once the mouse is released.
    relayout: Option<Instant>,
    /// Anchor not yet written to disk.
    unsaved: Option<Instant>,
}

struct Spike {
    mask: HitMask,
    sprite: (f64, f64),
    state: Mutex<State>,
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
        GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_LBUTTON, VK_RBUTTON,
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

/// Resize for the current display scale. No window calls while holding the mutex.
fn apply(app: &AppHandle, spike: &Spike, reason: &str) {
    let Some(win) = app.get_webview_window("pet") else {
        return;
    };
    let scale = win.scale_factor().unwrap_or(1.0);
    let placed = {
        let mut st = spike.state.lock().unwrap();
        let next = logic::collapsed(st.anchor, spike.sprite, scale);
        if next == st.placed {
            return;
        }
        st.placed = next;
        next
    };
    native::place(&win, placed.window);
    trial::follow(app);
    let w = placed.window;
    spike.log.line(
        "mode",
        format!(
            "collapsed ({reason}) sprite=({},{}) window=({},{}) {}x{}px scale={scale}",
            w.x, w.y, w.x, w.y, w.w, w.h
        ),
    );
}

fn poll_loop(app: AppHandle, spike: Arc<Spike>) {
    let Some(win) = app.get_webview_window("pet") else {
        return;
    };
    let mut released_since = Some(Instant::now());
    let mut hold_pet = false;
    let mut logged_hit = None;
    let mut suspended = false;
    // Starting the app counts as input. Otherwise a session that was already
    // idle at launch would dispose the startup bubble while it is being built.
    let started = Instant::now();
    loop {
        let cursor = native::cursor(&app);
        let idle = native::idle_for().min(started.elapsed());
        if cursor.is_none() || idle >= Duration::from_secs(300) {
            if !suspended {
                // Disposes the shared session and closes the bubble and the calendar.
                trial::clear(&app);
                suspended = true;
            }
        } else {
            suspended = false;
        }
        let Some(cursor) = cursor else {
            std::thread::sleep(RETRY);
            continue;
        };
        let (placed, relayout) = {
            let st = spike.state.lock().unwrap();
            (st.placed, st.relayout)
        };
        let inside = placed.window.contains(cursor);
        let (sx, sy) = placed.sprite_local(cursor);
        let hit = inside && spike.mask.hit(sx, sy);
        let down = native::mouse_down();
        if !down {
            hold_pet = false;
            released_since.get_or_insert_with(Instant::now);
        } else if released_since.take().is_some() {
            // Keep the mouse captured through the movement threshold.
            hold_pet = hit;
        }
        let takes = hold_pet || hit;
        if spike.passthrough.load(Ordering::SeqCst) == takes
            && win.set_ignore_cursor_events(!takes).is_ok()
        {
            spike.passthrough.store(!takes, Ordering::SeqCst);
        }
        if logged_hit != Some(hit) {
            logged_hit = Some(hit);
            spike.log.line(
                "hit",
                if hit {
                    "click-through OFF"
                } else {
                    "click-through ON"
                },
            );
        }

        let settled = released_since.is_some_and(|t| t.elapsed() >= SETTLE);
        if settled && relayout.is_some_and(|t| t.elapsed() >= SETTLE) {
            spike.state.lock().unwrap().relayout = None;
            let (a, s) = (app.clone(), spike.clone());
            let _ = app.run_on_main_thread(move || relayout_now(&a, &s));
        }

        save_anchor_if_idle(&spike);

        std::thread::sleep(logic::poll_interval(inside || down, idle));
    }
}

/// Windows resized the window for a new display scale; put it back around the anchor.
fn relayout_now(app: &AppHandle, spike: &Spike) {
    let Some(win) = app.get_webview_window("pet") else {
        return;
    };
    if let Some(r) = native::window_rect(&win) {
        spike.state.lock().unwrap().placed.window = r;
    }
    apply(app, spike, "dpi");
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
            let origin = Point { x: r.x, y: r.y };
            if st.anchor != origin {
                st.anchor = origin;
                st.unsaved = Some(Instant::now());
            }
            drop(st);
            trial::follow(app);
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
            trial::follow(app);
        }
        _ => {}
    }
}

#[tauri::command]
fn trial_show(app: AppHandle, win: WebviewWindow, spike: tauri::State<'_, Arc<Spike>>) {
    if win.label() == "pet" {
        spike.log.line("pet", "click");
        trial::show(&app);
    }
}

#[tauri::command]
fn spike_begin_move(win: WebviewWindow, spike: tauri::State<'_, Arc<Spike>>) {
    if win.label() != "pet" {
        return;
    }
    // A quick click is already over; starting a move now would glue the window to the cursor.
    if native::mouse_down() {
        if let Err(e) = win.start_dragging() {
            spike.log.line("error", format!("start_dragging: {e}"));
        }
    }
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
    apply(app, spike, "position");
}

fn reset_position(app: &AppHandle, spike: &Spike) {
    let Some(win) = app.get_webview_window("pet") else {
        return;
    };
    let Some(primary) = primary_screen(&win, &screens(&win)) else {
        return;
    };
    let anchor = logic::default_anchor(spike.sprite, &primary);
    move_anchor(app, &win, spike, anchor);
    save_anchor(spike, anchor);
}

fn build_tray(app: &AppHandle, spike: Arc<Spike>) -> tauri::Result<()> {
    let settings = MenuItem::with_id(app, "trial", "안도미 메뉴 열기", true, None::<&str>)?;
    let open_log = MenuItem::with_id(app, "log", "로그 폴더 열기", true, None::<&str>)?;
    let reset = MenuItem::with_id(app, "reset", "위치 초기화", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&settings, &open_log, &reset, &sep, &quit])?;
    let mut tray = TrayIconBuilder::with_id("spike")
        .tooltip("안도미")
        .menu(&menu);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(move |app, event| match event.id().as_ref() {
        "trial" => trial::show(app),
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
        .manage(docs_helper::Panel::default())
        .manage(trial::Trial::default())
        .manage(trial_ai::AiState::default())
        .on_window_event(trial::cleanup)
        .register_uri_scheme_protocol("studio", docs_helper::studio::serve)
        .invoke_handler(docs_helper::studio::guard(tauri::generate_handler![
            docs_helper::docs_show,
            docs_helper::docs_status,
            docs_helper::docs_check,
            docs_helper::docs_polish_targets,
            docs_helper::docs_paragraph,
            docs_helper::docs_rules,
            docs_helper::docs_create,
            docs_helper::docs_file_open,
            docs_helper::docs_file_save,
            docs_helper::docs_file_close,
            docs_helper::docs_ai_consent,
            docs_helper::docs_chat,
            docs_helper::docs_draft,
            docs_helper::docs_draft_view,
            docs_helper::docs_live_warm,
            docs_helper::docs_ai_send,
            docs_helper::docs_ai_cancel,
            docs_helper::docs_close,
            trial::trial_bubble,
            trial::trial_close,
            trial::trial_status,
            trial::trial_create,
            trial::trial_lock,
            trial::trial_unlock,
            trial::trial_add,
            update::update_check,
            update::update_install,
            trial::schedule_complete,
            trial::trial_export,
            trial::trial_import,
            trial::calendar_show,
            trial::calendar_status,
            trial::calendar_add,
            trial::calendar_lock,
            trial::reminder_get,
            trial::reminder_test,
            trial::reminder_status,
            trial::reminder_set,
            trial::reminder_ready,
            trial::reminder_finish,
            trial_ai::ai_consent_status,
            trial_ai::ai_consent_save,
            trial_ai::ai_provider,
            account::chatgpt_connected,
            account::chatgpt_diagnose,
            account::account_action,
            account::account_cancel,
            trial_ai::exaone_key_status,
            trial_ai::exaone_key_save,
            trial_ai::exaone_key_delete,
            trial_ai::exaone_test,
            trial_ai::exaone_open_guide,
            trial_ai::exaone_schedule,
            spike_begin_move,
            trial_show
        ]))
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
                    relayout: None,
                    unsaved: None,
                }),
                passthrough: AtomicBool::new(false),
                state_path,
                log: Logger::open(log_dir),
            });
            app.manage(spike.clone());
            app.manage(prefs::Settings::open(
                handle
                    .path()
                    .app_local_data_dir()
                    .ok()
                    .map(|d| d.join("settings.json")),
            ));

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

            build_tray(&handle, spike.clone())?;
            trial::restore_reminders(&handle);
            trial::show(&handle);

            let reminders = handle.clone();
            std::thread::Builder::new()
                .name("reminders".into())
                .spawn(move || loop {
                    trial::remind(&reminders);
                    std::thread::sleep(Duration::from_secs(15));
                })?;

            std::thread::Builder::new()
                .name("hit-test".into())
                .spawn(move || poll_loop(handle, spike))?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the S1/S2 spike");
}
