//! The callsign import of the old AirScout TXT format (`StationDatabase.LocationFromTXT`).

use as_geo::maidenhead::{self, PositionInRectangle};
use as_stations::{parse_locations_txt, read_locations_txt, GeoSource, TxtImportError};
use chrono::{TimeZone, Utc};
use std::io::Write;

#[test]
fn parses_old_format() {
    let r = parse_locations_txt("TE1ST;50.02;10.04;JO50AA;;;01/02/2020 10:00:00");
    assert_eq!(r.skipped, 0);
    assert_eq!(r.locations.len(), 1);
    let l = &r.locations[0];
    assert_eq!(l.call, "TE1ST");
    assert_eq!(l.loc, "JO50AA");
    assert_eq!((l.lat, l.lon), (50.02, 10.04));
    assert_eq!(l.source, GeoSource::FromUser);
    assert_eq!(l.hits, 0);
    assert_eq!(
        l.last_updated,
        Utc.with_ymd_and_hms(2020, 1, 2, 10, 0, 0).unwrap()
    );
}

#[test]
fn other_date_formats_are_read_as_utc() {
    let r = parse_locations_txt(
        "TE1ST;50.02;10.04;JO50AA;;;2020-01-02 10:00:00\n\
         TE2ST;60.02;12.04;JP60AA;;;2020-01-02T11:00:00+01:00\n\
         TE1ST/P;50.02;10.04;JO50AA;;;1/2/2020 10:00:00",
    );
    assert_eq!(r.skipped, 0);
    let want = Utc.with_ymd_and_hms(2020, 1, 2, 10, 0, 0).unwrap();
    assert_eq!(
        r.locations
            .iter()
            .map(|l| l.last_updated)
            .collect::<Vec<_>>(),
        vec![want, want, want]
    );
}

#[test]
fn loc_precision_sets_source() {
    // The centre of JO50AA is not more precise than its six characters, the centre of JO50
    // not more precise than four.
    let (lat, lon) =
        maidenhead::lat_lon_from_loc("JO50AA", PositionInRectangle::MiddleMiddle).unwrap();
    let text = format!(
        "TE1ST;{lat};{lon};JO50AA;;;01/02/2020 10:00:00\n\
         TE2ST;50.5;11;JO50;;;01/02/2020 10:00:00\n\
         TE1ST;50.6;11;JO50;;;01/02/2020 10:00:00"
    );
    let r = parse_locations_txt(&text);
    assert_eq!(r.skipped, 0);
    let sources: Vec<_> = r.locations.iter().map(|l| l.source).collect();
    assert_eq!(
        sources,
        vec![GeoSource::FromLoc, GeoSource::FromLoc, GeoSource::FromUser]
    );
}

#[test]
fn bad_lines_are_skipped_not_fatal() {
    let r = parse_locations_txt(
        "TE1ST;50.02;10.04;JO50AA;;;01/02/2020 10:00:00\n\
         TE2ST;fifty;10.04;JO50AA;;;01/02/2020 10:00:00\n\
         TE2ST;60.02;12.04;JP60AA;;;01/02/2020 10:00:00",
    );
    assert_eq!(r.skipped, 1);
    assert_eq!(
        r.locations
            .iter()
            .map(|l| l.call.as_str())
            .collect::<Vec<_>>(),
        vec!["TE1ST", "TE2ST"]
    );
}

#[test]
fn malformed_and_invalid_positions_are_counted() {
    let r = parse_locations_txt(
        "TE1ST;50.02;10.04\n\
         TE1ST;50.02;10.04;JO50AA;;;not a date\n\
         TE1ST;95.0;10.04;JO50AA;;;01/02/2020 10:00:00\n\
         TE1ST;50.02;190.0;JO50AA;;;01/02/2020 10:00:00\n\
         TE1ST;NaN;10.04;JO50AA;;;01/02/2020 10:00:00",
    );
    assert_eq!(r.skipped, 5);
    assert!(r.locations.is_empty());
}

#[test]
fn comments_and_crlf() {
    let r = parse_locations_txt(
        "// AirScout callsign database\r\n\
         \r\n\
         TE1ST;50.02;10.04;JO50AA;;;01/02/2020 10:00:00\r\n\
         //TE2ST;60.02;12.04;JP60AA;;;01/02/2020 10:00:00\r\n\
         TE2ST;60.02;12.04;JP60AA;;;01/02/2020 10:00:00\r\n",
    );
    assert_eq!(r.skipped, 0);
    let got: Vec<_> = r
        .locations
        .iter()
        .map(|l| (l.call.as_str(), l.loc.as_str()))
        .collect();
    assert_eq!(got, vec![("TE1ST", "JO50AA"), ("TE2ST", "JP60AA")]);
}

