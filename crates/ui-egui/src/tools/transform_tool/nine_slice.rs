//! Geometry for the dedicated Nine-Slice Transform command.

use craft::behavior::geometry::TransformMode;
use craft::behavior::kurbo::{Point, Rect};
use photocraft_algo::nine_slice::{NineSlice, placement_settings};
use photocraft_doc::{Layer, LayerContent};
use photocraft_geom::warp::{BezierMesh, Warp};

use crate::state::FreeTransform;

mod axis;
use axis::{near, resize_axis, stretch_point};

#[derive(Clone, Copy)]
pub(super) struct NineDrag {
    pub frame: Rect,
    margins: NineSlice,
    edges: [f64; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Resize {
    pub width: u32,
    pub height: u32,
    pub offset: [f64; 2],
}

impl NineDrag {
    pub(super) fn of(layer: &Layer) -> Option<Self> {
        let LayerContent::Smart(sm) = &layer.content else { return None };
        if sm.perspective.is_some() || layer.mask.is_some() || layer.vector_mask.is_some() || sm.filter_mask.is_some() || layer.clipped {
            return None;
        }
        let [sx, xy, yx, sy, x, y] = sm.transform.m;
        if !(sx > 0.0 && sy > 0.0) || xy.abs() > 1e-9 || yx.abs() > 1e-9 {
            return None;
        }
        let warp = sm.warp.as_ref()?;
        let (margins, [w, h]) = placement_settings(warp)?;
        let left = x + sx * warp.bounds[0];
        let top = y + sy * warp.bounds[1];
        let frame = Rect::new(left, top, left + w * sx, top + h * sy);
        let edges = [f64::from(margins.left) * sx, f64::from(margins.right) * sx, f64::from(margins.top) * sy, f64::from(margins.bottom) * sy];
        Some(Self { frame, margins, edges })
    }

    pub(super) fn texture_rect(self) -> photocraft_geom::Rect {
        photocraft_geom::Rect::new(self.frame.x0.floor() as i32, self.frame.y0.floor() as i32, self.frame.x1.ceil() as i32, self.frame.y1.ceil() as i32)
    }

    pub(super) fn for_transform(t: &FreeTransform, layer: &Layer) -> Option<Self> {
        (t.nine_slice
            && t.layers.is_empty()
            && !t.selection
            && t.target.is_none()
            && t.path.is_none()
            && t.placed.is_none()
            && t.content_aware.is_none()
            && t.session.warp().is_none()
            && matches!(t.session.current_mode(), TransformMode::Free | TransformMode::Scale))
        .then(|| Self::of(layer))
        .flatten()
        .filter(|n| n.frame == t.session.rect())
    }

    /// Pin an unchanged edge when the opposite edge is being dragged. A centered resize keeps its
    /// center. Below the fixed borders we stop at the smallest legal width/height instead of flipping.
    pub(super) fn resize(self, q: [Point; 4]) -> Option<Resize> {
        let [a, b, c, d] = q;
        if q.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) || !(near(a.y, b.y) && near(b.x, c.x) && near(c.y, d.y) && near(d.x, a.x)) {
            return None;
        }
        let (dx, width) = resize_axis([self.frame.x0, self.frame.x1], [a.x, b.x], self.edges[0] + self.edges[1]);
        let (dy, height) = resize_axis([self.frame.y0, self.frame.y1], [a.y, d.y], self.edges[2] + self.edges[3]);
        Some(Resize { width, height, offset: [dx, dy] })
    }

    /// Once pointer edits have been clamped, a reversed quad can only be an explicit
    /// flip or another transform operation. Leave those on the normal transform path.
    pub(super) fn resize_current(self, q: [Point; 4]) -> Option<Resize> {
        if q[1].x <= q[0].x || q[3].y <= q[0].y {
            return None;
        }
        self.resize(q)
    }

    /// Keep the displayed box and its preview on the same clamped dimensions.
    pub(super) fn clamp_box(self, mut state: craft::behavior::geometry::quad::BoxState) -> craft::behavior::geometry::quad::BoxState {
        let Some(r) = self.resize(state.quad) else { return state };
        let [a, b, _, d] = state.quad;
        let (x, y) = (self.frame.x0 + r.offset[0], self.frame.y0 + r.offset[1]);
        let (w, h) = (f64::from(r.width), f64::from(r.height));
        if state.quad == [Point::new(x, y), Point::new(x + w, y), Point::new(x + w, y + h), Point::new(x, y + h)] {
            return state;
        }
        let centre_shift = Point::new(x + w / 2.0, y + h / 2.0) - Point::new((a.x + b.x) / 2.0, (a.y + d.y) / 2.0);
        state.quad = [Point::new(x, y), Point::new(x + w, y), Point::new(x + w, y + h), Point::new(x, y + h)];
        state.pivot += centre_shift;
        state
    }

    /// Re-map the already visible cached texture piecewise, without re-rendering the smart object's
    /// source on each pointer movement. Commit independently re-renders from the original source.
    pub(super) fn preview(self, resize: Resize, texture: Rect) -> Warp {
        fn axis(lo: f64, hi: f64, before: [f64; 2], after: f64, offset: f64, a: f64, b: f64) -> (Vec<f64>, impl Fn(f64) -> f64) {
            let [start, end] = before;
            let cuts = [start + a, end - b];
            let mut knots = vec![0.0];
            for cut in cuts {
                if cut > lo && cut < hi {
                    knots.push((cut - lo) / (hi - lo));
                }
            }
            knots.push(1.0);
            (knots, move |t| stretch_point(lo + t * (hi - lo), cuts, end - start, after, offset))
        }
        let [left, right, top, bottom] = self.edges;
        let (us, x) = axis(texture.x0, texture.x1, [self.frame.x0, self.frame.x1], f64::from(resize.width), resize.offset[0], left, right);
        let (vs, y) = axis(texture.y0, texture.y1, [self.frame.y0, self.frame.y1], f64::from(resize.height), resize.offset[1], top, bottom);
        Warp::custom(BezierMesh::fit(&|u, v| [x(u), y(v)], us, vs), [texture.x0, texture.y0, texture.x1, texture.y1])
    }

    pub(super) fn params(self, layer: u64, r: Resize) -> serde_json::Value {
        let NineSlice { left, right, top, bottom } = self.margins;
        serde_json::json!({"layer": layer, "left": left, "right": right, "top": top, "bottom": bottom,
            "width": r.width, "height": r.height, "offset": r.offset})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> NineDrag {
        NineDrag { frame: Rect::new(10., 20., 110., 100.), margins: NineSlice::default(), edges: [12., 18., 9., 15.] }
    }

    #[test]
    fn live_preview_moves_the_left_corner_without_scaling_it() {
        let d = frame();
        let q = [Point::new(-90., 20.), Point::new(110., 20.), Point::new(110., 100.), Point::new(-90., 100.)];
        let r = d.resize(q).unwrap();
        assert_eq!(r, Resize { width: 200, height: 80, offset: [-100., 0.] });
        let p = d.preview(r, d.frame);
        for (x, y, ex, ey) in [(14., 26., -86., 26.), (106., 96., 106., 96.), (57., 50., 7., 50.)] {
            let (got_x, got_y) = p.map(x, y);
            assert!((got_x - ex).abs() < 1e-6 && (got_y - ey).abs() < 1e-6);
        }
    }

    #[test]
    fn a_drag_through_the_opposite_edge_cannot_flip_the_corners() {
        let d = frame();
        let q = [Point::new(120., 20.), Point::new(110., 20.), Point::new(110., 100.), Point::new(120., 100.)];
        let r = d.resize(q).unwrap();
        assert_eq!(r.width, 31);
        assert_eq!(10. + r.offset[0] + f64::from(r.width), 110.);
    }
}
