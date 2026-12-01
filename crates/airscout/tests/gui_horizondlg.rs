//! `HorizonDlg` on the shared Designer frame with its map view (Phase 5 Task 24, D-061, D-062,
//! D-063).
//!
//! The layout cases draw a `HorizonDlg` directly; the elevation, plot mode, map and socket cases
//! open it through Options and the Stations tab's "Radio Horizon" button.

mod gui_ref;

use airscout::app::{ElevationAnswer, ElevationQuery};
use airscout::services::ServiceEvent;
use airscout::ui::dialogs::horizon::{
    self, export_file_name, horizon_csv, plot_rects, HorizonDlg, PlotMode,
};
use airscout::ui::forms::dialog::last_frame;
use airscout::ui::forms::trace::{self, Entry};
use airscout::ui::options::OptionsTab;
use airscout::ui::palette;
use as_elevation::ElevationModel;
use as_geo::latlon::{self, GPoint};
use as_geo::maidenhead::{self, PositionInRectangle};
use as_propagation::{HorizonParams, HorizonPoint, PropagationHorizon};
use as_settings::{ElevationEnabled, Settings};
use eframe::egui::{self, pos2, vec2, Event, Modifiers, PointerButton, Pos2, Rect, Vec2};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use gui_ref::adapters::observe_horizon_dlg_in;
use gui_ref::dialog::{dialog_harness, fit_failures, in_theme, rect_of, settled, RENDER_SETTINGS};
use gui_ref::fidelity::{
    assert_allowlist, assert_designer_rects, assert_runtime_rect, assert_window,
    assert_window_in_state,
};
use gui_ref::shell::{shell, tile_server, Args, Shell};
use std::time::{Duration, Instant};

/// A window in which the whole dialog fits, also after the Resize drag.
const BIG: Vec2 = vec2(1400.0, 900.0);

/// The Designer controls drawn at their Designer rects in every mode.
const DESIGNER: [&str; 24] = [
    "gb_Parameter",
    "label1",
    "tb_Horizon_Lat",
    "label2",
    "tb_Horizon_Lon",
    "label3",
    "tb_Horizon_Elevation",
    "label8",
    "tb_Horizon_Height",
    "label4",
    "tb_Horizon_K_Factor",
    "label5",
    "tb_Horizon_QRG",
    "label6",
    "tb_Horizon_F1_Clearance",
    "label7",
    "tb_Horizon_ElevationModel",
    "gb_Options",
    "panel2",
    "rb_Horizon_Plot_Polar",
    "rb_Horizon_Plot_Cartesian",
    "rb_Horizon_Plot_Map",
    "pa_Buttons",
    "btn_Horizon_Calculate",
];

/// The other two buttons of `pa_Buttons`.
const BUTTONS: [&str; 2] = ["btn_Horizon_Export", "btn_Horizon_Cancel"];

fn centre(loc: &str) -> GPoint {
    let (lat, lon) =
        maidenhead::lat_lon_from_loc(loc, PositionInRectangle::MiddleMiddle).expect("locator");
    GPoint::new(lat, lon)
}

/// TE1ST at the centre of JO50AA and TE2ST at the centre of JO60AA.
fn station() -> Settings {
    let my = centre("JO50AA");
    let dx = centre("JO60AA");
    Settings {
        my_call: "TE1ST".into(),
        my_lat: my.lat,
        my_lon: my.lon,
        dx_call: "TE2ST".into(),
        dx_lat: dx.lat,
        dx_lon: dx.lon,
        ..Settings::default()
    }
}

fn no_models() -> ElevationEnabled {
    ElevationEnabled {
        globe: false,
        srtm3: false,
        srtm1: false,
        aster3: false,
        aster1: false,
    }
}

fn steps<S>(h: &mut Harness<'static, S>, n: usize) {
    for _ in 0..n {
        h.step();
    }
}

#[test]
fn horizon_dlg_matches_designer_in_chart_modes() {
    assert_allowlist("HorizonDlg");
    for mode in [PlotMode::Polar, PlotMode::Cartesian] {
        for (size, ppp) in RENDER_SETTINGS {
            let at = format!("{mode:?} {size:?} ppp {ppp}");
            let o = observe_horizon_dlg_in(mode, size, ppp);
            assert_window("HorizonDlg", &o.trace);
            assert_designer_rects("HorizonDlg", &o.trace, &DESIGNER);
            assert_designer_rects("HorizonDlg", &o.trace, &BUTTONS);
            let fails = fit_failures("HorizonDlg", &o.trace, &o.fits, &[]);
            assert!(fails.is_empty(), "{at}: {fails:#?}");
            assert_eq!(o.frame.client.size(), vec2(784.0, 562.0), "{at}");
            assert!(o.trace.iter().all(|e| e.name != "gb_Map"), "{at}: gb_Map");
            assert!(o.trace.iter().all(|e| e.name != "gm_Horizon"), "{at}");
            // The status strip at the bottom with both labels.
            let c = o.frame.client;
            assert_runtime_rect(
                &o.trace,
                "tsl_Main",
                &["ss_Main"],
                Rect::from_min_size(c.min + vec2(4.0, 542.5), vec2(776.0, 17.0)),
            );
            assert!(
                o.trace
                    .iter()
                    .any(|e| e.name == "toolStripStatusLabel1" && e.path == ["ss_Main"]),
                "{at}: toolStripStatusLabel1"
            );
            // At 1366×768 every label and radio button records its painted text.
            if size.x >= 1366.0 {
                for name in [
                    "label1",
                    "label2",
                    "label3",
                    "label4",
                    "label5",
                    "label6",
                    "label7",
                    "label8",
                    "rb_Horizon_Plot_Polar",
                    "rb_Horizon_Plot_Cartesian",
                    "rb_Horizon_Plot_Map",
                ] {
                    assert!(
                        o.fits.iter().any(|f| f.name == name),
                        "{at}: {name} records no painted text"
                    );
                }
            }
        }
    }
}

