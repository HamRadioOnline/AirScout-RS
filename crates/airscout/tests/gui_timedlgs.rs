//! `SetTimeDlg` on the shared Designer frame and the shared `TimeField` (Phase 5 Task 6, D-054).

mod gui_ref;

use airscout::ui::dialogs::set_time::{self, SetTime, SetTimeDlg, SetTimeResult};
use airscout::ui::forms::time_field::{self, TimeField};
use as_settings::Settings;
use chrono::{DateTime, TimeZone, Utc};
use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, Rect, Vec2};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use gui_ref::adapters::observe_set_time_dlg;
use gui_ref::dialog::{dialog_harness, fit_failures, settled, RENDER_SETTINGS};
use gui_ref::fidelity::{assert_designer_rects, assert_window};
use gui_ref::shell::{shell, Shell};

const LARGE: Vec2 = vec2(1366.0, 768.0);

/// `cb_Time_Online.Text`.
const ONLINE: &str = "Online mode: use current PC time (Default).";

/// The stored offline time, seconds included.
fn stored() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 29, 12, 34, 56).unwrap()
}

/// A later offline time, set while the dialog is open.
fn newer() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 29, 14, 0, 7).unwrap()
}

/// The OK answer that writes `online` and `offline` where `Some`.
fn ok(online: Option<bool>, offline: Option<DateTime<Utc>>) -> SetTimeResult {
    SetTimeResult::Ok(SetTime { online, offline })
}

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
    dlg: SetTimeDlg,
    closed: bool,
    answers: Vec<SetTimeResult>,
}

fn dlg_harness(online: bool) -> Harness<'static, Dlg> {
    let state = Dlg {
        dlg: SetTimeDlg::new(online, stored()),
        closed: false,
        answers: Vec::new(),
    };
    let mut h = dialog_harness(state, LARGE, 1.0, |ctx, s| {
        if !s.closed {
            let r = s.dlg.show(ctx);
            if r != SetTimeResult::Open {
                s.closed = true;
                s.answers.push(r);
            }
        }
    });
    settled(&mut h);
    h
}

/// The only text field of a harness that draws one (`dtp_SetTimeDlg_Start`).
fn field<'a, S>(h: &'a Harness<'static, S>) -> Node<'a> {
    h.get_by_role(Role::TextInput)
}

/// The text field of the shell that shows `value` (the main window has fields of its own).
fn shell_field<'a>(s: &'a Shell, value: &'a str) -> Node<'a> {
    s.harness
        .get_by(|n| n.role() == Role::TextInput && n.value().as_deref() == Some(value))
}

/// Replace the text of the field that shows `shown` with `text`.
fn retype<S>(h: &mut Harness<'static, S>, shown: &str, text: &str) {
    h.get_by(|n| n.role() == Role::TextInput && n.value().as_deref() == Some(shown))
        .click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_all_by_role(Role::TextInput)
        .find(|n| n.accesskit_node().is_focused())
        .expect("the field has focus")
        .type_text(text);
    h.run();
}

fn offline_shell() -> Shell {
    let mut settings = Settings::default();
    settings.time.online = false;
    settings.time.offline = stored();
    let mut s = shell(settings, LARGE);
    s.settle();
    assert!(
        s.state().open_set_time_dlg(),
        "SetTimeDlg opens while paused"
    );
    s.settle();
    s
}

fn ok_button<'a>(s: &'a Shell) -> Node<'a> {
    s.harness.get_by_role_and_label(Role::Button, "OK")
}

#[test]
fn set_time_dlg_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let o = observe_set_time_dlg(size, ppp);
        assert_window("SetTimeDlg", &o.trace);
        assert_designer_rects(
            "SetTimeDlg",
            &o.trace,
            &[
                "label1",
                "cb_Time_Online",
                "dtp_SetTimeDlg_Start",
                "btn_SetTimeDlg_OK",
                "btn_SetTimeDlg_Cancel",
            ],
        );
        let fails = fit_failures("SetTimeDlg", &o.trace, &o.fits, &[]);
        assert!(fails.is_empty(), "{at}: {fails:#?}");
        for name in ["label1", "cb_Time_Online", "dtp_SetTimeDlg_Start"] {
            assert!(
                o.fits.iter().any(|f| f.name == name),
                "{at}: {name} records its painted text"
            );
        }
        assert_eq!(o.frame.client.size(), vec2(392.0, 174.0), "{at}");
    }
    let h = dlg_harness(false);
    assert_eq!(set_time::CAPTION, "SetTimeDlg");
    h.get_by_label("SetTimeDlg");
}