#[test]
fn invalid_call_or_locator_is_skipped() {
    let r = parse_locations_txt(
        "T;50.02;10.04;JO50AA;;;01/02/2020 10:00:00\n\
         TE1\u{FFFD}ST;50.02;10.04;JO50AA;;;01/02/2020 10:00:00\n\
         TE1ST;50.02;10.04;JO5;;;01/02/2020 10:00:00\n\
         TE1ST;50.02;10.04;ZZ50AA;;;01/02/2020 10:00:00\n\
         TE1ST;50.02;10.04;;;;01/02/2020 10:00:00\n\
         TE2ST;60.02;12.04;JP60AA;;;01/02/2020 10:00:00",
    );
    assert_eq!(r.skipped, 5);
    assert_eq!(r.locations.len(), 1);
    assert_eq!(r.locations[0].call, "TE2ST");
}

fn temp_file(bytes: &[u8]) -> tempfile::NamedTempFile {
    let mut f = tempfile::NamedTempFile::new().unwrap();
    f.write_all(bytes).unwrap();
    f.flush().unwrap();
    f
}

#[test]
fn non_utf8_line_is_skipped() {
    let mut bytes = b"TE1ST;50.02;10.04;JO50AA;;;01/02/2020 10:00:00\n".to_vec();
    // A Latin-1 byte inside the call: the lossy decoder makes it U+FFFD.
    bytes.extend_from_slice(b"TE1\xE4ST;50.02;10.04;JO50AA;;;01/02/2020 10:00:00\n");
    bytes.extend_from_slice(b"TE2ST;60.02;12.04;JP60AA;;;01/02/2020 10:00:00\n");
    let f = temp_file(&bytes);
    let r = read_locations_txt(f.path(), 16 * 1024 * 1024).unwrap();
    assert_eq!(r.skipped, 1);
    assert_eq!(
        r.locations
            .iter()
            .map(|l| l.call.as_str())
            .collect::<Vec<_>>(),
        vec!["TE1ST", "TE2ST"]
    );
}

#[test]
fn oversized_file_is_rejected() {
    const MIB: u64 = 1024 * 1024;
    let line = b"TE1ST;50.02;10.04;JO50AA;;;01/02/2020 10:00:00\n";
    let mut bytes = Vec::with_capacity((17 * MIB) as usize + line.len());
    while (bytes.len() as u64) < 17 * MIB {
        bytes.extend_from_slice(line);
    }
    let f = temp_file(&bytes);
    let err = read_locations_txt(f.path(), 16 * MIB).unwrap_err();
    assert!(matches!(err, TxtImportError::TooLarge { .. }), "{err:?}");
    // Exactly at the limit is read.
    let f = temp_file(&bytes[..(16 * MIB) as usize]);
    assert!(read_locations_txt(f.path(), 16 * MIB).is_ok());
}

#[test]
fn errors_never_name_the_path() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("TE1ST-secret-dir").join("calls.txt");
    let err = read_locations_txt(&missing, 1024).unwrap_err();
    let text = err.to_string();
    assert!(!text.contains("TE1ST-secret-dir"), "{text}");
    assert!(!text.contains(&*dir.path().to_string_lossy()), "{text}");
    let f = temp_file(&[b'x'; 2048]);
    let text = read_locations_txt(f.path(), 1024).unwrap_err().to_string();
    assert!(!text.contains(&*f.path().to_string_lossy()), "{text}");
}

#[test]
fn leading_bom_is_stripped() {
    // C#'s `StreamReader` drops a UTF-8 byte order mark; the first entry must survive it.
    let r = parse_locations_txt(
        "\u{FEFF}TE1ST;50.02;10.04;JO50AA;;;01/02/2020 10:00:00\n\
         TE2ST;60.02;12.04;JP60AA;;;01/02/2020 10:00:00",
    );
    assert_eq!(r.skipped, 0);
    let calls: Vec<&str> = r.locations.iter().map(|l| l.call.as_str()).collect();
    assert_eq!(calls, ["TE1ST", "TE2ST"]);
}

#[test]
fn bom_file_keeps_its_first_entry() {
    let f = temp_file(b"\xEF\xBB\xBFTE1ST;50.02;10.04;JO50AA;;;01/02/2020 10:00:00\n");
    let r = read_locations_txt(f.path(), 1024).unwrap();
    assert_eq!(r.skipped, 0);
    assert_eq!(r.locations.len(), 1);
    assert_eq!(r.locations[0].call, "TE1ST");
}
