//! `DatabaseMaintenanceDlg` and `DatabaseEditDlg` (read only): the tables of a database with
//! description and row count, "Delete All" and "View". Also draws the Yes/No question of every
//! maintenance job that removes data, as a `message_box` on the key router (D-058).
//!
//! `DatabaseMaintenanceDlg` is drawn on the shared Designer frame (D-051) at its Designer layout
//! (`DatabaseMaintenanceDlg.Designer.cs`), captioned with the database name and showing its
//! description (D-052); the table read and job failures go to `tsl_Status` (D-058).
//! `AircraftDatabaseMaintenanceDlg` and `ScoutBaseDatabaseMaintenanceDlg` are never opened by the
//! C# and are not ported (D-059).
//!
//! `DatabaseEditDlg` is drawn on the same frame at its Designer layout
//! (`DatabaseEditDlg.Designer.cs`): the first [`crate::maintenance::VIEW_LIMIT`] rows of the
//! table in a read-only grid (the C# grid is `EditProgrammatically` and is never written back),
//! with Find next (F3) and the find results and the row cap in `tsl_Status` (D-058, D-059).

use crate::app::AppState;
use crate::maintenance::{DbId, MaintenanceJob};
use crate::ui::forms::dialog::{DesignerDialog, MsgAnswer, MsgButtons};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::{self, widgets};
use crate::ui::options::fields::fitted_wrapped_label;
use eframe::egui::{self, pos2, vec2, Align, Button, Key, Rect, RichText, Sense};
use egui_extras::{Column, TableBuilder};

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "db_maintenance_dlg";

/// The Designer client size (`DatabaseMaintenanceDlg.Designer.cs`).
const CLIENT: egui::Vec2 = vec2(784.0, 361.0);

/// The modal id of `DatabaseEditDlg`.
pub const EDIT_ID: &str = "db_edit_dlg";

/// The Designer caption of `DatabaseEditDlg`.
pub const EDIT_CAPTION: &str = "Edit Database";

/// The Designer client size of `DatabaseEditDlg`.
const EDIT_CLIENT: egui::Vec2 = vec2(1008.0, 361.0);

/// The `tsl_Status` text after a search wrapped (Decision 6: the C# asks whether to continue).
pub const WRAPPED: &str = "Reached the end of table. Continued search at the beginning of table.";

/// The narrowest `dgv_Main` column: more columns than fit make the grid scroll sideways.
const MIN_COLUMN: f32 = 60.0;

/// The height of a `dgv_Main` header and row.
const GRID_ROW: f32 = 22.0;

/// The `lv_Tables` columns: name, header text and `Width` (`DatabaseMaintenanceDlg.Designer.cs`).
const COLUMNS: [(&str, &str, f32); 5] = [
    ("ch_TableName", "TableName", 134.0),
    ("ch_Description", "Description", 322.0),
    ("ch_Entries", "Entries", 88.0),
    ("ch_Action1", "Action 1", 100.0),
    ("ch_Action2", "Action 2", 100.0),
];

/// The border of `lv_Tables` (`BorderStyle.Fixed3D`): the columns fill the 748 pt list.
const LIST_BORDER: f32 = 2.0;

/// The height of the `lv_Tables` header and of one row.
const HEADER_HEIGHT: f32 = 23.0;
const ROW_HEIGHT: f32 = 22.0;

/// The text padding in a list cell.
const CELL_PADDING: f32 = 4.0;

/// What the user did in the table list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DbAction {
    None,
    Close,
    Clear(String),
    View(String),
}

/// The read-only grid of one table and its search (`DatabaseEditDlg`).
pub struct ViewState {
    pub table: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// The rows of the whole table; more than `rows.len()` when the view is capped.
    pub total: u64,
    search: String,
    /// Where the next search starts after (`StartIndexI`, `StartIndexJ` once something was
    /// found); typing resets it (`tb_Search_TextChanged`).
    found: Option<(usize, usize)>,
    /// The highlighted cell (`CurrentCell`): the last hit or the last clicked cell.
    current: Option<(usize, usize)>,
    /// The cell to scroll into view: kept until a pass draws it, as the grid draws only the
    /// visible rows and a far row comes into view a pass after its vertical scroll.
    scroll_to: Option<(usize, usize)>,
    /// The result of the last search; empty after a hit that did not wrap.
    message: String,
}

