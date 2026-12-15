//! Decoder for the hit masks in `sprites.json` (asset pipeline, architecture.md §6.2 step 6).
//!
//! Format: cells of `downsample` x `downsample` logical px of the 1x sprite, row-major,
//! run lengths alternating transparent/opaque starting with transparent, each run an
//! unsigned LEB128 varint, the byte stream base64 encoded.

use base64::Engine;
use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct HitMask {
    pub width: usize,
    pub height: usize,
    /// Logical px of the 1x sprite covered by one cell edge.
    pub cell: f64,
    bits: Vec<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpriteSize {
    pub width: f64,
    pub height: f64,
}

impl HitMask {
    pub fn decode(width: usize, height: usize, cell: f64, data_b64: &str) -> Result<Self, String> {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data_b64.trim())
            .map_err(|e| format!("hit mask base64: {e}"))?;
        let total = width * height;
        let mut bits = Vec::with_capacity(total);
        let mut opaque = false;
        let mut i = 0;
        while i < bytes.len() {
            let mut run: usize = 0;
            let mut shift = 0;
            loop {
                let b = *bytes.get(i).ok_or("hit mask: truncated varint")?;
                i += 1;
                run |= ((b & 0x7f) as usize) << shift;
                if b & 0x80 == 0 {
                    break;
                }
                shift += 7;
                if shift > 56 {
                    return Err("hit mask: varint too long".into());
                }
            }
            if bits.len() + run > total {
                return Err(format!(
                    "hit mask: runs exceed {width}x{height} cells ({} > {total})",
                    bits.len() + run
                ));
            }
            bits.extend(std::iter::repeat_n(opaque, run));
            opaque = !opaque;
        }
        // Trailing transparent cells may be omitted.
        bits.resize(total, false);
        Ok(Self {
            width,
            height,
            cell,
            bits,
        })
    }

    pub fn opaque_cells(&self) -> usize {
        self.bits.iter().filter(|b| **b).count()
    }

    /// `x`, `y` are logical px relative to the sprite's top-left corner at 1x.
    pub fn hit(&self, x: f64, y: f64) -> bool {
        if !(x >= 0.0 && y >= 0.0) {
            return false;
        }
        let cx = (x / self.cell).floor() as usize;
        let cy = (y / self.cell).floor() as usize;
        if cx >= self.width || cy >= self.height {
            return false;
        }
        self.bits[cy * self.width + cx]
    }
}

#[derive(Deserialize)]
struct SpritesFile {
    #[serde(rename = "hitMask")]
    hit_mask: HitMaskInfo,
    poses: Vec<Pose>,
}

#[derive(Deserialize)]
struct HitMaskInfo {
    downsample: f64,
}

#[derive(Deserialize)]
struct Pose {
    id: String,
    size: Size,
    frames: Vec<Frame>,
}

#[derive(Deserialize)]
struct Frame {
    #[serde(rename = "hitMask")]
    hit_mask: PoseMask,
}

#[derive(Deserialize)]
struct Size {
    width: f64,
    height: f64,
}

#[derive(Deserialize)]
struct PoseMask {
    width: usize,
    height: usize,
    #[serde(rename = "opaqueCells")]
    opaque_cells: Option<usize>,
    data: String,
}

/// Loads the mask and 1x size of `pose` from a `sprites.json` document.
pub fn load(sprites_json: &str, pose: &str) -> Result<(HitMask, SpriteSize), String> {
    let file: SpritesFile =
        serde_json::from_str(sprites_json).map_err(|e| format!("sprites.json: {e}"))?;
    let p = file
        .poses
        .iter()
        .find(|p| p.id == pose)
        .ok_or_else(|| format!("sprites.json: pose {pose} not found"))?;
    // Spike: first frame only (all poses have one frame today).
    let m = &p
        .frames
        .first()
        .ok_or_else(|| format!("sprites.json: pose {pose} has no frames"))?
        .hit_mask;
    let mask = HitMask::decode(m.width, m.height, file.hit_mask.downsample, &m.data)?;
    if let Some(expected) = m.opaque_cells {
        if expected != mask.opaque_cells() {
            return Err(format!(
                "hit mask {pose}: {} opaque cells, sprites.json says {expected}",
                mask.opaque_cells()
            ));
        }
    }
    Ok((
        mask,
        SpriteSize {
            width: p.size.width,
            height: p.size.height,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPRITES: &str = include_str!("../../../../apps/desktop/src/assets/sprites/sprites.json");

    #[test]
    fn decodes_turn_front() {
        let (mask, size) = load(SPRITES, "turn-front").unwrap();
        assert_eq!((mask.width, mask.height), (46, 65));
        assert_eq!(
            size,
            SpriteSize {
                width: 91.0,
                height: 129.0
            }
        );
        // Corners are transparent padding, the body centre is opaque.
        assert!(!mask.hit(0.0, 0.0));
        assert!(!mask.hit(90.0, 128.0));
        assert!(mask.hit(45.0, 64.0));
        assert!(!mask.hit(-1.0, 10.0));
        assert!(!mask.hit(10.0, 500.0));
    }

    #[test]
    fn every_pose_decodes() {
        for pose in ["main-run", "turn-front", "turn-left", "app-celebrate"] {
            load(SPRITES, pose).unwrap_or_else(|e| panic!("{pose}: {e}"));
        }
    }

    #[test]
    fn rejects_overflowing_runs() {
        // 2x1 mask, runs [0, 5] overflow.
        let data = base64::engine::general_purpose::STANDARD.encode([0u8, 5]);
        assert!(HitMask::decode(2, 1, 2.0, &data).is_err());
    }

    #[test]
    fn multi_byte_varint() {
        // 200 transparent (0xC8 0x01) then 1 opaque in a 201x1 mask.
        let data = base64::engine::general_purpose::STANDARD.encode([0xC8u8, 0x01, 0x01]);
        let m = HitMask::decode(201, 1, 1.0, &data).unwrap();
        assert_eq!(m.opaque_cells(), 1);
        assert!(m.hit(200.5, 0.5));
        assert!(!m.hit(199.5, 0.5));
    }
}
