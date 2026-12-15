//! Pure decision code for the spike: window placement, card hit test, position restore and
//! the drag session. No Tauri or Win32 calls, so every display
//! scale can be unit tested in CI.
//!
//! The reference point is always the sprite's physical screen position (`anchor`). Window
//! rectangles are derived from it and never the other way round, so opening and closing the
//! menu cannot accumulate rounding errors.

use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// Physical px rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.y >= self.y && p.x < self.right() && p.y < self.bottom()
    }
    fn union(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect::new(
            x,
            y,
            self.right().max(o.right()) - x,
            self.bottom().max(o.bottom()) - y,
        )
    }
    fn distance_sq(&self, p: Point) -> i64 {
        let dx = (self.x - p.x).max(p.x - (self.right() - 1)).max(0) as i64;
        let dy = (self.y - p.y).max(p.y - (self.bottom() - 1)).max(0) as i64;
        dx * dx + dy * dy
    }
}

/// Logical px rectangle inside the menu block.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl LRect {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub bounds: Rect,
    /// `bounds` minus the taskbar.
    pub work: Rect,
    pub scale: f64,
}

// Menu block (info panel + card row), logical px. Must match `#menu` in spike.css; the page
// reports its real layout and the core logs any mismatch.
pub const MENU_W: f64 = 480.0;
pub const MENU_H: f64 = 200.0;
const MENU_GAP: f64 = 6.0;
pub const PANEL: LRect = LRect {
    x: 8.0,
    y: 4.0,
    w: 464.0,
    h: 62.0,
};
pub const CARDS: [&str; 4] = ["bg-remove", "pdf-merge", "pdf-split", "face-blur"];

pub fn card_rect(i: usize) -> LRect {
    LRect {
        x: 8.0 + 118.0 * i as f64,
        y: 72.0,
        w: 110.0,
        h: 124.0,
    }
}

/// Card under a menu-local logical point.
pub fn card_at(x: f64, y: f64) -> Option<&'static str> {
    (0..CARDS.len())
        .find(|&i| card_rect(i).contains(x, y))
        .map(|i| CARDS[i])
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub window: Rect,
    /// Sprite and menu offsets inside the window, physical px.
    pub sprite: Point,
    /// `None` while collapsed.
    pub menu: Option<Point>,
    pub scale: f64,
}

impl Placement {
    /// Window-local logical coordinates of a screen point.
    pub fn local(&self, p: Point) -> (f64, f64) {
        (
            (p.x - self.window.x) as f64 / self.scale,
            (p.y - self.window.y) as f64 / self.scale,
        )
    }
    pub fn sprite_local(&self, p: Point) -> (f64, f64) {
        (
            (p.x - self.window.x - self.sprite.x) as f64 / self.scale,
            (p.y - self.window.y - self.sprite.y) as f64 / self.scale,
        )
    }
    pub fn menu_local(&self, p: Point) -> Option<(f64, f64)> {
        let m = self.menu?;
        Some((
            (p.x - self.window.x - m.x) as f64 / self.scale,
            (p.y - self.window.y - m.y) as f64 / self.scale,
        ))
    }
    pub fn card(&self, p: Point) -> Option<&'static str> {
        let (x, y) = self.menu_local(p)?;
        card_at(x, y)
    }
    pub fn on_panel(&self, p: Point) -> bool {
        self.menu_local(p)
            .is_some_and(|(x, y)| PANEL.contains(x, y))
    }
}

fn px(logical: f64, scale: f64) -> i32 {
    (logical * scale).ceil() as i32
}

/// Keeps a span of length `len` starting at `v` inside `[lo, hi)`; `lo` wins if it is too long.
fn clamp_span(v: i32, len: i32, lo: i32, hi: i32) -> i32 {
    v.min(hi - len).max(lo)
}

pub fn collapsed(anchor: Point, sprite: (f64, f64), scale: f64) -> Placement {
    Placement {
        window: Rect::new(anchor.x, anchor.y, px(sprite.0, scale), px(sprite.1, scale)),
        sprite: Point::default(),
        menu: None,
        scale,
    }
}