/// The next cell after `from` (row by row) whose text contains `needle`, ignoring case; the
/// search wraps to the start and may end on `from` itself (`DatabaseEditDlg.FindNext`, :35-86).
/// The flag tells that it wrapped.
pub fn find_next(
    rows: &[Vec<String>],
    needle: &str,
    from: Option<(usize, usize)>,
) -> Option<((usize, usize), bool)> {
    if needle.is_empty() {
        return None;
    }
    let needle = needle.to_uppercase();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let total = rows.len() * width;
    let start = from.map_or(0, |(r, c)| r * width + c + 1);
    (0..total).find_map(|k| {
        let at = (start + k) % total;
        let (r, c) = (at / width, at % width);
        let hit = rows[r]
            .get(c)
            .is_some_and(|t| t.to_uppercase().contains(&needle));
        hit.then_some(((r, c), start + k >= total))
    })
}

impl ViewState {
    /// `FindNext`: the next hit becomes the current cell and is scrolled into view. A wrap
    /// continues at once (Decision 6) and says so; no hit clears the current cell
    /// (`dgv_Main.CurrentCell = null`). An empty search does nothing.
    fn find_next(&mut self) {
        if self.search.is_empty() {
            return;
        }
        match find_next(&self.rows, &self.search, self.found) {
            Some((cell, wrapped)) => {
                self.found = Some(cell);
                self.current = Some(cell);
                self.scroll_to = Some(cell);
                self.message = if wrapped {
                    WRAPPED.into()
                } else {
                    String::new()
                };
            }
            None => {
                self.found = None;
                self.current = None;
                self.message = format!("No occurencies found for: {}", self.search);
            }
        }
    }

    /// The highlighted cell (row, column).
    pub fn current(&self) -> Option<(usize, usize)> {
        self.current
    }

    /// The `tsl_Status` text: "Showing the first <n> of <total> rows." when the view is capped
    /// (Decision 8), then the result of the last search (Decision 6); "Status" (the Designer
    /// text, which the C# never changes) when there is neither.
    pub fn status_text(&self) -> String {
        let note = (self.total > self.rows.len() as u64).then(|| {
            format!(
                "Showing the first {} of {} rows.",
                self.rows.len(),
                self.total
            )
        });
        match (note, self.message.is_empty()) {
            (Some(note), true) => note,
            (Some(note), false) => format!("{note} {}", self.message),
            (None, true) => "Status".into(),
            (None, false) => self.message.clone(),
        }
    }

