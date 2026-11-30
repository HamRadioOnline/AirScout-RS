//! Analysis job ownership (Phase 5 Task 16): the jobs of the Plane History, Crossing History
//! and Traffic dialogs report to the dialog instance that started them; closing a dialog
//! cancels only its own running calculation and detaches its running export.
//!
//! Drawn through the app shell with `CountingServices`; job events go through
//! `AppState::on_event`.

mod gui_ref;

use airscout::analysis::AnalysisJob;
use airscout::app::{BottomTab, JobOwner, MAINT_ID_BASE};
use airscout::crossing_history::CrossingResult;
use airscout::history::HistoryData;
use airscout::jobs::JobEvent;
use airscout::services::ServiceEvent;
use airscout::ui::analysis::{self, analysis_enabled};
use airscout::ui::dialogs::{crossing_history, plane_history, traffic};
use as_aircraft::{PlaneCategory, PlaneInfo};
use as_settings::Settings;
use chrono::{DateTime, Duration, TimeZone, Utc};
use eframe::egui::accesskit::Role;
use eframe::egui::vec2;
use egui_kittest::kittest::{NodeT, Queryable};
use gui_ref::shell::{shell, Shell};

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2024, 5, 1, 12, 0, 0).unwrap()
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

fn settings() -> Settings {
    Settings {
        my_call: "TE1ST".into(),
        dx_call: "TE2ST".into(),
        ..Default::default()
    }
}

fn deliver(sh: &mut Shell, id: u64, event: JobEvent) {
    sh.state().on_event(ServiceEvent::Job { id, event });
    sh.settle();
}

fn last_job(sh: &Shell, f: impl Fn(&AnalysisJob) -> bool) -> u64 {
    sh.calls
        .borrow()
        .last_analysis(f)
        .expect("the job was started")
}

/// The `cancel_analysis` calls since the last mark.
fn cancels(sh: &Shell) -> usize {
    sh.calls
        .borrow()
        .since_mark()
        .named("cancel_analysis")
        .len()
}

/// The shell in HISTORY with two positions loaded, on the Analysis tab.
fn loaded() -> Shell {
    let mut sh = shell(settings(), vec2(1366.0, 768.0));
    assert!(sh.state().set_bottom_tab(BottomTab::Analysis));
    sh.state().enter_history().unwrap();
    let id = last_job(&sh, |j| matches!(j, AnalysisJob::LoadHistory { .. }));
    let positions = vec![pos(0), pos(60)];
    deliver(
        &mut sh,
        id,
        JobEvent::HistoryLoaded(Box::new(HistoryData {
            oldest: Some(positions[0].time),
            youngest: Some(positions[1].time),
            count: 2,
            positions,
        })),
    );
    sh.state().status = "app status".into();
    sh
}

/// Whether `node` lies inside the window whose title starts with `title`: an egui window of that
/// title, or a modal of the Designer dialog frame whose caption starts with `title`.
fn in_window<'a, N: NodeT<'a> + 'a>(node: &N, title: &str) -> bool {
    let mut cur = node.parent();
    while let Some(p) = cur {
        let ak = p.accesskit_node();
        if ak.role() == Role::Window && ak.label().is_some_and(|l| l.starts_with(title)) {
            return true;
        }
        if ak.role() == Role::Dialog
            && p.children_recursive().any(|c| {
                let c = c.accesskit_node();
                c.role() == Role::Label && c.value().is_some_and(|l| l.starts_with(title))
            })
        {
            return true;
        }
        cur = p.parent();
    }
    false
}

/// Click the button `label` inside the window whose title starts with `title`.
fn click_in(sh: &mut Shell, title: &str, label: &str) {
    let node = sh
        .harness
        .query_all_by_label(label)
        .find(|n| in_window(n, title))
        .unwrap_or_else(|| panic!("{label} in {title}"));
    node.click();
    sh.settle();
}

// ---- openers and steps

/// Plane History open; returns the id of its lists job.
fn open_plane(sh: &mut Shell) -> u64 {
    analysis::open_plane_dialog(sh.state());
    sh.settle();
    assert!(sh.state().analysis_ui.plane_dlg.is_some());
    last_job(sh, |j| matches!(j, AnalysisJob::PlaneLists { .. }))
}

