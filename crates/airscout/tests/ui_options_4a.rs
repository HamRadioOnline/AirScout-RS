//! Options dialog, stage 4a: Network tab, full Track tab, KST sync checkbox.
use airscout::app::{AppState, Services};
use airscout::services::PathRequest;
use airscout::ui::options::{network, validate, OptionsTab};
use airscout::ui::{control, dialogs};
use as_aircraft::PlaneInfoCache;
use as_settings::{Settings, TrackUdp};
use eframe::egui::accesskit::Role;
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

fn draft<'a>(h: &'a mut Harness<'static, AppState>) -> &'a mut Settings {
    &mut h.state_mut().options_dlg.as_mut().unwrap().draft
}

fn tab(h: &mut Harness<'static, AppState>, tab: OptionsTab) {
    h.state_mut().options_dlg.as_mut().unwrap().tab = tab;
    h.run();
}

#[test]
fn track_ports_equal_blocks_ok() {
    let mut s = Settings::default();
    s.track.udp_wintest_port = 9872;
    assert_eq!(
        validate(&s),
        vec!["Track: Win-Test port and AirScout port must have different values.".to_string()]
    );
    assert!(validate(&Settings::default()).is_empty());
}

#[test]
fn port_warning_when_server_and_airscout_share_9872() {
    let mut s = Settings::default();
    s.server.activate = true;
    s.track.activate = true;
    s.track.udp = TrackUdp::AirScout;
    assert_eq!(
        network::port_warnings(&s),
        vec![
            "Network: port 9872 is used by the UDP server and by the tracking output (AirScout)."
                .to_string()
        ]
    );
    s.track.udp = TrackUdp::WinTest;
    assert!(network::port_warnings(&s).is_empty());
    s.track.udp = TrackUdp::AirScout;
    s.server.activate = false;
    assert!(network::port_warnings(&s).is_empty());
}

#[test]
fn ok_allowed_with_warning() {
    let mut s = Settings::default();
    s.server.activate = true;
    s.track.activate = true;
    s.track.udp = TrackUdp::AirScout;
    let mut h = harness(s);
    h.run();
    h.get_by_label("OK").click();
    h.run();
    assert!(h.state().options_dlg.is_none());
}

#[test]
fn warning_is_shown() {
    let mut s = Settings::default();
    s.server.activate = true;
    s.track.activate = true;
    s.track.udp = TrackUdp::AirScout;
    let h = harness(s);
    h.get_by_label_contains("is used by the UDP server");
}

#[test]
fn network_tab_toggles_server() {
    let mut h = harness(Settings::default());
    tab(&mut h, OptionsTab::Network);
    h.get_by_label("Activate Network Server").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    assert!(h.state().settings.server.activate);
}

#[test]
fn network_tab_before_track() {
    let h = harness(Settings::default());
    h.get_by_role_and_label(Role::Button, "Network");
}

#[test]
fn track_output_groups_disabled_until_activate() {
    let mut h = harness(Settings::default());
    tab(&mut h, OptionsTab::Track);
    assert!(h
        .get_by_label("Native Az/El")
        .accesskit_node()
        .is_disabled());
    // `groupBox28` has the same caption as the check box.
    h.get_by_role_and_label(Role::CheckBox, "Activate Tracking")
        .click();
    h.run();
    assert!(!h
        .get_by_label("Native Az/El")
        .accesskit_node()
        .is_disabled());
    assert!(draft(&mut h).track.activate);
}

#[test]
fn watchlist_sync_checkbox_disabled_without_server() {
    let mut h = harness(Settings::default());
    tab(&mut h, OptionsTab::Watchlist);
    let l = "Keep in sync with KST user list (needs wtKST > V3.1 and network functions activated):";
    assert!(h.get_by_label(l).accesskit_node().is_disabled());
    draft(&mut h).server.activate = true;
    h.run();
    assert!(!h.get_by_label(l).accesskit_node().is_disabled());
}

#[test]
fn clear_watchlist_disabled_while_synced() {
    let mut s = Settings::default();
    s.server.activate = true;
    s.watchlist_sync_with_kst = true;
    let mut h = harness(s);
    tab(&mut h, OptionsTab::Watchlist);
    assert!(h
        .get_by_label("Clear Watchlist")
        .accesskit_node()
        .is_disabled());
    draft(&mut h).watchlist_sync_with_kst = false;
    h.run();
    assert!(!h
        .get_by_label("Clear Watchlist")
        .accesskit_node()
        .is_disabled());
}

// --- Watchlist page: Manage (Decision 14) ---

type Loads = std::rc::Rc<std::cell::RefCell<Vec<Option<as_geo::latlon::GRect>>>>;

/// Records the station list loads; TE1ST and TE2ST have stored positions.
struct Stations {
    loads: Loads,
}

impl Services for Stations {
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
    fn load_stations(&mut self, area: Option<as_geo::latlon::GRect>) {
        self.loads.borrow_mut().push(area);
    }
    fn station_position(&self, call: &str, _loc: &str) -> Option<as_geo::latlon::GPoint> {
        match call {
            // JO50AA and JO60AA, a few km from My.
            "TE1ST" => Some(as_geo::latlon::GPoint::new(50.0, 10.0)),
            "TE2ST" => Some(as_geo::latlon::GPoint::new(50.0, 12.0)),
            _ => None,
        }
    }
}

fn watch_item(call: &str, loc: &str, checked: bool) -> as_settings::WatchlistItem {
    as_settings::WatchlistItem {
        call: call.into(),
        loc: loc.into(),
        checked,
        ..as_settings::WatchlistItem::default()
    }
}

