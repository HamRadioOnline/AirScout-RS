//! Path tab (`tab_Options_Path`): the band settings grid, the step width of the elevation model,
//! the path length limit, the best case elevation switch and the elevation path export, all at
//! their Designer rects in `groupBox1`. The Rust-only near field suppression row follows below
//! the group (D-034).

use super::fields::{decimal_number, decimal_value, fitted_checkbox, fitted_label, read_only_text};
use super::tmp_file::TmpFileKind;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use as_elevation::ElevationModel;
use as_settings::{BandSettings, Settings};
use eframe::egui::{self, vec2, Rect, RichText, Role, ScrollArea, Ui, WidgetInfo};

/// The CSV file behind `btn_Options_Path_Export`: `Dlg.Filter = "Comma Separated Values *.csv
/// |*.csv"`, `Dlg.DefaultExt = "csv"`, `Dlg.OverwritePrompt = true` (`OptionsDlg.cs:2125-2131`).
pub(super) const EXPORT_FILE: TmpFileKind = TmpFileKind::save(
    "options_path_export",
    "Export Path to CSV",
    "CSV file",
    &[crate::exports::ELEVATION_PATH_EXTENSION],
);

/// `tb_Options_Path_StepWidth` (`tab_Options_Path_Enter`, `OptionsDlg.cs:1951-1955`): the
/// default step width of the effective elevation model in `F0`.
pub(super) fn step_width_text(s: &Settings) -> String {
    let model: ElevationModel = s.elevation_enabled.effective_model();
    format!("{:.0}", model.default_step_width_m())
}

/// A column of `dgv_BandSettings`: header, tooltip and width (`OptionsDlg.cs:75-97`), and the
/// drag speed of its cells per point (hundredths for the factors, whole units for the rest).
struct Column {
    header: &'static str,
    tooltip: &'static str,
    width: f32,
    speed: f64,
}

const BAND_COLUMN: Column = Column {
    header: "Band\n",
    tooltip: "Band\n50M ... 76G",
    width: 45.0,
    // read-only: not dragged
    speed: 0.0,
};

/// The field of [`BandSettings`] a column edits.
type Field = fn(&mut BandSettings) -> &mut f64;

/// The editable columns, each with its field of [`BandSettings`].
const COLUMNS: [(Column, Field); 6] = [
    (
        Column {
            header: "K-Factor\n",
            tooltip: "K-Factor\n1 ... 2 x Earth Radius\nDefault = 1.33",
            width: 60.0,
            speed: 0.01,
        },
        |b| &mut b.k_factor,
    ),
    (
        Column {
            header: "F1-Clearance\n",
            tooltip: "Fresnel Zone Clearance\n0 ... 1 x Fresnel Zone F1\nDefault = 0.6",
            width: 70.0,
            speed: 0.01,
        },
        |b| &mut b.f1_clearance,
    ),
    (
        Column {
            header: "Ground Clearance [m]",
            tooltip: "Additional Ground Clearance in m\nDefault = 0",
            width: 105.0,
            speed: 1.0,
        },
        |b| &mut b.ground_clearance,
    ),
    (
        Column {
            header: "Max. Distance [km]",
            tooltip:
                "Max. Distance in km\nan aircraft is considered to be \"on the path\"\nDefault = 10",
            width: 95.0,
            speed: 1.0,
        },
        |b| &mut b.max_distance,
    ),
    (
        Column {
            header: "Max. Squint [deg]",
            tooltip: "Max. Squint an asymmetric reflection can have",
            width: 80.0,
            speed: 1.0,
        },
        |b| &mut b.max_squint,
    ),
    (
        Column {
            header: "Max. Elevation [deg]",
            tooltip: "Max. Elevation an aircraft can have to be inside the main lobe of antenna",
            width: 95.0,
            speed: 1.0,
        },
        |b| &mut b.max_elevation,
    ),
];

/// Height of a grid row and of the two-line header row.
const ROW_HEIGHT: f32 = 20.0;
const HEADER_HEIGHT: f32 = 30.0;

