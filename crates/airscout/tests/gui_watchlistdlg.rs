//! `WatchlistDlg` on the shared Designer frame at its Designer layout (Phase 5 Task 17).
//!
//! The layout and the grid cases draw a `WatchlistDlg` through its own harness
//! ([`observe_watchlist_dlg`]); the nested case opens it through its Options opener, the "Manage
//! Watchlist" button of the Watchlist tab, in the app shell with `CountingServices`, and answers
//! its station list as the worker would.

mod gui_ref;

use airscout::services::ServiceEvent;
use airscout::ui::dialogs::watchlist::{self, DlgResult, WatchlistDlg};
use airscout::ui::forms::trace::Entry;
use airscout::ui::options::OptionsTab;
use as_settings::{Settings, WatchlistItem};
use eframe::egui::accesskit::Role;
use eframe::egui::{self, vec2, Event, Id, Key, Modifiers, Rect, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use gui_ref::adapters::{observe_watchlist_dlg, observe_watchlist_dlg_with, watchlist_stations};
use gui_ref::dialog::{dialog_harness, fit_failures, settled, RENDER_SETTINGS};
use gui_ref::fidelity::{
    assert_allowlist, assert_designer_rects, assert_runtime_rect, assert_window,
};
use gui_ref::shell::{shell, Args, Shell};

const LARGE: Vec2 = vec2(1366.0, 768.0);

/// The Designer controls with a Designer rect.
const DESIGNER: [&str; 13] = [
    "ss_Watchlist_Main",
    "btn_Watchlist_Add",
    "btn_Watchlist_Remove",
    "btn_Watchlist_RemoveAll",
    "btn_Watchlist_Cancel",
    "btn_Watchlist_OK",
    "label1",
    "tb_Watchlist_Callsigns",
    "tb_Watchlist_Selected",
    "dgv_Watchlist_Callsigns",
    "dgv_Watchlist_Selected",
    "label2",
    "label3",
];

const POPULATING: &str = "Lists are being populated. Please wait...";
const READY: &str = "Ready.";

/// The arrows and OK, which wait for the station list.
const GUARDED: [&str; 4] = [">", "<", "<<", "OK"];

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
fn watchlist_dlg_matches_designer() {
    assert_allowlist("WatchlistDlg");
    for (size, ppp) in RENDER_SETTINGS {
        let at_ = format!("{size:?} ppp {ppp}");
        let loading = observe_watchlist_dlg_with(size, ppp, |_| {});
        let ready = observe_watchlist_dlg(size, ppp);
        for o in [&loading, &ready] {
            assert_window("WatchlistDlg", &o.trace);
            assert_designer_rects("WatchlistDlg", &o.trace, &DESIGNER);
            let fails = fit_failures("WatchlistDlg", &o.trace, &o.fits, &[]);
            assert!(fails.is_empty(), "{at_}: {fails:#?}");
            assert_eq!(o.frame.client.size(), vec2(484.0, 457.0), "{at_}");
            // `ss_Watchlist_Main` docks at the bottom of the client; its label is inset as in
            // `widgets::status_strip`.
            let c = o.frame.client;
            assert_runtime_rect(
                &o.trace,
                "tsl_Watchlist_Main",
                &["ss_Watchlist_Main"],
                at(c, 4.0, 437.5, 476.0, 17.0),
            );
            for name in ["label1", "label2", "label3", "tsl_Watchlist_Main"] {
                assert!(
                    o.fits.iter().any(|f| f.name == name),
                    "{at_}: {name} records its painted text"
                );
            }
        }
        assert_eq!(entry_text(&loading.trace, "tsl_Watchlist_Main"), POPULATING);
        assert_eq!(entry_text(&ready.trace, "tsl_Watchlist_Main"), READY);
    }
}

// ---- the dialog alone

/// The dialog and the first result other than `Open` it gave.
struct Run {
    dlg: WatchlistDlg,
    result: Option<DlgResult>,
}

/// The dialog on the watchlist TE1ST, nothing loaded yet.
fn harness() -> Harness<'static, Run> {
    let run = Run {
        dlg: WatchlistDlg::new(vec![("TE1ST".into(), "JO50AA".into())]),
        result: None,
    };
    let mut h = dialog_harness(run, LARGE, 1.0, |ctx, run| {
        if run.result.is_none() {
            let r = watchlist::show(ctx, &mut run.dlg);
            if r != DlgResult::Open {
                run.result = Some(r);
            }
        }
    });
    settled(&mut h);
    h
}