/// The lists of the job `id` arrive and the job ends.
fn plane_lists_done(sh: &mut Shell, id: u64) {
    deliver(
        sh,
        id,
        JobEvent::PlaneLists {
            hexes: vec!["AAAAAA".into()],
            calls: vec!["TE1ST".into()],
        },
    );
    deliver(sh, id, JobEvent::Done("Ready.".into()));
}

/// Export through the Plane History dialog; returns the id of the export.
fn plane_export(sh: &mut Shell) -> u64 {
    sh.state().analysis_ui.plane_dlg.as_mut().unwrap().call = "TE1ST".into();
    sh.settle();
    click_in(sh, plane_history::CAPTION, "Export");
    last_job(sh, |j| matches!(j, AnalysisJob::ExportPlane { .. }))
}

fn close_plane(sh: &mut Shell) {
    click_in(sh, plane_history::CAPTION, "Close");
    assert!(sh.state().analysis_ui.plane_dlg.is_none());
}

fn plane_status(sh: &mut Shell) -> String {
    sh.state()
        .analysis_ui
        .plane_dlg
        .as_ref()
        .unwrap()
        .status
        .clone()
}

fn crossing_result() -> CrossingResult {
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
    CrossingResult {
        crossings: vec![c],
        count_hi: vec![(t0(), 1)],
        count_lo: vec![(t0(), 0)],
        path,
    }
}

fn open_crossing(sh: &mut Shell) {
    crossing_history::open(sh.state());
    sh.settle();
    assert!(sh.state().analysis_ui.crossing_dlg.is_some());
}

/// Calculate through the dialog; returns the id of the calculation.
fn crossing_calculate(sh: &mut Shell) -> u64 {
    click_in(sh, "Path Crossing History", "Calculate");
    last_job(sh, |j| matches!(j, AnalysisJob::Crossings { .. }))
}

fn crossing_result_done(sh: &mut Shell, id: u64) {
    deliver(sh, id, JobEvent::Crossings(Box::new(crossing_result())));
    deliver(
        sh,
        id,
        JobEvent::Done("Calculation done, 1 crossings.".into()),
    );
}

/// Export to CSV through the dialog; returns the id of the export.
fn crossing_export(sh: &mut Shell) -> u64 {
    click_in(sh, "Path Crossing History", "Export to CSV");
    last_job(sh, |j| matches!(j, AnalysisJob::ExportCrossings { .. }))
}

fn close_crossing(sh: &mut Shell) {
    click_in(sh, "Path Crossing History", "Back");
    assert!(sh.state().analysis_ui.crossing_dlg.is_none());
}

fn crossing_status(sh: &mut Shell) -> String {
    sh.state()
        .analysis_ui
        .crossing_dlg
        .as_ref()
        .unwrap()
        .status
        .clone()
}

/// Traffic open; its map draws only from the (cold) tile store and builds no tile client.
fn open_traffic(sh: &mut Shell) {
    traffic::open(sh.state());
    sh.settle();
    assert!(sh.state().analysis_ui.traffic_dlg.is_some());
}

/// Show through the dialog; returns the id of the traffic job.
fn traffic_show(sh: &mut Shell) -> u64 {
    click_in(sh, "Show All Traffic", "Show");
    last_job(sh, |j| matches!(j, AnalysisJob::Traffic { .. }))
}

fn close_traffic(sh: &mut Shell) {
    click_in(sh, "Show All Traffic", "Close");
    assert!(sh.state().analysis_ui.traffic_dlg.is_none());
}

fn traffic_status(sh: &mut Shell) -> String {
    sh.state()
        .analysis_ui
        .traffic_dlg
        .as_ref()
        .unwrap()
        .status
        .clone()
}

fn busy(sh: &mut Shell) -> bool {
    sh.state().history.as_ref().unwrap().busy
}

// ---- routing

