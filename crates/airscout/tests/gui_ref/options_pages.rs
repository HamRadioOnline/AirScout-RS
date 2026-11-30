//! The Designer layout checks of each Options page: the subtree and Designer-rect assertions
//! of the Options page tests (`gui_optionsdlg.rs`), shared with the light theme test
//! (`gui_theme.rs`), which runs them on each page drawn in light mode.

use super::fidelity::{assert_designer_rects, assert_subtree};
use super::model::Control;
use airscout::ui::forms::trace::{Entry, Kind};
use airscout::ui::options::OptionsTab;
use eframe::egui;

/// The `groupBox58` children and the `groupBox23` toggle of the user-supplied overlay.
pub const OVERLAY_CONTROLS: [&str; 15] = [
    "groupBox58",
    "label209",
    "tb_Options_UserSupplied_Filename",
    "btn_Options_UserSupplied_Filename",
    "label210",
    "pc_Options_UserSupplied_Opacity",
    "label200",
    "tb_Options_UserSupplied_MinLat",
    "label208",
    "cb_Options_UserSupplied_MinLon",
    "label34",
    "cb_Options_UserSupplied_MaxLat",
    "label204",
    "cb_Options_UserSupplied_MaxLon",
    "cb_Options_ShowUserSuppliedOverlay",
];

/// The `groupBox7` controls drawn at their Designer rects (`cb_Options_InfoWin_Speed` is
/// checked separately: it moves into `groupBox33`).
pub const INFO_WINDOW_CONTROLS: [&str; 27] = [
    "groupBox7",
    "label72",
    "rb_Options_InfoWin_Metric",
    "rb_Options_InfoWin_Imperial",
    "label62",
    "tb_Options_Map_ToolTipFont",
    "groupBox29",
    "cb_Options_InfoWin_Position",
    "cb_Options_InfoWin_Alt",
    "cb_Options_InfoWin_Track",
    "cb_Options_InfoWin_Type",
    "label74",
    "groupBox33",
    "cb_Options_InfoWin_Dist",
    "cb_Options_InfoWin_Time",
    "cb_Options_InfoWin_Angle",
    "cb_Options_InfoWin_Epsilon",
    "cb_Options_InfoWin_Squint",
    "label75",
    "groupBox34",
    "cb_Options_InfoWin_MyAzimuth",
    "cb_Options_InfoWin_MyElevation",
    "cb_Options_InfoWin_MyDoppler",
    "cb_Options_InfoWin_DXAzimuth",
    "cb_Options_InfoWin_DXElevation",
    "cb_Options_InfoWin_DXDoppler",
    "label76",
];

/// The five model pages with their description group, Info group, map and copyright button.
pub const ELEVATION_PAGES: [(OptionsTab, &str, &str, &str, &str, &str); 5] = [
    (
        OptionsTab::Globe,
        "GLOBE",
        "groupBox10",
        "groupBox41",
        "groupBox11",
        "gm_Options_GLOBE",
    ),
    (
        OptionsTab::Srtm3,
        "SRTM3",
        "groupBox8",
        "groupBox42",
        "groupBox9",
        "gm_Options_SRTM3",
    ),
    (
        OptionsTab::Srtm1,
        "SRTM1",
        "groupBox12",
        "groupBox43",
        "groupBox13",
        "gm_Options_SRTM1",
    ),
    (
        OptionsTab::Aster3,
        "ASTER3",
        "groupBox53",
        "groupBox51",
        "groupBox52",
        "gm_Options_ASTER3",
    ),
    (
        OptionsTab::Aster1,
        "ASTER1",
        "groupBox56",
        "groupBox54",
        "groupBox55",
        "gm_Options_ASTER1",
    ),
];

/// The Designer groups of the Database page.
pub const DATABASE_GROUPS: [&str; 4] = [
    "gb_Options_Database_Info",
    "gb_Options_Database_Settings",
    "groupBox27",
    "groupBox47",
];

/// The Designer roots of each page and the page name.
pub const ALARM_NETWORK_SPECTRUM: [(OptionsTab, &str, &[&str]); 3] = [
    (
        OptionsTab::Alarm,
        "tab_Options_Alarm",
        &["groupBox21", "groupBox20", "groupBox19"],
    ),
    (
        OptionsTab::Network,
        "tab_Options_Network",
        &["groupBox31", "groupBox24", "groupBox32", "label86"],
    ),
    (OptionsTab::SpecLab, "tab_Options_SpecLab", &["groupBox3"]),
];

