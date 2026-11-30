//! `PlaneHistoryDlg` on the shared Designer frame at its Designer layout (Phase 5 Task 18).
//!
//! The layout cases draw the dialog alone ([`observe_plane_history_dlg`]); the behaviour cases
//! open it through its Analysis tab opener in the app shell with `CountingServices`, and answer
//! its jobs as a worker would (the export by running the real job on the shell's data dir).

mod gui_ref;

use airscout::analysis::{self, AnalysisJob};
use airscout::app::BottomTab;
use airscout::exports::{plane_file_name, HexOrCall};
use airscout::history::HistoryData;
use airscout::jobs::{JobCtx, JobEvent};
use airscout::ui::dialogs::plane_history::{self, PlaneHistoryDlg, PlaneHistoryResult};
use airscout::ui::forms::trace::{self, Entry};
use as_aircraft::positions::{AircraftPosition, PositionDb};
use as_aircraft::{PlaneCategory, PlaneInfo};
use as_settings::Settings;
use chrono::{DateTime, Duration, TimeZone, Utc};
use eframe::egui::accesskit::Role;
use eframe::egui::{vec2, Event, Key, Modifiers, Rect, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use gui_ref::adapters::{observe_plane_history_dlg, observe_plane_history_dlg_with};
use gui_ref::dialog::{dialog_harness, fit_failures, settled, RENDER_SETTINGS};
use gui_ref::fidelity::{
    assert_allowlist, assert_designer_rects, assert_runtime_rect, assert_window,
};
use gui_ref::shell::{shell, Shell};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

const LARGE: Vec2 = vec2(1366.0, 768.0);

/// The Designer controls with a Designer rect.
const DESIGNER: [&str; 9] = [
    "label4",
    "label1",
    "cb_Hex",
    "label3",
    "label2",
    "cb_Call",
    "btn_Export",
    "btn_Close",
    "ss_Main",
];

const COLLECTING: &str = "Collecting data, please wait...";

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2024, 5, 1, 12, 0, 0).unwrap()
}

/// `[x, y]` `w`×`h` in the client.
fn at(client: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(client.min + vec2(x, y), vec2(w, h))
}

fn entry_text(trace: &[Entry], name: &str) -> String {
    trace
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("`{name}` not in the trace"))
        .text
        .clone()
}

