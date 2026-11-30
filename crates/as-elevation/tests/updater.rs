mod common;
use as_elevation::{
    get_locs_from_rect, update_square, update_square_cached, Catalogue, ElevationError,
    ElevationModel, ElevationStore, UpdateProgress, ZipCache,
};
use as_geo::latlon::GRect;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder().build().unwrap()
}

fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in files {
            z.start_file(*name, opts).unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap();
    }
    buf.into_inner()
}

fn catalogue_zip() -> Vec<u8> {
    let cat = "// header line\n\nJO50AA.loc;2018-02-27 08:26:32Z\nJO50AB.loc;2018-02-27 08:26:33Z\nJO61UF.loc;2018-02-27 08:26:34Z\nJN58TD.loc;2018-02-27 08:26:35Z\nbroken line\n";
    zip_bytes(&[("files.cat", cat.as_bytes())])
}

fn fixture_zip() -> Vec<u8> {
    std::fs::read(common::fixture_dir().join("GLOBE/JO/JO50.zip")).unwrap()
}

#[test]
fn locs_from_rect_like_original() {
    let sq = get_locs_from_rect(GRect::new(50.0, 10.0, 51.0, 12.0), 2).unwrap();
    assert_eq!(sq, vec!["JO50", "JO60", "JO51", "JO61"]);
    assert!(get_locs_from_rect(GRect::new(51.0, 10.0, 50.0, 12.0), 2)
        .unwrap()
        .is_empty());
    assert!(get_locs_from_rect(GRect::new(50.0, 10.0, 51.0, 12.0), 4).is_err());
}

#[test]
fn catalogue_filters_by_rect() {
    let mut server = mockito::Server::new();
    let m = server
        .mock("GET", "/GLOBE/files.zip")
        .with_body(catalogue_zip())
        .create();
    let dir = tempfile::tempdir().unwrap();
    let cat = Catalogue::fetch(
        &client(),
        &server.url(),
        ElevationModel::Globe,
        GRect::new(50.0, 10.0, 51.0, 12.0),
        dir.path(),
    )
    .unwrap();
    m.assert();
    let keys: Vec<_> = cat.files.keys().cloned().collect();
    assert_eq!(keys, vec!["JO50AA", "JO50AB", "JO61UF"]);
    assert_eq!(
        cat.files["JO50AB"].to_rfc3339(),
        "2018-02-27T08:26:33+00:00"
    );
}

#[test]
fn catalogue_uses_cached_file_on_304() {
    let mut server = mockito::Server::new();
    let dir = tempfile::tempdir().unwrap();
    let rect = GRect::new(50.0, 10.0, 51.0, 12.0);
    let m1 = server
        .mock("GET", "/GLOBE/files.zip")
        .with_body(catalogue_zip())
        .expect(1)
        .create();
    Catalogue::fetch(
        &client(),
        &server.url(),
        ElevationModel::Globe,
        rect,
        dir.path(),
    )
    .unwrap();
    m1.assert();
    m1.remove();
    let m2 = server
        .mock("GET", "/GLOBE/files.zip")
        .match_header(
            "if-modified-since",
            mockito::Matcher::Regex(r"^\w{3}, \d{2} \w{3} \d{4} ".into()),
        )
        .with_status(304)
        .create();
    let cat = Catalogue::fetch(
        &client(),
        &server.url(),
        ElevationModel::Globe,
        rect,
        dir.path(),
    )
    .unwrap();
    m2.assert();
    assert_eq!(cat.files.len(), 3);
}

#[test]
fn update_square_writes_all_tiles() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/GLOBE/JO/JO50.zip")
        .with_body(fixture_zip())
        .create();
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    let mut events = Vec::new();
    let n = update_square(
        &client(),
        &server.url(),
        ElevationModel::Globe,
        "JO50",
        &store,
        None,
        &mut |p| events.push(p),
    )
    .unwrap();
    assert_eq!(n, 576);
    assert_eq!(store.count(ElevationModel::Globe).unwrap(), 576);
    assert!(matches!(
        events.last(),
        Some(UpdateProgress::Square { tiles: 576, .. })
    ));
}

#[test]
fn http_404_is_err_and_store_unchanged() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/GLOBE/JO/JO50.zip")
        .with_status(404)
        .create();
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    let r = update_square(
        &client(),
        &server.url(),
        ElevationModel::Globe,
        "JO50",
        &store,
        None,
        &mut |_| {},
    );
    // 404 = the server has no file for this square (open sea), distinct from other HTTP errors
    assert!(matches!(r, Err(ElevationError::NotFound(_))), "{r:?}");
    assert_eq!(store.count(ElevationModel::Globe).unwrap(), 0);
}

