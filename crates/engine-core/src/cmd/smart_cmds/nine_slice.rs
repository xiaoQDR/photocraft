//! A parametric, single-layer nine-slice stored as a lossless smart-object split warp.

use photocraft_algo::nine_slice::{NineSlice, placement_mesh, placement_settings};
use photocraft_doc::Layer;
use photocraft_geom::warp::Warp;
use serde::Deserialize;

use super::filters::{smart, smart_mut};
use super::rendering::{refresh_or_fail_in, source_box, unapplied_filters};
use super::{EngineError, Result, Session, Value, bad, json, layer_param, other};

pub(super) const COMMAND: &str = "layer.smartObjects.nineSlice";

#[derive(Deserialize)]
struct Request {
    #[serde(flatten)]
    margins: NineSlice,
    width: u32,
    height: u32,
    #[serde(default)]
    offset: [f64; 2],
}

fn validate_layer(layer: &Layer) -> Result<()> {
    if layer.mask.is_some() || layer.vector_mask.is_some() {
        return Err(other("Nine-Slice Resize does not yet support masked smart objects"));
    }
    Ok(())
}

pub(super) fn apply(session: &mut Session, params: &Value) -> Result<Value> {
    if params.get("enabled").and_then(Value::as_bool) == Some(false) {
        return disable(session, params);
    }
    let req: Request = serde_json::from_value(params.clone()).map_err(|err| bad(COMMAND, err.to_string()))?;
    if req.width == 0 || req.height == 0 || u64::from(req.width) * u64::from(req.height) > 16_000_000 || req.width > 16_384 || req.height > 16_384 {
        return Err(bad(COMMAND, "target must be between 1 and 16384 px per side and at most 16 megapixels"));
    }
    if req.offset.iter().any(|d| !d.is_finite() || d.abs() > f64::from(1 << 20)) {
        return Err(bad(COMMAND, "invalid placement offset"));
    }
    let id = layer_param(session, params)?;
    let doc = &session.active().ok_or(EngineError::NoDocument)?.doc;
    validate_layer(doc.layer(id).ok_or(EngineError::NoLayer(id))?)?;
    let locks = doc.effective_locks(id);
    if locks.all || locks.position {
        return Err(other("the smart object's position is locked"));
    }
    let object = smart(doc, id)?;
    if object.filter_mask.is_some() || !unapplied_filters(object).is_empty() {
        return Err(other("Nine-Slice Resize cannot re-render this smart filter stack"));
    }
    let [sx, xy, yx, sy, _, _] = object.transform.m;
    if object.perspective.is_some() || xy.abs() > 1e-9 || yx.abs() > 1e-9 || !(sx > 0.0 && sy > 0.0) {
        return Err(other("Nine-Slice Resize requires an unrotated, unflipped smart object"));
    }
    if object.warp.as_ref().is_some_and(|warp| placement_settings(warp).is_none()) {
        return Err(other("Remove the existing warp before enabling Nine-Slice"));
    }
    let width = req.width;
    let height = req.height;
    crate::jobs::edit_job(
        session,
        "Nine-Slice Resize",
        move |doc, _, ctx| {
            let bounds = source_box(doc, smart(doc, id)?).ok_or_else(|| other("the smart object's source could not be read"))?;
            let mesh = placement_mesh(bounds, [f64::from(width) / sx, f64::from(height) / sy], req.margins)
                .ok_or_else(|| bad(COMMAND, "both the source and target must have a nonempty centre inside the four margins"))?;
            let sm = smart_mut(doc, id)?;
            // Keep the mesh even at the original dimensions: its split lines opt into subsequent
            // Nine-Slice drags, and remain available when the document is opened again.
            sm.warp = Some(Warp::custom(mesh, bounds));
            sm.transform.m[4] += req.offset[0];
            sm.transform.m[5] += req.offset[1];
            refresh_or_fail_in(doc, id, ctx)
        },
        move |()| json!({"layer": id.0, "width": width, "height": height}),
    )
}

