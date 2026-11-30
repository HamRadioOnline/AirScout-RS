//! History from URL: the pure helpers and the download job against a mockito server, a temp
//! data dir and a fake disk (no network, no 50 GB).
use airscout::analysis::AnalysisJob;
use airscout::history_download::{
    archive_url, keep, parse_aclist, read_capped, run, run_with_stall, step_entry_names, DiskSpace,
    DownloadRequest, Filter,
};
use airscout::jobs::{JobCtx, JobEvent};
use airscout::services::ServiceEvent;
use airscout::ui::dialogs::history_url::HistoryUrlDlg;
use as_aircraft::db::AircraftType;
use as_aircraft::positions::PositionDb;
use as_aircraft::{PlaneCategory, PlaneInfo};
use as_settings::Settings;
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const GB: u64 = 1024 * 1024 * 1024;

struct FakeDisk(u64);

impl DiskSpace for FakeDisk {
    fn available(&self, _dir: &Path) -> io::Result<u64> {
        Ok(self.0)
    }
}

fn date() -> NaiveDate {
    NaiveDate::from_ymd_opt(2017, 7, 1).unwrap()
}

fn plane_json(hex: &str, lat: f64, alt: f64, post_ms: i64) -> String {
    format!(
        r#"{{"Icao":"{hex}","Call":"DLH123","Lat":{lat},"Long":8.1,"Trak":90.4,"GAlt":{alt},"Spd":400.7,"Reg":"D-ABCD","Type":"A320","PosTime":{post_ms}}}"#
    )
}

fn step_json(planes: &[String]) -> String {
    format!(
        r#"{{"acList":[{}],"total":{}}}"#,
        planes.join(","),
        planes.len()
    )
}

