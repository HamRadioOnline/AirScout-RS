//! The database dialogs on the shared Designer frame (Phase 5 Tasks 12 to 14):
//! `DatabaseMaintenanceDlg`, `DatabaseEditDlg` and `DeleteSingleStationDlg` at their Designer
//! layouts and the maintenance questions on the key router.
//!
//! The maintenance layout cases draw a `DbMaintDlg` through its own harness; the question cases
//! open it through its caller, the "Database Maintenance" button of the Options Database tab,
//! with counting fake services, and read the jobs that reach `run_maintenance`. The edit dialog
//! is reached only through that route ("View", Yes, the answered `View` job); its layout and
//! search cases then draw the dialog by itself.

mod gui_ref;
mod maint_common;

use airscout::jobs::JobEvent;
use airscout::maintenance::{DbId, MaintenanceJob};
use airscout::ui::dialogs::db_maintenance::{DbAction, DbMaintDlg, ViewState, EDIT_CAPTION};
use airscout::ui::dialogs::delete_station::{self, DeleteStationDlg};
use airscout::ui::options::OptionsTab;
use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, Pos2, Rect, Vec2};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use gui_ref::adapters::{
    database_edit_dlg, database_edit_shell, delete_single_station_harness, maintenance_tables,
    observe_database_edit_dlg, observe_database_maintenance_dlg, observe_delete_single_station_dlg,
    observe_delete_single_station_dlg_with, view_event,
};
use gui_ref::dialog::{dialog_harness, fit_failures, rect_of, settled, RENDER_SETTINGS};
use gui_ref::fidelity::{
    assert_allowlist, assert_designer_rects, assert_runtime_rect, assert_window,
};
use gui_ref::shell::{shell, Call, Shell};

const LARGE: Vec2 = vec2(1366.0, 768.0);

/// The Designer controls drawn at their Designer rects.
const DESIGNER: [&str; 3] = ["groupBox1", "lv_Tables", "lbl_Description"];

/// The `lv_Tables` columns: name, header text and `Width` (`DatabaseMaintenanceDlg.Designer.cs`).
const HEADERS: [(&str, &str, f32); 5] = [
    ("ch_TableName", "TableName", 134.0),
    ("ch_Description", "Description", 322.0),
    ("ch_Entries", "Entries", 88.0),
    ("ch_Action1", "Action 1", 100.0),
    ("ch_Action2", "Action 2", 100.0),
];

/// The dialog and every action other than `None` it gave.
struct Run {
    dlg: DbMaintDlg,
    actions: Vec<DbAction>,
}

fn harness() -> Harness<'static, Run> {
    let mut dlg = DbMaintDlg::new(DbId::Stations);
    dlg.set_tables(maintenance_tables());
    let run = Run {
        dlg,
        actions: Vec::new(),
    };
    dialog_harness(run, LARGE, 1.0, |ctx, run| {
        let a = run.dlg.show(ctx, true);
        if a != DbAction::None {
            run.actions.push(a);
        }
    })
}

#[test]
fn db_maintenance_dlg_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let o = observe_database_maintenance_dlg(size, ppp);
        assert_window("DatabaseMaintenanceDlg", &o.trace);
        assert_designer_rects("DatabaseMaintenanceDlg", &o.trace, &DESIGNER);
        let c = o.frame.client;
        assert_eq!(c.size(), vec2(784.0, 361.0), "{at}");
        // `ss_Main` docked Bottom at [0,339] 784x22; its label one line inside it.
        assert_runtime_rect(
            &o.trace,
            "tsl_Status",
            &["ss_Main"],
            Rect::from_min_size(c.min + vec2(4.0, 341.5), vec2(776.0, 17.0)),
        );
        // The five column headers, in `lv_Tables`, at the Designer column widths.
        let list = o
            .trace
            .iter()
            .find(|e| e.name == "lv_Tables")
            .expect("lv_Tables drawn")
            .rect;
        let mut x: Option<f32> = None;
        for (name, text, width) in HEADERS {
            let e = o
                .trace
                .iter()
                .find(|e| e.name == name)
                .unwrap_or_else(|| panic!("{at}: header `{name}` not recorded"));
            assert_eq!(e.text, text, "{at}: {name}");
            assert_eq!(e.path, ["groupBox1", "lv_Tables"], "{at}: {name}");
            assert!(
                (e.rect.width() - width).abs() <= 0.5,
                "{at}: {name} {:?}",
                e.rect
            );
            assert!(
                inside(e.rect, list),
                "{at}: {name} {:?} outside {list:?}",
                e.rect
            );
            if let Some(x) = x {
                assert!(
                    (e.rect.min.x - x).abs() <= 0.5,
                    "{at}: {name} not next to its left"
                );
            }
            x = Some(e.rect.max.x);
        }
        let fails = fit_failures("DatabaseMaintenanceDlg", &o.trace, &o.fits, &[]);
        assert!(fails.is_empty(), "{at}: {fails:#?}");
    }
    // The caption is `Database.Name` (with the model for the elevation databases).
    let mut h = harness();
    settled(&mut h);
    h.get_by_label(&DbId::Stations.label());
}

/// Every database's description and caption fit, at every render setting.
#[test]
fn every_database_description_fits() {
    let dbs = DbId::options_rows()
        .into_iter()
        .chain(DbId::rust_only_rows());
    for db in dbs {
        for (size, ppp) in RENDER_SETTINGS {
            let at = format!("{db:?} {size:?} ppp {ppp}");
            let mut dlg = DbMaintDlg::new(db);
            dlg.set_tables(maintenance_tables());
            let mut h = dialog_harness(dlg, size, ppp, |ctx, dlg| {
                dlg.show(ctx, true);
            });
            let (trace, fits) = settled(&mut h);
            assert_window("DatabaseMaintenanceDlg", &trace);
            let fails = fit_failures("DatabaseMaintenanceDlg", &trace, &fits, &[]);
            assert!(fails.is_empty(), "{at}: {fails:#?}");
            h.get_by_label(&db.label());
        }
    }
}

fn inside(inner: Rect, outer: Rect) -> bool {
    outer.expand(0.5).contains_rect(inner)
}

/// The form has no Close button; its × is `DbAction::Close`.
#[test]
fn db_maintenance_has_no_close_button() {
    let mut h = harness();
    settled(&mut h);
    assert_eq!(
        h.query_all_by_role_and_label(Role::Button, "Close").count(),
        0,
        "a Close button is drawn"
    );
    h.get_by_role_and_label(Role::Button, "×").click();
    settled(&mut h);
    assert_eq!(h.state().actions, [DbAction::Close]);
}

