//! `WatchlistDlg`: pick the watchlist from all stored callsigns (`WatchlistDlg.cs`), on the
//! shared Designer frame (D-051) at its Designer layout (`WatchlistDlg.Designer.cs`).
//!
//! The left grid lists the stations the app's `load_stations` job delivers, the right grid the
//! new watchlist; both are sorted by Call and filtered by a case-insensitive Call prefix. The
//! arrows and OK wait for the station list, as in the C#. `tsl_Watchlist_Main` shows the C#
//! texts of the fill (D-052).

use crate::ui::forms::dialog::DesignerDialog;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use eframe::egui::{self, vec2, Align, Color32, Rect, RichText, Sense};
use egui_extras::{Column, TableBuilder};
use std::collections::BTreeSet;

type Station = (String, String);

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "watchlist_dlg";

/// The Designer caption (`WatchlistDlg.Designer.cs:350`).
pub const CAPTION: &str = "Manage Watchlist";

/// The Designer client.
const CLIENT: egui::Vec2 = vec2(484.0, 457.0);

/// `label1.Text`.
const LABEL1: &str = "You can select callsigns from database and set them on a watchlist.";

/// The status while the station list loads (`bw_Watchlist_Fill_DoWork`).
pub const POPULATING: &str = "Lists are being populated. Please wait...";
/// The status once the lists are filled (`bw_Watchlist_Fill_RunWorkerCompleted`).
pub const READY: &str = "Ready.";

/// `label2.BackColor` (`Color.Khaki`) and `label3.BackColor` (`Color.PaleGreen`).
const KHAKI: Color32 = Color32::from_rgb(240, 230, 140);
const PALE_GREEN: Color32 = Color32::from_rgb(152, 251, 152);

/// The grid row and header heights.
const ROW_HEIGHT: f32 = 18.0;
const HEADER_HEIGHT: f32 = 20.0;

/// The column headers, from the C# `DataTable` columns.
const COLUMNS: [&str; 2] = ["Call", "Locator"];

/// What the user did with the dialog this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DlgResult {
    Open,
    Ok,
    Cancel,
}

/// The selected rows of one grid (`SelectionMode = FullRowSelect`, `MultiSelect`) and the row a
/// Shift click extends from.
#[derive(Default)]
struct Selection {
    rows: BTreeSet<Station>,
    anchor: Option<Station>,
}

impl Selection {
    fn clear(&mut self) {
        self.rows.clear();
        self.anchor = None;
    }

    /// A click on `row` of the shown rows `shown`: the row alone, Ctrl (Cmd) toggles it, Shift
    /// selects the range from the anchor, as in a `DataGridView`.
    fn click(&mut self, shown: &[&Station], row: &Station, m: egui::Modifiers) {
        if m.command {
            if !self.rows.remove(row) {
                self.rows.insert(row.clone());
            }
            self.anchor = Some(row.clone());
            return;
        }
        let from = self
            .anchor
            .as_ref()
            .and_then(|a| shown.iter().position(|s| *s == a));
        let to = shown.iter().position(|s| *s == row);
        match (m.shift, from, to) {
            (true, Some(a), Some(b)) => {
                self.rows = shown[a.min(b)..=a.max(b)]
                    .iter()
                    .map(|s| (*s).clone())
                    .collect();
            }
            _ => {
                self.rows = BTreeSet::from([row.clone()]);
                self.anchor = Some(row.clone());
            }
        }
    }
}

/// State of the dialog: the left grid (all callsigns), the right grid (the new watchlist).
pub struct WatchlistDlg {
    /// All stations, sorted; `None` while the list loads.
    all: Option<Vec<Station>>,
    /// `tb_Watchlist_Callsigns`.
    pub all_filter: String,
    all_sel: Selection,
    selected: Vec<Station>,
    /// `tb_Watchlist_Selected`.
    pub selected_filter: String,
    selected_sel: Selection,
}

// The rows are call signs and locators: Debug shows their counts only.
impl std::fmt::Debug for WatchlistDlg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WatchlistDlg")
            .field("all", &self.all.as_ref().map(Vec::len))
            .field("all_selected", &self.all_sel.rows.len())
            .field("selected", &self.selected.len())
            .field("selected_selected", &self.selected_sel.rows.len())
            .finish_non_exhaustive()
    }
}

impl WatchlistDlg {
    /// A dialog whose right grid starts as `current`.
    pub fn new(mut current: Vec<Station>) -> Self {
        current.sort();
        Self {
            all: None,
            all_filter: String::new(),
            all_sel: Selection::default(),
            selected: current,
            selected_filter: String::new(),
            selected_sel: Selection::default(),
        }
    }

    /// The station list arrived: the left grid, sorted by Call (`DefaultView.Sort`).
    pub fn set_all(&mut self, mut list: Vec<Station>) {
        list.sort();
        self.all = Some(list);
    }

    /// The right grid, i.e. the watchlist to store on OK.
    pub fn selected(&self) -> &[Station] {
        &self.selected
    }

