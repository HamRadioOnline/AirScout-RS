//! `--clean` (Task 14): targets, deletion safety, dialog state. Temp dirs only.
use airscout::cleanup::{
    clean_flag, plan, refusal, run, CleanupChoice, CleanupDlg, CleanupOutcome, CleanupPlan,
};
use airscout::maintenance::DbId;
use as_elevation::ElevationModel;
use as_settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn touch(p: &Path) {
    fs::write(p, b"x").unwrap();
}

/// Poll the dialog until its worker is done.
fn finish(dlg: &mut CleanupDlg) {
    let t = Instant::now();
    while dlg.busy() {
        assert!(t.elapsed() < Duration::from_secs(10), "worker hangs");
        std::thread::sleep(Duration::from_millis(2));
        dlg.poll();
    }
}

/// `HOME`, or `USERPROFILE` where there is no `HOME` (hosted Windows).
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn names(v: &[PathBuf]) -> Vec<String> {
    v.iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect()
}

/// A data dir with every target, plus foreign files that must survive.
fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    fs::create_dir_all(data.join("Tmp").join("History")).unwrap();
    fs::create_dir_all(data.join("tmp")).unwrap();
    fs::create_dir_all(data.join("tiles").join("1")).unwrap();
    touch(&data.join("Tmp").join("History").join("a.json"));
    touch(&data.join("tiles").join("1").join("t.png"));
    for db in DbId::all() {
        let n = db.file_name();
        touch(&data.join(&n));
        touch(&data.join(format!("{n}-wal")));
        touch(&data.join(format!("{n}-shm")));
    }
    for m in ElevationModel::ALL {
        let n = m.dir_name().to_lowercase();
        touch(&data.join(format!("{n}-sea-squares.txt")));
        touch(&data.join(format!("calculator-{n}.stamp")));
        // the square zips kept by "Keep downloaded elevation tiles"
        fs::create_dir_all(data.join(m.dir_name())).unwrap();
        touch(&data.join(m.dir_name()).join("JO50.zip"));
    }
    touch(&data.join("notes.txt"));
    fs::create_dir_all(data.join("mine")).unwrap();
    touch(&data.join("mine").join("keep.db3"));
    let settings = root.path().join("settings.toml");
    touch(&settings);
    (root, data, settings)
}

#[test]
fn clean_flag_parsed() {
    let a = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert!(clean_flag(&a(&["airscout", "/CLEAN"])));
    assert!(clean_flag(&a(&["airscout", "-clean"])));
    assert!(clean_flag(&a(&["airscout", "--clean"])));
    assert!(!clean_flag(&a(&["airscout"])));
    assert!(!clean_flag(&a(&["airscout", "--cleanx"])));
    assert!(!clean_flag(&a(&["airscout", "x", "--clean"])));
    assert!(!clean_flag(&a(&["--clean"])));
}

/// The C# boxes start ticked (`CleanupDlg.Designer.cs`, `cb_TmpFiles` included); the Rust-only
/// tile-cache box starts unticked, because the cache is the only map source while the network is
/// off (D-057).
#[test]
fn defaults_tick_the_csharp_boxes_and_keep_the_tile_cache() {
    let c = CleanupChoice::default();
    assert!(
        c.settings && c.aircraft_db && c.scoutbase_db && c.tmp,
        "{c:?}"
    );
    assert!(!c.tiles, "{c:?}");
    let data = Path::new("/d");
    let t = plan(&c, data).targets;
    assert!(t.contains(&data.join("Tmp")), "{t:?}");
    assert!(
        !t.contains(&airscout::tiles::tiles_cache_dir(data)),
        "{t:?}"
    );
}

/// Every box ticked.
fn all_ticked() -> CleanupChoice {
    CleanupChoice {
        tiles: true,
        ..CleanupChoice::default()
    }
}