/// Opens the menu without moving the sprite. The menu goes above the sprite, below it if
/// there is no room, and is then clamped into the work area. On very small screens where
/// neither side fits it overlaps the sprite, because all four cards must stay reachable.
pub fn expanded(anchor: Point, sprite: (f64, f64), scale: f64, work: Rect) -> Placement {
    let s = collapsed(anchor, sprite, scale).window;
    let (mw, mh, gap) = (px(MENU_W, scale), px(MENU_H, scale), px(MENU_GAP, scale));
    let above = s.y - gap - mh;
    let below = s.bottom() + gap;
    let y = if above >= work.y {
        above
    } else if below + mh <= work.bottom() {
        below
    } else {
        above
    };
    let menu = Rect::new(
        clamp_span(s.x + (s.w - mw) / 2, mw, work.x, work.right()),
        clamp_span(y, mh, work.y, work.bottom()),
        mw,
        mh,
    );
    let window = s.union(&menu);
    Placement {
        window,
        sprite: Point {
            x: s.x - window.x,
            y: s.y - window.y,
        },
        menu: Some(Point {
            x: menu.x - window.x,
            y: menu.y - window.y,
        }),
        scale,
    }
}

/// Screen holding the sprite's centre, else the nearest one.
pub fn screen_for(
    anchor: Point,
    sprite: (f64, f64),
    scale: f64,
    screens: &[Screen],
) -> Option<Screen> {
    let s = collapsed(anchor, sprite, scale).window;
    let c = Point {
        x: s.x + s.w / 2,
        y: s.y + s.h / 2,
    };
    screens
        .iter()
        .min_by_key(|m| m.bounds.distance_sq(c))
        .copied()
}

/// Bottom-right of the work area.
pub fn default_anchor(sprite: (f64, f64), screen: &Screen) -> Point {
    let s = screen.scale;
    Point {
        x: screen.work.right() - px(sprite.0 + 48.0, s),
        y: screen.work.bottom() - px(sprite.1 + 24.0, s),
    }
}

/// Start position from the saved one. A position that is still on a screen is kept, pulled in
/// only as far as needed to show the whole sprite at that screen's current scale.
pub fn restore(
    saved: Option<Point>,
    sprite: (f64, f64),
    screens: &[Screen],
    primary: &Screen,
) -> Point {
    let Some(p) = saved else {
        return default_anchor(sprite, primary);
    };
    let Some(m) = screens.iter().find(|m| {
        let s = collapsed(p, sprite, m.scale).window;
        m.bounds.contains(Point {
            x: p.x + s.w / 2,
            y: p.y + s.h / 2,
        }) || m.bounds.contains(p)
    }) else {
        return default_anchor(sprite, primary);
    };
    let s = collapsed(p, sprite, m.scale).window;
    Point {
        x: clamp_span(p.x, s.w, m.bounds.x, m.bounds.right()),
        y: clamp_span(p.y, s.h, m.bounds.y, m.bounds.bottom()),
    }
}

/// File drag as seen by the pet window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Drag {
    #[default]
    Idle,
    /// The drag is over our window.
    Over,
    /// It left our window but the mouse button is still down, so it may come back.
    Away,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragInput {
    Enter,
    Over,
    Drop,
    Leave,
}

/// No Drop/Leave this long after the button went up means the event was lost.
const LOST_END: Duration = Duration::from_millis(500);

impl Drag {
    pub fn active(self) -> bool {
        self != Drag::Idle
    }

    pub fn on_event(self, ev: DragInput) -> Drag {
        match ev {
            DragInput::Enter | DragInput::Over => Drag::Over,
            DragInput::Drop => Drag::Idle,
            DragInput::Leave if self.active() => Drag::Away,
            DragInput::Leave => Drag::Idle,
        }
    }

