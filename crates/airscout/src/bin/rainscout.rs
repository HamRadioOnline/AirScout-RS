//! Rain scatter planning with local AirScout terrain and RainViewer radar frames.
#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]
#[path = "rainscout/area.rs"]
mod area;
#[path = "rainscout/weather.rs"]
mod weather;
use airscout::{app::data_dir, companion::*, tiles};
use as_elevation::{ElevationModel, ElevationStore, TILE_MISSING};
use as_geo::{
    band::Band,
    latlon::{self, EARTH_RADIUS_KM},
    propagation::{epsilon_from_heights, height_from_epsilon},
};
use as_glass::backdrop::Editor;
use as_glass::live::{map_shapes, MapGlass, Material};
use as_glass::style::{
    background, brand_with_icon, classic_button, glass_button, pane, toolbar_row, ACCENT, CANVAS,
    MUTED,
};
use as_settings::Settings;
use eframe::egui::{self, vec2, Color32, RichText, Ui};
use std::time::{Duration, Instant};
use walkers::StyledSources;
use weather::{RadarSource, Weather};

const APP_ICON: &[u8] = include_bytes!("../../assets/app-icon.rgba");

#[derive(Clone, Debug, PartialEq)]
struct Frame {
    time: i64,
    path: String,
}
impl Frame {
    fn url(&self) -> String {
        format!(
            "https://tilecache.rainviewer.com{}/256/{{z}}/{{x}}/{{y}}/2/1_0.png",
            self.path
        )
    }
    fn label(&self) -> String {
        chrono::DateTime::from_timestamp(self.time, 0)
            .map(|d| d.format("%d %b %H:%M UTC").to_string())
            .unwrap_or_default()
    }
}
fn frames(v: &serde_json::Value) -> Answer<Vec<Frame>> {
    let mut list = Vec::new();
    for row in v["radar"]["past"]
        .as_array()
        .ok_or("Missing radar frames")?
    {
        let Some(time) = row["time"].as_i64() else {
            continue;
        };
        let Some(path) = row["path"].as_str() else {
            continue;
        };
        if path
            .strip_prefix("/v2/radar/")
            .is_some_and(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric()))
            && chrono::DateTime::from_timestamp(time, 0).is_some()
        {
            list.push(Frame {
                time,
                path: path.into(),
            });
        }
    }
    list.sort_by_key(|r| r.time);
    if list.is_empty() {
        return Err("No usable radar frames".into());
    }
    Ok(list)
}
// Five-dBZ reference swatches from RainViewer's Universal Blue rain palette.
// Smoothed tiles only support a visual estimate. Transparent pixels also occur outside coverage.
fn intensity(pixel: [u8; 4]) -> Option<i32> {
    if pixel[3] == 0 {
        return None;
    }
    const COLORS: [u32; 16] = [
        0x63615914, 0x726e612e, 0x827b6949, 0x92887164, 0xcec08796, 0x88ddeeff, 0x00a3e0ff,
        0x0077aaff, 0x005588ff, 0xffee00ff, 0xffaa00ff, 0xff4400ff, 0xc10000ff, 0xffaaffff,
        0xff77ffff, 0xffffffff,
    ];
    COLORS
        .iter()
        .enumerate()
        .min_by_key(|(_, c)| {
            c.to_be_bytes()
                .into_iter()
                .zip(pixel)
                .map(|(a, b)| (i32::from(a) - i32::from(b)).pow(2))
                .sum::<i32>()
        })
        .map(|(i, _)| i as i32 * 5 - 10)
}
fn radar_pixel((lat, lon): Point) -> (u32, u32) {
    let x = (lon + 180.) / 360.;
    let y = (1.
        - lat
            .clamp(-85.05112878, 85.05112878)
            .to_radians()
            .tan()
            .asinh()
            / std::f64::consts::PI)
        / 2.;
    let pixel = |v: f64| (v * 32768.).clamp(0., 32767.) as u32;
    (pixel(x), pixel(y))
}
fn sample(frame: Frame, pt: Point) -> Answer<String> {
    use std::io::Read;
    let (x, y) = radar_pixel(pt);
    let url = frame
        .url()
        .replace("{z}", "7")
        .replace("{x}", &(x / 256).to_string())
        .replace("{y}", &(y / 256).to_string());
    let mut bytes = Vec::new();
    client()?
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.without_url().to_string())?
        .take(1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(256);
    limits.max_image_height = Some(256);
    reader.limits(limits);
    let tile = reader.decode().map_err(|e| e.to_string())?.into_rgba8();
    if tile.dimensions() != (256, 256) {
        return Err("Unexpected radar tile size".into());
    }
    Ok(match intensity(tile.get_pixel(x % 256, y % 256).0) {
        Some(dbz) => format!("Radar ≈ {dbz} dBZ"),
        None => "No echo or no coverage".into(),
    })
}
#[derive(Default)]
struct Reading {
    requested: Option<(Frame, Point)>,
    job: Job<String>,
    text: String,
}
impl Reading {
    fn show(&mut self, ui: &mut Ui, frame: &Frame, pt: Point) {
        let key = (frame.clone(), pt);
        if let Some(result) = self.job.poll() {
            self.text = result.unwrap_or_else(|e| format!("Radar: {e}"));
        }
        if self.requested.as_ref() != Some(&key) && !self.job.busy() {
            self.requested = Some(key.clone());
            self.job.start(ui.ctx(), move || sample(key.0, pt));
        }
        if self.job.busy() {
            ui.label("Reading radar…");
        } else {
            ui.label(&self.text);
        }
    }
}