/// The Designer roots of the Track page.
pub const TRACK_ROOTS: [&str; 6] = [
    "groupBox28",
    "gb_Options_Track_Serial",
    "gb_Options_Track_UDP",
    "gb_Options_Track_DDE",
    "gb_Options_Track_File",
    "gb_Options_Doppler",
];

/// The Designer roots of the CAT page.
pub const CAT_ROOTS: [&str; 4] = [
    "groupBox57",
    "gb_Options_CAT_RigType",
    "gb_Options_CAT_PortSettings",
    "gb_Options_CAT_OperatingInstructions",
];

/// The four engines a stored setting can name.
pub const CAT_ENGINES: [as_settings::CatEngine; 4] = [
    as_settings::CatEngine::None,
    as_settings::CatEngine::Rigctld,
    as_settings::CatEngine::Hamlib,
    as_settings::CatEngine::OmniRig,
];

/// The Designer roots of the Watchlist and Misc. pages and the page name.
pub const WATCHLIST_MISC: [(OptionsTab, &str, &[&str]); 2] = [
    (
        OptionsTab::Watchlist,
        "tab_Options_Watchlist",
        &[
            "groupBox50",
            "groupBox17",
            "btn_Options_Watchlist_Manage",
            "btn_Options_Watchlist_Clear",
        ],
    ),
    (
        OptionsTab::Misc,
        "tab_Options_Misc",
        &["label143", "groupBox15", "pb_Donate", "groupBox35"],
    ),
];

/// The directory buttons omitted by Decision 4 (D-038).
pub const OMITTED_DIRECTORY_BUTTONS: [&str; 2] = [
    "btn_Options_Open_LogDirectory",
    "btn_Options_Open_PluginDirectory",
];

/// The Designer controls of `tab_Options_Info`.
pub const INFO_CONTROLS: [&str; 19] = [
    "label105",
    "label30",
    "label45",
    "lbl_Options_Elevation_SRTM1",
    "label17",
    "lbl_Options_Elevation_SRTM3",
    "lbl_Options_Elevation_GLOBE",
    "lbl_Options_Spherical",
    "label51",
    "label25",
    "lbl_Options_Map",
    "label27",
    "label26",
    "label24",
    "label23",
    "lbl_Options_Version",
    "label20",
    "label19",
    "btn_Options_License",
];

/// The drawn rect of `name` (a `Container` or `Text` entry).
fn rect_of(t: &[Entry], name: &str) -> egui::Rect {
    t.iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("{name} not in trace"))
        .rect
}

/// The drawn container `name`.
fn container_of<'a>(t: &'a [Entry], name: &str) -> &'a Entry {
    t.iter()
        .find(|e| e.name == name && e.kind == Kind::Container)
        .unwrap_or_else(|| panic!("{name} container not in trace"))
}

/// `name` starts at its Designer location in its parent and is at least its Designer size.
fn assert_at_designer_location(reference: &super::model::Window, trace: &[Entry], name: &str) {
    let control = reference.controls.iter().find(|c| c.name == name).unwrap();
    let field = trace
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("missing {name}"));
    let parent = container_of(trace, &control.parent);
    let [x, y] = control.location.unwrap();
    let [w, h] = control.size.unwrap();
    assert_eq!(
        field.rect.min - parent.rect.min,
        egui::vec2(x as f32, y as f32),
        "{name}"
    );
    assert!(
        field.rect.width() >= w as f32 && field.rect.height() >= h as f32,
        "{name}"
    );
}

/// The General page matches the Designer.
pub fn assert_general(trace: &[Entry]) {
    assert_subtree("OptionsDlg", "tab_Options_General", None, trace);
}