#[test]
fn set_time_field_disabled_while_online() {
    let mut h = dlg_harness(true);
    assert!(
        field(&h).accesskit_node().is_disabled(),
        "online disables the field"
    );
    h.get_by_role_and_label(Role::CheckBox, ONLINE).click();
    settled(&mut h);
    assert!(!h.state().dlg.online);
    assert!(
        !field(&h).accesskit_node().is_disabled(),
        "offline enables the field"
    );
    h.get_by_role_and_label(Role::CheckBox, ONLINE).click();
    settled(&mut h);
    assert!(field(&h).accesskit_node().is_disabled());
}

#[test]
fn set_time_ok_without_edit_keeps_seconds() {
    let mut s = offline_shell();
    // The C# CustomFormat, without the seconds.
    shell_field(&s, "2026-11-29 12:34");
    ok_button(&s).click();
    s.settle();
    assert!(s.state().set_time_dlg.is_none(), "OK closes the dialog");
    assert!(!s.state().settings.time.online);
    assert_eq!(s.state().settings.time.offline, stored());
}

#[test]
fn set_time_tab_over_keeps_seconds() {
    let mut s = offline_shell();
    shell_field(&s, "2026-11-29 12:34").click();
    s.settle();
    for _ in 0..6 {
        s.harness.key_press(Key::Tab);
        s.settle();
    }
    assert!(s.state().set_time_dlg.is_some(), "Tab closes nothing");
    ok_button(&s).click();
    s.settle();
    assert!(s.state().set_time_dlg.is_none());
    assert_eq!(s.state().settings.time.offline, stored());
}

#[test]
fn set_time_edit_parses_csharp_format() {
    let mut s = offline_shell();
    retype(&mut s.harness, "2026-11-29 12:34", "2026-11-29 13:05");
    s.settle();
    ok_button(&s).click();
    s.settle();
    assert!(s.state().set_time_dlg.is_none());
    assert_eq!(
        s.state().settings.time.offline,
        Utc.with_ymd_and_hms(2026, 11, 29, 13, 5, 0).unwrap()
    );

    let mut s = offline_shell();
    retype(&mut s.harness, "2026-11-29 12:34", "29.11.2026");
    s.settle();
    assert!(
        ok_button(&s).accesskit_node().is_disabled(),
        "an unparsed offline time disables OK"
    );
    ok_button(&s).click();
    s.settle();
    assert!(
        s.state().set_time_dlg.is_some(),
        "a disabled OK closes nothing"
    );
    assert_eq!(s.state().settings.time.offline, stored());
}

#[test]
fn set_time_invalid_text_shows_the_format() {
    let mut h = dlg_harness(false);
    retype(&mut h, "2026-11-29 12:34", "x");
    settled(&mut h);
    h.ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
    field(&h).hover();
    steps(&mut h, 4);
    h.get_by_label("Enter the time as yyyy-MM-dd HH:mm");
}

#[test]
fn set_time_online_ok_ignores_invalid_offline_text() {
    let mut s = offline_shell();
    retype(&mut s.harness, "2026-11-29 12:34", "x");
    s.settle();
    s.harness
        .get_by_role_and_label(Role::CheckBox, ONLINE)
        .click();
    s.settle();
    assert!(
        !ok_button(&s).accesskit_node().is_disabled(),
        "a field disabled by online never blocks OK"
    );
    ok_button(&s).click();
    s.settle();
    assert!(s.state().set_time_dlg.is_none());
    assert!(s.state().settings.time.online);
    assert_eq!(s.state().settings.time.offline, stored());
}

