//! `CleanupDlg` on the shared Designer frame at its Designer layout (Phase 5 Task 10).
//!
//! The layout, text and runner cases draw a `CleanupDlg` through `ui::dialogs::cleanup::show`
//! with an injected runner; the startup cases draw it through the window root with the real
//! runner.

mod gui_ref;

use airscout::cleanup::{CleanupDlg, CleanupOutcome, CleanupPlan};
use airscout::ui::dialogs::cleanup;
use eframe::egui::{self, vec2, Event, Key, Modifiers, Rect, Vec2};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use gui_ref::adapters::observe_cleanup_dlg;
use gui_ref::dialog::{dialog_harness, fit_failures, settled, RENDER_SETTINGS};
use gui_ref::fidelity::{assert_designer_rects, assert_runtime_rect, assert_window};
use gui_ref::shell::{root_outcome, root_shell};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const LARGE: Vec2 = vec2(1366.0, 768.0);

/// The seven Designer controls the port draws.
const DESIGNER: [&str; 7] = [
    "label1",
    "cb_UserSettings",
    "cb_AirScout_Database",
    "cb_ScoutBase_Database",
    "cb_TmpFiles",
    "btn_OK",
    "btn_Cancel",
];

/// A runner that deletes nothing and fails on the Tmp directory.
fn deny(_plan: &CleanupPlan, data_dir: &Path, _settings: &Path) -> Result<(), Vec<String>> {
    Err(vec![format!("{}: denied", data_dir.join("Tmp").display())])
}

/// The plans [`record_then_fail`] got, in order.
static RECORDED: Mutex<Vec<CleanupPlan>> = Mutex::new(Vec::new());

/// A runner that records its plan, deletes nothing, fails the first time and succeeds after.
fn record_then_fail(
    plan: &CleanupPlan,
    data_dir: &Path,
    _settings: &Path,
) -> Result<(), Vec<String>> {
    let mut v = RECORDED.lock().unwrap_or_else(|e| e.into_inner());
    v.push(plan.clone());
    if v.len() == 1 {
        Err(vec![format!("{}: denied", data_dir.join("Tmp").display())])
    } else {
        Ok(())
    }
}

/// A synthetic settings path and data directory under a fresh temp directory.
fn paths() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).expect("data dir");
    let settings = dir.path().join("settings.toml");
    (dir, settings, data)
}

fn harness(dlg: CleanupDlg, size: Vec2, ppp: f32) -> Harness<'static, CleanupDlg> {
    dialog_harness(dlg, size, ppp, cleanup::show)
}

/// Step `h` until the cleanup worker is done (at most two seconds), then settle.
fn wait_idle(h: &mut Harness<'static, CleanupDlg>) {
    let until = Instant::now() + Duration::from_secs(2);
    while h.state().busy() {
        assert!(Instant::now() < until, "the cleanup worker did not finish");
        std::thread::sleep(Duration::from_millis(2));
        h.step();
    }
    settled(h);
}

/// Click the button of role `Button` named `label`, then wait for the worker.
fn click_button(h: &mut Harness<'static, CleanupDlg>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    h.step();
    h.step();
    wait_idle(h);
}

/// The dialog after Continue failed on the Tmp directory.
fn failed(dlg: CleanupDlg, size: Vec2, ppp: f32) -> Harness<'static, CleanupDlg> {
    let mut dlg = dlg;
    dlg.set_runner(deny);
    let mut h = harness(dlg, size, ppp);
    settled(&mut h);
    click_button(&mut h, "Continue");
    h
}

fn entry_text(trace: &[airscout::ui::forms::trace::Entry], name: &str) -> String {
    trace
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("`{name}` not in the trace"))
        .text
        .clone()
}

/// `[x, y]` `w`×`h` in the client.
fn at(client: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(client.min + vec2(x, y), vec2(w, h))
}