#[test]
fn targets_cover_all_db_files() {
    let data = Path::new("/d");
    let p = plan(&all_ticked(), data);
    assert!(p.reset_settings);
    let t = &p.targets;
    for db in DbId::all() {
        for suffix in ["", "-wal", "-shm"] {
            let p = data.join(format!("{}{suffix}", db.file_name()));
            assert!(t.contains(&p), "missing {}", p.display());
        }
    }
    for n in ["Tmp", "tmp", "tiles"] {
        assert!(t.contains(&data.join(n)));
    }
    assert!(!t.contains(&data.to_path_buf()));
    assert!(names(t).contains(&"propagation_globe.db3".to_string()));
    for m in ElevationModel::ALL {
        let n = m.dir_name().to_lowercase();
        assert!(t.contains(&data.join(format!("{n}-sea-squares.txt"))));
        assert!(t.contains(&data.join(format!("calculator-{n}.stamp"))));
        // the kept square zip directory of the model (`CleanupDlg.cs:62` deletes the
        // whole elevation database directory)
        assert!(t.contains(&data.join(m.dir_name())), "{m:?} zip dir");
    }
    // choices narrow the list
    let only_tmp = CleanupChoice {
        settings: false,
        aircraft_db: false,
        scoutbase_db: false,
        tmp: true,
        tiles: false,
    };
    assert_eq!(
        plan(&only_tmp, data),
        CleanupPlan {
            reset_settings: false,
            targets: vec![data.join("Tmp"), data.join("tmp")],
        }
    );
}

/// Every combination of the five boxes: the targets stay direct children of the data dir, and
/// the settings are reset exactly when "User Settings" is ticked.
#[test]
fn plan_never_leaves_the_data_dir() {
    let data = Path::new("/d");
    for bits in 0u8..32 {
        let c = CleanupChoice {
            settings: bits & 1 != 0,
            aircraft_db: bits & 2 != 0,
            scoutbase_db: bits & 4 != 0,
            tmp: bits & 8 != 0,
            tiles: bits & 16 != 0,
        };
        let p = plan(&c, data);
        assert_eq!(p.reset_settings, c.settings, "{c:?}");
        for t in &p.targets {
            assert_eq!(t.parent(), Some(data), "{c:?}: {}", t.display());
            assert!(t.file_name().is_some(), "{c:?}: {}", t.display());
        }
        let only_settings = !(c.aircraft_db || c.scoutbase_db || c.tmp || c.tiles);
        assert_eq!(p.targets.is_empty(), only_settings, "{c:?}");
    }
}

#[test]
fn targets_computed_before_delete() {
    let (_r, data, settings) = setup();
    let c = CleanupChoice::default();
    let before = plan(&c, &data);
    run(&before, &data, &settings).unwrap();
    // same plan afterwards: it depends on the paths only, not on what exists
    assert_eq!(plan(&c, &data), before);
    assert_eq!(
        Settings::load_or_default(&settings).unwrap(),
        Settings::default()
    );
}

#[test]
fn run_deletes_only_targets_and_keeps_foreign_files() {
    let (_r, data, settings) = setup();
    let p = plan(&CleanupChoice::default(), &data);
    run(&p, &data, &settings).unwrap();
    for t in &p.targets {
        assert!(!t.exists(), "{} still exists", t.display());
    }
    for m in ElevationModel::ALL {
        assert!(!data.join(m.dir_name()).exists(), "{m:?} zips survive");
    }
    assert!(data.is_dir());
    assert!(data.join("notes.txt").exists());
    assert!(data.join("mine").join("keep.db3").exists());
    // idempotent: missing paths are no error
    run(&p, &data, &settings).unwrap();
}

#[test]
fn run_reports_errors_and_deletes_the_rest() {
    let (root, data, settings) = setup();
    let outside = root.path().join("outside.txt");
    touch(&outside);
    let p = CleanupPlan {
        reset_settings: false,
        targets: vec![
            data.join("stations.db3"),
            data.clone(),
            outside.clone(),
            settings.clone(),
        ],
    };
    let errs = run(&p, &data, &settings).unwrap_err();
    assert_eq!(errs.len(), 3, "{errs:?}");
    assert!(!data.join("stations.db3").exists());
    assert!(data.is_dir() && data.join("notes.txt").exists());
    assert!(outside.exists());
    // the settings path is no exemption: as a target it is refused, never deleted
    assert_eq!(fs::read(&settings).unwrap(), b"x");
}