/// The Options shell on the Database tab with the station database's maintenance dialog
/// opened through its "Database Maintenance" button and its table read answered with
/// [`maintenance_tables`]. The calls are marked after the answer.
fn maintenance() -> Shell {
    let mut sh = shell(as_settings::Settings::default(), LARGE);
    sh.open_options(OptionsTab::Database);
    sh.calls.borrow_mut().mark();
    // The station row is the first one (`btn_Options_ScoutBase_Database_Maintenance`).
    let button = sh
        .harness
        .query_all_by_role_and_label(Role::Button, "Database Maintenance")
        .min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y))
        .expect("the Database tab has maintenance buttons");
    button.click();
    sh.settle();
    let calls = sh.calls.borrow().since_mark();
    assert_eq!(calls.network(), 0, "the opener made a network request");
    let jobs: Vec<Call> = calls.local_jobs();
    assert_eq!(jobs.len(), 1, "the opener queued {jobs:?}");
    assert_eq!(
        jobs[0].maintenance(),
        Some(&MaintenanceJob::Tables(DbId::Stations))
    );
    let id = calls
        .last_maintenance(|j| matches!(j, MaintenanceJob::Tables(_)))
        .expect("the table read");
    sh.answer(id, JobEvent::Tables(DbId::Stations, maintenance_tables()));
    sh.harness.get_by_label("Holds location information.");
    sh.calls.borrow_mut().mark();
    sh
}

/// The button `label` on the row of table `table`.
fn row_button<'a>(
    h: &'a Harness<'static, airscout::app::AirScoutApp>,
    label: &'a str,
    table: &str,
) -> egui_kittest::Node<'a> {
    let y = h
        .get_by_role_and_label(Role::Label, table)
        .rect()
        .center()
        .y;
    h.query_all_by_role_and_label(Role::Button, label)
        .min_by(|a, b| {
            (a.rect().center().y - y)
                .abs()
                .total_cmp(&(b.rect().center().y - y).abs())
        })
        .unwrap_or_else(|| panic!("no `{label}` button"))
}

/// Queue a press and a release of `key` for the next pass.
fn push_key<S>(h: &mut Harness<'static, S>, key: Key) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
    }
}