#[test]
fn plane_history_dlg_matches_designer() {
    assert_allowlist("PlaneHistoryDlg");
    let long = format!(
        "Ready. Saved as /data/TE1ST/{}/Tmp/{}.",
        "x".repeat(80),
        plane_file_name("TE1ST", t0(), t0() + Duration::seconds(60))
    );
    for (size, ppp) in RENDER_SETTINGS {
        let at_ = format!("{size:?} ppp {ppp}");
        let waiting = observe_plane_history_dlg(size, ppp);
        let ready = observe_plane_history_dlg_with(size, ppp, |d| {
            d.set_lists(vec!["AAAAAA".into()], vec!["TE1ST".into()]);
            d.status = "Ready.".into();
        });
        let saved = observe_plane_history_dlg_with(size, ppp, |d| {
            d.set_lists(vec!["AAAAAA".into()], vec!["TE1ST".into()]);
            d.status = long.clone();
        });
        for o in [&waiting, &ready, &saved] {
            assert_window("PlaneHistoryDlg", &o.trace);
            assert_designer_rects("PlaneHistoryDlg", &o.trace, &DESIGNER);
            let fails = fit_failures("PlaneHistoryDlg", &o.trace, &o.fits, &[]);
            assert!(fails.is_empty(), "{at_}: {fails:#?}");
            assert_eq!(o.frame.client.size(), vec2(352.0, 262.0), "{at_}");
            // `ss_Main` docks at the bottom of the client; its label is inset as in
            // `widgets::status_strip`.
            let c = o.frame.client;
            assert_runtime_rect(
                &o.trace,
                "tsl_Status",
                &["ss_Main"],
                at(c, 4.0, 242.5, 344.0, 17.0),
            );
            for name in ["label4", "label1", "label2", "label3", "tsl_Status"] {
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
        assert_eq!(entry_text(&waiting.trace, "tsl_Status"), COLLECTING);
        assert_eq!(entry_text(&ready.trace, "tsl_Status"), "Ready.");
        assert_eq!(entry_text(&saved.trace, "tsl_Status"), long);
    }
    assert_eq!(plane_history::CAPTION, "PlaneHistoryDlg");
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

/// The shell in HISTORY with two positions loaded, on the Analysis tab; the calls are marked.
fn loaded() -> Shell {
    let mut sh = shell(Settings::default(), LARGE);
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

/// Open the dialog through its Analysis tab button; returns the id of its lists job.
fn open(sh: &mut Shell) -> u64 {
    sh.harness
        .get_by_role_and_label(Role::Button, "Export Plane History")
        .click();
    sh.settle();
    assert!(
        sh.state().analysis_ui.plane_dlg.is_some(),
        "the dialog opens"
    );
    sh.calls
        .borrow()
        .last_analysis(|j| matches!(j, AnalysisJob::PlaneLists { .. }))
        .expect("the dialog starts its lists")
}

/// The lists of job `id` arrive and the job ends, as `exports::plane_lists` reports them.
fn lists_done(sh: &mut Shell, id: u64) {
    sh.answer(
        id,
        JobEvent::PlaneLists {
            hexes: vec!["AAAAAA".into()],
            calls: vec!["TE1ST".into()],
        },
    );
    sh.answer(id, JobEvent::Done("Ready.".into()));
}

/// Whether `node` lies inside a modal (the dialog, or an open drop-down).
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

/// The nodes of `role` inside the dialog, in tree order.
fn dialog_nodes<'a, S>(h: &'a Harness<'static, S>, role: Role) -> Vec<Node<'a>> {
    h.get_all_by_role(role).filter(in_dialog).collect()
}

fn dialog_button<'a, S>(h: &'a Harness<'static, S>, label: &'a str) -> Node<'a> {
    h.get_all_by_role_and_label(Role::Button, label)
        .find(in_dialog)
        .unwrap_or_else(|| panic!("{label} in the dialog"))
}

/// The status strip text of the dialog in the last pass (the main window has a `tsl_Status` of
/// its own).
fn strip(sh: &Shell) -> String {
    let client = airscout::ui::forms::dialog::last_frame(&sh.harness.ctx, plane_history::DIALOG_ID)
        .expect("the dialog is drawn")
        .client;
    trace::take(&sh.harness.ctx)
        .into_iter()
        .find(|e| e.name == "tsl_Status" && client.contains_rect(e.rect))
        .expect("the dialog draws tsl_Status")
        .text
}

fn dlg(sh: &mut Shell) -> &mut PlaneHistoryDlg {
    sh.state()
        .analysis_ui
        .plane_dlg
        .as_mut()
        .expect("the dialog is open")
}

#[test]
fn plane_history_open_starts_only_its_lists() {
    let mut sh = loaded();
    let id = open(&mut sh);
    let since = sh.calls.borrow().since_mark();
    assert_eq!(since.network(), 0, "opening makes no network request");
    let jobs = since.local_jobs();
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0].id, Some(id));
    assert!(
        matches!(jobs[0].analysis(), Some(AnalysisJob::PlaneLists { from, to })
            if *from == t0() && *to == t0() + Duration::seconds(60)),
        "{jobs:?}"
    );
    assert_eq!(since.named("run_analysis").len(), 1);
    assert_eq!(since.named("cancel_analysis").len(), 0);
}

/// The two fields and the two drop-down buttons of the combos, and Export.
fn lists_controls_enabled(sh: &Shell) -> Vec<bool> {
    let h = &sh.harness;
    let mut v: Vec<bool> = dialog_nodes(h, Role::TextInput)
        .iter()
        .chain(dialog_nodes(h, Role::ComboBox).iter())
        .map(|n| !n.accesskit_node().is_disabled())
        .collect();
    v.push(!dialog_button(h, "Export").accesskit_node().is_disabled());
    v
}

#[test]
fn plane_history_disabled_until_lists() {
    let mut sh = loaded();
    let id = open(&mut sh);
    assert_eq!(lists_controls_enabled(&sh), [false; 5]);
    assert!(!dialog_button(&sh.harness, "Close")
        .accesskit_node()
        .is_disabled());
    // The progress text alone enables nothing.
    sh.answer(id, JobEvent::Progress(COLLECTING.into()));
    assert_eq!(lists_controls_enabled(&sh), [false; 5]);
    lists_done(&mut sh, id);
    assert_eq!(lists_controls_enabled(&sh), [true; 5]);
}

/// Type `text` into the dialog field `index` (0 hex, 1 call).
fn type_into<S>(h: &mut Harness<'static, S>, index: usize, text: &str) {
    dialog_nodes(h, Role::TextInput)[index].click();
    h.run();
    dialog_nodes(h, Role::TextInput)[index].type_text(text);
    h.run();
}

