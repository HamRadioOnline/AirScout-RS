//! `LicenseDlg`, `ElevationCopyrightDlg` and `PlaneFeedDisclaimerDlg` on the shared Designer
//! frame (Phase 5 Task 4).

mod gui_ref;

use airscout::ui::dialogs::disclaimer::{self, DisclaimerDlg, DisclaimerResult};
use airscout::ui::dialogs::text_dlgs;
use airscout::ui::forms::dialog::last_frame;
use airscout::ui::options::OptionsTab;
use as_elevation::ElevationModel;
use as_settings::Settings;
use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, Vec2};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use gui_ref::adapters::{
    observe_elevation_copyright_dlg, observe_license_dlg, observe_plane_feed_disclaimer_dlg,
};
use gui_ref::dialog::{dialog_harness, fit_failures, inside, settled, RENDER_SETTINGS};
use gui_ref::fidelity::{assert_designer_rects, assert_runtime_rect, assert_window};

const LARGE: Vec2 = vec2(1366.0, 768.0);
const SMALL: Vec2 = vec2(900.0, 600.0);

/// A text dialog drawn while it is open; how often it reported closed.
#[derive(Default)]
struct Text {
    closed: bool,
    closes: u32,
}

fn license_harness(size: Vec2, ppp: f32) -> Harness<'static, Text> {
    dialog_harness(Text::default(), size, ppp, |ctx, s| {
        if !s.closed && text_dlgs::license(ctx) {
            s.closed = true;
            s.closes += 1;
        }
    })
}

fn copyright_harness(size: Vec2) -> Harness<'static, Text> {
    dialog_harness(Text::default(), size, 1.0, |ctx, s| {
        if !s.closed && text_dlgs::elevation_copyright(ctx, ElevationModel::Globe) {
            s.closed = true;
            s.closes += 1;
        }
    })
}

/// The disclaimer drawn while open, and every answer that closed it.
struct Disc {
    dlg: DisclaimerDlg,
    open: bool,
    answers: Vec<DisclaimerResult>,
}

fn disclaimer_harness(size: Vec2, ppp: f32) -> Harness<'static, Disc> {
    let state = Disc {
        dlg: DisclaimerDlg::new("TE1ST feed", "A synthetic disclaimer for TE1ST."),
        open: true,
        answers: Vec::new(),
    };
    dialog_harness(state, size, ppp, |ctx, s| {
        if s.open {
            let r = s.dlg.show(ctx);
            if r != DisclaimerResult::Open {
                s.open = false;
                s.answers.push(r);
            }
        }
    })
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

/// Click at `pos` (press in one pass, release in the next), then settle.
fn click_at<S>(h: &mut Harness<'static, S>, pos: Pos2) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(pos));
        h.input_mut().events.push(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    steps(h, 4);
}

/// Click the button of role `Button` named `label`, scrolled into view first.
fn click_button<S>(h: &mut Harness<'static, S>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::Button, label).click();
    steps(h, 6);
}

#[test]
fn license_dlg_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let o = observe_license_dlg(size, ppp);
        assert_window("LicenseDlg", &o.trace);
        assert_designer_rects(
            "LicenseDlg",
            &o.trace,
            &["rtb_License", "btn_Options_License_OK"],
        );
        let fails = fit_failures("LicenseDlg", &o.trace, &o.fits, &[]);
        assert!(fails.is_empty(), "{at}: {fails:#?}");
        assert_eq!(o.frame.client.size(), vec2(623.0, 722.0), "{at}");

        let mut h = license_harness(size, ppp);
        settled(&mut h);
        h.get_by_label("LicenseDlg");
        h.get_by_label_contains("GNU GENERAL PUBLIC LICENSE");
    }

    // At 900×600 the client scrolls, and Close can be scrolled into view.
    let mut h = license_harness(SMALL, 1.0);
    settled(&mut h);
    h.get_by_role_and_label(Role::Button, "Close")
        .scroll_to_me();
    settled(&mut h);
    let close = h.get_by_role_and_label(Role::Button, "Close").rect();
    let frame = last_frame(&h.ctx, text_dlgs::LICENSE_ID).expect("LicenseDlg drawn");
    assert!(
        inside(close, frame.scroll_viewport),
        "Close {close:?} outside {:?}",
        frame.scroll_viewport
    );
}