/// `tsl_Main` shows the runtime texts of a run (allow entry, D-052).
#[test]
fn horizon_status_shows_the_run() {
    let mut h = dlg_harness(PlotMode::Cartesian);
    let (t, _) = settled(&mut h);
    let status = |t: &[Entry]| {
        t.iter()
            .find(|e| e.name == "tsl_Main")
            .map(|e| e.text.clone())
            .expect("tsl_Main drawn")
    };
    assert_eq!(status(&t), "Press Calculate to begin calculation.");
    let _ = h.state_mut().begin(3);
    let (t, _) = settled(&mut h);
    assert_window("HorizonDlg", &t);
    assert_eq!(status(&t), "Calculating the radio horizon of TE1ST ...");
    h.state_mut().on_done(3, synthetic());
    let (t, f) = settled(&mut h);
    assert_window("HorizonDlg", &t);
    assert!(status(&t).starts_with("Calculation of radio horizon of TE1ST finished"));
    assert!(fit_failures("HorizonDlg", &t, &f, &[]).is_empty());
    // Without an elevation model the status says why Calculate is disabled.
    let mut s = station();
    s.elevation_enabled = no_models();
    let dlg = HorizonDlg::new("TE1ST", centre("JO50AA"), 10.0, true, &s);
    let mut h = dialog_harness(dlg, BIG, 1.0, |ctx, dlg| {
        dlg.show(ctx);
    });
    let (t, _) = settled(&mut h);
    assert_window("HorizonDlg", &t);
    assert_eq!(
        status(&t),
        "No elevation model enabled: enable one in Options"
    );
    assert!(
        h.get_by_role_and_label(Role::Button, "Calculate")
            .accesskit_node()
            .is_disabled(),
        "Calculate is disabled"
    );
}

/// The route of a finished run is drawn and the map fits it (`SetZoomToFitRect`).
#[test]
fn horizon_map_fits_the_route() {
    let mut h = dlg_harness(PlotMode::Map);
    assert_eq!(h.state().map_zoom(), 8.0);
    let _ = h.state_mut().begin(5);
    h.state_mut().on_done(5, synthetic());
    settled(&mut h);
    // The synthetic horizon reaches 10..369 km: the fit zooms out and centres on the ring.
    let z = h.state().map_zoom();
    assert!((3.0..8.0).contains(&z), "zoom {z}");
    let c = h.state().map_center();
    let st = centre("JO50AA");
    assert!(
        (c.lat - st.lat).abs() < 3.5 && (c.lon - st.lon).abs() < 5.0,
        "{c:?}"
    );
}

/// The station marker shows the call on hover and does not drag: a drag on it pans the map.
#[test]
fn horizon_marker_shows_the_call() {
    let mut h = dlg_harness(PlotMode::Map);
    let (t, _) = settled(&mut h);
    let map = rect_of(&t, "gm_Horizon");
    let head = map.center() - vec2(0.0, 14.0);
    h.hover_at(head);
    for _ in 0..40 {
        h.step();
    }
    assert!(
        h.query_all_by_label("TE1ST").count() > 0,
        "the marker tooltip shows the call"
    );
    let before = h.state().map_center();
    gui_ref::dialog::drag(&mut h, head, head + vec2(60.0, 40.0));
    settled(&mut h);
    let after = h.state().map_center();
    assert!(
        after.lat > before.lat && after.lon < before.lon,
        "{before:?} {after:?}"
    );
}

#[test]
fn horizon_dlg_matches_designer_in_map_mode() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let o = observe_horizon_dlg_in(PlotMode::Map, size, ppp);
        assert_window_in_state("HorizonDlg", &o.trace, &["gb_Elevation", "gb_Distance"]);
        assert_designer_rects("HorizonDlg", &o.trace, &DESIGNER);
        let (_, _, map) = plot_rects(o.frame.client);
        assert_runtime_rect(&o.trace, "gb_Map", &[], map);
        assert_runtime_rect(
            &o.trace,
            "gm_Horizon",
            &["gb_Map"],
            Rect::from_min_max(map.min + vec2(3.0, 16.0), map.max - vec2(3.0, 3.0)),
        );
        let fails = fit_failures("HorizonDlg", &o.trace, &o.fits, &[]);
        assert!(fails.is_empty(), "{at}: {fails:#?}");
    }
}

/// The dialog drawn on its own in a [`BIG`] window.
fn dlg_harness(mode: PlotMode) -> Harness<'static, HorizonDlg> {
    let s = station();
    let mut dlg = HorizonDlg::new("TE1ST", centre("JO50AA"), 10.0, true, &s);
    dlg.mode = mode;
    let mut h = dialog_harness(dlg, BIG, 1.0, |ctx, dlg| {
        dlg.show(ctx);
    });
    settled(&mut h);
    h
}