/// A zip with the given step files (stored under the names of `step_entry_names`).
fn zip_with(steps: &[(usize, String)]) -> Vec<u8> {
    let names = step_entry_names(date(), 5);
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for (i, json) in steps {
        w.start_file(names[*i].clone(), opts).unwrap();
        w.write_all(json.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn two_step_zip() -> Vec<u8> {
    // 2017-07-01 00:05:00Z and 00:10:00Z
    zip_with(&[
        (
            1,
            step_json(&[plane_json("3C6444", 50.1, 30000.0, 1_498_867_500_000)]),
        ),
        (
            2,
            step_json(&[plane_json("3C6444", 50.2, 30000.0, 1_498_867_800_000)]),
        ),
    ])
}

fn req(base: &str, dir: &Path) -> DownloadRequest {
    DownloadRequest {
        url_base: base.to_string(),
        date: date(),
        step_min: 5,
        dir: dir.to_path_buf(),
        filter: Filter::from_settings(&Settings::default()),
    }
}

fn ctx() -> (JobCtx, Receiver<ServiceEvent>, Arc<AtomicBool>) {
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    (JobCtx::new(3, cancel.clone(), tx), rx, cancel)
}

fn events(rx: &Receiver<ServiceEvent>) -> Vec<JobEvent> {
    rx.try_iter()
        .map(|e| match e {
            ServiceEvent::Job { event, .. } => event,
            other => panic!("unexpected {other:?}"),
        })
        .collect()
}

fn done(ev: &[JobEvent]) -> Option<&str> {
    ev.iter().find_map(|e| match e {
        JobEvent::Done(s) => Some(s.as_str()),
        _ => None,
    })
}

fn failed(ev: &[JobEvent]) -> Option<&str> {
    ev.iter().find_map(|e| match e {
        JobEvent::Failed(s) => Some(s.as_str()),
        _ => None,
    })
}

fn run_job(data: &Path, r: &DownloadRequest, disk: u64) -> Vec<JobEvent> {
    let (c, rx, _) = ctx();
    run(&c, data, r, &FakeDisk(disk));
    events(&rx)
}

#[test]
fn archive_url_adds_slash() {
    assert_eq!(
        archive_url("http://h/x", date()),
        "http://h/x/2017-07-01.zip"
    );
    assert_eq!(
        archive_url("http://h/x/", date()),
        "http://h/x/2017-07-01.zip"
    );
}

#[test]
fn archive_url_puts_the_file_before_the_query() {
    // deviates from the C# plain concatenation (MapDlg.cs:8880-8890)
    assert_eq!(
        archive_url("https://h/x?token=S", date()),
        "https://h/x/2017-07-01.zip?token=S"
    );
    assert_eq!(
        archive_url("https://h/x/?token=S", date()),
        "https://h/x/2017-07-01.zip?token=S"
    );
}

#[test]
fn step_entry_names_every_5_min() {
    let n = step_entry_names(date(), 5);
    assert_eq!(n.len(), 288);
    assert_eq!(n[0], "2017-07-01-0000Z.json");
    assert_eq!(n[1], "2017-07-01-0005Z.json");
    assert_eq!(n[287], "2017-07-01-2355Z.json");
    // a step of 0 is treated as 1 and never loops forever
    assert_eq!(step_entry_names(date(), 0).len(), 1440);
}

#[test]
fn parse_aclist_fields() {
    let json = format!(
        r#"{{"acList":[{},{{"Icao":"ABCDEF"}}]}}"#,
        plane_json("3C6444", 50.1, 30000.7, 1_498_867_500_123)
    );
    let types = |t: &str| {
        (t == "A320").then(|| AircraftType {
            icao: "A320".into(),
            iata: String::new(),
            manufacturer: "Airbus".into(),
            model: "A320".into(),
            category: PlaneCategory::Medium,
            last_updated: Utc::now(),
        })
    };
    let v = parse_aclist(&json, &types);
    assert_eq!(v.len(), 2);
    let p = &v[0];
    assert_eq!(p.hex, "3C6444");
    assert_eq!(p.call, "DLH123");
    assert_eq!(p.reg, "D-ABCD");
    assert_eq!((p.lat, p.lon), (50.1, 8.1));
    // Trak, GAlt and Spd are truncated to int like ReadPropertyDoubleToInt
    assert_eq!((p.track, p.alt_ft, p.speed_kts), (90.0, 30000.0, 400.0));
    assert_eq!(p.type_code, "A320");
    assert_eq!(p.manufacturer, "Airbus");
    assert_eq!(p.category, PlaneCategory::Medium);
    assert_eq!(p.time, Utc.timestamp_millis_opt(1_498_867_500_123).unwrap());
    // a record with only an Icao: missing values are C# MinValue, the type is unknown
    let q = &v[1];
    assert_eq!(q.hex, "ABCDEF");
    assert_eq!(q.time, DateTime::<Utc>::MIN_UTC);
    assert_eq!(q.lat, f64::MIN);
    assert_eq!(q.manufacturer, "[unknown]");
    assert!(!keep(q, &Settings::default()));
    // garbage is not a panic
    assert!(parse_aclist("not json", &types).is_empty());
    assert!(parse_aclist(r#"{"acList":5}"#, &types).is_empty());
}

#[test]
fn keep_filters_alt_and_area() {
    let s = Settings::default(); // 5000..12200 m, lat 35..60, lon -15..30
    let json = step_json(&[
        plane_json("3C6444", 50.0, 30000.0, 1_498_867_500_000), // 9144 m: kept
        plane_json("3C6445", 50.0, 1000.0, 1_498_867_500_000),  // 305 m: too low
        plane_json("3C6446", 50.0, 45000.0, 1_498_867_500_000), // 13716 m: too high
        plane_json("3C6447", 70.0, 30000.0, 1_498_867_500_000), // outside the area
    ]);
    let v: Vec<PlaneInfo> = parse_aclist(&json, &|_| None);
    let kept: Vec<&str> = v
        .iter()
        .filter(|p| keep(p, &s))
        .map(|p| p.hex.as_str())
        .collect();
    assert_eq!(kept, ["3C6444"]);
    // every side of the area is a bound
    let ok = v.iter().find(|p| p.hex == "3C6444").unwrap().clone();
    for (lat, lon) in [(30.0, 8.1), (65.0, 8.1), (50.0, -20.0), (50.0, 40.0)] {
        let p = PlaneInfo {
            lat,
            lon,
            ..ok.clone()
        };
        assert!(!keep(&p, &s), "{lat}/{lon} is outside");
    }
}

#[test]
fn read_capped_refuses_oversize() {
    assert_eq!(
        read_capped(Cursor::new(vec![1u8; 10]), 10).unwrap(),
        Some(vec![1u8; 10])
    );
    assert_eq!(read_capped(Cursor::new(vec![1u8; 11]), 10).unwrap(), None);
}

#[test]
fn low_disk_space_refuses_before_request() {
    let mut server = mockito::Server::new();
    let m = server.mock("GET", mockito::Matcher::Any).expect(0).create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    let ev = run_job(data.path(), &req(&server.url(), &dir), 50 * GB - 1);
    assert_eq!(
        failed(&ev),
        Some(
            format!(
                "Not enough disk space to run this operation: {}",
                dir.display()
            )
            .as_str()
        )
    );
    m.assert();
    // 50 GB exactly is enough
    let ev = run_job(data.path(), &req("http://127.0.0.1:1", &dir), 50 * GB);
    assert!(failed(&ev).is_some_and(|e| !e.contains("disk space")));
}

#[test]
fn http_404_reports_error_and_imports_nothing() {
    let mut server = mockito::Server::new();
    let m = server
        .mock("GET", "/2017-07-01.zip")
        .with_status(404)
        .create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    let ev = run_job(data.path(), &req(&server.url(), &dir), 60 * GB);
    m.assert();
    assert!(failed(&ev).unwrap().contains("404"));
    assert_eq!(PositionDb::open(data.path()).unwrap().count().unwrap(), 0);
    assert!(!dir.join("2017-07-01.zip").exists());
    assert!(!dir.join("2017-07-01.zip.part").exists());
}

#[test]
fn http_500_and_network_down_are_errors() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_status(500)
        .create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    let ev = run_job(data.path(), &req(&server.url(), &dir), 60 * GB);
    assert!(failed(&ev).unwrap().contains("500"));
    let ev = run_job(data.path(), &req("http://127.0.0.1:1", &dir), 60 * GB);
    assert!(failed(&ev).is_some());
}

#[test]
fn error_texts_do_not_carry_the_query() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .match_query(mockito::Matcher::Any)
        .with_status(403)
        .create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    let base = format!("{}?token=SECRET123", server.url());
    let ev = run_job(data.path(), &req(&base, &dir), 60 * GB);
    for e in &ev {
        let text = match e {
            JobEvent::Progress(s) | JobEvent::Done(s) | JobEvent::Failed(s) => s,
            _ => continue,
        };
        assert!(!text.contains("SECRET123"), "{text}");
    }
    assert!(
        !format!("{:?}", AnalysisJob::Download(Box::new(req(&base, &dir)))).contains("SECRET123")
    );
}

#[test]
fn corrupt_zip_is_error_not_panic() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_body("this is not a zip archive at all")
        .create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    let ev = run_job(data.path(), &req(&server.url(), &dir), 60 * GB);
    assert!(failed(&ev).unwrap().contains("zip"));
    // a zip we just downloaded and cannot read is dropped, so the next try downloads again
    assert!(!dir.join("2017-07-01.zip").exists());
}

#[test]
fn truncated_zip_is_error() {
    let mut z = two_step_zip();
    z.truncate(z.len() / 2);
    let mut server = mockito::Server::new();
    server.mock("GET", "/2017-07-01.zip").with_body(z).create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    let ev = run_job(data.path(), &req(&server.url(), &dir), 60 * GB);
    assert!(failed(&ev).is_some());
    assert_eq!(PositionDb::open(data.path()).unwrap().count().unwrap(), 0);
}

#[test]
fn missing_steps_are_counted() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_body(two_step_zip())
        .create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    let ev = run_job(data.path(), &req(&server.url(), &dir), 60 * GB);
    assert_eq!(done(&ev), Some("2 steps imported, 286 missing"));
}

#[test]
fn archive_without_any_step_is_an_error() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_body(zip_with(&[]))
        .create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    let ev = run_job(data.path(), &req(&server.url(), &dir), 60 * GB);
    assert!(failed(&ev).unwrap().contains("288"));
}

