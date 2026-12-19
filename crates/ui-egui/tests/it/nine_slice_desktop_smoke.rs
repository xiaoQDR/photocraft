use photocraft_ui_egui::{
    PhotocraftApp,
    control::{ControlRequest, Reply, handle},
};
use serde_json::{Value, json};

type Harness = egui_kittest::Harness<'static, Box<PhotocraftApp>>;
fn call(h: &mut Harness, method: &str, params: Value) -> Value {
    let ctx = h.ctx.clone();
    let (request, _rx) = ControlRequest::new(method, params);
    let out = match handle(h.state_mut(), &ctx, &request) {
        Reply::Done(result) => {
            assert_eq!(result["ok"], true, "{method}: {result}");
            result["result"].clone()
        }
        Reply::AfterInput => Value::Null,
        _ => panic!("{method}: not done"),
    };
    h.run_steps(8);
    out
}

fn pointer(h: &mut Harness, kind: &str, x: f64, y: f64) {
    call(h, "ui.pointer", json!({"events":[{"kind":kind,"x":x,"y":y}]}));
}

#[test]
fn linked_nine_slice_tracks_both_edges_and_only_enter_changes_the_layer() {
    let folder = tempfile::tempdir().unwrap();
    let png = folder.path().join("panel.png");
    let img = photocraft_codecs::Image::from_u8(112, 84, photocraft_codecs::ChannelLayout::Rgb, [235, 43, 118].repeat(112 * 84)).unwrap();
    std::fs::write(&png, photocraft_codecs::encode(&img, photocraft_codecs::Format::Png, &Default::default()).unwrap()).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 880.0)).with_max_steps(64).build_eframe(move |cc| {
        PhotocraftApp::setup_context(&cc.egui_ctx, Default::default());
        let mut app = PhotocraftApp::with_context(cc.egui_ctx.clone(), photocraft_engine::Session::new(), Default::default());
        app.session.prefs.edit(|p| p.interface.language = "en".into());
        app.run("file.new", json!({"width":440,"height":400})).unwrap();
        app.run("file.placeLinked", json!({"path":png,"center":[210,180],"scale":100})).unwrap();
        app.run("layer.smartObjects.nineSlice", json!({"left":13,"right":17,"top":11,"bottom":15,"width":164,"height":118})).unwrap();
        app.ui.panels.context_task_bar = true;
        app.ui.extras.snap = true;
        app
    });
    h.run_steps(8);
    let smart = |h: &Harness| {
        let active = h.state().session.active().unwrap();
        let layer = active.doc.layer(active.active_layer.unwrap()).unwrap();
        let photocraft_doc::LayerContent::Smart(sm) = &layer.content else { panic!("not smart") };
        sm.clone()
    };
    let before = smart(&h);
    for confirm in [false, true] {
        let ctx = h.ctx.clone();
        let result = photocraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "edit.nineSliceTransform", json!({}));
        assert!(result.is_ok(), "{result:?}");
        h.run_steps(8);
        let r = h.state().ui.transform.as_ref().expect("open").session.rect();
        let y = r.y0 + r.height() * 0.35;
        let x = r.x0 + r.width() * 0.55;
        let view = photocraft_ui_egui::canvas::active_view(h.state()).unwrap();
        let right = view.to_screen(craft::behavior::kurbo::Point::new(r.x1, y)) - view.rect.min;
        h.state_mut().ui.panels.task_bar = craft::ui::canvas_controls::TaskBarPlace::new(true, Some([right.x - 14.0, right.y - 14.0]));
        h.run_steps(4);
        let bar = call(&mut h, "ui.inspect", json!({}))["taskBar"].clone();
        assert_eq!(bar["enabled"], true);
        assert_eq!(bar["visible"], false, "the ordinary transform bar cannot cover the active edge");
        pointer(&mut h, "down", r.x1, y);
        pointer(&mut h, "move", r.x1 + 32., y);
        let q = h.state().ui.transform.as_ref().expect("live right drag").session.quad();
        assert!((q[1].x - r.x1 - 32.).abs() <= 1.0, "right drag: {q:?}");
        pointer(&mut h, "up", r.x1 + 32., y);
        pointer(&mut h, "down", x, r.y1);
        pointer(&mut h, "move", x, r.y1 + 24.);
        let q = h.state().ui.transform.as_ref().expect("live bottom drag").session.quad();
        assert!((q[3].y - r.y1 - 24.).abs() <= 1.0 && (q[1].x - r.x1 - 32.).abs() <= 1.0, "bottom drag: {q:?}");
        pointer(&mut h, "up", x, r.y1 + 24.);
        h.key_press(if confirm { egui::Key::Enter } else { egui::Key::Escape });
        h.run_steps(8);
        assert!(h.state().ui.transform.is_none(), "confirm/cancel closes");
        let after = smart(&h);
        assert_eq!(after.source, before.source);
        if confirm {
            let (m, target) = photocraft_algo::nine_slice::placement_settings(after.warp.as_ref().unwrap()).unwrap();
            assert_eq!([m.left, m.right, m.top, m.bottom], [13, 17, 11, 15]);
            assert!((target[0] * after.transform.m[0] - 196.).abs() <= 1.0);
            assert!((target[1] * after.transform.m[3] - 142.).abs() <= 1.0);
        } else {
            assert_eq!(after.warp, before.warp);
        }
    }
}
