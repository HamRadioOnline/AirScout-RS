//! Two visibility contours around My and per-station terrain checks towards the SCP.
use super::*;
use as_geo::propagation::distance_from_epsilon;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};

#[derive(Default)]
struct Progress {
    cancel: AtomicBool,
    done: AtomicUsize,
    total: AtomicUsize,
}
impl Progress {
    fn check(&self) -> Answer<()> {
        if self.cancel.load(Ordering::Relaxed) {
            Err("Cancelled".into())
        } else {
            Ok(())
        }
    }
}
struct Marker {
    call: String,
    pt: Point,
    required: Option<f64>,
}
#[derive(Default)]
struct Coverage {
    rays: Vec<Option<(f64, f64)>>,
    markers: Vec<Marker>,
    station_error: Option<String>,
}
#[derive(Clone, Copy, PartialEq)]
pub struct Request {
    pub g: Geometry,
    pub horizons: bool,
    pub nearby: bool,
    pub range: u32,
}
fn compute(dir: &std::path::Path, request: Request, progress: &Progress) -> Answer<Coverage> {
    let mut result = Coverage::default();
    let mut g = request.g;

    if g.model == ElevationModel::None || !dir.join(g.model.db_file_name()).is_file() {
        return Err("Download terrain in AirScout first.".into());
    }
    let store = ElevationStore::open(dir).map_err(|e| e.to_string())?;
    if request.horizons {
        let station = g.stations[0];
        let (lat, lon) = station.pt;
        progress.total.store(360, Ordering::Relaxed);
        for az in 0..360 {
            progress.check()?;
            let end = latlon::destination_point(lat, lon, f64::from(az), 500.);
            g.scp = (end.lat, end.lon);
            let ray = leg(&store, g, station)
                .ok()
                .and_then(|l| l.eps.map(|eps| (l.height, eps)));
            result.rays.push(ray);
            progress.done.fetch_add(1, Ordering::Relaxed);
        }
    }
    if request.nearby {
        g.scp = request.g.scp;
        let (lat, lon) = g.scp;
        let path = dir.join("stations.db3");
        if !path.is_file() {
            result.station_error = Some("No local station database".into());
            return Ok(result);
        }
        let db = as_stations::StationDb::open(&path).map_err(|e| e.to_string())?;
        let radius = f64::from(request.range);
        let dy = (radius / EARTH_RADIUS_KM).to_degrees();
        let dx = if lat.abs() + dy >= 90. {
            180.
        } else {
            (dy.to_radians().sin() / lat.to_radians().cos())
                .asin()
                .to_degrees()
        };
        let (west, east) = if lon - dx < -180. || lon + dx > 180. {
            (-180., 180.)
        } else {
            (lon - dx, lon + dx)
        };
        let rect = latlon::GRect::new(lat - dy, west, lat + dy, east);
        let mut rows = db.location_get_all(Some(rect)).map_err(|e| e.to_string())?;
        rows.retain(|l| latlon::distance(lat, lon, l.lat, l.lon) <= radius);
        progress.total.fetch_add(rows.len(), Ordering::Relaxed);
        for row in rows {
            progress.check()?;
            let pt = (row.lat, row.lon);
            let antenna = db
                .qrv_find(&row.call, &row.loc, g.band)
                .map_err(|e| e.to_string())?
                .map(|q| q.antenna_height)
                .filter(|v| v.is_finite() && *v > 0.)
                .unwrap_or_else(|| as_stations::default_antenna_height(g.band));
            let required = leg(&store, g, Station { pt, antenna })
                .ok()
                .map(|l| l.required);
            result.markers.push(Marker {
                pt,
                call: row.call,
                required,
            });
            progress.done.fetch_add(1, Ordering::Relaxed);
        }
    }
    Ok(result)
}
pub struct Area {
    pub horizons: bool,
    pub nearby: bool,
    pub range: u32,
    request: Option<Request>,
    progress: Arc<Progress>,
    job: Job<Coverage>,
    data: Option<Coverage>,
    error: String,
}
impl Default for Area {
    fn default() -> Self {
        Self {
            horizons: false,
            nearby: false,
            range: 100,
            request: None,
            progress: Arc::default(),
            job: Job::default(),
            data: None,
            error: String::new(),
        }
    }
}
impl Drop for Area {
    fn drop(&mut self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
    }
}
impl Area {
    pub fn controls(&mut self, ui: &mut Ui, mut g: Geometry, valid: bool, has_point: bool) {
        ui.checkbox(&mut self.horizons, "My horizons · 360°");
        ui.checkbox(&mut self.nearby, "Stations around SCP");
        if self.nearby {
            ui.add(egui::Slider::new(&mut self.range, 10..=500).text("km radius"));
            if !has_point {
                ui.label("Select a scatter point first.");
            }
        }
        let nearby = self.nearby && has_point;
        if !nearby {
            g.scp = g.stations[0].pt;
        }
        let key = (valid && (self.horizons || nearby)).then_some(Request {
            g,
            horizons: self.horizons,
            nearby,
            range: self.range,
        });
        if key != self.request {
            self.progress.cancel.store(true, Ordering::Relaxed);
            self.data = None;
            self.error.clear();
            self.request = None;
        }
        if let Some(result) = self.job.poll() {
            if self.request.is_some() {
                match result {
                    Ok(data) => self.data = Some(data),
                    Err(e) => self.error = e,
                }
            }
        }
        if self.job.busy() {
            let done = self.progress.done.load(Ordering::Relaxed);
            let total = self.progress.total.load(Ordering::Relaxed);
            ui.label(format!("Terrain checks {done}/{total}"));
            if ui.button("Cancel").clicked() {
                self.progress.cancel.store(true, Ordering::Relaxed);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        } else if let Some(req) = key {
            if self.request.is_none() || ui.button("Recalculate area").clicked() {
                self.request = Some(req);
                self.error.clear();
                self.data = None;
                self.progress = Arc::default();
                let progress = self.progress.clone();
                self.job
                    .start(ui.ctx(), move || compute(&data_dir(), req, &progress));
            }
        }
        if !self.error.is_empty() {
            ui.label(&self.error);
        }
        if let Some(data) = &self.data {
            if self.horizons {
                ui.label(format!(
                    "{}/360 directions · red min / yellow max",
                    data.rays.iter().flatten().count()
                ));
            }
            if let Some(msg) = &data.station_error {
                ui.label(msg);
            }
            if nearby {
                ui.label(format!(
                    "{} stations · grey = unknown or blocked",
                    data.markers.len()
                ));
            }
        }
    }
    pub fn draw(&self, ui: &Ui, p: &walkers::Projector<'_>, cloud: f64, min: f64, max: f64) {
        let (Some(data), Some(req)) = (&self.data, self.request) else {
            return;
        };
        let (lat, lon) = req.g.stations[0].pt;
        for (height, color) in [(min, Color32::RED), (max, Color32::YELLOW)] {
            let points = data
                .rays
                .iter()
                .enumerate()
                .map(|(az, ray)| {
                    let (h, eps) = (*ray)?;
                    let distance = distance_from_epsilon(h, height, eps, req.g.k * EARTH_RADIUS_KM);
                    if !distance.is_finite() || distance <= 0. {
                        return None;
                    }
                    let v = latlon::destination_point(lat, lon, az as f64, distance);
                    Some(screen(p, (v.lat, v.lon)))
                })
                .collect::<Vec<_>>();
            for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
                if let (Some(a), Some(b)) = (a, b) {
                    ui.painter().line_segment([*a, *b], (2., color));
                }
            }
        }
        let pointer = ui.input(|i| i.pointer.hover_pos());
        for m in &data.markers {
            let pos = screen(p, m.pt);
            if !p.map_rect().contains(pos) {
                continue;
            }
            let color = m
                .required
                .map_or(Color32::GRAY, |r| potential(r, cloud, min, max).1);
            ui.painter().circle(pos, 3., color, (1., Color32::BLACK));
            if pointer.is_some_and(|v| v.distance(pos) < 6.) {
                let text = m
                    .required
                    .map(|r| format!("{r:.0} m ASL"))
                    .unwrap_or_else(|| "no profile".into());
                mark(ui, p, m.pt, &format!("{} · {text}", m.call), color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    fn request() -> Request {
        let station = Station {
            pt: (50.005, 10.005),
            antenna: 10.,
        };
        Request {
            g: Geometry {
                stations: [station; 2],
                scp: (50.035, 10.005),
                band: Band::B10G,
                model: ElevationModel::Globe,
                k: 1.33,
                clearance: 0.6,
            },
            horizons: true,
            nearby: true,
            range: 10,
        }
    }
    #[test]
    fn complete_north_profile_keeps_a_ray_without_connecting_missing_neighbors() {
        let tmp = tempfile::tempdir().unwrap();
        let mut req = request();
        req.nearby = false;
        let store = ElevationStore::open(tmp.path()).unwrap();
        let mut tiles = Vec::new();
        let (lat, lon) = req.g.stations[0].pt;
        for i in 0..=110 {
            let y = lat + f64::from(i) / 24.;
            tiles.push(
                as_elevation::ElevationTile::new(
                    &locator((y, lon)),
                    100,
                    y,
                    lon,
                    100,
                    y,
                    lon,
                    5,
                    10,
                    vec![100; 50],
                    Utc::now(),
                )
                .unwrap(),
            );
        }
        store.insert_tiles_atomic(req.g.model, &tiles).unwrap();
        let data = compute(tmp.path(), req, &Progress::default()).unwrap();
        let (height, eps) = data.rays[0].unwrap();
        assert_eq!(height, 110.);
        assert!(eps.is_finite());
        assert!(data.rays[90].is_none());
        let range = |h| distance_from_epsilon(height, h, eps, req.g.k * EARTH_RADIUS_KM);
        assert!(range(20000.) > range(8000.));
    }
    #[test]
    fn coverage_filters_stations_and_keeps_unknown_rays_as_gaps() {
        let tmp = tempfile::tempdir().unwrap();
        let req = request();
        let store = ElevationStore::open(tmp.path()).unwrap();
        let pt = req.g.stations[0].pt;
        let tile = as_elevation::ElevationTile::new(
            &locator(pt),
            100,
            50.,
            10.,
            100,
            50.,
            10.,
            5,
            10,
            vec![100; 50],
            Utc::now(),
        )
        .unwrap();
        store.insert_tiles_atomic(req.g.model, &[tile]).unwrap();
        let db = as_stations::StationDb::open(&tmp.path().join("stations.db3")).unwrap();
        for (call, pos) in [
            ("DL1AAA", pt),
            ("DL2BBB", (51., 10.)),
            ("DL3CCC", (50.09, 10.01)),
        ] {
            db.location_insert_or_update_if_newer(&as_stations::Location::new(
                call,
                &locator(pos),
                pos.0,
                pos.1,
                as_stations::GeoSource::FromUser,
                1,
                Utc::now(),
            ))
            .unwrap();
        }
        let progress = Progress::default();
        let data = compute(tmp.path(), req, &progress).unwrap();
        assert_eq!(data.rays.len(), 360);
        assert!(data.rays.iter().all(Option::is_none));
        assert_eq!(data.markers.len(), 2);
        assert_eq!(data.markers[0].call, "DL1AAA");
        assert!(data.markers[0].required.is_some());
        assert_eq!(data.markers[1].required, None);
        assert_eq!(progress.done.load(Ordering::Relaxed), 362);
        progress.cancel.store(true, Ordering::Relaxed);
        assert!(matches!(compute(tmp.path(),req,&progress),Err(e) if e=="Cancelled"));
    }
}
