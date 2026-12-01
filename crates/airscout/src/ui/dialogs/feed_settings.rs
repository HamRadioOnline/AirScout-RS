//! `PlaneFeedSettingsDlg`: the settings of one feed, opened per Options Planes slot.
//!
//! Drawn on the shared Designer frame (D-051) at its Designer layout
//! (`PlaneFeedSettingsDlg.Designer.cs`): `pg_Main` is a key/value editor over the feed's
//! settings table in place of the `PropertyGrid`, `lbl_Info` shows the feed's info and
//! `lbl_Version` the AirScout-RS version, as the C# Settings buttons set them
//! (`OptionsDlg.cs:2383-2441`). A Rust-only row below the groups holds Show credentials, a note
//! and OK, Default and Cancel (Decision 9, D-060).

use crate::ui::forms::dialog::{self, DesignerDialog};
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::ui::options::fields::fitted_wrapped_label;
use crate::ui::palette;
use as_feeds::registry::feed_by_name;
use as_settings::{FeedSettings, SettingsHost};
use eframe::egui::{self, vec2, Color32, DragValue, Rect, RichText, TextEdit};
use toml::{Table, Value};

/// The client: the Designer 784×441 and the Rust-only row below the groups (D-060).
const CLIENT: egui::Vec2 = vec2(784.0, 479.0);

/// The URL credential note of `lbl_FeedSettings_Note`.
pub const URL_NOTE: &str = "The web server serves this feed's URL with its username, password \
     and query string removed. A credential placed in the URL path is served as configured and \
     still reaches the network: do not put a token in the path.";

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "feed_settings_dlg";

/// The dialog state of one feed. It holds credentials, so its `Debug` prints no value.
pub struct FeedSettingsDlg {
    pub feed: String,
    /// The table being edited.
    table: Table,
    /// A value was edited, or Default was pressed.
    edited: bool,
    secret_keys: &'static [&'static str],
    /// `lbl_Info`: the feed's `info()`.
    info: &'static str,
    show_secrets: bool,
    /// Why the last OK was refused. Credential-free by the as-feeds contract.
    pub error: Option<String>,
}

/// `lbl_Version`: the feeds are built into AirScout-RS, so their version is the program's.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

// The table holds credentials: Debug never prints it.
impl std::fmt::Debug for FeedSettingsDlg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FeedSettingsDlg")
            .field("feed", &self.feed)
            .field("table", &format_args!("<{} keys>", self.table.len()))
            .field("edited", &self.edited)
            .field("show_secrets", &self.show_secrets)
            .field("error", &self.error)
            .finish()
    }
}

/// What the user did with the dialog this frame.
#[derive(Clone, PartialEq)]
pub enum FeedSettingsResult {
    Open,
    Ok(Table),
    /// OK without an edit: the stored table stays as it was.
    Unchanged,
    Cancel,
}

// The table holds credentials: Debug never prints it.
impl std::fmt::Debug for FeedSettingsResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open => f.write_str("Open"),
            Self::Ok(_) => f.write_str("Ok(<table>)"),
            Self::Unchanged => f.write_str("Unchanged"),
            Self::Cancel => f.write_str("Cancel"),
        }
    }
}

pub(crate) fn desktop_default_feed(name: &str) -> Option<Box<dyn as_feeds::PlaneFeed>> {
    let mut feed = feed_by_name(name)?;
    if name == "AirScoutServer" {
        let defaults = FeedSettings::for_host(SettingsHost::Desktop);
        feed.load_settings(defaults.get(name)?.as_table()?).ok()?;
    }
    Some(feed)
}

impl FeedSettingsDlg {
    /// Editor for `feed`, starting from `stored` (missing keys show the feed's defaults).
    pub fn new(feed: &str, stored: Option<&Table>) -> Option<Self> {
        let mut f = desktop_default_feed(feed)?;
        let mut error = None;
        if let Some(t) = stored {
            // an unusable stored table shows the defaults; say so, because OK after an edit
            // overwrites it (the message is credential-free by the as-feeds contract)
            if let Err(e) = f.load_settings(t) {
                f = desktop_default_feed(feed)?;
                error = Some(format!(
                    "Stored settings are invalid; OK after an edit replaces them with these \
                     values. {e}"
                ));
            }
        }
        Some(Self {
            feed: feed.to_string(),
            table: f.settings(),
            edited: false,
            secret_keys: f.secret_keys(),
            info: f.info(),
            show_secrets: false,
            error,
        })
    }

