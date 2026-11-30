//! `LocalObstructionsDlg` on the shared Designer frame at its Designer layout (Phase 5 Task 11).
//!
//! The layout and the cell cases draw an `ObstructionsDlg` through its own harness; the commit
//! cases open it through its caller, the "Manage" button of the Options Stations tab, with
//! counting fake services, and read what reaches `obstruction_store`.

mod gui_ref;

use airscout::ui::dialogs::obstructions::ObstructionsDlg;
use airscout::ui::dialogs::watchlist::DlgResult;
use airscout::ui::options::OptionsTab;
use as_elevation::{ElevationModel, LocalObstruction};
use eframe::egui::{self, vec2, Event, Id, Key, Modifiers, Rect, Vec2};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use gui_ref::adapters::{observe_local_obstructions_dlg, stored_obstruction};
use gui_ref::dialog::{dialog_harness, fit_failures, settled, RENDER_SETTINGS};
use gui_ref::fidelity::{assert_designer_rects, assert_window};
use gui_ref::shell::{shell, Args, Shell};

const LARGE: Vec2 = vec2(1366.0, 768.0);

/// The Designer controls the port draws at their Designer rects.
const DESIGNER: [&str; 5] = ["dgv_Main", "label1", "btn_ClearAll", "btn_Cancel", "btn_OK"];

/// The column headers (`dc_Bearing`, `dc_Distance`, `dc_Height`) and their texts.
const HEADERS: [(&str, &str); 3] = [
    ("dc_Bearing", "Bearing [deg]"),
    ("dc_Distance", "Distance [m]"),
    ("dc_Height", "Height [m]"),
];

/// The dialog and the first result other than `Open` it gave.
struct Run {
    dlg: ObstructionsDlg,
    result: Option<DlgResult>,
}

fn harness(o: &LocalObstruction) -> Harness<'static, Run> {
    let run = Run {
        dlg: ObstructionsDlg::new(ElevationModel::Globe, o),
        result: None,
    };
    dialog_harness(run, LARGE, 1.0, |ctx, run| {
        if run.result.is_none() {
            let r = run.dlg.show(ctx);
            if r != DlgResult::Open {
                run.result = Some(r);
            }
        }
    })
}

/// The area rect of the obstruction dialog in the last pass.
fn dialog_area(ctx: &egui::Context) -> Rect {
    ctx.memory(|m| m.area_rect(Id::unique("obstructions_dlg")))
        .expect("the obstruction dialog is drawn")
}

/// Click the button `label` of the obstruction dialog (Options has buttons of the same name).
fn click_in_dialog<S>(h: &mut Harness<'static, S>, label: &str) {
    let area = dialog_area(&h.ctx);
    let node = h
        .query_all_by_role_and_label(Role::Button, label)
        .find(|n| area.contains(n.rect().center()))
        .unwrap_or_else(|| panic!("no `{label}` button in the dialog"));
    node.click();
}

/// Type `text` into the cell named `name` ("<bearing> distance" or "<bearing> height"),
/// replacing its text.
fn type_into_cell<S>(h: &mut Harness<'static, S>, name: &str, text: &str) {
    h.get_by_role_and_label(Role::SpinButton, name).click();
    h.step();
    h.step();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.step();
    h.get_by_role_and_label(Role::SpinButton, name)
        .type_text(text);
    h.step();
    h.step();
}

/// The Options shell on the Stations tab with [`stored_obstruction`] in the elevation database
/// and the obstruction dialog opened through "Manage".
fn manage() -> Shell {
    let mut sh = shell(as_settings::Settings::default(), LARGE);
    *sh.obstruction.borrow_mut() = Some(stored_obstruction());
    sh.open_options(OptionsTab::Stations);
    sh.calls.borrow_mut().mark();
    sh.harness
        .get_by_role_and_label(Role::Button, "Manage")
        .click();
    sh.settle();
    assert!(
        sh.state().obstructions_dlg.is_some(),
        "Manage opens the dialog"
    );
    sh
}

/// The obstructions given to `obstruction_store` since the mark.
fn stored(sh: &Shell) -> Vec<(ElevationModel, LocalObstruction)> {
    sh.calls
        .borrow()
        .since_mark()
        .named("obstruction_store")
        .into_iter()
        .map(|c| match c.args {
            Args::Obstruction { model, obstruction } => (model, *obstruction),
            _ => panic!("obstruction_store without its obstruction"),
        })
        .collect()
}

