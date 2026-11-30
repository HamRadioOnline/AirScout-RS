//! `MapProviderDlg` and the map provider list of Options > Map (Phase 5 Task 5, D-053).

mod gui_ref;

use airscout::tiles::{self, THUNDERFOREST_NAME};
use airscout::ui::dialogs::map_provider::{self, MapProviderResult};
use airscout::ui::forms::geometry::designer_rect;
use airscout::ui::options::{OptionsDlg, OptionsTab};
use as_settings::{Secret, Settings};
use eframe::egui::{self, pos2, vec2, ComboBox, Event, Key, Modifiers, Vec2};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use gui_ref::adapters::observe_map_provider_dlg;
use gui_ref::dialog::{dialog_harness, fit_failures, settled, RENDER_SETTINGS};
use gui_ref::fidelity::{assert_designer_rects, assert_runtime_rect, assert_window};

const LARGE: Vec2 = vec2(1366.0, 768.0);

/// The start of `label61`, which names `cb_Options_Map_Provider`.
const LABEL61: &str = "You can select different map provider";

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
#[derive(Default)]
struct Dlg {
    closed: bool,
    answers: Vec<MapProviderResult>,
}

fn terms_harness() -> Harness<'static, Dlg> {
    dialog_harness(Dlg::default(), LARGE, 1.0, |ctx, s| {
        if !s.closed {
            let r = map_provider::show(ctx);
            if r != MapProviderResult::Open {
                s.closed = true;
                s.answers.push(r);
            }
        }
    })
}

#[test]
fn map_provider_dlg_matches_designer() {
    let reference = gui_ref::load("MapProviderDlg");
    let text = reference
        .controls
        .iter()
        .find(|c| c.name == "richTextBox1")
        .and_then(|c| c.text.clone())
        .expect("richTextBox1 has a text");
    assert_eq!(map_provider::TERMS, text.replace("\r\n", "\n"));
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let o = observe_map_provider_dlg(size, ppp);
        assert_window("MapProviderDlg", &o.trace);
        assert_designer_rects(
            "MapProviderDlg",
            &o.trace,
            &[
                "richTextBox1",
                "btn_MapProviderDlg_Accept",
                "btn_MapProviderDlg_Decline",
            ],
        );
        assert_runtime_rect(
            &o.trace,
            "lbl_MapProviderDlg_Port",
            &[],
            designer_rect(o.frame.client, [12, 287], [454, 24]),
        );
        let fails = fit_failures("MapProviderDlg", &o.trace, &o.fits, &[]);
        assert!(fails.is_empty(), "{at}: {fails:#?}");
        assert!(
            o.fits.iter().any(|f| f.name == "lbl_MapProviderDlg_Port"),
            "{at}: the note records its painted text"
        );
        assert_eq!(o.frame.client.size(), vec2(478.0, 317.0), "{at}");
    }
    let mut h = terms_harness();
    settled(&mut h);
    assert_eq!(map_provider::CAPTION, "Map Provider - Term of Use");
    h.get_by_label("Map Provider - Term of Use");
    h.get_by_label_contains("DOING THAT AT YOUR OWN RISK.");
    h.get_by_label(map_provider::PORT_NOTE);
    // The greatmaps URL is plain text, not a link.
    assert!(h.query_by_role(Role::Link).is_none());
}