#[test]
fn download_imports_into_position_db() {
    let mut server = mockito::Server::new();
    let m = server
        .mock("GET", "/2017-07-01.zip")
        .match_header("user-agent", as_net::user_agent().as_str())
        .with_body(two_step_zip())
        .expect(1)
        .create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    let ev = run_job(data.path(), &req(&server.url(), &dir), 60 * GB);
    m.assert();
    assert!(done(&ev).is_some(), "{ev:?}");
    let rows = PositionDb::open(data.path())
        .unwrap()
        .get_all(DateTime::<Utc>::MIN_UTC, DateTime::<Utc>::MAX_UTC)
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].hex, "3C6444");
    assert_eq!(
        rows[0].last_updated,
        Utc.with_ymd_and_hms(2017, 7, 1, 0, 5, 0).unwrap()
    );
    assert_eq!((rows[0].lat, rows[0].alt_ft), (50.1, 30000.0));
    // the zip is kept, the .part is gone, the csv has the C# header and row format
    assert!(dir.join("2017-07-01.zip").exists());
    assert!(!dir.join("2017-07-01.zip.part").exists());
    let csv = std::fs::read_to_string(dir.join("2017-07-01.csv")).unwrap();
    let mut lines = csv.lines();
    assert_eq!(
        lines.next(),
        Some("time;call;reg;hex;lat;lon;track;alt;speed;squawk;radar;type")
    );
    assert_eq!(
        lines.next(),
        Some(
            "2017-07-01 00:05:00Z;DLH123;D-ABCD;3C6444;50.10000000;8.10000000;90;30000;400;;;A320"
        )
    );
}

#[test]
fn existing_zip_is_not_downloaded_again() {
    let mut server = mockito::Server::new();
    let m = server.mock("GET", mockito::Matcher::Any).expect(0).create();
    let data = tempfile::tempdir().unwrap();
    let dir: PathBuf = data.path().join("h");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("2017-07-01.zip"), two_step_zip()).unwrap();
    let ev = run_job(data.path(), &req(&server.url(), &dir), 60 * GB);
    m.assert();
    assert_eq!(done(&ev), Some("2 steps imported, 286 missing"));
}

#[test]
fn corrupt_existing_zip_is_kept() {
    let data = tempfile::tempdir().unwrap();
    let dir: PathBuf = data.path().join("h");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("2017-07-01.zip"), b"junk").unwrap();
    let ev = run_job(data.path(), &req("http://127.0.0.1:1", &dir), 60 * GB);
    assert!(failed(&ev).unwrap().contains("zip"));
    assert!(dir.join("2017-07-01.zip").exists());
}

#[test]
fn cancel_stops_download() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_chunked_body(|w| {
            w.write_all(&[0u8; 1024])?;
            w.flush()?;
            std::thread::sleep(Duration::from_secs(4));
            Ok(())
        })
        .create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    let (c, rx, cancel) = ctx();
    let r = req(&server.url(), &dir);
    let flag = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        flag.store(true, Ordering::Relaxed);
    });
    let t = Instant::now();
    run(&c, data.path(), &r, &FakeDisk(60 * GB));
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    let ev = events(&rx);
    assert!(done(&ev).is_none() && failed(&ev).is_none(), "{ev:?}");
    assert!(!dir.join("2017-07-01.zip").exists());
    assert!(!dir.join("2017-07-01.zip.part").exists());
}

