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
        Some((left + (p - left) * source_middle / destination_middle).clamp(left + 0.5, left + source_middle - 0.5))
    }
}

impl NineSlice {
    /// Validate source and target dimensions and return reusable horizontal and vertical mappings.
    pub fn axes(self, source: [u32; 2], target: [u32; 2]) -> Option<[SliceAxis; 2]> {
        Some([SliceAxis::new(source[0], target[0], self.left, self.right)?, SliceAxis::new(source[1], target[1], self.top, self.bottom)?])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borders_do_not_scale() {
        let Some(axis) = SliceAxis::new(10, 30, 2, 3) else {
            assert!(false, "valid axis");
            return;
        };
        assert_eq!(axis.source_center(0), Some(0.5));
        assert_eq!(axis.source_center(1), Some(1.5));
        assert_eq!(axis.source_center(27), Some(7.5));
        assert_eq!(axis.source_center(29), Some(9.5));
        assert_eq!(axis.source_center(30), None);
    }

    #[test]
    fn identity_and_invalid_dimensions() {
        let Some(axis) = SliceAxis::new(12, 12, 3, 4) else {
            assert!(false, "valid axis");
            return;
        };
        for pixel in 0..12 {
            assert_eq!(axis.source_center(pixel), Some(f64::from(pixel) + 0.5));
        }
        assert!(SliceAxis::new(10, 5, 3, 2).is_none());
        assert!(SliceAxis::new(5, 10, 3, 2).is_none());
        assert!(SliceAxis::new(10, 10, u32::MAX, 1).is_none());
    }

    #[test]
    fn centre_does_not_sample_border() {
        let Some(axis) = SliceAxis::new(6, 60, 2, 2) else {
            assert!(false, "valid axis");
            return;
        };
        assert_eq!(axis.source_center(2), Some(2.5));
        assert_eq!(axis.source_center(57), Some(3.5));
    }
}

/// Exact piecewise-linear placement, represented using the existing split-warp format.
/// The controls for each patch stay collinear, so the bend of a painted corner is not changed.
pub fn placement_mesh(source: [f64; 4], target: [f64; 2], margins: NineSlice) -> Option<photocraft_geom::warp::BezierMesh> {
    fn axis(length: f64, target: f64, start: u32, end: u32) -> Option<(Vec<f64>, impl Fn(f64) -> f64)> {
        let (start, end) = (f64::from(start), f64::from(end));
        if !length.is_finite() || !target.is_finite() || length <= start + end || target <= start + end {
            return None;
        }
        let a = start / length;
        let b = 1.0 - end / length;
        let mut knots = vec![0.0];
        if start > 0.0 {
            knots.push(a);
        }
        if end > 0.0 {
            knots.push(b);
        }
        knots.push(1.0);
        Some((knots, move |u| {
            if u <= a {
                return u * length;
            }
            if u >= b {
                return target - (1.0 - u) * length;
            }
            start + (u - a) / (b - a) * (target - start - end)
        }))
    }
    let [x, y, right, bottom] = source;
    let (us, sx) = axis(right - x, target[0], margins.left, margins.right)?;
    let (vs, sy) = axis(bottom - y, target[1], margins.top, margins.bottom)?;
    Some(photocraft_geom::warp::BezierMesh::fit(&|u, v| [x + sx(u), y + sy(v)], us, vs))
}

/// Recover the four source margins and target size of an exact stored placement mesh.
/// A general custom warp is not considered a nine-slice unless it reproduces the same geometry.
pub fn placement_settings(warp: &photocraft_geom::warp::Warp) -> Option<(NineSlice, [f64; 2])> {
    if warp.style != photocraft_geom::warp::WarpStyle::Custom {
        return None;
    }
    let mesh = warp.mesh.as_ref().filter(|m| m.is_valid())?;
    let [x, y, right, bottom] = warp.bounds;
    let end = mesh.point(mesh.nx() - 1, mesh.ny() - 1);
    let target = [end[0] - x, end[1] - y];
    let choices = |knots: &[f64], length: f64| {
        let pixels = |f: f64| (f * length).round() as u32;
        match knots {
            [_, _] => vec![(0, 0)],
            [_, a, _] => vec![(pixels(*a), 0), (0, pixels(1.0 - a))],
            [_, a, b, _] => vec![(pixels(*a), pixels(1.0 - b))],
            _ => Vec::new(),
        }
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    for (left, right_margin) in choices(&mesh.us, right - x) {
        for (top, bottom_margin) in choices(&mesh.vs, bottom - y) {
            let margins = NineSlice { left, right: right_margin, top, bottom: bottom_margin };
            if let Some(candidate) = placement_mesh(warp.bounds, target, margins)
                && candidate.us.iter().zip(&mesh.us).all(|(&a, &b)| near(a, b))
                && candidate.vs.iter().zip(&mesh.vs).all(|(&a, &b)| near(a, b))
                && candidate.us.len() == mesh.us.len()
                && candidate.vs.len() == mesh.vs.len()
                && candidate.points.iter().flatten().zip(mesh.points.iter().flatten()).all(|(&a, &b)| near(a, b))
            {
                return Some((margins, target));
            }
        }
    }
    None
}

#[cfg(test)]
mod mesh_tests {
    use super::*;

    #[test]
    fn corners_translate_and_only_the_middle_changes_scale() {
        let source = [10.0, 20.0, 110.0, 100.0];
        let margins = NineSlice { left: 12, right: 18, top: 9, bottom: 15 };
        for target in [[200.0, 140.0], [70.0, 45.0]] {
            let mesh = placement_mesh(source, target, margins).unwrap();
            let warp = photocraft_geom::warp::Warp::custom(mesh, source);
            let (saved, size) = placement_settings(&warp).unwrap();
            assert_eq!(saved, margins);
            assert!((size[0] - target[0]).abs() < 1e-7 && (size[1] - target[1]).abs() < 1e-7);
            for (x, y, dx, dy) in [
                (15.0, 24.0, 15.0, 24.0),
                (106.0, 24.0, 6.0 + target[0], 24.0),
                (15.0, 93.0, 15.0, 13.0 + target[1]),
                (106.0, 93.0, 6.0 + target[0], 13.0 + target[1]),
                (57.0, 57.0, 22.0 + (target[0] - 30.0) / 2.0, 29.0 + (target[1] - 24.0) / 2.0),
            ] {
                let (out_x, out_y) = warp.map(x, y);
                assert!((out_x - dx).abs() < 1e-7 && (out_y - dy).abs() < 1e-7);
            }
        }
        assert!(placement_mesh(source, [30.0, 90.0], margins).is_none());
    }
}