/// Press `key` in one pass, release it in the next, then let the router decide it.
fn tap(sh: &mut Shell, key: Key) {
    for pressed in [true, false] {
        sh.harness.input_mut().events.push(Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        sh.harness.step();
    }
    sh.settle();
}

/// A primary click at `pos`, then settle.
fn click_at(sh: &mut Shell, pos: Pos2) {
    sh.harness.input_mut().events.push(Event::PointerMoved(pos));
    for pressed in [true, false] {
        sh.harness.input_mut().events.push(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    sh.settle();
}

/// Whether Options, the maintenance dialog and the question are open.
fn open(sh: &mut Shell) -> (bool, bool, bool) {
    let st = sh.state();
    (
        st.options_dlg.is_some(),
        st.maint.db_dlg.is_some(),
        st.maint.confirm.is_some(),
    )
}

/// The `run_maintenance` jobs since the mark.
fn jobs(sh: &Shell) -> Vec<MaintenanceJob> {
    sh.calls
        .borrow()
        .since_mark()
        .named("run_maintenance")
        .iter()
        .filter_map(|c| c.maintenance().cloned())
        .collect()
}

fn clear_test() -> MaintenanceJob {
    MaintenanceJob::ClearTable(DbId::Stations, "Test".into())
}

/// The preservation cases click by accessibility action: the old maintenance modal took no
/// pointer click while Options was open under it.
///
/// *(preservation)* "Delete All" asks with the C# title and text (`DatabaseMaintenanceDlg.cs:61-70`)
/// and runs nothing before Yes; No runs nothing.
#[test]
fn delete_all_asks_with_csharp_text() {
    let mut sh = maintenance();
    row_button(&sh.harness, "Delete All", "Test").click_accesskit();
    sh.settle();
    sh.harness.get_by_label("Delete All Entries");
    sh.harness
        .get_by_label("Do you really want to delete all entries of table Test?");
    assert_eq!(sh.state().maint.confirm, Some(clear_test()));
    assert!(jobs(&sh).is_empty(), "asked, not run");
    sh.harness
        .get_by_role_and_label(Role::Button, "No")
        .click_accesskit();
    sh.settle();
    assert_eq!(open(&mut sh), (true, true, false));
    assert!(jobs(&sh).is_empty(), "No ran {:?}", jobs(&sh));
}

/// *(preservation)* "View" asks the CAUTION question first (`DatabaseMaintenanceDlg.cs:71-80`);
/// Yes reads the table and opens the read-only view.
#[test]
fn view_asks_caution_first() {
    let mut sh = maintenance();
    row_button(&sh.harness, "View", "Stations").click_accesskit();
    sh.settle();
    sh.harness.get_by_label("Database Edit");
    sh.harness.get_by_label(
        "CAUTION! Pressing \"View\" on large databases may take a long time to open the edit \
         dialog.\n\nDo you really want to continue?",
    );
    assert!(jobs(&sh).is_empty(), "asked, not run");
    sh.harness
        .get_by_role_and_label(Role::Button, "Yes")
        .click_accesskit();
    sh.settle();
    let view = MaintenanceJob::View(DbId::Stations, "Stations".into());
    assert_eq!(jobs(&sh), std::slice::from_ref(&view));
    let id = sh
        .calls
        .borrow()
        .last_maintenance(|j| *j == view)
        .expect("the view job");
    sh.answer(
        id,
        JobEvent::View {
            columns: vec!["Call".into(), "Loc".into()],
            rows: vec![vec!["TE1ST".into(), "JO50AA".into()]],
            total: 1,
        },
    );
    sh.harness.get_by_label(EDIT_CAPTION);
    sh.harness.get_by_label("TE1ST");
}

/// The question sits on the router above the maintenance dialog above Options: only a click on
/// its buttons, or Enter on a focused one, answers it (Decision 6).
#[test]
fn confirmation_over_maintenance_over_options() {
    let mut sh = maintenance();

    // An Escape in the pass of the "Delete All" click and in the next three passes.
    row_button(&sh.harness, "Delete All", "Test").click();
    push_key(&mut sh.harness, Key::Escape);
    sh.harness.step();
    for _ in 0..3 {
        push_key(&mut sh.harness, Key::Escape);
        sh.harness.step();
    }
    sh.settle();
    assert_eq!(
        open(&mut sh),
        (true, true, true),
        "an Escape closed a dialog"
    );
    assert_eq!(sh.state().maint.confirm, Some(clear_test()));
    sh.harness.get_by_label("Delete All Entries");

    // Escape, Enter with nothing focused and a backdrop click do nothing.
    tap(&mut sh, Key::Escape);
    assert_eq!(open(&mut sh), (true, true, true), "Escape answered");
    assert_eq!(
        sh.harness.ctx.memory(|m| m.focused()),
        None,
        "a widget has focus"
    );
    tap(&mut sh, Key::Enter);
    assert_eq!(open(&mut sh), (true, true, true), "Enter answered");
    click_at(&mut sh, pos2(2.0, 2.0));
    assert_eq!(
        open(&mut sh),
        (true, true, true),
        "a backdrop click answered"
    );
    assert!(jobs(&sh).is_empty(), "a job ran: {:?}", jobs(&sh));

    // An Options control under the stack (a tab header) is not reachable: the question's
    // backdrop takes the click, no drop-down opens and the tab stays. A drop-down already open
    // under the stack: `open_options_popup_under_the_question_takes_no_click`.
    let tab = sh
        .harness
        .query_all_by_label("General")
        .next()
        .expect("the General tab header")
        .rect()
        .center();
    click_at(&mut sh, tab);
    assert!(!egui::Popup::is_any_open(&sh.harness.ctx), "a popup opened");
    assert_eq!(
        sh.state().options_dlg.as_ref().map(|o| o.tab),
        Some(OptionsTab::Database)
    );
    assert_eq!(open(&mut sh), (true, true, true));
    assert_eq!(sh.state().maint.confirm, Some(clear_test()));
    assert!(jobs(&sh).is_empty(), "a job ran: {:?}", jobs(&sh));

    // Tab to "No", Enter: the question closes once, nothing runs, both dialogs stay.
    let mut focused = None;
    for _ in 0..4 {
        sh.harness.key_press(Key::Tab);
        sh.settle();
        focused = sh
            .harness
            .query_by(|n| n.is_focused())
            .and_then(|n| n.accesskit_node().label());
        if focused.as_deref() == Some("No") {
            break;
        }
    }
    assert_eq!(focused.as_deref(), Some("No"), "Tab never reached No");
    tap(&mut sh, Key::Enter);
    assert_eq!(open(&mut sh), (true, true, false), "Enter on No");
    sh.settle();
    assert!(sh.harness.query_by_label("Delete All Entries").is_none());
    assert_eq!(open(&mut sh), (true, true, false));
    assert!(jobs(&sh).is_empty(), "No ran {:?}", jobs(&sh));

    // Again, Yes: exactly one ClearTable; the maintenance dialog and Options stay.
    row_button(&sh.harness, "Delete All", "Test").click();
    sh.settle();
    assert_eq!(open(&mut sh), (true, true, true));
    sh.harness
        .get_by_role_and_label(Role::Button, "Yes")
        .click();
    sh.settle();
    assert_eq!(jobs(&sh), [clear_test()]);
    assert_eq!(open(&mut sh), (true, true, false));
    assert_eq!(sh.calls.borrow().since_mark().network(), 0);

    // The × of the maintenance dialog closes only it.
    sh.harness.get_by_role_and_label(Role::Button, "×").click();
    sh.settle();
    assert_eq!(open(&mut sh), (true, false, false));
    assert_eq!(jobs(&sh), [clear_test()]);
}

/// A live Options drop-down under the question is not reachable: the Planes tab's "Minimal
/// Category" list is open when the maintenance dialog and its question come up over Options,
/// and a click on one of its items selects nothing, answers nothing and queues no job.
#[test]
fn open_options_popup_under_the_question_takes_no_click() {
    let mut sh = shell(as_settings::Settings::default(), LARGE);
    sh.open_options(OptionsTab::Planes);
    sh.calls.borrow_mut().mark();
    let before = min_category(&mut sh);
    sh.harness.get_by_label("Minimal Category:").click();
    sh.settle();
    assert!(egui::Popup::is_any_open(&sh.harness.ctx), "the list opened");
    let item = sh.harness.get_by_label("Heavy").rect().center();

    // The maintenance dialog with its table list and the Delete All question on top.
    let mut dlg = DbMaintDlg::new(DbId::Stations);
    dlg.set_tables(maintenance_tables());
    sh.state().maint.db_dlg = Some(dlg);
    sh.state().maint.confirm = Some(clear_test());
    sh.settle();
    assert_eq!(open(&mut sh), (true, true, true));
    sh.harness.get_by_label("Delete All Entries");
    assert!(
        egui::Popup::is_any_open(&sh.harness.ctx),
        "the list closed when the stack came up"
    );
    assert_eq!(sh.harness.get_by_label("Heavy").rect().center(), item);

    click_at(&mut sh, item);
    assert_eq!(
        min_category(&mut sh),
        before,
        "the list under the stack took the click"
    );
    assert_eq!(open(&mut sh), (true, true, true));
    assert_eq!(sh.state().maint.confirm, Some(clear_test()));
    assert!(jobs(&sh).is_empty(), "a job ran: {:?}", jobs(&sh));
    assert_eq!(sh.calls.borrow().since_mark().network(), 0);
}

/// The Options draft's "Minimal Category".
fn min_category(sh: &mut Shell) -> as_aircraft::PlaneCategory {
    sh.state()
        .options_dlg
        .as_ref()
        .expect("Options is open")
        .draft
        .gui
        .planes_filter_min_category
}

// ---- DatabaseEditDlg (Task 13) ----

/// The `DatabaseEditDlg` controls drawn at their Designer rects.
const EDIT_DESIGNER: [&str; 5] = [
    "dgv_Main",
    "pa_Buttons",
    "label1",
    "tb_Search",
    "btn_FindNext",
];

#[test]
fn database_edit_dlg_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let o = observe_database_edit_dlg(size, ppp);
        assert_allowlist("DatabaseEditDlg");
        assert_window("DatabaseEditDlg", &o.trace);
        assert_designer_rects("DatabaseEditDlg", &o.trace, &EDIT_DESIGNER);
        let c = o.frame.client;
        assert_eq!(c.size(), vec2(1008.0, 361.0), "{at}");
        // `dgv_Main` docked Fill above `pa_Buttons` docked Bottom above `ss_Main`.
        assert_eq!(
            rect_of(&o.trace, "dgv_Main"),
            Rect::from_min_size(c.min, vec2(1008.0, 285.0)),
            "{at}"
        );
        assert_eq!(
            rect_of(&o.trace, "pa_Buttons"),
            Rect::from_min_size(c.min + vec2(0.0, 285.0), vec2(1008.0, 54.0)),
            "{at}"
        );
        assert_runtime_rect(
            &o.trace,
            "tsl_Status",
            &["ss_Main"],
            Rect::from_min_size(c.min + vec2(4.0, 341.5), vec2(1000.0, 17.0)),
        );
        // The search row on one line inside `pa_Buttons`, left to right.
        let panel = rect_of(&o.trace, "pa_Buttons");
        let row = ["label1", "tb_Search", "btn_FindNext"].map(|n| (n, rect_of(&o.trace, n)));
        for (name, r) in row {
            assert!(inside(r, panel), "{at}: {name} {r:?} outside {panel:?}");
        }
        for pair in row.windows(2) {
            let ((a, ra), (b, rb)) = (pair[0], pair[1]);
            assert!(
                ra.max.x <= rb.min.x + 0.5,
                "{at}: {a} {ra:?} runs into {b} {rb:?}"
            );
        }
        let text = |name: &str| {
            o.trace
                .iter()
                .find(|e| e.name == name)
                .map(|e| e.text.clone())
        };
        assert_eq!(
            text("label1").as_deref(),
            Some("Find in any column:"),
            "{at}"
        );
        assert_eq!(
            text("btn_FindNext").as_deref(),
            Some("Find next (F3)"),
            "{at}"
        );
        assert_eq!(text("tsl_Status").as_deref(), Some("Status"), "{at}");
        let fails = fit_failures("DatabaseEditDlg", &o.trace, &o.fits, &[]);
        assert!(fails.is_empty(), "{at}: {fails:#?}");
    }
}

/// The dialog of [`database_edit_dlg`] on [`view_event`], drawn by itself.
fn edit_harness() -> Harness<'static, DbMaintDlg> {
    let dlg = database_edit_dlg(LARGE, view_event());
    let mut h = dialog_harness(dlg, LARGE, 1.0, |ctx, dlg| {
        dlg.show_edit(ctx);
    });
    settled(&mut h);
    h
}