/// [`harness`] with `list` loaded.
fn loaded(list: Vec<(String, String)>) -> Harness<'static, Run> {
    let mut h = harness();
    h.state_mut().dlg.set_all(list);
    settled(&mut h);
    h
}

/// The area rect of the watchlist dialog in the last pass.
fn dialog_area(ctx: &egui::Context) -> Rect {
    ctx.memory(|m| m.area_rect(Id::unique(watchlist::DIALOG_ID)))
        .expect("the watchlist dialog is drawn")
}

/// The button `label` of the watchlist dialog (Options has buttons of the same name).
fn dialog_button<'a, S>(h: &'a Harness<'static, S>, label: &'a str) -> egui_kittest::Node<'a> {
    let area = dialog_area(&h.ctx);
    h.query_all_by_role_and_label(Role::Button, label)
        .find(|n| area.contains(n.rect().center()))
        .unwrap_or_else(|| panic!("no `{label}` button in the dialog"))
}

fn disabled<S>(h: &Harness<'static, S>, label: &str) -> bool {
    dialog_button(h, label).accesskit_node().is_disabled()
}

/// The call cell `call` of the left (`left`) or the right grid.
fn cell<'a, S>(h: &'a Harness<'static, S>, call: &'a str, left: bool) -> egui_kittest::Node<'a> {
    let area = dialog_area(&h.ctx);
    let middle = area.center().x;
    h.query_all_by_label(call)
        .find(|n| area.contains(n.rect().center()) && (n.rect().center().x < middle) == left)
        .unwrap_or_else(|| panic!("no `{call}` row in the {} grid", side(left)))
}

fn side(left: bool) -> &'static str {
    if left {
        "left"
    } else {
        "right"
    }
}