/// A Rust-only button that grows to fit its egui text (D-004): drawn once at the root, at the
/// corner and height of `designer`, at least as wide, and inside the `client`.
fn assert_grown_rect(
    trace: &[airscout::ui::forms::trace::Entry],
    name: &str,
    designer: Rect,
    client: Rect,
) {
    let entries: Vec<_> = trace.iter().filter(|e| e.name == name).collect();
    assert_eq!(entries.len(), 1, "{name} drawn {} times", entries.len());
    let got = entries[0].rect;
    assert!(
        entries[0].path.is_empty(),
        "{name} at {:?}",
        entries[0].path
    );
    let close = |a: f32, b: f32| (a - b).abs() <= 0.5;
    assert!(
        close(got.min.x, designer.min.x)
            && close(got.min.y, designer.min.y)
            && close(got.height(), designer.height())
            && got.width() >= designer.width() - 0.5
            && got.max.x <= client.max.x,
        "{name} drawn at {got:?}, Designer {designer:?}, client {client:?}"
    );
}

#[test]
fn cleanup_dlg_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at_ = format!("{size:?} ppp {ppp}");
        let o = observe_cleanup_dlg(size, ppp);
        assert_window("CleanupDlg", &o.trace);
        assert_designer_rects("CleanupDlg", &o.trace, &DESIGNER);
        let fails = fit_failures("CleanupDlg", &o.trace, &o.fits, &[]);
        assert!(fails.is_empty(), "{at_}: {fails:#?}");
        assert_eq!(o.frame.client.size(), vec2(624.0, 370.0), "{at_}");
        let c = o.frame.client;
        assert_runtime_rect(
            &o.trace,
            "cb_Cleanup_Tiles",
            &[],
            at(c, 42.0, 317.0, 229.0, 20.0),
        );
        assert_runtime_rect(
            &o.trace,
            "lbl_Cleanup_Status",
            &[],
            at(c, 42.0, 340.0, 540.0, 18.0),
        );
        assert_eq!(entry_text(&o.trace, "lbl_Cleanup_Status"), "", "{at_}");
        assert!(
            o.trace
                .iter()
                .all(|e| e.name != "btn_Cleanup_ContinueAnyway"),
            "{at_}: Continue anyway drawn before a failure"
        );

        // The failure state.
        let (_dir, settings, data) = paths();
        let mut h = failed(CleanupDlg::new(settings, data), size, ppp);
        let (trace, fits) = settled(&mut h);
        let frame = airscout::ui::forms::dialog::last_frame(&h.ctx, cleanup::DIALOG_ID)
            .expect("CleanupDlg drawn");
        assert_window("CleanupDlg", &trace);
        assert_designer_rects("CleanupDlg", &trace, &DESIGNER);
        let fails = fit_failures("CleanupDlg", &trace, &fits, &[]);
        assert!(fails.is_empty(), "{at_} failed: {fails:#?}");
        let c = frame.client;
        assert_runtime_rect(
            &trace,
            "cb_Cleanup_Tiles",
            &[],
            at(c, 42.0, 317.0, 229.0, 20.0),
        );
        assert_runtime_rect(
            &trace,
            "lbl_Cleanup_Status",
            &[],
            at(c, 42.0, 340.0, 540.0, 18.0),
        );
        assert_grown_rect(
            &trace,
            "btn_Cleanup_ContinueAnyway",
            at(c, 466.0, 276.0, 114.0, 29.0),
            c,
        );
    }
}

#[test]
fn cleanup_tmp_shows_its_directory() {
    let (_dir, settings, data) = paths();
    let mut h = harness(CleanupDlg::new(settings, data.clone()), LARGE, 1.0);
    let (trace, _) = settled(&mut h);
    let text = entry_text(&trace, "cb_TmpFiles");
    let tail = format!("  [{}]", data.join("Tmp").display());
    assert_eq!(text, format!("Tmp Directory{tail}"));
    h.get_by_role_and_label(Role::CheckBox, &text);
}