#[test]
fn set_time_keys() {
    let mut h = dlg_harness(false);
    tap(&mut h, Key::Enter);
    assert_eq!(
        h.state().answers,
        [ok(None, None)],
        "untouched writes nothing"
    );

    // Enter in the field accepts what was typed: the text is the value at once, there is no
    // commit step for Enter to skip.
    let mut h = dlg_harness(false);
    retype(&mut h, "2026-11-29 12:34", "2026-11-29 13:05");
    tap(&mut h, Key::Enter);
    assert_eq!(
        h.state().answers,
        [ok(
            None,
            Some(Utc.with_ymd_and_hms(2026, 11, 29, 13, 5, 0).unwrap())
        )]
    );

    // Enter over an unparsed text does nothing, as a disabled OK does.
    let mut h = dlg_harness(false);
    retype(&mut h, "2026-11-29 12:34", "x");
    tap(&mut h, Key::Enter);
    assert!(h.state().answers.is_empty(), "{:?}", h.state().answers);

    // No CancelButton: Escape does nothing.
    let mut h = dlg_harness(false);
    tap(&mut h, Key::Escape);
    assert!(h.state().answers.is_empty(), "{:?}", h.state().answers);
    assert!(!h.state().closed);

    let mut h = dlg_harness(false);
    h.get_by_role_and_label(Role::Button, "×").click();
    steps(&mut h, 6);
    assert_eq!(h.state().answers, [SetTimeResult::Cancel]);

    let mut h = dlg_harness(false);
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    steps(&mut h, 6);
    assert_eq!(h.state().answers, [SetTimeResult::Cancel]);
}

/// Press Enter in one pass and release it in the next; `input` then queues the input of the pass
/// in which the router delivers the Enter, so the controls take it in the same pass.
fn enter_with<S>(h: &mut Harness<'static, S>, input: impl FnOnce(&mut Harness<'static, S>)) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    input(h);
    h.step();
    steps(h, 4);
}

// OK and Enter are decided after both controls took the input of their pass: an edit in the
// pass of a delivered Enter counts.

/// A text that stops parsing in the pass of the Enter: the dialog stays open.
#[test]
fn set_time_enter_after_text_stops_parsing() {
    let mut h = dlg_harness(false);
    retype(&mut h, "2026-11-29 12:34", "2026-11-29 13:05");
    enter_with(&mut h, |h| {
        h.input_mut().events.push(Event::Text("x".into()))
    });
    assert!(h.state().answers.is_empty(), "{:?}", h.state().answers);
    assert_eq!(h.state().dlg.field.value(), None);
}

/// A text that starts parsing in the pass of the Enter: Enter accepts it.
#[test]
fn set_time_enter_after_text_starts_parsing() {
    let mut h = dlg_harness(false);
    retype(&mut h, "2026-11-29 12:34", "2026-11-29 13:05x");
    enter_with(&mut h, |h| {
        h.input_mut().events.push(Event::Key {
            key: Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        })
    });
    assert_eq!(
        h.state().answers,
        [ok(
            None,
            Some(Utc.with_ymd_and_hms(2026, 11, 29, 13, 5, 0).unwrap())
        )]
    );
}