/// The app with the Options dialog open on the Watchlist page; the watchlist holds TE1ST,
/// checked.
fn manage_harness(mut settings: Settings) -> (Harness<'static, AppState>, Loads) {
    settings.my_lat = 50.0;
    settings.my_lon = 11.0;
    settings.watchlist.0 = vec![watch_item("TE1ST", "JO50AA", true)];
    let loads = Loads::default();
    let st = AppState::new(
        settings,
        None,
        Box::new(Stations {
            loads: loads.clone(),
        }),
        Arc::new(PlaneInfoCache::new()),
    );
    let mut h = Harness::builder()
        .with_size(eframe::egui::vec2(1366.0, 768.0))
        .build_ui_state(
            |ui, st: &mut AppState| {
                dialogs::show(ui.ctx(), st);
            },
            st,
        );
    assert!(h.state_mut().open_options_dlg());
    h.run();
    tab(&mut h, OptionsTab::Watchlist);
    (h, loads)
}

/// The Options button `label` of the Manage child (the outer dialog has its own OK and
/// Cancel): the last one drawn, on top.
fn child_button(h: &Harness<'static, AppState>, label: &str) -> eframe::egui::Rect {
    let rects: Vec<eframe::egui::Rect> = h
        .get_all_by_role_and_label(Role::Button, label)
        .map(|n| n.rect())
        .collect();
    assert_eq!(rects.len(), 2, "{label}: {rects:?}");
    // The outer OK and Cancel sit at the right edge of the Options dialog.
    *rects
        .iter()
        .min_by(|a, b| a.left().total_cmp(&b.left()))
        .unwrap()
}

fn click_at(h: &mut Harness<'static, AppState>, rect: eframe::egui::Rect) {
    use eframe::egui::{Event, Modifiers, PointerButton};
    h.event(Event::PointerMoved(rect.center()));
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos: rect.center(),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        });
    }
    h.run();
}

fn deliver_stations(h: &mut Harness<'static, AppState>) {
    h.state_mut()
        .on_event(airscout::services::ServiceEvent::Stations(vec![
            ("TE1ST".into(), "JO50AA".into()),
            ("TE2ST".into(), "JO60AA".into()),
        ]));
    h.run();
}

#[test]
fn manage_requests_stations() {
    let (mut h, loads) = manage_harness(Settings::default());
    assert!(loads.borrow().is_empty(), "loaded before the click");
    h.get_by_label("Manage Watchlist").click();
    h.run();
    h.run();
    // `Location_RestrictToAreaOfInterest` (default on) limits the list to the draft's area.
    let a = Settings::default().area;
    assert_eq!(
        *loads.borrow(),
        vec![Some(as_geo::latlon::GRect::new(
            a.min_lat, a.min_lon, a.max_lat, a.max_lon
        ))]
    );
    h.get_by_label("Lists are being populated. Please wait...");
    deliver_stations(&mut h);
    h.get_by_label("TE2ST");
    assert_eq!(loads.borrow().len(), 1, "loaded again");

    let s = Settings {
        location_restrict_to_area: false,
        ..Settings::default()
    };
    let (mut h, loads) = manage_harness(s);
    h.get_by_label("Manage Watchlist").click();
    h.run();
    assert_eq!(*loads.borrow(), vec![None]);
}

#[test]
fn manage_child_takes_clicks() {
    // The child is drawn above the Options modal's backdrop: its buttons take the click.
    let (mut h, _) = manage_harness(Settings::default());
    h.get_by_label("Manage Watchlist").click();
    h.run();
    deliver_stations(&mut h);
    h.get_by_label("<<").click();
    h.run();
    assert!(h.query_by_label("TE1ST").is_some(), "left list");
    let ok = child_button(&h, "OK");
    click_at(&mut h, ok);
    let st = h.state();
    let dlg = st.options_dlg.as_ref().expect("Options stays open");
    assert!(
        dlg.draft.watchlist.0.is_empty(),
        "{:?}",
        dlg.draft.watchlist
    );
}

#[test]
fn manage_edits_draft_only() {
    for outer in ["OK", "Cancel"] {
        let (mut h, _) = manage_harness(Settings::default());
        let before = h.state().settings.watchlist.clone();
        h.get_by_label("Manage Watchlist").click();
        h.run();
        deliver_stations(&mut h);
        h.get_by_label("TE2ST").click();
        h.run();
        h.get_by_label(">").click();
        h.run();
        let ok = child_button(&h, "OK");
        click_at(&mut h, ok);
        {
            let st = h.state();
            let draft = &st.options_dlg.as_ref().expect("Options open").draft;
            let w: Vec<(&str, bool, bool)> = draft
                .watchlist
                .0
                .iter()
                .map(|i| (i.call.as_str(), i.checked, i.out_of_range))
                .collect();
            // TE1ST stays checked; both are within `path_max_length_km` of My.
            assert_eq!(w, vec![("TE1ST", true, false), ("TE2ST", false, false)]);
            assert_eq!(st.settings.watchlist, before, "written before outer OK");
        }
        h.get_by_role_and_label(Role::Button, outer).click();
        h.run();
        assert!(h.state().options_dlg.is_none(), "{outer}");
        let calls: Vec<String> = h
            .state()
            .settings
            .watchlist
            .0
            .iter()
            .map(|i| i.call.clone())
            .collect();
        if outer == "OK" {
            assert_eq!(calls, vec!["TE1ST", "TE2ST"]);
        } else {
            assert_eq!(h.state().settings.watchlist, before);
        }
    }
}