    /// Ends the session when the drag finished elsewhere, was cancelled, or its end event
    /// never arrived. `released_for` is `None` while a mouse button is down.
    pub fn on_poll(self, released_for: Option<Duration>, escape: bool) -> Drag {
        match (self, released_for) {
            (Drag::Away, Some(_)) => Drag::Idle,
            (Drag::Away, None) if escape => Drag::Idle,
            (Drag::Over, Some(t)) if t >= LOST_END => Drag::Idle,
            _ => self,
        }
    }
}

/// Should the window take mouse input and drops at `cursor`, or let them through?
/// During a file drag the whole open window takes them: a file released in a gap between
/// cards must not land on the desktop underneath.
pub fn takes_input(p: &Placement, cursor: Point, on_sprite: bool, drag: Drag) -> bool {
    p.window.contains(cursor)
        && (on_sprite
            || p.card(cursor).is_some()
            || p.on_panel(cursor)
            || (drag.active() && p.menu.is_some()))
}

/// A held mouse button, where it was first seen down.
#[derive(Debug, Clone, Copy)]
pub struct Press {
    at: Point,
    outside: bool,
}

impl Press {
    pub fn new(at: Point, window: &Rect) -> Self {
        Self {
            at,
            outside: !window.contains(at),
        }
    }

    /// Something from elsewhere may be on its way to us. The window can then take input
    /// everywhere without stealing a click, because the button is already down.
    pub fn is_foreign_drag(&self, cursor: Point) -> bool {
        self.outside && cursor != self.at
    }
}