/// Online checked in the pass of the Enter: Enter accepts online. The click goes into that one
/// pass (`Node::click` would queue a pass per event).
#[test]
fn set_time_enter_after_online_toggled() {
    let mut h = dlg_harness(false);
    let at = h
        .get_by_role_and_label(Role::CheckBox, ONLINE)
        .rect()
        .center();
    enter_with(&mut h, |h| {
        let events = &mut h.input_mut().events;
        events.push(Event::PointerMoved(at));
        for pressed in [true, false] {
            events.push(Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
    });
    assert!(h.state().dlg.online, "the click toggled online");
    assert_eq!(h.state().answers, [ok(Some(true), None)]);
}

/// OK writes only what the user edited: a setting that changed while the dialog was open keeps
/// its newer value when its control is untouched (checked on `settings.time`).
#[test]
fn set_time_ok_keeps_newer_untouched_settings() {
    // Nothing edited: both settings keep what was set while the dialog was open.
    let mut s = offline_shell();
    s.state().settings.time.offline = newer();
    s.state().settings.time.online = true;
    ok_button(&s).click();
    s.settle();
    assert!(s.state().set_time_dlg.is_none(), "OK closes the dialog");
    assert!(s.state().settings.time.online, "untouched online stays");
    assert_eq!(
        s.state().settings.time.offline,
        newer(),
        "untouched time stays"
    );

    // Only online toggled: online is written, the time keeps its newer value.
    let mut s = offline_shell();
    s.harness
        .get_by_role_and_label(Role::CheckBox, ONLINE)
        .click();
    s.settle();
    s.state().settings.time.offline = newer();
    ok_button(&s).click();
    s.settle();
    assert!(s.state().settings.time.online);
    assert_eq!(s.state().settings.time.offline, newer());

    // Only the time edited: the time is written, online keeps its newer value.
    let mut s = offline_shell();
    retype(&mut s.harness, "2026-11-29 12:34", "2026-11-29 13:05");
    s.settle();
    s.state().settings.time.online = true;
    ok_button(&s).click();
    s.settle();
    assert!(s.state().settings.time.online, "untouched online stays");
    assert_eq!(
        s.state().settings.time.offline,
        Utc.with_ymd_and_hms(2026, 11, 29, 13, 5, 0).unwrap()
    );

    // An edited time under a checked online box is not written (the field is disabled).
    let mut s = offline_shell();
    retype(&mut s.harness, "2026-11-29 12:34", "2026-11-29 13:05");
    s.settle();
    s.harness
        .get_by_role_and_label(Role::CheckBox, ONLINE)
        .click();
    s.settle();
    s.state().settings.time.offline = newer();
    ok_button(&s).click();
    s.settle();
    assert!(s.state().settings.time.online);
    assert_eq!(s.state().settings.time.offline, newer());
}

/// A plain `TimeField` in a window of its own.
struct Field {
    field: TimeField,
}

fn field_harness(field: TimeField) -> Harness<'static, Field> {
    let mut h = Harness::builder()
        .with_size(vec2(300.0, 100.0))
        .build_ui_state(
            |ui, s: &mut Field| {
                let caption = ui.label("TE1ST date");
                let rect = Rect::from_min_size(pos2(10.0, 40.0), vec2(125.0, 20.0));
                s.field
                    .show(ui, "dtp_TE1ST", rect, true)
                    .labelled_by(caption.id);
            },
            Field { field },
        );
    h.run();
    h
}

#[test]
fn time_field_date_format_is_midnight() {
    let mut h = field_harness(TimeField::new(stored(), time_field::DATE));
    assert_eq!(field(&h).value().as_deref(), Some("2026-11-29"));
    assert!(!h.state().field.edited());
    assert_eq!(
        h.state().field.value(),
        Some(stored()),
        "untouched keeps the time"
    );
    retype(&mut h, "2026-11-29", "2026-11-30");
    assert!(h.state().field.edited());
    assert_eq!(
        h.state().field.value(),
        Some(Utc.with_ymd_and_hms(2026, 11, 30, 0, 0, 0).unwrap())
    );
    retype(&mut h, "2026-11-30", "30.11.2026");
    assert_eq!(h.state().field.value(), None);
}

// ---------------------------------------------------------------------------------------------
// `HistoryFromURLDlg` (Phase 5 Task 8, D-054, D-055, D-056).

use airscout::analysis::AnalysisJob;
use airscout::app::BottomTab;
use airscout::history::HistoryData;
use airscout::history_download::{DownloadRequest, Filter};
use airscout::jobs::JobEvent;
use airscout::ui::dialogs::folder_dlg::FolderDlg;
use airscout::ui::dialogs::history_url::{self, HistoryUrlDlg, HistoryUrlResult};
use as_aircraft::{PlaneCategory, PlaneInfo};
use as_settings::Analysis;
use chrono::NaiveDate;
use gui_ref::adapters::observe_history_from_url_dlg;
use std::path::{Path, PathBuf};

/// The thirteen Designer controls of `HistoryFromURLDlg`.
const HISTORY_CONTROLS: [&str; 13] = [
    "label3",
    "label4",
    "label1",
    "tb_History_URL",
    "label5",
    "tb_History_Directory",
    "tb_History_Select",
    "label2",
    "dtp_History_Date",
    "label6",
    "ud_History_Stepwidth",
    "btn_History_Start",
    "btn_History_Cancel",
];

/// A synthetic URL on localhost.
const URL: &str = "http://localhost/x";

/// The history dialog drawn while open, and every answer it gave.
struct Hist {
    dlg: HistoryUrlDlg,
    closed: bool,
    answers: Vec<HistoryUrlResult>,
}

fn hist_harness(dlg: HistoryUrlDlg) -> Harness<'static, Hist> {
    let state = Hist {
        dlg,
        closed: false,
        answers: Vec::new(),
    };
    let mut h = dialog_harness(state, LARGE, 1.0, |ctx, s| {
        if !s.closed {
            let r = s.dlg.show(ctx);
            if r != HistoryUrlResult::Open {
                s.answers.push(r);
            }
            if r == HistoryUrlResult::Cancel {
                s.closed = true;
            }
        }
    });
    settled(&mut h);
    h
}

