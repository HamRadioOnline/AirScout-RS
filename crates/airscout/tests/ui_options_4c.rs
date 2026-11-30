//! Options dialog, stage 4c: serial and DDE rotator groups, OmniRig CAT entries.
use airscout::app::{AppState, Services};
use airscout::services::PathRequest;
use airscout::ui::options::{omnirig_rig_text, validate, OptionsTab};
use airscout::ui::{control, dialogs};
use as_aircraft::PlaneInfoCache;
use as_settings::{CatEngine, Settings, TrackSerial};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use std::sync::Arc;

struct Fake;

impl Services for Fake {
    fn request_path(&mut self, _req: PathRequest) {}
    fn start_feed(
        &mut self,
        _id: u64,
        _s: &Settings,
        _c: Arc<PlaneInfoCache>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn stop_feed(&mut self) {}
    fn restart_background(&mut self, _settings: &Settings, _generation: u64) {}
}

fn harness(settings: Settings) -> Harness<'static, AppState> {
    let st = AppState::new(
        settings,
        None,
        Box::new(Fake),
        Arc::new(PlaneInfoCache::new()),
    );
    let mut h = Harness::new_ui_state(
        |ui, st: &mut AppState| {
            control::show(ui, st);
            dialogs::show(ui.ctx(), st);
        },
        st,
    );
    h.get_by_label("Options").click();
    h.run();
    assert!(h.state().options_dlg.is_some());
    h
}

fn tab(h: &mut Harness<'static, AppState>, tab: OptionsTab) {
    h.state_mut().options_dlg.as_mut().unwrap().tab = tab;
    h.run();
}

#[test]
fn invalid_baudrate_blocks_ok() {
    let mut s = Settings::default();
    s.track.serial_baudrate = 1234;
    let want = "Track: This is not a valid baudrate: 1234\nValid baudrates are:\n\n50, 100, 110, 150, 300, 600, 1200, 2400, 4800, 9600, 19200, 38400, 57600, 115200";
    assert!(validate(&s).contains(&want.to_string()));
    s.track.serial_baudrate = 4800;
    assert!(validate(&s).iter().all(|e| !e.starts_with("Track")));
}

#[test]
fn serial_group_sets_settings() {
    let mut s = Settings::default();
    s.track.activate = true;
    let mut h = harness(s);
    tab(&mut h, OptionsTab::Track);
    h.get_by_label("Rotator Control Serial Output");
    h.get_by_label("GS-232A Az/El").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    assert_eq!(h.state().settings.track.serial, TrackSerial::Gs232AzEl);
}

#[test]
fn serial_group_disabled_without_tracking() {
    let mut s = Settings::default();
    s.track.activate = false;
    let mut h = harness(s);
    tab(&mut h, OptionsTab::Track);
    assert!(h
        .get_by_label("GS-232A Az/El")
        .accesskit_node()
        .is_disabled());
    h.get_by_label("GS-232A Az/El").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    assert_eq!(h.state().settings.track.serial, TrackSerial::None);
}

/// The DDE group is drawn on every platform; off Windows it is disabled (capability guard).
#[test]
fn dde_group_disabled_off_windows() {
    let mut s = Settings::default();
    s.track.activate = true;
    let mut h = harness(s);
    tab(&mut h, OptionsTab::Track);
    let hrd = h.get_by_label("Ham Radio Deluxe (HRDRotator.exe)");
    assert_eq!(hrd.accesskit_node().is_disabled(), !cfg!(windows));
}

#[test]
fn no_not_available_yet_line() {
    let mut h = harness(Settings::default());
    tab(&mut h, OptionsTab::Track);
    assert!(h.query_by_label_contains("not available yet").is_none());
}

#[cfg(not(windows))]
#[test]
fn omnirig_engine_off_windows_shown_as_unavailable() {
    let mut s = Settings::default();
    s.cat.engine = CatEngine::OmniRig;
    let mut h = harness(s);
    tab(&mut h, OptionsTab::Cat);
    let combo = h.get_by_label("Select CAT-Engine & Rig-Type:");
    assert_eq!(
        combo.accesskit_node().value().as_deref(),
        Some("[OmniRig] not available on this system")
    );
    assert!(h.query_by_label("[OmniRig] Rig 1").is_none());
}

#[cfg(windows)]
#[test]
fn omnirig_rig_choice() {
    use eframe::egui::accesskit::Role;
    let mut s = Settings::default();
    s.cat.activate = true;
    s.cat.engine = CatEngine::OmniRig;
    let mut h = harness(s);
    tab(&mut h, OptionsTab::Cat);
    h.get_by_role_and_label(Role::ComboBox, "Select CAT-Engine & Rig-Type:")
        .click();
    h.run();
    h.get_by_label("[OmniRig] Rig 3").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    assert_eq!(h.state().settings.cat.engine, CatEngine::OmniRig);
    assert_eq!(h.state().settings.cat.omnirig_rig, 3);
}

/// The baudrate field has the C# range 0 to 115200 (`OptionsDlg.Designer.cs:7680-7681`) for
/// edits only: a hand-edited 230 400 is not rewritten by OK (`tc_Track_Validating` refuses it,
/// so the dialog stays open with the stored value); typing 230400 gives 115 200.
#[test]
fn baudrate_stored_value_kept() {
    use eframe::egui::{accesskit::Role, Key, Modifiers};
    let mut s = Settings::default();
    s.track.activate = true;
    s.track.serial_baudrate = 230_400;
    let mut h = harness(s);
    tab(&mut h, OptionsTab::Track);
    h.get_by_label("OK").click();
    h.run();
    let dlg = h.state().options_dlg.as_ref().expect("OK refused");
    assert_eq!(dlg.draft.track.serial_baudrate, 230_400);
    assert_eq!(h.state().settings.track.serial_baudrate, 230_400);
    h.get_by_role_and_label(Role::SpinButton, "Baudrate:")
        .click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_all_by_role(Role::SpinButton)
        .find(|n| n.accesskit_node().is_focused())
        .expect("the baudrate field has focus")
        .type_text("230400");
    h.run();
    h.key_press(Key::Enter);
    h.run();
    h.get_by_label("OK").click();
    h.run();
    assert!(h.state().options_dlg.is_none());
    assert_eq!(h.state().settings.track.serial_baudrate, 115_200);
}

/// The OmniRig choice shows the rig the CAT worker uses (`cat_config` clamps to 1..=4).
#[test]
fn omnirig_rig_text_shows_rig_in_use() {
    assert_eq!(omnirig_rig_text(2), "[OmniRig] Rig 2");
    assert_eq!(omnirig_rig_text(9), "[OmniRig] Rig 4");
    assert_eq!(omnirig_rig_text(0), "[OmniRig] Rig 1");
}
