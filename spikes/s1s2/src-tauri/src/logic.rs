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
    fn polling_slows_down_when_nobody_uses_the_pc() {
        let ms = Duration::from_millis;
        assert_eq!(poll_interval(true, ms(60_000)), ms(33));
        assert_eq!(poll_interval(false, ms(100)), ms(50));
        assert_eq!(poll_interval(false, ms(2_000)), ms(250));
    }
}