#[test]
fn map_provider_keys() {
    let mut h = terms_harness();
    settled(&mut h);
    tap(&mut h, Key::Enter);
    assert_eq!(h.state().answers, [MapProviderResult::Accept]);

    let mut h = terms_harness();
    settled(&mut h);
    tap(&mut h, Key::Escape);
    assert_eq!(h.state().answers, [MapProviderResult::Decline]);

    let mut h = terms_harness();
    settled(&mut h);
    h.get_by_role_and_label(Role::Button, "×").click();
    steps(&mut h, 6);
    assert_eq!(h.state().answers, [MapProviderResult::Decline]);

    // A click outside does nothing.
    let mut h = terms_harness();
    settled(&mut h);
    for pressed in [true, false] {
        let pos = pos2(5.0, 5.0);
        h.input_mut().events.push(Event::PointerMoved(pos));
        h.input_mut().events.push(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    steps(&mut h, 4);
    assert!(h.state().answers.is_empty(), "{:?}", h.state().answers);
}

fn with_key(provider: &str, accepted: bool) -> Settings {
    let mut s = Settings::default();
    s.gui.thunderforest_api_key = Secret::from("test-key");
    s.gui.map_provider = provider.into();
    s.gui.map_provider_accepted = accepted;
    s
}

#[test]
fn provider_list_is_short_until_accepted() {
    let key = Secret::from("test-key");
    let all: Vec<String> = tiles::providers(&key)
        .iter()
        .map(|p| p.name.to_string())
        .collect();
    assert_eq!(all.len(), 3, "{all:?}");

    let dlg = OptionsDlg::new(&with_key("OpenStreetMap", false));
    assert_eq!(dlg.map_provider_choices(), ["OpenStreetMap"]);
    let dlg = OptionsDlg::new(&with_key("OpenStreetMap", true));
    assert_eq!(dlg.map_provider_choices(), all);

    // A stored provider outside the short list stays listed and selected.
    let dlg = OptionsDlg::new(&with_key("OpenTopoMap", false));
    assert_eq!(dlg.map_provider_choices(), ["OpenStreetMap", "OpenTopoMap"]);
    // One the port does not know is listed after the full list.
    let dlg = OptionsDlg::new(&with_key("TE1ST maps", true));
    let mut want = all.clone();
    want.push("TE1ST maps".into());
    assert_eq!(dlg.map_provider_choices(), want);
    // An empty stored name adds nothing.
    let dlg = OptionsDlg::new(&with_key("", false));
    assert_eq!(dlg.map_provider_choices(), ["OpenStreetMap"]);
}

fn options_harness(settings: &Settings) -> Harness<'static, OptionsDlg> {
    let mut dlg = OptionsDlg::new(settings);
    dlg.tab = OptionsTab::Map;
    let mut h = dialog_harness(dlg, LARGE, 1.0, |ctx, dlg| {
        let _ = dlg.show(ctx);
    });
    settled(&mut h);
    h
}

/// `cb_Options_Map_Provider`, named by `label61`.
fn provider_combo<'a, S>(h: &'a Harness<'static, S>) -> Node<'a> {
    h.get_by(|n| n.role() == Role::ComboBox && n.label().is_some_and(|l| l.starts_with(LABEL61)))
}

fn click_combo(h: &mut Harness<'static, OptionsDlg>) {
    provider_combo(h).click();
    settled(h);
}

fn popup_open(h: &Harness<'static, OptionsDlg>) -> bool {
    ComboBox::is_open(&h.ctx, h.state().map_provider_combo_id())
}

#[test]
fn every_dropdown_shows_the_terms_until_accepted() {
    // Decline: the short list drops down, and a pick in it works.
    let mut h = options_harness(&with_key("OpenTopoMap", false));
    click_combo(&mut h);
    assert!(
        h.state().map_provider_dlg_open(),
        "the click opens the terms"
    );
    assert!(!popup_open(&h), "the click opens no list");
    h.get_by_label("Map Provider - Term of Use");
    h.get_by_role_and_label(Role::Button, "Decline").click();
    settled(&mut h);
    assert!(!h.state().map_provider_dlg_open());
    assert!(popup_open(&h), "Decline drops the short list down");
    assert!(!h.state().draft.gui.map_provider_accepted);
    assert!(h.query_by_label("OCM Landscape").is_none());
    h.get_by_label("OpenStreetMap").click();
    settled(&mut h);
    assert_eq!(h.state().draft.gui.map_provider, "OpenStreetMap");
    assert!(!popup_open(&h));
    // The next opening click shows the terms again.
    click_combo(&mut h);
    assert!(h.state().map_provider_dlg_open());
    assert!(!popup_open(&h));

    // Accept: the full list drops down; later clicks open it directly.
    let mut h = options_harness(&with_key("OpenStreetMap", false));
    click_combo(&mut h);
    assert!(h.state().map_provider_dlg_open());
    h.get_by_role_and_label(Role::Button, "Accept").click();
    settled(&mut h);
    assert!(!h.state().map_provider_dlg_open());
    assert!(h.state().draft.gui.map_provider_accepted);
    assert!(popup_open(&h), "Accept drops the full list down");
    h.get_by_label("OCM Landscape");
    h.get_by_label("OpenTopoMap");
    click_combo(&mut h);
    assert!(!popup_open(&h), "the click closes the list");
    click_combo(&mut h);
    assert!(popup_open(&h), "the click opens the list");
    assert!(!h.state().map_provider_dlg_open());
}

/// Open Options on the Map tab of a shell whose settings are saved to a file, run 5 passes and
/// press OK; the saved settings.
fn map_tab_round_trip(
    settings: Settings,
    between: impl FnOnce(&mut gui_ref::shell::Shell),
) -> (Settings, Settings) {
    let mut s = gui_ref::shell::shell(settings, LARGE);
    let path = s.data_dir.path().join("settings.toml");
    s.state().settings.save(&path).expect("save the settings");
    let before = Settings::load_or_default(&path).expect("load the settings");
    s.state().settings_path = Some(path.clone());
    s.open_options(OptionsTab::Map);
    steps(&mut s.harness, 5);
    between(&mut s);
    s.harness.get_by_role_and_label(Role::Button, "OK").click();
    s.settle();
    assert!(s.state().options_dlg.is_none(), "OK closes Options");
    (
        before,
        Settings::load_or_default(&path).expect("load the saved settings"),
    )
}

fn combo_value(s: &gui_ref::shell::Shell) -> Option<String> {
    provider_combo(&s.harness).value()
}

#[test]
fn unknown_stored_provider_survives_the_map_tab() {
    let mut settings = Settings::default();
    settings.gui.map_provider = THUNDERFOREST_NAME.into();
    let (before, after) = map_tab_round_trip(settings, |s| {
        assert_eq!(combo_value(s).as_deref(), Some(THUNDERFOREST_NAME));
    });
    assert_eq!(after.gui.map_provider, THUNDERFOREST_NAME);
    assert_eq!(after, before);
}

#[test]
fn restricted_known_provider_survives_the_map_tab() {
    let mut settings = Settings::default();
    settings.gui.map_provider = "OpenTopoMap".into();
    let (before, after) = map_tab_round_trip(settings, |s| {
        assert_eq!(combo_value(s).as_deref(), Some("OpenTopoMap"));
    });
    assert_eq!(after.gui.map_provider, "OpenTopoMap");
    assert_eq!(after, before);
}

#[test]
fn accept_stores_only_the_flag() {
    let (before, after) = map_tab_round_trip(Settings::default(), |s| {
        provider_combo(&s.harness).click();
        s.settle();
        s.harness
            .get_by_role_and_label(Role::Button, "Accept")
            .click();
        s.settle();
        // Close the list that Accept dropped down.
        provider_combo(&s.harness).click();
        s.settle();
    });
    assert!(after.gui.map_provider_accepted);
    let mut want = before;
    want.gui.map_provider_accepted = true;
    assert_eq!(after, want);
}

#[test]
fn old_settings_load_with_flag_false() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("settings.toml");
    std::fs::write(&path, "[gui]\nmap_provider = \"OpenTopoMap\"\n").expect("write");
    let s = Settings::load_or_default(&path).expect("load");
    assert_eq!(s.gui.map_provider, "OpenTopoMap");
    assert!(!s.gui.map_provider_accepted);

    // A full file of an older version, without the key.
    let mut accepted = Settings::default();
    accepted.gui.map_provider_accepted = true;
    accepted.save(&path).expect("save");
    let text = std::fs::read_to_string(&path).expect("read");
    assert!(text.contains("map_provider_accepted = true"), "{text}");
    let old: String = text
        .lines()
        .filter(|l| !l.starts_with("map_provider_accepted"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&path, old).expect("write");
    let s = Settings::load_or_default(&path).expect("load");
    assert!(!s.gui.map_provider_accepted);
    assert!(format!("{:?}", s.gui).contains("map_provider_accepted: false"));
}

#[test]
fn keyboard_dropdown_shows_the_terms_until_accepted() {
    // Space on the focused list opens egui's popup; the guard closes it and shows the terms.
    let mut h = options_harness(&with_key("OpenStreetMap", false));
    provider_combo(&h).focus();
    settled(&mut h);
    h.key_press(Key::Space);
    settled(&mut h);
    assert!(h.state().map_provider_dlg_open(), "Space opens the terms");
    assert!(!popup_open(&h), "Space opens no list");
    h.get_by_role_and_label(Role::Button, "Decline").click();
    settled(&mut h);
    assert!(popup_open(&h), "Decline drops the short list down");
    assert_eq!(h.state().draft.gui.map_provider, "OpenStreetMap");
}

/// No provider list in the last two passes: egui showed no popup area (it lays a popup out
/// unseen in its opening pass, so the area's response is the trace of that pass), and the
/// tree has no list box and no "OpenStreetMap" entry.
fn assert_no_list(h: &Harness<'static, OptionsDlg>, at: &str) {
    let popup = h.state().map_provider_combo_id().with("popup");
    assert!(
        h.ctx.read_response(popup).is_none(),
        "{at}: the provider popup is shown"
    );
    assert!(
        h.query_by_role(Role::ListBox).is_none(),
        "{at}: a list box is drawn"
    );
    assert!(
        h.query_by_label("OpenStreetMap").is_none(),
        "{at}: a provider entry is drawn"
    );
}

/// Run `n` single passes, each checked by `assert_no_list`.
fn passes_without_list(h: &mut Harness<'static, OptionsDlg>, n: usize, what: &str) {
    for pass in 0..n {
        h.step();
        assert_no_list(h, &format!("{what}, pass {pass}"));
    }
}

/// An Options harness on the Map tab whose provider popup was shown once: a click, Decline, and
/// a pick in the short list, so an opening pass meets a popup egui already knows.
fn primed_options_harness() -> Harness<'static, OptionsDlg> {
    let mut h = options_harness(&with_key("OpenStreetMap", false));
    click_combo(&mut h);
    h.get_by_role_and_label(Role::Button, "Decline").click();
    settled(&mut h);
    assert!(popup_open(&h), "Decline drops the short list down");
    h.get_by_label("OpenStreetMap").click();
    settled(&mut h);
    assert!(!popup_open(&h));
    assert!(!h.state().map_provider_dlg_open());
    assert_no_list(&h, "primed");
    h
}

