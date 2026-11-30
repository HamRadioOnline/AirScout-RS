//! Database tab (`tab_Options_Database`): the Info box with a row per database (file, size,
//! maintenance), the background update settings, the callsign import, the quick maintenance
//! commands and the Rust-only "Further Databases" group, all at their Designer rects.

use super::fields::{
    fitted_checkbox, read_only_text, small_wrapped_label, text_field, whole_number,
};
use super::tmp_file::TmpFileKind;
use crate::maintenance::{shorten_path, DbId};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use as_elevation::ElevationModel::{Aster1, Aster3, Globe, Srtm1, Srtm3};
use as_settings::Settings;
use eframe::egui::{self, CursorIcon, Rect, RichText, Sense, Ui};
use std::path::{Path, PathBuf};

/// What a button of the Database tab asks for; the app does it (and asks first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaintAction {
    DeleteElevationPaths,
    DeletePropagationPaths,
    DeleteMapTiles,
    DeleteStation,
    Maintenance(DbId),
}

/// What the user did on the Database tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DatabaseAction {
    Maint(MaintAction),
    /// A file name was clicked: open this directory (`OptionsDlg.cs:476-520`).
    OpenDir(PathBuf),
    /// "Select File" of the callsign import: open the file picker.
    SelectImportFile,
}

/// The callsign TXT file behind `btn_Options_Import_Callsigns`: `Dlg.Title` and
/// `Dlg.DefaultExt = ".txt"` (`OptionsDlg.cs:3275-3279`).
pub(super) const IMPORT_FILE: TmpFileKind = TmpFileKind::new(
    "options_import_callsigns",
    "Import Callsign Database as TXT-File",
    "TXT file",
    &["txt"],
);

