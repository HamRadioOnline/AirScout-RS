//! `TrafficDlg` on the shared Designer frame with its anchored layout and a map that loads
//! tiles like the main map, cache-only while the main map may not download (Phase 5 Task 20,
//! Decisions 10 and 11, owner 2026-11-30).
//!
//! The layout cases draw the dialog alone ([`observe_traffic_dlg`]); the behaviour cases open it
//! through its Analysis tab opener in the app shell with `CountingServices`, and answer its job
//! as a worker would.

mod gui_ref;

use airscout::analysis::AnalysisJob;
use airscout::app::BottomTab;
use airscout::history::HistoryData;
use airscout::jobs::JobEvent;
use airscout::ui::dialogs::traffic::{self, TrafficDlg, TrafficResult};
use airscout::ui::forms::dialog;
use airscout::ui::forms::trace::{self, Entry};
use as_aircraft::{PlaneCategory, PlaneInfo};
use as_geo::latlon::GPoint;
use as_settings::Settings;
use chrono::{DateTime, Duration, TimeZone, Utc};
use eframe::egui::accesskit::Role;
use eframe::egui::{vec2, Event, Key, Modifiers, Rect, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use gui_ref::adapters::{observe_traffic_dlg, observe_traffic_dlg_with};
use gui_ref::dialog::{
    dialog_harness, drag, fit_failures, inside, rect_of, settled, RENDER_SETTINGS,
};
use gui_ref::fidelity::{
    assert_allowlist, assert_designer_rects, assert_runtime_rect, assert_window,
};
use gui_ref::shell::{shell, tile_server, Shell};

const LARGE: Vec2 = vec2(1366.0, 768.0);

/// The `groupBox2` children.
const DATA: [&str; 8] = [
    "label1",
    "dtp_Options_Traffic_Start",
    "label2",
    "dtp_Options_Traffic_Stop",
    "label3",
    "ud_Opacity",
    "btn_Options_Traffic_Show",
    "btn_Options_Traffic_Close",
];

const START: &str = "Press Show to start calculation.";

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2024, 5, 1, 12, 0, 0).unwrap()
}

/// `[x, y]` `w`×`h` in the client.
fn at(client: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(client.min + vec2(x, y), vec2(w, h))
}

fn entry<'a>(trace: &'a [Entry], name: &str) -> &'a Entry {
    trace
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("`{name}` not in the trace"))
}

#[test]
fn traffic_dlg_matches_designer() {
    assert_allowlist("TrafficDlg");
    let long = format!("error: {}", "x".repeat(300));
    for (size, ppp) in RENDER_SETTINGS {
        let at_ = format!("{size:?} ppp {ppp}");
        let fresh = observe_traffic_dlg(size, ppp);
        let calculating = observe_traffic_dlg_with(size, ppp, |d| {
            d.status = "Calculating AAAAAA [12 of 345]".into();
            d.add_routes(vec![vec![GPoint::new(50.0, 8.0), GPoint::new(50.5, 9.0)]]);
            d.opacity = 100;
        });
        let failed = observe_traffic_dlg_with(size, ppp, |d| d.status = long.clone());
        for o in [&fresh, &calculating, &failed] {
            assert_window("TrafficDlg", &o.trace);
            assert_designer_rects("TrafficDlg", &o.trace, &DATA);
            assert_designer_rects(
                "TrafficDlg",
                &o.trace,
                &["groupBox1", "gm_Options_Traffic", "groupBox2"],
            );
            let c = o.frame.client;
            assert_eq!(c.size(), vec2(832.0, 577.0), "{at_}");
            assert_runtime_rect(&o.trace, "ss_Main", &[], at(c, 0.0, 555.0, 832.0, 22.0));
            assert_runtime_rect(
                &o.trace,
                "tsl_Main",
                &["ss_Main"],
                at(c, 4.0, 557.5, 824.0, 17.0),
            );
            let fails = fit_failures("TrafficDlg", &o.trace, &o.fits, &[]);
            assert!(fails.is_empty(), "{at_}: {fails:#?}");
            let group = rect_of(&o.trace, "groupBox2");
            for name in DATA {
                let r = entry(&o.trace, name).rect;
                assert!(
                    inside(r, group),
                    "{at_}: {name} {r:?} outside groupBox2 {group:?}"
                );
            }
            for name in [
                "groupBox1",
                "groupBox2",
                "label1",
                "label2",
                "label3",
                "btn_Options_Traffic_Show",
                "btn_Options_Traffic_Close",
                "tsl_Main",
            ] {
                assert!(
                    o.fits.iter().any(|f| f.name == name),
                    "{at_}: {name} records its painted text"
                );
            }
        }
        assert_eq!(entry(&fresh.trace, "tsl_Main").text, START, "{at_}");
        assert_eq!(entry(&failed.trace, "tsl_Main").text, long, "{at_}");
    }
}