    /// Draw `DatabaseEditDlg` on the Designer frame. The form has no `AcceptButton`, no
    /// `CancelButton` and no Close button: Enter and Escape do nothing, the × closes it. F3 in
    /// any control of the dialog is Find next (`DatabaseEditDlg_KeyDown` and the `KeyDown`
    /// handlers of its controls). True once it was closed.
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let (find, input) = DesignerDialog::new(EDIT_ID, EDIT_CAPTION, EDIT_CLIENT)
            .show(ctx, |ui, client| self.body(ui, client.rect));
        // After the body, so a search typed in this pass is searched.
        let f3 = ctx.input(|i| i.key_pressed(Key::F3)) && is_top(ctx);
        if !input.close && (find || f3) {
            self.find_next();
        }
        input.close
    }

    /// `dgv_Main` docked Fill, `pa_Buttons` docked Bottom with the search row, and `ss_Main`;
    /// whether Find next was clicked.
    fn body(&mut self, ui: &mut egui::Ui, r: Rect) -> bool {
        let grid = designer_rect(r, [0, 0], [1008, 285]);
        trace::scope(ui, "dgv_Main", grid, |ui| self.grid(ui, grid));
        let panel = designer_rect(r, [0, 285], [1008, 54]);
        let find = trace::scope(ui, "pa_Buttons", panel, |ui| {
            let search = designer_rect(panel, [116, 15], [143, 20]);
            let label = widgets::auto_label(
                ui,
                "label1",
                "Find in any column:",
                designer_rect(panel, [12, 18], [98, 13]),
                search.left(),
            );
            if widgets::text_box(ui, "tb_Search", &mut self.search, search)
                .labelled_by(label.id)
                .changed()
            {
                // `tb_Search_TextChanged`: the next search starts at the top again.
                self.found = None;
            }
            widgets::grown_button(
                ui,
                "btn_FindNext",
                "Find next (F3)",
                designer_rect(panel, [275, 13], [75, 23]),
            )
            .clicked()
        });
        let strip = designer_rect(r, [0, 339], [1008, 22]);
        widgets::status_strip(ui, "ss_Main", "tsl_Status", &self.status_text(), strip);
        find
    }

    /// The read-only grid in `rect`: the columns share its width (`AutoSizeColumnsMode.Fill`),
    /// each at least [`MIN_COLUMN`], and scroll sideways beyond; a cell text wider than its column
    /// is elided with the full text on hover. A click makes a cell the current cell; nothing can
    /// be edited (`EditProgrammatically`, no added or deleted rows).
    fn grid(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let painter = ui.painter().clone();
        painter.rect_filled(rect, 0.0, ui.visuals().extreme_bg_color);
        painter.rect_stroke(
            rect,
            0.0,
            ui.visuals().widgets.noninteractive.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let inner = rect.shrink(1.0);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(Align::Min)),
        );
        child.shrink_clip_rect(inner);
        let n = self.columns.len().max(1);
        let spacing = child.spacing().item_spacing.x;
        let width = (inner.width() / n as f32 - spacing).max(MIN_COLUMN);
        let scroll = self.scroll_to;
        let current = self.current;
        let mut clicked = None;
        let mut hit = None;
        let (columns, rows) = (&self.columns, &self.rows);
        egui::ScrollArea::horizontal()
            .id_salt("dgv_Main_columns")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let mut table = TableBuilder::new(ui)
                    .id_salt("dgv_Main")
                    .edge_margin(false)
                    .striped(true)
                    .sense(Sense::click())
                    .auto_shrink([false, false])
                    .min_scrolled_height(0.0)
                    .max_scroll_height((inner.height() - GRID_ROW).max(0.0))
                    .columns(
                        Column::initial(width)
                            .at_least(MIN_COLUMN)
                            .clip(true)
                            .resizable(true),
                        columns.len(),
                    );
                if let Some((r, _)) = scroll {
                    table = table.scroll_to_row(r, Some(Align::Center));
                }
                table
                    .header(GRID_ROW, |mut head| {
                        for c in columns {
                            head.col(|ui| {
                                ui.add(egui::Label::new(RichText::new(c).strong()).truncate());
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(GRID_ROW, rows.len(), |mut row| {
                            let i = row.index();
                            for j in 0..columns.len() {
                                let text = rows[i].get(j).map_or("", String::as_str);
                                let (_, response) = row.col(|ui| {
                                    let cell = ui.max_rect();
                                    let mut rich = RichText::new(text);
                                    if current == Some((i, j)) {
                                        ui.painter().rect_filled(
                                            cell,
                                            0.0,
                                            ui.visuals().selection.bg_fill,
                                        );
                                        rich = rich.color(ui.visuals().selection.stroke.color);
                                    }
                                    // Not selectable: a click on the text is the cell's.
                                    ui.add(egui::Label::new(rich).truncate().selectable(false));
                                    if scroll == Some((i, j)) {
                                        hit = Some(cell);
                                    }
                                });
                                if response.clicked() {
                                    clicked = Some((i, j));
                                }
                            }
                        });
                    });
                // Sideways here, past the table: its vertical `ScrollArea` takes the scroll
                // target of both axes, so one set inside a cell never reaches this one.
                if let Some(cell) = hit {
                    ui.scroll_to_rect(cell, Some(Align::Center));
                }
            });
        if clicked.is_some() {
            self.current = clicked;
        }
        let never = scroll.is_some_and(|(r, c)| r >= rows.len() || c >= columns.len());
        if hit.is_some() || never {
            self.scroll_to = None;
        } else if scroll.is_some() {
            // The row is not drawn yet: this pass scrolls it into view, a later one draws it.
            ui.ctx().request_repaint();
        }
    }
}

/// Whether `DatabaseEditDlg` is the top modal of the last pass, so F3 under a question or
/// another dialog does nothing.
fn is_top(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.top_modal_layer())
        == Some(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique(EDIT_ID),
        ))
}

pub struct DbMaintDlg {
    pub db: DbId,
    /// Name, description and row count of each table.
    pub tables: Vec<(String, String, u64)>,
    /// A table read has completed: an empty [`Self::tables`] is then a database without
    /// tables, not a read in progress.
    pub tables_read: bool,
    pub error: Option<String>,
    /// The table whose `View` job was asked for.
    pub pending_view: Option<String>,
    pub view: Option<ViewState>,
}