#[test]
fn start_needs_a_url_and_a_date() {
    let mut d = HistoryUrlDlg::new(&Settings::default().analysis);
    assert!(!d.can_start());
    d.url = "https://example.invalid/archive".into();
    // the disclaimer is asked on Start, not before (D-056)
    assert!(d.can_start(), "Start asks for the disclaimer itself");
    d.url = "   ".into();
    assert!(!d.can_start());
}

#[test]
fn request_normalises_what_it_sends_only() {
    let mut a = Settings::default().analysis;
    a.history_url = " https://example.invalid/archive ".into();
    a.history_step_min = 0;
    let d = HistoryUrlDlg::new(&a);
    // the dialog shows the stored values as they are
    assert_eq!(d.step_min, 0);
    assert_eq!(d.url, a.history_url);
    let data = Path::new("/data");
    let r = d.request(data, &Settings::default()).unwrap();
    assert_eq!(r.url_base, "https://example.invalid/archive");
    assert_eq!(r.step_min, 1);
    assert_eq!(r.dir, data.join("Tmp").join("History"));
    // nothing was edited: nothing is written back
    let mut stored = a.clone();
    d.store(&mut stored);
    assert!(stored == a);
}

#[test]
fn store_writes_edited_fields_as_entered() {
    let mut a = Settings::default().analysis;
    a.history_directory = " /d ".into();
    let mut d = HistoryUrlDlg::new(&a);
    let data = Path::new("/data");
    // a stored directory that names no folder is sent trimmed (older settings, hand edits)
    let r = d.request(data, &Settings::default()).unwrap();
    assert_eq!(r.dir, Path::new("/d"));
    d.url = " http://localhost/x ".into();
    d.edits.url = true;
    d.pick_folder("/picked ".into()).unwrap();
    let r = d.request(data, &Settings::default()).unwrap();
    assert_eq!(r.url_base, "http://localhost/x", "the request is trimmed");
    assert_eq!(
        r.dir,
        Path::new("/picked "),
        "the picked folder is sent exactly"
    );
    d.store(&mut a);
    assert_eq!(a.history_url, " http://localhost/x ", "stored as typed");
    assert_eq!(a.history_directory, "/picked ", "stored as picked");
}

const URL_SECRETS: &str = "u:secret@";

fn texts(ev: &[JobEvent]) -> Vec<&str> {
    ev.iter()
        .filter_map(|e| match e {
            JobEvent::Progress(s) | JobEvent::Done(s) | JobEvent::Failed(s) => Some(s.as_str()),
            _ => None,
        })
        .collect()
}

fn assert_clean(text: &str) {
    for bad in ["secret", "token", "u:", URL_SECRETS] {
        assert!(!text.contains(bad), "{bad} in {text}");
    }
}

#[test]
fn userinfo_and_query_are_redacted_everywhere() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/p/2017-07-01.zip")
        .match_query(mockito::Matcher::Any)
        .with_status(403)
        .create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    let base = server
        .url()
        .replace("http://", "http://u:secret@")
        .to_string()
        + "/p?token=x";
    let r = req(&base, &dir);
    assert_clean(&format!("{r:?}"));
    let ev = run_job(data.path(), &r, 60 * GB);
    assert!(failed(&ev).unwrap().contains("403"));
    for t in texts(&ev) {
        assert_clean(t);
    }
    // a user name without a password too
    let one = req("https://u@h/p", &dir);
    assert!(!format!("{one:?}").contains("u@"));
}

#[test]
fn local_failure_keeps_a_fresh_zip() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_body(zip_with(&[]))
        .create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    // a readable archive without steps fails after it was published: it stays
    let ev = run_job(data.path(), &req(&server.url(), &dir), 60 * GB);
    assert!(failed(&ev).unwrap().contains("288"), "{ev:?}");
    assert_eq!(
        std::fs::read(dir.join("2017-07-01.zip")).unwrap(),
        zip_with(&[])
    );
}

#[test]
fn csv_name_taken_by_a_directory_is_kept() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_body(two_step_zip())
        .create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    std::fs::create_dir_all(dir.join("2017-07-01.csv")).unwrap();
    let ev = run_job(data.path(), &req(&server.url(), &dir), 60 * GB);
    assert!(done(&ev).unwrap().contains("2017-07-01.csv in"), "{ev:?}");
    assert!(dir.join("2017-07-01.csv").is_dir());
    assert!(dir.join("2017-07-01.zip").exists());
}

#[test]
fn unreadable_fresh_zip_is_deleted() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_body("not a zip")
        .create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    let ev = run_job(data.path(), &req(&server.url(), &dir), 60 * GB);
    assert!(failed(&ev).unwrap().contains("zip"));
    assert!(!dir.join("2017-07-01.zip").exists());
}

#[test]
fn stalled_server_ends_the_download_with_an_error() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_chunked_body(|w| {
            w.write_all(&[0u8; 1024])?;
            w.flush()?;
            std::thread::sleep(Duration::from_secs(4));
            Ok(())
        })
        .create();
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("h");
    let (c, rx, _) = ctx();
    let t = Instant::now();
    run_with_stall(
        &c,
        data.path(),
        &req(&server.url(), &dir),
        &FakeDisk(60 * GB),
        Duration::from_millis(400),
    );
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    let ev = events(&rx);
    assert!(failed(&ev).unwrap().contains("stalled"), "{ev:?}");
    assert!(!dir.join("2017-07-01.zip.part").exists());
}