/// The Stations groups match the Designer, and each field starts at its Designer location
/// with at least its Designer size.
pub fn assert_stations_groups(trace: &[Entry]) {
    for group in [
        "groupBox4",
        "groupBox5",
        "groupBox14",
        "groupBox16",
        "groupBox18",
        "groupBox44",
        "groupBox45",
        "groupBox46",
    ] {
        assert_subtree("OptionsDlg", group, None, trace);
    }
    let reference = super::load("OptionsDlg");
    for name in [
        "tb_Options_MyCall",
        "tb_Options_MyLoc",
        "tb_Options_MyLat",
        "tb_Options_MyLon",
        "tb_Options_MyElevation",
        "tb_Options_DXCall",
        "tb_Options_DXLoc",
        "tb_Options_DXLat",
        "tb_Options_DXLon",
        "tb_Options_DXElevation",
        "ud_Options_Locator_MaxLength",
        "tb_Options_Band",
        "tb_Options_MyAntennaHeight",
        "tb_Options_MyAntennaGain",
        "tb_Options_MyPower",
        "tb_Options_DXAntennaHeight",
        "tb_Options_DXAntennaGain",
        "tb_Options_DXPower",
    ] {
        let control = reference.controls.iter().find(|c| c.name == name).unwrap();
        let field = trace.iter().find(|e| e.name == name).unwrap();
        let parent = trace.iter().find(|e| e.name == control.parent).unwrap();
        let [x, y] = control.location.unwrap();
        let [w, h] = control.size.unwrap();
        assert_eq!(
            field.rect.min - parent.rect.min,
            egui::vec2(x as f32, y as f32),
            "{name}"
        );
        assert!(
            field.rect.width() >= w as f32 && field.rect.height() >= h as f32,
            "{name}"
        );
    }
}

/// The plane feeds group of the Planes page matches the Designer.
pub fn assert_plane_feeds_group(trace: &[Entry]) {
    assert_subtree("OptionsDlg", "groupBox6", None, trace);
}

/// The debug groups of the Planes page match the Designer, and their controls sit in their
/// Designer parent at their Designer location.
pub fn assert_debug_groups(trace: &[Entry]) {
    let reference = super::load("OptionsDlg");
    assert_subtree("OptionsDlg", "groupBox36", None, trace);
    assert_subtree("OptionsDlg", "groupBox48", None, trace);
    for name in [
        "groupBox36",
        "groupBox48",
        "cb_Options_TracePositions",
        "label33",
        "label22",
        "int32TextBox1",
        "cb_Options_Planes_ExtendedPlausibilityCheck_Enabled",
        "tb_Options_Planes_Interval",
        "cb_Options_Planes_LogErrors",
    ] {
        let control = reference.controls.iter().find(|c| c.name == name).unwrap();
        let field = trace
            .iter()
            .find(|e| e.name == name)
            .unwrap_or_else(|| panic!("missing {name}"));
        assert_eq!(field.path.last(), Some(&control.parent), "{name}");
        assert_at_designer_location(&reference, trace, name);
    }
}

/// The database maintenance groups of the Planes page match the Designer, each control at
/// its Designer location.
pub fn assert_database_maintenance_groups(trace: &[Entry]) {
    let reference = super::load("OptionsDlg");
    for group in ["groupBox40", "groupBox26"] {
        assert_subtree("OptionsDlg", group, None, trace);
        for control in reference
            .controls
            .iter()
            .filter(|c| c.name == group || c.parent == group)
        {
            let rect = rect_of(trace, &control.name);
            let [x, y] = control.location.unwrap();
            let [w, h] = control.size.unwrap();
            let parent = container_of(trace, &control.parent).rect;
            assert_eq!(
                rect.min - parent.min,
                egui::vec2(x as f32, y as f32),
                "{}",
                control.name
            );
            assert!(
                rect.width() >= w as f32 && rect.height() >= h as f32,
                "{}",
                control.name
            );
        }
    }
}

/// The overlay toggles and the Tracking Gauges group of the Map page match the Designer.
pub fn assert_map_overlay_toggles(trace: &[Entry]) {
    assert_subtree("OptionsDlg", "groupBox49", None, trace);
    assert_subtree("OptionsDlg", "groupBox22", None, trace);
    assert_designer_rects(
        "OptionsDlg",
        trace,
        &[
            "groupBox23",
            "cb_Options_Airports_Activate",
            "cb_Options_Locators_Activate",
            "cb_Options_Distances_Activated",
            "cb_Options_Watchlist_Activate",
            "cb_Options_Beamwidths_Activate",
            "groupBox49",
            "cb_Options_Map_SmallMarkers",
            "cb_Options_Map_LabelCalls",
            "groupBox22",
            "cb_Options_Gauges_Show",
            "label188",
            "ud_Options_Gauges_Width",
            "label198",
            "cb_Options_Gauges_ForeColor",
        ],
    );
}

/// The user-supplied overlay group of the Map page matches the Designer.
pub fn assert_overlay_group(trace: &[Entry]) {
    assert_subtree("OptionsDlg", "groupBox58", None, trace);
    assert_subtree("OptionsDlg", "groupBox23", None, trace);
    assert_designer_rects("OptionsDlg", trace, &OVERLAY_CONTROLS);
}