impl DbMaintDlg {
    pub fn new(db: DbId) -> Self {
        Self {
            db,
            tables: Vec::new(),
            tables_read: false,
            error: None,
            pending_view: None,
            view: None,
        }
    }

    pub fn set_tables(&mut self, t: Vec<(String, String, u64)>) {
        self.error = None;
        self.tables = t;
        self.tables_read = true;
    }

    pub fn fail(&mut self, e: String) {
        self.pending_view = None;
        self.error = Some(e);
    }

    /// Open the view of the table whose `View` job was asked for, with the rows of the job and
    /// the row count of the whole table.
    pub fn set_view(&mut self, columns: Vec<String>, rows: Vec<Vec<String>>, total: u64) {
        let Some(table) = self.pending_view.take() else {
            return;
        };
        self.error = None;
        self.view = Some(ViewState {
            table,
            columns,
            rows,
            total,
            search: String::new(),
            found: None,
            current: None,
            scroll_to: None,
            message: String::new(),
        });
    }

    /// The `tsl_Status` text: the failure of the last job on one line (D-058), "reading tables
    /// ..." until the table list arrived, else the Designer text "Status" (the C# never sets it).
    pub fn status_text(&self) -> String {
        match &self.error {
            Some(e) => e.split('\n').map(str::trim).collect::<Vec<_>>().join(" "),
            None if !self.tables_read => "reading tables ...".into(),
            None => "Status".into(),
        }
    }

    /// Draw the dialog on the Designer frame (and the view, if open). `enabled`: the buttons that
    /// act. The form has no `AcceptButton`, no `CancelButton` and no Close button: Enter and
    /// Escape do nothing, the × gives [`DbAction::Close`].
    pub fn show(&mut self, ctx: &egui::Context, enabled: bool) -> DbAction {
        let caption = self.db.label();
        let (action, input) = DesignerDialog::new(DIALOG_ID, &caption, CLIENT)
            .show(ctx, |ui, client| self.body(ui, client.rect, enabled));
        self.show_edit(ctx);
        if input.close {
            DbAction::Close
        } else {
            action
        }
    }

    /// Draw `DatabaseEditDlg` when a view is open, over this dialog; the × closes it.
    pub fn show_edit(&mut self, ctx: &egui::Context) {
        if self.view.as_mut().is_some_and(|v| v.show(ctx)) {
            self.view = None;
        }
    }

    /// `groupBox1` with `lv_Tables`, `lbl_Description` and `ss_Main` at their Designer rects;
    /// the clicked row button.
    fn body(&self, ui: &mut egui::Ui, r: Rect, enabled: bool) -> DbAction {
        let group = designer_rect(r, [12, 6], [760, 148]);
        let action = widgets::group_box(ui, "groupBox1", "Tables", group, |ui| {
            let list = designer_rect(group, [6, 19], [748, 114]);
            trace::scope(ui, "lv_Tables", list, |ui| self.list(ui, list, enabled))
        });
        fitted_wrapped_label(
            ui,
            "lbl_Description",
            self.db.description(),
            designer_rect(r, [18, 157], [754, 144]),
        );
        let strip = designer_rect(r, [0, 339], [784, 22]);
        widgets::status_strip(ui, "ss_Main", "tsl_Status", &self.status_text(), strip);
        action
    }