/// Drag the Resize corner of the dialog by `delta`; the client before and after.
fn drag_corner(h: &mut Harness<'static, HorizonDlg>, delta: Vec2) -> (Rect, Rect) {
    let before = last_frame(&h.ctx, horizon::DIALOG_ID)
        .expect("frame")
        .client;
    // The centre of the Resize corner, so the press itself requests no size change.
    let start = before.max - vec2(6.0, 6.0);
    h.hover_at(start);
    h.step();
    pointer(h, start, true);
    for i in 1..=10 {
        h.hover_at(start + delta * (i as f32 / 10.0));
        h.step();
    }
    pointer(h, start + delta, false);
    settled(h);
    let after = last_frame(&h.ctx, horizon::DIALOG_ID)
        .expect("frame")
        .client;
    (before, after)
}

fn pointer<S>(h: &mut Harness<'static, S>, pos: Pos2, pressed: bool) {
    h.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    h.step();
}

fn offset(r: Rect, c: Rect) -> (Vec2, Vec2) {
    (r.min - c.min, r.size())
}

#[test]
fn plot_rects_follow_the_size_changed_formula() {
    let c = Rect::from_min_size(pos2(100.0, 50.0), vec2(784.0, 562.0));
    let (e, d, m) = plot_rects(c);
    assert_eq!(offset(e, c), (vec2(10.0, 142.0), vec2(375.0, 348.0)));
    assert_eq!(offset(d, c), (vec2(405.0, 142.0), vec2(375.0, 348.0)));
    assert_eq!(offset(m, c), (vec2(10.0, 142.0), vec2(765.0, 348.0)));
    // `Form.Width − 50` halves with an integer division.
    let c = Rect::from_min_size(pos2(0.0, 0.0), vec2(885.0, 622.0));
    let (e, d, m) = plot_rects(c);
    assert_eq!(offset(e, c), (vec2(10.0, 142.0), vec2(425.0, 408.0)));
    assert_eq!(offset(d, c), (vec2(455.0, 142.0), vec2(425.0, 408.0)));
    assert_eq!(offset(m, c), (vec2(10.0, 142.0), vec2(865.0, 408.0)));
}

#[test]
fn horizon_chart_groups_follow_size_changed() {
    let mut h = dlg_harness(PlotMode::Polar);
    let check = |h: &mut Harness<'static, HorizonDlg>| {
        let (t, _) = settled(h);
        let c = last_frame(&h.ctx, horizon::DIALOG_ID)
            .expect("frame")
            .client;
        assert!(t.iter().all(|e| e.name != "gb_Map"), "gb_Map in Polar");
        let (e, d, _) = plot_rects(c);
        assert_runtime_rect(&t, "gb_Elevation", &[], e);
        assert_runtime_rect(&t, "gb_Distance", &[], d);
        c
    };
    let c = check(&mut h);
    assert_eq!(c.size(), vec2(784.0, 562.0));
    let (e, d, _) = plot_rects(c);
    assert_eq!(offset(e, c), (vec2(10.0, 142.0), vec2(375.0, 348.0)));
    assert_eq!(offset(d, c), (vec2(405.0, 142.0), vec2(375.0, 348.0)));
    let (before, after) = drag_corner(&mut h, vec2(100.0, 60.0));
    let grown = after.size() - before.size();
    assert!((grown - vec2(100.0, 60.0)).length() < 1.5, "grew {grown:?}");
    let c = check(&mut h);
    assert_eq!(c, after);
    // The buttons stay anchored to the bottom right, the strip to the bottom.
    let (t, _) = settled(&mut h);
    let back = rect_of(&t, "btn_Horizon_Cancel");
    assert!(
        (back.max.x - (c.max.x - 11.0)).abs() <= 0.5,
        "{back:?} {c:?}"
    );
    assert!(
        (back.max.y - (c.max.y - 22.0 - 12.0)).abs() <= 0.5,
        "{back:?}"
    );
}

#[test]
fn horizon_map_group_follows_size_changed() {
    let mut h = dlg_harness(PlotMode::Map);
    let check = |h: &mut Harness<'static, HorizonDlg>| {
        let (t, _) = settled(h);
        let c = last_frame(&h.ctx, horizon::DIALOG_ID)
            .expect("frame")
            .client;
        assert!(t
            .iter()
            .all(|e| e.name != "gb_Elevation" && e.name != "gb_Distance"));
        let (_, _, m) = plot_rects(c);
        assert_runtime_rect(&t, "gb_Map", &[], m);
        assert_runtime_rect(
            &t,
            "gm_Horizon",
            &["gb_Map"],
            Rect::from_min_max(m.min + vec2(3.0, 16.0), m.max - vec2(3.0, 3.0)),
        );
        c
    };
    let c = check(&mut h);
    let (_, _, m) = plot_rects(c);
    assert_eq!(offset(m, c), (vec2(10.0, 142.0), vec2(765.0, 348.0)));
    let (before, after) = drag_corner(&mut h, vec2(100.0, 60.0));
    let grown = after.size() - before.size();
    assert!((grown - vec2(100.0, 60.0)).length() < 1.5, "grew {grown:?}");
    assert_eq!(check(&mut h), after);
}

