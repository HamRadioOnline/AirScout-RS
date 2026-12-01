//! `MapStationDlg` on the shared Designer frame and the shared station map (Phase 5 Task 23,
//! D-061).
//!
//! The layout and map cases draw a `MapStationDlg` directly; the elevation, grid, socket and
//! commit cases open it through Options and its station map button.

mod gui_ref;

use airscout::app::{ElevationAnswer, ElevationQuery};
use airscout::maintenance::MaintenanceJob;
use airscout::services::ServiceEvent;
use airscout::station_edits::Who;
use airscout::ui::dialogs::map_station::{self, MapStationDlg, MapStationEdits, MapStationResult};
use airscout::ui::forms::dialog::last_frame;
use airscout::ui::options::{OptionsDlg, OptionsTab};
use airscout::ui::palette;
use as_elevation::ElevationModel;
use as_geo::latlon::GPoint;
use as_geo::maidenhead::{self, PositionInRectangle};
use as_settings::{ElevationEnabled, Settings};
use eframe::egui::{self, vec2, Event, Key, Modifiers, Rect, Vec2};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use gui_ref::adapters::{map_rects, observe_map_station_dlg};
use gui_ref::contrast::{disabled_rects, low_contrast};
use gui_ref::dialog::{
    dialog_harness, fit_failures, in_theme, inside, rect_of, settled, RENDER_SETTINGS,
};
use gui_ref::fidelity::{assert_designer_rects, assert_runtime_rect, assert_window};
use gui_ref::shell::{shell, tile_server, Args, Shell};
use std::time::{Duration, Instant};

/// A window in which the whole dialog fits.
const BIG: Vec2 = vec2(1400.0, 900.0);
const SMALL: Vec2 = vec2(900.0, 600.0);

/// The 21 drawn Designer controls with a Designer rect.
const DESIGNER: [&str; 21] = [
    "label19",
    "label18",
    "tb_Zoom",
    "btn_Zoom_Out",
    "btn_Zoom_In",
    "label11",
    "label10",
    "label9",
    "label8",
    "gm_Callsign",
    "tb_Callsign",
    "tb_Longitude",
    "tb_Latitude",
    "btn_Cancel",
    "btn_OK",
    "label1",
    "tb_Elevation",
    "label2",
    "ss_Main",
    "tb_Locator",
    "cb_Options_StationsMap_OverlayElevation",
];

/// The overlay check box text (`MapStationDlg.Designer.cs`, `\r\n` normalised).
const OVERLAY: &str = "Overlay Elevation Grid \n(on zom levels >= 17)";

const NO_CALL: &str = "Please enter a valid callsign first.";

/// The centre of `loc`.
fn centre(loc: &str) -> GPoint {
    let (lat, lon) =
        maidenhead::lat_lon_from_loc(loc, PositionInRectangle::MiddleMiddle).expect("locator");
    GPoint::new(lat, lon)
}

/// A position whose auto-length locator has 10 characters.
const PRECISE: GPoint = GPoint {
    lat: 50.012_345_6,
    lon: 10.012_345_6,
};

fn steps<S>(h: &mut Harness<'static, S>, n: usize) {
    for _ in 0..n {
        h.step();
    }
}

/// Press `key` in one pass, release it in the next, then let the router decide it.
fn tap<S>(h: &mut Harness<'static, S>, key: Key) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    steps(h, 4);
}

/// The dialog drawn while open, and every answer that closed it.
struct Dlg {
    dlg: MapStationDlg,
    answers: Vec<MapStationResult>,
}

fn dlg_harness(call: &str, pos: GPoint, s: &Settings, size: Vec2) -> Harness<'static, Dlg> {
    let dlg = MapStationDlg::new(call, pos.lat, pos.lon, s);
    let mut h = dialog_harness(
        Dlg {
            dlg,
            answers: Vec::new(),
        },
        size,
        1.0,
        |ctx, st| {
            if st.answers.is_empty() {
                let r = st.dlg.show(ctx);
                if r != MapStationResult::Open {
                    st.answers.push(r);
                }
            }
        },
    );
    settled(&mut h);
    h
}

fn text_value<S>(h: &Harness<'static, S>, label: &str) -> String {
    h.get_by_role_and_label(Role::TextInput, label)
        .value()
        .unwrap_or_default()
}

fn click<S>(h: &mut Harness<'static, S>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    steps(h, 3);
}

