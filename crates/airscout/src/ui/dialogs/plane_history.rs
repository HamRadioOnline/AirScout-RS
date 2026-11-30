//! `PlaneHistoryDlg`: export the position history of one plane, chosen by hex or by call
//! (PlaneHistoryDlg.cs), on the shared Designer frame (D-051) at its Designer layout
//! (`PlaneHistoryDlg.Designer.cs`). The lists come from the `PlaneLists` job; typing in one field
//! clears the other (`cb_Hex_TextChanged`, `cb_Call_TextChanged`). `tsl_Status` shows the texts
//! of the dialog's own jobs (D-052); Export writes `<data>/Tmp/<C# name>` (D-055).

use crate::exports::HexOrCall;
use crate::ui::forms::dialog::DesignerDialog;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::ui::options::fields::fitted_wrapped_label;
use chrono::{DateTime, Utc};
use eframe::egui::{self, pos2, vec2, Rect};

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "plane_history_dlg";

/// The Designer caption (`PlaneHistoryDlg.Designer.cs:169`), a visible placeholder.
pub const CAPTION: &str = "PlaneHistoryDlg";

/// The Designer client.
const CLIENT: egui::Vec2 = vec2(352.0, 262.0);

/// `label4.Text`, its line break normalised (the space before it is the Designer's).
const LABEL4: &str = "Use this dialog to export a single aircraft's position history. \n\
You can select the aircraft by Hex or by Call.";

/// The status while the lists load (`bw_GetHexAndCalls_DoWork`).
pub const COLLECTING: &str = "Collecting data, please wait...";
/// The status after the lists, and after an Export with nothing typed.
pub const READY: &str = "Ready.";
/// The status when the lists job ended without its lists.
pub const CANCELLED: &str = "Cancelled.";
/// The status when Export starts (`btn_Export_Click`).
pub const GETTING: &str = "Getting positions...";

/// Entries of a drop-down shown at once; the lists can hold many thousands.
const SHOWN: usize = 200;

/// What the user did with the dialog this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaneHistoryResult {
    Open,
    Close,
    Export(HexOrCall),
}

pub struct PlaneHistoryDlg {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    /// The lists arrived; the combos and Export stay disabled before.
    pub loaded: bool,
    /// The lists job ended without the lists; the combos and Export stay disabled.
    pub cancelled: bool,
    /// The open of the dialog (`AnalysisUi::dlg_seq`); its jobs are owned by
    /// `JobOwner::Plane { instance }`.
    pub instance: u64,
    /// Id of the job the dialog started last (the lists or an export).
    pub job_id: u64,
    /// The job `job_id` is an export: closing the dialog lets it finish.
    pub exporting: bool,
    /// The text of `tsl_Status`: the texts of the dialog's own jobs.
    pub status: String,
    /// The lists job failed (its text is the status "error: …").
    pub error: Option<String>,
    pub hexes: Vec<String>,
    pub calls: Vec<String>,
    pub hex: String,
    pub call: String,
}

impl PlaneHistoryDlg {
    /// The dialog as `PlaneHistoryDlg_Load` leaves it: waiting for its lists, which report
    /// [`COLLECTING`] first.
    pub fn new(from: DateTime<Utc>, to: DateTime<Utc>) -> Self {
        Self {
            from,
            to,
            loaded: false,
            cancelled: false,
            instance: 0,
            job_id: 0,
            exporting: false,
            status: COLLECTING.to_string(),
            error: None,
            hexes: Vec::new(),
            calls: Vec::new(),
            hex: String::new(),
            call: String::new(),
        }
    }

    /// The lists are still to come.
    pub fn waiting(&self) -> bool {
        !self.loaded && !self.cancelled && self.error.is_none()
    }

    /// The lists job failed: stop waiting.
    pub fn fail(&mut self, error: String) {
        self.error = Some(error);
    }

    /// The lists job ended without the lists (`CancellationPending` in
    /// `bw_GetHexAndCalls_RunWorkerCompleted`): say so, and keep the combos disabled.
    pub fn cancel(&mut self) {
        if self.waiting() {
            self.cancelled = true;
            self.status = CANCELLED.to_string();
        }
    }

    pub fn set_lists(&mut self, hexes: Vec<String>, calls: Vec<String>) {
        (self.hexes, self.calls, self.loaded) = (hexes, calls, true);
    }

    /// The hex if one is typed, else the call (as in `btn_Export_Click`); `None` if both are empty.
    pub fn key(&self) -> Option<HexOrCall> {
        let (h, c) = (self.hex.trim(), self.call.trim());
        if !h.is_empty() {
            Some(HexOrCall::Hex(h.to_string()))
        } else if !c.is_empty() {
            Some(HexOrCall::Call(c.to_string()))
        } else {
            None
        }
    }

    /// `btn_Export_Click`: "Getting positions..." and the export of the key; with nothing typed
    /// only "Ready.".
    fn export(&mut self) -> PlaneHistoryResult {
        match self.key() {
            Some(k) => {
                self.status = GETTING.to_string();
                PlaneHistoryResult::Export(k)
            }
            None => {
                self.status = READY.to_string();
                PlaneHistoryResult::Open
            }
        }
    }