#[test]
fn opening_pass_draws_no_provider_list() {
    // Space on the focused combo: the opening pass draws no list.
    let mut h = primed_options_harness();
    provider_combo(&h).focus();
    settled(&mut h);
    assert_no_list(&h, "before Space");
    h.key_down(Key::Space);
    h.step();
    assert_no_list(&h, "Space down");
    h.key_up(Key::Space);
    h.step();
    assert_no_list(&h, "Space up");
    passes_without_list(&mut h, 4, "after Space");
    assert!(h.state().map_provider_dlg_open(), "Space opens the terms");

    // An accessibility click: the same.
    let mut h = primed_options_harness();
    provider_combo(&h).click_accesskit();
    h.step();
    assert_no_list(&h, "accesskit click");
    passes_without_list(&mut h, 4, "after the accesskit click");
    assert!(
        h.state().map_provider_dlg_open(),
        "the action opens the terms"
    );

    // A pointer click.
    let mut h = primed_options_harness();
    let at = provider_combo(&h).rect().center();
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(at));
        h.input_mut().events.push(Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
        assert_no_list(&h, &format!("pointer pressed {pressed}"));
    }
    passes_without_list(&mut h, 4, "after the pointer click");
    assert!(
        h.state().map_provider_dlg_open(),
        "the click opens the terms"
    );
}