#[test]
fn truncated_zip_is_err_and_store_unchanged() {
    let mut server = mockito::Server::new();
    let z = fixture_zip();
    server
        .mock("GET", "/GLOBE/JO/JO50.zip")
        .with_body(&z[..z.len() / 2])
        .create();
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    let r = update_square(
        &client(),
        &server.url(),
        ElevationModel::Globe,
        "JO50",
        &store,
        None,
        &mut |_| {},
    );
    assert!(matches!(r, Err(ElevationError::Corrupt(_))), "{r:?}");
    assert_eq!(store.count(ElevationModel::Globe).unwrap(), 0);
}

#[test]
fn malformed_loc_rolls_back_whole_square() {
    let good = std::fs::read(common::fixture_dir().join("SRTM3/JO/JO50AA.loc")).unwrap();
    let body = zip_bytes(&[("JO50AA.loc", &good), ("JO50AB.loc", b"{ not json")]);
    let mut server = mockito::Server::new();
    server
        .mock("GET", "/SRTM3/JO/JO50.zip")
        .with_body(body)
        .create();
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    let r = update_square(
        &client(),
        &server.url(),
        ElevationModel::Srtm3,
        "JO50",
        &store,
        None,
        &mut |_| {},
    );
    assert!(
        matches!(r, Err(ElevationError::ArchiveTile { .. })),
        "{r:?}"
    );
    assert_eq!(store.count(ElevationModel::Srtm3).unwrap(), 0);
}

#[test]
fn invalid_square_is_err() {
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    let r = update_square(
        &client(),
        "http://127.0.0.1:9",
        ElevationModel::Globe,
        "J/50",
        &store,
        None,
        &mut |_| {},
    );
    assert!(
        matches!(r, Err(ElevationError::InvalidArgument(_))),
        "{r:?}"
    );
}

