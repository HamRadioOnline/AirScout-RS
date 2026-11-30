//! Opening a directory in the platform file manager (the C# `Process.Start(directory)`,
//! Decision 3): only on an explicit click, the path as one argument, no shell.

use std::ffi::OsStr;
use std::path::Path;

/// The file manager program of this platform.
fn program() -> &'static str {
    if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    }
}

/// Open the directory `path` in the file manager. The caller does not wait for the program: a
/// thread reaps it when it ends, so no zombie process is left behind.
pub fn open_directory(path: &Path) -> Result<(), String> {
    open_directory_with(path, &mut |program, path| {
        let mut child = std::process::Command::new(program).arg(path).spawn()?;
        std::thread::spawn(move || child.wait());
        Ok(())
    })
}

/// Like [`open_directory`], with the process start `spawn(program, path)` passed in. A path
/// that is not an existing directory is refused before anything is started. The error text
/// does not contain the path.
pub fn open_directory_with(
    path: &Path,
    spawn: &mut dyn FnMut(&OsStr, &Path) -> std::io::Result<()>,
) -> Result<(), String> {
    if !path.is_dir() {
        return Err("Directory not found.".to_string());
    }
    spawn(OsStr::new(program()), path)
        .map_err(|e| format!("Cannot open the directory: {}", e.kind()))
}

#[cfg(test)]
mod tests {
    use super::open_directory_with;
    use std::ffi::{OsStr, OsString};
    use std::path::{Path, PathBuf};

    #[test]
    fn open_directory_passes_one_argument() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("a b");
        std::fs::create_dir(&dir).unwrap();
        let mut calls: Vec<(OsString, PathBuf)> = Vec::new();
        let r = open_directory_with(&dir, &mut |program: &OsStr, path: &Path| {
            calls.push((program.to_owned(), path.to_owned()));
            Ok(())
        });
        assert_eq!(r, Ok(()));
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1, dir);
        let program = if cfg!(target_os = "macos") {
            "open"
        } else if cfg!(windows) {
            "explorer"
        } else {
            "xdg-open"
        };
        assert_eq!(calls[0].0, OsString::from(program));
    }

    #[test]
    fn open_missing_directory_spawns_nothing() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("stations.db3");
        std::fs::write(&file, b"x").unwrap();
        for path in [root.path().join("missing"), file] {
            let mut calls = 0;
            let r = open_directory_with(&path, &mut |_: &OsStr, _: &Path| {
                calls += 1;
                Ok(())
            });
            assert_eq!(r, Err("Directory not found.".to_string()), "{path:?}");
            assert_eq!(calls, 0, "{path:?}");
        }
    }

    #[test]
    fn spawn_error_is_reported() {
        let root = tempfile::tempdir().unwrap();
        let r = open_directory_with(root.path(), &mut |_: &OsStr, _: &Path| {
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no file manager",
            ))
        });
        let e = r.unwrap_err();
        assert!(e.starts_with("Cannot open the directory"), "{e}");
        assert!(!e.contains(&root.path().display().to_string()), "{e}");
    }
}
