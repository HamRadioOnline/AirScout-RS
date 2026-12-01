//! `DeleteSingleStationDlg`: find a station by call and remove one call/locator combination,
//! with its QRV entries, from the local station database.
//!
//! Drawn on the shared Designer frame (D-051) at its Designer layout
//! (`DeleteSingleStationDlg.Designer.cs`). The C# Delete button has no handler; the port deletes,
//! after a question (Decision 8, D-059).

use crate::app::AppState;
use crate::maintenance::{locations_pattern, MaintenanceJob};
use crate::ui::forms::dialog::DesignerDialog;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::ui::options::fields::fitted_wrapped_label;
use crate::ui::palette;
use eframe::egui::{self, pos2, vec2, ComboBox, Rect, RichText, TextEdit};

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "delete_station_dlg";

/// The Designer caption.
pub const CAPTION: &str = "Delete Single Station";

/// The client: the Designer 485×220 and the Rust-only status row below the buttons (D-059).
const CLIENT: egui::Vec2 = vec2(485.0, 244.0);

/// Verbatim `label1.Text` of the resource file.
pub const HELP: &str = "Use this dialog to find and remove a single station/locator combination from the local station database. \nCAUTION: You can only remove own entries permanently. If a station/locator combination is part of the global database it would be re-inserted on next update.";

/// The dialog state. It holds calls and locators, so it has no `Debug`.
#[derive(Default)]
pub struct DeleteStationDlg {
    /// The opening of the dialog this state belongs to (`MaintState::dlg_seq`).
    pub instance: u64,
    /// The call field, upper-cased and trimmed.
    pub call: String,
    /// The chosen locator.
    pub loc: String,
    /// The stations that match the call field (`call`, `loc`).
    pub found: Vec<(String, String)>,
    pub error: Option<String>,
    /// Id of the confirmed `DeleteStation` job this dialog waits for.
    pub delete_job: Option<u64>,
    /// Bumped by every edit of the call text.
    revision: u64,
    /// The lookup to start (pattern, revision), once the maintenance slot is free.
    wanted: Option<(String, u64)>,
    /// The running lookup (job id, revision).
    pending: Option<(u64, u64)>,
    /// The `cb_Call` list was open in the last pass.
    dropped: bool,
}

impl DeleteStationDlg {
    /// The dialog of opening `instance`.
    pub fn new(instance: u64) -> Self {
        Self {
            instance,
            ..Self::default()
        }
    }

    /// The revision of the call text.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The call field was typed in: upper-cased and trimmed (`cb_Call_TextChanged`). Every
    /// typed edit is a new revision, also one that normalises to the same call (a trailing
    /// blank): the lookup it wanted or waits for, the matches and the locator are dropped.
    fn edit_call(&mut self, text: &str) {
        self.call = text.to_uppercase().trim().to_string();
        self.revision += 1;
        self.wanted = None;
        self.pending = None;
        self.found.clear();
        self.loc.clear();
    }

    /// A call was picked from the `cb_Call` list (`cb_Call_SelectedIndexChanged`): a new
    /// revision that keeps the matches it was picked from, so `cb_Locator` lists the locators
    /// of that call (Decision 8).
    fn pick_call(&mut self, call: String) {
        if call == self.call {
            return;
        }
        self.call = call;
        self.revision += 1;
        self.wanted = None;
        self.pending = None;
        self.fix_loc();
    }

    /// The `cb_Call` list opened (`cb_Call_DropDown`): `Some("%TEXT%")` when the field holds at
    /// least two characters and no lookup of this revision is wanted or running yet. The dialog
    /// then wants that lookup until [`show`] starts it.
    pub fn dropdown_query(&mut self) -> Option<String> {
        let p = locations_pattern(&self.call)?;
        let current = |r: u64| r == self.revision;
        if self.wanted.as_ref().is_some_and(|(_, r)| current(*r))
            || self.pending.is_some_and(|(_, r)| current(r))
        {
            return None;
        }
        self.wanted = Some((p.clone(), self.revision));
        Some(p)
    }

    /// The lookup to start now, if one is wanted for the current revision.
    fn wanted_lookup(&self) -> Option<String> {
        self.wanted
            .as_ref()
            .filter(|(_, r)| *r == self.revision)
            .map(|(p, _)| p.clone())
    }

    /// Whether `job_id` is the lookup this dialog waits for, for the current revision.
    fn is_pending(&self, job_id: u64) -> bool {
        self.pending == Some((job_id, self.revision))
    }

    /// The answer of lookup `job_id`: taken only when it is the pending lookup of the current
    /// call text. True if it was taken.
    pub fn set_locations(&mut self, job_id: u64, v: Vec<(String, String)>) -> bool {
        if !self.is_pending(job_id) {
            return false;
        }
        self.pending = None;
        self.found = v;
        self.error = None;
        self.fix_loc();
        true
    }