#[test]
fn plane_progress_goes_to_the_dialog() {
    let mut sh = loaded();
    let id = open_plane(&mut sh);
    let before = sh.state().status.clone();
    deliver(&mut sh, id, JobEvent::Progress("x".into()));
    assert_eq!(plane_status(&mut sh), "x");
    assert_eq!(sh.state().status, before);
}

#[test]
fn plane_export_reports_in_the_dialog() {
    let mut sh = loaded();
    let id = open_plane(&mut sh);
    plane_lists_done(&mut sh, id);
    let export = plane_export(&mut sh);
    assert_ne!(export, id);
    assert_eq!(
        sh.state().analysis_ui.plane_dlg.as_ref().unwrap().job_id,
        export
    );
    assert!(busy(&mut sh));
    let before = sh.state().status.clone();
    deliver(
        &mut sh,
        export,
        JobEvent::Done("Ready. Saved as /data/Tmp/p.csv.".into()),
    );
    assert_eq!(plane_status(&mut sh), "Ready. Saved as /data/Tmp/p.csv.");
    assert_eq!(sh.state().status, before);
    assert!(!busy(&mut sh), "the export released the job slot");
    assert_eq!(
        sh.state().job_owner,
        JobOwner::App,
        "a finished job has no owner"
    );
}

#[test]
fn crossing_failure_goes_to_the_dialog_and_releases_busy() {
    let mut sh = loaded();
    open_crossing(&mut sh);
    let id = crossing_calculate(&mut sh);
    let before = sh.state().status.clone();
    deliver(
        &mut sh,
        id,
        JobEvent::Failed("no elevation model enabled".into()),
    );
    assert_eq!(
        crossing_status(&mut sh),
        "error: no elevation model enabled"
    );
    let dlg = sh.state().analysis_ui.crossing_dlg.as_ref().unwrap();
    assert!(!dlg.running);
    assert_eq!(dlg.error.as_deref(), Some("no elevation model enabled"));
    assert_eq!(sh.state().status, before);
    assert!(!busy(&mut sh));
    assert_eq!(sh.state().job_owner, JobOwner::App);
}

#[test]
fn traffic_progress_and_done_go_to_the_dialog() {
    let mut sh = loaded();
    open_traffic(&mut sh);
    let id = traffic_show(&mut sh);
    assert_eq!(
        traffic_status(&mut sh),
        "Getting positions...",
        "the launch text"
    );
    let before = sh.state().status.clone();
    deliver(
        &mut sh,
        id,
        JobEvent::Progress("1 of 2 positions read".into()),
    );
    assert_eq!(traffic_status(&mut sh), "1 of 2 positions read");
    assert_eq!(sh.state().status, before);
    assert!(busy(&mut sh));
    deliver(&mut sh, id, JobEvent::Done("1 routes".into()));
    assert_eq!(traffic_status(&mut sh), "1 routes");
    assert_eq!(sh.state().status, before);
    assert!(!busy(&mut sh));
}

#[test]
fn crossing_export_reports_in_the_dialog() {
    let mut sh = loaded();
    open_crossing(&mut sh);
    let id = crossing_calculate(&mut sh);
    crossing_result_done(&mut sh, id);
    sh.calls.borrow_mut().mark();
    let export = crossing_export(&mut sh);
    let exports: Vec<_> = sh
        .calls
        .borrow()
        .since_mark()
        .named("run_analysis")
        .into_iter()
        .filter(|c| matches!(c.analysis(), Some(AnalysisJob::ExportCrossings { .. })))
        .collect();
    assert_eq!(exports.len(), 1, "exactly one export");
    assert_eq!(
        sh.state().analysis_ui.crossing_dlg.as_ref().unwrap().job_id,
        export
    );
    assert_eq!(
        crossing_status(&mut sh),
        "Checking ambiguous crossings...",
        "the launch text"
    );
    let before = sh.state().status.clone();
    deliver(
        &mut sh,
        export,
        JobEvent::Progress("Writing 1 crossings...".into()),
    );
    assert_eq!(crossing_status(&mut sh), "Writing 1 crossings...");
    assert_eq!(sh.state().status, before);
    deliver(
        &mut sh,
        export,
        JobEvent::Done("1 crossings written to /data/Tmp/c.csv".into()),
    );
    assert_eq!(
        crossing_status(&mut sh),
        "1 crossings written to /data/Tmp/c.csv"
    );
    assert_eq!(sh.state().status, before);
    assert!(!busy(&mut sh));
}