#[test]
fn map_station_dlg_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let o = observe_map_station_dlg(size, ppp);
        assert_window("MapStationDlg", &o.trace);
        assert_designer_rects("MapStationDlg", &o.trace, &DESIGNER);
        let c = o.frame.client;
        assert_runtime_rect(
            &o.trace,
            "tsl_Status",
            &["ss_Main"],
            Rect::from_min_size(c.min + vec2(4.0, 709.5), vec2(1000.0, 17.0)),
        );
        let fails = fit_failures("MapStationDlg", &o.trace, &o.fits, &[]);
        assert!(fails.is_empty(), "{at}: {fails:#?}");
        assert_eq!(c.size(), vec2(1008.0, 729.0), "{at}");
        // The labels and the check box record their painted text (where the client is not
        // scrolled away).
        let visible: &[&str] = if size.x >= 1366.0 {
            &[
                "label19",
                "label8",
                "label11",
                "label9",
                "label10",
                "label1",
                "label2",
                "label18",
                "cb_Options_StationsMap_OverlayElevation",
            ]
        } else {
            &[]
        };
        for name in visible {
            assert!(
                o.fits.iter().any(|f| f.name == *name),
                "{at}: {name} records no painted text"
            );
        }
        assert!(o.trace.iter().all(|e| e.name != "label3"), "{at}: label3");
    }
    let mut h = dlg_harness("TE1ST", centre("JO50AA"), &Settings::default(), BIG);
    h.get_by_label("MapStationDlg");
    h.get_by_label(OVERLAY);
    assert_eq!(text_value(&h, "Callsign:"), "TE1ST");
    // The elevation box shows 0 until an answer arrives.
    assert_eq!(text_value(&h, "Elevation:"), "0");

    // `tsl_Status` keeps "Status" until the grid job reports (allow entry, D-052).
    gui_ref::fidelity::assert_allowlist("MapStationDlg");
    let status = |t: &[airscout::ui::forms::trace::Entry]| {
        t.iter()
            .find(|e| e.name == "tsl_Status")
            .map(|e| e.text.clone())
            .expect("tsl_Status drawn")
    };
    let (trace, _) = settled(&mut h);
    assert_eq!(status(&trace), "Status");
    h.state_mut().dlg.set_grid(Vec::new());
    let (trace, _) = settled(&mut h);
    assert_window("MapStationDlg", &trace);
    assert_eq!(status(&trace), "Calculating elevation grid finished.");

    // At 900×600 the client scrolls: each label of the right column and the overlay text,
    // scrolled into view, record their painted text and fit.
    for (size, ppp) in RENDER_SETTINGS.into_iter().filter(|(s, _)| s.x < 1366.0) {
        let at = format!("{size:?} ppp {ppp}");
        let dlg = MapStationDlg::new(
            "TE1ST",
            centre("JO50AA").lat,
            centre("JO50AA").lon,
            &Settings::default(),
        );
        let mut h = dialog_harness(dlg, size, ppp, |ctx, dlg| {
            dlg.show(ctx);
        });
        settled(&mut h);
        for (name, text) in [
            ("label8", "Callsign:"),
            ("label11", "Locator:"),
            ("label9", "Latitude:"),
            ("label10", "Longitude:"),
            ("label1", "Elevation:"),
            ("label2", "m asl"),
            ("label18", "Map Zoom:"),
            ("cb_Options_StationsMap_OverlayElevation", OVERLAY),
        ] {
            h.query_all_by_label(text)
                .next()
                .unwrap_or_else(|| panic!("{at}: {text:?} not found"))
                .scroll_to_me();
            settled(&mut h);
            let (trace, fits) = settled(&mut h);
            assert!(
                fits.iter().any(|f| f.name == name),
                "{at}: {name} scrolled into view records no painted text"
            );
            let fails = fit_failures("MapStationDlg", &trace, &fits, &[]);
            assert!(fails.is_empty(), "{at}: {name}: {fails:#?}");
        }
    }

    // At 900×600 the client scrolls, and OK can be scrolled into view.
    let mut h = dlg_harness("TE1ST", centre("JO50AA"), &Settings::default(), SMALL);
    h.get_by_role_and_label(Role::Button, "OK").scroll_to_me();
    settled(&mut h);
    let ok = h.get_by_role_and_label(Role::Button, "OK").rect();
    let frame = last_frame(&h.ctx, map_station::DIALOG_ID).expect("MapStationDlg drawn");
    assert!(
        inside(ok, frame.scroll_viewport),
        "OK {ok:?} outside {:?}",
        frame.scroll_viewport
    );
}