/// The stored obstruction at the position the dialog was opened for (the draft My position).
fn expected(sh: &mut Shell) -> LocalObstruction {
    let d = &sh.state().options_dlg.as_ref().expect("Options open").draft;
    LocalObstruction {
        lat: d.my_lat,
        lon: d.my_lon,
        ..stored_obstruction()
    }
}

#[test]
fn obstructions_dlg_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let o = observe_local_obstructions_dlg(size, ppp);
        assert_window("LocalObstructionsDlg", &o.trace);
        assert_designer_rects("LocalObstructionsDlg", &o.trace, &DESIGNER);
        assert_eq!(o.frame.client.size(), vec2(325.0, 621.0), "{at}");
        let grid = o
            .trace
            .iter()
            .find(|e| e.name == "dgv_Main")
            .expect("dgv_Main traced")
            .rect;
        let mut right = grid.min.x;
        for (name, text) in HEADERS {
            let entries: Vec<_> = o.trace.iter().filter(|e| e.name == name).collect();
            assert_eq!(
                entries.len(),
                1,
                "{at}: {name} drawn {} times",
                entries.len()
            );
            let e = entries[0];
            assert_eq!(e.text, text, "{at}: {name}");
            assert_eq!(e.path, ["dgv_Main"], "{at}: {name}");
            assert!(
                grid.contains_rect(e.rect),
                "{at}: {name} {:?} outside dgv_Main {grid:?}",
                e.rect
            );
            assert!(e.rect.min.x >= right - 0.5, "{at}: {name} out of order");
            right = e.rect.max.x;
        }
        let fails = fit_failures("LocalObstructionsDlg", &o.trace, &o.fits, &[]);
        assert!(fails.is_empty(), "{at}: {fails:#?}");
        // Every header painted its text on one line.
        for (name, _) in HEADERS {
            assert!(
                o.fits.iter().any(|f| f.name == name && f.rows == 1),
                "{at}: {name} painted no one-line text"
            );
        }
    }
}

/// `btn_ClearAll` has `DialogResult = OK`: Clear All zeroes every row and closes with OK.
#[test]
fn clear_all_closes_with_zeros() {
    let o = stored_obstruction();
    let mut h = harness(&o);
    settled(&mut h);
    h.get_by_role_and_label(Role::Button, "Clear All").click();
    settled(&mut h);
    assert_eq!(h.state().result, Some(DlgResult::Ok));
    let r = h.state().dlg.result();
    assert!(
        r.distance.iter().chain(&r.height).all(|&v| v == 0.0),
        "Clear All left a value"
    );
    assert_eq!((r.lat, r.lon), (o.lat, o.lon));
}

/// Through the caller: Clear All stores zeros for the effective model.
#[test]
fn clear_all_stores_zeros_through_options() {
    let mut sh = manage();
    click_in_dialog(&mut sh.harness, "Clear All");
    sh.settle();
    assert!(sh.state().obstructions_dlg.is_none(), "Clear All closes");
    let got = stored(&sh);
    assert_eq!(got.len(), 1, "one store");
    let (model, o) = &got[0];
    assert_eq!(*model, ElevationModel::Globe);
    assert!(o.distance.iter().chain(&o.height).all(|&v| v == 0.0));
}

/// *(preservation)* Cancel stores nothing, also after a typed cell.
#[test]
fn cancel_keeps_stored_values() {
    let mut sh = manage();
    type_into_cell(&mut sh.harness, "3 height", "25");
    sh.settle();
    click_in_dialog(&mut sh.harness, "Cancel");
    sh.settle();
    assert!(sh.state().obstructions_dlg.is_none(), "Cancel closes");
    assert!(stored(&sh).is_empty(), "Cancel stored {:?}", stored(&sh));
}

