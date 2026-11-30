//! The station identities and staged station-database edits of the Options dialog, shared by
//! the dialog, the app and the services (which must not depend on the UI).

use as_geo::band::Band;
use as_geo::latlon::GPoint;
use as_geo::maidenhead;
use as_settings::{ElevationEnabled, Settings};
use as_stations::{callsign, Qrv};
use chrono::{DateTime, Utc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    My,
    Dx,
}

impl Who {
    pub const BOTH: [Who; 2] = [Who::My, Who::Dx];

    pub(crate) fn call(self, s: &Settings) -> &str {
        match self {
            Who::My => &s.my_call,
            Who::Dx => &s.dx_call,
        }
    }

    pub(crate) fn position(self, s: &Settings) -> GPoint {
        match self {
            Who::My => GPoint::new(s.my_lat, s.my_lon),
            Who::Dx => GPoint::new(s.dx_lat, s.dx_lon),
        }
    }

    pub(crate) fn set_position(self, s: &mut Settings, p: GPoint) {
        match self {
            Who::My => (s.my_lat, s.my_lon) = (p.lat, p.lon),
            Who::Dx => (s.dx_lat, s.dx_lon) = (p.lat, p.lon),
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Who::My => "My",
            Who::Dx => "DX",
        }
    }
}

/// `(call, 6-character locator)` a QRV row belongs to.
pub type StationKey = (String, String);

/// Changes staged for outer Options OK.
#[derive(Clone, Debug, PartialEq)]
pub enum QrvEdit {
    Upsert(Qrv),
    Delete {
        key: StationKey,
        band: Band,
        expected_updated_at: DateTime<Utc>,
    },
}

/// The key of a station in the station database, if call and position are valid.
pub fn station_key(call: &str, lat: f64, lon: f64) -> Option<StationKey> {
    let call = call.trim();
    if !callsign::check(call) {
        return None;
    }
    let loc = maidenhead::loc_from_lat_lon(lat, lon, false, 3, false)
        .ok()
        .flatten()?;
    Some((call.to_uppercase(), loc))
}

/// The inputs to an elevation and local-obstruction read.
pub(crate) type DetailsKey = (GPoint, ElevationEnabled);

/// The key of the elevation and obstruction read of `who`, if its position is valid.
pub(crate) fn details_key(s: &Settings, who: Who) -> Option<DetailsKey> {
    let p = who.position(s);
    maidenhead::check_lat_lon(p.lat, p.lon).then_some((p, s.elevation_enabled))
}
