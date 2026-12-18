//! Physical screen bounds and logical panel dimensions.
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub side: &'static str,
}
pub fn place(
    window: Rect,
    work: Rect,
    scale: f64,
    width: f64,
    height: f64,
    offset: f64,
) -> Placement {
    let px = |n: f64| (n * scale).round() as i32;
    let width = px(width).clamp(1, work.right.saturating_sub(work.left).max(1));
    let height = px(height).clamp(1, work.bottom.saturating_sub(work.top).max(1));
    let right = window.right.saturating_add(4);
    let left = window.left.saturating_sub(4).saturating_sub(width);
    let max_x = work.right.saturating_sub(width).max(work.left);
    let (x, side) = if right <= max_x {
        (right, "right")
    } else if left >= work.left {
        (left, "left")
    } else {
        (
            window.right.saturating_sub(24).saturating_sub(width),
            "inside",
        )
    };
    let y = window
        .top
        .saturating_add(px(offset))
        .clamp(work.top, work.bottom.saturating_sub(height).max(work.top));
    Placement {
        x: x.clamp(work.left, max_x),
        y,
        width,
        height,
        side,
    }
}
