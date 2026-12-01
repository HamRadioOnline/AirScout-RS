//! The in-app folder chooser of `tb_History_Select` (`HistoryFromURLDlg.cs:23-31` opens a
//! `FolderBrowserDialog`; the port has no native dialogs, D-055). It only reads directory
//! names: it creates, renames and deletes nothing.

use crate::ui::forms::dialog::DesignerDialog;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::trace::{self, Kind};
use crate::ui::forms::widgets;
use crate::ui::palette;
use eframe::egui::{self, vec2};
use std::path::{Path, PathBuf};

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "folder_dlg";

/// The caption (Rust-only).
pub const CAPTION: &str = "Select Folder";

/// The entry that goes up one level.
pub const UP: &str = "..";

/// The folder being browsed and its subfolders.
pub struct FolderDlg {
    /// The folder whose subfolders are listed.
    pub current: PathBuf,
    /// The names of the subfolders of `current`, sorted by name (".." is not one of them).
    pub entries: Vec<String>,
    /// Why `current` could not be listed.
    pub error: Option<String>,
    /// The highlighted subfolder: Select picks it instead of `current`.
    selected: Option<String>,
}

/// `path` taken from the current directory when it is relative (no file system access besides
/// reading the current directory); as it is when that fails.
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// What the user did with the dialog this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderResult {
    Open,
    Select(PathBuf),
    Cancel,
}

impl FolderDlg {
    /// Browse `start`, or its nearest existing ancestor when it is missing. A relative `start`
    /// is taken from the current directory.
    pub fn new(start: &Path) -> Self {
        let mut current = absolute(start);
        while !current.is_dir() {
            match current.parent() {
                Some(p) if !p.as_os_str().is_empty() => current = p.to_path_buf(),
                _ => break,
            }
        }
        let mut dlg = Self {
            current,
            entries: Vec::new(),
            error: None,
            selected: None,
        };
        dlg.list();
        dlg
    }

    /// Browse the subfolder `name` of `current` (".." goes up).
    pub fn enter(&mut self, name: &str) {
        if name == UP {
            self.up();
            return;
        }
        self.current = self.current.join(name);
        self.list();
    }

    /// Browse the parent of `current`; at the root, stay.
    pub fn up(&mut self) {
        self.current = absolute(&self.current);
        if let Some(p) = self.current.parent().filter(|p| !p.as_os_str().is_empty()) {
            self.current = p.to_path_buf();
        }
        self.list();
    }

    /// What Select picks: the highlighted subfolder, else `current`.
    pub fn choice(&self) -> PathBuf {
        match &self.selected {
            Some(name) => self.current.join(name),
            None => self.current.clone(),
        }
    }

    /// Read the subfolder names of `current`; names that are not UTF-8 are left out.
    fn list(&mut self) {
        self.selected = None;
        self.entries.clear();
        self.error = None;
        match std::fs::read_dir(&self.current) {
            Ok(dir) => {
                self.entries = dir
                    .flatten()
                    .filter(|e| e.path().is_dir())
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect();
                self.entries.sort();
            }
            Err(e) => self.error = Some(format!("Cannot list the folder: {}", e.kind())),
        }
    }

    /// Draw the chooser (480×360): the current path (read-only), the list with ".." first (a
    /// click highlights a folder, a double-click enters it), "Select" and "Cancel". Escape (a
    /// `CancelButton`) and the × cancel; there is no `AcceptButton`.
    pub fn show(&mut self, ctx: &egui::Context) -> FolderResult {
        let ((select, cancel, enter), input) =
            DesignerDialog::new(DIALOG_ID, CAPTION, vec2(480.0, 360.0))
                .cancel_button(true)
                .show(ctx, |ui, client| {
                    let r = client.rect;
                    let path = self.current.display().to_string();
                    let at = designer_rect(r, [12, 12], [456, 20]);
                    trace::record(ui, "tb_Folder_Path", Kind::Text, "", at);
                    let mut shown = path.as_str();
                    widgets::single_line(
                        ui,
                        at,
                        egui::TextEdit::singleline(&mut shown)
                            .desired_width(at.width())
                            .min_size(at.size()),
                    );
                    let list = designer_rect(r, [12, 40], [456, 280]);
                    trace::record(ui, "lb_Folder_Entries", Kind::Text, "", list);
                    let mut enter = None;
                    ui.painter().rect_stroke(
                        list,
                        0.0,
                        ui.visuals().widgets.noninteractive.bg_stroke,
                        egui::StrokeKind::Inside,
                    );
                    widgets::scoped(ui, list.shrink(2.0), |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("folder_dlg_entries")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let names = std::iter::once(UP)
                                    .chain(self.entries.iter().map(String::as_str));
                                for name in names {
                                    let on = self.selected.as_deref() == Some(name);
                                    let row = ui.selectable_label(on, name);
                                    if row.double_clicked() {
                                        enter = Some(name.to_owned());
                                    } else if row.clicked() && name != UP {
                                        self.selected = Some(name.to_owned());
                                    }
                                }
                                if let Some(e) = &self.error {
                                    ui.colored_label(palette::ERROR_TEXT.of(ui), e);
                                }
                            });
                    });
                    let select = widgets::button(
                        ui,
                        "btn_Folder_Select",
                        "Select",
                        designer_rect(r, [312, 328], [75, 23]),
                    )
                    .clicked();
                    let cancel = widgets::button(
                        ui,
                        "btn_Folder_Cancel",
                        "Cancel",
                        designer_rect(r, [393, 328], [75, 23]),
                    )
                    .clicked();
                    (select, cancel, enter)
                });
        if let Some(name) = enter {
            self.enter(&name);
        }
        if select {
            FolderResult::Select(self.choice())
        } else if cancel || input.escape || input.close {
            FolderResult::Cancel
        } else {
            FolderResult::Open
        }
    }
}