#[test]
fn maintenance_events_bypass_the_owner() {
    let mut sh = loaded();
    let id = open_plane(&mut sh);
    deliver(&mut sh, id, JobEvent::Progress("lists".into()));
    let owner = sh.state().job_owner;
    assert!(matches!(owner, JobOwner::Plane { .. }), "{owner:?}");
    let maint = MAINT_ID_BASE + 99;
    sh.state().maint.running = Some(maint);
    deliver(&mut sh, maint, JobEvent::Done("maintenance done".into()));
    assert_eq!(sh.state().status, "maintenance done");
    assert_eq!(sh.state().maint.running, None, "the maintenance job ended");
    assert_eq!(plane_status(&mut sh), "lists");
    assert_eq!(sh.state().job_owner, owner);
    assert_eq!(sh.state().current_job_id(), id);
}

/// The direct history load supersedes a running dialog job and owns its own events.
#[test]
fn history_load_is_app_owned() {
    let mut sh = loaded();
    let id = open_plane(&mut sh);
    deliver(&mut sh, id, JobEvent::Progress("lists".into()));
    let owner = sh.state().job_owner;
    assert!(
        sh.state().owns_running_job(owner, id) && matches!(owner, JobOwner::Plane { .. }),
        "the precondition: Plane still owns its running lists job ({owner:?})"
    );
    sh.state().start_history_load();
    assert_eq!(sh.state().job_owner, JobOwner::App);
    let load = sh.state().current_job_id();
    assert_ne!(load, id);
    deliver(&mut sh, load, JobEvent::Progress("loading".into()));
    assert_eq!(sh.state().status, "loading");
    // The superseded lists job never reports again: the dialog says "Cancelled." (Task 18), and
    // the load's text stays out of it.
    assert_eq!(plane_status(&mut sh), plane_history::CANCELLED);
}

// ---- close

#[test]
fn closing_a_running_job_cancels_it() {
    // Plane lists
    let mut sh = loaded();
    let id = open_plane(&mut sh);
    sh.calls.borrow_mut().mark();
    close_plane(&mut sh);
    assert_eq!(cancels(&sh), 1);
    assert_eq!(sh.state().job_owner, JobOwner::App);
    let before = sh.state().status.clone();
    deliver(&mut sh, id, JobEvent::Progress("late".into()));
    assert_eq!(sh.state().status, before);

    // Crossing calculation
    let mut sh = loaded();
    open_crossing(&mut sh);
    let id = crossing_calculate(&mut sh);
    sh.calls.borrow_mut().mark();
    close_crossing(&mut sh);
    assert_eq!(cancels(&sh), 1);
    assert!(!busy(&mut sh));
    let before = sh.state().status.clone();
    deliver(&mut sh, id, JobEvent::Progress("late".into()));
    assert_eq!(sh.state().status, before);

    // Traffic show
    let mut sh = loaded();
    open_traffic(&mut sh);
    let id = traffic_show(&mut sh);
    sh.calls.borrow_mut().mark();
    close_traffic(&mut sh);
    assert_eq!(cancels(&sh), 1);
    assert!(!busy(&mut sh));
    let before = sh.state().status.clone();
    deliver(&mut sh, id, JobEvent::Progress("late".into()));
    assert_eq!(sh.state().status, before);
}