fn loaded_dlg_harness() -> Harness<'static, PlaneHistoryDlg> {
    let mut d = PlaneHistoryDlg::new(t0(), t0() + Duration::seconds(60));
    d.set_lists(vec!["AAAAAA".into()], vec!["TE1ST".into()]);
    let mut h = dialog_harness(d, LARGE, 1.0, |ctx, d| {
        d.show(ctx, true);
    });
    settled(&mut h);
    h
}

/// Each combo's field and drop-down button lie inside its Designer rect, side by side.
#[test]
fn plane_history_combo_parts_fit() {
    for (size, ppp) in RENDER_SETTINGS {
        let mut d = PlaneHistoryDlg::new(t0(), t0() + Duration::seconds(60));
        d.set_lists(vec!["AAAAAA".into()], vec!["TE1ST".into()]);
        let mut h = dialog_harness(d, size, ppp, |ctx, d| {
            d.show(ctx, true);
        });
        let (t, _) = settled(&mut h);
        let fields = dialog_nodes(&h, Role::TextInput);
        let buttons = dialog_nodes(&h, Role::ComboBox);
        assert_eq!((fields.len(), buttons.len()), (2, 2));
        for (i, name) in ["cb_Hex", "cb_Call"].into_iter().enumerate() {
            let rect = gui_ref::dialog::rect_of(&t, name);
            let (f, b) = (fields[i].rect(), buttons[i].rect());
            assert!(
                gui_ref::dialog::inside(f, rect) && gui_ref::dialog::inside(b, rect),
                "{size:?} ppp {ppp}: {name} {rect:?}: field {f:?}, button {b:?}"
            );
            assert!(
                f.max.x <= b.min.x + 0.5,
                "{name}: field {f:?} overlaps {b:?}"
            );
        }
    }
}

/// (preservation) Typing in one combo clears the other (`cb_Hex_TextChanged`,
/// `cb_Call_TextChanged`).
#[test]
fn typing_one_combo_clears_the_other() {
    let mut h = loaded_dlg_harness();
    type_into(&mut h, 1, "TE1ST");
    assert_eq!(h.state().call, "TE1ST");
    type_into(&mut h, 0, "AAAAAA");
    assert_eq!(h.state().hex, "AAAAAA");
    assert_eq!(h.state().call, "", "typing a hex clears the call");
    type_into(&mut h, 1, "TE2ST");
    assert_eq!(h.state().call, "TE2ST");
    assert_eq!(h.state().hex, "", "typing a call clears the hex");
}

#[test]
fn plane_history_status_texts() {
    let mut sh = loaded();
    let id = open(&mut sh);
    // `PlaneHistoryDlg_Load` starts the lists, which report "Collecting data, please wait...".
    assert_eq!(strip(&sh), COLLECTING);
    // The real lists job on the shell's data dir: its progress and its "Ready.".
    let data = sh.data_dir.path().to_path_buf();
    let ctx = JobCtx::new(id, Arc::new(AtomicBool::new(false)), sh.events.clone());
    analysis::run(
        &ctx,
        &data,
        AnalysisJob::PlaneLists {
            from: t0(),
            to: t0() + Duration::seconds(60),
        },
    );
    sh.settle();
    assert_eq!(strip(&sh), "Ready.");
    assert!(!dlg(&mut sh).waiting());

    // Export with both fields empty does nothing but say "Ready." (`btn_Export_Click`).
    let before = sh.calls.borrow().all.len();
    dialog_button(&sh.harness, "Export").click();
    sh.settle();
    assert_eq!(sh.calls.borrow().all.len(), before, "no job without a key");
    assert_eq!(strip(&sh), "Ready.");

    // Export with a key says "Getting positions..." at once.
    dlg(&mut sh).call = "TE1ST".into();
    sh.settle();
    dialog_button(&sh.harness, "Export").click();
    sh.settle();
    assert_eq!(strip(&sh), "Getting positions...");

    // A lists job that ends without its lists (cancelled while the dialog is open): "Cancelled.",
    // and the combos stay disabled (`bw_GetHexAndCalls_RunWorkerCompleted`).
    let mut sh = loaded();
    let id = open(&mut sh);
    sh.state().cancel_job(id);
    sh.settle();
    assert_eq!(strip(&sh), "Cancelled.");
    assert_eq!(lists_controls_enabled(&sh), [false; 5]);
    // A late answer of the cancelled job changes nothing.
    lists_done(&mut sh, id);
    assert_eq!(strip(&sh), "Cancelled.");
    assert_eq!(lists_controls_enabled(&sh), [false; 5]);
}