    /// The text of `tsl_Watchlist_Main`: the C# reports "Lists are being populated. Please
    /// wait..." while its worker reads the stations and "Ready." when the grids are filled. The
    /// grids fill at once here, so its "Adding callsigns to list. Please wait..." never shows
    /// (D-052).
    pub fn status(&self) -> &'static str {
        if self.all.is_some() {
            READY
        } else {
            POPULATING
        }
    }

    /// The left rows the filter shows, sorted; empty while the list loads.
    pub fn available(&self) -> Vec<Station> {
        filtered(self.all.as_deref().unwrap_or_default(), &self.all_filter)
            .into_iter()
            .cloned()
            .collect()
    }

    /// Add the selected left rows that the right grid lacks (`btn_Watchlist_Add_Click`; the
    /// left selection stays).
    pub fn add(&mut self) {
        for s in &self.all_sel.rows {
            if !self.selected.contains(s) {
                self.selected.push(s.clone());
            }
        }
        self.selected.sort();
    }

    /// Remove the selected right rows (`btn_Watchlist_Remove_Click`).
    pub fn remove(&mut self) {
        let sel = std::mem::take(&mut self.selected_sel.rows);
        self.selected_sel.anchor = None;
        self.selected.retain(|s| !sel.contains(s));
    }

    /// `btn_Watchlist_RemoveAll_Click`.
    pub fn remove_all(&mut self) {
        self.selected.clear();
        self.selected_sel.clear();
    }
}

/// Rows whose call starts with `filter` (case-insensitive, like the `LIKE 'x%'` filter).
fn filtered<'a>(list: &'a [Station], filter: &str) -> Vec<&'a Station> {
    let f = filter.trim().to_uppercase();
    list.iter()
        .filter(|(c, _)| f.is_empty() || c.to_uppercase().starts_with(&f))
        .collect()
}

/// Draw the dialog at its Designer layout (484×457), from the main window's Multi tab and from
/// the Options dialog's Manage button. The arrows, OK and Enter (the `AcceptButton`) act once
/// the station list is in, read after the filters took this pass's input; Cancel, Escape (the
/// `CancelButton`) and the × give `Cancel`.
pub fn show(ctx: &egui::Context, dlg: &mut WatchlistDlg) -> DlgResult {
    let loaded = dlg.all.is_some();
    let ((ok, cancel), input) = DesignerDialog::new(DIALOG_ID, CAPTION, CLIENT)
        .accept_button(true)
        .cancel_button(true)
        .show(ctx, |ui, client| body(ui, dlg, client.rect, loaded));
    if cancel || input.close || input.escape {
        DlgResult::Cancel
    } else if loaded && (ok || input.enter) {
        DlgResult::Ok
    } else {
        DlgResult::Open
    }
}

/// The Designer controls; returns whether OK and Cancel were clicked.
fn body(ui: &mut egui::Ui, dlg: &mut WatchlistDlg, r: Rect, loaded: bool) -> (bool, bool) {
    widgets::auto_label(
        ui,
        "label1",
        LABEL1,
        designer_rect(r, [43, 13], [406, 16]),
        r.right(),
    );
    let label2 = banner(
        ui,
        "label2",
        "Available Callsigns",
        designer_rect(r, [15, 42], [180, 25]),
        KHAKI,
    );
    let label3 = banner(
        ui,
        "label3",
        "Selected Callsigns",
        designer_rect(r, [288, 42], [180, 25]),
        PALE_GREEN,
    );
    if filter_box(
        ui,
        "tb_Watchlist_Callsigns",
        &mut dlg.all_filter,
        designer_rect(r, [15, 75], [180, 20]),
        label2.id,
    ) {
        dlg.all_sel.clear();
    }
    if filter_box(
        ui,
        "tb_Watchlist_Selected",
        &mut dlg.selected_filter,
        designer_rect(r, [288, 75], [180, 20]),
        label3.id,
    ) {
        dlg.selected_sel.clear();
    }
    let all = dlg.all.as_deref().unwrap_or_default();
    if grid(
        ui,
        "dgv_Watchlist_Callsigns",
        &filtered(all, &dlg.all_filter),
        &mut dlg.all_sel,
        designer_rect(r, [15, 101], [180, 280]),
    ) && loaded
    {
        dlg.add();
    }
    if grid(
        ui,
        "dgv_Watchlist_Selected",
        &filtered(&dlg.selected, &dlg.selected_filter),
        &mut dlg.selected_sel,
        designer_rect(r, [288, 101], [180, 280]),
    ) && loaded
    {
        dlg.remove();
    }
    // `bw_Watchlist_Fill_RunWorkerCompleted` enables the arrows and OK.
    let (add, remove, remove_all, ok) = ui
        .add_enabled_ui(loaded, |ui| {
            let add = widgets::grown_button(
                ui,
                "btn_Watchlist_Add",
                ">",
                designer_rect(r, [207, 176], [70, 30]),
            )
            .on_hover_text("Add selected call to watchlist.")
            .clicked();
            let remove = widgets::grown_button(
                ui,
                "btn_Watchlist_Remove",
                "<",
                designer_rect(r, [207, 226], [70, 30]),
            )
            .on_hover_text("Remove selected call from watchlist.")
            .clicked();
            let remove_all = widgets::grown_button(
                ui,
                "btn_Watchlist_RemoveAll",
                "<<",
                designer_rect(r, [207, 274], [70, 30]),
            )
            .on_hover_text("Remove all calls from watchlist.")
            .clicked();
            let ok = widgets::grown_button(
                ui,
                "btn_Watchlist_OK",
                "OK",
                designer_rect(r, [153, 402], [75, 23]),
            )
            .clicked();
            (add, remove, remove_all, ok)
        })
        .inner;
    let cancel = widgets::grown_button(
        ui,
        "btn_Watchlist_Cancel",
        "Cancel",
        designer_rect(r, [245, 402], [75, 23]),
    )
    .clicked();
    if add {
        dlg.add();
    }
    if remove {
        dlg.remove();
    }
    if remove_all {
        dlg.remove_all();
    }
    widgets::status_strip(
        ui,
        "ss_Watchlist_Main",
        "tsl_Watchlist_Main",
        dlg.status(),
        designer_rect(r, [0, 435], [484, 22]),
    );
    (ok, cancel)
}