fn accepted_analysis() -> Analysis {
    Analysis {
        history_url: URL.into(),
        history_disclaimer_accepted: true,
        ..Default::default()
    }
}

/// A synthetic plane position.
fn plane() -> PlaneInfo {
    PlaneInfo::new(
        Utc.with_ymd_and_hms(2024, 5, 1, 12, 0, 0).unwrap(),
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

/// The shell in HISTORY with a loaded history on the Analysis tab; the calls are marked, then
/// "Load History from URL" opens the dialog through its button.
fn history_shell(settings: Settings) -> Shell {
    let mut s = shell(settings, LARGE);
    s.settle();
    assert!(s.state().set_bottom_tab(BottomTab::Analysis));
    s.state().enter_history().expect("HISTORY");
    s.settle();
    let id = s
        .calls
        .borrow()
        .last_analysis(|j| matches!(j, AnalysisJob::LoadHistory { .. }))
        .expect("HISTORY loads the history");
    let p = plane();
    s.answer(
        id,
        JobEvent::HistoryLoaded(Box::new(HistoryData {
            oldest: Some(p.time),
            youngest: Some(p.time),
            count: 1,
            positions: vec![p],
        })),
    );
    s.calls.borrow_mut().mark();
    s.harness
        .get_by_role_and_label(Role::Button, "Load History from URL")
        .click();
    s.settle();
    assert!(s.state().analysis_ui.url_dlg.is_some(), "the dialog opens");
    s
}

fn history_settings(accepted: bool) -> Settings {
    let mut st = Settings::default();
    st.analysis.history_url = URL.into();
    st.analysis.history_disclaimer_accepted = accepted;
    st
}

/// The download requests since the mark.
fn downloads(s: &Shell) -> Vec<DownloadRequest> {
    s.calls
        .borrow()
        .since_mark()
        .named("run_analysis")
        .iter()
        .filter_map(|c| match c.analysis() {
            Some(AnalysisJob::Download(r)) => Some((**r).clone()),
            _ => None,
        })
        .collect()
}

fn start(s: &Shell) -> Node<'_> {
    s.harness.get_by_role_and_label(Role::Button, "Start")
}

fn disclaimer_shown(s: &Shell) -> bool {
    s.harness
        .query_by_label(history_url::DISCLAIMER_CAPTION)
        .is_some()
}

#[test]
fn history_url_dlg_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let o = observe_history_from_url_dlg(size, ppp);
        assert_window("HistoryFromURLDlg", &o.trace);
        assert_designer_rects("HistoryFromURLDlg", &o.trace, &HISTORY_CONTROLS);
        let fails = fit_failures("HistoryFromURLDlg", &o.trace, &o.fits, &[]);
        assert!(fails.is_empty(), "{at}: {fails:#?}");
        for name in [
            "label3",
            "label4",
            "label1",
            "label5",
            "label2",
            "label6",
            "tb_History_Select",
            "btn_History_Start",
            "btn_History_Cancel",
            "dtp_History_Date",
        ] {
            assert!(
                o.fits.iter().any(|f| f.name == name),
                "{at}: {name} records its painted text"
            );
        }
        assert_eq!(o.frame.client.size(), vec2(577.0, 280.0), "{at}");
    }
    let h = hist_harness(HistoryUrlDlg::new(&accepted_analysis()));
    assert_eq!(history_url::CAPTION, "Get Planes History From URL");
    h.get_by_label("Get Planes History From URL");
}

#[test]
fn history_step_range_is_designer() {
    let mut h = hist_harness(HistoryUrlDlg::new(&accepted_analysis()));
    h.get_by_role(Role::SpinButton).click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_by_role(Role::SpinButton).type_text("61");
    h.run();
    h.key_press(Key::Tab);
    settled(&mut h);
    assert_eq!(h.state().dlg.step_min, 60, "ud_History_Stepwidth.Maximum");
    assert!(h.state().dlg.edits.step);
}