#[test]
fn export_reports_the_path() {
    let mut sh = loaded();
    let data = sh.data_dir.path().to_path_buf();
    let db = PositionDb::open(&data).expect("position db");
    let row = |s: i64| AircraftPosition {
        hex: "AAAAAA".into(),
        call: "TE1ST".into(),
        lat: 50.0,
        lon: 8.0 + s as f64 / 1000.0,
        alt_ft: 30000.0,
        track: 90.0,
        speed_kts: 400.0,
        last_updated: t0() + Duration::seconds(s),
    };
    db.bulk_insert(&[row(0), row(60)]).expect("rows");
    drop(db);
    let id = open(&mut sh);
    lists_done(&mut sh, id);
    dlg(&mut sh).hex = "AAAAAA".into();
    sh.settle();
    dialog_button(&sh.harness, "Export").click();
    sh.settle();
    assert_eq!(strip(&sh), "Getting positions...");
    let (export, job) = {
        let calls = sh.calls.borrow();
        let c = calls
            .all
            .iter()
            .rev()
            .find(|c| matches!(c.analysis(), Some(AnalysisJob::ExportPlane { .. })))
            .expect("Export starts the export")
            .clone();
        (c.id.unwrap(), c.analysis().unwrap().clone())
    };
    let AnalysisJob::ExportPlane { key, from, to } = &job else {
        unreachable!()
    };
    assert_eq!(key, &HexOrCall::Hex("AAAAAA".into()));
    let path = data.join("Tmp").join(plane_file_name("AAAAAA", *from, *to));
    let ctx = JobCtx::new(export, Arc::new(AtomicBool::new(false)), sh.events.clone());
    analysis::run(&ctx, &data, job);
    sh.settle();
    assert!(path.is_file(), "{} written", path.display());
    let want = format!("Ready. Saved as {}.", path.display());
    assert_eq!(dlg(&mut sh).status, want);
    assert_eq!(strip(&sh), want);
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

/// The dialog drawn while open, and every answer that closed it or asked for an export.
struct Keyed {
    dlg: PlaneHistoryDlg,
    closed: bool,
    answers: Vec<PlaneHistoryResult>,
}

fn keyed_harness(call: &str) -> Harness<'static, Keyed> {
    let mut d = PlaneHistoryDlg::new(t0(), t0() + Duration::seconds(60));
    d.set_lists(vec!["AAAAAA".into()], vec!["TE1ST".into()]);
    d.call = call.into();
    let state = Keyed {
        dlg: d,
        closed: false,
        answers: Vec::new(),
    };
    let mut h = dialog_harness(state, LARGE, 1.0, |ctx, s| {
        if !s.closed {
            let r = s.dlg.show(ctx, true);
            if r == PlaneHistoryResult::Close {
                s.closed = true;
            }
            if r != PlaneHistoryResult::Open {
                s.answers.push(r);
            }
        }
    });
    settled(&mut h);
    h
}

/// Enter is Export (the `AcceptButton`); Escape and the × are Close (the `CancelButton`).
#[test]
fn plane_history_keys() {
    let mut h = keyed_harness("TE1ST");
    tap(&mut h, Key::Enter);
    assert_eq!(
        h.state().answers,
        [PlaneHistoryResult::Export(HexOrCall::Call("TE1ST".into()))]
    );

    // Enter in a combo's field is the dialog's Enter.
    let mut h = keyed_harness("");
    type_into(&mut h, 0, "AAAAAA");
    tap(&mut h, Key::Enter);
    assert_eq!(
        h.state().answers,
        [PlaneHistoryResult::Export(HexOrCall::Hex("AAAAAA".into()))]
    );

    let mut h = keyed_harness("TE1ST");
    tap(&mut h, Key::Escape);
    assert_eq!(h.state().answers, [PlaneHistoryResult::Close]);

    let mut h = keyed_harness("TE1ST");
    h.get_by_role_and_label(Role::Button, "×").click();
    for _ in 0..6 {
        h.step();
    }
    assert_eq!(h.state().answers, [PlaneHistoryResult::Close]);

    let mut h = keyed_harness("TE1ST");
    dialog_button(&h, "Close").click();
    for _ in 0..6 {
        h.step();
    }
    assert_eq!(h.state().answers, [PlaneHistoryResult::Close]);

    // The caption is the visible Designer placeholder.
    let h = keyed_harness("");
    h.get_by_label(plane_history::CAPTION);
}
