//! The Properties panel's source-space nine-slice border editor.
use egui::{CursorIcon, Rect, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};
use photocraft_algo::nine_slice::placement_settings;
use photocraft_doc::{DocId, LayerId, SmartObject};
use serde_json::json;

use crate::PhotocraftApp;

const COMMAND: &str = "layer.smartObjects.nineSlice";
const TRANSFORM: &str = "edit.nineSliceTransform";
const LABELS: [&str; 4] = ["Left", "Right", "Top", "Bottom"];

pub(crate) fn nine_words<'a>(english: &'a str, chinese: &'a str) -> &'a str {
    if crate::i18n::current().code() == "zh-hans" { chinese } else { crate::i18n::t(english) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NineSliceDraft {
    doc: DocId,
    layer: LayerId,
    revision: u64,
    margins: [u32; 4],
}

struct Geometry {
    source: [u32; 2],
    target: [u32; 2],
    border_budget: [u32; 2],
    stored: Option<[u32; 4]>,
}

fn geometry(smart: &SmartObject) -> Option<Geometry> {
    let [sx, xy, yx, sy, _, _] = smart.transform.m;
    if !(sx > 0.0 && sy > 0.0) || xy.abs() > 1e-9 || yx.abs() > 1e-9 || smart.perspective.is_some() {
        return None;
    }
    let (source, size, stored) = if let Some(warp) = &smart.warp {
        let (m, size) = placement_settings(warp)?;
        let [x, y, r, b] = warp.bounds;
        ([(r - x).round() as u32, (b - y).round() as u32], size, Some([m.left, m.right, m.top, m.bottom]))
    } else {
        let size = smart.source_size.or_else(|| smart.cache.as_ref().map(|cache| cache.content_bounds().size()))?;
        ([size.width, size.height], [f64::from(size.width), f64::from(size.height)], None)
    };
    if source.contains(&0) {
        return None;
    }
    let target = [(size[0] * sx).round().max(1.0) as u32, (size[1] * sy).round().max(1.0) as u32];
    let target_source = [f64::from(target[0]) / sx, f64::from(target[1]) / sy];
    let border_budget = std::array::from_fn(|i| ((target_source[i].ceil() as u32).min(source[i])).saturating_sub(1));
    Some(Geometry { source, target, border_budget, stored })
}

pub(super) fn smart_nine_slice(app: &mut PhotocraftApp, ui: &mut Ui, layer: LayerId, smart: &SmartObject) {
    let Some(st) = app.session.active() else { return };
    let Some(g) = geometry(smart) else {
        ui.collapsing(nine_words("Nine-Slice", "九宫"), |ui| {
            ui.label(nine_words("Requires an unrotated smart object without another warp.", "需要未旋转、未翻转且没有其他变形的智能对象。"));
        });
        return;
    };
    let supported = st.doc.layer(layer).is_some_and(|l| l.mask.is_none() && l.vector_mask.is_none() && !l.clipped && smart.filter_mask.is_none());
    let can_apply = (supported || g.stored.is_some())
        && !st.doc.effective_locks(layer).position
        && !app.dialog_open()
        && app.ui.transform.is_none()
        && app.transform_preparing.is_none()
        && app.session.active_job().is_none()
        && app.session.is_enabled(COMMAND);
    let ready = crate::menus::is_enabled(app, TRANSFORM);
    let initial = g.stored.unwrap_or_else(|| std::array::from_fn(|i| (g.source[i / 2] / 5).min(g.border_budget[i / 2] / 2)));
    let key = (st.doc.id, layer, st.revision);
    let mut draft = app.ui.nine_slice_draft.filter(|d| (d.doc, d.layer, d.revision) == key).unwrap_or(NineSliceDraft {
        doc: key.0,
        layer,
        revision: key.2,
        margins: initial,
    });
    let mut checked = g.stored.is_some();
    let mut toggled = false;
    let mut commit_guides = false;
    let mut transform = false;
    egui::CollapsingHeader::new(nine_words("Nine-Slice", "九宫")).default_open(true).show(ui, |ui| {
        toggled = ui.add_enabled(can_apply, egui::Checkbox::new(&mut checked, nine_words("Enable Nine-Slice", "启用九宫"))).changed();
        ui.add_enabled_ui(can_apply && supported, |ui| {
            commit_guides = guide_editor(ui, &g, &mut draft.margins);
        });
        if supported {
            ui.label(nine_words("Drag the four lines to set the fixed corners.", "拖动四条线，设定不拉伸的四角。"));
        } else {
            ui.label(nine_words("Guide editing requires a smart object without masks or clipping.", "编辑切线需要没有蒙版或剪贴的智能对象。"));
        }
        let button = ui.add_enabled(ready, egui::Button::new(nine_words("Nine-Slice Transform", "九宫变换")));
        if !ready {
            button.clone().on_disabled_hover_text(nine_words(
                "Enable Nine-Slice and select only this smart object, with no active pixel selection.",
                "请先启用九宫，只选择这一个智能对象，并取消像素选区。",
            ));
        }
        transform = button.clicked();
    });
    if toggled || (checked && commit_guides && g.stored != Some(draft.margins)) {
        let [left, right, top, bottom] = draft.margins;
        let [width, height] = g.target;
        match app.run(COMMAND, json!({"layer":layer.0,"enabled":checked,"left":left,"right":right,"top":top,"bottom":bottom,"width":width,"height":height})) {
            Ok(_) => {
                if let Some(st) = app.session.active().filter(|st| st.doc.id == draft.doc) {
                    draft.revision = st.revision;
                }
            }
            Err(error) => {
                draft.margins = initial;
                app.ui.status = error;
                app.ui.status_error = true;
            }
        }
    }
    if transform && let Err(error) = crate::menus::invoke(app, ui.ctx(), TRANSFORM, json!({})) {
        app.ui.status = error;
        app.ui.status_error = true;
    }
    if app.ui.nine_slice_draft != Some(draft) {
        app.ui.nine_slice_draft = Some(draft);
        ui.ctx().request_repaint();
    }
}

/// The square always represents the *source*. A guide has one hit strip and a separate grip;
/// coincident guides at zero still have distinct grips on the left/right or top/bottom boundary.
fn guide_editor(ui: &mut Ui, g: &Geometry, margins: &mut [u32; 4]) -> bool {
    let side = ui.available_width().clamp(50.0, 184.0);
    let (outer, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let rect = outer.shrink(8.0);
    let position = |i: usize, n: u32| {
        let f = n as f32 / g.source[i / 2] as f32;
        match i {
            0 => rect.left() + f * rect.width(),
            1 => rect.right() - f * rect.width(),
            2 => rect.top() + f * rect.height(),
            _ => rect.bottom() - f * rect.height(),
        }
    };
    let visuals = ui.visuals();
    let (background, accent, hairline) = (visuals.extreme_bg_color, visuals.selection.stroke.color, visuals.widgets.noninteractive.bg_stroke.color);
    let mut commit = false;
    let mut active = [false; 4];
    for i in 0..4 {
        let x_axis = i < 2;
        let p = position(i, margins[i]);
        let hit = if x_axis {
            Rect::from_min_max(pos2(p - 5.0, rect.top()), pos2(p + 5.0, rect.bottom()))
        } else {
            Rect::from_min_max(pos2(rect.left(), p - 5.0), pos2(rect.right(), p + 5.0))
        };
        let id = ui.make_persistent_id(("nine-slice-source-guide", i));
        let cursor = if x_axis { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical };
        let response = ui.interact(hit, id, Sense::click_and_drag()).on_hover_cursor(cursor);
        response.widget_info(|| WidgetInfo::slider(ui.is_enabled(), f64::from(margins[i]), tl!(LABELS[i]).to_string()));
        response.clone().on_hover_text(format!("{}: {} px", tl!(LABELS[i]), margins[i]));
        active[i] = response.hovered() || response.dragged() || response.has_focus();
        if response.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        let limit = g.border_budget[i / 2].saturating_sub(margins[i ^ 1]);
        if (response.dragged() || response.drag_stopped())
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let f = match i {
                0 => (pointer.x - rect.left()) / rect.width(),
                1 => (rect.right() - pointer.x) / rect.width(),
                2 => (pointer.y - rect.top()) / rect.height(),
                _ => (rect.bottom() - pointer.y) / rect.height(),
            };
            margins[i] = ((f * g.source[i / 2] as f32).round().max(0.0) as u32).min(limit);
        }
        commit |= response.drag_stopped();
        if response.has_focus() {
            let (minus, plus) = if x_axis { (egui::Key::ArrowLeft, egui::Key::ArrowRight) } else { (egui::Key::ArrowUp, egui::Key::ArrowDown) };
            let d =
                ui.input_mut(|input| i32::from(input.consume_key(egui::Modifiers::NONE, plus)) - i32::from(input.consume_key(egui::Modifiers::NONE, minus)));
            if d != 0 {
                margins[i] = margins[i].saturating_add_signed(if i % 2 == 0 { d } else { -d }).min(limit);
                commit = true;
            }
        }
    }
    let p = ui.painter();
    p.rect_filled(rect, 3.0, background);
    let [l, r, t, b] = std::array::from_fn(|i| position(i, margins[i]));
    for (x0, x1) in [(rect.left(), l), (r, rect.right())] {
        for (y0, y1) in [(rect.top(), t), (b, rect.bottom())] {
            p.rect_filled(Rect::from_min_max(pos2(x0, y0), pos2(x1, y1)), 0.0, accent.gamma_multiply(0.24));
        }
    }
    p.rect_stroke(rect, 3.0, Stroke::new(1.0, hairline), egui::StrokeKind::Inside);
    for i in 0..4 {
        let q = position(i, margins[i]);
        let (start, end) = if i < 2 { (pos2(q, rect.top()), pos2(q, rect.bottom())) } else { (pos2(rect.left(), q), pos2(rect.right(), q)) };
        let grip = start.lerp(end, if i % 2 == 0 { 0.3 } else { 0.7 });
        p.line_segment([start, end], Stroke::new(if active[i] { 2.0 } else { 1.0 }, accent));
        p.circle(grip, if active[i] { 4.5 } else { 3.5 }, background, Stroke::new(1.5, accent));
    }
    commit
}