/// OK with nothing typed stores the obstruction exactly as loaded: the decimals, the value out
/// of the field range and the negative one included; the Options draft is unchanged.
#[test]
fn ok_without_edit_keeps_stored_values() {
    let mut sh = manage();
    let draft = sh.state().options_dlg.as_ref().unwrap().draft.clone();
    let want = expected(&mut sh);
    click_in_dialog(&mut sh.harness, "OK");
    sh.settle();
    assert!(sh.state().obstructions_dlg.is_none(), "OK closes");
    let got = stored(&sh);
    assert_eq!(got.len(), 1, "one store");
    assert_eq!(got[0], (ElevationModel::Globe, want));
    assert_eq!(sh.state().options_dlg.as_ref().unwrap().draft, draft);
}

/// Tab over the number cells, then OK: every cell keeps its stored value.
#[test]
fn tab_over_cells_keeps_stored_values() {
    let o = stored_obstruction();
    let mut h = harness(&o);
    settled(&mut h);
    h.get_by_role_and_label(Role::SpinButton, "0 distance")
        .focus();
    h.step();
    for _ in 0..6 {
        h.key_press(Key::Tab);
        h.step();
    }
    assert!(
        h.get_all_by_role(Role::SpinButton)
            .any(|n| n.accesskit_node().is_focused()),
        "Tab stays on the cells"
    );
    h.get_by_role_and_label(Role::Button, "OK").click();
    settled(&mut h);
    assert_eq!(h.state().result, Some(DlgResult::Ok));
    assert_eq!(h.state().dlg.result(), o);
}

/// A typed cell is stored by OK: the value typed into the focused cell reaches the store when
/// OK is clicked while the cell still has focus (the accept boundary).
#[test]
fn typed_cell_then_ok_stores_it() {
    let mut sh = manage();
    let mut want = expected(&mut sh);
    type_into_cell(&mut sh.harness, "3 height", "25");
    click_in_dialog(&mut sh.harness, "OK");
    sh.settle();
    assert!(sh.state().obstructions_dlg.is_none(), "OK closes");
    want.height[3] = 25.0;
    let got = stored(&sh);
    assert_eq!(got.len(), 1, "one store");
    assert_eq!(got[0], (ElevationModel::Globe, want));
}

/// The accessible name of the focused cell, if a cell has focus.
fn focused_cell<S>(h: &Harness<'static, S>) -> Option<String> {
    h.get_all_by_role(Role::SpinButton)
        .find(|n| n.accesskit_node().is_focused())
        .and_then(|n| n.accesskit_node().label())
}

/// The grid takes Enter while a cell has focus (`DataGridView.ProcessDialogKey`): Enter
/// commits the cell and moves to the same column of the next row; the dialog stays open and
/// stores nothing until OK.
#[test]
fn enter_in_cell_moves_down_and_keeps_dialog_open() {
    let mut sh = manage();
    let mut want = expected(&mut sh);
    type_into_cell(&mut sh.harness, "3 height", "25");
    tap(&mut sh, Key::Enter);
    assert!(
        sh.state().obstructions_dlg.is_some(),
        "Enter in a cell closed the dialog"
    );
    assert!(
        stored(&sh).is_empty(),
        "Enter in a cell stored {:?}",
        stored(&sh)
    );
    assert_eq!(
        sh.state().obstructions_dlg.as_ref().unwrap().height[3],
        25.0,
        "Enter commits the cell"
    );
    assert_eq!(focused_cell(&sh.harness).as_deref(), Some("4 height"));
    // Type down the column: the next value replaces the text of the next row.
    sh.harness
        .get_by_role_and_label(Role::SpinButton, "4 height")
        .type_text("30");
    sh.settle();
    tap(&mut sh, Key::Enter);
    assert!(
        sh.state().obstructions_dlg.is_some(),
        "the second Enter closed the dialog"
    );
    assert_eq!(focused_cell(&sh.harness).as_deref(), Some("5 height"));
    click_in_dialog(&mut sh.harness, "OK");
    sh.settle();
    want.height[3] = 25.0;
    want.height[4] = 30.0;
    assert_eq!(stored(&sh), [(ElevationModel::Globe, want)]);
}

