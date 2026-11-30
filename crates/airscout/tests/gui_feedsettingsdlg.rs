//! `PlaneFeedSettingsDlg` at its Designer layout with the info and version groups, and the
//! dirty rule of its OK (Phase 5 Task 15, D-060).

mod gui_ref;

use airscout::ui::dialogs::feed_settings::{self, FeedSettingsDlg, FeedSettingsResult};
use airscout::ui::forms::geometry::designer_rect;
use airscout::ui::options::OptionsTab;
use as_settings::Settings;
use eframe::egui::{self, vec2, Event, Key, Modifiers, Vec2};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use gui_ref::adapters::observe_plane_feed_settings_dlg;
use gui_ref::dialog::{dialog_harness, fit_failures, settled, RENDER_SETTINGS};
use gui_ref::fidelity::{assert_designer_rects, assert_runtime_rect, assert_window};
use gui_ref::shell::Shell;

const LARGE: Vec2 = vec2(1366.0, 768.0);

/// A synthetic credential that must never show in `Debug` output.
const SECRET: &str = "TE1ST-s3cr3t";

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

#[test]
fn feed_settings_dlg_matches_designer() {
    for (size, ppp) in RENDER_SETTINGS {
        let at = format!("{size:?} ppp {ppp}");
        let o = observe_plane_feed_settings_dlg(size, ppp);
        assert_window("PlaneFeedSettingsDlg", &o.trace);
        assert_designer_rects(
            "PlaneFeedSettingsDlg",
            &o.trace,
            &[
                "gb_Properties",
                "pg_Main",
                "gb_Info",
                "lbl_Info",
                "gb_Version",
                "lbl_Version",
            ],
        );
        let c = o.frame.client;
        for (name, location, size) in [
            ("cb_FeedSettings_ShowSecrets", [12, 449], [140, 19]),
            ("lbl_FeedSettings_Note", [160, 449], [360, 19]),
            ("btn_FeedSettings_OK", [535, 447], [75, 23]),
            ("btn_FeedSettings_Default", [616, 447], [75, 23]),
            ("btn_FeedSettings_Cancel", [697, 447], [75, 23]),
        ] {
            assert_runtime_rect(&o.trace, name, &[], designer_rect(c, location, size));
        }
        let fails = fit_failures("PlaneFeedSettingsDlg", &o.trace, &o.fits, &[]);
        assert!(fails.is_empty(), "{at}: {fails:#?}");
        for name in [
            "lbl_Info",
            "lbl_Version",
            "lbl_FeedSettings_Note",
            "cb_FeedSettings_ShowSecrets",
        ] {
            assert!(
                o.fits.iter().any(|f| f.name == name),
                "{at}: `{name}` records its painted text"
            );
        }
        assert_eq!(o.frame.client.size(), vec2(784.0, 479.0), "{at}");
    }
}

/// The dialog of `feed` drawn alone, with every result it gave.
struct Dlg {
    dlg: Option<FeedSettingsDlg>,
    results: Vec<FeedSettingsResult>,
}

fn dlg_harness(feed: &str, stored: Option<&toml::Table>) -> Harness<'static, Dlg> {
    let dlg = FeedSettingsDlg::new(feed, stored).expect("a known feed");
    let mut h = dialog_harness(
        Dlg {
            dlg: Some(dlg),
            results: Vec::new(),
        },
        LARGE,
        1.0,
        |ctx, s| {
            if let Some(dlg) = s.dlg.as_mut() {
                let r = dlg.show(ctx);
                if r != FeedSettingsResult::Open {
                    s.dlg = None;
                    s.results.push(r);
                }
            }
        },
    );
    settled(&mut h);
    h
}

#[test]
fn feed_settings_shows_info_and_version() {
    for feed in ["OpenSky", "RTL1090"] {
        let info = as_feeds::registry::feed_by_name(feed)
            .expect("a known feed")
            .info();
        let mut h = dlg_harness(feed, None);
        let (trace, _) = settled(&mut h);
        let text = |name: &str| {
            trace
                .iter()
                .find(|e| e.name == name)
                .unwrap_or_else(|| panic!("`{name}` not in the trace"))
                .text
                .clone()
        };
        assert_eq!(text("lbl_Info"), info, "{feed}");
        assert_eq!(text("lbl_Version"), env!("CARGO_PKG_VERSION"), "{feed}");
        assert_eq!(feed_settings::VERSION, env!("CARGO_PKG_VERSION"));
        // The caption is the feed name.
        h.get_by_label(feed);
        h.get_by_label(info);
    }
}

