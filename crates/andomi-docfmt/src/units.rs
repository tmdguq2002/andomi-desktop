//! Unit conversion. Rules are written in pt (one decimal) and mm; the
//! driver works in HWPUNIT (1 pt = 100 HWPUNIT, 1 inch = 7200 HWPUNIT).

/// pt -> HWPUNIT. The value is rounded to 0.1 pt first (§4: "pt(소수 1자리)").
pub fn pt_to_hu(pt: f64) -> i32 {
    ((pt * 10.0).round() as i32) * 10
}

/// mm -> HWPUNIT (rounded to the nearest unit).
pub fn mm_to_hu(mm: f64) -> i32 {
    (mm * 7200.0 / 25.4).round() as i32
}

/// mm -> pt (for paragraph spacing expressed in pt internally).
pub fn mm_to_pt(mm: f64) -> f64 {
    mm * 72.0 / 25.4
}
