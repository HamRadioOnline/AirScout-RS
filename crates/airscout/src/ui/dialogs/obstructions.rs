//! `LocalObstructionsDlg`: the local obstruction of My station as a grid of 360 bearings with
//! the distance [m] and height [m] of the obstacle, on the shared Designer frame (D-051) at its
//! Designer layout (`LocalObstructionsDlg.Designer.cs`). OK and Clear All (whose
//! `DialogResult` is OK too) store it; Cancel changes nothing. As in the `DataGridView`, a
//! focused cell keeps Enter and Escape from the dialog: Enter commits it and moves down one
//! row, Escape undoes its edit.

use super::watchlist::DlgResult;
use crate::ui::forms::dialog::{self, DesignerDialog};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::ui::options::fields::{decimal_value, fitted_wrapped_centred_label};
use as_elevation::{ElevationModel, LocalObstruction};
use eframe::egui::{self, vec2, Color32, Id, Key, Rect, Role, WidgetInfo};
use egui_extras::{Column, TableBuilder};

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "obstructions_dlg";

/// The Designer caption (`LocalObstructionsDlg.Designer.cs:143`).
pub const CAPTION: &str = "LocalObstructions at";

/// `label1.Text` (`LocalObstructionsDlg.Designer.cs:119-121`), its typo kept.
const LABEL1: &str = "Fill in your local obstructions here. You can set obe obstruction per \
degree azimuth. Please enter the distance to obstruction and the obstructions' height above \
ground.";

/// The Designer client size.
const CLIENT: egui::Vec2 = vec2(325.0, 621.0);

/// The columns of `dgv_Main`: name, header text and Designer width.
const COLUMNS: [(&str, &str, f32); 3] = [
    ("dc_Bearing", "Bearing [deg]", 95.0),
    ("dc_Distance", "Distance [m]", 91.0),
    ("dc_Height", "Height [m]", 80.0),
];

/// The WinForms default `ColumnHeadersHeight` and `RowTemplate.Height`.
const HEADER_HEIGHT: f32 = 23.0;
const ROW_HEIGHT: f32 = 22.0;

/// Upper bound of the number fields: nothing on earth is farther or higher.
const MAX_VALUE: f64 = 1_000_000.0;

/// The number of rows, one per degree of bearing.
const ROWS: usize = 360;

/// A cell of the distance (0) or height (1) column.
type Cell = (usize, usize);

pub struct ObstructionsDlg {
    /// Model the obstruction is stored for (the effective one).
    pub model: ElevationModel,
    pub lat: f64,
    pub lon: f64,
    /// Distance [m] per bearing.
    pub distance: [f64; 360],
    /// Height [m] per bearing.
    pub height: [f64; 360],
    /// The focused cell and its value when it got focus, for Escape.
    edit: Option<(Cell, f64)>,
    /// The cell Enter moves the focus to, until it is drawn.
    focus_next: Option<Cell>,
    /// The id of that cell once drawn: it gets the focus at the begin of the next pass, before
    /// it is drawn again, so it starts editing with its text selected.
    focus_id: Option<Id>,
}

impl ObstructionsDlg {
    /// Dialog on the stored (or default) obstruction.
    pub fn new(model: ElevationModel, o: &LocalObstruction) -> Self {
        Self {
            model,
            lat: o.lat,
            lon: o.lon,
            distance: o.distance,
            height: o.height,
            edit: None,
            focus_next: None,
            focus_id: None,
        }
    }

    /// `btn_ClearAll_Click`: distance and height of every bearing to 0.
    pub fn clear_all(&mut self) {
        self.distance = [0.0; 360];
        self.height = [0.0; 360];
    }

    /// The edited obstruction, for storing. A cell the user did not type into holds its stored
    /// value exactly.
    pub fn result(&self) -> LocalObstruction {
        LocalObstruction::new(self.lat, self.lon, Some(self.distance), Some(self.height))
    }

    /// Draw the dialog at its Designer layout (325×621). OK and Enter (the `AcceptButton`) give
    /// `Ok`; Clear All zeroes every row and gives `Ok` (its `DialogResult` is OK); Cancel,
    /// Escape (the `CancelButton`) and the × give `Cancel`. The result is decided after the
    /// cells took this pass's input (a routed Enter is delivered in the same pass).
    pub fn show(&mut self, ctx: &egui::Context) -> DlgResult {
        let ((ok, clear, cancel), input) = DesignerDialog::new(DIALOG_ID, CAPTION, CLIENT)
            .accept_button(true)
            .cancel_button(true)
            .show(ctx, |ui, client| self.body(ui, client.rect));
        if clear {
            self.clear_all();
            DlgResult::Ok
        } else if ok || input.enter {
            DlgResult::Ok
        } else if cancel || input.escape || input.close {
            DlgResult::Cancel
        } else {
            DlgResult::Open
        }
    }

