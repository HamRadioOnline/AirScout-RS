//! `HistoryFromURLDlg`: URL, directory, date and step of a history archive download, on the
//! shared Designer frame (D-051). There is no default URL (D-056). The directory is read-only and
//! chosen with the in-app folder chooser (D-055); the date is a text field (D-054). The first
//! Start asks for the Rust-only disclaimer of the archive server (D-056).

use super::disclaimer::{DisclaimerDlg, DisclaimerResult};
use super::folder_dlg::{FolderDlg, FolderResult};
use crate::history_download::{DownloadRequest, Filter};
use crate::ui::forms::dialog::DesignerDialog;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::time_field::{self, TimeField};
use crate::ui::forms::widgets;
use crate::ui::options::fields::{
    fitted_wrapped_centred_coloured_label, fitted_wrapped_centred_label, read_only_text,
    whole_number,
};
use crate::ui::palette;
use as_settings::{Analysis, Settings};
use eframe::egui::{self, vec2, Rect};
use std::path::{Path, PathBuf};

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "history_url_dlg";

/// The Designer caption (`HistoryFromURLDlg.Designer.cs:208`).
pub const CAPTION: &str = "Get Planes History From URL";

/// The caption of the disclaimer shown on the first Start (D-056).
pub const DISCLAIMER_CAPTION: &str = "Get Planes History From URL - Disclaimer";

/// Shown before the first download (the size note follows `label4`,
/// `HistoryFromURLDlg.Designer.cs:94`).
pub const DISCLAIMER: &str = "The history archive is provided by a third party that you name. \
The terms of that server apply, not those of AirScout-RS. A day archive can be about 8 GB and \
the download needs about 50 GB of free disk space. Download only from servers you may use.";

/// `label3.Text` (the double space is the Designer's).
const LABEL3: &str = "Use this dialog to download one day of plane positions history and \
convert it to AirScout's database  import file format.";

/// `label4.Text`.
const LABEL4: &str = "CAUTION: This will download a large file (abt. 8GB) and will use abt. \
50GB of temporary disk space!";

/// `ud_History_Stepwidth.Minimum` and `.Maximum` [min].
const STEP_RANGE: std::ops::RangeInclusive<u32> = 1..=60;

/// What the user did with the dialog this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryUrlResult {
    Open,
    Start,
    Cancel,
}

/// Which fields the user edited: only these are written back to the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryEdits {
    pub url: bool,
    pub dir: bool,
    pub date: bool,
    pub step: bool,
}

/// The fields of the dialog.
pub struct HistoryUrlDlg {
    /// `tb_History_URL`, as stored until the user types.
    pub url: String,
    /// `tb_History_Directory`, as stored until Select picks a folder. Empty means
    /// `<data>/Tmp/History`.
    pub dir: String,
    /// The folder Select picked, exactly as the chooser gave it.
    picked: Option<PathBuf>,
    /// `dtp_History_Date`.
    pub date: TimeField,
    /// `ud_History_Stepwidth` [min], as stored (also outside `1..=60`) until the user types.
    pub step_min: u32,
    /// Whether the disclaimer is accepted.
    pub accepted: bool,
    /// `accepted` when the dialog opened.
    stored_accepted: bool,
    /// Which fields the user edited.
    pub edits: HistoryEdits,
    /// The data directory, where the folder chooser starts without a stored directory.
    pub data_dir: Option<PathBuf>,
    disclaimer: Option<DisclaimerDlg>,
    folder: Option<FolderDlg>,
    /// Why the last Start did not run, shown right of the buttons.
    pub error: Option<String>,
}

impl HistoryUrlDlg {
    /// The dialog showing the stored values as they are (no trim, no clamp).
    pub fn new(a: &Analysis) -> Self {
        Self {
            url: a.history_url.clone(),
            dir: a.history_directory.clone(),
            picked: None,
            date: TimeField::new(
                a.history_date.and_time(chrono::NaiveTime::MIN).and_utc(),
                time_field::DATE,
            ),
            step_min: a.history_step_min,
            accepted: a.history_disclaimer_accepted,
            stored_accepted: a.history_disclaimer_accepted,
            edits: HistoryEdits::default(),
            data_dir: None,
            disclaimer: None,
            folder: None,
            error: None,
        }
    }

    /// The dialog with the data directory `dir` for the folder chooser.
    pub fn with_data_dir(mut self, dir: Option<PathBuf>) -> Self {
        self.data_dir = dir;
        self
    }