fn view<'a>(h: &'a Harness<'static, DbMaintDlg>) -> &'a ViewState {
    h.state().view.as_ref().expect("the view is open")
}

/// The `tsl_Status` text of the settled pass.
fn edit_status(h: &mut Harness<'static, DbMaintDlg>) -> String {
    let (trace, _) = settled(h);
    trace
        .iter()
        .find(|e| e.name == "tsl_Status")
        .expect("tsl_Status drawn")
        .text
        .clone()
}

/// Replace the text of `tb_Search` with `text`.
fn search_for(h: &mut Harness<'static, DbMaintDlg>, text: &str) {
    h.get_by_role_and_label(Role::TextInput, "Find in any column:")
        .click();
    settled(h);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    settled(h);
    h.get_by_role_and_label(Role::TextInput, "Find in any column:")
        .type_text(text);
    settled(h);
}

fn find_next_click(h: &mut Harness<'static, DbMaintDlg>) {
    h.get_by_role_and_label(Role::Button, "Find next (F3)")
        .click();
    settled(h);
}

/// The caption is the Designer text; the form has no Close button and its × closes only the
/// view.
#[test]
fn database_edit_dlg_caption_and_close() {
    let mut sh = database_edit_shell(LARGE, view_event());
    sh.harness.get_by_label(EDIT_CAPTION);
    assert_eq!(
        sh.harness
            .query_all_by_role_and_label(Role::Button, "Close")
            .count(),
        0,
        "a Close button is drawn"
    );
    // Two ×: the maintenance dialog's and, on top, the edit dialog's.
    let xs: Vec<_> = sh
        .harness
        .query_all_by_role_and_label(Role::Button, "×")
        .map(|n| n.rect())
        .collect();
    assert_eq!(xs.len(), 2, "the maintenance dialog and the edit dialog");
    // Both are centred on one point; the wider edit dialog's × is the right one.
    let top = xs
        .iter()
        .max_by(|a, b| a.center().x.total_cmp(&b.center().x))
        .expect("an ×");
    click_at(&mut sh, top.center());
    let dlg = sh
        .state()
        .maint
        .db_dlg
        .as_ref()
        .expect("the maintenance dialog stays open");
    assert!(dlg.view.is_none(), "the × left the view open");
    sh.harness.get_by_label(&DbId::Stations.label());
}

/// The grid takes no typing: the only text input is `tb_Search`, and a click, a double click and
/// typed text on a cell change no row.
#[test]
fn database_edit_grid_is_read_only() {
    let mut h = edit_harness();
    let inputs: Vec<_> = h
        .query_all_by_role(Role::TextInput)
        .map(|n| n.accesskit_node().label())
        .collect();
    assert_eq!(inputs, [Some("Find in any column:".to_owned())]);
    let before = view(&h).rows.clone();
    h.get_by_label("TE2ST").click();
    settled(&mut h);
    assert_eq!(
        view(&h).current(),
        Some((1, 0)),
        "a click makes the current cell"
    );
    for _ in 0..2 {
        h.get_by_label("TE2ST").click();
    }
    settled(&mut h);
    h.event(Event::Text("X".into()));
    h.key_press(Key::Delete);
    h.key_press(Key::Enter);
    settled(&mut h);
    assert_eq!(view(&h).rows, before);
    assert_eq!(h.query_all_by_role(Role::TextInput).count(), 1);
}

/// Find next goes cell by cell, row by row, ignoring case; past the last hit it continues at the
/// beginning at once and says so (Decision 6); typing starts the search at the top again.
#[test]
fn find_next_wraps_and_reports() {
    let mut h = edit_harness();
    assert_eq!(edit_status(&mut h), "Status");
    search_for(&mut h, "te");
    find_next_click(&mut h);
    assert_eq!(view(&h).current(), Some((0, 0)));
    assert_eq!(edit_status(&mut h), "Status");
    find_next_click(&mut h);
    assert_eq!(view(&h).current(), Some((1, 0)));
    assert_eq!(edit_status(&mut h), "Status");
    find_next_click(&mut h);
    assert_eq!(view(&h).current(), Some((0, 0)));
    assert_eq!(
        edit_status(&mut h),
        "Reached the end of table. Continued search at the beginning of table."
    );
    // A single hit wraps onto itself.
    search_for(&mut h, "jo60");
    find_next_click(&mut h);
    assert_eq!(view(&h).current(), Some((1, 1)));
    assert_eq!(edit_status(&mut h), "Status");
    find_next_click(&mut h);
    assert_eq!(view(&h).current(), Some((1, 1)));
    assert_eq!(
        edit_status(&mut h),
        "Reached the end of table. Continued search at the beginning of table."
    );
    // Typing starts at the top again.
    search_for(&mut h, "TE");
    find_next_click(&mut h);
    assert_eq!(view(&h).current(), Some((0, 0)));
}

