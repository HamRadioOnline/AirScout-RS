//! `SetTimeDlg` (MapDlg.cs:3529): the time source and the offline time (UTC), on the shared
//! Designer frame (D-051). The `DateTimePicker` is a text field in its `CustomFormat` (D-054).

use crate::ui::forms::dialog::DesignerDialog;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::time_field::{self, TimeField};
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::ui::options::fields::fitted_wrapped_label;
use chrono::{DateTime, Utc};
use eframe::egui::{self, vec2, Rect};

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "set_time_dlg";

/// The Designer caption (`SetTimeDlg.Designer.cs:104`), a visible placeholder.
pub const CAPTION: &str = "SetTimeDlg";

/// `label1.Text`.
const LABEL1: &str = "You can set online/offline mode here and set a start time for offline mode.";

/// `cb_Time_Online.Text`.
const ONLINE: &str = "Online mode: use current PC time (Default).";

/// The values being edited.
pub struct SetTimeDlg {
    /// `cb_Time_Online`.
    pub online: bool,
    /// Whether the user toggled `cb_Time_Online`.
    online_edited: bool,
    /// `dtp_SetTimeDlg_Start`.
    pub field: TimeField,
}

/// What OK writes: only the values the user edited, `None` for an untouched control (a stored
/// setting is never rewritten by a control the user did not edit).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SetTime {
    /// `Time_Mode_Online`, when `cb_Time_Online` was toggled.
    pub online: Option<bool>,
    /// `Time_Offline`, when the field was edited and online is not checked.
    pub offline: Option<DateTime<Utc>>,
}

/// What the user did with the dialog this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetTimeResult {
    Open,
    Ok(SetTime),
    Cancel,
}

impl SetTimeDlg {
    pub fn new(online: bool, offline: DateTime<Utc>) -> Self {
        Self {
            online,
            online_edited: false,
            field: TimeField::new(offline, time_field::MINUTES),
        }
    }

    /// What OK gives now, or `None` while OK is disabled. It holds only the edited values: the
    /// mode when `cb_Time_Online` was toggled, and the field's time when it was edited and
    /// online is not checked (a disabled field writes nothing, whatever it holds). Offline, an
    /// edited text that does not parse disables OK (a C# picker cannot hold an invalid value).
    pub fn ok(&self) -> Option<SetTimeResult> {
        let online = self.online_edited.then_some(self.online);
        let offline = if self.online || !self.field.edited() {
            None
        } else {
            Some(self.field.value()?)
        };
        Some(SetTimeResult::Ok(SetTime { online, offline }))
    }

    /// Draw the dialog at its Designer layout (392×174). OK and Enter (the `AcceptButton`) give
    /// [`Self::ok`], read after both controls took this pass's input (a routed Enter is
    /// delivered in the same pass); Cancel and the × cancel; there is no `CancelButton`, so
    /// Escape does nothing.
    pub fn show(&mut self, ctx: &egui::Context) -> SetTimeResult {
        let ((ok, clicked_ok, cancel), input) =
            DesignerDialog::new(DIALOG_ID, CAPTION, vec2(392.0, 174.0))
                .accept_button(true)
                .show(ctx, |ui, client| {
                    let r = client.rect;
                    let label = fitted_wrapped_label(
                        ui,
                        "label1",
                        LABEL1,
                        designer_rect(r, [52, 9], [292, 45]),
                    );
                    if grown_checkbox(
                        ui,
                        "cb_Time_Online",
                        ONLINE,
                        &mut self.online,
                        designer_rect(r, [70, 66], [229, 17]),
                    )
                    .changed()
                    {
                        self.online_edited = true;
                    }
                    // `cb_Time_Online_CheckedChanged` (SetTimeDlg.cs:20-23).
                    let enabled = !self.online;
                    self.field
                        .show(
                            ui,
                            "dtp_SetTimeDlg_Start",
                            designer_rect(r, [129, 98], [125, 20]),
                            enabled,
                        )
                        .labelled_by(label.id);
                    let ok = self.ok();
                    let clicked_ok = ui
                        .add_enabled_ui(ok.is_some(), |ui| {
                            widgets::button(
                                ui,
                                "btn_SetTimeDlg_OK",
                                "OK",
                                designer_rect(r, [108, 133], [75, 23]),
                            )
                        })
                        .inner
                        .clicked();
                    let cancel = widgets::button(
                        ui,
                        "btn_SetTimeDlg_Cancel",
                        "Cancel",
                        designer_rect(r, [189, 133], [75, 23]),
                    )
                    .clicked();
                    (ok, clicked_ok, cancel)
                });
        match ok {
            Some(result) if clicked_ok || input.enter => result,
            _ if cancel || input.close => SetTimeResult::Cancel,
            _ => SetTimeResult::Open,
        }
    }
}

/// A check box at its Designer `rect`, left-aligned on one line, grown to the right to fit its
/// egui text (never below the Designer size, D-004). It records its painted text.
fn grown_checkbox(
    ui: &mut egui::Ui,
    name: &str,
    text: &str,
    value: &mut bool,
    rect: Rect,
) -> egui::Response {
    let spacing = ui.spacing();
    let icon = spacing.icon_width + spacing.icon_spacing + 2.0 * spacing.button_padding.x;
    // egui 0.37 lays the check box text out in `TextStyle::Body`.
    let font = egui::TextStyle::Body.resolve(ui.style());
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x;
    let rect = Rect::from_min_size(
        rect.min,
        vec2(rect.width().max((icon + width).ceil()), rect.height()),
    );
    trace::record(ui, name, Kind::Text, text, rect);
    trace::painted(ui, name, None, |ui| {
        widgets::put_left(ui, rect, egui::Checkbox::new(value, text))
    })
}
