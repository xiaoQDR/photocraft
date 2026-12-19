//! Pixel-centre coordinate mapping for a non-destructive nine-slice transform.
//! Source borders retain their size; only the centre interval is stretched.

use serde::{Deserialize, Serialize};

/// Source-space margins, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NineSlice {
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
}

/// Validated mapping of one axis. Both source and destination must have a nonempty centre.
#[derive(Clone, Copy, Debug)]
pub struct SliceAxis {
    source: u32,
    destination: u32,
    start: u32,
    end: u32,
}

impl SliceAxis {
    pub fn new(source: u32, destination: u32, start: u32, end: u32) -> Option<Self> {
        let borders = start.checked_add(end)?;
        if source <= borders || destination <= borders {
            return None;
        }
        Some(Self { source, destination, start, end })
    }

    /// Map a destination pixel centre to a source pixel centre. Reject coordinates outside the axis.
    /// Clamp the centre interval to its own sample centres to avoid bleeding across slice boundaries.
    pub fn source_center(self, pixel: u32) -> Option<f64> {
        if pixel >= self.destination {
            return None;
        }
        let p = f64::from(pixel) + 0.5;
        if pixel < self.start {
            return Some(p);
        }
        if pixel >= self.destination - self.end {
            return Some(p + f64::from(self.source) - f64::from(self.destination));
        }
        let left = f64::from(self.start);
        let source_middle = f64::from(self.source - self.start - self.end);
        let destination_middle = f64::from(self.destination - self.start - self.end);
        Some((left + (p - left) * source_middle / destination_middle)
            .clamp(left + 0.5, left + source_middle - 0.5))
    }
}

impl NineSlice {
    /// Validate source and target dimensions and return reusable horizontal and vertical mappings.
    pub fn axes(self, source: [u32; 2], target: [u32; 2]) -> Option<[SliceAxis; 2]> {
        Some([
            SliceAxis::new(source[0], target[0], self.left, self.right)?,
            SliceAxis::new(source[1], target[1], self.top, self.bottom)?,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borders_do_not_scale() {
        let Some(axis) = SliceAxis::new(10, 30, 2, 3) else { assert!(false, "valid axis"); return };
        assert_eq!(axis.source_center(0), Some(0.5));
        assert_eq!(axis.source_center(1), Some(1.5));
        assert_eq!(axis.source_center(27), Some(7.5));
        assert_eq!(axis.source_center(29), Some(9.5));
        assert_eq!(axis.source_center(30), None);
    }

    #[test]
    fn identity_and_invalid_dimensions() {
        let Some(axis) = SliceAxis::new(12, 12, 3, 4) else { assert!(false, "valid axis"); return };
        for pixel in 0..12 {
            assert_eq!(axis.source_center(pixel), Some(f64::from(pixel) + 0.5));
        }
        assert!(SliceAxis::new(10, 5, 3, 2).is_none());
        assert!(SliceAxis::new(5, 10, 3, 2).is_none());
        assert!(SliceAxis::new(10, 10, u32::MAX, 1).is_none());
    }

    #[test]
    fn centre_does_not_sample_border() {
        let Some(axis) = SliceAxis::new(6, 60, 2, 2) else { assert!(false, "valid axis"); return };
        assert_eq!(axis.source_center(2), Some(2.5));
        assert_eq!(axis.source_center(57), Some(3.5));
    }
}
