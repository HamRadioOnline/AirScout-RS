//! The file picker of the Options pages in place of the native `OpenFileDialog` and
//! `SaveFileDialog` (Decision 7): a path field and the matching files of the data directory's
//! Tmp folder.

use eframe::egui::{self, Button, ScrollArea, TextEdit};
use std::path::{Path, PathBuf};

/// What a [`TmpFileDlg`] picks: its modal id, heading, field caption and the listed extensions.
/// A save picker (`SaveFileDialog`) appends its first extension to a name without one
/// (`AddExtension`, `DefaultExt`) and asks before it replaces a file (`OverwritePrompt`).
pub struct TmpFileKind {
    id: &'static str,
    heading: &'static str,
    label: &'static str,
    extensions: &'static [&'static str],
    save: bool,
}

impl TmpFileKind {
    /// A picker for a file to read (`OpenFileDialog`).
    pub(super) const fn new(
        id: &'static str,
        heading: &'static str,
        label: &'static str,
        extensions: &'static [&'static str],
    ) -> Self {
        Self {
            id,
            heading,
            label,
            extensions,
            save: false,
        }
    }

    /// A picker for a file to write (`SaveFileDialog`); `extensions[0]` is the default one.
    pub(super) const fn save(
        id: &'static str,
        heading: &'static str,
        label: &'static str,
        extensions: &'static [&'static str],
    ) -> Self {
        Self {
            id,
            heading,
            label,
            extensions,
            save: true,
        }
    }
}

/// A file picker: a path field and the files of the data directory's Tmp folder with the
/// extensions of its [`TmpFileKind`].
pub struct TmpFileDlg {
    kind: &'static TmpFileKind,
    tmp: Option<PathBuf>,
    files: Vec<String>,
    path: String,
    /// The path text and whether its target existed when it was last checked: a save picker
    /// checks once per text, not every frame (and again on "Save" and "Refresh list").
    checked: Option<(String, bool)>,
}

pub enum TmpFileResult {
    Open,
    Cancel,
    Use(PathBuf),
}

impl TmpFileDlg {
    /// Start at `current` (`Dlg.FileName`), if any.
    pub fn new(kind: &'static TmpFileKind, tmp: Option<PathBuf>, current: Option<&Path>) -> Self {
        let files = tmp
            .as_deref()
            .map(|dir| list_files(dir, kind.extensions))
            .unwrap_or_default();
        let path = current
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self {
            kind,
            tmp,
            files,
            path,
            checked: None,
        }
    }

    /// Whether the target of a save picker exists, checked again only when the text changed.
    fn target_exists(&mut self, target: Option<&Path>) -> bool {
        if !self.kind.save {
            return false;
        }
        match &self.checked {
            Some((text, exists)) if *text == self.path => *exists,
            _ => {
                let exists = target.is_some_and(Path::exists);
                self.checked = Some((self.path.clone(), exists));
                exists
            }
        }
    }

    /// The file the entered text names: relative to the Tmp folder, with the default extension
    /// added for a save picker. `None` while the field is empty.
    fn target(&self) -> Option<PathBuf> {
        let entered = Path::new(self.path.trim());
        if entered.as_os_str().is_empty() {
            return None;
        }
        let mut target = match &self.tmp {
            Some(tmp) => tmp.join(entered),
            None => entered.to_path_buf(),
        };
        if self.kind.save && target.extension().is_none() {
            if let Some(ext) = self.kind.extensions.first() {
                target.set_extension(ext);
            }
        }
        Some(target)
    }

    pub fn show(&mut self, ctx: &egui::Context) -> TmpFileResult {
        let mut result = TmpFileResult::Open;
        let modal = as_glass::popup::show_modal(
            ctx,
            egui::Modal::new(egui::Id::unique(self.kind.id)),
            |ui| {
                ui.set_width((ctx.content_rect().width() - 32.0).clamp(0.0, 520.0));
                ui.heading(self.kind.heading);
                let label = ui.label(self.kind.label);
                ui.add(TextEdit::singleline(&mut self.path).desired_width(ui.available_width()))
                    .labelled_by(label.id);
                if let Some(tmp) = &self.tmp {
                    ui.label("Relative paths are resolved in the data directory's Tmp folder.");
                    if ui.button("Refresh list").clicked() {
                        self.files = list_files(tmp, self.kind.extensions);
                        self.checked = None;
                    }
                    ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                        for name in &self.files {
                            if ui.selectable_label(self.path == *name, name).clicked() {
                                self.path.clone_from(name);
                            }
                        }
                    });
                }
                let target = self.target();
                // `OverwritePrompt`: an existing file is only replaced after it was named so.
                let replace = self.target_exists(target.as_deref());
                if replace {
                    ui.label("The file already exists. Replace it?");
                }
                let accept = match (self.kind.save, replace) {
                    (false, _) => "Use",
                    (true, false) => "Save",
                    (true, true) => "Replace",
                };
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(target.is_some(), Button::new(accept))
                        .clicked()
                    {
                        if let Some(target) = target {
                            // The file may have appeared since the text was checked: ask first.
                            if self.kind.save && !replace && target.exists() {
                                self.checked = Some((self.path.clone(), true));
                            } else {
                                result = TmpFileResult::Use(target);
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        result = TmpFileResult::Cancel;
                    }
                });
            },
        );
        if modal.should_close() {
            return TmpFileResult::Cancel;
        }
        result
    }
}

/// The files in `dir` with one of `extensions` (any case), by name.
fn list_files(dir: &Path, extensions: &[&str]) -> Vec<String> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let ext = Path::new(&name).extension()?.to_str()?;
            extensions
                .iter()
                .any(|e| ext.eq_ignore_ascii_case(e))
                .then_some(name)
        })
        .collect();
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::{TmpFileDlg, TmpFileKind, TmpFileResult};
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;
    use std::path::{Path, PathBuf};

    const SAVE: TmpFileKind =
        TmpFileKind::save("test_save", "Export to CSV", "File name", &["csv"]);

    #[test]
    fn save_picker_checks_the_target_once_per_text_and_again_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let dlg = TmpFileDlg::new(
            &SAVE,
            Some(dir.path().to_path_buf()),
            Some(Path::new("TE1ST")),
        );
        let mut h = Harness::new_ui_state(
            |ui, (dlg, used): &mut (TmpFileDlg, Option<PathBuf>)| {
                if let TmpFileResult::Use(p) = dlg.show(ui.ctx()) {
                    *used = Some(p);
                }
            },
            (dlg, None),
        );
        h.run();
        assert!(h.query_by_label("Save").is_some());
        // The file appears while the text stays the same: no new check every frame.
        let target = dir.path().join("TE1ST.csv");
        std::fs::write(&target, "").unwrap();
        h.run();
        assert!(h.query_by_label("Replace").is_none(), "checked again");
        // "Save" checks again and asks before it replaces the new file.
        h.get_by_label("Save").click();
        h.run();
        assert_eq!(h.state().1, None, "replaced without asking");
        h.get_by_label("Replace").click();
        h.run();
        assert_eq!(h.state().1, Some(target));
    }
}
