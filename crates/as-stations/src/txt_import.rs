//! The callsign import of the old AirScout TXT format, ported from
//! `StationDatabase.LocationFromTXT` (`ScoutBase.Stations/StationDatabase.cs:766-811`).
//!
//! Unlike the C#, which stops at the first bad line and keeps what it parsed so far, a bad line
//! is counted and skipped (Decision 7). A line also counts as bad when its call or locator does
//! not pass `Callsign.Check` / `MaidenheadLocator.Check`.

use crate::location::{GeoSource, Location};
use chrono::{DateTime, NaiveDateTime, Utc};
use std::io::Read;
use std::path::Path;

/// The locations of a TXT file and the number of lines that were skipped.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TxtImport {
    pub locations: Vec<Location>,
    pub skipped: usize,
}

/// Why a TXT file could not be read. The `Display` text never contains the path.
#[derive(thiserror::Error, Debug)]
pub enum TxtImportError {
    #[error("the file is larger than {limit} bytes")]
    TooLarge { limit: u64 },
    #[error("cannot read the file: {0}")]
    Io(std::io::ErrorKind),
}

/// `LocationFromTXT`: one `call;lat;lon;loc;_;_;last_updated` entry per line. Empty lines and
/// lines starting with `//` are ignored; a trailing `\r` is dropped.
pub fn parse_locations_txt(text: &str) -> TxtImport {
    let mut out = TxtImport::default();
    // C#'s `StreamReader` drops a leading UTF-8 byte order mark.
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        match parse_line(line) {
            Some(l) => out.locations.push(l),
            None => out.skipped += 1,
        }
    }
    out
}

/// Read and parse a TXT file of at most `max_bytes`. Invalid UTF-8 is replaced (the C#
/// `StreamReader` default), so such a line fails the call or locator check and is skipped.
pub fn read_locations_txt(path: &Path, max_bytes: u64) -> Result<TxtImport, TxtImportError> {
    let file = std::fs::File::open(path).map_err(|e| TxtImportError::Io(e.kind()))?;
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| TxtImportError::Io(e.kind()))?;
    if bytes.len() as u64 > max_bytes {
        return Err(TxtImportError::TooLarge { limit: max_bytes });
    }
    Ok(parse_locations_txt(&String::from_utf8_lossy(&bytes)))
}

fn parse_line(line: &str) -> Option<Location> {
    let a: Vec<&str> = line.split(';').collect();
    if a.len() < 7 {
        return None;
    }
    let call = a[0];
    let lat = number(a[1])?;
    let lon = number(a[2])?;
    let loc = a[3];
    let last_updated = date(a[6])?;
    if !crate::callsign::check(call)
        || !as_geo::maidenhead::check(loc)
        || !as_geo::maidenhead::check_lat_lon(lat, lon)
    {
        return None;
    }
    let precise = as_geo::maidenhead::is_precise(lat, lon, (loc.len() / 2) as i32).ok()?;
    let source = if precise {
        GeoSource::FromUser
    } else {
        GeoSource::FromLoc
    };
    Some(Location::new(call, loc, lat, lon, source, 0, last_updated))
}

/// `Convert.ToDouble(s, CultureInfo.InvariantCulture)`: surrounding white space is allowed.
fn number(s: &str) -> Option<f64> {
    s.trim().parse().ok()
}

/// `DateTime.Parse(s, InvariantCulture, AssumeUniversal)` for the formats the old files use:
/// the invariant `MM/dd/yyyy HH:mm:ss`, ISO `yyyy-MM-dd HH:mm:ss` and RFC 3339 (with offset).
fn date(s: &str) -> Option<DateTime<Utc>> {
    let s = s.trim();
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Some(t.with_timezone(&Utc));
    }
    ["%m/%d/%Y %H:%M:%S", "%Y-%m-%d %H:%M:%S"]
        .iter()
        .find_map(|f| NaiveDateTime::parse_from_str(s, f).ok())
        .map(|t| t.and_utc())
}