    /// `lv_Tables` in `rect`: the five column headers at their Designer widths, then one row
    /// per table with its name, description and row count and the buttons "Delete All" and
    /// "View" (the C# `ListViewButtonColumn`s). A text wider than its column is elided with the
    /// full text on hover.
    fn list(&self, ui: &mut egui::Ui, rect: Rect, enabled: bool) -> DbAction {
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        let painter = ui.painter().clone();
        painter.rect_filled(rect, 0.0, ui.visuals().extreme_bg_color);
        painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
        let inner = rect.shrink(LIST_BORDER);
        let header = Rect::from_min_size(inner.min, vec2(inner.width(), HEADER_HEIGHT));
        painter.rect_filled(header, 0.0, ui.visuals().faint_bg_color);
        let mut columns = [(0.0, 0.0); 5];
        let mut x = inner.min.x;
        for (i, (name, text, width)) in COLUMNS.into_iter().enumerate() {
            let cell = Rect::from_min_size(pos2(x, header.min.y), vec2(width, HEADER_HEIGHT));
            trace::record(ui, name, Kind::Text, text, cell);
            trace::painted(ui, name, None, |ui| {
                in_cell(ui, cell, egui::Label::new(text).extend())
            });
            painter.vline(cell.max.x, header.y_range(), stroke);
            columns[i] = (x, width);
            x += width;
        }
        painter.hline(inner.x_range(), header.max.y, stroke);

        let body = Rect::from_min_max(pos2(inner.min.x, header.max.y), inner.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
        child.shrink_clip_rect(body);
        let mut action = DbAction::None;
        egui::ScrollArea::vertical()
            .id_salt("lv_Tables")
            .auto_shrink([false, false])
            .max_height(body.height())
            .show(&mut child, |ui| {
                for (name, desc, rows) in &self.tables {
                    let (row, _) =
                        ui.allocate_exact_size(vec2(inner.width(), ROW_HEIGHT), Sense::hover());
                    let cell = |i: usize| {
                        let (x, w) = columns[i];
                        Rect::from_min_size(pos2(x, row.min.y), vec2(w, ROW_HEIGHT))
                    };
                    ui.push_id(name, |ui| {
                        for (i, text) in [name.clone(), desc.clone(), rows.to_string()]
                            .into_iter()
                            .enumerate()
                        {
                            in_cell(ui, cell(i), egui::Label::new(text).truncate());
                        }
                        ui.add_enabled_ui(enabled, |ui| {
                            let button = |ui: &mut egui::Ui, i: usize, text: &str| {
                                ui.put(cell(i).shrink(2.0), Button::new(text)).clicked()
                            };
                            if button(ui, 3, "Delete All") {
                                action = DbAction::Clear(name.clone());
                            }
                            if button(ui, 4, "View") {
                                action = DbAction::View(name.clone());
                            }
                        });
                    });
                }
            });
        action
    }
}

/// `widget` in the list cell `rect`, left-aligned after the cell padding and centred
/// vertically.
fn in_cell(ui: &mut egui::Ui, rect: Rect, widget: impl egui::Widget) -> egui::Response {
    let rect = Rect::from_min_max(rect.min + vec2(CELL_PADDING, 0.0), rect.max);
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(Align::Center)),
        |ui| ui.add(widget),
    )
    .inner
}

/// The maintenance dialogs and the question, drawn over the Options dialog; the question last,
/// so it is on top.
pub fn show(ctx: &egui::Context, state: &mut AppState) {
    let enabled = state.maintenance_allowed();
    if let Some(mut dlg) = state.maint.db_dlg.take() {
        let action = dlg.show(ctx, enabled);
        let db = dlg.db;
        let job = match &action {
            DbAction::Clear(t) => Some(MaintenanceJob::ClearTable(db, t.clone())),
            DbAction::View(t) => {
                dlg.pending_view = Some(t.clone());
                Some(MaintenanceJob::View(db, t.clone()))
            }
            _ => None,
        };
        let open = action != DbAction::Close;
        state.maint.db_dlg = open.then_some(dlg);
        if let Some(job) = job {
            if let Err(e) = state.request_maintenance(job) {
                if let Some(d) = &mut state.maint.db_dlg {
                    d.fail(e);
                }
            }
        }
    }
    super::delete_station::show(ctx, state);
    confirmation(ctx, state);
}

/// The Yes/No question of a job that removes data (`MessageBox ... YesNo`), on the key router
/// (Decision 6): Yes runs [`AppState::confirm_maintenance`], No
/// [`AppState::cancel_confirmation`]; Escape, Enter with nothing focused and a backdrop click do
/// nothing.
fn confirmation(ctx: &egui::Context, state: &mut AppState) {
    let Some((title, text)) = state
        .maint
        .confirm
        .as_ref()
        .and_then(MaintenanceJob::confirmation)
    else {
        return;
    };
    let answer = forms::dialog::message_box(ctx, "maint_confirm", title, &text, MsgButtons::YesNo);
    match answer {
        Some(MsgAnswer::Yes) => {
            if let Err(e) = state.confirm_maintenance() {
                state.status = e;
            }
        }
        Some(_) => state.cancel_confirmation(),
        None => {}
    }
}