/// How long to wait before looking at the mouse again.
///
/// `engaged`: cursor over the window, menu open or a button held. `idle_for`: time since the
/// last mouse or keyboard input. A drag needs input first, so a PC nobody touches stays at
/// 4 Hz, while a new drag is noticed within 50 ms.
pub fn poll_interval(engaged: bool, idle_for: Duration) -> Duration {
    Duration::from_millis(if engaged {
        33 // ~30 Hz (architecture.md §4.3)
    } else if idle_for < Duration::from_secs(2) {
        50
    } else {
        250
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPRITE: (f64, f64) = (91.0, 129.0);
    const SCALES: [f64; 4] = [1.0, 1.25, 1.5, 1.75];

    /// Full HD primary, a screen at negative coordinates (left/above), and one to the right.
    fn screens(scale: f64) -> [Screen; 3] {
        let mk = |x, y, w, h| Screen {
            bounds: Rect::new(x, y, w, h),
            work: Rect::new(x, y, w, h - px(48.0, scale)),
            scale,
        };
        [
            mk(0, 0, 1920, 1080),
            mk(-2560, -360, 2560, 1440),
            mk(1920, 200, 1920, 1080),
        ]
    }

    fn corners(m: &Screen) -> [Point; 5] {
        let s = collapsed(Point::default(), SPRITE, m.scale).window;
        let (r, b) = (m.bounds.right() - s.w, m.bounds.bottom() - s.h);
        let (x, y) = (m.bounds.x, m.bounds.y);
        [
            Point { x, y },
            Point { x: r, y },
            Point { x, y: b },
            Point { x: r, y: b },
            default_anchor(SPRITE, m),
        ]
    }

    fn inside(outer: Rect, r: Rect) -> bool {
        r.x >= outer.x
            && r.y >= outer.y
            && r.right() <= outer.right()
            && r.bottom() <= outer.bottom()
    }

    fn menu_screen_rect(p: &Placement) -> Rect {
        let m = p.menu.unwrap();
        Rect::new(
            p.window.x + m.x,
            p.window.y + m.y,
            px(MENU_W, p.scale),
            px(MENU_H, p.scale),
        )
    }

    /// Screen point at a fraction of a card.
    fn card_point(p: &Placement, i: usize, fx: f64, fy: f64) -> Point {
        let (m, r) = (menu_screen_rect(p), card_rect(i));
        Point {
            x: m.x + ((r.x + r.w * fx) * p.scale).round() as i32,
            y: m.y + ((r.y + r.h * fy) * p.scale).round() as i32,
        }
    }

    #[test]
    fn menu_stays_in_work_area_and_sprite_stays_put() {
        for scale in SCALES {
            for m in screens(scale) {
                for a in corners(&m) {
                    assert_eq!(screen_for(a, SPRITE, scale, &screens(scale)), Some(m));
                    let p = expanded(a, SPRITE, scale, m.work);
                    let menu = menu_screen_rect(&p);
                    assert!(inside(m.work, menu), "{scale} {a:?} {menu:?} {:?}", m.work);
                    assert!(inside(p.window, menu));
                    let sprite = Point {
                        x: p.window.x + p.sprite.x,
                        y: p.window.y + p.sprite.y,
                    };
                    assert_eq!(sprite, a, "sprite moved at {scale}");
                    // Cards never cover the sprite on a full HD screen.
                    let s = collapsed(a, SPRITE, scale).window;
                    assert!(menu.bottom() <= s.y || menu.y >= s.bottom());
                }
            }
        }
    }

    #[test]
    fn small_screen_keeps_all_cards_visible_everywhere() {
        // 1366x768 at 150/175 % has spots with no room above or below the sprite.
        for scale in SCALES {
            let work = Rect::new(0, 0, 1366, 768 - px(48.0, scale));
            for y in (0..768).step_by(7) {
                for x in (-40..1366).step_by(97) {
                    let a = Point { x, y };
                    let p = expanded(a, SPRITE, scale, work);
                    assert!(inside(work, menu_screen_rect(&p)), "{scale} {a:?}");
                    assert_eq!(p.window.x + p.sprite.x, x);
                    assert_eq!(p.window.y + p.sprite.y, y);
                }
            }
        }
    }

    #[test]
    fn repeated_open_close_does_not_drift() {
        for scale in SCALES {
            for m in screens(scale) {
                for start in corners(&m) {
                    let start = Point {
                        x: start.x + 1,
                        y: start.y + 1,
                    };
                    let mut a = start;
                    for _ in 0..50 {
                        let open = expanded(a, SPRITE, scale, m.work);
                        a = Point {
                            x: open.window.x + open.sprite.x,
                            y: open.window.y + open.sprite.y,
                        };
                        let closed = collapsed(a, SPRITE, scale).window;
                        a = Point {
                            x: closed.x,
                            y: closed.y,
                        };
                    }
                    assert_eq!(a, start, "drift at {scale}");
                }
            }
        }
    }

    #[test]
    fn cards_are_hit_at_every_scale_and_gaps_are_not() {
        for scale in SCALES {
            for m in screens(scale) {
                for a in corners(&m) {
                    let p = expanded(a, SPRITE, scale, m.work);
                    for (i, id) in CARDS.iter().enumerate() {
                        for (fx, fy) in [(0.5, 0.5), (0.02, 0.02), (0.98, 0.98)] {
                            assert_eq!(p.card(card_point(&p, i, fx, fy)), Some(*id), "{scale}");
                        }
                    }
                    for i in 0..3 {
                        // 4 logical px right of the card: middle of the 8 px gap.
                        let gap = card_point(&p, i, 1.0 + 4.0 / 110.0, 0.5);
                        assert_eq!(p.card(gap), None);
                    }
                }
            }
        }
    }

    #[test]
    fn gaps_take_drops_only_while_dragging() {
        for scale in SCALES {
            let m = screens(scale)[0];
            let a = default_anchor(SPRITE, &m);
            let p = expanded(a, SPRITE, scale, m.work);
            let gap = card_point(&p, 1, 1.0 + 4.0 / 110.0, 0.5);
            assert!(!takes_input(&p, gap, false, Drag::Idle));
            assert!(takes_input(&p, gap, false, Drag::Over));
            assert!(takes_input(&p, gap, false, Drag::Away));
            // Every corner of the open window, including the blank area next to the sprite.
            for q in [
                Point {
                    x: p.window.x,
                    y: p.window.y,
                },
                Point {
                    x: p.window.right() - 1,
                    y: p.window.bottom() - 1,
                },
                Point {
                    x: p.window.x,
                    y: p.window.bottom() - 1,
                },
            ] {
                assert!(takes_input(&p, q, false, Drag::Over));
                assert!(!takes_input(&p, q, false, Drag::Idle));
            }
            let outside = Point {
                x: p.window.x - 1,
                y: gap.y,
            };
            assert!(!takes_input(&p, outside, false, Drag::Over));
            // Collapsed: only the sprite pixels count, dragging or not.
            let c = collapsed(a, SPRITE, scale);
            assert!(!takes_input(&c, a, false, Drag::Away));
            assert!(takes_input(&c, a, true, Drag::Idle));
        }
    }

    #[test]
    fn drag_session_always_ends() {
        let ms = Duration::from_millis;
        let over = Drag::Idle
            .on_event(DragInput::Enter)
            .on_event(DragInput::Over);
        assert_eq!(over, Drag::Over);
        assert_eq!(over.on_event(DragInput::Drop), Drag::Idle);
        // Left with the button down: kept, so coming back over a gap is still safe.
        let away = over.on_event(DragInput::Leave);
        assert_eq!(away.on_poll(None, false), Drag::Away);
        assert_eq!(away.on_event(DragInput::Enter), Drag::Over);
        // Dropped elsewhere, or cancelled with Esc.
        assert_eq!(away.on_poll(Some(ms(0)), false), Drag::Idle);
        assert_eq!(away.on_poll(None, true), Drag::Idle);
        // Give Drop time to arrive, then recover if it never does.
        assert_eq!(over.on_poll(Some(ms(100)), false), Drag::Over);
        assert_eq!(over.on_poll(Some(ms(500)), false), Drag::Idle);
        assert_eq!(Drag::Idle.on_event(DragInput::Leave), Drag::Idle);
    }

    #[test]
    fn restore_keeps_valid_positions_and_fixes_bad_ones() {
        for scale in SCALES {
            let all = screens(scale);
            for m in &all {
                for a in corners(m) {
                    assert_eq!(restore(Some(a), SPRITE, &all, &all[0]), a);
                }
            }
            let default = default_anchor(SPRITE, &all[0]);
            assert_eq!(restore(None, SPRITE, &all, &all[0]), default);
            let gone = Point { x: 9000, y: 9000 };
            assert_eq!(restore(Some(gone), SPRITE, &all, &all[0]), default);
        }
        // Saved in the corner at 100 %, restarted at 175 %: pulled in to stay whole.
        let m = screens(1.75)[0];
        let p = restore(Some(Point { x: 1829, y: 951 }), SPRITE, &[m], &m);
        assert!(inside(m.bounds, collapsed(p, SPRITE, 1.75).window));
    }

    #[test]
    fn only_drags_from_elsewhere_make_the_window_ready_early() {
        let window = Rect::new(100, 100, 91, 129);
        let (out, inside) = (Point { x: 10, y: 10 }, Point { x: 101, y: 101 });
        // Started elsewhere: ready from the first move, wherever the cursor is.
        let p = Press::new(out, &window);
        assert!(!p.is_foreign_drag(out), "a plain click changes nothing");
        assert!(p.is_foreign_drag(Point { x: 11, y: 10 }));
        assert!(p.is_foreign_drag(inside));
        // Pressed through our transparent area: the window below keeps its mouse-up.
        let p = Press::new(inside, &window);
        assert!(!p.is_foreign_drag(Point { x: 102, y: 101 }));
    }

    #[test]
    fn polling_slows_down_when_nobody_uses_the_pc() {
        let ms = Duration::from_millis;
        assert_eq!(poll_interval(true, ms(60_000)), ms(33));
        assert_eq!(poll_interval(false, ms(100)), ms(50));
        assert_eq!(poll_interval(false, ms(2_000)), ms(250));
    }
}