/// `Debug` of the edits never shows the position (no positions in logs or Debug).
#[test]
fn edits_debug_redacts_the_position() {
    let e = MapStationEdits {
        position: Some(GPoint::new(51.234_567, 9.876_543)),
        overlay: Some(true),
    };
    for s in [
        format!("{e:?}"),
        format!("{e:#?}"),
        format!("{:?}", MapStationResult::Ok(e)),
    ] {
        assert!(!s.chars().any(|c| c.is_ascii_digit()), "{s}");
        assert!(s.contains("<redacted>"), "{s}");
        assert!(s.contains("overlay") && s.contains("true"), "{s}");
    }
    let none = format!("{:?}", MapStationEdits::default());
    assert!(none.contains("position: None"), "{none}");
}

#[test]
fn zoom_buttons_step_and_show_the_zoom() {
    let mut h = dlg_harness("TE1ST", centre("JO50AA"), &Settings::default(), BIG);
    assert_eq!(h.state().dlg.zoom(), 12.0);
    assert_eq!(text_value(&h, "Map Zoom:"), "12");
    click(&mut h, "+");
    assert_eq!(h.state().dlg.zoom(), 13.0);
    assert_eq!(text_value(&h, "Map Zoom:"), "13");
    for _ in 0..8 {
        click(&mut h, "+");
    }
    assert_eq!(text_value(&h, "Map Zoom:"), "20");
    click(&mut h, "+");
    assert_eq!(h.state().dlg.zoom(), 20.0, "stops at 20");
    for _ in 0..21 {
        click(&mut h, "-");
    }
    assert_eq!(h.state().dlg.zoom(), 0.0, "stops at 0");
    assert_eq!(text_value(&h, "Map Zoom:"), "0");
}

#[test]
fn locator_follows_the_position_and_recentres() {
    let c = centre("JO50AA");
    let h = dlg_harness("TE1ST", c, &Settings::default(), BIG);
    assert_eq!(text_value(&h, "Locator:"), "JO50AA");
    assert_eq!(h.state().dlg.zoom(), 12.0);
    let m = h.state().dlg.map_center();
    assert!(
        (m.lat - c.lat).abs() < 1e-9 && (m.lon - c.lon).abs() < 1e-9,
        "{m:?}"
    );
    // The centre itself is not more precise than its locator: FloralWhite.
    assert_eq!(
        h.state().dlg.locator_fill(),
        (palette::FIELD_BG, palette::FIELD_TEXT)
    );
    assert_eq!(
        palette::FIELD_BG.light,
        egui::Color32::from_rgb(255, 250, 240)
    );

    // A position precise to 10 characters gets the 10-character locator, zoom 17 and
    // PaleGreen.
    let h = dlg_harness("TE1ST", PRECISE, &Settings::default(), BIG);
    let loc = text_value(&h, "Locator:");
    assert_eq!(loc.len(), 10, "{loc}");
    assert!(loc.starts_with("JO50AA"), "{loc}");
    assert_eq!(h.state().dlg.zoom(), 17.0);
    assert_eq!(
        h.state().dlg.locator_fill(),
        (palette::VALID_BG, palette::VALID_TEXT)
    );
    assert_eq!(
        palette::VALID_BG.light,
        egui::Color32::from_rgb(152, 251, 152)
    );
}

#[test]
fn typed_locator_moves_the_position() {
    let mut h = dlg_harness("TE1ST", centre("JO50AA"), &Settings::default(), BIG);
    h.get_by_role_and_label(Role::TextInput, "Locator:").focus();
    h.run();
    h.get_by_role_and_label(Role::TextInput, "Locator:")
        .set_text_value_accesskit("JO60AA");
    settled(&mut h);
    let want = centre("JO60AA");
    assert_eq!(h.state().dlg.position(), want);
    assert_eq!(h.state().dlg.zoom(), 12.0);
    let m = h.state().dlg.map_center();
    assert!((m.lat - want.lat).abs() < 1e-9 && (m.lon - want.lon).abs() < 1e-9);
    click(&mut h, "OK");
    assert_eq!(
        h.state().answers,
        [MapStationResult::Ok(MapStationEdits {
            position: Some(want),
            overlay: None,
        })]
    );
}

