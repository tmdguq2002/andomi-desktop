//! Position and hit-mask calculations in physical screen coordinates.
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
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub bounds: Rect,
    /// `bounds` minus the taskbar.
    pub work: Rect,
    pub scale: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub window: Rect,
    pub scale: f64,
}

impl Placement {
    pub fn sprite_local(&self, p: Point) -> (f64, f64) {
        (
            (p.x - self.window.x) as f64 / self.scale,
            (p.y - self.window.y) as f64 / self.scale,
        )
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
        scale,
    }
}

/// The webview draws its tip on this edge, at this CSS pixel offset.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Tail {
    pub side: &'static str,
    pub offset: f64,
}

pub fn reminder(pet: Rect, screen: Screen) -> Rect {
    let work = screen.work;
    let w = px(202., screen.scale).min(work.w);
    let h = px(66., screen.scale).min(work.h);
    let x = (pet.x + (pet.w - w) / 2).clamp(work.x, work.right() - w);
    let y = if pet.y - h >= work.y {
        pet.y - h
    } else {
        pet.bottom()
    };
    Rect::new(x, y.clamp(work.y, work.bottom() - h), w, h)
}

#[test]
fn reminder_stays_near_pet() {
    let work = Rect::new(-1000, 0, 1000, 800);
    let screen = Screen {
        bounds: work,
        work,
        scale: 1.5,
    };
    assert_eq!(
        reminder(Rect::new(-100, 300, 100, 100), screen),
        Rect::new(-303, 201, 303, 99)
    );
    assert_eq!(reminder(Rect::new(-1000, 0, 100, 100), screen).y, 100);
}