#[test]
fn traffic_initial_layout_is_the_approved_baseline() {
    for (size, ppp) in RENDER_SETTINGS {
        let o = observe_traffic_dlg(size, ppp);
        let c = o.frame.client;
        assert_eq!(c.size(), traffic::TRAFFIC_BASELINE);
        assert_runtime_rect(&o.trace, "groupBox1", &[], at(c, 12.0, 12.0, 808.0, 482.0));
        assert_runtime_rect(&o.trace, "groupBox2", &[], at(c, 12.0, 500.0, 808.0, 55.0));
        assert_runtime_rect(&o.trace, "ss_Main", &[], at(c, 0.0, 555.0, 832.0, 22.0));
        let (group, strip) = (rect_of(&o.trace, "groupBox2"), rect_of(&o.trace, "ss_Main"));
        assert!(
            group.bottom() <= strip.top(),
            "groupBox2 {group:?} overlaps ss_Main {strip:?}"
        );
    }
}

#[test]
fn traffic_resize_handle_moves_the_anchored_groups() {
    // Tall enough that the grown dialog stays inside the window (the frame constrains it).
    let dlg = traffic_dlg();
    let mut h = dialog_harness(dlg, vec2(1366.0, 900.0), 1.0, |ctx, d| {
        d.show(ctx, true);
    });
    let (before_trace, _) = settled(&mut h);
    let before = dialog::last_frame(&h.ctx, traffic::DIALOG_ID)
        .expect("drawn")
        .client;
    let start = before.max - vec2(6.0, 6.0);
    drag(&mut h, start, start + vec2(120.0, 90.0));
    let (trace, _) = settled(&mut h);
    let c = dialog::last_frame(&h.ctx, traffic::DIALOG_ID)
        .expect("drawn")
        .client;
    let grown = c.size() - before.size();
    assert!(
        (grown - vec2(120.0, 90.0)).length() < 1.5,
        "the client grew by {grown:?}"
    );
    // `groupBox1` is anchored on all sides: it grows with the client.
    assert_runtime_rect(
        &trace,
        "groupBox1",
        &[],
        at(c, 12.0, 12.0, 808.0 + grown.x, 482.0 + grown.y),
    );
    // `groupBox2` keeps its distance to the bottom, above the strip, and grows in width.
    assert_runtime_rect(
        &trace,
        "groupBox2",
        &[],
        Rect::from_min_max(
            c.left_bottom() + vec2(12.0, -22.0 - 55.0),
            c.right_bottom() - vec2(12.0, 22.0),
        ),
    );
    assert_runtime_rect(
        &trace,
        "ss_Main",
        &[],
        Rect::from_min_max(c.left_bottom() - vec2(0.0, 22.0), c.right_bottom()),
    );
    // The map fills the group.
    let map = rect_of(&trace, "gm_Options_Traffic");
    let group = rect_of(&trace, "groupBox1");
    assert_eq!(map.min - group.min, vec2(3.0, 16.0));
    assert_eq!(group.max - map.max, vec2(3.0, 3.0));
    // The buttons are anchored Top and Right: they keep their distance to the right edge.
    for name in ["btn_Options_Traffic_Show", "btn_Options_Traffic_Close"] {
        let (old, new) = (rect_of(&before_trace, name), rect_of(&trace, name));
        assert!(
            ((before.right() - old.right()) - (c.right() - new.right())).abs() < 0.5,
            "{name}: {old:?} in {before:?}, {new:?} in {c:?}"
        );
        assert_eq!(new.size(), old.size(), "{name}");
    }
}

fn traffic_dlg() -> TrafficDlg {
    let s = Settings::default();
    let provider =
        airscout::tiles::provider_by_name(&s.gui.map_provider, &s.gui.thunderforest_api_key);
    let mut d = TrafficDlg::new(
        t0(),
        t0() + Duration::hours(1),
        s.area,
        provider,
        Default::default(),
    );
    d.status = START.into();
    d
}

// ---- the shell

fn pos(t: i64) -> PlaneInfo {
    PlaneInfo::new(
        t0() + Duration::seconds(t),
        "TE1ST",
        "",
        "AAAAAA",
        50.0,
        8.0,
        90.0,
        30000.0,
        400.0,
        "A320",
        "Airbus",
        "A320",
        PlaneCategory::Medium,
    )
}

fn settings() -> Settings {
    Settings {
        my_call: "TE1ST".into(),
        dx_call: "TE2ST".into(),
        ..Settings::default()
    }
}

