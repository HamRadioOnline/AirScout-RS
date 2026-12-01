use as_aircraft::PlaneCategory;
use as_settings::{Area, GuiSettings, InfoWin, Settings, Theme};

#[test]
fn gui_defaults_match_csharp() {
    let a = Area::default();
    assert_eq!(
        (a.min_lat, a.max_lat, a.min_lon, a.max_lon),
        (35.0, 60.0, -15.0, 30.0)
    );

    let g = GuiSettings::default();
    assert_eq!(g.map_provider, "OpenStreetMap");
    assert_eq!(g.map_update_s, 1);
    assert!(g.map_auto_center);
    assert_eq!(g.map_opacity, 1.0);
    assert!(g.map_label_calls);
    assert!(!g.map_show_beam_width);
    assert!(!g.locator_small_letters_for_subsquares);
    assert_eq!(g.planes_filter_min_alt_m, 0);
    assert_eq!(g.planes_filter_max_circumcircle_km, 0.0);
    assert_eq!(g.planes_filter_min_category, PlaneCategory::None);
    assert_eq!(g.planes_icon_size, [16, 24, 36, 48]);
    assert!(!g.alarm_activate);
    assert_eq!(g.alarm_distance_km, 100.0);
    assert!(g.alarm_bring_to_front);
    assert!(g.alarm_play_sound);
    assert!(g.my_calls.is_empty());
    assert_eq!(g.window_size, None);
    assert_eq!(g.window_pos, None);
    assert_eq!(g.side_panel_width, None);
    assert_eq!(g.bottom_panel_height, None);
    assert!(g.show_info_box && g.show_zoom_box && g.show_filter_box && g.show_alarm_box);
    assert_eq!(g.elevation_base_url, as_elevation::DEFAULT_BASE_URL);
    // on by default, the locator grid too (D-065)
    assert!(g.elevation_download);
    assert!(g.map_show_locators);

    let w = InfoWin::default();
    assert!(w.metric && w.position && w.time && w.squint && w.track);
    assert!(w.type_ && w.alt && w.dist);
    assert!(!(w.imperial || w.epsilon || w.speed || w.angle));
    assert!(!(w.my_azimuth || w.my_elevation || w.my_doppler));
    assert!(!(w.dx_azimuth || w.dx_elevation || w.dx_doppler));
    assert_eq!(g.info_win, w);
}

#[test]
fn stage2_file_loads_with_gui_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.toml");
    std::fs::write(
        &p,
        "my_call = \"DL1ABC\"\nmy_lat = 51.0\nfeed = \"OpenSky\"\n",
    )
    .unwrap();
    let s = Settings::load_or_default(&p).unwrap();
    assert_eq!(s.my_call, "DL1ABC");
    assert_eq!(s.gui, GuiSettings::default());
    assert_eq!(s.area, Area::default());
}

#[test]
fn gui_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.toml");
    let mut s = Settings::default();
    s.gui.map_provider = "Other".into();
    s.gui.map_opacity = 0.5;
    s.gui.planes_filter_min_category = PlaneCategory::Heavy;
    s.gui.my_calls = vec!["DL2ALF".into(), "DL1ABC".into()];
    s.gui.window_size = Some([1280.0, 800.0]);
    s.gui.info_win.speed = true;
    s.area.max_lat = 55.5;
    s.save(&p).unwrap();
    let back = Settings::load_or_default(&p).unwrap();
    assert_eq!(back, s);
}

#[test]
fn theme_defaults_to_system_and_keeps_stored_values() {
    let s: Settings = toml::from_str("[gui]\n").unwrap();
    assert_eq!(s.gui.theme, Theme::System);
    assert!(s.gui.map_dark);
    let s: Settings = toml::from_str("[gui]\ntheme = \"Dark\"\nmap_dark = false\n").unwrap();
    assert_eq!(s.gui.theme, Theme::Dark);
    assert!(!s.gui.map_dark);
    let s: Settings = toml::from_str("[gui]\ntheme = \"Light\"\n").unwrap();
    assert_eq!(s.gui.theme, Theme::Light);
}

#[test]
fn unknown_theme_falls_back_to_system_and_keeps_the_rest() {
    let s: Settings =
        toml::from_str("[gui]\ntheme = \"Blue\"\nmap_provider = \"OpenTopoMap\"\n").unwrap();
    assert_eq!(s.gui.theme, Theme::System);
    assert_eq!(s.gui.map_provider, "OpenTopoMap");
    // a value of another type falls back too
    let s: Settings = toml::from_str("[gui]\ntheme = 3\nmap_dark = false\n").unwrap();
    assert_eq!(s.gui.theme, Theme::System);
    assert!(!s.gui.map_dark);
}

/// Review: an unknown stored theme (from a newer version, or edited by hand) is shown as System
/// but written back as it was by an ordinary save, until the user picks a theme.
#[test]
fn unknown_stored_theme_is_saved_back_until_a_theme_is_picked() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.toml");
    for (stored, line) in [("\"Blue\"", "theme = \"Blue\""), ("3", "theme = 3")] {
        std::fs::write(
            &p,
            format!("[gui]\ntheme = {stored}\nmap_provider = \"OpenTopoMap\"\n"),
        )
        .unwrap();
        let s = Settings::load_or_default(&p).unwrap();
        assert_eq!(s.gui.theme, Theme::System, "{stored}");
        assert_eq!(s.gui.map_provider, "OpenTopoMap");
        // An ordinary save (exit, another setting) keeps the stored text, twice over.
        s.save(&p).unwrap();
        let again = Settings::load_or_default(&p).unwrap();
        again.save(&p).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains(line), "{stored}: {text}");
        assert!(!text.contains("theme = \"System\""), "{stored}: {text}");
        // An explicit pick replaces it, even of System, the theme already shown.
        for pick in [Theme::System, Theme::Dark] {
            let mut s = Settings::load_or_default(&p).unwrap();
            s.gui.pick_theme(pick);
            s.save(&p).unwrap();
            let text = std::fs::read_to_string(&p).unwrap();
            let want = format!("theme = \"{}\"", pick.name());
            assert!(text.contains(&want), "{stored} {pick:?}: {text}");
            assert!(!text.contains(line), "{stored} {pick:?}: {text}");
            // Back to the unknown value for the next pick.
            std::fs::write(
                &p,
                format!("[gui]\ntheme = {stored}\nmap_provider = \"OpenTopoMap\"\n"),
            )
            .unwrap();
        }
    }
    // The three names load and save as they are.
    for t in Theme::ALL {
        std::fs::write(&p, format!("[gui]\ntheme = \"{}\"\n", t.name())).unwrap();
        let s = Settings::load_or_default(&p).unwrap();
        assert_eq!(s.gui.theme, t);
        s.save(&p).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(
            text.contains(&format!("theme = \"{}\"", t.name())),
            "{text}"
        );
    }
}

#[test]
fn theme_is_stored_by_name() {
    let mut s = Settings::default();
    s.gui.theme = Theme::Dark;
    let text = toml::to_string(&s).unwrap();
    assert!(text.contains("theme = \"Dark\""), "{text}");
    assert!(text.contains("map_dark = true"), "{text}");
    let back: Settings = toml::from_str(&text).unwrap();
    assert_eq!(back.gui.theme, Theme::Dark);
}