    /// The table being edited.
    pub fn table(&self) -> &Table {
        &self.table
    }

    /// Whether a value was edited, or Default was pressed.
    pub fn edited(&self) -> bool {
        self.edited
    }

    /// Set `key` to `value`, as an edit in the grid does.
    pub fn set(&mut self, key: &str, value: Value) {
        self.table.insert(key.to_owned(), value);
        self.edited = true;
    }

    /// "Default": the feed's own defaults.
    pub fn restore_defaults(&mut self) {
        if let Some(f) = desktop_default_feed(&self.feed) {
            self.table = f.settings();
        }
        self.edited = true;
        self.error = None;
    }

    /// OK: the table is stored only if a fresh feed accepts it.
    pub fn try_ok(&mut self) -> Option<Table> {
        let Some(mut f) = feed_by_name(&self.feed) else {
            self.error = Some(format!("unknown feed {}", self.feed));
            return None;
        };
        match f.load_settings(&self.table) {
            Ok(()) => {
                self.error = None;
                let mut table = self.table.clone();
                as_settings::canonicalize_feed_table(&self.feed, &mut table);
                Some(table)
            }
            Err(e) => {
                self.error = Some(e.to_string());
                None
            }
        }
    }

    /// The feed's info text (`lbl_Info`).
    pub fn info(&self) -> &'static str {
        self.info
    }

    /// The text of `lbl_FeedSettings_Note`: the last failure on one line (D-058), else the URL
    /// credential note.
    fn note(&self) -> (String, bool) {
        match &self.error {
            Some(e) => (
                e.split('\n').map(str::trim).collect::<Vec<_>>().join(" "),
                true,
            ),
            None => (URL_NOTE.to_owned(), false),
        }
    }

    /// Draw the dialog on the Designer frame (D-051): the three Designer groups and the
    /// Rust-only row below them (D-060). The form has no `AcceptButton` and no `CancelButton`,
    /// so Enter and Escape do nothing; the × is Cancel. OK without an edit is `Unchanged`: the
    /// stored table stays as it was. OK after an edit or Default stores the table a fresh feed
    /// accepts, canonical.
    pub fn show(&mut self, ctx: &egui::Context) -> FeedSettingsResult {
        let caption = self.feed.clone();
        let ((ok, default, cancel), input) = DesignerDialog::new(DIALOG_ID, &caption, CLIENT)
            .show(ctx, |ui, client| self.body(ui, client.rect));
        // Decided after every control of the body has taken this pass's input.
        if input.close || cancel {
            return FeedSettingsResult::Cancel;
        }
        if default {
            self.restore_defaults();
        }
        if ok {
            if !self.edited {
                return FeedSettingsResult::Unchanged;
            }
            if let Some(t) = self.try_ok() {
                return FeedSettingsResult::Ok(t);
            }
        }
        FeedSettingsResult::Open
    }

    /// The controls at their Designer rects; whether OK, Default and Cancel were clicked.
    fn body(&mut self, ui: &mut egui::Ui, r: Rect) -> (bool, bool, bool) {
        let props = designer_rect(r, [12, 9], [413, 420]);
        widgets::group_box(ui, "gb_Properties", "Settings", props, |ui| {
            let grid = designer_rect(props, [3, 16], [407, 401]);
            trace::scope(ui, "pg_Main", grid, |ui| self.grid(ui, grid));
        });
        let info = designer_rect(r, [431, 9], [341, 350]);
        widgets::group_box(ui, "gb_Info", "Info", info, |ui| {
            let text = designer_rect(info, [3, 16], [335, 331]);
            fitted_wrapped_label(ui, "lbl_Info", self.info, text);
        });
        let version = designer_rect(r, [431, 365], [341, 61]);
        widgets::group_box(ui, "gb_Version", "Version", version, |ui| {
            let text = designer_rect(version, [3, 16], [335, 42]);
            fitted_wrapped_label(ui, "lbl_Version", VERSION, text);
        });

        // The Rust-only row (D-060).
        let note = designer_rect(r, [160, 449], [360, 19]);
        if !self.secret_keys.is_empty() {
            widgets::grown_checkbox(
                ui,
                "cb_FeedSettings_ShowSecrets",
                "Show credentials",
                &mut self.show_secrets,
                designer_rect(r, [12, 449], [140, 19]),
                note.left() - 2.0,
            );
        }
        let (text, error) = self.note();
        note_label(ui, &text, error, note);
        let ok = widgets::grown_button(
            ui,
            "btn_FeedSettings_OK",
            "OK",
            designer_rect(r, [535, 447], [75, 23]),
        )
        .clicked();
        let default = widgets::grown_button(
            ui,
            "btn_FeedSettings_Default",
            "Default",
            designer_rect(r, [616, 447], [75, 23]),
        )
        .clicked();
        let cancel = widgets::grown_button(
            ui,
            "btn_FeedSettings_Cancel",
            "Cancel",
            designer_rect(r, [697, 447], [75, 23]),
        )
        .clicked();
        (ok, default, cancel)
    }

    /// `pg_Main`: one row per key of the table, its name and its value, in a vertical scroll
    /// area at `rect`. Any change of a value is an edit.
    fn grid(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let keys = self
            .table
            .keys()
            .map(|k| {
                ui.painter()
                    .layout_no_wrap(k.clone(), font.clone(), Color32::WHITE)
                    .size()
                    .x
            })
            .fold(0.0_f32, f32::max)
            .ceil();
        let spacing = ui.spacing().item_spacing.x;
        let bar = ui.spacing().scroll.bar_width + ui.spacing().scroll.bar_inner_margin;
        let value_width = (rect.width() - keys - spacing - bar - 8.0).max(80.0);
        let mut edited = false;
        widgets::scoped(ui, rect.shrink(4.0), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("pg_Main")
                .auto_shrink(false)
                .show(ui, |ui| {
                    egui::Grid::new("feed_settings")
                        .num_columns(2)
                        .min_col_width(keys)
                        .show(ui, |ui| {
                            for (key, value) in self.table.iter_mut() {
                                let l = ui.label(key.as_str());
                                let secret = self.secret_keys.contains(&key.as_str());
                                let r = match value {
                                    Value::String(s) => {
                                        let r = ui.add(
                                            TextEdit::singleline(s)
                                                .password(secret && !self.show_secrets)
                                                .desired_width(value_width),
                                        );
                                        dialog::note_single_line(ui.ctx(), r.id);
                                        r
                                    }
                                    Value::Integer(i) => widgets::number_field(
                                        ui,
                                        DragValue::new(i),
                                        widgets::number_text,
                                        widgets::egui_number,
                                        |ui, d| ui.add(d),
                                    ),
                                    Value::Float(x) => widgets::number_field(
                                        ui,
                                        DragValue::new(x),
                                        widgets::number_text,
                                        widgets::egui_number,
                                        |ui, d| ui.add(d),
                                    ),
                                    Value::Boolean(b) => ui.checkbox(b, ""),
                                    _ => ui.label("(not editable)"),
                                };
                                edited |= r.changed();
                                r.labelled_by(l.id);
                                ui.end_row();
                            }
                        });
                });
        });
        self.edited |= edited;
    }
}

/// `lbl_FeedSettings_Note` at `rect` on one line: the URL credential note, or a failure in the
/// error colour; elided with the full text on hover.
fn note_label(ui: &mut egui::Ui, text: &str, error: bool, rect: Rect) {
    trace::record(ui, "lbl_FeedSettings_Note", Kind::Text, text, rect);
    let mut rich = RichText::new(text);
    if error {
        rich = rich.color(palette::ERROR_TEXT.of(ui));
    }
    trace::painted(ui, "lbl_FeedSettings_Note", Some(text), |ui| {
        widgets::put_left(ui, rect, egui::Label::new(rich).truncate())
    });
}