/// Two clicks on the call cell `call` in one pass (`Node::click` queues one pass per event,
/// each a step apart, which is longer than egui's double-click delay).
fn double_click<S>(h: &mut Harness<'static, S>, call: &str, left: bool) {
    let pos = cell(h, call, left).rect().center();
    h.input_mut().events.push(Event::PointerMoved(pos));
    for pressed in [true, false, true, false] {
        h.input_mut().events.push(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    h.step();
    settled(h);
}

/// Whether the call `call` has a row in the left or the right grid.
fn has_row<S>(h: &Harness<'static, S>, call: &str, left: bool) -> bool {
    let area = dialog_area(&h.ctx);
    let middle = area.center().x;
    h.query_all_by_label(call)
        .any(|n| area.contains(n.rect().center()) && (n.rect().center().x < middle) == left)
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
    settled(h);
}

#[test]
fn watchlist_disabled_until_loaded() {
    let mut h = harness();
    assert_eq!(h.state().dlg.status(), POPULATING);
    for b in GUARDED {
        assert!(disabled(&h, b), "`{b}` is enabled before the list");
    }
    assert!(!disabled(&h, "Cancel"), "Cancel is disabled");
    h.state_mut().dlg.set_all(watchlist_stations());
    settled(&mut h);
    assert_eq!(h.state().dlg.status(), READY);
    for b in GUARDED {
        assert!(!disabled(&h, b), "`{b}` stays disabled after the list");
    }
}

/// *(preservation)* The filters are `LIKE 'text%'` on Call, case-insensitive
/// (`WatchlistDlg.cs:165-180`).
#[test]
fn watchlist_filter_is_case_insensitive_prefix() {
    let mut d = WatchlistDlg::new(Vec::new());
    d.set_all(vec![
        ("XTE1".into(), "JO50AA".into()),
        ("TE2ST".into(), "JO60AA".into()),
        ("TE1ST".into(), "JO50AA".into()),
    ]);
    d.all_filter = "te".into();
    let mut calls: Vec<String> = d.available().into_iter().map(|(c, _)| c).collect();
    calls.sort();
    assert_eq!(calls, ["TE1ST", "TE2ST"]);
    d.all_filter.clear();
    assert_eq!(d.available().len(), 3);
}

/// Scrolled to its end, the last row of a long grid lies inside the grid, and the scroll body,
/// the header and the spacing between them fill the Designer height of the grid: the body
/// neither runs on under the grid's clip nor stops short of its bottom edge.
#[test]
fn last_grid_row_is_inside_the_grid_when_scrolled_to_the_end() {
    let list: Vec<(String, String)> = (1..=40)
        .map(|i| (format!("TE{i}ST"), "JO50AA".to_owned()))
        .collect();
    let mut h = harness();
    h.state_mut().dlg.set_all(list);
    let (t, _) = settled(&mut h);
    let grid = t
        .iter()
        .find(|e| e.name == "dgv_Watchlist_Callsigns")
        .expect("the left grid is traced")
        .rect;
    let inner = grid.shrink(1.0);
    let calls: Vec<String> = h
        .state()
        .dlg
        .available()
        .into_iter()
        .map(|(c, _)| c)
        .collect();
    let (first, last) = (calls[0].clone(), calls[calls.len() - 1].clone());
    // a row's cell text sits at the top of its row: the first row starts below the header
    // and the spacing
    let spacing = h.ctx.global_style().spacing.item_spacing.y;
    let top = cell(&h, &first, true).rect().top();
    assert!(
        (top - (inner.top() + 20.0 + spacing)).abs() < 0.5,
        "first row at {top}, grid {inner:?}"
    );
    h.event(Event::PointerMoved(inner.center()));
    let mut last_top = f32::NAN;
    let mut still = 0;
    for _ in 0..200 {
        h.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -200.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        h.step();
        let now = has_row(&h, &last, true).then(|| cell(&h, &last, true).rect().top());
        still = if now == Some(last_top) { still + 1 } else { 0 };
        last_top = now.unwrap_or(f32::NAN);
        if still >= 10 {
            break;
        }
    }
    settled(&mut h);
    let row_top = cell(&h, &last, true).rect().top();
    assert!(
        row_top + 18.0 <= inner.bottom() + 0.5,
        "last row {row_top}..{} below the grid {inner:?}",
        row_top + 18.0
    );
    // at its end the body ends with the last row (`TableBody::rows` adds no spacing after it),
    // so the scroll body, the header and the spacing between them fill the grid exactly
    assert!(
        (row_top + 18.0 - inner.bottom()).abs() < 0.5,
        "scroll body ends at {}, the grid at {}",
        row_top + 18.0,
        inner.bottom()
    );
}

/// Both grids are sorted by Call (`DefaultView.Sort = "Call ASC"`, `WatchlistDlg.cs:21-30`).
#[test]
fn grids_are_sorted_by_call() {
    let mut d = WatchlistDlg::new(vec![
        ("TE2ST".into(), "JO60AA".into()),
        ("TE1ST".into(), "JO50AA".into()),
    ]);
    d.set_all(vec![
        ("XTE1".into(), "JO50AA".into()),
        ("TE2ST".into(), "JO60AA".into()),
        ("TE1ST".into(), "JO50AA".into()),
    ]);
    let calls: Vec<String> = d.available().into_iter().map(|(c, _)| c).collect();
    assert_eq!(calls, ["TE1ST", "TE2ST", "XTE1"]);
    let calls: Vec<&str> = d.selected().iter().map(|(c, _)| c.as_str()).collect();
    assert_eq!(calls, ["TE1ST", "TE2ST"]);
}

/// A typed filter is upper-cased (`CharacterCasing = Upper`) and filters the grid it belongs to.
#[test]
fn typed_filter_filters_its_grid() {
    let mut list = watchlist_stations();
    list.push(("XTE1".into(), "JO50AA".into()));
    let mut h = loaded(list);
    assert!(has_row(&h, "XTE1", true));
    h.get_by_role_and_label(Role::TextInput, "Available Callsigns")
        .click();
    h.step();
    h.step();
    h.get_by_role_and_label(Role::TextInput, "Available Callsigns")
        .type_text("te");
    settled(&mut h);
    assert_eq!(h.state().dlg.all_filter, "TE");
    assert!(!has_row(&h, "XTE1", true), "XTE1 passes the filter");
    assert!(has_row(&h, "TE1ST", true) && has_row(&h, "TE2ST", true));
    assert!(
        has_row(&h, "TE1ST", false),
        "the right grid is filtered too"
    );
}

/// A double-click on a row of the left grid adds it, on the right grid removes it
/// (`WatchlistDlg.cs:245-255`).
#[test]
fn double_click_moves_a_row() {
    let mut h = loaded(watchlist_stations());
    assert!(!has_row(&h, "TE2ST", false));
    double_click(&mut h, "TE2ST", true);
    assert!(has_row(&h, "TE2ST", false), "double-click does not add");
    assert_eq!(
        h.state().dlg.selected(),
        [
            ("TE1ST".to_string(), "JO50AA".to_string()),
            ("TE2ST".to_string(), "JO60AA".to_string())
        ]
    );
    double_click(&mut h, "TE1ST", false);
    assert!(!has_row(&h, "TE1ST", false), "double-click does not remove");
    assert_eq!(
        h.state().dlg.selected(),
        [("TE2ST".to_string(), "JO60AA".to_string())]
    );
}

/// A click selects one row; the arrows move the selected rows; `<<` empties the right grid.
#[test]
fn arrows_move_the_selected_rows() {
    let mut h = loaded(watchlist_stations());
    cell(&h, "TE2ST", true).click();
    settled(&mut h);
    dialog_button(&h, ">").click();
    settled(&mut h);
    assert_eq!(h.state().dlg.selected().len(), 2);
    cell(&h, "TE1ST", false).click();
    settled(&mut h);
    dialog_button(&h, "<").click();
    settled(&mut h);
    assert_eq!(
        h.state().dlg.selected(),
        [("TE2ST".to_string(), "JO60AA".to_string())]
    );
    dialog_button(&h, "<<").click();
    settled(&mut h);
    assert!(h.state().dlg.selected().is_empty());
    assert_eq!(h.state().result, None, "an arrow closed the dialog");
}

/// Ctrl (Cmd) adds a row to the selection and Shift selects a range (`MultiSelect`); a plain
/// click selects one row again.
#[test]
fn modifier_clicks_select_several_rows() {
    let mut list = watchlist_stations();
    list.push(("TE3ST".into(), "JO60AA".into()));
    list.push(("TE4ST".into(), "JO50AA".into()));
    let mut h = WatchlistDlg::new(Vec::new());
    h.set_all(list);
    let run = Run {
        dlg: h,
        result: None,
    };
    let mut h = dialog_harness(run, LARGE, 1.0, |ctx, run| {
        watchlist::show(ctx, &mut run.dlg);
    });
    settled(&mut h);
    cell(&h, "TE1ST", true).click();
    settled(&mut h);
    cell(&h, "TE3ST", true).click_modifiers(Modifiers::COMMAND);
    settled(&mut h);
    dialog_button(&h, ">").click();
    settled(&mut h);
    let calls = |h: &Harness<'static, Run>| -> Vec<String> {
        h.state()
            .dlg
            .selected()
            .iter()
            .map(|(c, _)| c.clone())
            .collect()
    };
    assert_eq!(calls(&h), ["TE1ST", "TE3ST"]);
    dialog_button(&h, "<<").click();
    settled(&mut h);
    cell(&h, "TE2ST", true).click();
    settled(&mut h);
    cell(&h, "TE4ST", true).click_modifiers(Modifiers::SHIFT);
    settled(&mut h);
    dialog_button(&h, ">").click();
    settled(&mut h);
    assert_eq!(calls(&h), ["TE2ST", "TE3ST", "TE4ST"]);
    dialog_button(&h, "<<").click();
    settled(&mut h);
    cell(&h, "TE1ST", true).click();
    settled(&mut h);
    dialog_button(&h, ">").click();
    settled(&mut h);
    assert_eq!(calls(&h), ["TE1ST"], "a plain click keeps an old selection");
}

/// Enter is OK (the `AcceptButton`) once the list is in; Escape (the `CancelButton`) and the ×
/// are Cancel.
#[test]
fn watchlist_keys() {
    let mut h = harness();
    tap(&mut h, Key::Enter);
    assert_eq!(h.state().result, None, "Enter before the list closed");

    let mut h = loaded(watchlist_stations());
    tap(&mut h, Key::Enter);
    assert_eq!(h.state().result, Some(DlgResult::Ok));

    let mut h = loaded(watchlist_stations());
    tap(&mut h, Key::Escape);
    assert_eq!(h.state().result, Some(DlgResult::Cancel));

    let mut h = harness();
    tap(&mut h, Key::Escape);
    assert_eq!(
        h.state().result,
        Some(DlgResult::Cancel),
        "Escape while loading"
    );

    let mut h = loaded(watchlist_stations());
    dialog_button(&h, "×").click();
    settled(&mut h);
    assert_eq!(h.state().result, Some(DlgResult::Cancel));

    let mut h = loaded(watchlist_stations());
    dialog_button(&h, "Cancel").click();
    settled(&mut h);
    assert_eq!(h.state().result, Some(DlgResult::Cancel));
}

/// The dialog holds call signs and locators: its `Debug` shows neither.
#[test]
fn watchlist_debug_redacts() {
    let mut d = WatchlistDlg::new(vec![("TE1ST".into(), "JO50AA".into())]);
    d.set_all(watchlist_stations());
    let text = format!("{d:?}");
    for secret in ["TE1ST", "TE2ST", "JO50AA", "JO60AA"] {
        assert!(!text.contains(secret), "{text}");
    }
}

// ---- nested in Options

/// The Options shell on the Watchlist tab with the watchlist TE1ST, the calls marked and the
/// dialog opened through "Manage Watchlist".
fn manage() -> Shell {
    let mut s = Settings::default();
    s.watchlist.0.push(WatchlistItem {
        call: "TE1ST".into(),
        loc: "JO50AA".into(),
        ..WatchlistItem::default()
    });
    let mut sh = shell(s, LARGE);
    sh.open_options(OptionsTab::Watchlist);
    sh.calls.borrow_mut().mark();
    click_manage(&mut sh);
    assert!(watchlist_open(&mut sh), "Manage Watchlist opens the dialog");
    sh
}

/// Click "Manage Watchlist" of the Options Watchlist tab (the Multi tab has a button of the same
/// name under the Options modal).
fn click_manage(sh: &mut Shell) {
    sh.harness
        .query_all_by_role_and_label(Role::Button, "Manage Watchlist")
        .find(in_dialog)
        .expect("the Options Manage Watchlist button")
        .click();
    sh.settle();
}

/// Whether `node` lies inside a modal.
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

fn watchlist_open(sh: &mut Shell) -> bool {
    sh.state()
        .options_dlg
        .as_ref()
        .is_some_and(|d| d.watchlist_dlg_open())
}

fn deliver(sh: &mut Shell) {
    sh.events
        .send(ServiceEvent::Stations(watchlist_stations()))
        .expect("the shell holds the receiver");
    sh.settle();
}

fn draft_calls(sh: &mut Shell) -> Vec<String> {
    let d = &sh.state().options_dlg.as_ref().expect("Options open").draft;
    d.watchlist.0.iter().map(|i| i.call.clone()).collect()
}

#[test]
fn watchlist_from_options_is_nested() {
    let mut sh = manage();
    {
        let calls = sh.calls.borrow().since_mark();
        assert_eq!(calls.network(), 0, "{:?}", calls.local_jobs());
        let loads = calls.named("load_stations");
        assert_eq!(loads.len(), 1, "one station list per open");
        // `Location_RestrictToAreaOfInterest` (default on) limits the list to the draft's area.
        assert!(matches!(loads[0].args, Args::Area(Some(_))));
        let jobs: Vec<&str> = calls.local_jobs().iter().map(|c| c.name).collect();
        assert_eq!(jobs, ["load_stations"]);
    }
    assert_eq!(sh.state().settings.watchlist.0.len(), 1);
    deliver(&mut sh);
    sh.settle();
    cell(&sh.harness, "TE2ST", true).click();
    sh.settle();
    dialog_button(&sh.harness, ">").click();
    sh.settle();
    dialog_button(&sh.harness, "OK").click();
    sh.settle();
    assert!(!watchlist_open(&mut sh), "OK closes the dialog");
    assert!(
        sh.state().options_dlg.is_some(),
        "OK closes only the dialog"
    );
    assert_eq!(draft_calls(&mut sh), ["TE1ST", "TE2ST"]);
    // D-040: the stored settings change only on the outer OK.
    let stored: Vec<String> = sh
        .state()
        .settings
        .watchlist
        .0
        .iter()
        .map(|i| i.call.clone())
        .collect();
    assert_eq!(stored, ["TE1ST"]);
    assert_eq!(sh.calls.borrow().since_mark().network(), 0);

    // Escape closes only the watchlist and drops its edits.
    click_manage(&mut sh);
    assert!(watchlist_open(&mut sh));
    deliver(&mut sh);
    dialog_button(&sh.harness, "<<").click();
    sh.settle();
    tap(&mut sh.harness, Key::Escape);
    sh.settle();
    assert!(!watchlist_open(&mut sh), "Escape closes the dialog");
    assert!(
        sh.state().options_dlg.is_some(),
        "Escape closes only the dialog"
    );
    assert_eq!(
        draft_calls(&mut sh),
        ["TE1ST", "TE2ST"],
        "Escape kept an edit"
    );
    let loads = sh.calls.borrow().since_mark().named("load_stations").len();
    assert_eq!(loads, 2, "one station list per open");
}