#[test]
fn cleanup_failure_shows_retry_and_message() {
    let (_dir, settings, data) = paths();
    let mut h = failed(CleanupDlg::new(settings, data.clone()), LARGE, 1.0);
    let (trace, _) = settled(&mut h);
    assert_eq!(entry_text(&trace, "btn_OK"), "Retry");
    let status = entry_text(&trace, "lbl_Cleanup_Status");
    let tmp = data.join("Tmp").display().to_string();
    assert!(status.starts_with(&tmp), "{status:?}");
    assert!(!status.contains('\n'), "{status:?}");
    assert_eq!(
        entry_text(&trace, "btn_Cleanup_ContinueAnyway"),
        "Continue anyway"
    );
    h.get_by_role_and_label(Role::Button, "Retry");
    assert!(h.state().outcome.is_none());
    // A Retry runs the first plan, so the boxes are locked.
    let tmp_text = entry_text(&trace, "cb_TmpFiles");
    assert!(
        h.get_by_role_and_label(Role::CheckBox, &tmp_text)
            .accesskit_node()
            .is_disabled(),
        "cb_TmpFiles enabled after a failure"
    );
    // Continue anyway starts the app.
    click_button(&mut h, "Continue anyway");
    assert_eq!(h.state().outcome, Some(CleanupOutcome::Proceed));
}

#[test]
fn retry_runs_the_first_plan() {
    let (_dir, settings, data) = paths();
    let mut dlg = CleanupDlg::new(settings, data.clone());
    dlg.choice.settings = false;
    dlg.choice.aircraft_db = false;
    dlg.choice.scoutbase_db = false;
    dlg.choice.tmp = false;
    dlg.choice.tiles = false;
    dlg.set_runner(record_then_fail);
    let mut h = harness(dlg, LARGE, 1.0);
    let (trace, _) = settled(&mut h);
    let tmp_text = entry_text(&trace, "cb_TmpFiles");
    h.get_by_role_and_label(Role::CheckBox, &tmp_text).click();
    settled(&mut h);
    assert!(h.state().choice.tmp, "Tmp not ticked");
    click_button(&mut h, "Continue");
    h.get_by_role_and_label(Role::Button, "Retry");
    // The boxes are locked after a failure; a changed choice must not change the Retry.
    h.state_mut().choice.tmp = false;
    h.state_mut().choice.settings = true;
    click_button(&mut h, "Retry");
    assert_eq!(h.state().outcome, Some(CleanupOutcome::Proceed));
    let plans = RECORDED.lock().unwrap().clone();
    assert_eq!(plans.len(), 2, "{plans:?}");
    assert_eq!(plans[0], plans[1]);
    assert!(plans[0].targets.contains(&data.join("Tmp")), "{plans:?}");
    assert!(!plans[0].reset_settings);
}

/// The plans [`record_ok`] got, in order.
static UNTOUCHED: Mutex<Vec<CleanupPlan>> = Mutex::new(Vec::new());

/// A runner that records its plan, deletes nothing and succeeds.
fn record_ok(plan: &CleanupPlan, _data_dir: &Path, _settings: &Path) -> Result<(), Vec<String>> {
    UNTOUCHED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(plan.clone());
    Ok(())
}

/// Continue on the untouched dialog: the C# `cb_TmpFiles` starts ticked, the Rust-only tile box
/// does not (D-057), so the plan holds the Tmp directory but not the tile cache.
#[test]
fn untouched_continue_keeps_the_tile_cache() {
    let (_dir, settings, data) = paths();
    let mut dlg = CleanupDlg::new(settings, data.clone());
    dlg.set_runner(record_ok);
    let mut h = harness(dlg, LARGE, 1.0);
    settled(&mut h);
    click_button(&mut h, "Continue");
    assert_eq!(h.state().outcome, Some(CleanupOutcome::Proceed));
    let plans = UNTOUCHED.lock().unwrap().clone();
    assert_eq!(plans.len(), 1, "{plans:?}");
    assert!(plans[0].targets.contains(&data.join("Tmp")), "{plans:?}");
    let tiles = airscout::tiles::tiles_cache_dir(&data);
    assert!(!plans[0].targets.contains(&tiles), "{plans:?}");
}