/// A shell whose settings are saved to a file, with Options open on the Planes tab and the
/// settings dialog of slot 1 open.
fn planes_shell(settings: Settings) -> (Shell, std::path::PathBuf, Settings) {
    let mut s = gui_ref::shell::shell(settings, LARGE);
    let path = s.data_dir.path().join("settings.toml");
    s.state().settings.save(&path).expect("save the settings");
    let before = Settings::load_or_default(&path).expect("load the settings");
    s.state().settings_path = Some(path.clone());
    s.open_options(OptionsTab::Planes);
    s.harness
        .get_all_by_role_and_label(Role::Button, "Settings")
        .next()
        .expect("the slot 1 Settings button")
        .click();
    s.settle();
    assert!(feed_dlg_open(&mut s), "the slot button opens the dialog");
    (s, path, before)
}

fn feed_dlg_open(s: &mut Shell) -> bool {
    s.state()
        .options_dlg
        .as_ref()
        .is_some_and(|o| o.feed_dlg.is_some())
}

/// The dialog's OK: it is drawn after Options, so its OK is the last one.
fn click_dialog_ok(s: &mut Shell) {
    s.harness
        .get_all_by_role_and_label(Role::Button, "OK")
        .last()
        .expect("an OK button")
        .click();
    s.settle();
}

/// Options OK, then the saved settings.
fn options_ok(mut s: Shell, path: &std::path::Path) -> Settings {
    assert!(!feed_dlg_open(&mut s), "the dialog is closed");
    s.harness.get_by_role_and_label(Role::Button, "OK").click();
    s.settle();
    assert!(s.state().options_dlg.is_none(), "OK closes Options");
    Settings::load_or_default(path).expect("load the saved settings")
}

/// An OpenSky table without `oauth_secret`.
fn opensky_missing_key() -> toml::Table {
    let mut t = FeedSettingsDlg::new("OpenSky", None)
        .expect("OpenSky")
        .table()
        .clone();
    t.remove("oauth_secret");
    assert!(t.contains_key("url") && t.contains_key("oauth_client_id"));
    t
}

/// An OpenSky table the feed refuses (`url` is no string), with a synthetic secret.
fn opensky_invalid() -> toml::Table {
    let mut t = toml::Table::new();
    t.insert("url".into(), 5.into());
    t.insert("oauth_secret".into(), SECRET.into());
    t
}

fn with_opensky(table: toml::Table) -> Settings {
    let mut s = Settings::default();
    s.feed_settings.insert("OpenSky".into(), table.into());
    s
}

#[test]
fn untouched_ok_keeps_the_stored_table() {
    for (case, table) in [
        ("missing key", opensky_missing_key()),
        ("invalid", opensky_invalid()),
    ] {
        let (mut s, path, before) = planes_shell(with_opensky(table.clone()));
        assert_eq!(
            before.feed_settings["OpenSky"].as_table(),
            Some(&table),
            "{case}: the stored table loads as written"
        );
        click_dialog_ok(&mut s);
        let after = options_ok(s, &path);
        assert_eq!(
            after.feed_settings["OpenSky"].as_table(),
            Some(&table),
            "{case}: OK without an edit keeps the stored table"
        );
        assert!(after == before, "{case}: nothing else changed");
    }
}

#[test]
fn invalid_stored_table_says_an_edit_replaces_it() {
    let dlg = FeedSettingsDlg::new("OpenSky", Some(&opensky_invalid())).expect("OpenSky");
    let e = dlg.error.as_deref().expect("the load error is shown");
    assert!(
        e.starts_with(
            "Stored settings are invalid; OK after an edit replaces them with these values."
        ),
        "{e}"
    );
    assert!(e.contains("url") && !e.contains(SECRET), "{e}");
    assert!(!dlg.edited());
}

#[test]
fn edited_ok_stores_the_canonical_table() {
    let stored = opensky_missing_key();
    let (mut s, path, _) = planes_shell(with_opensky(stored.clone()));
    let field = s
        .harness
        .get_by_role_and_label(Role::PasswordInput, "oauth_client_id");
    field.click();
    s.settle();
    s.harness
        .get_by_role_and_label(Role::PasswordInput, "oauth_client_id")
        .type_text("TE1ST");
    s.settle();
    click_dialog_ok(&mut s);
    let after = options_ok(s, &path);
    let mut want = FeedSettingsDlg::new("OpenSky", Some(&stored))
        .expect("OpenSky")
        .table()
        .clone();
    want.insert("oauth_client_id".into(), "TE1ST".into());
    as_settings::canonicalize_feed_table("OpenSky", &mut want);
    assert!(want.contains_key("oauth_secret"), "the canonical table");
    assert!(
        after.feed_settings["OpenSky"].as_table() == Some(&want),
        "the saved table is the canonical one with the edit"
    );
}