/// Drag the needle (on the position at the map centre) by `by`; returns the position before
/// and after.
fn drag_needle(h: &mut Harness<'static, Dlg>, by: Vec2) -> (GPoint, GPoint) {
    let (trace, _) = settled(h);
    let map = rect_of(&trace, "gm_Callsign");
    let before = h.state().dlg.position();
    let grab = map.center() - vec2(0.0, 10.0);
    h.drag_at(grab);
    h.step();
    h.hover_at(grab + by * 0.5);
    h.step();
    h.hover_at(grab + by);
    h.step();
    h.drop_at(grab + by);
    h.run();
    (before, h.state().dlg.position())
}

#[test]
fn needle_needs_a_valid_call() {
    let mut h = dlg_harness("", centre("JO50AA"), &Settings::default(), BIG);
    let (before, after) = drag_needle(&mut h, vec2(40.0, 30.0));
    assert_eq!(before, after, "no move without a valid call");
    // The needle keeps its place; its tooltip asks for a call.
    let (trace, _) = settled(&mut h);
    let needle = rect_of(&trace, "gm_Callsign").center() - vec2(0.0, 10.0);
    h.hover_at(needle);
    h.run();
    assert!(
        h.query_all_by_label(NO_CALL).count() > 0,
        "the needle tooltip asks for a call"
    );

    let mut h = dlg_harness("TE1ST", centre("JO50AA"), &Settings::default(), BIG);
    let (before, after) = drag_needle(&mut h, vec2(40.0, 30.0));
    assert!(after.lat < before.lat, "dragged south {before:?} {after:?}");
    assert!(after.lon > before.lon, "dragged east {before:?} {after:?}");
    assert!(text_value(&h, "Locator:").starts_with("JO50"));
}

/// TE1ST at `pos` and TE2ST at the centre of JO60AA.
fn station(pos: GPoint) -> Settings {
    let dx = centre("JO60AA");
    Settings {
        my_call: "TE1ST".into(),
        my_lat: pos.lat,
        my_lon: pos.lon,
        dx_call: "TE2ST".into(),
        dx_lat: dx.lat,
        dx_lon: dx.lon,
        ..Settings::default()
    }
}

/// The shell with Options open on the Stations tab, the calls marked, then My's map opened.
fn open_map(s: Settings) -> Shell {
    let mut sh = shell(s, BIG);
    sh.open_options(OptionsTab::Stations);
    sh.calls.borrow_mut().mark();
    sh.harness
        .query_all_by_label("\nMap")
        .next()
        .expect("My's map button")
        .click();
    sh.settle();
    assert!(map_open(&mut sh), "the station map opened");
    sh
}

fn map_open(sh: &mut Shell) -> bool {
    sh.state()
        .options_dlg
        .as_mut()
        .is_some_and(|o| o.map_dialog().is_some())
}