/// Enter in a cell of the last row commits it and stays on that row.
#[test]
fn enter_in_last_row_stays() {
    let o = stored_obstruction();
    let mut h = harness(&o);
    settled(&mut h);
    h.get_by_role_and_label(Role::SpinButton, "0 distance")
        .focus();
    settled(&mut h);
    // Walk to the last row with Enter, as a user typing down the column would.
    for _ in 0..359 {
        tap_h(&mut h, Key::Enter);
    }
    assert_eq!(focused_cell(&h).as_deref(), Some("359 distance"));
    tap_h(&mut h, Key::Enter);
    assert_eq!(
        h.state().result,
        None,
        "Enter in the last row closed the dialog"
    );
    assert_eq!(focused_cell(&h).as_deref(), Some("359 distance"));
    assert_eq!(h.state().dlg.result(), o, "Enter changed a value");
}

/// Escape while a cell is edited undoes only that cell (`DataGridView` `CancelEdit`) and keeps
/// the dialog open; the next Escape, with no cell focused, is Cancel.
#[test]
fn escape_in_edited_cell_restores_it() {
    let mut sh = manage();
    let before = sh.state().obstructions_dlg.as_ref().unwrap().height[3];
    type_into_cell(&mut sh.harness, "2 distance", "40");
    tap(&mut sh, Key::Enter);
    type_into_cell(&mut sh.harness, "3 height", "25");
    assert_eq!(
        sh.state().obstructions_dlg.as_ref().unwrap().height[3],
        25.0
    );
    tap(&mut sh, Key::Escape);
    let dlg = sh
        .state()
        .obstructions_dlg
        .as_ref()
        .expect("Escape in a cell closed the dialog");
    assert_eq!(dlg.height[3], before, "Escape keeps the typed value");
    assert_eq!(dlg.distance[2], 40.0, "Escape undid another cell");
    assert!(sh.state().options_dlg.is_some());
    assert!(stored(&sh).is_empty(), "Escape stored");
    let shown = sh
        .harness
        .get_by_role_and_label(Role::SpinButton, "3 height")
        .accesskit_node()
        .numeric_value();
    assert_eq!(shown, Some(before), "the cell shows the restored value");
    tap(&mut sh, Key::Escape);
    assert!(
        sh.state().obstructions_dlg.is_none(),
        "Escape with no cell focused cancels"
    );
    assert!(
        sh.state().options_dlg.is_some(),
        "Escape closes only the dialog"
    );
    assert!(stored(&sh).is_empty(), "Cancel stored");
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

/// [`tap`] on the dialog harness.
fn tap_h<S>(h: &mut Harness<'static, S>, key: Key) {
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
    settled(h);
}

/// With no cell focused, Enter is OK (the `AcceptButton`); Escape (the `CancelButton`) and the
/// × are Cancel.
#[test]
fn obstruction_keys() {
    let mut sh = manage();
    tap(&mut sh, Key::Escape);
    assert!(sh.state().obstructions_dlg.is_none(), "Escape closes");
    assert!(
        sh.state().options_dlg.is_some(),
        "Escape closes only the dialog"
    );
    assert!(stored(&sh).is_empty(), "Escape stored");

    let mut sh = manage();
    click_in_dialog(&mut sh.harness, "×");
    sh.settle();
    assert!(sh.state().obstructions_dlg.is_none(), "× closes");
    assert!(sh.state().options_dlg.is_some(), "× closes only the dialog");
    assert!(stored(&sh).is_empty(), "× stored");

    let mut sh = manage();
    let want = expected(&mut sh);
    tap(&mut sh, Key::Enter);
    assert!(sh.state().obstructions_dlg.is_none(), "Enter closes");
    assert!(
        sh.state().options_dlg.is_some(),
        "Enter closes only the dialog"
    );
    assert_eq!(stored(&sh), [(ElevationModel::Globe, want)]);
}

/// The C# catches a failed load, only logs it and opens no dialog (`OptionsDlg.cs:1163-1180`):
/// the port logs it too, leaves the app status alone and stores nothing.
#[test]
fn load_failure_opens_no_dialog() {
    let mut sh = shell(as_settings::Settings::default(), LARGE);
    sh.open_options(OptionsTab::Stations);
    sh.calls.borrow_mut().mark();
    let status = sh.state().status.clone();
    sh.harness
        .get_by_role_and_label(Role::Button, "Manage")
        .click();
    sh.settle();
    assert!(sh.state().obstructions_dlg.is_none(), "a dialog opened");
    assert_eq!(sh.state().status, status, "the failure reached the status");
    assert!(stored(&sh).is_empty());
}