#[test]
fn terms_gate_is_one_focusable_control() {
    let mut h = options_harness(&with_key("OpenStreetMap", false));
    let combo = h.state().map_provider_combo_id();
    provider_combo(&h).focus();
    settled(&mut h);
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(combo));
    // One Tab leaves the combo for the next labelled control.
    h.key_press(Key::Tab);
    settled(&mut h);
    let focused = h.ctx.memory(|m| m.focused());
    assert!(focused.is_some() && focused != Some(combo), "{focused:?}");
    let node = h.get_by(|n| n.is_focused()).accesskit_node();
    assert!(
        node.label().is_some_and(|l| !l.is_empty()),
        "the next Tab stop has a name: {:?}",
        node.role()
    );
    assert_ne!(node.role(), Role::ComboBox);
    // One Shift+Tab is back on the combo.
    h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    settled(&mut h);
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(combo));

    // The pointer over the combo hovers the combo itself.
    let at = provider_combo(&h).rect().center();
    h.input_mut().events.push(Event::PointerMoved(at));
    settled(&mut h);
    assert!(
        h.ctx.read_response(combo).is_some_and(|r| r.hovered()),
        "the combo shows its hover"
    );
    assert!(
        h.ctx.read_response(combo.with("terms")).is_none(),
        "no shield"
    );

    // The gate has the rect of egui's combo, which the accepted list draws.
    let gate = h.ctx.read_response(combo).expect("the gate").rect;
    let open = options_harness(&with_key("OpenStreetMap", true));
    let id = open.state().map_provider_combo_id();
    assert_eq!(id, combo);
    assert_eq!(open.ctx.read_response(id).expect("the combo").rect, gate);
}