/// A hit beyond both axes of the grid (a far row, a far-right column) ends inside the
/// `dgv_Main` viewport once the passes settle: the row is drawn only after the vertical scroll,
/// so the sideways scroll must wait for it.
#[test]
fn find_next_scrolls_a_far_cell_into_view() {
    const COLUMNS: usize = 40;
    const ROWS: usize = 300;
    let columns = (0..COLUMNS).map(|j| format!("C{j}")).collect();
    let rows = (0..ROWS)
        .map(|i| {
            (0..COLUMNS)
                .map(|j| {
                    if (i, j) == (ROWS - 1, COLUMNS - 1) {
                        "TE1ST".to_owned()
                    } else {
                        "x".to_owned()
                    }
                })
                .collect()
        })
        .collect();
    let event = JobEvent::View {
        columns,
        rows,
        total: ROWS as u64,
    };
    let dlg = database_edit_dlg(LARGE, event);
    let mut h = dialog_harness(dlg, LARGE, 1.0, |ctx, dlg| {
        dlg.show_edit(ctx);
    });
    settled(&mut h);
    search_for(&mut h, "te1st");
    find_next_click(&mut h);
    assert_eq!(view(&h).current(), Some((ROWS - 1, COLUMNS - 1)));
    let (trace, _) = settled(&mut h);
    let grid = rect_of(&trace, "dgv_Main");
    let cell = h
        .query_by_label("TE1ST")
        .expect("the hit row is drawn")
        .rect();
    assert!(
        inside(cell, grid),
        "the hit {cell:?} is outside the grid {grid:?}"
    );
}

/// A search without a hit says so with the C# text and clears the current cell; an empty
/// search does nothing.
#[test]
fn find_next_none_reports() {
    let mut h = edit_harness();
    find_next_click(&mut h);
    assert_eq!(view(&h).current(), None);
    assert_eq!(edit_status(&mut h), "Status");
    search_for(&mut h, "JO50");
    find_next_click(&mut h);
    assert_eq!(view(&h).current(), Some((0, 1)));
    search_for(&mut h, "TE9ST");
    find_next_click(&mut h);
    assert_eq!(view(&h).current(), None);
    assert_eq!(edit_status(&mut h), "No occurencies found for: TE9ST");
}

/// F3 is Find next with the focus in `tb_Search`, on the button, on a grid cell and with
/// nothing focused (`DatabaseEditDlg_KeyDown` and the controls' `KeyDown` handlers).
#[test]
fn f3_finds_from_any_control() {
    let mut h = edit_harness();
    search_for(&mut h, "TE");
    // In `tb_Search`.
    assert!(
        h.ctx.memory(|m| m.focused()).is_some(),
        "tb_Search has focus"
    );
    h.key_press(Key::F3);
    settled(&mut h);
    assert_eq!(view(&h).current(), Some((0, 0)));
    // On the button.
    h.get_by_role_and_label(Role::Button, "Find next (F3)")
        .focus();
    settled(&mut h);
    h.key_press(Key::F3);
    settled(&mut h);
    assert_eq!(view(&h).current(), Some((1, 0)));
    // On a grid cell.
    h.get_by_label("JO50AA").click();
    settled(&mut h);
    assert_eq!(view(&h).current(), Some((0, 1)));
    h.key_press(Key::F3);
    settled(&mut h);
    assert_eq!(
        view(&h).current(),
        Some((0, 0)),
        "the search goes on from its last hit"
    );
    // With nothing focused.
    h.ctx
        .memory_mut(|m| m.surrender_focus(m.focused().unwrap_or(egui::Id::NULL)));
    settled(&mut h);
    h.key_press(Key::F3);
    settled(&mut h);
    assert_eq!(view(&h).current(), Some((1, 0)));
}

/// The row cap shows in `tsl_Status` only when the table has more rows than the view: both
/// results of the real `View` job (10 000 and 10 001 rows) delivered through the shell.
#[test]
fn view_limit_note_through_the_job() {
    for (n, note) in [
        (10_000, None),
        (10_001, Some("Showing the first 10000 of 10001 rows.")),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let paths = airscout::services::open_data(dir.path()).unwrap();
        maint_common::test_table(&paths, n);
        let ev = maint_common::run_job(&paths, MaintenanceJob::View(DbId::Stations, "Test".into()));
        let [event] = <[JobEvent; 1]>::try_from(ev).expect("one View event");
        let mut sh = database_edit_shell(LARGE, event);
        let status = sh
            .state()
            .maint
            .db_dlg
            .as_ref()
            .and_then(|d| d.view.as_ref())
            .expect("the view opened")
            .status_text();
        match note {
            None => assert_eq!(status, "Status", "{n}"),
            Some(note) => {
                assert_eq!(status, note, "{n}");
                sh.harness.get_by_label(note);
            }
        }
    }
}

/// "View" asks first; only Yes queues exactly one local `View` job of the row's table, and the
/// route opens no socket.
#[test]
fn view_route_queues_one_local_job() {
    let mut sh = maintenance();
    row_button(&sh.harness, "View", "Test").click();
    sh.settle();
    assert!(jobs(&sh).is_empty(), "View ran before the question");
    sh.harness
        .get_by_role_and_label(Role::Button, "Yes")
        .click();
    sh.settle();
    let view = MaintenanceJob::View(DbId::Stations, "Test".into());
    assert_eq!(jobs(&sh), std::slice::from_ref(&view));
    let calls = sh.calls.borrow().since_mark();
    assert_eq!(calls.network(), 0, "the route made a network request");
    let local: Vec<_> = calls.local_jobs();
    assert_eq!(local.len(), 1, "the route queued {local:?}");
    assert_eq!(local[0].maintenance(), Some(&view));
}

// DeleteSingleStationDlg (Task 14).

/// The Designer controls of `DeleteSingleStationDlg` drawn at their Designer rects (the two
/// `AutoSize` labels may grow, D-004).
const STATION_DESIGNER: [&str; 5] = [
    "label1",
    "cb_Call",
    "cb_Locator",
    "btn_Delete",
    "btn_Cancel",
];

/// The synthetic answer of the `%TE1%` lookup: two locators of TE1ST and one of TE1XY.
fn station_matches() -> Vec<(String, String)> {
    [
        ("TE1ST", "JO50AA"),
        ("TE1ST", "JO60AA"),
        ("TE1XY", "JO50AA"),
    ]
    .into_iter()
    .map(|(c, l)| (c.into(), l.into()))
    .collect()
}