    /// Draw the dialog at its Designer layout (352×262); `can_export` is false while another job
    /// runs. Export and Enter (the `AcceptButton`) export once the lists are in, read after both
    /// combos took this pass's input; Close, Escape (the `CancelButton`) and the × close.
    pub fn show(&mut self, ctx: &egui::Context, can_export: bool) -> PlaneHistoryResult {
        let can_export = can_export && self.loaded;
        let ((export, close), input) = DesignerDialog::new(DIALOG_ID, CAPTION, CLIENT)
            .accept_button(true)
            .cancel_button(true)
            .show(ctx, |ui, client| self.body(ui, client.rect, can_export));
        if close || input.close || input.escape {
            PlaneHistoryResult::Close
        } else if can_export && (export || input.enter) {
            self.export()
        } else {
            PlaneHistoryResult::Open
        }
    }

    /// The Designer controls; returns whether Export and Close were clicked.
    fn body(&mut self, ui: &mut egui::Ui, r: Rect, can_export: bool) -> (bool, bool) {
        fitted_wrapped_label(ui, "label4", LABEL4, designer_rect(r, [18, 9], [312, 65]));
        // `PlaneHistoryDlg_Load` disables the combos until the lists are in.
        let enabled = self.loaded;
        let combo_left = designer_rect(r, [118, 0], [0, 0]).left();
        let label1 = widgets::auto_label(
            ui,
            "label1",
            "Hex:",
            designer_rect(r, [77, 97], [29, 13]),
            combo_left,
        );
        let hex = designer_rect(r, [118, 94], [121, 24]);
        if ui
            .add_enabled_ui(enabled, |ui| {
                combo(ui, "cb_Hex", &mut self.hex, &self.hexes, hex, label1.id)
            })
            .inner
        {
            self.call.clear();
        }
        widgets::auto_label(
            ui,
            "label3",
            "or",
            designer_rect(r, [164, 128], [16, 13]),
            r.right(),
        );
        let label2 = widgets::auto_label(
            ui,
            "label2",
            "Call:",
            designer_rect(r, [77, 152], [27, 13]),
            combo_left,
        );
        let call = designer_rect(r, [118, 152], [121, 24]);
        if ui
            .add_enabled_ui(enabled, |ui| {
                combo(ui, "cb_Call", &mut self.call, &self.calls, call, label2.id)
            })
            .inner
        {
            self.hex.clear();
        }
        let export = ui
            .add_enabled_ui(can_export, |ui| {
                widgets::grown_button(
                    ui,
                    "btn_Export",
                    "Export",
                    designer_rect(r, [118, 199], [54, 23]),
                )
            })
            .inner
            .clicked();
        let close = widgets::grown_button(
            ui,
            "btn_Close",
            "Close",
            designer_rect(r, [185, 199], [54, 23]),
        )
        .clicked();
        widgets::status_strip(
            ui,
            "ss_Main",
            "tsl_Status",
            &self.status,
            designer_rect(r, [0, 240], [352, 22]),
        );
        (export, close)
    }
}

/// A `ComboBox` with `DropDownStyle = DropDown` at its Designer `rect`: an editable single-line
/// field (Enter in it is the dialog's Enter) and, at its right end, a square drop-down button
/// listing the entries that start with the field's text. True if the text changed.
fn combo(
    ui: &mut egui::Ui,
    name: &str,
    text: &mut String,
    items: &[String],
    rect: Rect,
    label: egui::Id,
) -> bool {
    trace::record(ui, name, Kind::Text, "", rect);
    let arrow = rect.height();
    let field = Rect::from_min_size(rect.min, vec2(rect.width() - arrow, rect.height()));
    let mut changed = widgets::single_line(
        ui,
        field,
        egui::TextEdit::singleline(text)
            .desired_width(field.width())
            .min_size(field.size()),
    )
    .labelled_by(label)
    .changed();
    let button = Rect::from_min_size(pos2(field.right(), rect.top()), vec2(arrow, rect.height()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(button), |ui| {
        // The button holds only the arrow: no gap after the empty selected text, a slim padding,
        // so it stays inside the Designer rect.
        let spacing = ui.spacing_mut();
        spacing.interact_size = button.size();
        spacing.item_spacing.x = 0.0;
        spacing.button_padding.x = 2.0;
        egui::ComboBox::from_id_salt(name)
            .selected_text("")
            .width(button.width())
            .height(400.0)
            .show_ui(ui, |ui| {
                let prefix = text.trim().to_uppercase();
                let mut picked = None;
                for it in items.iter().filter(|i| i.starts_with(&prefix)).take(SHOWN) {
                    if ui.selectable_label(it == text, it).clicked() {
                        picked = Some(it.clone());
                    }
                }
                if let Some(p) = picked {
                    *text = p;
                    changed = true;
                }
            })
            .response
            .labelled_by(label);
    });
    changed
}