    /// Start needs a URL and a date that parses; the disclaimer is asked on Start.
    pub fn can_start(&self) -> bool {
        !self.url.trim().is_empty() && self.date.value().is_some()
    }

    /// The request for `data_dir`, or why the fields are not usable: the trimmed URL, the
    /// directory of [`Self::chosen_dir`] (none: `<data>/Tmp/History`), at least one minute of
    /// step and the app filter.
    pub fn request(&self, data_dir: &Path, s: &Settings) -> Result<DownloadRequest, String> {
        let date = self
            .date
            .value()
            .ok_or_else(|| "date must be YYYY-MM-DD".to_string())?
            .date_naive();
        Ok(DownloadRequest {
            url_base: self.url.trim().to_string(),
            date,
            step_min: self.step_min.max(1),
            dir: self.directory(data_dir),
            filter: Filter::from_settings(s),
        })
    }

    /// The download directory: [`Self::chosen_dir`], else `<data>/Tmp/History`.
    fn directory(&self, data_dir: &Path) -> PathBuf {
        self.chosen_dir()
            .unwrap_or_else(|| data_dir.join("Tmp").join("History"))
    }

    /// The folder Select picked, exactly. Else the stored text: as stored when it names an
    /// existing folder (a picked folder may end in a space), otherwise trimmed (older settings
    /// and hand edits). `None` when the text is empty.
    fn chosen_dir(&self) -> Option<PathBuf> {
        if let Some(p) = &self.picked {
            return Some(p.clone());
        }
        let raw = Path::new(&self.dir);
        match self.dir.trim() {
            "" => None,
            _ if raw.is_dir() => Some(raw.to_path_buf()),
            d => Some(PathBuf::from(d)),
        }
    }

    /// Write the edited fields back as entered (the URL as typed, the picked folder exactly),
    /// and the acceptance when it changed; an untouched field leaves its setting as it is.
    pub fn store(&self, a: &mut Analysis) {
        if self.edits.url {
            a.history_url = self.url.clone();
        }
        if self.edits.dir {
            a.history_directory = self.dir.clone();
        }
        if self.edits.date {
            if let Some(d) = self.date.value() {
                a.history_date = d.date_naive();
            }
        }
        if self.edits.step {
            a.history_step_min = self.step_min;
        }
        if self.accepted != self.stored_accepted {
            a.history_disclaimer_accepted = self.accepted;
        }
    }

    /// Take the folder picked in the chooser: it is sent and stored exactly. A path the text
    /// setting cannot hold (not valid Unicode) is refused and the directory stays.
    pub fn pick_folder(&mut self, path: PathBuf) -> Result<(), String> {
        let Some(text) = path.to_str() else {
            return Err(
                "This folder path cannot be stored in the settings; choose another folder"
                    .to_string(),
            );
        };
        self.dir = text.to_string();
        self.picked = Some(path);
        self.edits.dir = true;
        Ok(())
    }

    /// Where the folder chooser starts: the stored directory, else `<data>/Tmp/History`, else
    /// the data directory ([`FolderDlg::new`] goes up to the nearest existing folder).
    fn folder_start(&self) -> PathBuf {
        match (self.chosen_dir(), &self.data_dir) {
            (Some(d), _) => d,
            (None, Some(data)) => self.directory(data),
            (None, None) => std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
        }
    }

    /// Draw the dialog at its Designer layout (577×280), then the folder chooser or the
    /// disclaimer stacked over it. Start and Enter (the `AcceptButton`) start when the
    /// disclaimer is accepted, else they show it; its Accept starts that one Start in the same
    /// pass, its Decline returns to the dialog. Cancel, Escape (the `CancelButton`) and the ×
    /// cancel. Start is decided after every control took this pass's input.
    pub fn show(&mut self, ctx: &egui::Context) -> HistoryUrlResult {
        let ((clicked_start, cancel, select), input) =
            DesignerDialog::new(DIALOG_ID, CAPTION, vec2(577.0, 280.0))
                .accept_button(true)
                .cancel_button(true)
                .show(ctx, |ui, client| self.body(ui, client.rect));
        let mut result = HistoryUrlResult::Open;
        if (clicked_start || input.enter) && self.can_start() {
            if self.accepted {
                result = HistoryUrlResult::Start;
            } else {
                let mut d = DisclaimerDlg::new(CAPTION, DISCLAIMER);
                d.caption = DISCLAIMER_CAPTION.to_string();
                self.disclaimer = Some(d);
            }
        } else if cancel || input.escape || input.close {
            result = HistoryUrlResult::Cancel;
        } else if select {
            self.folder = Some(FolderDlg::new(&self.folder_start()));
        }
        let picked = self.folder.as_mut().map(|folder| folder.show(ctx));
        match picked {
            None | Some(FolderResult::Open) => {}
            Some(FolderResult::Select(path)) => match self.pick_folder(path) {
                Ok(()) => self.folder = None,
                // The chooser stays open and says why.
                Err(e) => {
                    if let Some(folder) = &mut self.folder {
                        folder.error = Some(e);
                    }
                }
            },
            Some(FolderResult::Cancel) => self.folder = None,
        }
        if let Some(d) = &self.disclaimer {
            match d.show(ctx) {
                DisclaimerResult::Open => {}
                DisclaimerResult::Accept => {
                    self.accepted = true;
                    self.disclaimer = None;
                    if self.can_start() {
                        result = HistoryUrlResult::Start;
                    }
                }
                DisclaimerResult::Decline => self.disclaimer = None,
            }
        }
        result
    }

