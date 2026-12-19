//! On-canvas source margin guides for the selected smart object.
use craft::behavior::kurbo::Point;
use craft::ui::canvas::CanvasSpace;
use egui::{CursorIcon, Id, Rect, Sense, Stroke, Ui, WidgetInfo};
use photocraft_doc::{DocId, LayerContent, LayerId, SmartObject};
use photocraft_geom::Size;
use serde_json::json;

use crate::PhotocraftApp;

const COMMAND: &str = "layer.smartObjects.nineSlice";
const LABELS: [&str; 4] = ["Left", "Right", "Top", "Bottom"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NineSliceDraft {
    doc: DocId,
    layer: LayerId,
    revision: u64,
    values: [u32; 6],
    guides: bool,
}

impl NineSliceDraft {
    pub(crate) fn guides_visible(self) -> bool {
        self.guides
    }
}

fn placed(smart: &SmartObject) -> Option<([f64; 4], Size, [f64; 2], [u32; 4])> {
    let [sx, xy, yx, sy, tx, ty] = smart.transform.m;
    if !(sx > 0.0 && sy > 0.0) || xy.abs() > 1e-9 || yx.abs() > 1e-9 || smart.perspective.is_some() {
        return None;
    }
    if let Some((warp, (m, [w, h]))) =
        smart.warp.as_ref().and_then(|warp| photocraft_algo::nine_slice::placement_settings(warp).map(|settings| (warp, settings)))
    {
        let [u, v, r, b] = warp.bounds;
        let (x, y) = (tx + u * sx, ty + v * sy);
        return Some(([x, y, x + w * sx, y + h * sy], Size::new((r - u).round() as u32, (b - v).round() as u32), [sx, sy], [m.left, m.right, m.top, m.bottom]));
    }
    let size = smart.source_size.or_else(|| smart.cache.as_ref().map(|cache| cache.content_bounds().size()))?;
    if size.width == 0 || size.height == 0 {
        return None;
    }
    Some((
        [tx, ty, tx + f64::from(size.width) * sx, ty + f64::from(size.height) * sy],
        size,
        [sx, sy],
        [size.width / 5, size.width / 5, size.height / 5, size.height / 5],
    ))
}

pub(super) fn smart_nine_slice(app: &mut PhotocraftApp, ui: &mut Ui, layer: LayerId, smart: &SmartObject) {
    let Some(st) = app.session.active() else { return };
    let Some(([x, y, r, b], _, _, margins)) = placed(smart) else { return };
    let px = |n: f64| (n.round() as u32).clamp(1, 16_384);
    let mut draft = app.ui.nine_slice_draft.filter(|d| (d.doc, d.layer, d.revision) == (st.doc.id, layer, st.revision)).unwrap_or(NineSliceDraft {
        doc: st.doc.id,
        layer,
        revision: st.revision,
        values: [margins[0], margins[1], margins[2], margins[3], px(r - x), px(b - y)],
        guides: false,
    });
    let original = draft;
    let idle = app.ui.transform.is_none();
    let enabled = idle && app.session.is_enabled(COMMAND);
    let mut apply = false;
    let mut transform = false;
    ui.collapsing(tl!("Nine-Slice Resize"), |ui| {
        ui.add_enabled_ui(idle, |ui| {
            ui.toggle_value(&mut draft.guides, tl!("Edit Guides on Canvas"));
            if draft.guides {
                ui.label(tl!("Drag the four lines to set the corners. Apply before resizing."));
            }
            // Keep the output dimensions available for precise placement, not as substitutes for the margin guides.
            for (i, label) in ["Target Width", "Target Height"].into_iter().enumerate() {
                ui.horizontal(|ui| {
                    let text = ui.label(tl!(label));
                    ui.add(egui::DragValue::new(&mut draft.values[4 + i]).range(1..=16_384).suffix(" px")).labelled_by(text.id);
                });
            }
            apply = ui.add_enabled(enabled, egui::Button::new(tl!("Apply Nine-Slice"))).clicked();
            let ready = smart.warp.as_ref().and_then(photocraft_algo::nine_slice::placement_settings).is_some() && !draft.guides;
            transform = ui.add_enabled(ready, egui::Button::new(tl!("Free Transform"))).clicked();
        });
    });
    if apply {
        let [left, right, top, bottom, width, height] = draft.values;
        match app.run(COMMAND, json!({"layer": layer.0, "left": left, "right": right, "top": top, "bottom": bottom, "width": width, "height": height})) {
            Ok(_) => draft.guides = false,
            Err(error) => {
                app.ui.status = error;
                app.ui.status_error = true;
            }
        }
    }
    if transform {
        if let Err(error) = crate::menus::invoke(app, ui.ctx(), "edit.freeTransform", json!({})) {
            app.ui.status = error;
            app.ui.status_error = true;
        }
    }
    if app.ui.nine_slice_draft != Some(draft) && (draft != original || draft.guides) {
        app.ui.nine_slice_draft = Some(draft);
        ui.ctx().request_repaint();
    }
}

pub(crate) fn show_nine_slice_guides(app: &mut PhotocraftApp, ui: &mut Ui, rect: Rect, space: &CanvasSpace) -> bool {
    let Some(mut draft) = app.ui.nine_slice_draft.filter(|d| d.guides) else { return false };
    if app.ui.transform.is_some() || app.dialog_open() {
        return false;
    }
    let Some(st) = app.session.active() else { return false };
    if st.doc.id != draft.doc || st.active_layer != Some(draft.layer) || st.revision != draft.revision {
        return false;
    }
    let Some(layer) = st.doc.layer(draft.layer) else { return false };
    let LayerContent::Smart(smart) = &layer.content else { return false };
    let Some(([x, y, r, b], size, scale, _)) = placed(smart) else { return false };
    let mut owns_drag = false;
    let view = &space.view;
    let paint = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let theme = ui.visuals();
    let color = theme.selection.stroke.color;
    let halo = theme.extreme_bg_color;
    for i in 0..4 {
        let axis = usize::from(i >= 2);
        let after = i % 2 != 0;
        let (min, max, cross0, cross1, source) = if axis == 0 { (x, r, y, b, size.width) } else { (y, b, x, r, size.height) };
        let lines = |n: u32| {
            let diff = f64::from(n) * scale[axis];
            let coord = if after { max - diff } else { min + diff };
            let point = |cross| if axis == 0 { Point::new(coord, cross) } else { Point::new(cross, coord) };
            [view.to_screen(point(cross0)), view.to_screen(point(cross1))]
        };
        let current = lines(draft.values[i]);
        let handle = current[0].lerp(current[1], if after { 0.66 } else { 0.34 });
        let on_axis = (current[0].x - current[1].x).abs() < 0.1 || (current[0].y - current[1].y).abs() < 0.1;
        let hit = if on_axis { Rect::from_two_pos(current[0], current[1]).expand(7.0) } else { Rect::from_center_size(handle, egui::vec2(22.0, 22.0)) };
        let response = ui.interact(hit.intersect(rect), Id::new(("pc-nine-guide", draft.doc, draft.layer, i)), Sense::click_and_drag());
        let name = tl!(LABELS[i]);
        response.widget_info(|| WidgetInfo::slider(true, f64::from(draft.values[i]), name.to_string()));
        let limit = source.saturating_sub(1).min(((max - min) / scale[axis]).ceil().max(1.) as u32 - 1).saturating_sub(draft.values[i ^ 1]);
        let cursor = if axis == 0 { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical };
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        owns_drag |= response.is_pointer_button_down_on() || response.drag_stopped();
        if (response.dragged() || response.drag_stopped())
            && let Some(p) = response.interact_pointer_pos()
        {
            let at = view.to_doc(p);
            let position = if axis == 0 { at.x } else { at.y };
            let distance = if after { max - position } else { position - min };
            draft.values[i] = ((distance / scale[axis]).round().max(0.) as u32).min(limit);
        }
        if response.has_focus() {
            let pair = if axis == 0 { (egui::Key::ArrowLeft, egui::Key::ArrowRight) } else { (egui::Key::ArrowUp, egui::Key::ArrowDown) };
            let delta =
                ui.input_mut(|input| i32::from(input.consume_key(egui::Modifiers::NONE, pair.1)) - i32::from(input.consume_key(egui::Modifiers::NONE, pair.0)));
            if delta != 0 {
                draft.values[i] = draft.values[i].saturating_add_signed(if after { -delta } else { delta }).min(limit);
            }
        }
        let line = lines(draft.values[i]);
        let grip = line[0].lerp(line[1], if after { 0.66 } else { 0.34 });
        let selected = response.hovered() || response.dragged() || response.has_focus();
        paint.line_segment(line, Stroke::new(3.0, halo));
        paint.line_segment(line, Stroke::new(if selected { 2.0 } else { 1.0 }, color));
        paint.circle(grip, if selected { 6.0 } else { 4.0 }, halo, Stroke::new(1.5, color));
        if selected {
            let label = format!("{name} · {} px", draft.values[i]);
            let galley = paint.layout_no_wrap(label, egui::FontId::proportional(12.0), theme.text_color());
            let at = grip + egui::vec2(10.0, -18.0);
            paint.rect_filled(Rect::from_min_size(at, galley.size()).expand(3.0), 3.0, halo);
            paint.galley(at, galley, theme.text_color());
        }
    }
    if app.ui.nine_slice_draft != Some(draft) {
        app.ui.nine_slice_draft = Some(draft);
        ui.ctx().request_repaint();
    }
    owns_drag
}