#[test]
fn license_close_and_keys() {
    // Escape and Enter: no CancelButton and no AcceptButton.
    let mut h = license_harness(LARGE, 1.0);
    settled(&mut h);
    tap(&mut h, Key::Escape);
    tap(&mut h, Key::Enter);
    assert_eq!(h.state().closes, 0, "a key closed LicenseDlg");
    h.get_by_label("LicenseDlg");

    // Close.
    click_button(&mut h, "Close");
    assert_eq!(h.state().closes, 1);
    assert!(h.query_by_label("LicenseDlg").is_none());

    // The ×.
    let mut h = license_harness(LARGE, 1.0);
    settled(&mut h);
    click_button(&mut h, "×");
    assert_eq!(h.state().closes, 1);
}

#[test]
fn copyright_dlg_matches_designer() {
    let first = ElevationModel::Globe
        .copyright()
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .expect("a GLOBE copyright line");
    for (size, ppp) in RENDER_SETTINGS {
        let o = observe_elevation_copyright_dlg(size, ppp);
        assert_window("ElevationCopyrightDlg", &o.trace);
        assert_runtime_rect(&o.trace, "rtb_Copyright", &[], o.frame.client);
        assert_eq!(
            o.frame.client.size(),
            vec2(1077.0, 253.0),
            "{size:?} ppp {ppp}"
        );
    }
    let mut h = copyright_harness(LARGE);
    settled(&mut h);
    h.get_by_label("GLOBE Copyright Information");
    h.get_by_label(first);
}

#[test]
fn copyright_closes_on_click_outside() {
    let mut h = copyright_harness(LARGE);
    settled(&mut h);
    tap(&mut h, Key::Escape);
    tap(&mut h, Key::Enter);
    assert_eq!(h.state().closes, 0, "a key closed ElevationCopyrightDlg");
    let outer = last_frame(&h.ctx, text_dlgs::COPYRIGHT_ID)
        .expect("drawn")
        .outer;
    let outside = pos2(5.0, 5.0);
    assert!(!outer.contains(outside));
    click_at(&mut h, outside);
    assert_eq!(h.state().closes, 1);
}

#[test]
fn disclaimer_dlg_matches_designer() {
    let names = [
        "tb_DisclaimerText",
        "btn_DeepLinkDlg_Accept",
        "btn_DeepLinkDlg_Decline",
    ];
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let o = observe_plane_feed_disclaimer_dlg(size, ppp);
        assert_window("PlaneFeedDisclaimerDlg", &o.trace);
        assert_designer_rects("PlaneFeedDisclaimerDlg", &o.trace, &names);
        let fails = fit_failures("PlaneFeedDisclaimerDlg", &o.trace, &o.fits, &[]);
        assert!(fails.is_empty(), "{at}: {fails:#?}");
        assert_eq!(o.frame.client.size(), vec2(482.0, 288.0), "{at}");
    }
    let mut h = disclaimer_harness(LARGE, 1.0);
    settled(&mut h);
    assert_eq!(disclaimer::CAPTION, "Plane Feed Disclaimer");
    h.get_by_label("Plane Feed Disclaimer");
    h.get_by_label("A synthetic disclaimer for TE1ST.");
    // The feed name is not shown, as in the C#.
    assert!(h.query_by_label_contains("TE1ST feed").is_none());
}

#[test]
fn disclaimer_keys() {
    let mut h = disclaimer_harness(LARGE, 1.0);
    settled(&mut h);
    tap(&mut h, Key::Enter);
    assert_eq!(h.state().answers, [DisclaimerResult::Accept]);

    let mut h = disclaimer_harness(LARGE, 1.0);
    settled(&mut h);
    tap(&mut h, Key::Escape);
    assert_eq!(h.state().answers, [DisclaimerResult::Decline]);

    let mut h = disclaimer_harness(LARGE, 1.0);
    settled(&mut h);
    click_button(&mut h, "×");
    assert_eq!(h.state().answers, [DisclaimerResult::Decline]);

    let mut h = disclaimer_harness(LARGE, 1.0);
    settled(&mut h);
    click_at(&mut h, pos2(5.0, 5.0));
    assert!(h.state().answers.is_empty(), "{:?}", h.state().answers);
    assert!(h.state().open);
    h.get_by_label("Plane Feed Disclaimer");
}

#[test]
fn options_license_button_opens_the_dialog() {
    let mut s = gui_ref::shell::shell(Settings::default(), LARGE);
    s.open_options(OptionsTab::Info);
    s.harness
        .get_by_role_and_label(
            Role::Button,
            "Click here to see the complete license information.",
        )
        .click();
    s.settle();
    s.harness.get_by_label("LicenseDlg");
    s.harness
        .get_by_role_and_label(Role::Button, "Close")
        .scroll_to_me();
    s.settle();
    s.harness
        .get_by_role_and_label(Role::Button, "Close")
        .click();
    s.settle();
    assert!(s.harness.query_by_label("LicenseDlg").is_none());
    assert!(s.state().options_dlg.is_some(), "Options stays open");
}
