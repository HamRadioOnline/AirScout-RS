//! Shared map, bounded HTTP reads and background jobs for the two companion windows.
use crate::{app::data_dir, tiles};
use as_geo::{latlon, maidenhead};
use eframe::egui::{self, Color32, Ui};
use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    io::Read,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};
use walkers::{lon_lat, MapMemory, Projector, StyledSources};

pub type Point = (f64, f64);
pub type Answer<T> = Result<T, String>;

pub fn run(
    title: &str,
    create: impl FnOnce(&eframe::CreationContext<'_>, Option<bool>) -> Box<dyn eframe::App> + 'static,
) -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("{title} {}", env!("AIRSCOUT_VERSION"));
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Usage: {title} [--glass | --classic] [--version | --help]\n\n\
             \x20 --glass    Start with the Liquid Glass layout for this session\n\
             \x20 --classic  Start with the classic layout for this session\n\
             \x20 --help     Print help\n\
             \x20 --version  Print version"
        );
        return Ok(());
    }
    let appearance = as_glass::appearance_override(&args);
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(egui::IconData {
                rgba: include_bytes!("../assets/app-icon.rgba").to_vec(),
                width: 32,
                height: 32,
            })
            .with_inner_size([1180., 780.])
            .with_min_inner_size([760., 600.]),
        ..Default::default()
    };
    eframe::run_native(
        title,
        options,
        Box::new(move |cc| Ok(create(cc, appearance))),
    )
}

pub fn client() -> Answer<Client> {
    Client::builder()
        .user_agent(concat!("AirScout-RS/", env!("AIRSCOUT_VERSION")))
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())
}

pub fn json(req: reqwest::blocking::RequestBuilder) -> Answer<Value> {
    let res = req
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.without_url().to_string())?;
    let mut bytes = Vec::new();
    const MAX: u64 = 8 * 1024 * 1024;
    res.take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX {
        return Err("Response exceeds 8 MiB".into());
    }
    if bytes.starts_with(b"Error:") {
        return Err(String::from_utf8_lossy(&bytes).chars().take(240).collect());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

pub struct Job<T>(Option<Receiver<Answer<T>>>);
impl<T: Send + 'static> Default for Job<T> {
    fn default() -> Self {
        Self(None)
    }
}
impl<T: Send + 'static> Job<T> {
    pub fn busy(&self) -> bool {
        self.0.is_some()
    }
    pub fn start(
        &mut self,
        ctx: &egui::Context,
        work: impl FnOnce() -> Answer<T> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.0 = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }
    pub fn poll(&mut self) -> Option<Answer<T>> {
        let result = match self.0.as_ref()?.try_recv() {
            Ok(v) => v,
            Err(TryRecvError::Empty) => return None,
            Err(_) => Err("Worker stopped".into()),
        };
        self.0 = None;
        Some(result)
    }
}

pub fn locator((lat, lon): Point) -> String {
    maidenhead::loc_from_lat_lon(lat, lon, false, 3, false)
        .ok()
        .flatten()
        .unwrap_or_default()
}
pub fn coordinates(loc: &str) -> Answer<Point> {
    maidenhead::lat_lon_from_loc(loc.trim(), maidenhead::PositionInRectangle::MiddleMiddle)
        .map_err(|_| format!("Invalid locator: {loc}"))
}
pub fn midpoint(a: Point, b: Point) -> Point {
    let m = latlon::midpoint(a.0, a.1, b.0, b.1);
    (m.lat, m.lon)
}
pub fn screen(p: &Projector<'_>, pt: Point) -> egui::Pos2 {
    p.project(lon_lat(pt.1, pt.0)).to_pos2()
}
pub fn mark(ui: &Ui, p: &Projector<'_>, pt: Point, label: &str, color: Color32) {
    let pos = screen(p, pt);
    ui.painter().circle(pos, 5., color, (1., Color32::BLACK));
    let text = pos + egui::vec2(7., 0.);
    for (offset, ink) in [(1., Color32::WHITE), (0., Color32::BLACK)] {
        ui.painter().text(
            text + egui::vec2(offset, offset),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(14.),
            ink,
        );
    }
}
pub fn route(ui: &Ui, p: &Projector<'_>, a: Point, b: Point, color: Color32) {
    let bearing = latlon::bearing(a.0, a.1, b.0, b.1);
    let distance = latlon::distance(a.0, a.1, b.0, b.1);
    let points = (0..=64)
        .map(|i| {
            let v = latlon::destination_point(a.0, a.1, bearing, distance * f64::from(i) / 64.);
            screen(p, (v.lat, v.lon))
        })
        .collect();
    ui.painter().add(egui::Shape::line(points, (2., color)));
}
pub struct Chart {
    pub memory: MapMemory,
    base: StyledSources,
}
impl Chart {
    pub fn new(ctx: &egui::Context) -> Self {
        let mut memory = MapMemory::default();
        let _ = memory.set_zoom(6.);
        let source = tiles::provider_by_name("OpenStreetMap", &Default::default());
        let base = tiles::tile_layer(&source, None, &tiles::tiles_cache_dir(&data_dir()), ctx);
        Self { memory, base }
    }
    pub fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.button("−").clicked() {
                let _ = self.memory.zoom_out();
            }
            if ui.button("+").clicked() {
                let _ = self.memory.zoom_in();
            }
            if ui.button("Center").clicked() {
                self.memory.follow_my_position();
            }
        });
        ui.hyperlink_to(
            "© OpenStreetMap contributors",
            "https://www.openstreetmap.org/copyright",
        );
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        center: Point,
        overlay: Option<(&mut StyledSources, f32)>,
        draw: impl FnOnce(&mut Ui, &Projector<'_>),
    ) -> Option<Point> {
        let mut map = walkers::Map::new(None, &mut self.memory, lon_lat(center.1, center.0))
            .with_layer(&mut self.base, 1.);
        if let Some((layer, opacity)) = overlay {
            map = map.with_layer(layer, opacity)
        }
        let visible = ui.clip_rect();
        let mut clicked = None;
        map.show(ui, |ui, r, p, _| {
            draw(ui, p);
            if r.clicked() {
                if let Some(pos) = r
                    .interact_pointer_pos()
                    .filter(|pos| visible.contains(*pos))
                {
                    let v = p.unproject(pos.to_vec2());
                    clicked = Some((v.y(), latlon::wrap_longitude(v.x())));
                }
            }
        });
        clicked
    }
}