/// The shell in HISTORY with two positions loaded, on the Analysis tab; the calls are marked.
fn loaded() -> Shell {
    let mut sh = shell(settings(), LARGE);
    assert!(sh.state().set_bottom_tab(BottomTab::Analysis));
    sh.state().enter_history().expect("HISTORY");
    sh.settle();
    let id = sh
        .calls
        .borrow()
        .last_analysis(|j| matches!(j, AnalysisJob::LoadHistory { .. }))
        .expect("HISTORY loads the history");
    let positions = vec![pos(0), pos(60)];
    sh.answer(
        id,
        JobEvent::HistoryLoaded(Box::new(HistoryData {
            oldest: Some(positions[0].time),
            youngest: Some(positions[1].time),
            count: 2,
            positions,
        })),
    );
    sh.state().status = "app status".into();
    sh.calls.borrow_mut().mark();
    sh
}

/// Open the dialog through its Analysis tab button.
fn open(sh: &mut Shell) {
    sh.harness
        .get_by_role_and_label(Role::Button, "Show All Traffic")
        .click();
    sh.settle();
    assert!(
        sh.state().analysis_ui.traffic_dlg.is_some(),
        "the dialog opens"
    );
}

/// Whether `node` lies inside a modal (the dialog).
fn in_dialog<'a>(node: &impl NodeT<'a>) -> bool {
    let mut cur = node.parent();
    while let Some(p) = cur {
        if p.accesskit_node().role() == Role::Dialog {
            return true;
        }
        cur = p.parent();
    }
    false
}

fn dialog_button<'a, S>(h: &'a Harness<'static, S>, label: &'a str) -> Node<'a> {
    h.get_all_by_role_and_label(Role::Button, label)
        .find(in_dialog)
        .unwrap_or_else(|| panic!("{label} in the dialog"))
}

fn enabled<S>(h: &Harness<'static, S>, label: &str) -> bool {
    !dialog_button(h, label).accesskit_node().is_disabled()
}

fn opacity_field<'a, S>(h: &'a Harness<'static, S>) -> Node<'a> {
    h.get_all_by_role(Role::SpinButton)
        .find(in_dialog)
        .expect("ud_Opacity in the dialog")
}

fn dlg(sh: &mut Shell) -> &mut TrafficDlg {
    sh.state()
        .analysis_ui
        .traffic_dlg
        .as_mut()
        .expect("the dialog is open")
}

/// The `tsl_Main` text of the dialog in the last pass.
fn strip(sh: &Shell) -> String {
    let client = dialog::last_frame(&sh.harness.ctx, traffic::DIALOG_ID)
        .expect("the dialog is drawn")
        .client;
    trace::take(&sh.harness.ctx)
        .into_iter()
        .find(|e| e.name == "tsl_Main" && client.contains_rect(e.rect))
        .expect("the dialog draws tsl_Main")
        .text
}

/// Show through the dialog; returns the id of the traffic job.
fn show(sh: &mut Shell) -> u64 {
    dialog_button(&sh.harness, "Show").click();
    sh.settle();
    sh.calls
        .borrow()
        .last_analysis(|j| matches!(j, AnalysisJob::Traffic { .. }))
        .expect("Show starts the traffic job")
}

fn cancels(sh: &Shell) -> usize {
    sh.calls
        .borrow()
        .since_mark()
        .named("cancel_analysis")
        .len()
}

