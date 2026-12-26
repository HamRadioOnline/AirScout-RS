//! Remote display for an AirScout web server.
use crate::{
    charts::{self, ProfileSeries},
    companion::*,
    overlays::{path_overlay, PathOverlay},
    pipeline::ChartPlane,
    style::{plane_color, plane_icon_px},
    ui::{
        map::{
            bbox_of, draw_tooltip, fit_view, paint_path_markers, paint_route, plane_icon_image,
            plane_icon_mesh,
        },
        palette,
    },
};
use as_aircraft::PlaneCategory;
use as_geo::{
    band::Band,
    latlon::{self, GPoint},
    maidenhead,
};
use as_propagation::{PathParams, PropagationPath};
use eframe::egui::{self, Color32, Ui};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Path {
    calls: [String; 2],
    locs: [String; 2],
    band: Band,
}
fn number(v: &Value, key: &str) -> Answer<f64> {
    v[key]
        .as_f64()
        .ok_or_else(|| format!("Missing or invalid {key}"))
}
fn position(v: &Value, prefix: &str) -> Answer<Point> {
    let pt = (
        number(v, &format!("{prefix}Lat"))?,
        number(v, &format!("{prefix}Lon"))?,
    );
    if !maidenhead::check_lat_lon(pt.0, pt.1) {
        return Err("Invalid coordinates".into());
    }
    Ok(pt)
}
fn settings(v: &Value) -> Answer<Path> {
    let call = |k: &str| {
        v[k].as_str()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .ok_or_else(|| format!("Missing {k}"))
    };
    let band = v["Band"]
        .as_i64()
        .and_then(|b| i32::try_from(b).ok())
        .and_then(Band::from_i32)
        .filter(|b| Band::all_except_none_and_all().contains(b))
        .ok_or("Invalid band")?;
    Ok(Path {
        calls: [call("MyCall")?, call("DXCall")?],
        locs: [locator(position(v, "My")?), locator(position(v, "DX")?)],
        band,
    })
}
struct Plane {
    pt: Point,
    intersection: Option<Point>,
    int_qrb: f64,
    above: bool,
    call: String,
    alt: f64,
    potential: i32,
    hex: String,
    category: PlaneCategory,
    track: f64,
    info: String,
}
fn plane(v: &Value) -> Answer<Plane> {
    let text = |key: &str| v[key].as_str().unwrap_or_default();
    let call = ["Call", "Reg", "Hex"]
        .into_iter()
        .map(text)
        .find(|s| !s.is_empty() && *s != "[unknown]")
        .unwrap_or("?")
        .to_owned();
    let alt = v["Alt_m"]
        .as_f64()
        .or_else(|| v["Alt"].as_f64().map(|x| x * 0.3048))
        .ok_or("Missing altitude")?;
    let track = v["Track"].as_f64().unwrap_or_default();
    let integer = |key: &str| {
        v[key]
            .as_i64()
            .and_then(|x| i32::try_from(x).ok())
            .unwrap_or_default()
    };
    let info = format!(
        "{} {} · {:.0} m · {:.0} km/h · {:.0}°",
        text("Reg"),
        text("Type"),
        alt,
        v["Speed_kmh"].as_f64().unwrap_or_default(),
        track
    );
    Ok(Plane {
        pt: position(v, "")?,
        int_qrb: v["IntQRB"].as_f64().unwrap_or(f64::INFINITY),
        above: v["AltDiff"].as_f64().is_some_and(|d| d > 0.),
        intersection: position(&v["IntPoint"], "").ok(),
        call,
        alt,
        potential: integer("Potential"),
        track,
        hex: text("Hex").to_owned(),
        category: PlaneCategory::from_i32(integer("Category")).unwrap_or_default(),
        info,
    })
}
impl Path {
    fn normalized(&self) -> Answer<Self> {
        let mut path = self.clone();
        for (i, label) in ["MY", "DX"].into_iter().enumerate() {
            let call = self.calls[i].trim().to_ascii_uppercase();
            let loc = self.locs[i].trim().to_ascii_uppercase();
            if !as_stations::callsign::check(&call) {
                return Err(format!("Invalid {label} callsign"));
            }
            if !loc.is_empty() && !maidenhead::check(&loc) {
                return Err(format!("Invalid {label} locator"));
            }
            path.calls[i] = call;
            path.locs[i] = loc;
        }
        if !Band::all_except_none_and_all().contains(&path.band) {
            return Err("Invalid band".into());
        }
        Ok(path)
    }
    fn title(&self) -> String {
        format!(
            "{} → {}   ·   {}",
            self.calls[0],
            self.calls[1],
            self.band.name()
        )
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    paths: Vec<Path>,
}
impl Saved {
    fn file() -> std::path::PathBuf {
        as_settings::Settings::default_path().with_file_name("viewclient-paths.toml")
    }
    fn load() -> Answer<Self> {
        match std::fs::read_to_string(Self::file()) {
            Ok(text) => toml::from_str(&text).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }
    fn replace(&mut self, paths: Vec<Path>) -> Answer<()> {
        let new = Self { paths };
        let text = toml::to_string(&new).map_err(|e| e.to_string())?;
        as_settings::write_private_atomic(&Self::file(), &text).map_err(|e| e.to_string())?;
        *self = new;
        Ok(())
    }
}

struct Profile {
    points: [Point; 2],
    overlay: PathOverlay,
    series: ProfileSeries,
    max_alt: f64,
}

fn profile(e: &Value, p: &Value, max_alt: f64) -> Answer<Profile> {
    let a = (number(p, "Lat1")?, number(p, "Lon1")?);
    let b = (number(p, "Lat2")?, number(p, "Lon2")?);
    let params = PathParams {
        lat1: a.0,
        lon1: a.1,
        lat2: b.0,
        lon2: b.1,
        h1: number(p, "h1")?,
        h2: number(p, "h2")?,
        radius_km: number(p, "Radius")?,
        qrg_ghz: number(p, "QRG")?,
        f1_clearance: number(p, "F1_Clearance")?,
        step_width_m: number(p, "StepWidth")?,
        local_obstruction: p["LocalObstruction"].as_f64().unwrap_or(f64::MIN),
    };
    let step = number(e, "StepWidth")? / 1000.;
    let samples = e["Path"].as_array().ok_or("Missing elevation samples")?;
    if !maidenhead::check_lat_lon(a.0, a.1)
        || !maidenhead::check_lat_lon(b.0, b.1)
        || samples.is_empty()
        || step <= 0.
        || params.radius_km <= 0.
        || params.step_width_m <= 0.
        || params.qrg_ghz <= 0.
    {
        return Err("Invalid path geometry".into());
    }
    let valid = e["Valid"] == true && p["Valid"] == true;
    let path = PropagationPath::new(
        params,
        number(p, "Eps1_Min")?,
        number(p, "Eps2_Min")?,
        valid,
    );
    let d = path.distance();
    if d <= 0. || !d.is_finite() {
        return Err("Stations must be at different locations".into());
    }
    // Match PropagationPath::info_points: integral kilometres plus the exact endpoint.
    let terrain = (0..d as usize + 2)
        .map(|i| {
            let index = ((i as f64).min(d) / step).round() as usize;
            samples[index.min(samples.len() - 1)]
                .as_f64()
                .ok_or("Invalid elevation")
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Profile {
        points: [a, b],
        overlay: path_overlay(&path, max_alt),
        series: charts::profile(&path, &terrain, max_alt),
        max_alt,
    })
}

struct Snapshot {
    path: Path,
    points: [Point; 2],
    planes: Vec<Plane>,
    profile: Answer<Arc<Profile>>,
    small_markers: bool,
    low: Vec<ChartPlane>,
    high: Vec<ChartPlane>,
}
type Cache = (Path, Arc<Profile>);
fn fetch(base: &str, custom: Option<Path>, cache: Option<Cache>) -> Answer<Snapshot> {
    let c = client()?;
    let base = base.trim().trim_end_matches('/');
    let url = url::Url::parse(base).map_err(|e| e.to_string())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Enter a server URL without credentials, query or fragment".into());
    }
    let cfg = json(c.get(format!("{base}/settings.json")))?;
    let path = match custom {
        Some(p) => p.normalized()?,
        None => settings(&cfg)?,
    };
    let max_alt = cfg["Planes_MaxAlt"]
        .as_f64()
        .unwrap_or_else(|| f64::from(as_settings::Settings::default().planes_max_alt_m));
    let max_distance = cfg["Path_Band_Settings"]
        .as_array()
        .and_then(|rows| rows.iter().find(|r| r["BAND"] == path.band.name()))
        .and_then(|r| r["MAXDISTANCE"].as_f64())
        .unwrap_or(f64::INFINITY);
    let query = [
        ("mycall", path.calls[0].as_str()),
        ("myloc", path.locs[0].as_str()),
        ("dxcall", path.calls[1].as_str()),
        ("dxloc", path.locs[1].as_str()),
        ("band", path.band.name()),
    ];
    let request = |name: &str| json(c.get(format!("{base}/{name}.json")).query(&query));
    let rows = request("nearestplanes")?;
    let mut planes = rows
        .as_array()
        .ok_or("Expected a plane list")?
        .iter()
        .map(plane)
        .collect::<Answer<Vec<_>>>()?;
    planes.sort_by_key(|p| std::cmp::Reverse(p.potential));
    let profile = match cache {
        Some((old, data)) if old == path && data.max_alt == max_alt && data.overlay.valid => {
            Ok(data)
        }
        _ => (|| {
            profile(
                &request("elevationpath")?,
                &request("propagationpath")?,
                max_alt,
            )
            .map(Arc::new)
        })(),
    };
    let points = if let Ok(data) = &profile {
        data.points
    } else {
        let resolve = |i: usize| -> Answer<Point> {
            if !path.locs[i].is_empty() {
                return coordinates(&path.locs[i]);
            }
            let station = json(
                c.get(format!("{base}/location.json"))
                    .query(&[("call", &path.calls[i])]),
            )?;
            position(&station, "")
        };
        [resolve(0)?, resolve(1)?]
    };
    let (mut low, mut high) = (vec![], vec![]);
    let (lat, lon) = points[0];
    for plane in &planes {
        if let Some(ip) = plane.intersection.filter(|_| plane.int_qrb <= max_distance) {
            let bucket = if plane.above { &mut high } else { &mut low };
            bucket.push(ChartPlane {
                call: plane.call.clone(),
                dist_km: latlon::distance(lat, lon, ip.0, ip.1),
                alt_m: plane.alt,
            });
        }
    }
    Ok(Snapshot {
        path,
        points,
        planes,
        profile,
        small_markers: cfg["Map_SmallMarkers"] == true,
        low,
        high,
    })
}

pub struct View {
    icon: egui::TextureHandle,
    sizes: [u32; 4],
    chart: Chart,
    base: String,
    custom: Option<Path>,
    draft: Option<Path>,
    saved: Answer<Saved>,
    edit_error: String,
    job: Job<Snapshot>,
    data: Option<Snapshot>,
    status: String,
    next: Instant,
    live: bool,
    fit: bool,
    selected: Option<usize>,
}
impl View {
    pub fn new(ctx: &egui::Context) -> Self {
        Self {
            icon: ctx.load_texture(
                "plane-icon",
                plane_icon_image(),
                egui::TextureOptions::LINEAR,
            ),
            sizes: as_settings::GuiSettings::default().planes_icon_size,
            chart: Chart::new(ctx),
            base: "http://localhost:9880".into(),
            custom: None,
            draft: None,
            saved: Saved::load(),
            edit_error: String::new(),
            job: Job::default(),
            data: None,
            status: String::new(),
            next: Instant::now(),
            live: true,
            fit: true,
            selected: None,
        }
    }
    fn refresh(&mut self, ui: &Ui, reset: bool) {
        let base = self.base.clone();
        let custom = self.custom.clone();
        if reset {
            self.data = None;
            self.selected = None;
            self.status.clear();
            self.fit = true;
        }
        let cache = self
            .data
            .as_ref()
            .and_then(|s| Some((s.path.clone(), s.profile.as_ref().ok()?.clone())));
        self.job
            .start(ui.ctx(), move || fetch(&base, custom, cache));
    }
    fn connect(&mut self, ui: &Ui, path: Option<Path>) {
        self.custom = path;
        self.live = true;
        self.refresh(ui, true);
    }
    fn editor(&mut self, ui: &mut Ui) {
        let Some(mut draft) = self.draft.take() else {
            return;
        };
        let mut close = false;
        let mut apply = None;
        let modal = as_glass::popup::show_modal(
            ui.ctx(),
            egui::Modal::new(egui::Id::unique("my-paths")),
            |ui| {
                ui.set_width(390.);
                ui.heading("My paths");
                ui.add_space(6.);
                egui::Grid::new("stations")
                    .spacing([14., 8.])
                    .show(ui, |ui| {
                        ui.label("");
                        let call = ui.strong("Callsign");
                        let locator = ui.strong("Locator");
                        ui.end_row();
                        for (i, label) in ["MY", "DX"].into_iter().enumerate() {
                            let station = ui.strong(label);
                            ui.add(
                                egui::TextEdit::singleline(&mut draft.calls[i])
                                    .desired_width(140.)
                                    .char_limit(32),
                            )
                            .labelled_by(station.id)
                            .labelled_by(call.id);
                            ui.add(
                                egui::TextEdit::singleline(&mut draft.locs[i])
                                    .desired_width(140.)
                                    .hint_text("Auto")
                                    .char_limit(20),
                            )
                            .labelled_by(station.id)
                            .labelled_by(locator.id);
                            ui.end_row();
                        }
                    });
                ui.weak("Leave a locator blank to use the server’s station database.");
                ui.horizontal(|ui| {
                    egui::ComboBox::from_label("Band")
                        .selected_text(draft.band.name())
                        .show_ui(ui, |ui| {
                            for b in Band::all_except_none_and_all() {
                                ui.selectable_value(&mut draft.band, *b, b.name());
                            }
                        });
                    if ui.button("Swap stations").clicked() {
                        draft.calls.swap(0, 1);
                        draft.locs.swap(0, 1);
                    }
                });
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    let use_once = ui.button("Show path").clicked();
                    let save = ui
                        .add_enabled(self.saved.is_ok(), egui::Button::new("Save & show"))
                        .clicked();
                    if save || use_once {
                        let result = draft.normalized().and_then(|path| {
                            if save {
                                let saved = self.saved.as_mut().map_err(|e| e.clone())?;
                                if !saved.paths.contains(&path) {
                                    let mut paths = saved.paths.clone();
                                    paths.push(path.clone());
                                    saved.replace(paths)?;
                                }
                            }
                            Ok(path)
                        });
                        match result {
                            Ok(path) => apply = Some(Some(path)),
                            Err(e) => self.edit_error = e,
                        }
                    }
                    if ui.button("Server path").clicked() {
                        apply = Some(None);
                    }
                    close = ui.button("Cancel").clicked();
                });
                if !self.edit_error.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &self.edit_error);
                }
                match &mut self.saved {
                    Ok(saved) if !saved.paths.is_empty() => {
                        ui.separator();
                        ui.strong("Saved on this device");
                        let mut remove = None;
                        egui::ScrollArea::vertical()
                            .max_height(190.)
                            .show(ui, |ui| {
                                for (i, path) in saved.paths.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        if ui.button(path.title()).clicked() {
                                            apply = Some(Some(path.clone()));
                                        }
                                        if ui.small_button("Edit").clicked() {
                                            draft = path.clone();
                                            self.edit_error.clear();
                                        }
                                        if ui.small_button("Remove").clicked() {
                                            remove = Some(i);
                                        }
                                    });
                                    ui.weak(format!("{} → {}", path.locs[0], path.locs[1]));
                                }
                            });
                        if let Some(i) = remove {
                            let mut paths = saved.paths.clone();
                            paths.remove(i);
                            if let Err(e) = saved.replace(paths) {
                                self.edit_error = e;
                            }
                        }
                    }
                    Err(e) => {
                        ui.label(format!("Cannot load saved paths: {e}"));
                    }
                    _ => {}
                }
            },
        );
        if let Some(path) = apply {
            self.connect(ui, path);
        } else if !close && !modal.should_close() {
            self.draft = Some(draft);
        }
    }
    pub fn title(&self) -> String {
        self.data
            .as_ref()
            .map(|s| s.path.title())
            .or_else(|| self.custom.as_ref().map(Path::title))
            .unwrap_or_else(|| "Server path".into())
    }
    pub fn live(&self) -> bool {
        self.live && self.data.is_some()
    }
    pub fn sidebar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.button("My paths…").clicked() {
                self.edit_error.clear();
                self.draft = Some(
                    self.custom
                        .clone()
                        .or_else(|| self.data.as_ref().map(|s| s.path.clone()))
                        .unwrap_or_else(|| Path {
                            calls: Default::default(),
                            locs: Default::default(),
                            band: Band::B144M,
                        }),
                );
            }
            if self.custom.is_some() && ui.button("Server path").clicked() {
                self.connect(ui, None);
            }
        });
        ui.add_space(3.);
        if let Some(s) = &self.data {
            let [a, b] = s.points;
            ui.strong(s.path.title());
            ui.label(format!(
                "{} → {}   ·   {:.1} km",
                locator(a),
                locator(b),
                latlon::distance(a.0, a.1, b.0, b.1)
            ));
            match &s.profile {
                Err(e) => {
                    ui.label(format!("Profile: {e}"));
                }
                Ok(p) if !p.overlay.valid => {
                    ui.label("Incomplete terrain coverage");
                }
                _ => {}
            }
        }
        ui.separator();
        let server = ui.label("AirScout web server");
        if ui
            .add(egui::TextEdit::singleline(&mut self.base).desired_width(ui.available_width()))
            .labelled_by(server.id)
            .changed()
        {
            self.live = false;
        }
        ui.horizontal(|ui| {
            let connect = if as_glass::popup::active_material(ui.ctx()).is_some() {
                ui.add(as_glass::style::primary_button("Connect"))
            } else {
                ui.button("Connect")
            };
            if connect.clicked() {
                self.connect(ui, self.custom.clone());
            }
            if ui
                .add_enabled(self.live, egui::Button::new("Pause"))
                .clicked()
            {
                self.live = false;
                self.job = Job::default();
            }
            if self.job.busy() {
                ui.spinner();
            } else if !self.live {
                ui.weak("Paused");
            }
        });
        if !self.status.is_empty() {
            if self.data.is_none() && !self.job.busy() {
                let msg = if self.status.contains("error sending request") {
                    "Could not reach server. Enable AirScout's web server and try Connect."
                } else {
                    self.status.as_str()
                };
                ui.colored_label(ui.visuals().error_fg_color, msg);
            } else {
                ui.label(&self.status);
            }
        }
        ui.horizontal(|ui| {
            if ui.button("−").clicked() {
                let _ = self.chart.memory.zoom_out();
            }
            if ui.button("+").clicked() {
                let _ = self.chart.memory.zoom_in();
            }
            if ui.button("Fit path").clicked() {
                self.fit = true;
            }
        });
        ui.hyperlink_to(
            "© OpenStreetMap contributors",
            "https://www.openstreetmap.org/copyright",
        );
        let Some(s) = &self.data else { return };
        ui.separator();
        ui.strong(format!("Nearby aircraft   ·   {}", s.planes.len()));
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(
                ui,
                ui.spacing().interact_size.y,
                s.planes.len(),
                |ui, range| {
                    for i in range {
                        let p = &s.planes[i];
                        let label =
                            format!("{}   ·   {}%   ·   {:.0} m", p.call, p.potential, p.alt);
                        if ui
                            .selectable_label(self.selected == Some(i), label)
                            .on_hover_text(&p.info)
                            .clicked()
                        {
                            self.selected = Some(i);
                            self.chart
                                .memory
                                .center_at(walkers::lon_lat(p.pt.1, p.pt.0));
                        }
                    }
                },
            );
    }
    pub fn poll(&mut self, ui: &mut Ui) {
        self.editor(ui);
        if let Some(r) = self.job.poll() {
            self.next = Instant::now() + Duration::from_secs(5);
            match r {
                Ok(s) => {
                    self.fit |= self
                        .data
                        .as_ref()
                        .is_none_or(|old| old.path != s.path || old.points != s.points);
                    self.selected = self
                        .data
                        .as_ref()
                        .and_then(|old| old.planes.get(self.selected?))
                        .and_then(|p| {
                            s.planes.iter().position(|v| {
                                if p.hex.is_empty() {
                                    v.call == p.call
                                } else {
                                    v.hex == p.hex
                                }
                            })
                        });
                    self.status = chrono::Utc::now()
                        .format("Updated %H:%M:%S UTC")
                        .to_string();
                    self.data = Some(s);
                }
                Err(e) => {
                    self.data = None;
                    self.selected = None;
                    self.status = e;
                }
            }
        }
        if self.live && !self.job.busy() {
            if Instant::now() >= self.next {
                self.refresh(ui, false)
            } else {
                ui.ctx()
                    .request_repaint_after(self.next.saturating_duration_since(Instant::now()));
            }
        }
    }
    pub fn has_data(&self) -> bool {
        self.data.is_some()
    }
    pub fn is_busy(&self) -> bool {
        self.job.busy()
    }
    pub fn has_profile(&self) -> bool {
        self.data.as_ref().is_some_and(|s| s.profile.is_ok())
    }
    pub fn profile_ui(&self, ui: &mut Ui) {
        let Some(s) = &self.data else {
            return;
        };
        if let Ok(p) = &s.profile {
            ui.push_id(s.path.title(), |ui| {
                crate::ui::profile::show_series(
                    ui,
                    &p.series,
                    [&s.path.calls[0], &s.path.calls[1]],
                    p.max_alt,
                    &s.low,
                    &s.high,
                )
            });
        }
    }
    pub fn map_ui(&mut self, ui: &mut Ui) {
        // The floating controls can cover part of the projected map.
        let visible = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        let Some(s) = &self.data else {
            ui.centered_and_justified(|ui| {
                ui.label(if self.job.busy() {
                    "Loading path…"
                } else {
                    "Connect to an AirScout web server to display the path."
                })
            });
            return;
        };
        let [a, b] = s.points;
        if self.fit {
            let points = match &s.profile {
                Ok(profile) => profile.overlay.full.iter().flatten().copied().collect(),
                Err(_) => vec![GPoint::new(a.0, a.1), GPoint::new(b.0, b.1)],
            };
            let (center, zoom) = fit_view(
                bbox_of(&points),
                visible.width() - 100.,
                visible.height() - 32.,
            );
            let _ = self.chart.memory.set_zoom(zoom);
            self.chart
                .memory
                .center_at(walkers::lon_lat(center.lon, center.lat));
            self.fit = false;
        }
        let mut hover = None;
        let click = self.chart.show(ui, midpoint(a, b), None, |ui, p| {
            if let Ok(profile) = &s.profile {
                paint_route(ui.painter(), p, &profile.overlay);
                paint_path_markers(ui.painter(), p, &profile.overlay, s.small_markers, 4.);
            } else {
                route(ui, p, a, b, Color32::RED);
            }
            mark(ui, p, a, &s.path.calls[0], Color32::RED);
            mark(ui, p, b, &s.path.calls[1], Color32::YELLOW);
            let bounds = p.map_rect();
            let pointer = ui
                .input(|i| i.pointer.hover_pos())
                .filter(|pos| visible.contains(*pos));
            let mut best = f32::INFINITY;
            // Draw the highest-potential aircraft last, above lower-priority traffic.
            for (i, v) in s.planes.iter().enumerate().rev() {
                let pos = screen(p, v.pt);
                let size = plane_icon_px(v.category, self.sizes) as f32;
                if !bounds.expand(size).contains(pos) {
                    continue;
                }
                let color = palette::map_plane(plane_color(v.potential)).get(false);
                ui.painter().add(egui::Shape::mesh(plane_icon_mesh(
                    self.icon.id(),
                    pos,
                    size,
                    v.track,
                    color,
                )));
                if let Some(pointer) = pointer {
                    let distance = pos.distance(pointer);
                    if distance <= size / 2. + 2. && distance <= best {
                        best = distance;
                        hover = Some(i);
                    }
                }
            }
            if let Some(v) = self.selected.and_then(|i| s.planes.get(i)) {
                if let Some(x) = v.intersection {
                    ui.painter()
                        .line_segment([screen(p, v.pt), screen(p, x)], (1., Color32::BLACK));
                }
            }
            if let Some(v) = hover.or(self.selected).and_then(|i| s.planes.get(i)) {
                let pos = screen(p, v.pt);
                if visible.contains(pos) {
                    draw_tooltip(
                        ui.painter(),
                        visible,
                        pos,
                        &[format!("{} · {}%", v.call, v.potential), v.info.clone()],
                    );
                }
            }
        });
        if click.is_some() {
            self.selected = hover.filter(|&i| Some(i) != self.selected);
            ui.ctx().request_repaint();
        }
    }
    pub fn classic_ui(&mut self, ui: &mut Ui) {
        self.classic_ui_with_toggle(ui, || {});
    }
    pub fn classic_ui_with_toggle(&mut self, ui: &mut Ui, on_glass: impl FnOnce()) {
        self.poll(ui);
        let mut switch_to_glass = false;
        egui::Panel::left("controls")
            .default_size(264.)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("AirScout ViewClient");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if as_glass::style::glass_button(ui) {
                            switch_to_glass = true;
                        }
                    });
                });
                self.sidebar(ui);
            });
        if self.has_profile() {
            egui::Panel::bottom("profile")
                .default_size(210.)
                .show(ui, |ui| self.profile_ui(ui));
        }
        egui::CentralPanel::default().show(ui, |ui| self.map_ui(ui));
        if switch_to_glass {
            on_glass();
        }
    }
}
impl eframe::App for View {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.classic_ui(ui);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn reads_airscout_wire_format_and_reuses_profile() {
        let mut server = mockito::Server::new_with_opts(Default::default());
        let cfg = as_settings::Settings::default();
        let settings = server
            .mock("GET", "/settings.json")
            .with_body(crate::web_settings_json::settings_json(&cfg))
            .expect(2)
            .create();
        let plane = as_aircraft::PlaneInfo {
            call: "TEST42".into(),
            hex: "ABC123".into(),
            track: 123.,
            category: PlaneCategory::Heavy,
            lat: 51.,
            lon: 5.,
            alt_ft: 10000.,
            potential: 75,
            ..Default::default()
        };
        let nearest = server
            .mock("GET", "/nearestplanes.json")
            .match_query(mockito::Matcher::UrlEncoded(
                "mycall".into(),
                cfg.my_call.clone(),
            ))
            .with_body(as_web::json::to_compact(&[crate::web_paths::plane_json(
                &plane,
            )]))
            .expect(2)
            .create();
        let elevation = server
            .mock("GET", "/elevationpath.json")
            .match_query(mockito::Matcher::Any)
            .with_body(r#"{"Valid":true,"StepWidth":500,"Path":[120,155,100]}"#)
            .expect(1)
            .create();
        let prop = server
            .mock("GET", "/propagationpath.json")
            .match_query(mockito::Matcher::Any)
            .with_body(propagation().to_string())
            .expect(1)
            .create();
        let s = fetch(&server.url(), None, None).unwrap();
        assert_eq!(s.path.band, cfg.band);
        assert_eq!(s.planes[0].call, "TEST42");
        assert_eq!(s.planes[0].hex, "ABC123");
        assert_eq!(s.planes[0].track, 123.);
        assert_eq!(s.planes[0].category, PlaneCategory::Heavy);
        assert_eq!(s.planes[0].potential, 75);
        assert!((s.planes[0].alt - 3048.).abs() < 0.1);
        let profile = s.profile.unwrap();
        assert_eq!(profile.series.elevation[1], [1., 100.]);
        assert!(profile.series.min_h1[1][1] > 120.);
        assert!(!profile.overlay.visible.is_empty());
        assert_eq!(profile.points[1], (51.01, 5.));
        let again = fetch(&server.url(), None, Some((s.path, profile))).unwrap();
        assert!(again.profile.is_ok());
        for m in [settings, nearest, elevation, prop] {
            m.assert();
        }
    }
    #[test]
    fn rejects_bad_positions_and_server_errors() {
        assert!(position(&json!({"Lat":91,"Lon":5}), "").is_err());
        let mut server = mockito::Server::new_with_opts(Default::default());
        let _m = server
            .mock("GET", "/settings.json")
            .with_body("Error: offline")
            .create();
        assert!(matches!(fetch(&server.url(),None,None),Err(e) if e=="Error: offline"));
    }