    /// The thirteen Designer controls and the Rust-only error label; returns whether Start,
    /// Cancel and Select were clicked.
    fn body(&mut self, ui: &mut egui::Ui, r: Rect) -> (bool, bool, bool) {
        fitted_wrapped_centred_label(ui, "label3", LABEL3, designer_rect(r, [12, 9], [523, 52]));
        let caution = palette::ERROR_TEXT.of(ui);
        fitted_wrapped_centred_coloured_label(
            ui,
            "label4",
            LABEL4,
            designer_rect(r, [12, 61], [523, 52]),
            caution,
        );
        // The text boxes right of the labels start at `x = 115`.
        let right = designer_rect(r, [115, 0], [0, 0]).left();
        let label1 = widgets::auto_label(
            ui,
            "label1",
            "Download from:",
            designer_rect(r, [28, 128], [81, 13]),
            right,
        );
        if widgets::text_box(
            ui,
            "tb_History_URL",
            &mut self.url,
            designer_rect(r, [115, 125], [420, 20]),
        )
        .labelled_by(label1.id)
        .changed()
        {
            self.edits.url = true;
        }
        let label5 = widgets::auto_label(
            ui,
            "label5",
            "Directory:",
            designer_rect(r, [28, 154], [52, 13]),
            right,
        );
        // `ReadOnly = true` (`HistoryFromURLDlg.Designer.cs:162`): only Select changes it.
        read_only_text(
            ui,
            "tb_History_Directory",
            &self.dir,
            designer_rect(r, [115, 151], [308, 20]),
        )
        .labelled_by(label5.id);
        let select = widgets::button(
            ui,
            "tb_History_Select",
            "Select",
            designer_rect(r, [429, 149], [106, 23]),
        )
        .clicked();
        let label2 = widgets::auto_label(
            ui,
            "label2",
            "Date:",
            designer_rect(r, [28, 183], [33, 13]),
            right,
        );
        self.date
            .show(
                ui,
                "dtp_History_Date",
                designer_rect(r, [115, 177], [100, 20]),
                true,
            )
            .labelled_by(label2.id);
        self.edits.date |= self.date.edited();
        // "Date:" next to the step width is the upstream slip (`label6`), kept.
        let label6 = widgets::auto_label(
            ui,
            "label6",
            "Date:",
            designer_rect(r, [28, 207], [33, 13]),
            right,
        );
        if whole_number(
            ui,
            "ud_History_Stepwidth",
            &mut self.step_min,
            STEP_RANGE,
            designer_rect(r, [115, 207], [100, 20]),
        )
        .labelled_by(label6.id)
        .changed()
        {
            self.edits.step = true;
        }
        let start = ui
            .add_enabled_ui(self.can_start(), |ui| {
                widgets::button(
                    ui,
                    "btn_History_Start",
                    "Start",
                    designer_rect(r, [183, 245], [106, 23]),
                )
            })
            .inner
            .on_disabled_hover_text("Enter a URL and the date as yyyy-MM-dd")
            .clicked();
        let cancel = widgets::button(
            ui,
            "btn_History_Cancel",
            "Cancel",
            designer_rect(r, [317, 245], [106, 23]),
        )
        .clicked();
        if let Some(e) = &self.error {
            // Rust-only, right of the last button on its row (allow entry `extra`).
            widgets::label_truncated(
                ui,
                "lbl_History_Error",
                e,
                designer_rect(r, [429, 245], [136, 23]),
            )
            .on_hover_text(e.as_str());
        }
        (start, cancel, select)
    }
}