#[test]
fn delete_station_dlg_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let failed = |d: &mut DeleteStationDlg| {
            d.found = station_matches();
            d.call = "TE1ST".into();
            d.loc = "JO50AA".into();
            d.error = Some("a maintenance job is running".into());
        };
        for o in [
            observe_delete_single_station_dlg(size, ppp),
            observe_delete_single_station_dlg_with(size, ppp, failed),
        ] {
            assert_window("DeleteSingleStationDlg", &o.trace);
            assert_designer_rects("DeleteSingleStationDlg", &o.trace, &STATION_DESIGNER);
            let c = o.frame.client;
            assert_eq!(c.size(), vec2(485.0, 244.0), "{at}");
            // The Rust-only status label below the buttons (D-059).
            assert_runtime_rect(
                &o.trace,
                "lbl_DeleteStation_Status",
                &[],
                Rect::from_min_size(c.min + vec2(12.0, 214.0), vec2(464.0, 18.0)),
            );
            let fails = fit_failures("DeleteSingleStationDlg", &o.trace, &o.fits, &[]);
            assert!(fails.is_empty(), "{at}: {fails:#?}");
        }
    }
    assert_allowlist("DeleteSingleStationDlg");
}

/// `cb_Call` (the field and its arrow) and `cb_Locator` as egui laid them out: their response
/// rects fill the Designer rects, the field and the arrow side by side, and the text each
/// painted is one line inside its rect.
#[test]
fn delete_station_combos_fit_their_rects() {
    let close = |a: Rect, b: Rect| {
        (a.min.x - b.min.x).abs() <= 0.5
            && (a.min.y - b.min.y).abs() <= 0.5
            && (a.max.x - b.max.x).abs() <= 0.5
            && (a.max.y - b.max.y).abs() <= 0.5
    };
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let mut h = delete_single_station_harness(size, ppp, |d| {
            d.found = station_matches();
            d.call = "TE1ST".into();
            d.loc = "JO50AA".into();
        });
        let (trace, fits) = settled(&mut h);
        let call = rect_of(&trace, "cb_Call");
        let loc = rect_of(&trace, "cb_Locator");
        let field = h.get_by_role_and_label(Role::TextInput, "Call:").rect();
        let arrow = h.get_by_role_and_label(Role::ComboBox, "Call:").rect();
        let locator = h.get_by_role_and_label(Role::ComboBox, "Locator:").rect();
        assert!(
            close(field.union(arrow), call),
            "{at}: cb_Call drawn at {field:?} and {arrow:?}, Designer {call:?}"
        );
        assert!(
            field.max.x <= arrow.min.x + 0.5,
            "{at}: the field {field:?} runs into the arrow {arrow:?}"
        );
        assert!(
            close(locator, loc),
            "{at}: cb_Locator drawn at {locator:?}, Designer {loc:?}"
        );
        for (name, rect, text) in [("cb_Call", call, "TE1ST"), ("cb_Locator", loc, "JO50AA")] {
            let painted: Vec<_> = fits.iter().filter(|f| f.name == name).collect();
            assert_eq!(painted.len(), 1, "{at}: {name} painted {painted:?}");
            let f = painted[0];
            assert_eq!(f.rows, 1, "{at}: {name} wraps {text}");
            assert!(!f.elided, "{at}: {name} elides {text}");
            assert!(
                inside(f.painted, rect),
                "{at}: {name} painted {text} at {:?}, outside {rect:?}",
                f.painted
            );
        }
    }
}

/// The calls of a sorted answer (the station query orders by call) with several locators per
/// call, each listed once in answer order.
#[test]
fn call_list_dedupes_a_sorted_answer() {
    let mut d = DeleteStationDlg::new(1);
    d.found = [
        ("TE1ST", "JO50AA"),
        ("TE1ST", "JO60AA"),
        ("TE1XY", "JO50AA"),
        ("TE1XY", "JO60AA"),
        ("TE2ST", "JO50AA"),
    ]
    .into_iter()
    .map(|(c, l)| (c.into(), l.into()))
    .collect();
    assert_eq!(d.calls().collect::<Vec<_>>(), ["TE1ST", "TE1XY", "TE2ST"]);
}

/// The Options shell on the Database tab with "Delete Single Station" opened through its
/// button; the calls are marked after it. Opening it queues nothing.
fn station_shell() -> Shell {
    let mut sh = shell(as_settings::Settings::default(), LARGE);
    sh.open_options(OptionsTab::Database);
    sh.calls.borrow_mut().mark();
    open_station(&mut sh);
    let calls = sh.calls.borrow().since_mark();
    assert_eq!(calls.network(), 0, "the opener made a network request");
    assert!(
        calls.local_jobs().is_empty(),
        "the opener queued {:?}",
        calls.local_jobs()
    );
    sh.calls.borrow_mut().mark();
    sh
}

/// Click "Delete Single Station" of the Options Database tab.
fn open_station(sh: &mut Shell) {
    sh.harness
        .get_by_role_and_label(Role::Button, "Delete Single Station")
        .click();
    sh.settle();
    assert!(sh.state().maint.station_dlg.is_some(), "the dialog opened");
}

fn station(sh: &mut Shell) -> &DeleteStationDlg {
    sh.state()
        .maint
        .station_dlg
        .as_ref()
        .expect("the station dialog is open")
}

/// The button `label` of the station dialog (Options under it has buttons of the same name).
fn station_button<'a>(sh: &'a Shell, label: &'a str) -> egui_kittest::Node<'a> {
    let frame = airscout::ui::forms::dialog::last_frame(&sh.harness.ctx, delete_station::DIALOG_ID)
        .expect("the station dialog is drawn")
        .outer;
    sh.harness
        .query_all_by_role_and_label(Role::Button, label)
        .find(|n| frame.contains(n.rect().center()))
        .unwrap_or_else(|| panic!("no `{label}` button in the station dialog"))
}

/// Click into the call field and type `text`.
fn type_call(sh: &mut Shell, text: &str) {
    sh.harness
        .get_by_role_and_label(Role::TextInput, "Call:")
        .click();
    sh.settle();
    sh.harness
        .get_by_role_and_label(Role::TextInput, "Call:")
        .type_text(text);
    sh.settle();
}

/// Click the drop-down button of `cb_Call`.
fn drop_down(sh: &mut Shell) {
    sh.harness
        .get_by_role_and_label(Role::ComboBox, "Call:")
        .click();
    sh.settle();
}