/// Options open on the Stations tab, the calls marked, then My's horizon opened.
fn open_horizon(s: Settings) -> Shell {
    let mut sh = shell(s, BIG);
    sh.open_options(OptionsTab::Stations);
    sh.calls.borrow_mut().mark();
    click_horizon(&mut sh);
    sh
}

fn click_horizon(sh: &mut Shell) {
    sh.harness
        .query_all_by_label("Radio Horizon")
        .next()
        .expect("My's horizon button")
        .click();
    sh.settle();
    assert!(
        sh.state().horizon_dlg.is_some(),
        "the horizon dialog opened"
    );
}

/// The point elevation queries since the mark.
fn queries(sh: &Shell) -> Vec<ElevationQuery> {
    sh.calls
        .borrow()
        .since_mark()
        .named("request_point_elevation")
        .into_iter()
        .map(|c| match c.args {
            Args::PointElevation(q) => *q,
            other => panic!("unexpected {other:?}"),
        })
        .collect()
}

fn answer(sh: &mut Shell, seq: u64, m: f64) {
    sh.events
        .send(ServiceEvent::PointElevation(ElevationAnswer { seq, m }))
        .expect("the shell holds the receiver");
    sh.settle();
}

fn dlg(sh: &mut Shell) -> &mut HorizonDlg {
    sh.state().horizon_dlg.as_mut().expect("the horizon dialog")
}

fn shows_elevation(sh: &Shell, text: &str) -> bool {
    sh.harness
        .query_all_by_role_and_label(Role::TextInput, "Elevation:")
        .any(|n| n.value().as_deref() == Some(text))
}

#[test]
fn horizon_elevation_filled_at_open() {
    let s = station();
    let mut sh = open_horizon(s.clone());
    let model = s.elevation_enabled.effective_model();
    assert_eq!(model, ElevationModel::Globe);
    let q = queries(&sh);
    assert_eq!(q.len(), 1, "{q:?}");
    assert_eq!(q[0].enabled, ElevationEnabled::only(model));
    assert_eq!(q[0].order, [model]);
    let pos = dlg(&mut sh).pos;
    assert_eq!(GPoint::new(q[0].lat, q[0].lon), pos);
    assert_eq!(dlg(&mut sh).elevation_text(), "0");
    answer(&mut sh, q[0].seq, 321.6);
    assert_eq!(dlg(&mut sh).elevation_text(), "322");
    assert!(
        shows_elevation(&sh, "322"),
        "tb_Horizon_Elevation shows 322"
    );
    let calls = sh.calls.borrow().since_mark();
    assert!(
        calls.named("start_horizon").is_empty(),
        "no run before Calculate"
    );
    assert_eq!(calls.network(), 0);
    drop(calls);

    let mut s = station();
    s.elevation_enabled = no_models();
    let mut sh = open_horizon(s);
    assert!(queries(&sh).is_empty(), "{:?}", queries(&sh));
    assert_eq!(dlg(&mut sh).elevation_text(), "0");
    assert!(shows_elevation(&sh, "0"));
}

fn click_radio(sh: &mut Shell, label: &str) {
    sh.harness
        .get_by_role_and_label(Role::RadioButton, label)
        .click();
    sh.settle();
}

fn click_back(sh: &mut Shell) {
    sh.harness
        .get_by_role_and_label(Role::Button, "Back")
        .click();
    sh.settle();
    assert!(sh.state().horizon_dlg.is_none(), "Back closed the dialog");
}

/// `(map, polar)` of the Options draft and of the live settings.
fn pairs(sh: &mut Shell) -> ((bool, bool), (bool, bool)) {
    let st = sh.state();
    let d = &st.options_dlg.as_ref().expect("Options").draft.gui;
    let g = &st.settings.gui;
    (
        (d.horizon_plot_map, d.horizon_plot_polar),
        (g.horizon_plot_map, g.horizon_plot_polar),
    )
}

#[test]
fn horizon_plot_mode_round_trips() {
    let mut sh = open_horizon(station());
    assert_eq!(dlg(&mut sh).mode, PlotMode::Polar);
    click_radio(&mut sh, "Map");
    assert_eq!(dlg(&mut sh).mode, PlotMode::Map);
    // Opened from Options: the draft only.
    assert_eq!(pairs(&mut sh), ((true, true), (false, true)));
    click_radio(&mut sh, "Cartesian");
    assert_eq!(pairs(&mut sh), ((false, false), (false, true)));
    click_back(&mut sh);
    click_horizon(&mut sh);
    assert_eq!(dlg(&mut sh).mode, PlotMode::Cartesian);
    click_radio(&mut sh, "Map");
    click_back(&mut sh);
    assert_eq!(pairs(&mut sh), ((true, false), (false, true)));
    click_horizon(&mut sh);
    assert_eq!(dlg(&mut sh).mode, PlotMode::Map);
    click_radio(&mut sh, "Polar");
    click_back(&mut sh);
    assert_eq!(pairs(&mut sh).0, (false, true));
}