#[test]
fn history_untouched_start_keeps_the_settings() {
    let mut st = history_settings(true);
    st.analysis.history_step_min = 120;
    st.analysis.history_url = " http://localhost/x ".into();
    st.analysis.history_directory = " /d ".into();
    let mut s = history_shell(st);
    let stored = s.state().settings.analysis.clone();
    // Tab over the step field: no edit.
    s.harness.get_by_role(Role::SpinButton).click();
    s.settle();
    s.harness.key_press(Key::Tab);
    s.settle();
    assert_eq!(
        s.state().analysis_ui.url_dlg.as_ref().unwrap().edits,
        Default::default(),
        "Tab is no edit"
    );
    start(&s).click();
    s.settle();
    assert!(s.state().analysis_ui.url_dlg.is_none(), "Start closes");
    assert!(
        s.state().settings.analysis == stored,
        "untouched means unwritten"
    );
    let r = downloads(&s);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].step_min, 120);
    assert_eq!(r[0].url_base, URL);
    assert_eq!(r[0].dir, PathBuf::from("/d"));

    let mut st = history_settings(true);
    st.analysis.history_step_min = 0;
    let mut s = history_shell(st);
    start(&s).click();
    s.settle();
    let r = downloads(&s);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].step_min, 1, "the request uses at least one minute");
    assert_eq!(s.state().settings.analysis.history_step_min, 0);
}

/// Every directory below `root`, sorted.
fn tree(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            out.push(e.path());
            if e.path().is_dir() {
                todo.push(e.path());
            }
        }
    }
    out.sort();
    out
}