/// Physical coordinates throughout, including the taskbar exclusion. The pet
/// is read-only: always move or shrink the panel, never shift the pet.
pub fn bubble(pet: Rect, screen: Screen, compact: bool) -> (Rect, Tail) {
    let s = screen.scale;
    let work = screen.work;
    let (width, height) = if compact { (360., 350.) } else { (460., 660.) };
    let mut w = px(width, s).min(work.w);
    let mut h = px(height, s).min(work.h);
    let cx = pet.x + pet.w / 2;
    let cy = pet.y + pet.h / 2;
    let left = (pet.x - work.x).max(0);
    let right = (work.right() - pet.right()).max(0);
    let above = (pet.y - work.y).max(0);
    let below = (work.bottom() - pet.bottom()).max(0);
    let horizontal = left.max(right);
    let vertical = above.max(below);
    // Prefer the sides, then above/below. If neither fits, retain the
    // largest possible fraction of the requested surface.
    let sideways = horizontal >= w
        || (vertical < h
            && i64::from(horizontal) * i64::from(h) >= i64::from(vertical) * i64::from(w));
    let (x, y, side) = if sideways {
        w = w.min(horizontal.max(1));
        let y = cy - h / 2;
        if left >= right {
            (pet.x - w, y, "right")
        } else {
            (pet.right(), y, "left")
        }
    } else {
        h = h.min(vertical.max(1));
        let x = cx - w / 2;
        if above >= below {
            (x, pet.y - h, "bottom")
        } else {
            (x, pet.bottom(), "top")
        }
    };
    let x = clamp_span(x, w, work.x, work.right());
    let y = clamp_span(y, h, work.y, work.bottom());
    let (span, tip) = if sideways { (h, cy - y) } else { (w, cx - x) };
    let inset = px(42., s).min(span / 2);
    let offset = f64::from(tip.clamp(inset, span - inset)) / s;
    (Rect::new(x, y, w, h), Tail { side, offset })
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

/// Desktop calendar: 1000×680 logical px at the right of the work area,
/// shrunk to keep a margin and stay clear of the taskbar on small screens.
pub fn calendar(screen: &Screen) -> Rect {
    let s = screen.scale;
    let work = screen.work;
    let margin = px(16.0, s).min(work.w / 8).min(work.h / 8).max(0);
    let w = px(1000.0, s).min(work.w - 2 * margin).max(1);
    let h = px(680.0, s).min(work.h - 2 * margin).max(1);
    Rect::new(work.right() - margin - w, work.y + margin, w, h)
}

/// 공문서 도우미: editor centred in the work area.
pub fn docpanel(screen: &Screen) -> Rect {
    let s = screen.scale;
    let work = screen.work;
    let margin = px(16.0, s).min(work.w / 8).min(work.h / 8).max(0);
    let w = px(1100.0, s).min(work.w - 2 * margin).max(1);
    let h = px(1040.0, s).min(work.h - 2 * margin).max(1);
    Rect::new(work.x + (work.w - w) / 2, work.y + (work.h - h) / 2, w, h)
}

/// Poll frequently over the pet or while moving, and slow down at rest.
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

    #[test]
    fn panels_fit_corners_and_point_back_to_pet_at_all_scales() {
        for scale in SCALES {
            for m in screens(scale) {
                for a in corners(&m) {
                    let pet = collapsed(a, SPRITE, scale).window;
                    for compact in [true, false] {
                        let (panel, tail) = bubble(pet, m, compact);
                        assert!(inside(m.work, panel));
                        assert_eq!(panel.w, px(if compact { 360. } else { 460. }, scale));
                        if pet.x == m.bounds.x {
                            assert_eq!(panel.x, pet.right());
                            assert_eq!(tail.side, "left");
                        } else {
                            assert_eq!(panel.right(), pet.x);
                            assert_eq!(tail.side, "right");
                        }
                        assert!((42.0..=f64::from(panel.h) / scale - 42.).contains(&tail.offset));
                    }
                }
            }
        }
    }

    #[test]
    fn narrow_portrait_and_small_screens_use_alternative_edges() {
        let work = Rect::new(-500, -800, 500, 800);
        let screen = Screen {
            bounds: work,
            work,
            scale: 1.0,
        };
        for (y, side) in [(-800, "top"), (-129, "bottom")] {
            let pet = Rect::new(-290, y, 90, 129);
            let (panel, tail) = bubble(pet, screen, false);
            assert!(inside(work, panel));
            assert!(panel.bottom() <= pet.y || panel.y >= pet.bottom());
            assert_eq!(tail.side, side);
            assert_eq!(panel.x + tail.offset as i32, -245);
        }
        let pet = Rect::new(-295, -456, 90, 129);
        let (panel, _) = bubble(pet, screen, false);
        assert!(inside(work, panel));
        assert!(panel.w < 460 || panel.h < 660);
        assert!(
            panel.bottom() <= pet.y
                || panel.y >= pet.bottom()
                || panel.right() <= pet.x
                || panel.x >= pet.right()
        );
    }

    #[test]
    fn sprite_uses_logical_coordinates_at_each_scale() {
        for scale in SCALES {
            for m in screens(scale) {
                for a in corners(&m) {
                    let p = collapsed(a, SPRITE, scale);
                    assert!(inside(m.bounds, p.window));
                    assert_eq!(p.sprite_local(a), (0., 0.));
                    let cursor = Point {
                        x: a.x + (40. * scale) as i32,
                        y: a.y + (80. * scale) as i32,
                    };
                    assert_eq!(p.sprite_local(cursor), (40., 80.));
                }
            }
        }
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
    fn calendar_sits_right_in_the_work_area_and_shrinks() {
        for scale in SCALES {
            for m in screens(scale) {
                let r = calendar(&m);
                assert!(inside(m.work, r), "{r:?} {scale}");
                let margin = px(16.0, scale);
                assert_eq!(r.w, px(1000.0, scale).min(m.work.w - 2 * margin));
                assert_eq!(r.h, px(680.0, scale).min(m.work.h - 2 * margin));
                assert_eq!(m.work.right() - r.right(), margin);
                assert_eq!(r.y - m.work.y, margin);
            }
        }
        assert_eq!(calendar(&screens(1.0)[0]).w, 1000);
        // 1366×768 at 150 %: 1000×680 logical does not fit above the taskbar.
        let small = Screen {
            bounds: Rect::new(0, 0, 1366, 768),
            work: Rect::new(0, 0, 1366, 728),
            scale: 1.5,
        };
        let r = calendar(&small);
        assert!(inside(small.work, r));
        assert!(r.w < px(1000.0, 1.5) && r.h < px(680.0, 1.5));
        assert_eq!(small.work.right() - r.right(), px(16.0, 1.5));
    }

    #[test]
    fn docpanel_fits_above_the_taskbar() {
        for scale in SCALES {
            for m in screens(scale) {
                assert!(inside(m.work, docpanel(&m)), "{scale}");
            }
        }
        let tall = Rect::new(0, 0, 1920, 1200);
        assert_eq!(
            docpanel(&Screen {
                bounds: tall,
                work: tall,
                scale: 1.
            })
            .h,
            1040
        );
        let small = Screen {
            bounds: Rect::new(0, 0, 1366, 768),
            work: Rect::new(0, 0, 1366, 728),
            scale: 1.25,
        };
        assert!(inside(
            small.work,
            docpanel(&Screen {
                scale: 1.5,
                ..small
            })
        ));
        let r = docpanel(&small);
        assert!(inside(small.work, r));
        assert_eq!(
            (r.w, r.h),
            (1366 - 2 * px(16.0, 1.25), 728 - 2 * px(16.0, 1.25))
        );
    }

    #[test]
    fn polling_slows_down_when_nobody_uses_the_pc() {
        let ms = Duration::from_millis;
        assert_eq!(poll_interval(true, ms(60_000)), ms(33));
        assert_eq!(poll_interval(false, ms(100)), ms(50));
        assert_eq!(poll_interval(false, ms(2_000)), ms(250));
    }
}