    /// The failure of lookup `job_id`: shown only when it is the pending lookup of the current
    /// call text. True if it was shown.
    pub fn lookup_failed(&mut self, job_id: u64, e: String) -> bool {
        if !self.is_pending(job_id) {
            return false;
        }
        self.pending = None;
        self.error = Some(e);
        true
    }

    /// The confirmed delete `job_id` finished: the selection is cleared. True if it was this
    /// dialog's delete.
    pub fn delete_finished(&mut self, job_id: u64) -> bool {
        if self.delete_job != Some(job_id) {
            return false;
        }
        self.delete_job = None;
        self.deleted();
        true
    }

    /// The confirmed delete `job_id` failed: its text is shown. True if it was this dialog's
    /// delete.
    pub fn delete_failed(&mut self, job_id: u64, e: String) -> bool {
        if self.delete_job != Some(job_id) {
            return false;
        }
        self.delete_job = None;
        self.error = Some(e);
        true
    }

    /// Keep the locator among those of the chosen call, else take the first.
    fn fix_loc(&mut self) {
        if !self.locs().any(|l| *l == self.loc) {
            let first = self.locs().next().cloned().unwrap_or_default();
            self.loc = first;
        }
    }

    /// A station was deleted: the matches are out of date and the locator is gone; the next
    /// drop-down looks again.
    fn deleted(&mut self) {
        self.found.clear();
        self.loc.clear();
        self.error = None;
    }

    /// The locators of the chosen call.
    pub fn locs(&self) -> impl Iterator<Item = &String> {
        self.found
            .iter()
            .filter(|(c, _)| *c == self.call)
            .map(|(_, l)| l)
    }

    /// The matched calls, each once, in answer order. The station query orders by call
    /// (`StationDb::locations_like`), so a call's locators are adjacent and one linear pass
    /// drops the repeats.
    pub fn calls(&self) -> impl Iterator<Item = &str> {
        debug_assert!(
            self.found.is_sorted_by(|a, b| a.0 <= b.0),
            "the station query answers sorted by call"
        );
        let mut last: Option<&str> = None;
        self.found.iter().filter_map(move |(c, _)| {
            let c = c.as_str();
            (last != Some(c)).then(|| {
                last = Some(c);
                c
            })
        })
    }

    /// The text of the Rust-only status label: the last failure on one line (D-058).
    fn status_text(&self) -> String {
        self.error
            .as_deref()
            .map(|e| e.split('\n').map(str::trim).collect::<Vec<_>>().join(" "))
            .unwrap_or_default()
    }

    /// The controls at their Designer rects; whether Delete and Cancel were clicked and whether
    /// the `cb_Call` list opened.
    fn body(&mut self, ui: &mut egui::Ui, r: Rect, enabled: bool) -> (bool, bool, bool) {
        fitted_wrapped_label(ui, "label1", HELP, designer_rect(r, [12, 19], [464, 92]));
        let call_rect = designer_rect(r, [55, 132], [121, 21]);
        let call_label = widgets::auto_label(
            ui,
            "label2",
            "Call:",
            designer_rect(r, [22, 135], [27, 13]),
            call_rect.left(),
        );
        let opened = self.call_combo(ui, call_rect, call_label.id);
        let loc_rect = designer_rect(r, [279, 132], [121, 21]);
        let loc_label = widgets::auto_label(
            ui,
            "label3",
            "Locator:",
            designer_rect(r, [223, 135], [46, 13]),
            loc_rect.left(),
        );
        self.locator_combo(ui, loc_rect, loc_label.id);
        let ok = enabled && !self.call.is_empty() && !self.loc.is_empty();
        let delete = delete_button(ui, designer_rect(r, [55, 173], [121, 35]), ok).clicked();
        let cancel = widgets::button(
            ui,
            "btn_Cancel",
            "Cancel",
            designer_rect(r, [279, 173], [121, 35]),
        )
        .clicked();
        widgets::label_truncated(
            ui,
            "lbl_DeleteStation_Status",
            &self.status_text(),
            designer_rect(r, [12, 214], [464, 18]),
        );
        (delete, cancel, opened)
    }