/// Double-click the centre of `node` in one pass.
fn double_click<S>(h: &mut Harness<'static, S>, at: egui::Pos2) {
    let events = &mut h.input_mut().events;
    events.push(Event::PointerMoved(at));
    for pressed in [true, false, true, false] {
        events.push(Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    h.step();
}

#[test]
fn history_directory_is_read_only_and_select_picks_a_folder() {
    let data = tempfile::tempdir().unwrap();
    let history = data.path().join("Tmp").join("History");
    std::fs::create_dir_all(history.join("a")).unwrap();
    std::fs::create_dir_all(history.join("b")).unwrap();
    let before = tree(data.path());
    assert_eq!(FolderDlg::new(&history).entries, ["a", "b"]);

    let dlg = HistoryUrlDlg::new(&accepted_analysis()).with_data_dir(Some(data.path().into()));
    let mut h = hist_harness(dlg);
    // The directory box (empty: `<data>/Tmp/History`) takes no typing.
    h.get_by(|n| n.role() == Role::TextInput && n.value().as_deref() == Some(""))
        .click();
    h.run();
    h.get_by(|n| n.role() == Role::TextInput && n.value().as_deref() == Some(""))
        .type_text("TE1ST");
    settled(&mut h);
    assert_eq!(h.state().dlg.dir, "");
    assert!(!h.state().dlg.edits.dir);

    h.get_by_role_and_label(Role::Button, "Select").click();
    settled(&mut h);
    h.get_by_label("Select Folder");
    let rows: Vec<String> = h
        .get_all_by_role(Role::Button)
        .filter_map(|n| n.accesskit_node().label())
        .filter(|l| ["..", "a", "b"].contains(&l.as_str()))
        .collect();
    assert_eq!(rows, ["..", "a", "b"]);
    let b = h.get_by_role_and_label(Role::Button, "b").rect().center();
    double_click(&mut h, b);
    settled(&mut h);
    assert!(
        h.query_by_role_and_label(Role::Button, "a").is_none(),
        "b is entered"
    );
    h.get_all_by_role_and_label(Role::Button, "Select")
        .last()
        .expect("the chooser's Select")
        .click();
    settled(&mut h);
    assert!(h.query_by_label("Select Folder").is_none(), "Select closes");
    assert_eq!(
        PathBuf::from(&h.state().dlg.dir),
        history.join("b"),
        "Select sets the directory"
    );
    assert!(h.state().dlg.edits.dir);
    assert_eq!(tree(data.path()), before, "the chooser creates nothing");
}

#[test]
fn history_unaccepted_open_shows_no_disclaimer_and_starts_nothing() {
    let mut s = history_shell(history_settings(false));
    assert!(!disclaimer_shown(&s), "opening shows no disclaimer");
    retype(&mut s.harness, URL, "http://localhost/y");
    s.settle();
    assert!(!disclaimer_shown(&s));
    let since = s.calls.borrow().since_mark();
    assert_eq!(since.named("run_analysis").len(), 0);
    assert_eq!(since.network(), 0);
}

#[test]
fn history_start_asks_then_starts_once() {
    let mut s = history_shell(history_settings(false));
    start(&s).click();
    s.settle();
    assert!(disclaimer_shown(&s), "Start asks first");
    assert!(downloads(&s).is_empty());

    s.harness
        .get_by_role_and_label(Role::Button, "Decline")
        .click();
    s.settle();
    assert!(!disclaimer_shown(&s));
    assert!(downloads(&s).is_empty(), "Decline starts nothing");
    assert!(!s.state().settings.analysis.history_disclaimer_accepted);
    let dlg = s.state().analysis_ui.url_dlg.as_ref().expect("still open");
    assert!(!dlg.accepted);

    start(&s).click();
    s.settle();
    assert!(disclaimer_shown(&s), "Start asks again");
    s.harness
        .get_by_role_and_label(Role::Button, "Accept")
        .click();
    s.settle();
    assert_eq!(downloads(&s).len(), 1, "Accept completes that Start");
    steps(&mut s.harness, 10);
    assert_eq!(downloads(&s).len(), 1, "once");
    assert!(s.state().settings.analysis.history_disclaimer_accepted);
    assert!(s.state().analysis_ui.url_dlg.is_none());
}

#[test]
fn history_enter_on_start_does_not_accept_the_disclaimer() {
    let mut s = history_shell(history_settings(false));
    for pressed in [true, false] {
        s.harness.input_mut().events.push(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        s.harness.step();
    }
    let mut seen = 0;
    for _ in 0..6 {
        s.harness.step();
        if disclaimer_shown(&s) {
            seen += 1;
            let dlg = s.state().analysis_ui.url_dlg.as_ref().unwrap();
            assert!(!dlg.accepted, "the Enter of Start does not accept");
        }
    }
    assert!(seen >= 2, "Enter on Start opens the disclaimer");
    assert!(downloads(&s).is_empty());
    tap(&mut s.harness, Key::Enter);
    s.settle();
    assert_eq!(downloads(&s).len(), 1, "a later Enter accepts and starts");
    assert!(s.state().settings.analysis.history_disclaimer_accepted);
}

#[test]
fn history_request_uses_the_app_filter_and_date() {
    let mut st = history_settings(true);
    st.analysis.history_date = NaiveDate::from_ymd_opt(2017, 7, 1).unwrap();
    st.planes_min_alt_m = 1234;
    st.planes_max_alt_m = 9876;
    st.area.min_lat = 40.0;
    st.area.max_lat = 55.0;
    let mut s = history_shell(st);
    start(&s).click();
    s.settle();
    let r = downloads(&s);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].date, NaiveDate::from_ymd_opt(2017, 7, 1).unwrap());
    let want = Filter::from_settings(&s.state().settings);
    assert_ne!(want, Filter::from_settings(&Settings::default()));
    assert_eq!(r[0].filter, want);

    let mut s = history_shell(history_settings(true));
    s.state().data_dir = None;
    start(&s).click();
    s.settle();
    let trace = airscout::ui::forms::trace::take(&s.harness.ctx);
    assert!(
        trace
            .iter()
            .any(|e| e.name == "lbl_History_Error" && e.text == "No data directory"),
        "the dialog shows the error"
    );
    assert!(downloads(&s).is_empty());
    assert!(s.state().analysis_ui.url_dlg.is_some());
}

#[test]
fn history_error_label_is_trailing() {
    let mut dlg = HistoryUrlDlg::new(&accepted_analysis());
    dlg.error = Some("No data directory".into());
    let mut h = dialog_harness(dlg, LARGE, 1.0, |ctx, d| {
        d.show(ctx);
    });
    let (trace, fits) = settled(&mut h);
    assert_window("HistoryFromURLDlg", &trace);
    let fails = fit_failures("HistoryFromURLDlg", &trace, &fits, &[]);
    assert!(fails.is_empty(), "{fails:#?}");
}

/// *(preservation)* An accepted Start click starts one download and asks nothing.
#[test]
fn history_accepted_start_click_runs_once() {
    let mut s = history_shell(history_settings(true));
    start(&s).click();
    s.settle();
    steps(&mut s.harness, 10);
    assert_eq!(downloads(&s).len(), 1);
    assert!(!disclaimer_shown(&s));
}

#[test]
fn history_accepted_enter_runs_once() {
    let mut s = history_shell(history_settings(true));
    tap(&mut s.harness, Key::Enter);
    s.settle();
    steps(&mut s.harness, 10);
    assert_eq!(downloads(&s).len(), 1, "Enter is Start");
    assert!(!disclaimer_shown(&s));
}

#[test]
fn history_invalid_date_starts_nothing() {
    let mut s = history_shell(history_settings(true));
    let shown = s
        .state()
        .settings
        .analysis
        .history_date
        .format("%Y-%m-%d")
        .to_string();
    retype(&mut s.harness, &shown, "2017-13-45");
    s.settle();
    assert!(s
        .state()
        .analysis_ui
        .url_dlg
        .as_ref()
        .unwrap()
        .date
        .value()
        .is_none());
    tap(&mut s.harness, Key::Enter);
    s.settle();
    start(&s).click();
    s.settle();
    steps(&mut s.harness, 4);
    assert!(downloads(&s).is_empty(), "no download without a date");
    assert!(!disclaimer_shown(&s));
    assert!(s.state().analysis_ui.url_dlg.is_some(), "the dialog stays");
}

#[test]
fn history_edited_url_is_stored_as_typed() {
    let mut s = history_shell(history_settings(true));
    retype(&mut s.harness, URL, " http://localhost/y ");
    s.settle();
    start(&s).click();
    s.settle();
    let r = downloads(&s);
    assert_eq!(r.len(), 1);
    assert_eq!(
        r[0].url_base, "http://localhost/y",
        "the request is trimmed"
    );
    assert_eq!(
        s.state().settings.analysis.history_url,
        " http://localhost/y ",
        "the edited URL is stored as typed"
    );
}

/// A folder whose name ends in a space is picked, sent and stored exactly.
#[cfg(unix)]
#[test]
fn history_select_keeps_a_trailing_space_folder() {
    let data = tempfile::tempdir().unwrap();
    let history = data.path().join("Tmp").join("History");
    std::fs::create_dir_all(history.join("b ")).unwrap();
    std::fs::create_dir_all(history.join("b")).unwrap();
    let dlg = HistoryUrlDlg::new(&accepted_analysis()).with_data_dir(Some(data.path().into()));
    let mut h = hist_harness(dlg);
    h.get_by_role_and_label(Role::Button, "Select").click();
    settled(&mut h);
    let at = h.get_by_role_and_label(Role::Button, "b ").rect().center();
    double_click(&mut h, at);
    settled(&mut h);
    h.get_all_by_role_and_label(Role::Button, "Select")
        .last()
        .expect("the chooser's Select")
        .click();
    settled(&mut h);
    assert!(h.query_by_label("Select Folder").is_none(), "Select closes");
    let want = history.join("b ");
    let req = h
        .state()
        .dlg
        .request(data.path(), &Settings::default())
        .unwrap();
    assert_eq!(req.dir, want, "the request uses the picked folder");
    let mut a = accepted_analysis();
    h.state().dlg.store(&mut a);
    assert_eq!(
        a.history_directory,
        want.to_str().unwrap(),
        "stored exactly"
    );
    let again = HistoryUrlDlg::new(&a)
        .request(data.path(), &Settings::default())
        .unwrap();
    assert_eq!(again.dir, want, "the stored folder is sent as stored");
}

/// A picked path the string setting cannot hold is refused, not changed.
#[cfg(unix)]
#[test]
fn history_select_refuses_a_path_the_setting_cannot_hold() {
    use std::os::unix::ffi::OsStrExt;
    let mut dlg = HistoryUrlDlg::new(&accepted_analysis());
    let bad = PathBuf::from(std::ffi::OsStr::from_bytes(b"/tmp/te1st-\xff/b"));
    let e = dlg.pick_folder(bad).expect_err("not representable");
    assert!(e.contains("cannot be stored"), "{e}");
    assert_eq!(dlg.dir, "");
    assert!(!dlg.edits.dir);
    let mut a = accepted_analysis();
    a.history_directory = "/keep".into();
    dlg.store(&mut a);
    assert_eq!(a.history_directory, "/keep");
}

#[test]
fn folder_dlg_resolves_relative_start_paths() {
    let cwd = std::env::current_dir().unwrap();
    assert!(cwd.join("tests").is_dir(), "the crate directory");
    let missing = FolderDlg::new(Path::new("missing-te1st/child"));
    assert_eq!(missing.current, cwd, "the nearest existing ancestor");
    assert!(missing.entries.contains(&"tests".to_string()));
    let mut d = FolderDlg::new(Path::new("tests"));
    assert_eq!(d.current, cwd.join("tests"));
    d.up();
    assert_eq!(d.current, cwd, "Up from a one-component relative folder");
}