#[test]
fn horizon_untouched_keeps_a_conflicting_pair() {
    let mut s = station();
    s.gui.horizon_plot_map = true;
    s.gui.horizon_plot_polar = true;
    let mut sh = shell(s, BIG);
    sh.open_options(OptionsTab::Stations);
    click_horizon(&mut sh);
    assert_eq!(dlg(&mut sh).mode, PlotMode::Map);
    steps(&mut sh.harness, 10);
    // The form has no AcceptButton and no CancelButton: Enter and Escape do nothing.
    for key in [egui::Key::Escape, egui::Key::Enter] {
        for pressed in [true, false] {
            sh.harness.event(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
            sh.harness.step();
        }
        sh.settle();
        assert!(
            sh.state().horizon_dlg.is_some(),
            "{key:?} closed the dialog"
        );
    }
    click_back(&mut sh);
    assert_eq!(pairs(&mut sh), ((true, true), (true, true)));
    // The × is Back.
    click_horizon(&mut sh);
    sh.harness.get_by_role_and_label(Role::Button, "×").click();
    sh.settle();
    assert!(sh.state().horizon_dlg.is_none(), "× closed the dialog");
    assert_eq!(pairs(&mut sh), ((true, true), (true, true)));
}

/// The rect of `gm_Horizon` in the last pass.
fn map_rect(sh: &mut Shell) -> Rect {
    sh.settle();
    let t: Vec<Entry> = trace::take(&sh.harness.ctx);
    rect_of(&t, "gm_Horizon")
}

fn press_at(sh: &mut Shell, p: Pos2) {
    sh.harness.hover_at(p);
    sh.harness.step();
    pointer(&mut sh.harness, p, true);
    sh.settle();
}

fn release_at(sh: &mut Shell, p: Pos2) {
    pointer(&mut sh.harness, p, false);
    sh.settle();
}

/// The C# tooltip text for a press at `p` with elevation `elv` (`HorizonDlg.cs:536-560`).
fn tooltip(station: GPoint, p: GPoint, elv: &str) -> String {
    let dist = latlon::distance(station.lat, station.lon, p.lat, p.lon);
    let bearing = latlon::bearing(station.lat, station.lon, p.lat, p.lon);
    format!(
        "Lat: {:.8}°\nLon: {:.8}°\nElv: {}m\n\nQRB: {:.2}km\nQTF: {:.0}°",
        p.lat, p.lon, elv, dist, bearing
    )
}

/// Map mode, all three point models enabled.
fn map_settings() -> Settings {
    let mut s = station();
    s.gui.horizon_plot_map = true;
    s.elevation_enabled = ElevationEnabled {
        globe: true,
        srtm3: true,
        srtm1: true,
        aster3: false,
        aster1: false,
    };
    s
}

const POINTER_ORDER: [ElevationModel; 3] = [
    ElevationModel::Srtm1,
    ElevationModel::Srtm3,
    ElevationModel::Globe,
];

#[test]
fn horizon_tooltip_text() {
    let s = map_settings();
    let mut sh = open_horizon(s.clone());
    let station = dlg(&mut sh).pos;
    let map = map_rect(&mut sh);
    sh.calls.borrow_mut().mark();
    let at = map.center() + vec2(40.0, 30.0);
    press_at(&mut sh, at);
    let q = queries(&sh);
    assert_eq!(q.len(), 1, "{q:?}");
    assert_eq!(q[0].order, POINTER_ORDER);
    assert_eq!(q[0].enabled, s.elevation_enabled);
    let p = dlg(&mut sh).pressed_point().expect("a pressed point");
    assert_eq!(GPoint::new(q[0].lat, q[0].lon), p);
    // The map opens centred on the station at zoom 8: 40 pt east and 30 pt south of it.
    let scale = 256.0 * 2f64.powi(8);
    let want_lon = station.lon + 40.0 / scale * 360.0;
    assert!((p.lon - want_lon).abs() < 1e-6, "{p:?} {want_lon}");
    assert!(p.lat < station.lat && station.lat - p.lat < 0.2, "{p:?}");
    // Until the answer arrives the elevation shows nothing.
    assert_eq!(dlg(&mut sh).tooltip(), Some(tooltip(station, p, "")));
    answer(&mut sh, q[0].seq, 100.0);
    let want = tooltip(station, p, "100");
    assert_eq!(dlg(&mut sh).tooltip(), Some(want.clone()));
    assert!(
        sh.harness.query_all_by_label(&want).count() > 0,
        "the tooltip is drawn"
    );
    release_at(&mut sh, at);
    assert_eq!(dlg(&mut sh).tooltip(), None);
    assert_eq!(sh.harness.query_all_by_label(&want).count(), 0);
    assert_eq!(sh.calls.borrow().since_mark().network(), 0);
}

#[test]
fn horizon_stale_elevation_is_dropped() {
    let mut sh = open_horizon(map_settings());
    let station = dlg(&mut sh).pos;
    let map = map_rect(&mut sh);
    sh.calls.borrow_mut().mark();
    let a = map.center() + vec2(-60.0, -20.0);
    let b = map.center() + vec2(50.0, 40.0);
    press_at(&mut sh, a);
    sh.harness.hover_at(b);
    sh.settle();
    press_at(&mut sh, b);
    let q = queries(&sh);
    assert_eq!(q.len(), 2, "A and B: {q:?}");
    let pb = dlg(&mut sh).pressed_point().expect("B");
    assert_eq!(GPoint::new(q[1].lat, q[1].lon), pb);
    answer(&mut sh, q[0].seq, 111.0);
    assert_eq!(dlg(&mut sh).tooltip(), Some(tooltip(station, pb, "")));
    release_at(&mut sh, b);
    assert_eq!(dlg(&mut sh).tooltip(), None);
    answer(&mut sh, q[1].seq, 222.0);
    assert_eq!(
        dlg(&mut sh).tooltip(),
        None,
        "the answer for B after release"
    );
    assert!(sh
        .harness
        .query_all_by_label_contains("Elv:")
        .next()
        .is_none());
}

#[test]
fn horizon_press_does_not_supersede_the_readout() {
    let mut sh = open_horizon(map_settings());
    let open = queries(&sh);
    assert_eq!(open.len(), 1, "the station lookup: {open:?}");
    let map = map_rect(&mut sh);
    let at = map.center();
    press_at(&mut sh, at);
    release_at(&mut sh, at);
    let q = queries(&sh);
    assert_eq!(q.len(), 2, "{q:?}");
    answer(&mut sh, open[0].seq, 321.6);
    assert_eq!(dlg(&mut sh).elevation_text(), "322");
    answer(&mut sh, q[1].seq, 50.0);
    assert_eq!(dlg(&mut sh).elevation_text(), "322");
    assert_eq!(dlg(&mut sh).tooltip(), None);
    assert!(shows_elevation(&sh, "322"));
}

#[test]
fn horizon_press_without_models_asks_nothing() {
    let mut s = map_settings();
    s.elevation_enabled = no_models();
    let mut sh = open_horizon(s);
    let station = dlg(&mut sh).pos;
    let map = map_rect(&mut sh);
    sh.calls.borrow_mut().mark();
    press_at(&mut sh, map.center() + vec2(20.0, 20.0));
    assert!(queries(&sh).is_empty(), "{:?}", queries(&sh));
    let p = dlg(&mut sh).pressed_point().expect("a pressed point");
    let tip = dlg(&mut sh).tooltip().expect("a tooltip");
    assert_eq!(tip, tooltip(station, p, "0"));
    assert!(tip.contains("Elv: 0m"), "{tip}");
}

#[test]
fn horizon_map_opens_no_socket() {
    let server = tile_server();
    let mut s = station();
    s.gui.horizon_plot_map = true;
    let mut sh = shell(s, BIG);
    sh.state()
        .tile_policy
        .set_provider_override(Some(server.provider()));
    sh.open_options(OptionsTab::Stations);
    sh.calls.borrow_mut().mark();
    click_horizon(&mut sh);
    let until = Instant::now() + Duration::from_secs(2);
    while Instant::now() < until {
        sh.harness.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    let map = map_rect(&mut sh);
    press_at(&mut sh, map.center() + vec2(30.0, 10.0));
    sh.harness.step();
    let probes = airscout::tiles::take_map_probes(&sh.harness.ctx);
    assert!(
        probes
            .iter()
            .any(|p| p.name == "gm_Horizon" && p.url == server.url && p.cached_only),
        "{probes:?}"
    );
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(server.hits(), 0, "the horizon map opened a socket");
    assert_eq!(sh.calls.borrow().since_mark().network(), 0);
}

fn synthetic() -> PropagationHorizon {
    let mut horizon = [HorizonPoint::default(); 360];
    for (i, p) in horizon.iter_mut().enumerate() {
        *p = HorizonPoint {
            dist: 10.0 + i as f64,
            eps_min: (i as f64 / 10.0).to_radians(),
            elv: 100 + i as i16,
        };
    }
    PropagationHorizon {
        params: HorizonParams {
            lat: 50.0,
            lon: 10.0,
            h: 214.0,
            dist_km: 500.0,
            qrg_ghz: 10.368,
            radius_km: 8500.0,
            f1_clearance: 1.0,
            step_width_m: 1000.0,
        },
        horizon,
        valid: true,
        local_obstructed: false,
        local_obstruction: None,
        last_updated: chrono::Utc::now(),
    }
}

#[test]
fn horizon_export_uses_the_csharp_name() {
    let mut e = no_models();
    e.srtm1 = true;
    e.globe = true;
    assert_eq!(
        export_file_name("te1st/p", &e, ElevationModel::Srtm1),
        "TE1ST_P_Horizon_SRTM1_GLOBE_15m.csv"
    );
    e.globe = false;
    assert_eq!(
        export_file_name("te1st/p", &e, ElevationModel::Srtm1),
        "TE1ST_P_Horizon_SRTM1_NONE_15m.csv"
    );
    e.srtm3 = true;
    assert_eq!(
        export_file_name("TE2ST", &e, ElevationModel::Srtm3),
        "TE2ST_Horizon_SRTM1_SRTM3_NONE_45m.csv"
    );
    assert_eq!(
        export_file_name("TE2ST", &no_models(), ElevationModel::None),
        "TE2ST_Horizon_NONE_1000m.csv"
    );

    // Export writes into the directory under that name and replaces an older file.
    let mut s = station();
    s.elevation_enabled = ElevationEnabled::only(ElevationModel::Globe);
    let mut d = HorizonDlg::new("TE1ST", centre("JO50AA"), 10.0, true, &s);
    let id = 7;
    let _ = d.begin(id);
    let h = synthetic();
    d.on_done(id, h.clone());
    let dir = tempfile::tempdir().expect("temp dir");
    let tmp = dir.path().join("Tmp");
    std::fs::create_dir_all(&tmp).expect("Tmp");
    let path = tmp.join("TE1ST_Horizon_GLOBE_500m.csv");
    std::fs::write(&path, "old").expect("old file");
    d.export(dir.path());
    assert_eq!(
        std::fs::read_to_string(&path).expect("export"),
        horizon_csv(&h.horizon)
    );
    assert!(
        d.status.contains(&path.display().to_string()),
        "{}",
        d.status
    );
    assert!(!tmp.join("horizon_TE1ST.csv").exists());
}

/// The groups of the client (top-level trace entries) overlap nowhere.
fn assert_groups_apart(t: &[Entry], at: &str) {
    let groups: Vec<&Entry> = t
        .iter()
        .filter(|e| {
            e.path.is_empty()
                && [
                    "gb_Parameter",
                    "gb_Options",
                    "gb_Elevation",
                    "gb_Distance",
                    "gb_Map",
                    "pa_Buttons",
                    "ss_Main",
                ]
                .contains(&e.name.as_str())
        })
        .collect();
    assert!(groups.len() >= 5, "{at}: {groups:?}");
    for (i, a) in groups.iter().enumerate() {
        for b in &groups[i + 1..] {
            let x = a.rect.intersect(b.rect);
            assert!(
                x.width() <= 0.0 || x.height() <= 0.0,
                "{at}: {} {:?} overlaps {} {:?}",
                a.name,
                a.rect,
                b.name,
                b.rect
            );
        }
    }
    // `gb_Parameter` never shrinks below its Designer size.
    let p = rect_of(t, "gb_Parameter");
    assert!(p.width() >= 499.0 && p.height() >= 126.0, "{at}: {p:?}");
}

/// D-062: grown by the Resize handle, the groups stay apart in every mode; at the Designer
/// client they keep their Designer rects (`horizon_dlg_matches_designer_in_chart_modes`).
#[test]
fn horizon_grown_client_keeps_the_groups_apart() {
    for mode in [PlotMode::Polar, PlotMode::Cartesian, PlotMode::Map] {
        let mut h = dlg_harness(mode);
        let (t, _) = settled(&mut h);
        assert_groups_apart(&t, &format!("{mode:?} 784x562"));
        let (_, after) = drag_corner(&mut h, vec2(100.0, 60.0));
        let (t, _) = settled(&mut h);
        assert!(after.width() > 880.0, "{after:?}");
        assert_groups_apart(&t, &format!("{mode:?} {:?}", after.size()));
    }
}

/// A press and a release delivered before one frame end the click: no tooltip and no lookup
/// is left, also when another button goes down in the same frame.
#[test]
fn horizon_quick_click_leaves_no_tooltip() {
    let mut sh = open_horizon(map_settings());
    let map = map_rect(&mut sh);
    let at = map.center() + vec2(25.0, -15.0);
    sh.harness.hover_at(at);
    sh.harness.step();
    sh.calls.borrow_mut().mark();
    let button = |pressed: bool, button: PointerButton| Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    // Primary down and up in one frame (`Harness::event` would run a frame per event).
    sh.harness.input_mut().events.extend([
        button(true, PointerButton::Primary),
        button(false, PointerButton::Primary),
    ]);
    sh.harness.step();
    sh.settle();
    assert_eq!(dlg(&mut sh).tooltip(), None);
    assert!(queries(&sh).is_empty(), "{:?}", queries(&sh));
    // Primary down and up, then the secondary button down, in one frame.
    sh.harness.input_mut().events.extend([
        button(true, PointerButton::Primary),
        button(false, PointerButton::Primary),
        button(true, PointerButton::Secondary),
    ]);
    sh.harness.step();
    sh.settle();
    sh.harness.event(button(false, PointerButton::Secondary));
    sh.settle();
    assert_eq!(dlg(&mut sh).tooltip(), None);
    assert!(queries(&sh).is_empty(), "{:?}", queries(&sh));
    assert!(sh
        .harness
        .query_all_by_label_contains("Elv:")
        .next()
        .is_none());
}

/// GMap draws the routes of an overlay under its markers: the red 3 pt horizon route is painted
/// before the station marker.
#[test]
fn horizon_route_is_painted_under_the_marker() {
    let mut h = dlg_harness(PlotMode::Map);
    let _ = h.state_mut().begin(5);
    h.state_mut().on_done(5, synthetic());
    settled(&mut h);
    h.step();
    fn flat(s: &egui::Shape, out: &mut Vec<egui::Shape>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, out)),
            s => out.push(s.clone()),
        }
    }
    let mut shapes = Vec::new();
    for c in &h.output().shapes {
        flat(&c.shape, &mut shapes);
    }
    let route = shapes.iter().position(|s| {
        matches!(s, egui::Shape::Path(p) if p.stroke.width == 3.0
            && p.stroke.color == egui::epaint::ColorMode::Solid(egui::Color32::from_rgb(255, 0, 0)))
    });
    let marker = shapes.iter().position(
        |s| matches!(s, egui::Shape::Circle(c) if c.fill == egui::Color32::from_rgb(220, 40, 40)),
    );
    let (route, marker) = (route.expect("the route"), marker.expect("the marker"));
    assert!(
        route < marker,
        "route {route} painted after marker {marker}"
    );
}