fn map_elevation(sh: &mut Shell) -> String {
    sh.state()
        .options_dlg
        .as_mut()
        .and_then(|o| o.map_dialog())
        .expect("the station map is open")
        .elevation_text()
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

#[test]
fn elevation_readout_uses_csharp_order() {
    let mut s = station(centre("JO50AA"));
    s.elevation_enabled = ElevationEnabled {
        globe: true,
        srtm3: true,
        srtm1: false,
        aster3: false,
        aster1: false,
    };
    let mut sh = open_map(s.clone());
    let q = queries(&sh);
    assert_eq!(q.len(), 1, "{q:?}");
    assert_eq!(
        q[0].order,
        [
            ElevationModel::Srtm1,
            ElevationModel::Srtm3,
            ElevationModel::Globe
        ]
    );
    assert_eq!(q[0].enabled, s.elevation_enabled);
    assert_eq!(GPoint::new(q[0].lat, q[0].lon), centre("JO50AA"));
    assert_eq!(map_elevation(&mut sh), "0");
    answer(&mut sh, q[0].seq, 123.4);
    assert_eq!(map_elevation(&mut sh), "123");
    assert!(
        sh.harness
            .query_all_by_role_and_label(Role::TextInput, "Elevation:")
            .any(|n| n.value().as_deref() == Some("123")),
        "tb_Elevation shows 123"
    );
    assert_eq!(sh.calls.borrow().since_mark().network(), 0);
}

/// Type `loc` into the station map's locator box.
fn type_locator(sh: &mut Shell, loc: &str) {
    sh.harness
        .get_by_role_and_label(Role::TextInput, "Locator:")
        .focus();
    sh.settle();
    sh.harness
        .get_by_role_and_label(Role::TextInput, "Locator:")
        .set_text_value_accesskit(loc);
    sh.settle();
}

#[test]
fn stale_elevation_answer_is_dropped() {
    let mut sh = open_map(station(centre("JO50AA")));
    type_locator(&mut sh, "JO60AA");
    type_locator(&mut sh, "JO50AA");
    let q = queries(&sh);
    assert_eq!(q.len(), 3, "A, B, A: {q:?}");
    assert_eq!(GPoint::new(q[1].lat, q[1].lon), centre("JO60AA"));
    assert_eq!(GPoint::new(q[2].lat, q[2].lon), centre("JO50AA"));
    answer(&mut sh, q[0].seq, 111.0);
    answer(&mut sh, q[1].seq, 222.0);
    assert_eq!(map_elevation(&mut sh), "0", "the first A and B are stale");
    answer(&mut sh, q[2].seq, 333.0);
    assert_eq!(map_elevation(&mut sh), "333");

    // Close and reopen: the old answer shows nothing.
    sh.harness
        .query_all_by_role_and_label(Role::Button, "Cancel")
        .last()
        .expect("Cancel")
        .click();
    sh.settle();
    assert!(!map_open(&mut sh));
    sh.calls.borrow_mut().mark();
    sh.harness
        .query_all_by_label("\nMap")
        .next()
        .expect("My's map button")
        .click();
    sh.settle();
    assert_eq!(queries(&sh).len(), 1, "one lookup on open");
    answer(&mut sh, q[2].seq, 444.0);
    assert_eq!(map_elevation(&mut sh), "0");
}

/// `ValidateDetails` asks for the elevation only when the valid position changes; an invalid
/// position drops the pending lookup, so a late answer changes nothing.
#[test]
fn elevation_is_asked_only_for_a_new_position() {
    let mut sh = open_map(station(centre("JO50AA")));
    assert_eq!(queries(&sh).len(), 1, "one lookup on open");
    // (a) A case-only change of the locator keeps the position: no new lookup.
    type_locator(&mut sh, "jo50aa");
    assert_eq!(queries(&sh).len(), 1, "a case change asks again");
    type_locator(&mut sh, "JO60AA");
    let q = queries(&sh);
    assert_eq!(q.len(), 2, "{q:?}");
    assert_eq!(GPoint::new(q[1].lat, q[1].lon), centre("JO60AA"));
    // (b) An incomplete locator clears the position; the late answers change nothing.
    type_locator(&mut sh, "JO6");
    assert_eq!(queries(&sh).len(), 2);
    answer(&mut sh, q[1].seq, 222.0);
    answer(&mut sh, q[0].seq, 111.0);
    assert_eq!(
        map_elevation(&mut sh),
        "0",
        "a late answer updated the display"
    );
    // The valid position again: a fresh lookup, whose answer shows.
    type_locator(&mut sh, "JO60AA");
    let q = queries(&sh);
    assert_eq!(q.len(), 3, "{q:?}");
    answer(&mut sh, q[2].seq, 333.0);
    assert_eq!(map_elevation(&mut sh), "333");
}

fn grid_jobs(sh: &Shell) -> usize {
    sh.calls
        .borrow()
        .since_mark()
        .local_jobs()
        .iter()
        .filter(|c| matches!(c.maintenance(), Some(MaintenanceJob::ElevationGrid { .. })))
        .count()
}

#[test]
fn grid_follows_overlay_and_zoom() {
    let mut s = station(centre("JO50AA"));
    s.gui.stations_map_overlay_elevation = true;
    let sh = open_map(s);
    assert_eq!(queries(&sh).len(), 1);
    assert_eq!(grid_jobs(&sh), 0, "zoom 12: no grid");
    assert_eq!(sh.calls.borrow().since_mark().network(), 0);

    let mut s = station(PRECISE);
    s.gui.stations_map_overlay_elevation = true;
    s.gui.locator_max_length = 10;
    let sh = open_map(s);
    assert_eq!(queries(&sh).len(), 1);
    assert_eq!(grid_jobs(&sh), 1, "zoom 17: the grid");
    assert_eq!(sh.calls.borrow().since_mark().network(), 0);
}

#[test]
fn station_map_opens_no_socket() {
    let server = tile_server();
    let mut sh = shell(station(centre("JO50AA")), BIG);
    sh.state()
        .tile_policy
        .set_provider_override(Some(server.provider()));
    sh.open_options(OptionsTab::Stations);
    sh.calls.borrow_mut().mark();
    sh.harness
        .query_all_by_label("\nMap")
        .next()
        .expect("My's map button")
        .click();
    sh.settle();
    assert!(map_open(&mut sh));
    let until = Instant::now() + Duration::from_secs(2);
    while Instant::now() < until {
        sh.harness.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    // A pan of the map, away from the needle.
    let map = rect_of(
        &airscout::ui::forms::trace::take(&sh.harness.ctx),
        "gm_Callsign",
    );
    gui_ref::dialog::drag(
        &mut sh.harness,
        map.min + vec2(100.0, 100.0),
        map.min + vec2(160.0, 140.0),
    );
    sh.harness.step();
    let probes = airscout::tiles::take_map_probes(&sh.harness.ctx);
    assert!(
        probes
            .iter()
            .any(|p| p.name == "gm_Callsign" && p.url == server.url && p.cached_only),
        "{probes:?}"
    );
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(server.hits(), 0, "the station map opened a socket");
    assert_eq!(sh.calls.borrow().since_mark().network(), 0);
}

fn options_harness(s: &Settings) -> Harness<'static, OptionsDlg> {
    let mut dlg = OptionsDlg::new(s);
    dlg.tab = OptionsTab::Stations;
    let mut h = dialog_harness(dlg, BIG, 1.0, |ctx, dlg| {
        let _ = dlg.show(ctx);
    });
    settled(&mut h);
    h
}

fn last_button(h: &mut Harness<'static, OptionsDlg>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .last()
        .expect("button")
        .click();
    settled(h);
}

fn press(h: &mut Harness<'static, OptionsDlg>, key: Key) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
}

/// `tb_Latitude`, a number field.
fn latitude<'a>(h: &'a Harness<'static, OptionsDlg>) -> egui_kittest::Node<'a> {
    h.get_by(|n| n.role() == Role::SpinButton && n.label().as_deref() == Some("Latitude:"))
}

#[test]
fn ok_without_edit_keeps_stored_position() {
    // Out of range: the Map button is disabled, so the hook opens the map as the button does.
    let mut s = station(centre("JO50AA"));
    s.my_lat = 91.5;
    s.my_lon = 181.25;
    let mut h = options_harness(&s);
    h.state_mut().open_station_map(Who::My);
    settled(&mut h);
    // Tab over the latitude and longitude fields.
    latitude(&h).focus();
    settled(&mut h);
    press(&mut h, Key::Tab);
    press(&mut h, Key::Tab);
    settled(&mut h);
    last_button(&mut h, "OK");
    assert!(h.state_mut().map_dialog().is_none(), "OK closed the map");
    assert_eq!(
        (h.state().draft.my_lat, h.state().draft.my_lon),
        (91.5, 181.25)
    );

    // More decimals than the fields show, through the real button.
    let mut s = station(centre("JO50AA"));
    s.my_lat = 50.012_345_678_9;
    s.my_lon = 10.012_345_678_9;
    let mut h = options_harness(&s);
    h.query_all_by_label("\nMap").next().expect("Map").click();
    settled(&mut h);
    assert!(h.state_mut().map_dialog().is_some());
    latitude(&h).focus();
    settled(&mut h);
    press(&mut h, Key::Tab);
    press(&mut h, Key::Tab);
    settled(&mut h);
    last_button(&mut h, "OK");
    assert!(h.state_mut().map_dialog().is_none());
    assert_eq!(h.state().draft.my_lat.to_bits(), s.my_lat.to_bits());
    assert_eq!(h.state().draft.my_lon.to_bits(), s.my_lon.to_bits());
}

#[test]
fn cancel_keeps_the_overlay_setting() {
    let s = station(centre("JO50AA"));
    assert!(!s.gui.stations_map_overlay_elevation);
    for close in ["Cancel", "Escape", "×"] {
        let mut h = options_harness(&s);
        h.query_all_by_label("\nMap").next().expect("Map").click();
        settled(&mut h);
        h.get_by_label(OVERLAY).click();
        settled(&mut h);
        match close {
            "Escape" => {
                tap(&mut h, Key::Escape);
                settled(&mut h);
            }
            label => last_button(&mut h, label),
        }
        assert!(
            h.state_mut().map_dialog().is_none(),
            "{close} closed the map"
        );
        assert!(
            !h.state().draft.gui.stations_map_overlay_elevation,
            "{close} wrote the overlay"
        );
        assert_eq!(
            (h.state().draft.my_lat, h.state().draft.my_lon),
            (s.my_lat, s.my_lon)
        );
    }
    let mut h = options_harness(&s);
    h.query_all_by_label("\nMap").next().expect("Map").click();
    settled(&mut h);
    h.get_by_label(OVERLAY).click();
    settled(&mut h);
    last_button(&mut h, "OK");
    assert!(h.state_mut().map_dialog().is_none());
    assert!(h.state().draft.gui.stations_map_overlay_elevation);
}

#[test]
fn enter_is_ok_with_the_typed_locator() {
    let s = station(centre("JO50AA"));
    let mut h = options_harness(&s);
    h.query_all_by_label("\nMap").next().expect("Map").click();
    settled(&mut h);
    h.get_by_role_and_label(Role::TextInput, "Locator:").focus();
    settled(&mut h);
    h.get_by_role_and_label(Role::TextInput, "Locator:")
        .set_text_value_accesskit("JO60AA");
    settled(&mut h);
    tap(&mut h, Key::Enter);
    settled(&mut h);
    assert!(h.state_mut().map_dialog().is_none(), "Enter is OK");
    let want = centre("JO60AA");
    assert_eq!(
        GPoint::new(h.state().draft.my_lat, h.state().draft.my_lon),
        want
    );
}

/// The dialog draws `gm_Callsign` with the shared `StationMap` and never builds a layer itself:
/// the layer comes from `MapTiles` (online like the main map, else cache-only; owner 2026-11-30).
#[test]
fn station_map_builds_no_online_layer() {
    let code: String = include_str!("../src/ui/dialogs/map_station.rs")
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        code.contains("map.show_with("),
        "gm_Callsign is not the StationMap"
    );
    for bad in ["tile_layer", "HttpOptions", "HttpTiles"] {
        assert!(!code.contains(bad), "map_station.rs names `{bad}`");
    }
}