/// A Designer control: name, location and size.
type Placed = (&'static str, [i32; 2], [i32; 2]);

/// One database row: caption, file name (180×21), "Size:", size box (50×20), "MB" and the
/// maintenance button (147×23).
struct Row {
    db: DbId,
    caption: Placed,
    caption_text: &'static str,
    file: (&'static str, [i32; 2]),
    size_label: Placed,
    size: (&'static str, [i32; 2]),
    mb: Placed,
    button: (&'static str, [i32; 2]),
    /// The file name opens the directory on click (the two ASTER labels have no C# handler).
    opens: bool,
}

/// The rows of `gb_Options_Database_Info` (`OptionsDlg.Designer.cs`), in `DbId::options_rows`
/// order.
const INFO_ROWS: [Row; 11] = [
    Row {
        db: DbId::Stations,
        caption: ("label49", [6, 36], [82, 13]),
        caption_text: "Station Data:",
        file: ("lbl_Options_ScoutBase_Database_FileName", [167, 32]),
        size_label: ("label50", [354, 36], [30, 13]),
        size: ("tb_Options_ScoutBase_Database_FileSize", [390, 33]),
        mb: ("label73", [446, 36], [23, 13]),
        button: ("btn_Options_ScoutBase_Database_Maintenance", [485, 31]),
        opens: true,
    },
    Row {
        db: DbId::Aircraft,
        caption: ("label103", [6, 59], [83, 13]),
        caption_text: "Aircraft Data:",
        file: ("lbl_Options_AirScout_Database_FileName", [168, 55]),
        size_label: ("label102", [354, 59], [30, 13]),
        size: ("tb_Options_AirScout_Database_FileSize", [390, 56]),
        mb: ("label101", [446, 59], [23, 13]),
        button: ("btn_Options_AirScout_Database_Maintenance", [485, 54]),
        opens: true,
    },
    Row {
        db: DbId::Propagation(Globe),
        caption: ("label109", [6, 82], [155, 13]),
        caption_text: "GLOBE Propagation Data:",
        file: ("lbl_Options_Propagation_GLOBE_Database_FileName", [167, 78]),
        size_label: ("label133", [354, 82], [30, 13]),
        size: ("tb_Options_Propagation_GLOBE_Database_FileSize", [390, 79]),
        mb: ("label132", [446, 82], [23, 13]),
        button: (
            "btn_Options_Propagation_GLOBE_Database_Maintenance",
            [485, 77],
        ),
        opens: true,
    },
    Row {
        db: DbId::Propagation(Srtm3),
        caption: ("label135", [6, 105], [156, 13]),
        caption_text: "SRTM3 Propagation Data:",
        file: (
            "lbl_Options_Propagation_SRTM3_Database_FileName",
            [168, 101],
        ),
        size_label: ("label134", [354, 105], [30, 13]),
        size: ("tb_Options_Propagation_SRTM3_Database_FileSize", [390, 102]),
        mb: ("label46", [446, 105], [23, 13]),
        button: (
            "btn_Options_Propagation_SRTM3_Database_Maintenance",
            [485, 100],
        ),
        opens: true,
    },
    Row {
        db: DbId::Propagation(Srtm1),
        caption: ("label138", [6, 128], [156, 13]),
        caption_text: "SRTM1 Propagation Data:",
        file: (
            "lbl_Options_Propagation_SRTM1_Database_FileName",
            [168, 124],
        ),
        size_label: ("label137", [354, 128], [30, 13]),
        size: ("tb_Options_Propagation_SRTM1_Database_FileSize", [390, 125]),
        mb: ("label136", [446, 128], [23, 13]),
        button: (
            "btn_Options_Propagation_SRTM1_Database_Maintenance",
            [485, 123],
        ),
        opens: true,
    },
    Row {
        db: DbId::Elevation(Globe),
        caption: ("label114", [6, 151], [140, 13]),
        caption_text: "GLOBE Elevation Data;",
        file: ("lbl_Options_Elevation_GLOBE_Database_FileName", [168, 147]),
        size_label: ("label113", [354, 151], [30, 13]),
        size: ("tb_Options_Elevation_GLOBE_Database_FileSize", [390, 148]),
        mb: ("label16", [446, 151], [23, 13]),
        button: (
            "btn_Options_Elevation_GLOBE_Database_Maintenance",
            [485, 146],
        ),
        opens: true,
    },
    Row {
        db: DbId::Elevation(Srtm3),
        caption: ("label117", [6, 174], [141, 13]),
        caption_text: "SRTM3 Elevation Data:",
        file: ("lbl_Options_Elevation_SRTM3_Database_FileName", [168, 170]),
        size_label: ("label116", [354, 174], [30, 13]),
        size: ("tb_Options_Elevation_SRTM3_Database_FileSize", [390, 171]),
        mb: ("label115", [446, 174], [23, 13]),
        button: (
            "btn_Options_Elevation_SRTM3_Database_Maintenance",
            [485, 169],
        ),
        opens: true,
    },
    Row {
        db: DbId::Elevation(Srtm1),
        caption: ("label120", [6, 197], [141, 13]),
        caption_text: "SRTM1 Elevation Data:",
        file: ("lbl_Options_Elevation_SRTM1_Database_FileName", [168, 194]),
        size_label: ("label119", [354, 197], [30, 13]),
        size: ("tb_Options_Elevation_SRTM1_Database_FileSize", [390, 194]),
        mb: ("label118", [446, 197], [23, 13]),
        button: (
            "btn_Options_Elevation_SRTM1_Database_Maintenance",
            [485, 192],
        ),
        opens: true,
    },
    Row {
        db: DbId::Elevation(Aster3),
        caption: ("label203", [6, 221], [147, 13]),
        caption_text: "ASTER3 Elevation Data:",
        file: ("lbl_Options_Elevation_ASTER3_Database_FileName", [168, 218]),
        size_label: ("label202", [354, 221], [30, 13]),
        size: ("tb_Options_Elevation_ASTER3_Database_FileSize", [390, 218]),
        mb: ("label201", [446, 221], [23, 13]),
        button: (
            "btn_Options_Elevation_ASTER3_Database_Maintenance",
            [485, 216],
        ),
        opens: false,
    },
    Row {
        db: DbId::Elevation(Aster1),
        caption: ("label207", [6, 244], [147, 13]),
        caption_text: "ASTER1 Elevation Data:",
        file: ("lbl_Options_Elevation_ASTER1_Database_FileName", [168, 241]),
        size_label: ("label206", [354, 244], [30, 13]),
        size: ("tb_Options_Elevation_ASTER1_Database_FileSize", [390, 241]),
        mb: ("label205", [445, 244], [23, 13]),
        button: (
            "btn_Options_Elevation_ASTER1_Database_Maintenance",
            [485, 239],
        ),
        opens: false,
    },
    // Decision 5: the C# button has no Click handler; here it opens the tile store's
    // maintenance like its siblings.
    Row {
        db: DbId::MapTiles,
        caption: ("label142", [6, 267], [66, 13]),
        caption_text: "Map Data:",
        file: ("lbl_Options_Map_Database_FileName", [168, 264]),
        size_label: ("label140", [354, 267], [30, 13]),
        size: ("tb_Options_Map_Database_FileSize", [390, 264]),
        mb: ("label38", [446, 267], [23, 13]),
        button: ("btn_Options_Map_Database_Maintenance", [485, 262]),
        opens: true,
    },
];

/// The Rust-only rows of `gb_Options_Database_Further` (Decision 6): the Info row layout,
/// one row every 23 pt from the top of the group.
const FURTHER_ROWS: [Row; 4] = [
    further_row(
        0,
        DbId::Positions,
        "Aircraft Position Data:",
        [
            "lbl_Options_AircraftPositions_Database_Caption",
            "lbl_Options_AircraftPositions_Database_FileName",
            "lbl_Options_AircraftPositions_Database_SizeCaption",
            "tb_Options_AircraftPositions_Database_FileSize",
            "lbl_Options_AircraftPositions_Database_MB",
            "btn_Options_AircraftPositions_Database_Maintenance",
        ],
    ),
    further_row(
        1,
        DbId::Signals,
        "Signal Data:",
        [
            "lbl_Options_Signals_Database_Caption",
            "lbl_Options_Signals_Database_FileName",
            "lbl_Options_Signals_Database_SizeCaption",
            "tb_Options_Signals_Database_FileSize",
            "lbl_Options_Signals_Database_MB",
            "btn_Options_Signals_Database_Maintenance",
        ],
    ),
    further_row(
        2,
        DbId::Propagation(Aster3),
        "ASTER3 Propagation Data:",
        [
            "lbl_Options_Propagation_ASTER3_Database_Caption",
            "lbl_Options_Propagation_ASTER3_Database_FileName",
            "lbl_Options_Propagation_ASTER3_Database_SizeCaption",
            "tb_Options_Propagation_ASTER3_Database_FileSize",
            "lbl_Options_Propagation_ASTER3_Database_MB",
            "btn_Options_Propagation_ASTER3_Database_Maintenance",
        ],
    ),
    further_row(
        3,
        DbId::Propagation(Aster1),
        "ASTER1 Propagation Data:",
        [
            "lbl_Options_Propagation_ASTER1_Database_Caption",
            "lbl_Options_Propagation_ASTER1_Database_FileName",
            "lbl_Options_Propagation_ASTER1_Database_SizeCaption",
            "tb_Options_Propagation_ASTER1_Database_FileSize",
            "lbl_Options_Propagation_ASTER1_Database_MB",
            "btn_Options_Propagation_ASTER1_Database_Maintenance",
        ],
    ),
];

/// Row `i` of the Further group, placed like an Info row whose file name is at `y`.
const fn further_row(
    i: i32,
    db: DbId,
    caption_text: &'static str,
    [caption, file, size_label, size, mb, button]: [&'static str; 6],
) -> Row {
    let y = 20 + 23 * i;
    Row {
        db,
        caption: (caption, [6, y + 4], [156, 13]),
        caption_text,
        file: (file, [168, y]),
        size_label: (size_label, [354, y + 4], [30, 13]),
        size: (size, [390, y + 1]),
        mb: (mb, [446, y + 4], [23, 13]),
        button: (button, [485, y - 1]),
        opens: true,
    }
}

/// The Rust-only group below the Designer groups (Decision 6).
const FURTHER: Placed = ("gb_Options_Database_Further", [15, 478], [650, 167]);

/// The tooltip of a file name (`OptionsDlg.cs:321-331`).
const FILE_HINT: &str = "Click here to open database location in Explorer window.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum UpdateMode {
    Never,
    OnStartup,
    Periodically,
}

/// The page. `sizes` holds the file and size [MB] of each database (`Sizes` job); `enabled` is
/// false while playing or while a job runs: the buttons that act are disabled then (#155).
/// `importing` is true while a callsign import runs: its button is disabled then.
pub(super) fn show(
    ui: &mut Ui,
    s: &mut Settings,
    sizes: &[(DbId, String, f64)],
    enabled: bool,
    importing: bool,
) -> Option<DatabaseAction> {
    let body = ui.max_rect();
    let mut action = None;

    let info = designer_rect(body, [15, 6], [650, 324]);
    widgets::group_box(ui, "gb_Options_Database_Info", "Info", info, |ui| {
        widgets::label(
            ui,
            "label104",
            "This box is showing general info about the SQLite databases used by AirScout.",
            designer_rect(info, [60, 10], [472, 16]),
        );
        for row in &INFO_ROWS {
            if let Some(a) = draw_row(ui, info, row, sizes, enabled) {
                action = Some(a);
            }
        }
        // Decision 6: the total of every listed database, the Further rows included.
        let total: f64 = sizes.iter().map(|(_, _, mb)| mb).sum();
        widgets::label(
            ui,
            "label139",
            "total:",
            designer_rect(info, [345, 300], [36, 13]),
        );
        widgets::label(
            ui,
            "lbl_Options_Database_TotalSize",
            &format!("{total:.0}"),
            designer_rect(info, [401, 300], [25, 13]),
        );
        widgets::label(
            ui,
            "label141",
            "MB",
            designer_rect(info, [444, 300], [25, 13]),
        );
    });

    let settings = designer_rect(body, [15, 336], [348, 136]);
    widgets::group_box(
        ui,
        "gb_Options_Database_Settings",
        "Background Update and Pre-Calculation Settings",
        settings,
        |ui| update_settings(ui, s, settings),
    );

    // `groupBox27`: the import writes at once, like the C# (Decision 7).
    let import = designer_rect(body, [375, 336], [290, 51]);
    widgets::group_box(ui, "groupBox27", "Import", import, |ui| {
        small_wrapped_label(
            ui,
            "label108",
            "Import Callsign Database from previous versions:",
            designer_rect(import, [27, 17], [129, 28]),
        );
        if button(
            ui,
            "btn_Options_Import_Callsigns",
            "Select File",
            designer_rect(import, [186, 17], [85, 27]),
            import.right() - 6.0,
            enabled && !importing,
        ) {
            action = Some(DatabaseAction::SelectImportFile);
        }
    });

    let quick = designer_rect(body, [372, 393], [293, 79]);
    widgets::group_box(
        ui,
        "groupBox47",
        "Quick Maintenance Commands",
        quick,
        |ui| {
            for (name, text, at, size, a) in [
                (
                    "btn_Options_DeleteAllElevationPaths",
                    "Delete All Elevation Paths",
                    [6, 19],
                    [153, 23],
                    MaintAction::DeleteElevationPaths,
                ),
                (
                    "btn_Options_DeleteAllPropagationPaths",
                    "Delete All Propagation Paths",
                    [6, 48],
                    [153, 23],
                    MaintAction::DeletePropagationPaths,
                ),
                (
                    "btn_DeleteAllMapTiles",
                    "Delete All Map Tiles",
                    [165, 19],
                    [122, 23],
                    MaintAction::DeleteMapTiles,
                ),
                (
                    "btn_DeleteSingleStation",
                    "Delete Single Station",
                    [165, 48],
                    [122, 23],
                    MaintAction::DeleteStation,
                ),
            ] {
                // The left column ends where the right one starts (6 pt apart); the right
                // column may grow to the group's edge.
                let rect = designer_rect(quick, at, size);
                let max_right = if at[0] < 165 {
                    quick.left() + 159.0
                } else {
                    quick.right() - 6.0
                };
                if button(ui, name, text, rect, max_right, enabled) {
                    action = Some(DatabaseAction::Maint(a));
                }
            }
        },
    );

    // Rust-only controls after the original ones (Decision 6).
    let (name, at, size) = FURTHER;
    let further = designer_rect(body, at, size);
    widgets::group_box(ui, name, "Further Databases", further, |ui| {
        for row in &FURTHER_ROWS {
            if let Some(a) = draw_row(ui, further, row, sizes, enabled) {
                action = Some(a);
            }
        }
        fitted_checkbox(
            ui,
            "cb_Options_Elevation_Download",
            "Download missing elevation data",
            &mut s.gui.elevation_download,
            designer_rect(further, [6, 116], [250, 17]),
            further,
        );
        let caption = widgets::label(
            ui,
            "lbl_Options_Elevation_BaseURL",
            "Base URL:",
            designer_rect(further, [6, 142], [60, 13]),
        );
        text_field(
            ui,
            "tb_Options_Elevation_BaseURL",
            &mut s.gui.elevation_base_url,
            designer_rect(further, [168, 139], [464, 20]),
        )
        .labelled_by(caption.id);
    });

    ui.advance_cursor_after_rect(
        info.union(settings)
            .union(import)
            .union(quick)
            .union(further),
    );
    action
}

/// The radios, the period and the pre-calculation switch (`OptionsDlg.cs:340-376`).
fn update_settings(ui: &mut Ui, s: &mut Settings, group: Rect) {
    let b = &mut s.background;
    let mut mode = if b.update_periodically {
        UpdateMode::Periodically
    } else if b.update_on_startup {
        UpdateMode::OnStartup
    } else {
        UpdateMode::Never
    };
    for (name, text, at, size, m) in [
        (
            "rb_Options_Database_Update_Never",
            "Never",
            [22, 25],
            [54, 17],
            UpdateMode::Never,
        ),
        (
            "rb_Options_Database_Update_OnStartup",
            "On Program Startup",
            [22, 48],
            [118, 17],
            UpdateMode::OnStartup,
        ),
        (
            "rb_Options_Database_Update_Periodically",
            "Periodically",
            [22, 71],
            [78, 17],
            UpdateMode::Periodically,
        ),
    ] {
        if widgets::radio(ui, name, text, mode == m, designer_rect(group, at, size)).clicked() {
            mode = m;
        }
    }
    // Written only when the user picked another radio: a stored pair of flags that the radios
    // cannot show (both set) stays as it is.
    let shown = if b.update_periodically {
        UpdateMode::Periodically
    } else if b.update_on_startup {
        UpdateMode::OnStartup
    } else {
        UpdateMode::Never
    };
    if mode != shown {
        b.update_on_startup = mode == UpdateMode::OnStartup;
        b.update_periodically = mode == UpdateMode::Periodically;
    }
    let caption = widgets::label(
        ui,
        "label47",
        "Update interval [min]:",
        designer_rect(group, [165, 73], [107, 13]),
    );
    // `ud_Options_Database_Update_Period`: 1..6000 (`Designer.cs:6415-6424`), enabled only for
    // "Periodically" (`OptionsDlg.cs:345-348`).
    let field = designer_rect(group, [278, 71], [39, 20]);
    ui.add_enabled_ui(b.update_periodically, |ui| {
        whole_number(
            ui,
            "ud_Options_Database_Update_Period",
            &mut b.update_period_min,
            1..=6000,
            field,
        )
        .labelled_by(caption.id);
    });
    fitted_checkbox(
        ui,
        "cb_Options_Background_Calculations_Enable",
        "Enable Background Pre-Calculations for paths/horizons etc.",
        &mut b.calculations_enable,
        designer_rect(group, [22, 97], [308, 17]),
        group,
    );
}

/// A push button at `rect`, disabled unless `enabled`; true when clicked. Its text stays on one
/// line: the button grows to the right up to `max_right` for the body font, else the text takes
/// the small font (the egui font is wider than the Designer font).
fn button(ui: &mut Ui, name: &str, text: &str, rect: Rect, max_right: f32, enabled: bool) -> bool {
    trace::record(ui, name, Kind::Text, text, rect);
    let padding = 2.0 * ui.spacing().button_padding.x;
    let width = |style: egui::TextStyle| {
        let font = style.resolve(ui.style());
        ui.painter()
            .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
            .size()
            .x
            + padding
    };
    let body = width(egui::TextStyle::Body);
    let (text, width) = if body <= max_right - rect.left() {
        (RichText::new(text), body)
    } else {
        (RichText::new(text).small(), width(egui::TextStyle::Small))
    };
    let rect = Rect::from_min_size(rect.min, egui::vec2(rect.width().max(width), rect.height()));
    ui.add_enabled_ui(enabled, |ui| {
        ui.put(
            rect,
            egui::Button::new(text).wrap_mode(egui::TextWrapMode::Extend),
        )
        .clicked()
    })
    .inner
}

/// One database row in `group`; the clicked file name or button.
fn draw_row(
    ui: &mut Ui,
    group: Rect,
    row: &Row,
    sizes: &[(DbId, String, f64)],
    enabled: bool,
) -> Option<DatabaseAction> {
    let found = sizes.iter().find(|(db, _, _)| *db == row.db);
    let path = found.map(|(_, p, _)| p.as_str());
    let mut action = None;

    let (name, at, size) = row.caption;
    let caption = widgets::label(ui, name, row.caption_text, designer_rect(group, at, size));

    let (name, at) = row.file;
    if let Some(dir) = file_name(
        ui,
        name,
        path,
        designer_rect(group, at, [180, 21]),
        row.opens,
    ) {
        action = Some(DatabaseAction::OpenDir(dir));
    }

    let (name, at, size) = row.size_label;
    widgets::label(ui, name, "Size:", designer_rect(group, at, size));
    let (name, at) = row.size;
    let mb = found.map_or(String::new(), |(_, _, mb)| format!("{mb:.0}"));
    read_only_text(ui, name, &mb, designer_rect(group, at, [50, 20])).labelled_by(caption.id);
    let (name, at, size) = row.mb;
    widgets::label(ui, name, "MB", designer_rect(group, at, size));

    let (name, at) = row.button;
    if button(
        ui,
        name,
        "Database Maintenance",
        designer_rect(group, at, [147, 23]),
        group.right() - 6.0,
        enabled,
    ) {
        action = Some(DatabaseAction::Maint(MaintAction::Maintenance(row.db)));
    }
    action
}

/// The shortened file name of `path` (`GetDatabaseDir`), with the full path and the C# hint
/// on hover. Clicking it returns the file's directory when `opens`.
fn file_name(
    ui: &mut Ui,
    name: &str,
    path: Option<&str>,
    rect: Rect,
    opens: bool,
) -> Option<PathBuf> {
    let text = path.map(shorten_path).unwrap_or_default();
    trace::record(ui, name, Kind::Text, &text, rect);
    let sense = if opens {
        Sense::click()
    } else {
        Sense::hover()
    };
    let mut response = widgets::put_left(ui, rect, egui::Label::new(text).truncate().sense(sense));
    let path = path?;
    if opens {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
    }
    let clicked = response.clicked();
    response.on_hover_text(format!("{path}\n\n{FILE_HINT}"));
    (opens && clicked)
        .then(|| Path::new(path).parent().map(Path::to_path_buf))
        .flatten()
}
