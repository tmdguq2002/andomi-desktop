//! File drops from other programs.
//!
//! Tauri's built-in handler (wry 0.58.2, `webview2/drag_drop.rs`) never writes the result of
//! `IDropTarget::Drop`. The source then reads back everything it had offered, usually
//! "copy, move, link", and a program that deletes its file when it sees "move" destroys the
//! user's original (QA-R1b N1). wry's events are also asynchronous, so an app cannot say
//! "no" for a point that is not on a card.
//!
//! Rules for every Andomi window:
//! - `dragDropEnabled: false` in tauri.conf.json (checked by a test below), or
//!   `disable_drag_drop_handler()` for windows built in code;
//! - call [`install`] once after the webview exists;
//! - never use Tauri's `DragDropEvent`.
//!
//! The answer is exactly copy over an accepting point and none everywhere else. A source that
//! does not allow copying is refused. Move and link are never returned.

use std::path::PathBuf;

/// Physical screen px.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenPoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropEvent {
    /// Files that may be copied entered the window.
    Enter {
        paths: Vec<PathBuf>,
        at: ScreenPoint,
    },
    Over {
        at: ScreenPoint,
    },
    /// Released on an accepting point. The source was told "copy".
    Drop {
        paths: Vec<PathBuf>,
        at: ScreenPoint,
    },
    /// Released over the window, but not on an accepting point. The source was told "none".
    Refused {
        at: ScreenPoint,
    },
    /// Left the window, or cancelled with Esc.
    Leave,
}

// DROPEFFECT values from oleidl.h.
pub const NONE: u32 = 0;
pub const COPY: u32 = 1;

/// The only place that decides what the source is told.
pub fn answer(allowed: u32, accepts: bool) -> u32 {
    if accepts && allowed & COPY != 0 {
        COPY
    } else {
        NONE
    }
}

#[cfg(windows)]
mod target;
#[cfg(windows)]
pub use target::install;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_is_copy_or_none_for_every_offer() {
        const LINK_MOVE_SCROLL: [u32; 3] = [4, 2, 0x8000_0000];
        for bits in 0..16u32 {
            let mut allowed = bits & COPY;
            for (i, flag) in LINK_MOVE_SCROLL.iter().enumerate() {
                if bits & (2 << i) != 0 {
                    allowed |= flag;
                }
            }
            assert_eq!(answer(allowed, false), NONE);
            let expected = if allowed & COPY != 0 { COPY } else { NONE };
            assert_eq!(answer(allowed, true), expected, "offer {allowed:#x}");
        }
    }

    /// Tauri's own handler must stay off in every window we ship.
    #[test]
    fn tauri_drop_handler_is_disabled() {
        for (name, text) in [
            (
                "apps/desktop",
                include_str!("../../../apps/desktop/src-tauri/tauri.conf.json"),
            ),
            (
                "spikes/s1s2",
                include_str!("../../../spikes/s1s2/src-tauri/tauri.conf.json"),
            ),
        ] {
            let conf: serde_json::Value = serde_json::from_str(text).unwrap();
            let windows = conf["app"]["windows"].as_array().unwrap();
            assert!(!windows.is_empty());
            for w in windows {
                assert_eq!(w["dragDropEnabled"], false, "{name}: window {}", w["label"]);
            }
        }
    }
}