#[test]
#[ignore = "hits the real airscout.eu server"]
fn live_download_globe_jo50() {
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    let n = update_square(
        &client(),
        as_elevation::DEFAULT_BASE_URL,
        ElevationModel::Globe,
        "JO50",
        &store,
        None,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(n, 576);
}

/// Review M7: server data with non-ASCII names must not panic (byte slicing inside a char).
#[test]
fn catalogue_with_non_ascii_name_does_not_panic() {
    let mut server = mockito::Server::new();
    let cat = "JO5ÖAA.loc;2018-02-27 08:26:32Z\nJO50AA.loc;2018-02-27 08:26:32Z\n";
    let _m = server
        .mock("GET", "/GLOBE/files.zip")
        .with_body(zip_bytes(&[("files.cat", cat.as_bytes())]))
        .create();
    let dir = tempfile::tempdir().unwrap();
    let cat = Catalogue::fetch(
        &client(),
        &server.url(),
        ElevationModel::Globe,
        GRect::new(50.0, 10.0, 51.0, 12.0),
        dir.path(),
    )
    .unwrap();
    assert_eq!(cat.files.keys().collect::<Vec<_>>(), ["JO50AA"]);
}

#[test]
fn finding_289_uses_closed_square_bounds() {
    for (rect, expected) in [
        (
            GRect::new(50.6, 11.6, 51.4, 12.4),
            &["JO50", "JO60", "JO51", "JO61"][..],
        ),
        (GRect::new(50.99, 10.5, 51.5, 11.5), &["JO50", "JO51"][..]),
        (
            GRect::new(9.99, 179.49, 10.01, -179.49),
            &["RJ99", "AJ09", "RK90", "AK00"][..],
        ),
    ] {
        assert_eq!(get_locs_from_rect(rect, 2).unwrap(), expected);
    }
    assert_eq!(
        get_locs_from_rect(GRect::new(35.0, -15.0, 60.0, 30.0), 2)
            .unwrap()
            .len(),
        624
    );
    assert_eq!(
        get_locs_from_rect(GRect::new(89.99, 179.99, 90.0, 180.0), 3).unwrap(),
        ["RR99XX", "AR09AX"]
    );
}

#[test]
fn finding_289_closed_antimeridian_edge_uses_the_sampled_square() {
    use as_elevation::{prepare_area, TILE_MISSING};

    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    let model = ElevationModel::Globe;
    let sea = dir.path().join("sea.txt");
    let east = GRect::new(10.1, 179.9, 10.2, 180.0);
    let west = GRect::new(10.1, -180.0, 10.2, -179.9);
    let client = client();
    let prepare = |rect| {
        prepare_area(
            &store,
            &client,
            "http://localhost",
            model,
            rect,
            &sea,
            false,
            &mut |_| {},
        )
        .unwrap()
    };
    let path = |lon| {
        store
            .create_path(model, 10.15, lon, 10.15, lon, 500.0, false, None)
            .unwrap()
            .unwrap()
    };

    // The east interior is in RK90. Both aliases of the edge sample AK00.
    std::fs::write(&sea, "RK90\n").unwrap();
    let status = prepare(east);
    assert_eq!(status.missing, ["AK00"]);
    assert!(!status.complete);
    for lon in [-180.0, 180.0] {
        assert_eq!(
            store.elevation(model, 10.15, lon, false).unwrap(),
            TILE_MISSING
        );
        assert!(!path(lon).valid);
    }

    // Once the canonical edge square is known sea, treating its samples as
    // zero is valid from either side of the edge and for both aliases.
    std::fs::write(&sea, "RK90\nAK00\n").unwrap();
    for rect in [east, west] {
        assert!(prepare(rect).complete);
        for lon in [-180.0, 180.0] {
            assert!(rect.contains(10.15, lon));
            let p = path(lon);
            assert!(p.valid);
            assert_eq!(p.path, [0]);
        }
    }
}

#[test]
fn finding_374_download_error_omits_url_path_and_userinfo() {
    let mut server = mockito::Server::new();
    let request = server
        .mock("GET", "/SyntheticCredential/GLOBE/JO/JO50.zip")
        .with_status(500)
        .create();
    let base = server
        .url()
        .replacen("http://", "http://user:SyntheticCredential@", 1);
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    let error = update_square(
        &client(),
        &format!("{base}/SyntheticCredential"),
        ElevationModel::Globe,
        "JO50",
        &store,
        None,
        &mut |_| {},
    )
    .unwrap_err();
    request.assert();
    assert!(!format!("{error} {error:?}").contains("SyntheticCredential"));
    assert!(std::error::Error::source(&error).is_none());
}

// ---- the square zip cache (`Elevation_<M>_EnableCache`, `DownloadFileIfNewer`) ----

/// A localhost HTTP server that answers every request with `respond(head)` (status, body) and
/// records each request head (lower-cased). One request per connection.
struct LocalServer {
    url: String,
    heads: Arc<Mutex<Vec<String>>>,
}

impl LocalServer {
    fn start(respond: impl Fn(&str) -> (u16, Vec<u8>) + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let heads = Arc::new(Mutex::new(Vec::new()));
        let seen = heads.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    match stream.read(&mut byte) {
                        Ok(1) => head.push(byte[0]),
                        _ => break,
                    }
                }
                let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
                let (status, body) = respond(&head);
                seen.lock().unwrap().push(head);
                let reason = match status {
                    200 => "OK",
                    304 => "Not Modified",
                    404 => "Not Found",
                    _ => "Status",
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            }
        });
        Self { url, heads }
    }

    fn heads(&self) -> Vec<String> {
        self.heads.lock().unwrap().clone()
    }
}

fn conditional(head: &str) -> bool {
    head.contains("\r\nif-modified-since:")
}

/// `store.dir()/GLOBE/JO50.zip`.
fn cache_file(store: &ElevationStore) -> PathBuf {
    store.dir().join("GLOBE").join("JO50.zip")
}

fn write_garbage(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"not a zip archive").unwrap();
}

fn update_cached(
    server: &LocalServer,
    store: &ElevationStore,
    cache: ZipCache,
) -> Result<usize, ElevationError> {
    update_square_cached(
        &client(),
        &server.url,
        ElevationModel::Globe,
        "JO50",
        store,
        cache,
        None,
        &mut |_| {},
    )
}

fn clear_tiles(store: &ElevationStore) {
    store
        .with_conn(ElevationModel::Globe, |c| {
            Ok(c.execute("DELETE FROM Elevation", [])?)
        })
        .unwrap();
    assert_eq!(store.count(ElevationModel::Globe).unwrap(), 0);
}