/// `dgv_BandSettings`: one row per band, the Band column read-only. The cells have no range
/// (the C# grid has none): a stored value is shown as is until the user edits it.
fn band_grid(ui: &mut Ui, s: &mut Settings, rect: Rect) {
    trace::record(ui, "dgv_BandSettings", Kind::Text, "", rect);
    let frame = egui::Frame::group(ui.style()).inner_margin(2.0);
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        frame.show(ui, |ui| {
            ui.set_min_size(rect.size() - vec2(8.0, 8.0));
            ScrollArea::both()
                .id_salt("dgv_BandSettings")
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.horizontal(|ui| {
                        for column in
                            std::iter::once(&BAND_COLUMN).chain(COLUMNS.iter().map(|c| &c.0))
                        {
                            let text = RichText::new(column.header.trim_end()).small().strong();
                            ui.add_sized(
                                vec2(column.width, HEADER_HEIGHT),
                                egui::Label::new(text).wrap(),
                            )
                            .on_hover_text(column.tooltip);
                        }
                    });
                    for (band, b) in &mut s.band_settings {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                vec2(BAND_COLUMN.width, ROW_HEIGHT),
                                egui::Label::new(band.name()),
                            );
                            for (column, field) in &COLUMNS {
                                let size = vec2(column.width, ROW_HEIGHT);
                                let r = decimal_value(
                                    ui,
                                    field(b),
                                    None,
                                    None,
                                    column.speed,
                                    |ui, w| ui.add_sized(size, w),
                                );
                                // a column header alone would not tell which band the cell
                                // belongs to
                                let name = format!("{} {}", band.name(), column.header.trim_end());
                                r.widget_info(|| {
                                    WidgetInfo::labeled(Role::SpinButton, true, name.clone())
                                });
                                r.on_hover_text(column.tooltip);
                            }
                        });
                    }
                });
        });
    });
}

/// The page. `step_width` is the text of `tb_Options_Path_StepWidth` as of the page entry;
/// `exporting` is true while an export runs: its button is disabled then. True when "Export"
/// was clicked.
pub(super) fn show(ui: &mut Ui, s: &mut Settings, step_width: &str, exporting: bool) -> bool {
    let body = ui.max_rect();
    let mut export = false;
    let group = designer_rect(body, [14, 5], [581, 467]);
    widgets::group_box(ui, "groupBox1", "Path Options", group, |ui| {
        band_grid(ui, s, designer_rect(group, [9, 19], [566, 336]));

        let step = designer_rect(group, [318, 361], [57, 20]);
        let caption = fitted_label(
            ui,
            "label129",
            "Path calculation stepwidth according to Elevation Model:",
            designer_rect(group, [6, 364], [275, 13]),
            step.left(),
        );
        read_only_text(ui, "tb_Options_Path_StepWidth", step_width, step).labelled_by(caption.id);
        widgets::label(
            ui,
            "label57",
            "m",
            designer_rect(group, [381, 364], [15, 13]),
        );

        let max_len = designer_rect(group, [318, 385], [57, 20]);
        let caption = fitted_label(
            ui,
            "label130",
            "Do not calculate path automatically when length is more than:",
            designer_rect(group, [6, 388], [297, 13]),
            max_len.left(),
        );
        decimal_number(
            ui,
            "tb_Options_Path_MaxLength",
            &mut s.path_max_length_km,
            None,
            0,
            max_len,
        )
        .labelled_by(caption.id);
        widgets::label(
            ui,
            "label131",
            "km",
            designer_rect(group, [381, 388], [21, 13]),
        );

        fitted_checkbox(
            ui,
            "cb_Options_Path_BestCaseElevation",
            "Use best case elevation from grid square for both stations if precise location is unknown",
            &mut s.path_best_case_elevation,
            designer_rect(group, [6, 411], [438, 17]),
            group,
        );

        let button = designer_rect(group, [484, 433], [75, 23]);
        fitted_label(
            ui,
            "label147",
            "Export elevation path to CSV (do not change settings before as they may not have  effect):",
            designer_rect(group, [6, 438], [433, 13]),
            button.left(),
        );
        export = ui
            .add_enabled_ui(!exporting, |ui| {
                widgets::button(ui, "btn_Options_Path_Export", "Export", button).clicked()
            })
            .inner;
    });

    // Rust-only (D-034): `Path_NearFieldSuppression` has no Options control in the C#.
    let caption = designer_rect(body, [20, 482], [297, 13]);
    let field = designer_rect(body, [332, 479], [57, 20]);
    let label = fitted_label(
        ui,
        "lbl_Options_Path_NearFieldSuppression",
        "Near field suppression:",
        caption,
        field.left(),
    );
    decimal_number(
        ui,
        "tb_Options_Path_NearFieldSuppression",
        &mut s.path_near_field_suppression_m,
        Some(0.0..=100_000.0),
        0,
        field,
    )
    .labelled_by(label.id);
    widgets::label(
        ui,
        "lbl_Options_Path_NearFieldSuppression_m",
        "m",
        designer_rect(body, [395, 482], [15, 13]),
    );

    ui.advance_cursor_after_rect(group.union(field));
    export
}