/// The Info Window group of the Map page matches the Designer.
pub fn assert_info_window(trace: &[Entry]) {
    assert_subtree("OptionsDlg", "groupBox7", None, trace);
    assert_designer_rects("OptionsDlg", trace, &INFO_WINDOW_CONTROLS);
    // `cb_Options_InfoWin_Speed` lies outside `groupBox7`'s Designer rect; it moves into
    // the detailed-mode column, below Squint.
    let speed = trace
        .iter()
        .find(|e| e.name == "cb_Options_InfoWin_Speed")
        .expect("Plane Speed in trace");
    assert_eq!(speed.text, "Plane Speed");
    assert_eq!(speed.path.last().map(String::as_str), Some("groupBox33"));
    let column = trace
        .iter()
        .find(|e| e.name == "groupBox33" && e.kind == Kind::Container)
        .unwrap()
        .rect;
    assert_eq!(speed.rect.min - column.min, egui::vec2(11.0, 115.0));
    assert!(
        column.contains_rect(speed.rect),
        "{:?} {column:?}",
        speed.rect
    );
}

/// The map and plane icon groups of the Map page match the Designer.
pub fn assert_map_icon_groups(trace: &[Entry]) {
    for group in ["groupBox2", "groupBox30"] {
        assert_subtree("OptionsDlg", group, None, trace);
    }
    assert_designer_rects(
        "OptionsDlg",
        trace,
        &[
            "groupBox2",
            "label61",
            "cb_Options_Map_Provider",
            "label148",
            "ud_Options_Map_Opacity",
            "cb_Options_Map_Preloader_Enabled",
            "label144",
            "ud_Options_Map_Preloader_MaxZoom",
            "label29",
            "tb_Options_Map_Update_Interval",
            "label97",
            "groupBox30",
            "label80",
            "tb_Options_Planes_IconSize_L",
            "label83",
            "tb_Options_Planes_IconSize_M",
            "label82",
            "tb_Options_Planes_IconSize_H",
            "label81",
            "tb_Options_Planes_IconSize_S",
            "label84",
        ],
    );
}

/// The position filter group of the Planes page matches the Designer.
pub fn assert_position_filter_group(trace: &[Entry]) {
    assert_subtree("OptionsDlg", "groupBox38", None, trace);
    assert_designer_rects(
        "OptionsDlg",
        trace,
        &[
            "groupBox38",
            "label5",
            "tb_Options_Planes_MinAlt",
            "label9",
            "label7",
            "tb_Options_Planes_MaxAlt",
            "label8",
            "label1",
            "tb_Options_Planes_Positions_TTL",
            "label2",
        ],
    );
}

/// The elevation model page `(tab, model, use group, description, info, map)` of
/// [`ELEVATION_PAGES`] matches the Designer; its map fills the Info group's client area.
pub fn assert_elevation_page(
    (_, m, use_group, description, info, map): (OptionsTab, &str, &str, &str, &str, &str),
    trace: &[Entry],
) {
    let reference = super::load("OptionsDlg");
    // The use group with both check boxes.
    assert_subtree("OptionsDlg", use_group, None, trace);
    assert_subtree("OptionsDlg", description, None, trace);
    // The Info group holds the map and, after it, the Rust-only coverage button
    // (allowlisted extra).
    assert_subtree("OptionsDlg", info, None, trace);
    let copyright = format!("btn_Options_{m}_Copyright");
    assert_subtree("OptionsDlg", &copyright, None, trace);
    let check = format!("cb_Options_Elevation_{m}");
    let keep = format!("cb_Options_Elevation_{m}_EnableCache");
    let mut names: Vec<String> = vec![
        use_group.into(),
        check,
        keep,
        description.into(),
        info.into(),
        copyright,
    ];
    names.extend(
        reference
            .controls
            .iter()
            .filter(|c| c.parent == description)
            .map(|c| c.name.clone()),
    );
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    assert_designer_rects("OptionsDlg", trace, &names);
    // The map is docked Fill in the Info group: it fills the group's client area.
    let group = container_of(trace, info).rect;
    let map_rect = rect_of(trace, map);
    let control = reference.controls.iter().find(|c| c.name == map).unwrap();
    let [x, y] = control.location.unwrap();
    let [w, h] = control.size.unwrap();
    assert_eq!(
        map_rect.min - group.min,
        egui::vec2(x as f32, y as f32),
        "{map}"
    );
    assert!(
        map_rect.width() >= w as f32 && map_rect.height() >= h as f32,
        "{map} {map_rect:?} smaller than {w}x{h}"
    );
}