#[test]
fn default_then_ok_stores_the_defaults() {
    let (mut s, path, _) = planes_shell(with_opensky(opensky_invalid()));
    s.harness
        .get_all_by_role_and_label(Role::Button, "Default")
        .last()
        .expect("the dialog's Default")
        .click();
    s.settle();
    click_dialog_ok(&mut s);
    let after = options_ok(s, &path);
    let want = FeedSettingsDlg::new("OpenSky", None)
        .expect("OpenSky")
        .table()
        .clone();
    assert!(after.feed_settings["OpenSky"].as_table() == Some(&want));
}

/// Tab moves over every field of the grid (sorted keys: `binary`, `mark_local`, `port`,
/// `server`, `use_geometric_alt_only`) and the buttons, the number field included, without an
/// edit; the focus leaves the number field again.
fn tab_over_fields(s: &mut Shell) {
    s.harness
        .get_by_role_and_label(Role::TextInput, "server")
        .click();
    s.settle();
    let mut number_focused = false;
    for _ in 0..12 {
        s.harness.key_press(Key::Tab);
        s.settle();
        number_focused |= s
            .harness
            .query_by(|n| n.is_focused() && n.role() == Role::SpinButton)
            .is_some();
    }
    assert!(number_focused, "Tab reaches the number field");
}

fn rtl1090_settings(table: &toml::Table) -> Settings {
    let mut s = Settings {
        feed: "RTL1090".into(),
        ..Settings::default()
    };
    s.feed_settings
        .insert("RTL1090".into(), table.clone().into());
    s
}

#[test]
fn tab_over_number_fields_keeps_stored_values() {
    let mut stored = FeedSettingsDlg::new("RTL1090", None)
        .expect("RTL1090")
        .table()
        .clone();
    stored.insert("port".into(), 30123.into());
    // Untouched: OK keeps everything.
    let (mut s, path, before) = planes_shell(rtl1090_settings(&stored));
    tab_over_fields(&mut s);
    assert!(
        !s.state()
            .options_dlg
            .as_ref()
            .unwrap()
            .feed_dlg
            .as_ref()
            .unwrap()
            .edited(),
        "Tab is no edit"
    );
    click_dialog_ok(&mut s);
    let after = options_ok(s, &path);
    assert!(after == before);

    // An edit of another field keeps the number the user did not type into.
    let (mut s, path, _) = planes_shell(rtl1090_settings(&stored));
    tab_over_fields(&mut s);
    s.harness
        .get_by_role_and_label(Role::TextInput, "server")
        .click();
    s.settle();
    s.harness
        .get_by_role_and_label(Role::TextInput, "server")
        .type_text("x");
    s.settle();
    click_dialog_ok(&mut s);
    let after = options_ok(s, &path);
    let saved = after.feed_settings["RTL1090"].as_table().expect("a table");
    assert_eq!(saved["port"].as_integer(), Some(30123));
    assert_ne!(
        saved["server"], stored["server"],
        "the typed edit is stored"
    );
}

#[test]
fn feed_settings_debug_redacts() {
    let mut t = toml::Table::new();
    t.insert("oauth_secret".into(), SECRET.into());
    for r in [
        FeedSettingsResult::Ok(t.clone()),
        FeedSettingsResult::Unchanged,
        FeedSettingsResult::Open,
        FeedSettingsResult::Cancel,
    ] {
        assert!(!format!("{r:?}").contains(SECRET));
    }
    let mut dlg = FeedSettingsDlg::new("OpenSky", Some(&t)).expect("OpenSky");
    dlg.set("oauth_client_id", SECRET.into());
    let shown = format!("{dlg:?}");
    assert!(!shown.contains(SECRET), "{shown}");
    assert!(shown.contains("OpenSky"), "{shown}");
}

#[test]
fn feed_settings_close_cancels() {
    // Escape and Enter do nothing: the form has no Cancel or Accept button.
    let mut h = dlg_harness("OpenSky", None);
    tap(&mut h, Key::Escape);
    tap(&mut h, Key::Enter);
    assert!(h.state().results.is_empty(), "{:?}", h.state().results);
    assert!(h.state().dlg.is_some());
    // The × is Cancel.
    h.get_by_role_and_label(Role::Button, "×").click();
    steps(&mut h, 6);
    assert_eq!(h.state().results, [FeedSettingsResult::Cancel]);

    // Through Options: an edit and the × keep the stored table.
    let stored = opensky_missing_key();
    let (mut s, path, before) = planes_shell(with_opensky(stored));
    s.harness
        .get_by_role_and_label(Role::PasswordInput, "oauth_client_id")
        .click();
    s.settle();
    s.harness
        .get_by_role_and_label(Role::PasswordInput, "oauth_client_id")
        .type_text("TE1ST");
    s.settle();
    s.harness
        .get_all_by_role_and_label(Role::Button, "×")
        .last()
        .expect("the dialog's ×")
        .click();
    s.settle();
    let after = options_ok(s, &path);
    assert!(after == before);
}