// ---- staging under the data directory (Task 7) ----

const STEM: &str = "2017-07-01";

fn staging_root(data: &Path) -> PathBuf {
    data.join("Tmp").join("HistoryStaging")
}

/// The run directories under `<data>/Tmp/HistoryStaging` (none when it does not exist; any
/// other read error fails the test).
fn run_dirs(data: &Path) -> Vec<PathBuf> {
    let root = staging_root(data);
    let mut v: Vec<PathBuf> = match std::fs::read_dir(&root) {
        Ok(r) => r.map(|e| e.unwrap().path()).collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => panic!("cannot read {}: {e}", root.display()),
    };
    v.sort();
    v
}

/// Every file and directory below `root` with its bytes (directories: `None`), links as
/// `link:<target>`; links are not followed.
fn tree(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            let m = std::fs::symlink_metadata(&p).unwrap();
            let rel = p.strip_prefix(root).unwrap().to_path_buf();
            if m.file_type().is_symlink() {
                let t = std::fs::read_link(&p).unwrap();
                out.push((rel, Some(format!("link:{}", t.display()).into_bytes())));
            } else if m.is_dir() {
                out.push((rel, None));
                stack.push(p);
            } else {
                out.push((rel, Some(std::fs::read(&p).unwrap())));
            }
        }
    }
    out.sort();
    out
}

/// Releases a stalling server body when dropped.
struct Gate(Arc<AtomicBool>);

impl Gate {
    fn open(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.open();
    }
}

/// A server that sends `head`, waits until the gate opens (at most 20 s), then sends `tail`.
/// It counts its connections.
fn stalling(head: Vec<u8>, tail: Vec<u8>) -> (mockito::ServerGuard, Gate, Arc<AtomicUsize>) {
    let mut server = mockito::Server::new();
    let open = Arc::new(AtomicBool::new(false));
    let hits = Arc::new(AtomicUsize::new(0));
    let (o, h) = (open.clone(), hits.clone());
    server
        .mock("GET", mockito::Matcher::Any)
        .with_chunked_body(move |w| {
            h.fetch_add(1, Ordering::SeqCst);
            w.write_all(&head)?;
            w.flush()?;
            let t = Instant::now();
            while !o.load(Ordering::SeqCst) && t.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(20));
            }
            w.write_all(&tail)?;
            w.flush()
        })
        .create();
    (server, Gate(open), hits)
}

/// `two_step_zip` split so that the first part alone is no archive.
fn split_zip(z: Vec<u8>) -> (Vec<u8>, Vec<u8>) {
    let mut head = z;
    let tail = head.split_off(head.len() / 2);
    (head, tail)
}

struct Running {
    handle: JoinHandle<()>,
    rx: Receiver<ServiceEvent>,
    cancel: Arc<AtomicBool>,
}

impl Running {
    fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    fn end(self) -> Vec<JobEvent> {
        self.handle.join().unwrap();
        events(&self.rx)
    }
}

fn start(data: &Path, r: DownloadRequest) -> Running {
    let (c, rx, cancel) = ctx();
    let data = data.to_path_buf();
    let handle = std::thread::spawn(move || {
        run_with_stall(&c, &data, &r, &FakeDisk(60 * GB), Duration::from_secs(30));
    });
    Running { handle, rx, cancel }
}

/// Wait until a run directory other than those in `known` holds a non-empty `.part` file.
fn wait_for_part(data: &Path, known: &[PathBuf]) -> PathBuf {
    let t = Instant::now();
    loop {
        for d in run_dirs(data) {
            let part = d.join(format!("{STEM}.zip.part"));
            if !known.contains(&d) && std::fs::metadata(&part).is_ok_and(|m| m.len() > 0) {
                return d;
            }
        }
        assert!(t.elapsed() < Duration::from_secs(10), "no .part in staging");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn importing(ev: &[JobEvent]) -> Vec<PathBuf> {
    ev.iter()
        .filter_map(|e| match e {
            JobEvent::Progress(t) => t.strip_prefix("Importing ").map(PathBuf::from),
            _ => None,
        })
        .collect()
}

/// One step at 00:05Z with the given hex.
fn one_step_zip(hex: &str) -> Vec<u8> {
    zip_with(&[(
        1,
        step_json(&[plane_json(hex, 50.3, 30000.0, 1_498_867_500_000)]),
    )])
}

fn hexes(data: &Path) -> Vec<String> {
    PositionDb::open(data)
        .unwrap()
        .get_all(DateTime::<Utc>::MIN_UTC, DateTime::<Utc>::MAX_UTC)
        .unwrap()
        .into_iter()
        .map(|p| p.hex)
        .collect()
}

#[test]
fn partial_download_lives_in_staging() {
    let (server, gate, _) = stalling(vec![0u8; 1024], Vec::new());
    let data = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let run = start(data.path(), req(&server.url(), dest.path()));
    let d = wait_for_part(data.path(), &[]);
    assert!(d.starts_with(staging_root(data.path())));
    assert!(tree(dest.path()).is_empty(), "{:?}", tree(dest.path()));
    run.cancel();
    let ev = run.end();
    gate.open();
    assert!(done(&ev).is_none() && failed(&ev).is_none(), "{ev:?}");
    assert!(tree(dest.path()).is_empty());
    assert!(
        run_dirs(data.path()).is_empty(),
        "{:?}",
        run_dirs(data.path())
    );
}

#[test]
fn invalid_archive_is_removed_only_from_staging() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_body("this is not a zip archive at all")
        .create();
    let data = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    std::fs::write(dest.path().join("other.txt"), b"keep").unwrap();
    let before = tree(dest.path());
    let ev = run_job(data.path(), &req(&server.url(), dest.path()), 60 * GB);
    assert!(failed(&ev).unwrap().contains("zip"), "{ev:?}");
    assert_eq!(tree(dest.path()), before);
    assert!(run_dirs(data.path()).is_empty());
}

#[test]
fn valid_archive_moves_to_destination() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_body(two_step_zip())
        .create();
    let data = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let ev = run_job(data.path(), &req(&server.url(), dest.path()), 60 * GB);
    assert_eq!(done(&ev), Some("2 steps imported, 286 missing"), "{ev:?}");
    assert_eq!(
        std::fs::read(dest.path().join("2017-07-01.zip")).unwrap(),
        two_step_zip()
    );
    let csv = std::fs::read_to_string(dest.path().join("2017-07-01.csv")).unwrap();
    assert!(csv.starts_with("time;call;reg;hex;"), "{csv}");
    assert_eq!(tree(dest.path()).len(), 2, "{:?}", tree(dest.path()));
    assert!(run_dirs(data.path()).is_empty());
}