#[test]
fn keep_writes_zip_and_reuses_on_304() {
    let server = LocalServer::start(|head| {
        if conditional(head) {
            (304, Vec::new())
        } else {
            (200, fixture_zip())
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    assert_eq!(update_cached(&server, &store, ZipCache::Keep).unwrap(), 576);
    assert_eq!(std::fs::read(cache_file(&store)).unwrap(), fixture_zip());
    // the second run asks If-Modified-Since, gets 304 and stores the tiles from the kept zip
    clear_tiles(&store);
    assert_eq!(update_cached(&server, &store, ZipCache::Keep).unwrap(), 576);
    assert_eq!(store.count(ElevationModel::Globe).unwrap(), 576);
    assert_eq!(std::fs::read(cache_file(&store)).unwrap(), fixture_zip());
    let heads = server.heads();
    assert_eq!(heads.len(), 2, "{heads:?}");
    assert!(heads[0].starts_with("get /globe/jo/jo50.zip "), "{heads:?}");
    assert!(!conditional(&heads[0]), "{heads:?}");
    assert!(conditional(&heads[1]), "{heads:?}");
    // one body download in total
    assert_eq!(heads.iter().filter(|h| !conditional(h)).count(), 1);
}

#[test]
fn keep_off_removes_stale_zip() {
    let server = LocalServer::start(|_| (200, fixture_zip()));
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    write_garbage(&cache_file(&store));
    assert_eq!(
        update_cached(&server, &store, ZipCache::Discard).unwrap(),
        576
    );
    assert_eq!(store.count(ElevationModel::Globe).unwrap(), 576);
    assert!(!cache_file(&store).exists());
    // in memory: the stale file was not offered as a validator
    let heads = server.heads();
    assert_eq!(heads.len(), 1, "{heads:?}");
    assert!(!conditional(&heads[0]), "{heads:?}");
}

#[test]
fn ignore_leaves_cache_file_alone() {
    let server = LocalServer::start(|_| (200, fixture_zip()));
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    write_garbage(&cache_file(&store));
    let n = update_square(
        &client(),
        &server.url,
        ElevationModel::Globe,
        "JO50",
        &store,
        None,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(n, 576);
    assert_eq!(
        std::fs::read(cache_file(&store)).unwrap(),
        b"not a zip archive"
    );
    let heads = server.heads();
    assert_eq!(heads.len(), 1, "{heads:?}");
    assert!(!conditional(&heads[0]), "{heads:?}");
}

#[test]
fn corrupt_cached_zip_is_redownloaded() {
    let server = LocalServer::start(|head| {
        if conditional(head) {
            (304, Vec::new())
        } else {
            (200, fixture_zip())
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    write_garbage(&cache_file(&store));
    assert_eq!(update_cached(&server, &store, ZipCache::Keep).unwrap(), 576);
    assert_eq!(store.count(ElevationModel::Globe).unwrap(), 576);
    assert_eq!(std::fs::read(cache_file(&store)).unwrap(), fixture_zip());
    let heads = server.heads();
    assert_eq!(heads.len(), 2, "{heads:?}");
    assert!(conditional(&heads[0]), "{heads:?}");
    assert!(!conditional(&heads[1]), "{heads:?}");
}

#[test]
fn corrupt_download_twice_is_err_and_removed() {
    let server = LocalServer::start(|_| (200, b"still not a zip".to_vec()));
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    let r = update_cached(&server, &store, ZipCache::Keep);
    assert!(matches!(r, Err(ElevationError::Corrupt(_))), "{r:?}");
    assert!(!cache_file(&store).exists());
    assert_eq!(store.count(ElevationModel::Globe).unwrap(), 0);
    let heads = server.heads();
    assert_eq!(heads.len(), 2, "{heads:?}");
    assert!(heads.iter().all(|h| !conditional(h)), "{heads:?}");
}

#[test]
fn keep_404_is_not_found_and_writes_nothing() {
    let server = LocalServer::start(|_| (404, Vec::new()));
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    let r = update_cached(&server, &store, ZipCache::Keep);
    assert!(matches!(r, Err(ElevationError::NotFound(_))), "{r:?}");
    assert!(!cache_file(&store).exists());
    let r = update_cached(&server, &store, ZipCache::Discard);
    assert!(matches!(r, Err(ElevationError::NotFound(_))), "{r:?}");
}

#[test]
fn keep_http_error_is_http() {
    let server = LocalServer::start(|_| (503, Vec::new()));
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    let r = update_cached(&server, &store, ZipCache::Keep);
    assert!(
        matches!(&r, Err(ElevationError::Http(e)) if e == "HTTP 503"),
        "{r:?}"
    );
    assert!(!cache_file(&store).exists());
}

#[test]
fn cancelled_keep_does_not_redownload_a_corrupt_zip() {
    let server = LocalServer::start(|_| (200, b"still not a zip".to_vec()));
    let dir = tempfile::tempdir().unwrap();
    let store = ElevationStore::open(dir.path()).unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(true);
    let n = update_square_cached(
        &client(),
        &server.url,
        ElevationModel::Globe,
        "JO50",
        &store,
        ZipCache::Keep,
        Some(&cancel),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(n, 0);
    assert!(!cache_file(&store).exists());
    assert_eq!(server.heads().len(), 1);
}