/// The Designer groups of the Database page match the Designer.
pub fn assert_database_groups(trace: &[Entry]) {
    assert_roots_match_designer(&DATABASE_GROUPS, trace, |_| true);
}

/// The Import group of the Database page matches the Designer.
pub fn assert_import_group(trace: &[Entry]) {
    assert_subtree("OptionsDlg", "groupBox27", None, trace);
    assert_designer_rects(
        "OptionsDlg",
        trace,
        &["groupBox27", "label108", "btn_Options_Import_Callsigns"],
    );
}

/// The Path Options group matches the Designer.
pub fn assert_path_group(trace: &[Entry]) {
    let names = assert_roots_match_designer(&["groupBox1"], trace, |_| true);
    assert_eq!(names.len(), 11, "{names:?}");
}

/// Whether a Watchlist or Misc. control is drawn at its Designer rect: the picture boxes are
/// images without text, empty space (D-007, D-039), and the directory buttons are omitted
/// (D-038).
pub fn watchlist_misc_drawn(c: &Control) -> bool {
    (c.kind != "PictureBox" || c.name == "pb_Donate")
        && !OMITTED_DIRECTORY_BUTTONS.contains(&c.name.as_str())
}

/// The subtrees of `roots` match the Designer, and the roots and their children that `keep`
/// accepts are drawn at their Designer rects; the names of those controls.
pub fn assert_roots_match_designer(
    roots: &[&str],
    trace: &[Entry],
    keep: impl Fn(&Control) -> bool,
) -> Vec<String> {
    let reference = super::load("OptionsDlg");
    for root in roots {
        assert_subtree("OptionsDlg", root, None, trace);
    }
    let names: Vec<String> = reference
        .controls
        .iter()
        .filter(|c| roots.contains(&c.name.as_str()) || roots.contains(&c.parent.as_str()))
        .filter(|c| keep(c))
        .map(|c| c.name.clone())
        .collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    assert_designer_rects("OptionsDlg", trace, &refs);
    names
}

/// The Designer roots of `tab` in a `(tab, page, roots)` table.
fn roots_of(
    table: &[(OptionsTab, &str, &'static [&'static str])],
    tab: OptionsTab,
) -> &'static [&'static str] {
    table
        .iter()
        .find(|(t, ..)| *t == tab)
        .map(|(.., roots)| *roots)
        .expect("the page is in the table")
}

/// Every Designer check of the page tests for `tab` on `trace`, the trace of that page alone
/// (the dialog's own entries, from its `$this` on).
pub fn assert_page_matches_designer(tab: OptionsTab, trace: &[Entry]) {
    match tab {
        OptionsTab::General => assert_general(trace),
        OptionsTab::Database => {
            assert_database_groups(trace);
            assert_import_group(trace);
        }
        OptionsTab::Stations => assert_stations_groups(trace),
        OptionsTab::Map => {
            assert_map_overlay_toggles(trace);
            assert_overlay_group(trace);
            assert_info_window(trace);
            assert_map_icon_groups(trace);
        }
        OptionsTab::Globe
        | OptionsTab::Srtm3
        | OptionsTab::Srtm1
        | OptionsTab::Aster3
        | OptionsTab::Aster1 => {
            let page = ELEVATION_PAGES
                .into_iter()
                .find(|p| p.0 == tab)
                .expect("an elevation page");
            assert_elevation_page(page, trace);
        }
        OptionsTab::Path => assert_path_group(trace),
        OptionsTab::Planes => {
            assert_plane_feeds_group(trace);
            assert_debug_groups(trace);
            assert_database_maintenance_groups(trace);
            assert_position_filter_group(trace);
        }
        OptionsTab::Alarm | OptionsTab::Network | OptionsTab::SpecLab => {
            assert_roots_match_designer(roots_of(&ALARM_NETWORK_SPECTRUM, tab), trace, |_| true);
        }
        OptionsTab::Track => {
            assert_roots_match_designer(&TRACK_ROOTS, trace, |_| true);
        }
        OptionsTab::Cat => {
            assert_roots_match_designer(&CAT_ROOTS, trace, |_| true);
        }
        OptionsTab::Watchlist | OptionsTab::Misc => {
            assert_roots_match_designer(
                roots_of(&WATCHLIST_MISC, tab),
                trace,
                watchlist_misc_drawn,
            );
        }
        OptionsTab::Info => assert_designer_rects("OptionsDlg", trace, &INFO_CONTROLS),
    }
}