#[test]
fn archive_appearing_during_the_transfer_is_kept() {
    let (head, tail) = split_zip(two_step_zip());
    let (server, gate, _) = stalling(head, tail);
    let data = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let run = start(data.path(), req(&server.url(), dest.path()));
    wait_for_part(data.path(), &[]);
    let theirs = one_step_zip("3C6455");
    std::fs::write(dest.path().join("2017-07-01.zip"), &theirs).unwrap();
    gate.open();
    let ev = run.end();
    assert_eq!(done(&ev), Some("1 steps imported, 287 missing"), "{ev:?}");
    assert_eq!(
        std::fs::read(dest.path().join("2017-07-01.zip")).unwrap(),
        theirs
    );
    assert_eq!(hexes(data.path()), ["3C6455"]);
    let csv = std::fs::read_to_string(dest.path().join("2017-07-01.csv")).unwrap();
    assert!(csv.contains(";3C6455;"), "{csv}");
    assert!(run_dirs(data.path()).is_empty());
}

#[test]
fn overlapping_runs_stage_apart() {
    let (sa, ga, _) = stalling(vec![0u8; 1024], Vec::new());
    let (sb, gb, _) = stalling(vec![0u8; 1024], Vec::new());
    let data = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = start(data.path(), req(&sa.url(), dest.path()));
    let da = wait_for_part(data.path(), &[]);
    let b = start(data.path(), req(&sb.url(), dest.path()));
    let db = wait_for_part(data.path(), std::slice::from_ref(&da));
    assert_ne!(da, db);
    a.cancel();
    a.end();
    ga.open();
    assert!(!da.exists());
    assert!(db.join("2017-07-01.zip.part").exists());
    b.cancel();
    b.end();
    gb.open();
    assert!(run_dirs(data.path()).is_empty());
}

#[test]
fn existing_csv_is_kept() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_body(two_step_zip())
        .create();
    let data = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let csv = dest.path().join("2017-07-01.csv");
    std::fs::write(&csv, b"other bytes").unwrap();
    let ev = run_job(data.path(), &req(&server.url(), dest.path()), 60 * GB);
    assert_eq!(std::fs::read(&csv).unwrap(), b"other bytes");
    assert_eq!(hexes(data.path()), ["3C6444", "3C6444"]);
    let kept = format!(
        "2 steps imported, 286 missing; 2017-07-01.csv in {} already existed and was kept",
        dest.path().display()
    );
    assert_eq!(done(&ev), Some(kept.as_str()), "{ev:?}");
}

#[cfg(unix)]
#[test]
fn existing_csv_symlink_is_kept() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_body(two_step_zip())
        .create();
    let data = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("target.txt");
    std::fs::write(&target, b"target bytes").unwrap();
    let csv = dest.path().join("2017-07-01.csv");
    std::os::unix::fs::symlink(&target, &csv).unwrap();
    let ev = run_job(data.path(), &req(&server.url(), dest.path()), 60 * GB);
    assert_eq!(std::fs::read_link(&csv).unwrap(), target);
    assert_eq!(std::fs::read(&target).unwrap(), b"target bytes");
    assert_eq!(tree(outside.path()).len(), 1);
    assert_eq!(hexes(data.path()).len(), 2);
    assert!(
        done(&ev).unwrap().ends_with("already existed and was kept"),
        "{ev:?}"
    );
}