/// (preservation) The last job of each dialog is over: closing cancels nothing.
#[test]
fn closing_after_done_cancels_nothing() {
    // Plane export
    let mut sh = loaded();
    let id = open_plane(&mut sh);
    plane_lists_done(&mut sh, id);
    let export = plane_export(&mut sh);
    deliver(&mut sh, export, JobEvent::Done("written".into()));
    let job = sh.state().current_job_id();
    sh.calls.borrow_mut().mark();
    close_plane(&mut sh);
    assert_eq!(cancels(&sh), 0);
    assert_eq!(sh.state().current_job_id(), job);

    // Crossing export
    let mut sh = loaded();
    open_crossing(&mut sh);
    let id = crossing_calculate(&mut sh);
    crossing_result_done(&mut sh, id);
    let export = crossing_export(&mut sh);
    deliver(&mut sh, export, JobEvent::Done("written".into()));
    let job = sh.state().current_job_id();
    sh.calls.borrow_mut().mark();
    close_crossing(&mut sh);
    assert_eq!(cancels(&sh), 0);
    assert_eq!(sh.state().current_job_id(), job);

    // Traffic show
    let mut sh = loaded();
    open_traffic(&mut sh);
    let id = traffic_show(&mut sh);
    deliver(&mut sh, id, JobEvent::Done("1 routes".into()));
    let job = sh.state().current_job_id();
    sh.calls.borrow_mut().mark();
    close_traffic(&mut sh);
    assert_eq!(cancels(&sh), 0);
    assert_eq!(sh.state().current_job_id(), job);
}

/// (preservation) Closing an old dialog never touches a newer job of another owner.
#[test]
fn closing_an_old_dialog_leaves_the_newer_job() {
    let mut sh = loaded();
    let id = open_plane(&mut sh);
    plane_lists_done(&mut sh, id);
    sh.state().start_history_load();
    let load = sh.state().current_job_id();
    sh.calls.borrow_mut().mark();
    close_plane(&mut sh);
    assert_eq!(cancels(&sh), 0);
    assert_eq!(sh.state().current_job_id(), load);
    deliver(&mut sh, load, JobEvent::Progress("p".into()));
    assert_eq!(sh.state().status, "p");
}

/// (preservation) A payload of a closed dialog's job never reaches a dialog opened later.
#[test]
fn delayed_payload_of_a_closed_dialog_is_dropped() {
    let mut sh = loaded();
    let old = open_plane(&mut sh);
    close_plane(&mut sh);
    let new = open_plane(&mut sh);
    assert_ne!(old, new);
    plane_lists_payload(&mut sh, old);
    let dlg = sh.state().analysis_ui.plane_dlg.as_ref().unwrap();
    assert!(!dlg.loaded && dlg.hexes.is_empty() && dlg.calls.is_empty());
}

fn plane_lists_payload(sh: &mut Shell, id: u64) {
    deliver(
        sh,
        id,
        JobEvent::PlaneLists {
            hexes: vec!["AAAAAA".into()],
            calls: vec!["TE1ST".into()],
        },
    );
}

/// (preservation) The Done of a closed dialog's job leaves the reopened dialog and the app.
#[test]
fn old_done_after_reopen_leaves_the_new_status() {
    let mut sh = loaded();
    let old = open_plane(&mut sh);
    close_plane(&mut sh);
    open_plane(&mut sh);
    let (app, dlg) = (sh.state().status.clone(), plane_status(&mut sh));
    deliver(&mut sh, old, JobEvent::Done("Ready.".into()));
    assert_eq!(sh.state().status, app);
    assert_eq!(plane_status(&mut sh), dlg);
    assert!(sh.state().analysis_ui.plane_dlg.as_ref().unwrap().waiting());
}

/// The bytes of a file that an export would replace.
const OLD: &[u8] = b"old export\n";