/// The 0.5 pt rings and spokes of the polar Eps plot, in the order drawn.
fn polar_grid_colours(theme: egui::Theme) -> (Vec<egui::Color32>, egui::Visuals) {
    let mut h = in_theme(theme, || dlg_harness(PlotMode::Polar));
    let _ = h.state_mut().begin(5);
    h.state_mut().on_done(5, synthetic());
    let (trace, _) = settled(&mut h);
    let plot = rect_of(&trace, "gb_Elevation");
    fn flat(s: &egui::Shape, out: &mut Vec<egui::Shape>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, out)),
            s => out.push(s.clone()),
        }
    }
    let mut shapes = Vec::new();
    for c in &h.output().shapes {
        if plot.intersects(c.clip_rect) {
            flat(&c.shape, &mut shapes);
        }
    }
    let colours = shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Path(p) if p.stroke.width == 0.5 => match p.stroke.color {
                egui::epaint::ColorMode::Solid(c) => Some(c),
                _ => None,
            },
            _ => None,
        })
        .collect();
    (colours, h.ctx.global_style().visuals.clone())
}

/// The polar grid keeps gray 150 in light mode and has a readable dark colour (3:1 for a
/// line) on the plot background.
#[test]
fn polar_grid_follows_the_theme() {
    let (light, v) = polar_grid_colours(egui::Theme::Light);
    assert!(!v.dark_mode);
    assert!(!light.is_empty(), "no grid drawn");
    assert!(
        light.iter().all(|&c| c == egui::Color32::from_gray(150)),
        "{light:?}"
    );

    let (dark, v) = polar_grid_colours(egui::Theme::Dark);
    assert!(v.dark_mode);
    assert_eq!(dark.len(), light.len());
    for c in dark {
        assert_ne!(
            c,
            egui::Color32::from_gray(150),
            "the light gray in dark mode"
        );
        assert_eq!(c, palette::CHART_POLAR_GRID.dark);
        let ratio = palette::contrast_ratio(c, v.extreme_bg_color);
        assert!(ratio >= 3.0, "{c:?} on {:?}: {ratio}", v.extreme_bg_color);
    }
}