#[test]
fn two_runs_for_one_date_import_their_own_csv() {
    let (ha, ta) = split_zip(one_step_zip("3C6461"));
    let (hb, tb) = split_zip(one_step_zip("3C6462"));
    let (sa, ga, _) = stalling(ha, ta);
    let (sb, gb, _) = stalling(hb, tb);
    let data = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = start(data.path(), req(&sa.url(), dest.path()));
    let da = wait_for_part(data.path(), &[]);
    let b = start(data.path(), req(&sb.url(), dest.path()));
    let db = wait_for_part(data.path(), std::slice::from_ref(&da));
    ga.open();
    let ea = a.end();
    let csv = dest.path().join("2017-07-01.csv");
    let first = std::fs::read(&csv).unwrap();
    gb.open();
    let eb = b.end();
    assert_eq!(importing(&ea), [da.join("2017-07-01.csv")], "{ea:?}");
    assert_eq!(importing(&eb), [db.join("2017-07-01.csv")], "{eb:?}");
    assert_eq!(done(&ea), Some("1 steps imported, 287 missing"), "{ea:?}");
    assert!(
        done(&eb).unwrap().ends_with(&format!(
            "; 2017-07-01.csv in {} already existed and was kept",
            dest.path().display()
        )),
        "{eb:?}"
    );
    assert_eq!(std::fs::read(&csv).unwrap(), first);
    assert!(String::from_utf8(first).unwrap().contains(";3C6461;"));
    assert!(run_dirs(data.path()).is_empty());
}

/// Free space that is low under one directory only.
struct LowUnder(PathBuf);

impl DiskSpace for LowUnder {
    fn available(&self, dir: &Path) -> io::Result<u64> {
        Ok(if dir.starts_with(&self.0) {
            GB
        } else {
            60 * GB
        })
    }
}

/// The C# checks only the chosen folder's drive (MapDlg.cs:8875-8878): a small data disk (the
/// staging) with a large chosen disk runs; a small chosen disk is refused, and the text names it.
#[test]
fn space_is_checked_at_the_chosen_folder_only() {
    let data = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    // staging small, chosen folder large: the run goes ahead
    let mut server = mockito::Server::new();
    let m = server
        .mock("GET", "/2017-07-01.zip")
        .with_body(two_step_zip())
        .expect(1)
        .create();
    let (c, rx, _) = ctx();
    run(
        &c,
        data.path(),
        &req(&server.url(), dest.path()),
        &LowUnder(data.path().to_path_buf()),
    );
    let ev = events(&rx);
    m.assert();
    assert_eq!(failed(&ev), None, "{ev:?}");
    assert!(done(&ev).is_some(), "{ev:?}");
    assert!(dest.path().join("2017-07-01.zip").exists());
    assert!(run_dirs(data.path()).is_empty());
    // chosen folder small, staging large: refused before any request, naming the chosen folder
    let other = tempfile::tempdir().unwrap();
    let (server, _gate, hits) = stalling(two_step_zip(), Vec::new());
    let (c, rx, _) = ctx();
    run(
        &c,
        data.path(),
        &req(&server.url(), other.path()),
        &LowUnder(other.path().to_path_buf()),
    );
    let ev = events(&rx);
    assert_eq!(
        failed(&ev),
        Some(
            format!(
                "Not enough disk space to run this operation: {}",
                other.path().display()
            )
            .as_str()
        ),
        "{ev:?}"
    );
    assert_eq!(hits.load(Ordering::SeqCst), 0);
    assert!(tree(other.path()).is_empty());
    assert!(run_dirs(data.path()).is_empty());
}

#[cfg(unix)]
#[test]
fn staging_refused_when_tmp_is_a_symlink() {
    let (server, _gate, hits) = stalling(two_step_zip(), Vec::new());
    let data = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(outside.path().join("HistoryStaging")).unwrap();
    std::fs::write(outside.path().join("HistoryStaging/keep.txt"), b"keep").unwrap();
    std::os::unix::fs::symlink(outside.path(), data.path().join("Tmp")).unwrap();
    let before = tree(outside.path());
    let ev = run_job(data.path(), &req(&server.url(), dest.path()), 60 * GB);
    assert!(
        failed(&ev)
            .unwrap()
            .starts_with("cannot stage the download: "),
        "{ev:?}"
    );
    assert_eq!(hits.load(Ordering::SeqCst), 0);
    assert_eq!(tree(outside.path()), before);
    assert!(tree(dest.path()).is_empty());
}

/// While a run stalls, `<data>/Tmp` becomes a link to `outside`, which holds a sentinel under
/// the run's own names. `finish_ok` lets the transfer succeed instead of cancelling.
#[cfg(unix)]
fn swap_tmp_while_staging(finish_ok: bool) {
    let (head, tail) = split_zip(two_step_zip());
    let (server, gate, _) = stalling(head, tail);
    let data = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let run = start(data.path(), req(&server.url(), dest.path()));
    let d = wait_for_part(data.path(), &[]);
    let name = d.file_name().unwrap();
    std::fs::rename(data.path().join("Tmp"), data.path().join("Tmp.old")).unwrap();
    let sentinel = outside.path().join("HistoryStaging").join(name);
    std::fs::create_dir_all(&sentinel).unwrap();
    std::fs::write(sentinel.join("2017-07-01.zip.part"), b"sentinel").unwrap();
    std::os::unix::fs::symlink(outside.path(), data.path().join("Tmp")).unwrap();
    let before = tree(outside.path());
    if finish_ok {
        gate.open();
    } else {
        run.cancel();
    }
    let ev = run.end();
    assert!(
        failed(&ev).is_some_and(|e| e.contains("staging changed")),
        "{ev:?}"
    );
    assert!(done(&ev).is_none(), "{ev:?}");
    assert_eq!(tree(outside.path()), before);
    assert!(tree(dest.path()).is_empty(), "{:?}", tree(dest.path()));
}