    /// `cb_Call` (`DropDownStyle = DropDown`) at `rect`: an editable single-line field and, at
    /// its right end, a square drop-down button listing the matched calls. Whether the list
    /// opened in this pass.
    fn call_combo(&mut self, ui: &mut egui::Ui, rect: Rect, label: egui::Id) -> bool {
        trace::record(ui, "cb_Call", Kind::Text, "", rect);
        let arrow = rect.height();
        let field = Rect::from_min_size(rect.min, vec2(rect.width() - arrow, rect.height()));
        let mut text = self.call.clone();
        // The fit is the field's text; the button paints only the arrow.
        let typed = trace::painted(ui, "cb_Call", None, |ui| {
            widgets::single_line(
                ui,
                field,
                TextEdit::singleline(&mut text)
                    .desired_width(field.width())
                    .min_size(field.size()),
            )
        })
        .labelled_by(label)
        .changed();
        if typed {
            self.edit_call(&text);
        }
        let mut picked = None;
        let button =
            Rect::from_min_size(pos2(field.right(), rect.top()), vec2(arrow, rect.height()));
        let open = ui
            .scope_builder(egui::UiBuilder::new().max_rect(button), |ui| {
                // The button holds only the arrow, inside the Designer rect.
                let spacing = ui.spacing_mut();
                spacing.interact_size = button.size();
                spacing.item_spacing.x = 0.0;
                spacing.button_padding.x = 2.0;
                let r = ComboBox::from_id_salt("cb_Call")
                    .selected_text("")
                    .width(button.width())
                    .height(400.0)
                    .show_ui(ui, |ui| {
                        ui.set_min_width(rect.width());
                        for c in self.calls() {
                            if ui.selectable_label(c == self.call, c).clicked() {
                                picked = Some(c.to_owned());
                            }
                        }
                    });
                r.response.labelled_by(label);
                r.inner.is_some()
            })
            .inner;
        if let Some(c) = picked {
            self.pick_call(c);
        }
        let opened = open && !self.dropped;
        self.dropped = open;
        opened
    }

    /// `cb_Locator` at `rect`: the locators of the chosen call (Decision 8).
    fn locator_combo(&mut self, ui: &mut egui::Ui, rect: Rect, label: egui::Id) {
        trace::record(ui, "cb_Locator", Kind::Text, "", rect);
        let locs: Vec<String> = self.locs().cloned().collect();
        trace::painted(ui, "cb_Locator", None, |ui| {
            widgets::scoped(ui, rect, |ui| {
                // the box is as high as its Designer rect
                ui.spacing_mut().interact_size.y = rect.height();
                ComboBox::from_id_salt("cb_Locator")
                    .width(rect.width())
                    .truncate()
                    .selected_text(self.loc.clone())
                    .show_ui(ui, |ui| {
                        for l in locs {
                            ui.selectable_value(&mut self.loc, l.clone(), l);
                        }
                    })
                    .response
                    .labelled_by(label);
            });
        });
    }
}

/// `btn_Delete`: bold [`palette::DELETE_TEXT`] on [`palette::DELETE_BG`]; enabled with a call and a locator while maintenance
/// may run.
fn delete_button(ui: &mut egui::Ui, rect: Rect, enabled: bool) -> egui::Response {
    trace::record(ui, "btn_Delete", Kind::Text, "Delete", rect);
    trace::painted(ui, "btn_Delete", None, |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            ui.put(
                rect,
                egui::Button::new(
                    RichText::new("Delete")
                        .strong()
                        .color(palette::DELETE_TEXT.of(ui)),
                )
                .fill(palette::DELETE_BG.of(ui)),
            )
        })
        .inner
    })
}

/// Draw the dialog; asks for the delete through the app (which asks the user first). Escape,
/// the × and Cancel close it (`CancelButton = btn_Cancel`); the form has no `AcceptButton`.
pub fn show(ctx: &egui::Context, state: &mut AppState) {
    let Some(mut dlg) = state.maint.station_dlg.take() else {
        return;
    };
    let enabled = state.maintenance_allowed();
    let ((delete, cancel, opened), input) = DesignerDialog::new(DIALOG_ID, CAPTION, CLIENT)
        .cancel_button(true)
        .show(ctx, |ui, client| dlg.body(ui, client.rect, enabled));
    // the locators of another call are no choice
    dlg.fix_loc();
    if cancel || input.close || input.escape {
        return;
    }
    if delete {
        let job = MaintenanceJob::DeleteStation {
            call: dlg.call.clone(),
            loc: dlg.loc.clone(),
        };
        if let Err(e) = state.request_maintenance(job) {
            dlg.error = Some(e);
        }
    }
    if opened {
        dlg.dropdown_query();
    }
    // While another maintenance job holds the slot the lookup waits and is tried again in the
    // next pass; an edit of the call text drops it.
    if let Some(p) = dlg
        .wanted_lookup()
        .filter(|_| state.maint.running.is_none())
    {
        let revision = dlg.revision;
        dlg.wanted = None;
        match state.request_locations(p) {
            // answered by `set_locations`; until then the list is as it was
            Ok(id) => dlg.pending = Some((id, revision)),
            Err(e) => dlg.error = Some(e),
        }
    }
    state.maint.station_dlg = Some(dlg);
}