/// The settings file inside the data directory: as a target, or inside a recursive target, it
/// is refused, also when the plan reaches it through an alias of the data directory. The reset
/// still writes the defaults.
#[test]
fn settings_inside_the_data_dir_are_never_deleted() {
    let (_r, data, _s) = setup();
    let settings = data.join("settings.toml");
    let p = CleanupPlan {
        reset_settings: true,
        targets: vec![settings.clone(), data.join("stations.db3")],
    };
    let errs = run(&p, &data, &settings).unwrap_err();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(
        errs[0].contains(&settings.display().to_string()),
        "{errs:?}"
    );
    assert!(settings.is_file(), "the settings file survives");
    assert_eq!(
        Settings::load_or_default(&settings).unwrap(),
        Settings::default()
    );
    assert!(!data.join("stations.db3").exists());

    // a recursive target holding the settings file
    let nested = data.join("Tmp").join("settings.toml");
    touch(&nested);
    let p = plan(&CleanupChoice::default(), &data);
    let errs = run(&p, &data, &nested).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains(&data.join("Tmp").display().to_string())),
        "{errs:?}"
    );
    assert!(nested.is_file(), "the settings file in Tmp survives");
    assert!(data.join("Tmp").join("History").join("a.json").exists());
    assert!(!data.join("stations.db3").exists());
}

/// The same file reached through a symbolic link to the data directory.
#[cfg(unix)]
#[test]
fn settings_reached_through_an_alias_are_never_deleted() {
    let (root, data, _s) = setup();
    let alias = root.path().join("alias");
    std::os::unix::fs::symlink(&data, &alias).unwrap();
    let settings = alias.join("Tmp").join("settings.toml");
    touch(&settings);
    let errs = run(&plan(&CleanupChoice::default(), &data), &data, &settings).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains(&data.join("Tmp").display().to_string())),
        "{errs:?}"
    );
    assert!(settings.is_file());
    assert!(data.join("Tmp").join("History").join("a.json").exists());
    // the direct-child case through the alias
    let direct = alias.join("notes.txt");
    let p = CleanupPlan {
        reset_settings: false,
        targets: vec![data.join("notes.txt")],
    };
    assert_eq!(run(&p, &data, &direct).unwrap_err().len(), 1);
    assert_eq!(fs::read(data.join("notes.txt")).unwrap(), b"x");
}

/// Pure path checks: the guard is tested without any delete.
#[test]
fn guard_refuses_unsafe_data_dirs() {
    let s = Path::new("/c/settings.toml");
    for bad in ["", "rel", "/"] {
        let d = Path::new(bad);
        assert!(refusal(&d.join("Tmp"), d).is_some(), "{bad:?}");
        assert!(refusal(&d.join("stations.db3"), d).is_some(), "{bad:?}");
    }
    if let Some(h) = home() {
        assert!(refusal(&h.join("Tmp"), &h).is_some());
    }
    // an absolute path on every OS: "/d" has no drive letter, so Windows reads it as relative
    let d = if cfg!(windows) {
        Path::new(r"C:\d")
    } else {
        Path::new("/d")
    };
    assert!(refusal(&d.join("Tmp"), d).is_none());
    assert!(refusal(s, d).is_some(), "the settings file is no exemption");
    assert!(refusal(d, d).is_some(), "data dir itself");
    assert!(refusal(Path::new("/other/x.db3"), d).is_some());
    assert!(
        refusal(&d.join("a").join("b"), d).is_some(),
        "not a direct child"
    );
}

/// A data dir that is a symbolic link to `/` or to the home directory, or that reaches the
/// home through a linked ancestor, refuses every target. Pure path checks: nothing is deleted.
#[cfg(unix)]
#[test]
fn aliased_unsafe_data_dir_refuses_every_target() {
    use std::os::unix::fs::symlink;
    let t = tempfile::tempdir().unwrap();
    let mut aliases = vec![t.path().join("root-link")];
    symlink("/", &aliases[0]).unwrap();
    if let Some(h) = home().filter(|h| h.is_dir()) {
        let link = t.path().join("home-link");
        symlink(&h, &link).unwrap();
        aliases.push(link);
        if let (Some(parent), Some(name)) = (h.parent(), h.file_name()) {
            let up = t.path().join("home-parent-link");
            symlink(parent, &up).unwrap();
            aliases.push(up.join(name));
        }
    }
    for d in &aliases {
        let p = plan(&CleanupChoice::default(), d);
        assert!(!p.targets.is_empty());
        for target in &p.targets {
            assert!(
                refusal(target, d).is_some(),
                "{} accepted in {}",
                target.display(),
                d.display()
            );
        }
    }
}