/// The call sign and locator boxes in every state of their text and fill, in dark mode.
#[test]
fn station_states_are_readable_in_dark_mode() {
    let c = centre("JO50AA");
    let cases = [
        ("valid locator, precise position", PRECISE, None, false),
        ("valid locator, locator centre", c, None, false),
        ("invalid locator", c, Some("JO50A!"), false),
        ("empty locator", c, Some(""), false),
        // The drag gives a precise position, but the focused box keeps the typed text.
        ("invalid locator, needle dragged", c, Some("JO50A!"), true),
    ];
    let mut low = Vec::new();
    for (case, pos, typed, drag) in cases {
        let mut h = in_theme(egui::Theme::Dark, || {
            dlg_harness("TE1ST", pos, &Settings::default(), BIG)
        });
        if let Some(text) = typed {
            h.get_by_role_and_label(Role::TextInput, "Locator:").focus();
            h.run();
            h.get_by_role_and_label(Role::TextInput, "Locator:")
                .set_text_value_accesskit(text);
            h.run();
            assert_eq!(text_value(&h, "Locator:"), text, "{case}");
        }
        if drag {
            drag_needle(&mut h, vec2(40.0, 30.0));
            assert_eq!(text_value(&h, "Locator:"), "JO50A!", "{case}");
            assert_eq!(
                h.state().dlg.locator_fill().0,
                palette::VALID_BG,
                "{case}: the drag gives the precise fill"
            );
        }
        let (trace, _) = settled(&mut h);
        assert!(h.ctx.global_style().visuals.dark_mode, "{case}");
        let mut skip = map_rects(&trace);
        skip.extend(disabled_rects(&h));
        let base = h.ctx.global_style().visuals.panel_fill;
        low.extend(
            low_contrast(h.output(), base, &skip)
                .into_iter()
                .map(|l| (case, l)),
        );
    }
    assert!(low.is_empty(), "{low:#?}");
}