/// A bold label with a background colour, its text centred (`label2`, `label3`:
/// `TextAlign = MiddleCenter`). The text is black, as on the C# light background.
fn banner(ui: &mut egui::Ui, name: &str, text: &str, rect: Rect, fill: Color32) -> egui::Response {
    ui.painter().rect_filled(rect, 0.0, fill);
    trace::record(ui, name, Kind::Text, text, rect);
    trace::painted(ui, name, Some(text), |ui| {
        ui.put(
            rect,
            egui::Label::new(RichText::new(text).strong().color(Color32::BLACK)).extend(),
        )
    })
}

/// A filter `TextBox` (`CharacterCasing = Upper`): typed text is upper-cased. True if the text
/// changed.
fn filter_box(
    ui: &mut egui::Ui,
    name: &str,
    text: &mut String,
    rect: Rect,
    label: egui::Id,
) -> bool {
    let changed = widgets::text_box(ui, name, text, rect)
        .labelled_by(label)
        .changed();
    if changed {
        *text = text.to_uppercase();
    }
    changed
}

/// A read-only `DataGridView` at `rect` with the columns Call and Locator, filling its width,
/// no row headers, a light grey border round each cell, full-row multi-select: a click selects
/// a row, Ctrl (Cmd) adds or removes one, Shift selects a range. True if a row was
/// double-clicked (`CellContentDoubleClick`).
fn grid(ui: &mut egui::Ui, name: &str, rows: &[&Station], sel: &mut Selection, rect: Rect) -> bool {
    trace::scope(ui, name, rect, |ui| {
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
        let spacing = child.spacing().item_spacing.x;
        let width = ((inner.width() - spacing) / 2.0 - spacing).max(0.0);
        // The header, the spacing below it and the scroll body fill the grid.
        let body = (inner.height() - HEADER_HEIGHT - child.spacing().item_spacing.y).max(0.0);
        let mut clicked = None;
        let mut double = false;
        TableBuilder::new(&mut child)
            .id_salt(name)
            .sense(Sense::click())
            .auto_shrink([false, false])
            .min_scrolled_height(0.0)
            .max_scroll_height(body)
            .columns(Column::exact(width).clip(true), COLUMNS.len())
            .header(HEADER_HEIGHT, |mut head| {
                for c in COLUMNS {
                    head.col(|ui| {
                        ui.add(egui::Label::new(RichText::new(c).strong()).truncate());
                    });
                }
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, rows.len(), |mut row| {
                    let s = rows[row.index()];
                    let marked = sel.rows.contains(s);
                    for text in [&s.0, &s.1] {
                        let (_, response) = row.col(|ui| {
                            let cell = ui.max_rect();
                            let mut rich = RichText::new(text.as_str());
                            if marked {
                                ui.painter()
                                    .rect_filled(cell, 0.0, ui.visuals().selection.bg_fill);
                                rich = rich.color(ui.visuals().selection.stroke.color);
                            }
                            // `CellPainting`: a light grey border round each cell.
                            ui.painter().rect_stroke(
                                cell,
                                0.0,
                                egui::Stroke::new(1.0, Color32::LIGHT_GRAY),
                                egui::StrokeKind::Inside,
                            );
                            // Not selectable: a click on the text is the row's.
                            ui.add(egui::Label::new(rich).truncate().selectable(false));
                        });
                        if response.clicked() {
                            clicked = Some(s);
                        }
                        double |= response.double_clicked();
                    }
                });
            });
        if let Some(s) = clicked {
            let modifiers = ui.input(|i| i.modifiers);
            sel.click(rows, s, modifiers);
        }
        double
    })
}
