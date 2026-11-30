//! A `DateTimePicker` drawn as a single-line text field in the C# `CustomFormat` (D-054).
//!
//! A C# picker can never hold an invalid value; this field can, while the user types. Untouched
//! it keeps the stored value, seconds included, which the format does not show; edited, it holds
//! what its text reads in the format (seconds 0), or nothing while the text does not parse.

use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use eframe::egui::{self, Rect, Response, Ui};

/// The C# `CustomFormat` "yyyy-MM-dd HH:mm".
pub const MINUTES: &str = "%Y-%m-%d %H:%M";

/// The C# `Short` date, as the ISO date "yyyy-MM-dd" instead of the locale's.
pub const DATE: &str = "%Y-%m-%d";

/// A date and time field: `dtp_SetTimeDlg_Start`, `dtp_History_Date` and the traffic pickers.
pub struct TimeField {
    stored: DateTime<Utc>,
    text: String,
    edited: bool,
    format: &'static str,
}

impl TimeField {
    /// A field showing `stored` in `format` ([`MINUTES`] or [`DATE`]).
    pub fn new(stored: DateTime<Utc>, format: &'static str) -> Self {
        Self {
            stored,
            text: stored.format(format).to_string(),
            edited: false,
            format,
        }
    }

    /// The time the field holds: the stored time while the text is not edited, else the text
    /// read in the format (seconds 0; a date alone is midnight), `None` while it does not parse.
    pub fn value(&self) -> Option<DateTime<Utc>> {
        if self.edited {
            parse(self.text.trim(), self.format)
        } else {
            Some(self.stored)
        }
    }

    /// Whether the user changed the text.
    pub fn edited(&self) -> bool {
        self.edited
    }

    /// Draw the field `name` at its Designer `rect`: a single-line text box on the dialog key
    /// router ([`widgets::single_line`]), disabled unless `enabled`. It records its painted text
    /// as a [`trace::Fit`]. Edited text that does not parse shows the format on hover.
    pub fn show(&mut self, ui: &mut Ui, name: &str, rect: Rect, enabled: bool) -> Response {
        trace::record(ui, name, Kind::Text, "", rect);
        let text = &mut self.text;
        let response = trace::painted(ui, name, None, |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                widgets::single_line(
                    ui,
                    rect,
                    egui::TextEdit::singleline(text)
                        .desired_width(rect.width())
                        .min_size(rect.size()),
                )
            })
            .inner
        });
        if response.changed() {
            self.edited = true;
        }
        if self.edited && self.value().is_none() {
            response.on_hover_text(format!("Enter the time as {}", csharp(self.format)))
        } else {
            response
        }
    }
}

/// `format` in the C# notation ("yyyy-MM-dd HH:mm").
fn csharp(format: &str) -> String {
    format
        .replace("%Y", "yyyy")
        .replace("%m", "MM")
        .replace("%d", "dd")
        .replace("%H", "HH")
        .replace("%M", "mm")
}

/// `text` read in `format`: a date and time, or a date at midnight.
fn parse(text: &str, format: &str) -> Option<DateTime<Utc>> {
    if format.contains("%H") {
        NaiveDateTime::parse_from_str(text, format)
            .ok()
            .map(|t| t.and_utc())
    } else {
        NaiveDate::parse_from_str(text, format)
            .ok()
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .map(|t| t.and_utc())
    }
}