struct Radar {
    job: Job<Vec<Frame>>,
    next: Instant,
    frames: Vec<Frame>,
    index: usize,
    layer: Option<(Frame, StyledSources)>,
    opacity: f32,
    error: String,
}
impl Radar {
    fn controls(&mut self, ui: &mut Ui) {
        ui.hyperlink_to("Weather radar by RainViewer", "https://www.rainviewer.com/");
        if let Some(result) = self.job.poll() {
            self.next = Instant::now() + Duration::from_secs(300);
            match result {
                Ok(list) => {
                    self.frames = list;
                    self.index = self.frames.len() - 1;
                    self.error.clear();
                }
                Err(e) => self.error = e,
            }
        }
        if self.job.busy() {
            ui.spinner();
        } else if ui.button("Refresh radar").clicked() || Instant::now() >= self.next {
            self.job.start(ui.ctx(), || {
                frames(&json(
                    client()?.get("https://api.rainviewer.com/public/weather-maps.json"),
                )?)
            });
        } else {
            ui.ctx()
                .request_repaint_after(self.next.saturating_duration_since(Instant::now()));
        }
        if !self.error.is_empty() {
            ui.label(&self.error);
        }
        if self.frames.is_empty() {
            return;
        }
        ui.add(
            egui::Slider::new(&mut self.index, 0..=self.frames.len() - 1)
                .show_value(false)
                .text("Time"),
        );
        let frame = &self.frames[self.index];
        ui.strong(frame.label());
        if chrono::Utc::now().timestamp() - frame.time > 1800 {
            ui.colored_label(Color32::ORANGE, "Historical radar (>30 min)");
        }
        ui.add(egui::Slider::new(&mut self.opacity, 0.0..=1.0).text("Opacity"));
        if self.layer.as_ref().map(|x| &x.0) != Some(frame) {
            let source = tiles::TileProvider {
                name: "RainViewer",
                url: frame.url(),
                attribution: "RainViewer",
                attribution_url: "https://www.rainviewer.com/",
                max_zoom: 7,
                api_key: Default::default(),
            };
            self.layer = Some((
                frame.clone(),
                tiles::tile_layer(
                    &source,
                    None,
                    &tiles::tiles_cache_dir(&data_dir()),
                    ui.ctx(),
                ),
            ));
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Station {
    pt: Point,
    antenna: f64,
}
#[derive(Clone, Copy, PartialEq)]
struct Geometry {
    stations: [Station; 2],
    scp: Point,
    band: Band,
    model: ElevationModel,
    k: f64,
    clearance: f64,
}
struct Leg {
    eps: Option<f64>,
    distance: f64,
    bearing: f64,
    height: f64,
    required: f64,
}
fn leg(store: &ElevationStore, g: Geometry, station: Station) -> Answer<Leg> {
    let (a, b) = (station.pt, g.scp);
    let distance = latlon::distance(a.0, a.1, b.0, b.1);
    if !(0.2..=1500.).contains(&distance) {
        return Err("Each leg must be 0.2–1500 km".into());
    }
    let bearing = latlon::bearing(a.0, a.1, b.0, b.1);
    let step = g.model.default_step_width_m() / 1000.;
    let n = (distance / step).ceil() as usize;
    let mut terrain = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let pt = latlon::destination_point(a.0, a.1, bearing, (i as f64 * step).min(distance));
        let h = store
            .elevation(g.model, pt.lat, pt.lon, false)
            .map_err(|e| e.to_string())?;
        if h <= TILE_MISSING {
            return Err(format!(
                "Missing {:?} terrain at {}. Download in AirScout.",
                g.model,
                locator((pt.lat, pt.lon))
            ));
        }
        terrain.push(h);
    }
    let height = f64::from(terrain[0]) + station.antenna;
    let radius = g.k * EARTH_RADIUS_KM;
    let end = f64::from(terrain.pop().ok_or("No samples")?);
    let horizon = as_propagation::epsilon_max_from_path(
        height,
        &mut terrain,
        distance,
        step * 1000.,
        g.band.to_ghz(),
        g.clearance,
        0.,
        radius,
    );
    let required = if horizon.dist > 0. {
        height_from_epsilon(height, distance, horizon.eps_min, radius).max(end)
    } else {
        end
    };
    if !required.is_finite() {
        return Err("Invalid horizon".into());
    }
    Ok(Leg {
        eps: (horizon.dist > 0.).then_some(horizon.eps_min),
        distance,
        bearing,
        height,
        required,
    })
}
fn calculate(g: Geometry) -> Answer<[Leg; 2]> {
    let dir = data_dir();
    if g.model == ElevationModel::None || !dir.join(g.model.db_file_name()).is_file() {
        return Err("Select a model with terrain downloaded in AirScout.".into());
    }
    let store = ElevationStore::open(&dir).map_err(|e| e.to_string())?;
    Ok([
        leg(&store, g, g.stations[0])?,
        leg(&store, g, g.stations[1])?,
    ])
}
fn potential(required: f64, cloud: f64, min: f64, max: f64) -> (&'static str, Color32) {
    if cloud > 0. {
        if required <= cloud {
            return ("Cloud top visible", Color32::from_rgb(190, 90, 255));
        }
    } else if required <= min {
        return ("Minimum height visible", Color32::RED);
    } else if required <= max {
        return ("Maximum height visible", Color32::YELLOW);
    }
    ("Below horizon", Color32::GRAY)
}
struct Rain {
    glass: bool,
    material: Option<MapGlass>,
    editor: Editor,
    chart: Chart,
    area: area::Area,
    active_cloud: f64,
    weather: Weather,
    radar: Radar,
    reading: Reading,
    lookup: Job<Vec<as_stations::Location>>,
    matches: Vec<as_stations::Location>,
    search: String,
    lookup_status: String,
    settings: Settings,
    stations: [Station; 2],
    locs: [String; 2],
    model: ElevationModel,
    scp: Option<Point>,
    rings: bool,
    cloud: f64,
    min: f64,
    max: f64,
    job: Job<[Leg; 2]>,
    result: Option<Answer<[Leg; 2]>>,
    dirty: bool,
}
impl Rain {
    fn new(ctx: &egui::Context) -> Self {
        let loaded = Settings::load_or_default(&Settings::default_path());
        let error = loaded.as_ref().err().map(|e| Err(e.to_string()));
        let settings = loaded.unwrap_or_default();
        let stations = [
            Station {
                pt: (settings.my_lat, settings.my_lon),
                antenna: settings.my_height_m,
            },
            Station {
                pt: (settings.dx_lat, settings.dx_lon),
                antenna: settings.dx_height_m,
            },
        ];
        let model = settings.elevation_enabled.effective_model();
        Self {
            glass: false,
            material: None,
            editor: Editor::default(),
            chart: Chart::new(ctx),
            reading: Reading::default(),
            lookup: Job::default(),
            matches: vec![],
            search: String::new(),
            lookup_status: String::new(),
            area: area::Area::default(),
            active_cloud: 0.,
            weather: Weather::default(),
            radar: Radar {
                job: Job::default(),
                next: Instant::now(),
                frames: vec![],
                index: 0,
                layer: None,
                opacity: 0.75,
                error: String::new(),
            },
            stations,
            locs: stations.map(|s| locator(s.pt)),
            settings,
            model,
            scp: None,
            rings: true,
            cloud: 0.,
            min: 8000.,
            max: 20000.,
            job: Job::default(),
            result: error,
            dirty: false,
        }
    }
    fn new_with_cc(cc: &eframe::CreationContext<'_>, cli_override: Option<bool>) -> Self {
        let mut rain = Self::new(&cc.egui_ctx);
        let editor = Editor::load();
        rain.glass = as_glass::initial_glass(editor.background.enabled, cli_override);
        rain.material = MapGlass::try_new(cc);
        rain.editor = editor;
        rain
    }
    fn set_glass(&mut self, enabled: bool) {
        self.glass = enabled;
        self.editor.set_enabled(enabled);
    }
    fn controls(&mut self, ui: &mut Ui, show_heading: bool) -> bool {
        let mut switch_to_glass = false;
        if show_heading {
            ui.horizontal(|ui| {
                ui.heading("RainScout");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if glass_button(ui) {
                        switch_to_glass = true;
                    }
                });
            });
        }
        self.weather.controls(ui);
        let rainviewer = self.weather.source == RadarSource::RainViewer;
        if rainviewer {
            self.radar.controls(ui);
        } else if self.weather.source != RadarSource::Off {
            ui.add(egui::Slider::new(&mut self.radar.opacity, 0.0..=1.0).text("Opacity"));
        }
        let historical = rainviewer && self.radar.index + 1 < self.radar.frames.len();
        if historical {
            ui.label("Radar history · live weather layers hidden");
        }
        self.chart.controls(ui);
        ui.checkbox(&mut self.rings, "100 km distance rings");
        ui.separator();
        ui.collapsing("Find DX in AirScout", |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Call sign")
                        .desired_width(110.),
                );
                if ui
                    .add_enabled(
                        !self.lookup.busy() && !self.search.trim().is_empty(),
                        egui::Button::new("Search"),
                    )
                    .clicked()
                {
                    let call = self.search.trim().to_uppercase();
                    self.matches.clear();
                    self.lookup_status.clear();
                    self.lookup.start(ui.ctx(), move || {
                        let path = data_dir().join("stations.db3");
                        if !path.is_file() {
                            return Err("No local station database".into());
                        }
                        as_stations::StationDb::open(&path)
                            .and_then(|db| db.locations_by_call(&call))
                            .map_err(|e| e.to_string())
                    });
                }
            });
            if let Some(result) = self.lookup.poll() {
                match result {
                    Ok(rows) if !rows.is_empty() => self.matches = rows,
                    Ok(_) => self.lookup_status = "No matches".into(),
                    Err(msg) => self.lookup_status = msg,
                }
            }
            if !self.lookup_status.is_empty() {
                ui.label(&self.lookup_status);
            }
            for row in &self.matches {
                if ui.button(format!("{} {}", row.call, row.loc)).clicked() {
                    self.settings.dx_call = row.call.clone();
                    self.stations[1].pt = (row.lat, row.lon);
                    self.locs[1] = row.loc.clone();
                    self.dirty = true;
                }
            }
        });
        for (i, label) in [&self.settings.my_call, &self.settings.dx_call]
            .into_iter()
            .enumerate()
        {
            let lbl = ui.label(format!("{label} · locator / antenna AGL"));
            ui.horizontal(|ui| {
                let edit = ui
                    .add(egui::TextEdit::singleline(&mut self.locs[i]).desired_width(90.))
                    .labelled_by(lbl.id);
                if edit.changed() {
                    self.dirty = true;
                    if let Ok(pt) = coordinates(&self.locs[i]) {
                        self.stations[i].pt = pt;
                    }
                }
                self.dirty |= ui
                    .add(
                        egui::DragValue::new(&mut self.stations[i].antenna)
                            .range(0.0..=1000.)
                            .suffix(" m"),
                    )
                    .changed();
            });
        }
        egui::ComboBox::from_label("Band")
            .selected_text(self.settings.band.name())
            .show_ui(ui, |ui| {
                for b in Band::all_except_none_and_all() {
                    self.dirty |= ui
                        .selectable_value(&mut self.settings.band, *b, b.name())
                        .changed();
                }
            });
        egui::ComboBox::from_label("Terrain")
            .selected_text(format!("{:?}", self.model))
            .show_ui(ui, |ui| {
                for m in ElevationModel::ALL {
                    self.dirty |= ui
                        .selectable_value(&mut self.model, m, format!("{m:?}"))
                        .changed();
                }
            });
        ui.separator();
        ui.strong("Scatter point");
        ui.label("Click on the radar to select a point.");
        if let Some(pt) = self.scp {
            ui.label(format!("{} · {:.4}°, {:.4}°", locator(pt), pt.0, pt.1));
            if let Some((frame, _)) = self.radar.layer.as_ref().filter(|_| rainviewer) {
                self.reading.show(ui, frame, pt);
            }
            if ui.button("Clear").clicked() {
                self.scp = None;
                self.result = None;
                self.dirty = false;
            }
        }
        ui.label("Cloud top ASL (0 = use range)");
        ui.add(
            egui::DragValue::new(&mut self.cloud)
                .speed(100.)
                .range(0.0..=30000.)
                .suffix(" m"),
        );
        let cloud = if self.weather.auto && !historical {
            if let Some(h) = self.scp.and_then(|pt| self.weather.cloud_at(pt)) {
                ui.label(format!("Satellite ≈ {h:.0} m ASL"));
                h
            } else {
                ui.label("No recent satellite height · using manual input");
                self.cloud
            }
        } else {
            self.cloud
        };
        self.active_cloud = cloud;
        if cloud == 0. || self.area.horizons {
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut self.min)
                        .speed(100.)
                        .range(0.0..=self.max)
                        .suffix(" m"),
                );
                ui.label("to");
                ui.add(
                    egui::DragValue::new(&mut self.max)
                        .speed(100.)
                        .range(self.min..=30000.)
                        .suffix(" m"),
                );
            });
        }
        let bs = self.settings.current_band_settings();
        let geometry = Geometry {
            stations: self.stations,
            scp: self.scp.unwrap_or(self.stations[0].pt),
            band: self.settings.band,
            model: self.model,
            k: bs.k_factor,
            clearance: bs.f1_clearance,
        };
        self.area.controls(
            ui,
            geometry,
            self.locs.iter().all(|loc| coordinates(loc).is_ok()),
            self.scp.is_some(),
        );
        if let Some(result) = self.job.poll() {
            if !self.dirty && self.scp.is_some() {
                self.result = Some(result);
            }
        }
        if self.dirty {
            self.result = None;
            if self.scp.is_some() {
                if self.locs.iter().any(|loc| coordinates(loc).is_err()) {
                    ui.label("Invalid station locator");
                    return switch_to_glass;
                }
                if !self.job.busy() {
                    self.job.start(ui.ctx(), move || calculate(geometry));
                    self.dirty = false;
                }
            }
        }
        if self.job.busy() {
            ui.spinner();
        }
        match &self.result {
            Some(Ok(legs)) => {
                let required = legs[0].required.max(legs[1].required);
                let (text, color) = potential(required, cloud, self.min, self.max);
                ui.colored_label(color, text);
                ui.label(format!("Required on both legs: {required:.0} m ASL"));
                for (i, l) in legs.iter().enumerate() {
                    let alt = if cloud > 0. { cloud } else { self.max };
                    let elevation = epsilon_from_heights(
                        l.height,
                        l.distance,
                        alt,
                        EARTH_RADIUS_KM * self.settings.current_band_settings().k_factor,
                    )
                    .to_degrees();
                    ui.label(format!(
                        "{}: {:.1} km · az {:.1}° · el {:.2}°",
                        ["My", "DX"][i],
                        l.distance,
                        l.bearing,
                        elevation
                    ));
                }
            }
            Some(Err(e)) => {
                ui.label(e);
            }
            None => {}
        }
        switch_to_glass
    }
    fn map_ui(&mut self, ui: &mut Ui) {
        let [a, b] = self.stations.map(|s| s.pt);
        let overlay = self
            .radar
            .layer
            .as_mut()
            .filter(|_| self.weather.source == RadarSource::RainViewer)
            .map(|(_, l)| (l, self.radar.opacity));
        let click = self.chart.show(ui, midpoint(a, b), overlay, |ui, p| {
            if self.weather.source != RadarSource::RainViewer
                || self.radar.index + 1 >= self.radar.frames.len()
            {
                self.weather.draw(ui, p, self.radar.opacity);
            }
            if self.rings {
                for r in 1..=5 {
                    let ring = (0..=120)
                        .map(|i| {
                            let v = latlon::destination_point(
                                a.0,
                                a.1,
                                f64::from(i * 3),
                                f64::from(r * 100),
                            );
                            screen(p, (v.lat, v.lon))
                        })
                        .collect();
                    ui.painter().add(egui::Shape::line(
                        ring,
                        (1., Color32::from_black_alpha(100)),
                    ));
                }
            }
            self.area.draw(ui, p, self.active_cloud, self.min, self.max);
            route(ui, p, a, b, Color32::BLUE);
            mark(ui, p, a, &self.locs[0], Color32::RED);
            mark(ui, p, b, &self.locs[1], Color32::RED);
            if let Some(x) = self.scp {
                for station in [a, b] {
                    route(ui, p, station, x, Color32::DARK_RED);
                }
                mark(ui, p, x, "SCP", Color32::YELLOW);
            }
        });
        if let Some(pt) = click {
            self.scp = Some(pt);
            self.dirty = true;
            ui.ctx().request_repaint();
        }
    }
    fn draw(&mut self, ui: &mut Ui) {
        as_glass::style::sync_context_style(ui.ctx(), self.glass);
        if !self.glass {
            as_glass::popup::set_active(ui.ctx(), None);
            let mut enable_glass = false;
            egui::Panel::left("controls")
                .default_size(275.)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        enable_glass = self.controls(ui, true);
                    });
                });
            egui::CentralPanel::default().show(ui, |ui| self.map_ui(ui));
            if enable_glass {
                self.set_glass(true);
            }
            return;
        }
        let full = ui.max_rect();
        background(ui, full);
        let style = ui.style_mut();
        style.spacing.button_padding = vec2(11., 5.);
        style.spacing.item_spacing = vec2(7., 5.);
        style.spacing.interact_size.y = 26.;
        let pad = if full.width() < 860. { 6. } else { 12. };
        let outer = full.shrink(pad);
        let (header, mut body) = outer.split_top_bottom_at_y(outer.top() + 46.);
        body.set_top(header.bottom() + pad);
        let (side, mut map) = body.split_left_right_at_x(body.left() + 300.);
        map.set_left(side.right() + pad);
        if self.editor.is_open() {
            as_glass::popup::request_center_backdrop(ui.ctx());
        }
        let shapes = map_shapes(ui, full, map, |ui| self.map_ui(ui));
        let glass = match self.material.as_mut() {
            Some(material) => {
                material.backdrop(ui, full, map, shapes, self.editor.background);
                Material::for_map(Some(false))
            }
            None => Material::Solid,
        };
        as_glass::popup::set_active(ui.ctx(), Some(glass));
        glass.toolbar(ui, header);
        let mut bar = toolbar_row(ui, header);
        brand_with_icon(&mut bar, "airscout-icon", "RainScout", APP_ICON);
        bar.add_space(6.);
        let mut disable_glass = false;
        bar.menu_button("View", |ui| {
            self.editor.menu(ui);
            if ui.button("Classic layout").clicked() {
                disable_glass = true;
                ui.close();
            }
        });
        bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if classic_button(ui) {
                disable_glass = true;
            }
            ui.add_space(12.);
            if let Some(pt) = self.scp {
                ui.label(RichText::new(format!("SCP · {}", locator(pt))).color(ACCENT));
            } else if let Some(frame) = self.radar.frames.get(self.radar.index) {
                ui.label(RichText::new(frame.label()).color(MUTED));
            }
        });
        glass.panel(ui, side);
        pane(ui, side, 14., |ui| {
            egui::ScrollArea::vertical()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                    let _ = self.controls(ui, false);
                });
        });
        self.editor.show(ui.ctx());
        as_glass::popup::glassify_popups(ui, glass);
        if disable_glass {
            self.set_glass(false);
        }
    }
}
impl eframe::App for Rain {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if self.glass {
            CANVAS.to_normalized_gamma_f32()
        } else {
            visuals.panel_fill.to_normalized_gamma_f32()
        }
    }
}
fn main() -> eframe::Result<()> {
    run("RainScout", |cc, appearance| {
        Box::new(Rain::new_with_cc(cc, appearance))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn radar_times_are_sorted_and_paths_confined() {
        let data = json!({"radar":{"past":[{"time":1200,"path":"/v2/radar/abcd12"},{"time":1800,"path":"/v2/radar/../wrong"},{"time":600,"path":"/v2/radar/600"}]}});
        let rows = frames(&data).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].time, 600);
        assert_eq!(
            rows[1].url(),
            "https://tilecache.rainviewer.com/v2/radar/abcd12/256/{z}/{x}/{y}/2/1_0.png"
        );
        assert!(frames(&json!({"radar":{"past":[]}})).is_err());
    }
    #[test]
    fn sample_uses_mercator_and_distinguishes_uncovered_pixels() {
        assert_eq!(radar_pixel((0., 0.)), (16384, 16384));
        assert_eq!(radar_pixel((90., 180.)), (32767, 0));
        assert_eq!(intensity([0, 0, 0, 0]), None);
        assert_eq!(intensity([255, 170, 0, 255]), Some(40));
    }
    #[test]
    fn cloud_top_overrides_the_height_range() {
        assert_eq!(potential(8000., 0., 8000., 20000.).1, Color32::RED);
        assert_eq!(potential(8001., 0., 8000., 20000.).1, Color32::YELLOW);
        assert_eq!(potential(8001., 8000., 8000., 20000.).1, Color32::GRAY);
        assert_eq!(
            potential(8001., 8001., 8000., 20000.).0,
            "Cloud top visible"
        );
    }
    #[test]
    fn terrain_and_fresnel_clearance_raise_the_required_height() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ElevationStore::open(tmp.path()).unwrap();
        let station = Station {
            pt: (50.005, 10.005),
            antenna: 1.,
        };
        let tile = as_elevation::ElevationTile::new(
            &locator(station.pt),
            100,
            50.,
            10.,
            100,
            50.,
            10.,
            5,
            10,
            vec![100; 50],
            chrono::Utc::now(),
        )
        .unwrap();
        store
            .insert_tiles_atomic(ElevationModel::Globe, &[tile])
            .unwrap();
        let mut g = Geometry {
            stations: [station; 2],
            scp: (50.035, 10.005),
            band: Band::B144M,
            model: ElevationModel::Globe,
            k: 1.33,
            clearance: 0.,
        };
        let bare = leg(&store, g, station).unwrap();
        g.clearance = 0.6;
        let clear = leg(&store, g, station).unwrap();
        assert!(bare.required >= 100.);
        assert!(clear.required > bare.required);
        assert!(clear.bearing.abs() < 0.01);
    }
    #[test]
    fn missing_terrain_never_indicates_clearance() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ElevationStore::open(tmp.path()).unwrap();
        let station = Station {
            pt: (50., 10.),
            antenna: 15.,
        };
        let g = Geometry {
            stations: [station; 2],
            scp: (51., 10.),
            band: Band::B10G,
            model: ElevationModel::Globe,
            k: 1.33,
            clearance: 0.6,
        };
        assert!(matches!(leg(&store,g,station),Err(msg) if msg.contains("Missing Globe")));
    }
    #[test]
    fn rainscout_defaults_to_classic_and_switches_to_glass() {
        use egui_kittest::{kittest::Queryable, Harness};
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut rain = Rain::new(&egui::Context::default());
        // Keep radar offline during the UI test.
        rain.weather.source = RadarSource::Off;
        let mut h = Harness::builder()
            .with_size(vec2(1024., 760.))
            .build_ui_state(|ui, r: &mut Rain| r.draw(ui), rain);
        h.run();
        assert!(!h.state().glass);
        h.get_by_label("Liquid Glass").click();
        h.run();
        assert!(h.state().glass);
        let initial = h.state().editor.background;
        for label in ["View", "Glass background…", "Gradient", "Linear"] {
            h.get_by_label(label).click();
            h.run();
        }
        assert_ne!(h.state().editor.background, initial);
        h.get_by_label("Reset").click();
        h.run();
        assert_eq!(h.state().editor.background, initial);
        h.get_by_label("Classic").click();
        h.run();
        assert!(!h.state().glass);
    }
}
