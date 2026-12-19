//! Per-axis bounds for the interactive nine-slice transform.

pub(super) fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6
}

/// Keeps the untouched side fixed, or keeps the midpoint for a centered resize. Signed drag
/// sizes below the fixed borders stop at the smallest legal positive centre.
pub(super) fn resize_axis(old: [f64; 2], new: [f64; 2], borders: f64) -> (f64, u32) {
    let [old0, old1] = old;
    let [lo, hi] = new;
    let min = (borders.floor() + 1.0).max(1.0);
    let len = (hi - lo).round().max(min).min(16_384.0);
    let start = if near(lo, old0) {
        lo
    } else if near(hi, old1) {
        hi - len
    } else {
        (lo + hi - len) * 0.5
    };
    (start - old0, len as u32)
}

/// Piecewise-linear preview map. The two values mark where the unchanged leading/trailing
/// strips end, in the old placed document pixels.
pub(super) fn stretch_point(x: f64, cuts: [f64; 2], before: f64, after: f64, offset: f64) -> f64 {
    if x <= cuts[0] {
        x + offset
    } else if x >= cuts[1] {
        x + offset + after - before
    } else {
        let centre = cuts[1] - cuts[0];
        cuts[0] + offset + (x - cuts[0]) / centre * (after - (before - centre))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_drag_keeps_the_other_side_and_cannot_flip() {
        assert_eq!(resize_axis([10., 110.], [-90., 110.], 30.), (-100., 200));
        let r = resize_axis([10., 110.], [120., 110.], 30.);
        assert_eq!(r, (69., 31));
        assert_eq!(10. + r.0 + f64::from(r.1), 110.);
        assert_eq!(resize_axis([10., 110.], [10., -20.], 30.), (0., 31));
    }

    #[test]
    fn centred_resize_keeps_centre_and_each_corner_preserves_scale() {
        assert_eq!(resize_axis([10., 110.], [-40., 160.], 30.), (-50., 200));
        let map = |x| stretch_point(x, [22., 92.], 100., 200., -50.);
        assert_eq!(map(14.), -36.);
        assert_eq!(map(19.) - map(14.), 5.);
        assert_eq!(map(103.) - map(99.), 4.);
        assert_eq!(map(57.), 57.);
    }

    #[test]
    fn no_resize_preserves_a_move_even_with_asymmetric_margins() {
        let (offset, width) = resize_axis([10., 110.], [25., 125.], 30.);
        let map = |x| stretch_point(x, [22., 92.], 100., f64::from(width), offset);
        for x in [10., 22., 57., 92., 110.] {
            assert_eq!(map(x), x + 15.);
        }
    }
}