#[test]
fn relative_data_dir_refuses_all_targets() {
    let bad = PathBuf::from("rel-data-dir");
    let p = plan(&CleanupChoice::default(), &bad);
    assert!(!p.targets.is_empty());
    assert!(p.targets.iter().all(|t| refusal(t, &bad).is_some()));
}

/// The names in `dir`, sorted.
fn listing(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

/// Only the settings reset, no deletion.
fn reset_only() -> CleanupPlan {
    CleanupPlan {
        reset_settings: true,
        targets: Vec::new(),
    }
}

#[test]
fn settings_directory_is_not_reset() {
    let (root, data, _s) = setup();
    let dir = root.path().join("settings.toml.d");
    fs::create_dir_all(&dir).unwrap();
    touch(&dir.join("inner"));
    let errs = run(&reset_only(), &data, &dir).unwrap_err();
    assert_eq!(
        errs,
        vec![format!("{}: is a directory, not reset", dir.display())]
    );
    assert!(dir.is_dir());
    assert_eq!(listing(&dir), vec!["inner".to_string()]);
    assert_eq!(fs::read(dir.join("inner")).unwrap(), b"x");
}

/// The settings in the OS config dir, outside the data dir: "User Settings" writes the defaults
/// over them through the normal atomic save, deletes no file and leaves no temp file.
#[test]
fn settings_reset_writes_defaults_outside_the_data_dir() {
    let (_r, data, _s) = setup();
    let config = tempfile::tempdir().unwrap();
    let settings = config.path().join("settings.toml");
    let mut custom = Settings {
        first_run: false,
        ..Settings::default()
    };
    custom.my_calls_push("TE1ST");
    custom.save(&settings).unwrap();
    assert_ne!(
        Settings::load_or_default(&settings).unwrap(),
        Settings::default()
    );
    let other = config.path().join("other.toml");
    fs::write(&other, b"keep = true\n").unwrap();
    let before = listing(config.path());
    run(&plan(&CleanupChoice::default(), &data), &data, &settings).unwrap();
    assert!(settings.is_file());
    let loaded = Settings::load_or_default(&settings).unwrap();
    assert_eq!(loaded, Settings::default());
    assert!(loaded.first_run, "the next start runs the wizard");
    assert_eq!(fs::read(&other).unwrap(), b"keep = true\n");
    assert_eq!(listing(config.path()), before, "no temp file is left");
    // the data dir clean-up ran as well
    assert!(!data.join("stations.db3").exists());
}

/// A missing settings file is reset by writing the defaults (as a first start would).
#[test]
fn missing_settings_file_is_written_with_defaults() {
    let (_r, data, _s) = setup();
    let config = tempfile::tempdir().unwrap();
    let settings = config.path().join("settings.toml");
    run(&reset_only(), &data, &settings).unwrap();
    assert_eq!(
        Settings::load_or_default(&settings).unwrap(),
        Settings::default()
    );
    assert_eq!(listing(config.path()), vec!["settings.toml".to_string()]);
}

#[cfg(unix)]
#[test]
fn failed_settings_reset_deletes_no_user_file() {
    use std::os::unix::fs::PermissionsExt;
    let (_r, data, _s) = setup();
    let config = tempfile::tempdir().unwrap();
    let settings = config.path().join("settings.toml");
    touch(&settings);
    fs::write(config.path().join("other.toml"), b"keep = true\n").unwrap();
    let before = listing(config.path());
    fs::set_permissions(config.path(), fs::Permissions::from_mode(0o500)).unwrap();
    // a privileged user ignores the mode: nothing to check then
    let probe = config.path().join("probe");
    if fs::write(&probe, b"").is_ok() {
        let _ = fs::remove_file(&probe);
        fs::set_permissions(config.path(), fs::Permissions::from_mode(0o700)).unwrap();
        return;
    }
    let res = run(&reset_only(), &data, &settings);
    fs::set_permissions(config.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let errs = res.unwrap_err();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(
        errs[0].contains(&settings.display().to_string()),
        "{errs:?}"
    );
    assert_eq!(fs::read(&settings).unwrap(), b"x");
    assert_eq!(
        fs::read(config.path().join("other.toml")).unwrap(),
        b"keep = true\n"
    );
    assert_eq!(listing(config.path()), before);
}

#[cfg(unix)]
#[test]
fn settings_symlink_is_not_reset() {
    let (_r, data, _s) = setup();
    let config = tempfile::tempdir().unwrap();
    let real = config.path().join("real.toml");
    fs::write(&real, b"real = 1\n").unwrap();
    let link = config.path().join("settings.toml");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let before = listing(config.path());
    let errs = run(&reset_only(), &data, &link).unwrap_err();
    assert_eq!(
        errs,
        vec![format!("{}: is a symbolic link, not reset", link.display())]
    );
    assert!(fs::symlink_metadata(&link)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(fs::read_link(&link).unwrap(), real);
    assert_eq!(fs::read(&real).unwrap(), b"real = 1\n");
    assert_eq!(listing(config.path()), before);
}

#[cfg(unix)]
#[test]
fn symlink_targets_are_not_followed() {
    let (root, data, settings) = setup();
    let outside = root.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    touch(&outside.join("precious.txt"));
    fs::remove_dir_all(data.join("tiles")).unwrap();
    std::os::unix::fs::symlink(&outside, data.join("tiles")).unwrap();
    fs::remove_dir_all(data.join("Tmp")).unwrap();
    std::os::unix::fs::symlink(&outside, data.join("Tmp")).unwrap();
    let p = plan(&all_ticked(), &data);
    let errs = run(&p, &data, &settings).unwrap_err();
    // 2 links; a case-insensitive file system also reports `tmp` as the `Tmp` link
    assert!(
        errs.len() >= 2 && errs.iter().all(|e| e.contains("symbolic link")),
        "{errs:?}"
    );
    assert!(outside.join("precious.txt").exists());
    assert!(!data.join("stations.db3").exists());
}

/// Every target exists and the settings file is untouched.
fn everything_exists(data: &Path, settings: &Path) -> bool {
    fs::read(settings).is_ok_and(|b| b == b"x")
        && DbId::all()
            .iter()
            .all(|d| data.join(d.file_name()).exists())
        && data.join("tiles").join("1").join("t.png").exists()
        && data.join("Tmp").join("History").join("a.json").exists()
}

#[test]
fn cleanup_close_deletes_nothing() {
    let (_r, data, settings) = setup();
    let mut dlg = CleanupDlg::new(settings.clone(), data.clone());
    dlg.close();
    assert_eq!(dlg.outcome, Some(CleanupOutcome::Abort));
    // a later Continue after close does nothing
    dlg.apply();
    assert!(!dlg.busy());
    assert_eq!(dlg.outcome, Some(CleanupOutcome::Abort));
    assert!(everything_exists(&data, &settings));
}

/// C# `btn_Cancel_Click` (CleanupDlg.cs:126-131): Cancel starts the app, deletes nothing.
#[test]
fn cancel_starts_app_without_deleting() {
    let (_r, data, settings) = setup();
    let mut dlg = CleanupDlg::new(settings.clone(), data.clone());
    dlg.cancel();
    assert_eq!(dlg.outcome, Some(CleanupOutcome::Proceed));
    dlg.apply();
    assert!(!dlg.busy());
    assert!(everything_exists(&data, &settings));
}

#[test]
fn nothing_deleted_before_continue() {
    let (_r, data, settings) = setup();
    let dlg = CleanupDlg::new(settings.clone(), data.clone());
    assert!(dlg.outcome.is_none() && !dlg.busy());
    assert!(everything_exists(&data, &settings));
}

#[test]
fn continue_runs_on_worker_and_proceeds() {
    let (_r, data, settings) = setup();
    let mut dlg = CleanupDlg::new(settings.clone(), data.clone());
    dlg.choice.settings = false;
    dlg.choice.tiles = false;
    dlg.apply();
    // busy until polled: no outcome, buttons are ignored
    assert!(dlg.busy() && dlg.outcome.is_none());
    dlg.apply();
    dlg.cancel();
    dlg.close();
    dlg.proceed_anyway();
    assert!(dlg.outcome.is_none());
    finish(&mut dlg);
    assert_eq!(dlg.outcome, Some(CleanupOutcome::Proceed));
    assert_eq!(fs::read(&settings).unwrap(), b"x", "settings untouched");
    assert!(data.join("tiles").exists());
    assert!(!data.join("Tmp").exists());
    assert!(!data.join("stations.db3").exists());
    assert!(!data.join("globe-sea-squares.txt").exists());
    assert!(!data.join("calculator-srtm3.stamp").exists());
    assert!(data.join("notes.txt").exists());
}

#[cfg(unix)]
#[test]
fn retry_after_error_then_proceed() {
    let (root, data, settings) = setup();
    let outside = root.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::remove_dir_all(data.join("tiles")).unwrap();
    std::os::unix::fs::symlink(&outside, data.join("tiles")).unwrap();
    let mut dlg = CleanupDlg::new(settings, data.clone());
    dlg.choice.tiles = true;
    dlg.apply();
    finish(&mut dlg);
    assert_eq!(dlg.errors.len(), 1);
    assert!(dlg.outcome.is_none());
    dlg.apply();
    finish(&mut dlg);
    assert_eq!(dlg.errors.len(), 1);
    dlg.proceed_anyway();
    assert_eq!(dlg.outcome, Some(CleanupOutcome::Proceed));
    assert!(outside.exists());
}

/// A data dir whose `tiles` is a symbolic link, so the first run with the tile box ticked fails
/// and the button reads "Retry".
#[cfg(unix)]
fn failing_setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let (root, data, settings) = setup();
    let outside = root.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::remove_dir_all(data.join("tiles")).unwrap();
    std::os::unix::fs::symlink(&outside, data.join("tiles")).unwrap();
    (root, data, settings)
}

/// A Retry runs the stored plan: "User Settings" ticked on the first attempt and cleared after
/// the failure still resets the settings on the Retry.
#[cfg(unix)]
#[test]
fn retry_keeps_the_settings_reset_of_the_first_attempt() {
    let (_r, data, settings) = failing_setup();
    let mut dlg = CleanupDlg::new(settings.clone(), data.clone());
    dlg.choice.tiles = true;
    dlg.apply();
    finish(&mut dlg);
    assert_eq!(dlg.errors.len(), 1, "{:?}", dlg.errors);
    assert!(settings.is_file());
    assert_eq!(
        Settings::load_or_default(&settings).unwrap(),
        Settings::default()
    );
    // the user edits the settings elsewhere and clears the box: the Retry still resets
    let custom = Settings {
        first_run: false,
        ..Settings::default()
    };
    custom.save(&settings).unwrap();
    dlg.choice.settings = false;
    dlg.apply();
    finish(&mut dlg);
    assert_eq!(dlg.errors.len(), 1, "{:?}", dlg.errors);
    // the file exists: `load_or_default` alone would also return defaults for a missing file
    assert!(
        settings.is_file(),
        "the Retry writes the settings file, never deletes it"
    );
    assert_eq!(
        Settings::load_or_default(&settings).unwrap(),
        Settings::default()
    );
}

/// The converse: cleared on the first attempt and ticked after the failure, the Retry leaves
/// the settings file untouched.
#[cfg(unix)]
#[test]
fn retry_does_not_add_a_settings_reset() {
    let (_r, data, settings) = failing_setup();
    let mut dlg = CleanupDlg::new(settings.clone(), data.clone());
    dlg.choice.tiles = true;
    dlg.choice.settings = false;
    dlg.apply();
    finish(&mut dlg);
    assert_eq!(dlg.errors.len(), 1, "{:?}", dlg.errors);
    dlg.choice.settings = true;
    dlg.apply();
    finish(&mut dlg);
    assert_eq!(dlg.errors.len(), 1, "{:?}", dlg.errors);
    assert_eq!(fs::read(&settings).unwrap(), b"x", "settings untouched");
}

#[test]
fn data_dir_and_settings_path_are_absolute() {
    assert!(airscout::app::data_dir().is_absolute());
    assert!(as_settings::Settings::default_path().is_absolute());
}