/// The check boxes grow with the font egui's `Checkbox` paints with (`TextStyle::Body` in egui
/// 0.37, `theme/default_style.rs`): with a large Body font "User Settings" grows and is not
/// elided.
#[test]
fn checkbox_grows_with_the_checkbox_font() {
    let (_dir, settings, data) = paths();
    let mut h = harness(CleanupDlg::new(settings, data), LARGE, 1.0);
    h.ctx.all_styles_mut(|s| {
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(24.0));
    });
    let (trace, fits) = settled(&mut h);
    let fit = fits
        .iter()
        .find(|f| f.name == "cb_UserSettings")
        .expect("cb_UserSettings painted");
    assert!(!fit.elided, "{fit:?}");
    let rect = trace
        .iter()
        .find(|e| e.name == "cb_UserSettings")
        .expect("cb_UserSettings traced")
        .rect;
    assert!(rect.width() > 107.0, "{rect:?}");
    assert!(fit.painted.max.x <= rect.max.x + 0.5, "{fit:?} in {rect:?}");
}

/// How many accesskit nodes carry `label` after the pointer rests on the check box `label`
/// (tooltips without delay).
fn labels_on_hover(h: &mut Harness<'static, CleanupDlg>, label: &str) -> usize {
    h.ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
    settled(h);
    h.get_by_role_and_label(Role::CheckBox, label).hover();
    for _ in 0..6 {
        h.step();
    }
    h.query_all_by_label(label).count()
}

/// The C# has no tooltips: a check box shows its text on hover only when it is elided.
#[test]
fn checkbox_hover_only_when_elided() {
    let (_dir, settings, data) = paths();
    let mut h = harness(CleanupDlg::new(settings, data), LARGE, 1.0);
    assert_eq!(
        labels_on_hover(&mut h, "User Settings"),
        1,
        "a tooltip shown"
    );

    // A data directory long enough to elide the Tmp text.
    let (_dir, settings, data) = paths();
    let data = data.join("x".repeat(120)).join("y".repeat(120));
    std::fs::create_dir_all(&data).unwrap();
    let mut h = harness(CleanupDlg::new(settings, data.clone()), LARGE, 1.0);
    let (_, fits) = settled(&mut h);
    let fit = fits.iter().find(|f| f.name == "cb_TmpFiles").expect("Tmp");
    assert!(fit.elided, "{fit:?}");
    let text = format!("Tmp Directory  [{}]", data.join("Tmp").display());
    assert_eq!(
        labels_on_hover(&mut h, &text),
        2,
        "no tooltip on the elided text"
    );
}

/// Press `key` in one pass, release it in the next, then let the router decide it.
fn tap(h: &mut Harness<'static, airscout::app::RootApp>, key: Key) {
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
        assert_eq!(root_outcome(h), None, "{key:?} ended the dialog");
    }
}

#[test]
fn cleanup_keys_do_nothing() {
    let (_dir, settings, data) = paths();
    let mut h = root_shell(settings, data, LARGE);
    for _ in 0..3 {
        h.step();
    }
    h.get_by_label("AirScout Cleanup");
    tap(&mut h, Key::Escape);
    tap(&mut h, Key::Enter);
    assert_eq!(root_outcome(&h), None);
    h.get_by_label("AirScout Cleanup");
}

#[test]
fn cleanup_close_aborts() {
    let (dir, settings, data) = paths();
    std::fs::create_dir_all(data.join("Tmp")).unwrap();
    let mut h = root_shell(settings.clone(), data.clone(), LARGE);
    for _ in 0..3 {
        h.step();
    }
    h.get_by_label("AirScout Cleanup");
    h.get_by_role_and_label(Role::Button, "×").click();
    h.step();
    h.step();
    assert_eq!(root_outcome(&h), Some(CleanupOutcome::Abort));
    // Nothing was deleted or written.
    assert!(data.join("Tmp").is_dir());
    assert!(!settings.exists());
    drop(dir);
}