/// Run passes for `secs` of wall-clock time, so the tile loader threads get to run.
fn run_for(sh: &mut Shell, secs: f32) {
    let start = std::time::Instant::now();
    while start.elapsed().as_secs_f32() < secs {
        sh.harness.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// While the main map may not download (no `AppState::tile_policy` HTTP cache) the map draws only from the tile store;
/// with the cache cold it stays blank and opens no socket, also while it is panned.
#[test]
fn traffic_map_opens_no_socket() {
    let server = tile_server();
    let mut sh = loaded();
    sh.state()
        .tile_policy
        .set_provider_override(Some(server.provider()));
    assert!(airscout::tiles::tiles_cache_dir(sh.data_dir.path()).is_dir());
    open(&mut sh);
    run_for(&mut sh, 2.0);
    let map = rect_of(&trace::take(&sh.harness.ctx), "gm_Options_Traffic");
    drag(
        &mut sh.harness,
        map.center(),
        map.center() + vec2(80.0, 40.0),
    );
    run_for(&mut sh, 0.5);
    sh.harness.step();
    let probes = airscout::tiles::take_map_probes(&sh.harness.ctx);
    assert!(
        probes
            .iter()
            .any(|p| p.name == "gm_Options_Traffic" && p.url == server.url && p.cached_only),
        "{probes:?}"
    );
    assert_eq!(server.hits(), 0, "the traffic map opened a socket");
    assert_eq!(sh.calls.borrow().since_mark().network(), 0);
}

#[test]
fn traffic_status_texts() {
    let mut sh = loaded();
    open(&mut sh);
    assert_eq!(strip(&sh), START);
    assert!(enabled(&sh.harness, "Show"));
    let id = show(&mut sh);
    assert_eq!(strip(&sh), "Getting positions...");
    assert!(!enabled(&sh.harness, "Show"));
    sh.answer(id, JobEvent::Progress("Calculating AAAAAA [1 of 2]".into()));
    assert_eq!(strip(&sh), "Calculating AAAAAA [1 of 2]");
    let route = vec![GPoint::new(50.0, 8.0), GPoint::new(50.1, 8.1)];
    sh.answer(id, JobEvent::Routes(vec![route]));
    assert_eq!(dlg(&mut sh).route_count(), 1);
    sh.answer(id, JobEvent::Done("1 routes of 2 planes".into()));
    assert_eq!(strip(&sh), "1 routes of 2 planes");
    assert!(enabled(&sh.harness, "Show"));

    // A failure shows once, as the status text.
    let id = show(&mut sh);
    assert_eq!(dlg(&mut sh).route_count(), 0, "Show clears the routes");
    sh.answer(id, JobEvent::Failed("db broken".into()));
    assert_eq!(strip(&sh), "error: db broken");
    assert!(enabled(&sh.harness, "Show"));

    // A job that ends without its Done (superseded while the dialog is open): "Cancelled.".
    let id = show(&mut sh);
    sh.state().cancel_job(id);
    sh.settle();
    assert_eq!(strip(&sh), "Cancelled.");
    assert!(enabled(&sh.harness, "Show"));
    // A late answer of the cancelled job changes nothing.
    sh.answer(id, JobEvent::Progress("Calculating AAAAAA [2 of 2]".into()));
    assert_eq!(strip(&sh), "Cancelled.");

    assert_eq!(
        sh.state().status,
        "app status",
        "the app status keeps its text"
    );
}

/// `ud_Opacity` (10..=100, default 10): Tab over it changes nothing; typed text is clamped.
#[test]
fn traffic_opacity_tab_over_keeps_the_value() {
    let mut sh = loaded();
    open(&mut sh);
    assert_eq!(
        opacity_field(&sh.harness).accesskit_node().numeric_value(),
        Some(10.0)
    );
    opacity_field(&sh.harness).click();
    sh.settle();
    sh.harness.key_press(Key::Tab);
    sh.settle();
    assert_eq!(dlg(&mut sh).opacity, 10);

    for (typed, stored) in [("150", 100), ("5", 10), ("55", 55)] {
        opacity_field(&sh.harness).click();
        sh.settle();
        sh.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        sh.settle();
        opacity_field(&sh.harness).type_text(typed);
        sh.settle();
        sh.harness.key_press(Key::Tab);
        sh.settle();
        assert_eq!(dlg(&mut sh).opacity, stored, "typed {typed}");
    }
}

// ---- keys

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
    for _ in 0..4 {
        h.step();
    }
}

/// The dialog drawn while open, and every answer other than `Open`.
struct Keyed {
    dlg: TrafficDlg,
    closed: bool,
    answers: Vec<TrafficResult>,
}

fn keyed_harness() -> Harness<'static, Keyed> {
    let state = Keyed {
        dlg: traffic_dlg(),
        closed: false,
        answers: Vec::new(),
    };
    let mut h = dialog_harness(state, LARGE, 1.0, |ctx, s| {
        if !s.closed {
            let r = s.dlg.show(ctx, true);
            if r == TrafficResult::Close {
                s.closed = true;
            }
            if r != TrafficResult::Open {
                s.answers.push(r);
            }
        }
    });
    settled(&mut h);
    h
}

/// Enter is Close (the `AcceptButton`), and so are the × and Close; Escape does nothing (no
/// `CancelButton`).
#[test]
fn traffic_enter_closes() {
    let mut h = keyed_harness();
    tap(&mut h, Key::Enter);
    assert_eq!(h.state().answers, [TrafficResult::Close]);

    let mut h = keyed_harness();
    tap(&mut h, Key::Escape);
    assert_eq!(h.state().answers, []);

    let mut h = keyed_harness();
    h.get_by_role_and_label(Role::Button, "×").click();
    for _ in 0..6 {
        h.step();
    }
    assert_eq!(h.state().answers, [TrafficResult::Close]);

    let mut h = keyed_harness();
    dialog_button(&h, "Close").click();
    for _ in 0..6 {
        h.step();
    }
    assert_eq!(h.state().answers, [TrafficResult::Close]);

    // In the app, Enter closes the dialog and cancels its running job.
    let mut sh = loaded();
    open(&mut sh);
    show(&mut sh);
    sh.calls.borrow_mut().mark();
    tap(&mut sh.harness, Key::Enter);
    sh.settle();
    assert!(sh.state().analysis_ui.traffic_dlg.is_none(), "Enter closes");
    assert_eq!(cancels(&sh), 1, "the running job is cancelled");
}