/// Drop only this command's warp. Preserve the visible outer frame and linked source.
fn disable(session: &mut Session, params: &Value) -> Result<Value> {
    let id = layer_param(session, params)?;
    let doc = &session.active().ok_or(EngineError::NoDocument)?.doc;
    let object = smart(doc, id)?;
    let Some((warp, [width, height])) = object.warp.as_ref().and_then(|warp| placement_settings(warp).map(|(_, size)| (warp, size))) else {
        return Ok(json!({"layer": id.0, "enabled": false}));
    };
    let locks = doc.effective_locks(id);
    if locks.all || locks.position {
        return Err(other("the smart object's position is locked"));
    }
    let [x, y, right, bottom] = warp.bounds;
    let rx = width / (right - x);
    let ry = height / (bottom - y);
    crate::jobs::edit_job(
        session,
        "Disable Nine-Slice",
        move |doc, _, ctx| {
            let object = smart_mut(doc, id)?;
            let [sx, xy, yx, sy, tx, ty] = object.transform.m;
            object.transform.m =
                [sx * rx, xy * rx, yx * ry, sy * ry, tx + sx * x * (1.0 - rx) + yx * y * (1.0 - ry), ty + xy * x * (1.0 - rx) + sy * y * (1.0 - ry)];
            object.warp = None;
            refresh_or_fail_in(doc, id, ctx)
        },
        move |()| json!({"layer":id.0,"enabled":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_doc::SmartSource;

    #[test]
    fn linked_resize_can_be_repeated_saved_and_undone_without_splitting_layers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("frame.png");
        let paint = |rgb: [u8; 3]| {
            let bytes = rgb.repeat(20 * 16);
            let img = photocraft_codecs::Image::from_u8(20, 16, photocraft_codecs::ChannelLayout::Rgb, bytes).unwrap();
            std::fs::write(&path, photocraft_codecs::encode(&img, photocraft_codecs::Format::Png, &Default::default()).unwrap()).unwrap();
        };
        paint([255, 0, 0]);
        let mut s = crate::session();
        s.execute("file.new", json!({"width": 200, "height": 160})).unwrap();
        s.execute("file.placeLinked", json!({"path": path, "center": [60, 60], "scale": 100})).unwrap();
        let id = s.active().unwrap().active_layer.unwrap();
        let original = smart(&s.active().unwrap().doc, id).unwrap().clone();
        let size = |s: &Session| {
            let doc = &s.active().unwrap().doc;
            let r = smart(doc, id).unwrap().cache.as_ref().unwrap().content_bounds();
            [r.width(), r.height()]
        };
        let resize = |s: &mut Session, width: u32, height: u32| {
            s.execute(COMMAND, json!({"left": 4, "right": 5, "top": 3, "bottom": 4, "width": width, "height": height}))
        };
        let count = s.active().unwrap().doc.layers.len();
        resize(&mut s, 95, 55).unwrap();
        let large = size(&s);
        assert!(large[0] > 80 && large[1] > 45, "resize is visible: {large:?}");
        resize(&mut s, 30, 26).unwrap();
        assert!(size(&s)[0] + 35 < large[0]);
        assert!(resize(&mut s, 8, 26).is_err());
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(size(&s), large);
        let doc = &s.active().unwrap().doc;
        assert_eq!(doc.layers.len(), count);
        assert_eq!(smart(doc, id).unwrap().source, original.source);
        assert!(matches!(original.source, SmartSource::Linked { .. }));
        let warp = smart(doc, id).unwrap().warp.clone();
        paint([0, 0, 255]);
        s.execute("layer.smartObjects.updateModifiedContent", json!({"layer": id.0})).unwrap();
        assert_eq!(size(&s), large, "updating the original art preserves the resized frame");
        let doc = &s.active().unwrap().doc;
        let updated = smart(doc, id).unwrap();
        let cache = updated.cache.as_ref().unwrap();
        let [red, _, blue, alpha] = cache.rgba(60, 60);
        assert!(red < 0.02 && blue > 0.98 && alpha > 0.98, "the new linked art is visible");
        let encoded = photocraft_format::save_to_bytes(doc, &Default::default()).unwrap();
        let reopened = photocraft_format::load_from_bytes(&encoded).unwrap();
        let after = smart(&reopened, id).unwrap();
        assert_eq!(after.warp, warp);
        assert_eq!(after.contents_id, original.contents_id);

        s.execute(COMMAND, json!({"enabled": false})).unwrap();
        let disabled = smart(&s.active().unwrap().doc, id).unwrap();
        assert!(disabled.warp.is_none());
        assert_eq!(disabled.source, original.source);
        let [a, _, _, d, e, f] = disabled.transform.m;
        let bounds = warp.as_ref().unwrap().bounds;
        assert!(((bounds[2] - bounds[0]) * a - 95.0).abs() < 1e-6);
        assert!(((bounds[3] - bounds[1]) * d - 55.0).abs() < 1e-6);
        assert!((a * bounds[0] + e - (after.transform.m[0] * bounds[0] + after.transform.m[4])).abs() < 1e-6);
        assert!((d * bounds[1] + f - (after.transform.m[3] * bounds[1] + after.transform.m[5])).abs() < 1e-6);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(smart(&s.active().unwrap().doc, id).unwrap().warp, warp);
    }
}
