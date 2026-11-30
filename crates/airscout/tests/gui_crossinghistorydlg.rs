//! `CrossingHistoryDlg` on the shared Designer frame at its Designer layout (Phase 5 Task 19).
//!
//! The layout cases draw the dialog alone ([`observe_crossing_history_dlg`]); the behaviour cases
//! open it through its Analysis tab opener in the app shell with `CountingServices`, and answer
//! its jobs as a worker would.

mod gui_ref;

use airscout::analysis::AnalysisJob;
use airscout::app::BottomTab;
use airscout::crossing_history::CrossingResult;
use airscout::history::HistoryData;
use airscout::jobs::JobEvent;
use airscout::ui::dialogs::crossing_history::{self, CrossingHistoryDlg, CrossingHistoryResult};
use airscout::ui::forms::trace::{self, Entry};
use as_aircraft::{PlaneCategory, PlaneInfo};
use as_settings::{Analysis, Settings};
use chrono::{DateTime, Duration, TimeZone, Utc};
use eframe::egui::accesskit::Role;
use eframe::egui::{vec2, Event, Key, Modifiers, Rect, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use gui_ref::adapters::{observe_crossing_history_dlg, observe_crossing_history_dlg_with};
use gui_ref::dialog::{dialog_harness, fit_failures, settled, RENDER_SETTINGS};
use gui_ref::fidelity::{
    assert_allowlist, assert_designer_rects, assert_runtime_rect, assert_window,
};
use gui_ref::shell::{shell, Shell};

const LARGE: Vec2 = vec2(1366.0, 768.0);

/// The `panel1` children.
const PANEL1: [&str; 7] = [
    "cb_Analysis_CrossingHistory_WithSignlaLevel",
    "label1",
    "ud_Analysis_AmbiguousGap",
    "label2",
    "btn_History_Calculate",
    "btn_History_Export",
    "btn_History_Cancel",
];

const START: &str = "Press Calculate to start...";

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

fn crossing_result(crossings: usize) -> CrossingResult {
    use as_propagation::{PathParams, PropagationPath};
    let path = PropagationPath::new(
        PathParams {
            lat1: 50.0,
            lon1: 8.0,
            h1: 300.0,
            lat2: 50.0,
            lon2: 9.0,
            h2: 300.0,
            qrg_ghz: 10.368,
            radius_km: 8000.0,
            f1_clearance: 0.6,
            step_width_m: 1000.0,
            local_obstruction: f64::MIN,
        },
        0.0,
        0.0,
        true,
    );
    let mut c = pos(0);
    c.potential = 100;
    let n = u32::try_from(crossings).unwrap();
    CrossingResult {
        crossings: vec![c; crossings],
        count_hi: vec![(t0(), n), (t0() + Duration::seconds(60), 0)],
        count_lo: vec![(t0(), 0), (t0() + Duration::seconds(60), 1)],
        path,
    }
}

#[test]
fn crossing_history_dlg_matches_designer() {
    assert_allowlist("CrossingHistoryDlg");
    let long = format!(
        "Export done. Saved as /data/TE1ST/{}/Tmp/Path Crossing History_TE1ST_TE2ST.csv.",
        "x".repeat(150)
    );
    for (size, ppp) in RENDER_SETTINGS {
        let at_ = format!("{size:?} ppp {ppp}");
        let fresh = observe_crossing_history_dlg(size, ppp);
        let result = observe_crossing_history_dlg_with(size, ppp, |d, a| {
            d.set_result(crossing_result(1));
            d.status = "Calculation done, 1 crossings.".into();
            a.crossing_with_signal_level = true;
            a.crossing_ambiguous_gap_s = 100;
        });
        let saved = observe_crossing_history_dlg_with(size, ppp, |d, _| {
            d.set_result(crossing_result(1));
            d.status = long.clone();
        });
        for o in [&fresh, &result, &saved] {
            assert_window("CrossingHistoryDlg", &o.trace);
            assert_designer_rects("CrossingHistoryDlg", &o.trace, &PANEL1);
            assert_designer_rects(
                "CrossingHistoryDlg",
                &o.trace,
                &["ch_Crossing_History", "panel1", "ss_Main"],
            );
            let fails = fit_failures("CrossingHistoryDlg", &o.trace, &o.fits, &[]);
            assert!(fails.is_empty(), "{at_}: {fails:#?}");
            let c = o.frame.client;
            assert_eq!(c.size(), vec2(893.0, 538.0), "{at_}");
            // The chart fills the client above `panel1`, which docks above `ss_Main`.
            let chart = gui_ref::dialog::rect_of(&o.trace, "ch_Crossing_History");
            let panel = gui_ref::dialog::rect_of(&o.trace, "panel1");
            assert_eq!(chart, at(c, 0.0, 0.0, 893.0, 416.0), "{at_}");
            assert_eq!(chart.bottom(), panel.top(), "{at_}");
            assert_eq!(panel, at(c, 0.0, 416.0, 893.0, 100.0), "{at_}");
            // The panel's controls stay inside it.
            for name in PANEL1 {
                let r = entry(&o.trace, name).rect;
                assert!(
                    gui_ref::dialog::inside(r, panel),
                    "{at_}: {name} {r:?} outside panel1 {panel:?}"
                );
            }
            assert_runtime_rect(
                &o.trace,
                "tsl_Main",
                &["ss_Main"],
                at(c, 4.0, 518.5, 885.0, 17.0),
            );
            for name in [
                "label1",
                "label2",
                "cb_Analysis_CrossingHistory_WithSignlaLevel",
                "btn_History_Calculate",
                "btn_History_Export",
                "btn_History_Cancel",
                "tsl_Main",
            ] {
                assert!(
                    o.fits.iter().any(|f| f.name == name),
                    "{at_}: {name} records its painted text"
                );
            }
            // The Rust-only range label is gone: it is not in the C#.
            assert!(
                o.trace.iter().all(|e| !e.text.starts_with("Range")),
                "{at_}: a range label is drawn"
            );
        }
        assert_eq!(entry(&fresh.trace, "tsl_Main").text, START);
        assert_eq!(entry(&saved.trace, "tsl_Main").text, long);
    }
}

#[test]
fn crossing_history_caption_names_the_path() {
    let d = CrossingHistoryDlg::new(t0(), t0() + Duration::seconds(60), None, "TE1ST", "TE2ST");
    assert_eq!(d.caption(), "Path Crossing History: TE1ST >>> TE2ST");
    let mut h = dialog_harness((d, Analysis::default()), LARGE, 1.0, |ctx, (d, a)| {
        d.show(ctx, true, a);
    });
    settled(&mut h);
    h.get_by_label("Path Crossing History: TE1ST >>> TE2ST");
}

// ---- the shell

fn settings(gap: u32) -> Settings {
    let mut s = Settings {
        my_call: "TE1ST".into(),
        dx_call: "TE2ST".into(),
        ..Settings::default()
    };
    s.analysis.crossing_ambiguous_gap_s = gap;
    s
}

/// The shell in HISTORY with two positions loaded, on the Analysis tab; the calls are marked.
fn loaded(gap: u32) -> Shell {
    let mut sh = shell(settings(gap), LARGE);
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
    sh.calls.borrow_mut().mark();
    sh
}

/// Open the dialog through its Analysis tab button.
fn open(sh: &mut Shell) {
    sh.harness
        .get_by_role_and_label(Role::Button, "Crossing History")
        .click();
    sh.settle();
    assert!(
        sh.state().analysis_ui.crossing_dlg.is_some(),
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

fn gap_field<'a, S>(h: &'a Harness<'static, S>) -> Node<'a> {
    h.get_all_by_role(Role::SpinButton)
        .find(in_dialog)
        .expect("the gap field in the dialog")
}

fn enabled<S>(h: &Harness<'static, S>, label: &str) -> bool {
    !dialog_button(h, label).accesskit_node().is_disabled()
}

fn dlg(sh: &mut Shell) -> &mut CrossingHistoryDlg {
    sh.state()
        .analysis_ui
        .crossing_dlg
        .as_mut()
        .expect("the dialog is open")
}

/// The `tsl_Main` text of the dialog in the last pass.
fn strip(sh: &Shell) -> String {
    let client =
        airscout::ui::forms::dialog::last_frame(&sh.harness.ctx, crossing_history::DIALOG_ID)
            .expect("the dialog is drawn")
            .client;
    trace::take(&sh.harness.ctx)
        .into_iter()
        .find(|e| e.name == "tsl_Main" && client.contains_rect(e.rect))
        .expect("the dialog draws tsl_Main")
        .text
}

/// Calculate through the dialog; returns the id of the calculation.
fn calculate(sh: &mut Shell) -> u64 {
    dialog_button(&sh.harness, "Calculate").click();
    sh.settle();
    sh.calls
        .borrow()
        .last_analysis(|j| matches!(j, AnalysisJob::Crossings { .. }))
        .expect("Calculate starts the calculation")
}

#[test]
fn crossing_gap_keeps_stored_value() {
    let mut sh = loaded(150);
    open(&mut sh);
    // `ud_Analysis_AmbiguousGap` shows the stored 150, outside its Designer range 0..=100.
    assert_eq!(
        gap_field(&sh.harness).accesskit_node().numeric_value(),
        Some(150.0)
    );
    // Tab over the field: no edit.
    gap_field(&sh.harness).click();
    sh.settle();
    sh.harness.key_press(Key::Tab);
    sh.settle();
    assert_eq!(sh.state().settings.analysis.crossing_ambiguous_gap_s, 150);
    // Calculate without typing keeps the stored value.
    calculate(&mut sh);
    assert_eq!(sh.state().settings.analysis.crossing_ambiguous_gap_s, 150);

    // Typing 120 stores the Designer maximum 100.
    let mut sh = loaded(150);
    open(&mut sh);
    gap_field(&sh.harness).click();
    sh.settle();
    sh.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    sh.settle();
    gap_field(&sh.harness).type_text("120");
    sh.settle();
    sh.harness.key_press(Key::Tab);
    sh.settle();
    assert_eq!(sh.state().settings.analysis.crossing_ambiguous_gap_s, 100);
}

#[test]
fn crossing_export_disabled_until_result() {
    let mut sh = loaded(10);
    open(&mut sh);
    assert_eq!(strip(&sh), START);
    assert!(enabled(&sh.harness, "Calculate"));
    assert!(!enabled(&sh.harness, "Export to CSV"));
    assert!(enabled(&sh.harness, "Back"));
    let id = calculate(&mut sh);
    assert_eq!(strip(&sh), "Calculating Path....");
    assert!(!enabled(&sh.harness, "Calculate"));
    assert!(!enabled(&sh.harness, "Export to CSV"));
    sh.answer(
        id,
        JobEvent::Progress("Calculating, 0 crossings so far.".into()),
    );
    assert!(!enabled(&sh.harness, "Export to CSV"));
    sh.answer(id, JobEvent::Crossings(Box::new(crossing_result(1))));
    sh.answer(id, JobEvent::Done("Calculation done, 1 crossings.".into()));
    assert_eq!(strip(&sh), "Calculation done, 1 crossings.");
    assert!(enabled(&sh.harness, "Export to CSV"));
    sh.calls.borrow_mut().mark();
    dialog_button(&sh.harness, "Export to CSV").click();
    sh.settle();
    let exports = sh
        .calls
        .borrow()
        .since_mark()
        .named("run_analysis")
        .into_iter()
        .filter(|c| matches!(c.analysis(), Some(AnalysisJob::ExportCrossings { .. })))
        .count();
    assert_eq!(exports, 1);
    assert_eq!(strip(&sh), "Checking ambiguous crossings...");
}

/// A result without crossings: Export starts nothing and keeps the status, as
/// `btn_History_Export_Click` returns at once (`CrossingHistoryDlg.cs:302-309`).
#[test]
fn crossing_export_of_no_crossings_does_nothing() {
    let mut sh = loaded(10);
    open(&mut sh);
    let id = calculate(&mut sh);
    sh.answer(id, JobEvent::Crossings(Box::new(crossing_result(0))));
    sh.answer(id, JobEvent::Done("Calculation done, 0 crossings.".into()));
    assert!(enabled(&sh.harness, "Export to CSV"));
    sh.calls.borrow_mut().mark();
    dialog_button(&sh.harness, "Export to CSV").click();
    sh.settle();
    assert_eq!(
        sh.calls.borrow().since_mark().named("run_analysis").len(),
        0
    );
    assert_eq!(strip(&sh), "Calculation done, 0 crossings.");
}

/// A calculation that ends without its result (superseded by another job while the dialog is
/// open): "Cancelled.", Export stays disabled (`bw_History_RunWorkerCompleted`), and Calculate
/// can run again.
#[test]
fn crossing_superseded_calculation_says_cancelled() {
    let mut sh = loaded(10);
    open(&mut sh);
    let id = calculate(&mut sh);
    sh.state().cancel_job(id);
    sh.settle();
    assert_eq!(strip(&sh), "Cancelled.");
    assert!(!dlg(&mut sh).running);
    assert!(!enabled(&sh.harness, "Export to CSV"));
    assert!(enabled(&sh.harness, "Calculate"));
    // A late answer of the cancelled job changes nothing.
    sh.answer(id, JobEvent::Crossings(Box::new(crossing_result(1))));
    assert_eq!(strip(&sh), "Cancelled.");
    assert!(!enabled(&sh.harness, "Export to CSV"));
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
    dlg: CrossingHistoryDlg,
    analysis: Analysis,
    closed: bool,
    answers: Vec<CrossingHistoryResult>,
}

fn keyed_harness() -> Harness<'static, Keyed> {
    let mut d = CrossingHistoryDlg::new(t0(), t0() + Duration::seconds(60), None, "TE1ST", "TE2ST");
    d.set_result(crossing_result(1));
    let state = Keyed {
        dlg: d,
        analysis: Analysis::default(),
        closed: false,
        answers: Vec::new(),
    };
    let mut h = dialog_harness(state, LARGE, 1.0, |ctx, s| {
        if !s.closed {
            let r = s.dlg.show(ctx, true, &mut s.analysis);
            if r == CrossingHistoryResult::Back {
                s.closed = true;
            }
            if r != CrossingHistoryResult::Open {
                s.answers.push(r);
            }
        }
    });
    settled(&mut h);
    h
}

/// Escape, the × and Back are Back (the `CancelButton`); Enter does nothing (no
/// `AcceptButton`).
#[test]
fn crossing_history_keys() {
    let mut h = keyed_harness();
    tap(&mut h, Key::Enter);
    assert_eq!(h.state().answers, []);

    let mut h = keyed_harness();
    tap(&mut h, Key::Escape);
    assert_eq!(h.state().answers, [CrossingHistoryResult::Back]);

    let mut h = keyed_harness();
    h.get_by_role_and_label(Role::Button, "×").click();
    for _ in 0..6 {
        h.step();
    }
    assert_eq!(h.state().answers, [CrossingHistoryResult::Back]);

    let mut h = keyed_harness();
    dialog_button(&h, "Back").click();
    for _ in 0..6 {
        h.step();
    }
    assert_eq!(h.state().answers, [CrossingHistoryResult::Back]);
}
