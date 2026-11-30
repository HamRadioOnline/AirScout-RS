//! The five per-model elevation pages (`tab_Options_GLOBE`, `tab_Options_SRTM3`,
//! `tab_Options_SRTM1`, `tab_Options_ASTER3`, `tba_Option_ASTER1`): the `Use Elevation Model`
//! group with the model and keep-tiles check boxes, the model description group, the copyright
//! button and the Info group with the coverage map, all at their Designer rects.

use super::coverage::{CoverageAction, CoverageView};
use super::fields::{fitted_checkbox, small_label};
use crate::tiles::MapTiles;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::widgets;
use as_elevation::ElevationModel;
use as_settings::{ElevationEnabled, Settings};
use eframe::egui::Ui;

/// A button of the tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElevationAction {
    /// The model's copyright text (`ElevationCopyrightDlg`).
    Copyright(ElevationModel),
    /// "Show coverage" on the model's map: load its catalogue again. Entering the tab loads it
    /// too while "Download missing elevation data" is on, as the C# does (D-028).
    Coverage(ElevationModel),
}

/// A Designer control: name, location and size.
type Placed = (&'static str, [i32; 2], [i32; 2]);

/// The Designer layout of one model page.
struct Page {
    /// `Use Elevation Model` group, the model check box in it and the location of its
    /// `_EnableCache` check box (all 179×17).
    group: Placed,
    check: ([i32; 2], [i32; 2]),
    keep_at: [i32; 2],
    /// The description group, its title and its labels (`\r\n` normalised to `\n`).
    description: Placed,
    description_title: &'static str,
    labels: &'static [(&'static str, &'static str, [i32; 2], [i32; 2])],
    /// Location of the copyright button (all 116×64).
    button_at: [i32; 2],
    /// The Info group and the location and size of the map docked Fill in it.
    info: Placed,
    map: ([i32; 2], [i32; 2]),
}

const GLOBE_LABELS: &[(&str, &str, [i32; 2], [i32; 2])] = &[
    (
        "label98",
        "A 30 arcsec (1km) grided elevation model.\nCoverage: 90°S ... 90°N; 180°W ... 180°E",
        [44, 17],
        [205, 26],
    ),
    (
        "label99",
        "Recommed for basic usage: Fast calculation, low precision",
        [14, 47],
        [283, 13],
    ),
];

const SRTM3_LABELS: &[(&str, &str, [i32; 2], [i32; 2])] = &[
    (
        "label110",
        "A 3 arcsec (90m) grided elevation model.\nCoverage: 58°S ... 60°N; 180°W ... 180°E",
        [44, 17],
        [204, 26],
    ),
    (
        "label100",
        "Needs more performanc. fast calculation, good precision",
        [14, 47],
        [272, 13],
    ),
];

const SRTM1_LABELS: &[(&str, &str, [i32; 2], [i32; 2])] = &[
    (
        "label112",
        "A 1 arcsec (30m) grided elevation model.\nCoverage: 58°S ... 60°N; 180°W ... 180°E",
        [44, 17],
        [204, 26],
    ),
    (
        "label111",
        "Best performanc. slow calculation, excellent precision",
        [14, 47],
        [258, 13],
    ),
];

const ASTER3_LABELS: &[(&str, &str, [i32; 2], [i32; 2])] = &[(
    "label146",
    "A 3 arcsec (90m) grided elevation model.\nCoverage: 83°S ... 83°N; 180°W ... 180°E",
    [39, 35],
    [204, 26],
)];

const ASTER1_LABELS: &[(&str, &str, [i32; 2], [i32; 2])] = &[(
    "label145",
    "A 1 arcsec (30m) grided elevation model.\nCoverage: 83°S ... 83°N; 180°W ... 180°E",
    [39, 35],
    [204, 26],
)];

fn page(model: ElevationModel) -> Page {
    match model {
        ElevationModel::Srtm3 => Page {
            group: ("groupBox8", [3, 11], [194, 69]),
            check: ([6, 19], [155, 17]),
            keep_at: [6, 42],
            description: ("groupBox42", [216, 11], [312, 69]),
            description_title: "(S)huttle (R)adar (T)opography (M)ission 3 arscec",
            labels: SRTM3_LABELS,
            button_at: [534, 16],
            info: ("groupBox9", [3, 86], [650, 368]),
            map: ([3, 16], [644, 349]),
        },
        ElevationModel::Srtm1 => Page {
            group: ("groupBox12", [12, 15], [191, 69]),
            check: ([6, 19], [155, 17]),
            keep_at: [6, 42],
            description: ("groupBox43", [217, 15], [312, 69]),
            description_title: "(S)huttle (R)adar (T)opography (M)ission 1 arscec",
            labels: SRTM1_LABELS,
            button_at: [535, 20],
            info: ("groupBox13", [12, 90], [642, 358]),
            map: ([3, 16], [636, 339]),
        },
        ElevationModel::Aster3 => Page {
            group: ("groupBox53", [3, 11], [194, 69]),
            check: ([6, 19], [160, 17]),
            keep_at: [6, 42],
            description: ("groupBox51", [216, 11], [312, 69]),
            description_title:
                "(A)dvanced (S)paceborn (Thermal (E)mission and (R)eflection Radiometer 3 arscec",
            labels: ASTER3_LABELS,
            button_at: [534, 16],
            info: ("groupBox52", [3, 86], [650, 368]),
            map: ([3, 16], [644, 349]),
        },
        ElevationModel::Aster1 => Page {
            group: ("groupBox56", [3, 11], [194, 69]),
            check: ([6, 19], [160, 17]),
            keep_at: [6, 42],
            description: ("groupBox54", [216, 11], [312, 69]),
            description_title:
                "(A)dvanced (S)paceborn (Thermal (E)mission and (R)eflection Radiometer 1 arscec",
            labels: ASTER1_LABELS,
            button_at: [534, 16],
            info: ("groupBox55", [3, 86], [650, 368]),
            map: ([3, 16], [644, 349]),
        },
        ElevationModel::Globe | ElevationModel::None => Page {
            group: ("groupBox10", [3, 9], [202, 69]),
            check: ([12, 19], [154, 17]),
            keep_at: [12, 42],
            description: ("groupBox41", [211, 9], [312, 69]),
            description_title: "(G)lobal (L)and (O)ne-km (B)ase (E)levation Project",
            labels: GLOBE_LABELS,
            button_at: [529, 14],
            info: ("groupBox11", [8, 84], [640, 367]),
            map: ([3, 16], [634, 348]),
        },
    }
}

fn enabled_mut(s: &mut Settings, model: ElevationModel) -> &mut bool {
    model_flag(&mut s.elevation_enabled, model)
}

/// The flag of `model` in `e` (GLOBE for `None`).
fn model_flag(e: &mut ElevationEnabled, model: ElevationModel) -> &mut bool {
    match model {
        ElevationModel::Srtm3 => &mut e.srtm3,
        ElevationModel::Srtm1 => &mut e.srtm1,
        ElevationModel::Aster3 => &mut e.aster3,
        ElevationModel::Aster1 => &mut e.aster1,
        ElevationModel::Globe | ElevationModel::None => &mut e.globe,
    }
}

/// The page of `model` with its coverage map `view` (tiles from `source`); the button that was
/// clicked.
pub fn show(
    ui: &mut Ui,
    s: &mut Settings,
    model: ElevationModel,
    view: &mut CoverageView,
    source: &MapTiles,
) -> Option<ElevationAction> {
    let body = ui.max_rect();
    let p = page(model);
    let name = model.dir_name();
    let mut action = None;
    view.ensure(model);

    let (group_name, at, size) = p.group;
    let group = designer_rect(body, at, size);
    widgets::group_box(ui, group_name, "Use Elevation Model", group, |ui| {
        // One line each, left-aligned, in the small font where the body font would leave the
        // group (the egui font is wider than the Designer font).
        fitted_checkbox(
            ui,
            &format!("cb_Options_Elevation_{name}"),
            &format!("Use {name} elevation data"),
            enabled_mut(s, model),
            designer_rect(group, p.check.0, p.check.1),
            group,
        );
        fitted_checkbox(
            ui,
            &format!("cb_Options_Elevation_{name}_EnableCache"),
            "Keep downloaded elevation tiles",
            model_flag(&mut s.elevation_keep_tiles, model),
            designer_rect(group, p.keep_at, [179, 17]),
            group,
        );
    });

    let (description_name, at, size) = p.description;
    let description = designer_rect(body, at, size);
    widgets::group_box(
        ui,
        description_name,
        p.description_title,
        description,
        |ui| {
            for &(label, text, at, size) in p.labels {
                small_label(ui, label, text, designer_rect(description, at, size));
            }
        },
    );

    let button = designer_rect(body, p.button_at, [116, 64]);
    if widgets::button(
        ui,
        &format!("btn_Options_{name}_Copyright"),
        "Licence/Copyright \nInformation",
        button,
    )
    .clicked()
    {
        action = Some(ElevationAction::Copyright(model));
    }

    let (info_name, at, size) = p.info;
    let info = designer_rect(body, at, size);
    let load = widgets::group_box(ui, info_name, "Info", info, |ui| {
        let map = designer_rect(info, p.map.0, p.map.1);
        view.show_inline(
            ui,
            map,
            s,
            source,
            &format!("gm_Options_{name}"),
            &format!("btn_Options_{name}_ShowCoverage"),
        )
    });
    if load == Some(CoverageAction::Load) {
        action = Some(ElevationAction::Coverage(model));
    }
    ui.advance_cursor_after_rect(group.union(description).union(button).union(info));
    action
}

/// The status-strip warning while no model is enabled.
pub fn warning(s: &Settings) -> Option<&'static str> {
    let e = &s.elevation_enabled;
    ElevationModel::ALL
        .iter()
        .all(|&m| !e.is_enabled(m))
        .then_some("No elevation model enabled: paths are computed without terrain.")
}