/// The data directory's `Tmp` (unix: a symbolic link).
#[cfg(unix)]
fn export_shell() -> (Shell, String) {
    let s = station();
    let name = export_file_name(
        "TE1ST",
        &s.elevation_enabled,
        s.elevation_enabled.effective_model(),
    );
    let mut sh = open_horizon(s);
    let _ = dlg(&mut sh).begin(9);
    dlg(&mut sh).on_done(9, synthetic());
    sh.settle();
    (sh, name)
}

#[cfg(unix)]
fn click_export(sh: &mut Shell) {
    sh.harness
        .query_by_label("Export to CSV")
        .expect("the Export button")
        .click();
    sh.settle();
}

/// Decision 4 / D-055: the export never writes outside the data directory. A `Tmp` that is a
/// link is refused on one status line; a link at the file name is replaced, not written through.
#[cfg(unix)]
#[test]
fn horizon_export_stays_in_the_data_dir() {
    use std::os::unix::fs::symlink;
    let outside = tempfile::tempdir().expect("outside dir");
    let sentinel = b"outside sentinel\n".to_vec();

    // `<data>/Tmp` is a link to a directory outside the data directory.
    let (mut sh, name) = export_shell();
    let target = outside.path().join(&name);
    std::fs::write(&target, &sentinel).expect("sentinel");
    let tmp = sh.data_dir.path().join("Tmp");
    let _ = std::fs::remove_dir_all(&tmp);
    symlink(outside.path(), &tmp).expect("Tmp link");
    click_export(&mut sh);
    assert_eq!(std::fs::read(&target).expect("sentinel"), sentinel);
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 1);
    let status = dlg(&mut sh).status.clone();
    assert!(status.starts_with("Export failed"), "{status}");
    assert!(!status.contains('\n'), "{status:?}");
    assert!(sh.harness.query_all_by_label(&status).next().is_some());

    // `<data>/Tmp/<name>` is a link to a file outside the data directory.
    let (mut sh, name) = export_shell();
    let target = outside.path().join(&name);
    let tmp = sh.data_dir.path().join("Tmp");
    std::fs::create_dir_all(&tmp).expect("Tmp");
    let dest = tmp.join(&name);
    symlink(&target, &dest).expect("file link");
    click_export(&mut sh);
    assert_eq!(std::fs::read(&target).expect("sentinel"), sentinel);
    let meta = std::fs::symlink_metadata(&dest).expect("export");
    assert!(meta.file_type().is_file(), "{meta:?}");
    assert_eq!(
        std::fs::read_to_string(&dest).expect("export"),
        horizon_csv(&synthetic().horizon)
    );
    let status = dlg(&mut sh).status.clone();
    assert!(status.starts_with("Exported to"), "{status}");
    // Only the export is left in Tmp (no temp file).
    assert_eq!(std::fs::read_dir(&tmp).unwrap().count(), 1);
}