/// The patterns of the `Locations` jobs since the mark.
fn lookups(sh: &Shell) -> Vec<String> {
    jobs(sh)
        .into_iter()
        .filter_map(|j| match j {
            MaintenanceJob::Locations(p) => Some(p),
            _ => None,
        })
        .collect()
}

fn last_job(sh: &Shell, f: impl Fn(&MaintenanceJob) -> bool) -> u64 {
    sh.calls
        .borrow()
        .last_maintenance(f)
        .expect("the job was queued")
}

fn lookup_id(sh: &Shell) -> u64 {
    last_job(sh, |j| matches!(j, MaintenanceJob::Locations(_)))
}

/// Typing queries nothing; opening the drop-down with two characters asks once
/// (`cb_Call_DropDown`, `DeleteSingleStationDlg.cs:53-69`).
#[test]
fn delete_station_queries_on_dropdown_only() {
    let mut sh = station_shell();
    type_call(&mut sh, "t");
    drop_down(&mut sh);
    assert!(lookups(&sh).is_empty(), "one character queried");
    type_call(&mut sh, "e1");
    assert_eq!(station(&mut sh).call, "TE1");
    assert!(lookups(&sh).is_empty(), "typing queried {:?}", lookups(&sh));
    drop_down(&mut sh);
    assert_eq!(lookups(&sh), ["%TE1%"]);
    for _ in 0..3 {
        sh.harness.step();
    }
    assert_eq!(lookups(&sh), ["%TE1%"], "asked more than once");
    assert_eq!(sh.calls.borrow().since_mark().network(), 0);
    assert_eq!(station(&mut sh).error, None);
}

/// An answer to the text before an edit fills nothing.
#[test]
fn edited_call_drops_the_answer() {
    let mut sh = station_shell();
    type_call(&mut sh, "te1");
    drop_down(&mut sh);
    let id = lookup_id(&sh);
    type_call(&mut sh, "x");
    assert_eq!(station(&mut sh).call, "TE1X");
    sh.answer(id, JobEvent::Locations(station_matches()));
    let d = station(&mut sh);
    assert!(d.found.is_empty(), "the stale answer was taken");
    assert_eq!(d.error, None);
}

/// A typed edit that normalises to the same call (a trailing blank) is still an edit: the
/// answer to the text before it fills nothing, and the next drop-down asks again.
#[test]
fn same_call_edit_drops_the_answer() {
    let mut sh = station_shell();
    type_call(&mut sh, "te1");
    drop_down(&mut sh);
    let id = lookup_id(&sh);
    type_call(&mut sh, " ");
    assert_eq!(station(&mut sh).call, "TE1");
    sh.answer(id, JobEvent::Locations(station_matches()));
    let d = station(&mut sh);
    assert!(d.found.is_empty(), "the stale answer was taken");
    assert_eq!(d.loc, "");
    assert_eq!(d.error, None);
    drop_down(&mut sh);
    assert_eq!(lookups(&sh), ["%TE1%", "%TE1%"]);
}

/// A typed edit that normalises to the same call drops the matches and the locator.
#[test]
fn same_call_edit_clears_the_matches() {
    let mut sh = station_shell();
    type_call(&mut sh, "te1st");
    drop_down(&mut sh);
    let id = lookup_id(&sh);
    sh.answer(id, JobEvent::Locations(station_matches()));
    let d = station(&mut sh);
    assert_eq!(d.found, station_matches());
    assert_eq!(d.loc, "JO50AA");
    type_call(&mut sh, " ");
    let d = station(&mut sh);
    assert_eq!(d.call, "TE1ST");
    assert!(d.found.is_empty(), "the matches of the old text stayed");
    assert_eq!(d.loc, "", "the locator of the old text stayed");
}

/// The drop-down lists each call of a sorted answer once.
#[test]
fn call_dropdown_lists_each_call_once() {
    let mut sh = station_shell();
    type_call(&mut sh, "te1");
    drop_down(&mut sh);
    let id = lookup_id(&sh);
    let answer: Vec<(String, String)> = [
        ("TE1ST", "JO50AA"),
        ("TE1ST", "JO60AA"),
        ("TE1XY", "JO50AA"),
        ("TE1XY", "JO60AA"),
    ]
    .into_iter()
    .map(|(c, l)| (c.into(), l.into()))
    .collect();
    sh.answer(id, JobEvent::Locations(answer));
    for call in ["TE1ST", "TE1XY"] {
        assert_eq!(
            sh.harness.query_all_by_label(call).count(),
            1,
            "{call} is not listed once"
        );
    }
}

/// An answer to a closed dialog never reaches the next one.
#[test]
fn closed_dialog_drops_the_answer() {
    let mut sh = station_shell();
    type_call(&mut sh, "te1");
    drop_down(&mut sh);
    let id = lookup_id(&sh);
    // Close the list, then Cancel.
    drop_down(&mut sh);
    station_button(&sh, "Cancel").click();
    sh.settle();
    assert!(
        sh.state().maint.station_dlg.is_none(),
        "Cancel closed nothing"
    );
    // The Options button is disabled while the lookup runs; reopen through its opener.
    sh.state().open_delete_station();
    sh.settle();
    sh.answer(id, JobEvent::Locations(station_matches()));
    assert!(
        station(&mut sh).found.is_empty(),
        "the old answer was taken"
    );
}

/// The failure of a lookup the dialog no longer waits for is dropped; the failure of the
/// pending one is shown.
#[test]
fn stale_failure_is_dropped() {
    let mut sh = station_shell();
    type_call(&mut sh, "te1");
    drop_down(&mut sh);
    let old = lookup_id(&sh);
    type_call(&mut sh, "x");
    sh.answer(old, JobEvent::Failed("locked".into()));
    assert_eq!(station(&mut sh).error, None, "a stale failure was shown");
    // The app status shows it, as for every maintenance failure.
    assert_eq!(sh.state().status, "error: locked");
    drop_down(&mut sh);
    assert_eq!(lookups(&sh), ["%TE1%", "%TE1X%"]);
    let id = lookup_id(&sh);
    assert_ne!(id, old);
    sh.answer(id, JobEvent::Failed("locked".into()));
    assert_eq!(station(&mut sh).error.as_deref(), Some("locked"));
    sh.harness.get_by_label("locked");
}