    /// The five Designer controls; returns whether OK, Clear All and Cancel were clicked.
    fn body(&mut self, ui: &mut egui::Ui, r: Rect) -> (bool, bool, bool) {
        // `dgv_Main` is docked Top: [0,0] at the client width, 468 high.
        let grid = designer_rect(r, [0, 0], [325, 468]);
        trace::scope(ui, "dgv_Main", grid, |ui| self.grid(ui, grid));
        fitted_wrapped_centred_label(ui, "label1", LABEL1, designer_rect(r, [12, 484], [295, 75]));
        let clear = widgets::button(
            ui,
            "btn_ClearAll",
            "Clear All",
            designer_rect(r, [12, 576], [111, 23]),
        )
        .clicked();
        let cancel = widgets::button(
            ui,
            "btn_Cancel",
            "Cancel",
            designer_rect(r, [151, 576], [75, 23]),
        )
        .clicked();
        let ok =
            widgets::button(ui, "btn_OK", "OK", designer_rect(r, [232, 576], [75, 23])).clicked();
        (ok, clear, cancel)
    }

    /// `dgv_Main` in `rect`: the three columns, each at least its Designer width and as wide as
    /// its header text needs (D-004), and the 360 rows. The bearing is read-only; each distance
    /// and height cell is a number field that keeps its stored value until the user types.
    fn grid(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        ui.painter()
            .rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
        let font = egui::TextStyle::Body.resolve(ui.style());
        let widths = COLUMNS.map(|(_, text, width)| {
            let galley = ui
                .painter()
                .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
            width.max(galley.size().x.ceil())
        });
        let inner = rect.shrink(stroke.width.max(1.0));
        let mut ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        ui.set_clip_rect(inner.intersect(ui.clip_rect()));
        // The spacing below the header is the top cell margin of the body rows
        // (`shell::TABLE_CELL_MARGIN`), inside the scroll body.
        let body = inner.height() - HEADER_HEIGHT;
        if let Some(id) = self.focus_id.take() {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let mut table = TableBuilder::new(&mut ui).edge_margin(false);
        if let Some((row, _)) = self.focus_next {
            table = table.scroll_to_row(row, None);
        }
        table
            .id_salt("dgv_Main")
            .striped(true)
            .vscroll(true)
            .auto_shrink([false, false])
            .min_scrolled_height(body)
            .max_scroll_height(body)
            .column(Column::exact(widths[0]))
            .column(Column::exact(widths[1]))
            .column(Column::exact(widths[2]))
            .header(HEADER_HEIGHT, |mut h| {
                for (name, text, _) in COLUMNS {
                    h.col(|ui| {
                        let cell = ui.max_rect();
                        trace::record(ui, name, Kind::Text, text, cell);
                        trace::painted(ui, name, None, |ui| {
                            ui.add(egui::Label::new(egui::RichText::new(text).strong()).extend())
                        });
                    });
                }
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, ROWS, |mut row| {
                    let i = row.index();
                    row.col(|ui| {
                        ui.label(i.to_string());
                    });
                    for (col, what) in [(0, "distance"), (1, "height")] {
                        row.col(|ui| self.cell(ui, (i, col), what));
                    }
                });
            });
    }

    /// The number field of `cell`. While it has focus it keeps Enter and Escape from the
    /// dialog (`DataGridView.ProcessDialogKey`): Enter commits it and moves the focus to the
    /// same column of the next row (the last row stays), Escape restores the value it had when
    /// it got focus.
    fn cell(&mut self, ui: &mut egui::Ui, cell: Cell, what: &str) {
        let (i, col) = cell;
        let v = if col == 0 {
            &mut self.distance[i]
        } else {
            &mut self.height[i]
        };
        let before = *v;
        let size = vec2(ui.available_width(), ROW_HEIGHT - 2.0);
        let r = decimal_value(ui, v, Some(0.0..=MAX_VALUE), None, 1.0, |ui, w| {
            ui.add_sized(size, w)
        });
        dialog::note_key_owner(ui.ctx(), r.id);
        let name = format!("{i} {what}");
        r.widget_info(|| WidgetInfo::labeled(Role::SpinButton, true, name.clone()));
        if r.has_focus() && self.edit.is_none_or(|(c, _)| c != cell) {
            self.edit = Some((cell, before));
        }
        if r.lost_focus() && self.edit.is_some_and(|(c, _)| c == cell) {
            let (_, start) = self.edit.take().expect("the edit of this cell");
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                *v = start;
            } else if ui.input(|i| i.key_pressed(Key::Enter)) {
                self.focus_next = Some(((i + 1).min(ROWS - 1), col));
            }
        }
        if self.focus_next == Some(cell) && self.focus_id.is_none() && !r.has_focus() {
            self.focus_next = None;
            self.focus_id = Some(r.id);
        }
    }
}