    fn propagation() -> Value {
        json!({"Valid":true,"Lat1":51.,"Lon1":5.,"Lat2":51.01,"Lon2":5.,"Radius":8500,"h1":120,"h2":100,"StepWidth":500,"QRG":0.144,"F1_Clearance":0.6,"Eps1_Min":0.0,"Eps2_Min":0.0})
    }

    #[test]
    fn visibility_and_validity_come_from_server() {
        let e = json!({"Valid":true,"StepWidth":500,"Path":[120,155,100]});
        let mut p = propagation();
        assert!(profile(&e, &p, 80.).unwrap().overlay.visible.is_empty());
        p["Valid"] = json!(false);
        assert!(!profile(&e, &p, 12000.).unwrap().overlay.valid);
        p["Lat2"] = json!(200.);
        assert!(profile(&e, &p, 12000.).is_err());
    }
    #[test]
    fn personal_paths_round_trip_and_keep_locator_precision() {
        let mut path = Path {
            calls: [" dl2alf ".into(), "gb3mhz".into()],
            locs: ["jo50".into(), String::new()],
            band: Band::B432M,
        };
        let clean = path.normalized().unwrap();
        assert_eq!(clean.calls, ["DL2ALF", "GB3MHZ"]);
        assert_eq!(clean.locs, ["JO50", ""]);
        let saved = Saved {
            paths: vec![clean.clone()],
        };
        let parsed: Saved = toml::from_str(&toml::to_string(&saved).unwrap()).unwrap();
        assert_eq!(parsed.paths, saved.paths);
        path.locs[0] = "XX99".into();
        assert!(path.normalized().is_err());
        path.locs[0].clear();
        path.calls[1].clear();
        assert!(path.normalized().is_err());
    }
    #[test]
    fn custom_stations_and_band_apply_to_every_request_without_server_defaults() {
        use mockito::Matcher::{AllOf, UrlEncoded};
        let mut server = mockito::Server::new_with_opts(Default::default());
        let _cfg = server
            .mock("GET", "/settings.json")
            .with_body(r#"{"Planes_MaxAlt":10000}"#)
            .create();
        let path = Path {
            calls: ["DL2ALF".into(), "GB3MHZ".into()],
            locs: ["JO50".into(), String::new()],
            band: Band::B432M,
        };
        let query = AllOf(
            [
                ("mycall", "DL2ALF"),
                ("myloc", "JO50"),
                ("dxcall", "GB3MHZ"),
                ("dxloc", ""),
                ("band", path.band.name()),
            ]
            .into_iter()
            .map(|(k, v)| UrlEncoded(k.into(), v.into()))
            .collect(),
        );
        let mocks = [
            ("/nearestplanes.json", "[]".to_string()),
            ("/propagationpath.json", propagation().to_string()),
            (
                "/elevationpath.json",
                json!({"Valid":true,"StepWidth":500,"Path":[120,155,100]}).to_string(),
            ),
        ]
        .map(|(endpoint, body)| {
            server
                .mock("GET", endpoint)
                .match_query(query.clone())
                .with_body(body)
                .create()
        });
        let snapshot = fetch(&server.url(), Some(path.clone()), None).unwrap();
        assert_eq!(snapshot.path, path);
        assert_eq!(snapshot.profile.unwrap().max_alt, 10000.);
        for m in mocks {
            m.assert();
        }
    }

    #[test]
    fn editor_swaps_both_stations_and_cancel_keeps_active_path() {
        use egui_kittest::{kittest::Queryable, Harness};
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let active = Path {
            calls: ["DL2ALF".into(), "GB3MHZ".into()],
            locs: ["JO50".into(), "JO02PB".into()],
            band: Band::B432M,
        };
        let mut view = View::new(&egui::Context::default());
        view.live = false;
        view.saved = Ok(Saved::default());
        view.custom = Some(active.clone());
        let mut h = Harness::builder()
            .with_size(egui::vec2(1024., 760.))
            .build_ui_state(|ui, v: &mut View| v.classic_ui(ui), view);
        h.run();
        h.get_by_label("My paths…").click();
        h.run();
        h.get_by_label("Swap stations").click();
        h.run();
        let draft = h.state().draft.as_ref().unwrap();
        assert_eq!(draft.calls, ["GB3MHZ", "DL2ALF"]);
        assert_eq!(draft.locs, ["JO02PB", "JO50"]);
        h.state_mut().draft.as_mut().unwrap().calls[1].clear();
        h.get_by_label("Show path").click();
        h.run();
        assert!(h.query_by_label("Invalid DX callsign").is_some());
        h.get_by_label("Cancel").click();
        h.run();
        assert!(h.state().draft.is_none());
        assert_eq!(h.state().custom, Some(active));
    }
}