/// While another maintenance job holds the slot, the lookup waits and starts once it is free.
#[test]
fn busy_slot_retries_the_lookup() {
    let mut sh = station_shell();
    sh.state()
        .request_maintenance(MaintenanceJob::Sizes)
        .expect("the slot is free");
    let other = last_job(&sh, |j| *j == MaintenanceJob::Sizes);
    assert_eq!(sh.state().maint.running, Some(other));
    type_call(&mut sh, "te1");
    drop_down(&mut sh);
    assert!(lookups(&sh).is_empty(), "queried while busy");
    assert_eq!(station(&mut sh).error, None);
    sh.answer(other, JobEvent::Done("sizes read".into()));
    assert_eq!(lookups(&sh), ["%TE1%"]);
    for _ in 0..3 {
        sh.harness.step();
    }
    assert_eq!(lookups(&sh), ["%TE1%"], "asked more than once");
    assert_eq!(station(&mut sh).error, None);
}

/// A synthetic selection: TE1ST at JO50AA among [`station_matches`]. A lookup the dialog
/// starts on it (the dialog before Task 14 looked up while typing) is answered with them, so no
/// lookup is pending after it.
fn select_te1st(sh: &mut Shell) {
    let d = sh.state().maint.station_dlg.as_mut().expect("open");
    d.found = station_matches();
    d.call = "TE1ST".into();
    d.loc = "JO50AA".into();
    sh.settle();
    if !lookups(sh).is_empty() {
        let id = lookup_id(sh);
        sh.answer(id, JobEvent::Locations(station_matches()));
    }
    assert_eq!(sh.state().maint.running, None, "a lookup is pending");
}

fn delete_jobs(sh: &Shell) -> Vec<MaintenanceJob> {
    jobs(sh)
        .into_iter()
        .filter(|j| matches!(j, MaintenanceJob::DeleteStation { .. }))
        .collect()
}

/// *(preservation)* Delete asks first with the "Delete Single Station" question; only Yes
/// queues the delete.
#[test]
fn delete_asks_first() {
    let mut sh = station_shell();
    select_te1st(&mut sh);
    station_button(&sh, "Delete").click();
    sh.settle();
    sh.harness
        .get_by_label("Do you really want to delete TE1ST JO50AA from the station database?");
    assert!(delete_jobs(&sh).is_empty(), "asked, not run");
    sh.harness
        .get_by_role_and_label(Role::Button, "No")
        .click_accesskit();
    sh.settle();
    assert!(delete_jobs(&sh).is_empty(), "No ran the delete");
    station_button(&sh, "Delete").click();
    sh.settle();
    sh.harness
        .get_by_role_and_label(Role::Button, "Yes")
        .click_accesskit();
    sh.settle();
    assert_eq!(
        delete_jobs(&sh),
        [MaintenanceJob::DeleteStation {
            call: "TE1ST".into(),
            loc: "JO50AA".into()
        }]
    );
}

/// Delete and Yes, from a selection made in the dialog; the id of the started delete.
fn confirmed_delete(sh: &mut Shell) -> u64 {
    station_button(sh, "Delete").click();
    sh.settle();
    sh.harness
        .get_by_role_and_label(Role::Button, "Yes")
        .click_accesskit();
    sh.settle();
    let id = last_job(sh, |j| matches!(j, MaintenanceJob::DeleteStation { .. }));
    assert_eq!(station(sh).delete_job, Some(id));
    id
}

/// The failure of the confirmed delete reaches the dialog; the failure of another job does not.
#[test]
fn confirmed_delete_failure_reaches_the_dialog() {
    let mut sh = station_shell();
    select_te1st(&mut sh);
    let id = confirmed_delete(&mut sh);
    sh.answer(id, JobEvent::Failed("locked".into()));
    assert_eq!(station(&mut sh).error.as_deref(), Some("locked"));
    assert_eq!(station(&mut sh).delete_job, None);
    // A job the dialog did not start, answered while it runs (so it passes the `running` guard
    // of `on_maint_event`), leaves the dialog's text alone.
    sh.state()
        .request_maintenance(MaintenanceJob::Sizes)
        .expect("the slot is free");
    let other = last_job(&sh, |j| *j == MaintenanceJob::Sizes);
    assert_eq!(sh.state().maint.running, Some(other));
    sh.answer(other, JobEvent::Failed("disk full".into()));
    assert_eq!(station(&mut sh).error.as_deref(), Some("locked"));
    assert_eq!(sh.state().status, "error: disk full");
}

/// The answer of the confirmed delete clears the selection, and the next drop-down asks again;
/// the answer of another job does not. The selection is made through the drop-down.
#[test]
fn confirmed_delete_done_clears_the_dialog() {
    let mut sh = station_shell();
    type_call(&mut sh, "te1");
    drop_down(&mut sh);
    let id = lookup_id(&sh);
    sh.answer(id, JobEvent::Locations(station_matches()));
    sh.harness.get_by_label("TE1XY");
    sh.harness.get_by_label("TE1ST").click();
    sh.settle();
    {
        let d = station(&mut sh);
        assert_eq!(d.call, "TE1ST");
        assert_eq!(d.loc, "JO50AA");
        assert_eq!(d.locs().cloned().collect::<Vec<_>>(), ["JO50AA", "JO60AA"]);
    }
    sh.state()
        .request_maintenance(MaintenanceJob::Sizes)
        .expect("the slot is free");
    let other = last_job(&sh, |j| *j == MaintenanceJob::Sizes);
    sh.answer(other, JobEvent::Done("sizes read".into()));
    assert_eq!(
        station(&mut sh).loc,
        "JO50AA",
        "another job's answer cleared it"
    );
    assert!(!station(&mut sh).found.is_empty());

    let del = confirmed_delete(&mut sh);
    sh.answer(del, JobEvent::Done("deleted".into()));
    {
        let d = station(&mut sh);
        assert_eq!(d.loc, "");
        assert!(d.found.is_empty());
        assert_eq!(d.delete_job, None);
    }
    drop_down(&mut sh);
    assert_eq!(lookups(&sh).last().map(String::as_str), Some("%TE1ST%"));
}

/// Escape and the × are Cancel (`CancelButton = btn_Cancel`); Enter does nothing.
#[test]
fn station_escape_and_x_cancel() {
    let mut sh = station_shell();
    tap(&mut sh, Key::Enter);
    assert!(sh.state().maint.station_dlg.is_some(), "Enter closed it");
    tap(&mut sh, Key::Escape);
    assert!(
        sh.state().maint.station_dlg.is_none(),
        "Escape kept it open"
    );
    assert!(sh.state().options_dlg.is_some(), "Escape closed Options");
    open_station(&mut sh);
    station_button(&sh, "×").click();
    sh.settle();
    assert!(sh.state().maint.station_dlg.is_none(), "the × kept it open");
    assert!(jobs(&sh).is_empty(), "{:?}", jobs(&sh));
}