#[cfg(unix)]
#[test]
fn staging_replaced_after_creation_removes_nothing_outside() {
    swap_tmp_while_staging(false);
    swap_tmp_while_staging(true);
}

/// While a run stalls, the data directory itself is renamed and replaced by a link to
/// `outside`, which holds a sentinel under the run's own staging path. `finish_ok` lets the
/// transfer succeed instead of cancelling.
#[cfg(unix)]
fn swap_data_root_while_staging(finish_ok: bool) {
    let (head, tail) = split_zip(two_step_zip());
    let (server, gate, _) = stalling(head, tail);
    let base = tempfile::tempdir().unwrap();
    let data = base.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let dest = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let run = start(&data, req(&server.url(), dest.path()));
    let d = wait_for_part(&data, &[]);
    let rel = d.strip_prefix(&data).unwrap().to_path_buf();
    std::fs::rename(&data, base.path().join("data.old")).unwrap();
    let sentinel = outside.path().join(&rel);
    std::fs::create_dir_all(&sentinel).unwrap();
    std::fs::write(sentinel.join("2017-07-01.zip.part"), b"sentinel").unwrap();
    std::os::unix::fs::symlink(outside.path(), &data).unwrap();
    let before = tree(outside.path());
    if finish_ok {
        gate.open();
    } else {
        run.cancel();
    }
    let ev = run.end();
    assert!(
        failed(&ev).is_some_and(|e| e.contains("staging changed")),
        "{ev:?}"
    );
    assert!(done(&ev).is_none(), "{ev:?}");
    assert_eq!(tree(outside.path()), before);
    assert!(tree(dest.path()).is_empty(), "{:?}", tree(dest.path()));
}

#[cfg(unix)]
#[test]
fn data_root_replaced_after_staging_removes_nothing_outside() {
    swap_data_root_while_staging(false);
    swap_data_root_while_staging(true);
}

/// A transfer of bytes that are no ZIP, while `theirs` appears as `<stem>.zip` in the
/// destination during the stall.
fn invalid_transfer_while_an_archive_appears(theirs: &[u8]) -> (Vec<JobEvent>, PathBuf) {
    let (server, gate, _) = stalling(b"this is not".to_vec(), b" a zip archive".to_vec());
    let data = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let run = start(data.path(), req(&server.url(), dest.path()));
    wait_for_part(data.path(), &[]);
    let zip = dest.path().join("2017-07-01.zip");
    std::fs::write(&zip, theirs).unwrap();
    gate.open();
    let ev = run.end();
    assert_eq!(std::fs::read(&zip).unwrap(), theirs);
    assert!(run_dirs(data.path()).is_empty());
    if done(&ev).is_some() {
        assert_eq!(hexes(data.path()), ["3C6455"]);
    }
    (ev, dest.keep())
}

#[test]
fn archive_appearing_during_an_invalid_transfer_is_used() {
    let theirs = one_step_zip("3C6455");
    let (ev, dest) = invalid_transfer_while_an_archive_appears(&theirs);
    assert_eq!(done(&ev), Some("1 steps imported, 287 missing"), "{ev:?}");
    let csv = std::fs::read_to_string(dest.join("2017-07-01.csv")).unwrap();
    assert!(csv.contains(";3C6455;"), "{csv}");
    std::fs::remove_dir_all(&dest).unwrap();
    let (ev, dest) = invalid_transfer_while_an_archive_appears(b"not mine either");
    let want = format!(
        "2017-07-01.zip in {} is not a readable zip archive; remove it, then start again",
        dest.display()
    );
    assert_eq!(failed(&ev), Some(want.as_str()), "{ev:?}");
    std::fs::remove_dir_all(&dest).unwrap();
}

#[cfg(unix)]
#[test]
fn destination_through_a_symlinked_ancestor_keeps_its_files() {
    let data = tempfile::tempdir().unwrap();
    let real = tempfile::tempdir().unwrap();
    let links = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(real.path().join("h")).unwrap();
    let old = real.path().join("h/2017-07-01.zip.part");
    std::fs::write(&old, b"older version").unwrap();
    let via = links.path().join("via");
    std::os::unix::fs::symlink(real.path(), &via).unwrap();
    let dest = via.join("h");
    let mut server = mockito::Server::new();
    let bad = server
        .mock("GET", "/2017-07-01.zip")
        .with_status(404)
        .create();
    let ev = run_job(data.path(), &req(&server.url(), &dest), 60 * GB);
    assert!(failed(&ev).unwrap().contains("404"), "{ev:?}");
    assert_eq!(std::fs::read(&old).unwrap(), b"older version");
    bad.remove();
    server
        .mock("GET", "/2017-07-01.zip")
        .with_body(two_step_zip())
        .create();
    let ev = run_job(data.path(), &req(&server.url(), &dest), 60 * GB);
    assert!(done(&ev).is_some(), "{ev:?}");
    assert_eq!(std::fs::read(&old).unwrap(), b"older version");
    assert!(run_dirs(data.path()).is_empty());
}