fn tmp_file(sh: &Shell, name: &str) -> std::path::PathBuf {
    let tmp = sh.data_dir.path().join("Tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    tmp.join(name)
}

/// The Analysis tab's opener `label` is drawn disabled.
fn opener_disabled(sh: &Shell, label: &str) -> bool {
    sh.harness
        .get_by_role_and_label(Role::Button, label)
        .accesskit_node()
        .is_disabled()
}

/// After the close, the export's texts reach the app status; no job can start meanwhile.
fn assert_detached(sh: &mut Shell, export: u64, path: &std::path::Path) {
    assert_eq!(
        sh.state().status,
        "app status",
        "the close hands over the ownership only, never a text"
    );
    assert_eq!(cancels(sh), 0, "a close never cancels an export");
    assert_eq!(sh.state().job_owner, JobOwner::App);
    assert_eq!(sh.state().current_job_id(), export);
    assert!(busy(sh), "the export still holds the job slot");
    let b = analysis_enabled(sh.state());
    assert!(!b.plane_history && !b.crossing && !b.traffic);
    assert!(opener_disabled(sh, "Export Plane History"));
    assert!(opener_disabled(sh, "Crossing History"));
    deliver(sh, export, JobEvent::Progress("Writing...".into()));
    assert_eq!(sh.state().status, "Writing...");
    assert_eq!(std::fs::read(path).unwrap(), OLD, "the close wrote nothing");
    let done = format!("1 rows written to {}", path.display());
    deliver(sh, export, JobEvent::Done(done.clone()));
    assert_eq!(sh.state().status, done);
    assert!(!busy(sh));
}

/// (preservation of the close guards) Closing a dialog while its export runs lets it finish.
#[test]
fn closing_during_an_export_detaches_it() {
    // Plane export
    let mut sh = loaded();
    let path = tmp_file(
        &sh,
        &airscout::exports::plane_file_name("TE1ST", t0(), t0() + Duration::seconds(60)),
    );
    std::fs::write(&path, OLD).unwrap();
    let id = open_plane(&mut sh);
    plane_lists_done(&mut sh, id);
    let export = plane_export(&mut sh);
    sh.calls.borrow_mut().mark();
    close_plane(&mut sh);
    assert_detached(&mut sh, export, &path);

    // Crossing export
    let mut sh = loaded();
    let (from, to) = {
        open_crossing(&mut sh);
        let d = sh.state().analysis_ui.crossing_dlg.as_ref().unwrap();
        (d.from, d.to)
    };
    let path = tmp_file(
        &sh,
        &airscout::crossing_csv::crossing_file_name("TE1ST", "TE2ST", from, to),
    );
    std::fs::write(&path, OLD).unwrap();
    let id = crossing_calculate(&mut sh);
    crossing_result_done(&mut sh, id);
    let export = crossing_export(&mut sh);
    sh.calls.borrow_mut().mark();
    close_crossing(&mut sh);
    assert_detached(&mut sh, export, &path);
}

/// The number of labels `text` drawn inside the window whose title starts with `title`.
fn labels_in(sh: &Shell, title: &str, text: &str) -> usize {
    sh.harness
        .query_all_by_label(text)
        .filter(|n| in_window(n, title))
        .count()
}

/// A failure of a dialog's job is shown once in that dialog (its status), and still ends the
/// dialog's wait.
#[test]
fn a_dialog_failure_is_shown_once() {
    const ERR: &str = "error: no elevation model enabled";

    // Plane lists
    let mut sh = loaded();
    let id = open_plane(&mut sh);
    deliver(
        &mut sh,
        id,
        JobEvent::Failed("no elevation model enabled".into()),
    );
    assert!(!sh.state().analysis_ui.plane_dlg.as_ref().unwrap().waiting());
    assert_eq!(labels_in(&sh, plane_history::CAPTION, ERR), 1);

    // Crossing calculation
    let mut sh = loaded();
    open_crossing(&mut sh);
    let id = crossing_calculate(&mut sh);
    deliver(
        &mut sh,
        id,
        JobEvent::Failed("no elevation model enabled".into()),
    );
    assert!(
        !sh.state()
            .analysis_ui
            .crossing_dlg
            .as_ref()
            .unwrap()
            .running
    );
    assert_eq!(labels_in(&sh, "Path Crossing History", ERR), 1);

    // Traffic show
    let mut sh = loaded();
    open_traffic(&mut sh);
    let id = traffic_show(&mut sh);
    deliver(
        &mut sh,
        id,
        JobEvent::Failed("no elevation model enabled".into()),
    );
    assert!(sh
        .state()
        .analysis_ui
        .traffic_dlg
        .as_ref()
        .unwrap()
        .error
        .is_some());
    assert_eq!(labels_in(&sh, "Show All Traffic", ERR), 1);
}
