//! Whole-region WMS images in the same Web Mercator projection as the map.
use super::*;
use chrono::{DateTime, Utc};
use egui::{Rect, TextureHandle};
use image::RgbaImage;
use std::io::Read;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadarSource {
    RainViewer,
    Reflectivity,
    Precipitation,
    Off,
}
impl RadarSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::RainViewer => "RainViewer",
            Self::Reflectivity => "DWD WN · reflectivity",
            Self::Precipitation => "DWD RV · precipitation",
            Self::Off => "Off",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layer {
    Wn,
    Rv,
    Lightning,
    Cloud,
    Flash,
}
impl Layer {
    fn name(self) -> &'static str {
        match self {
            Self::Wn => "dwd:Radar_wn-analysis_1x1km_ger",
            Self::Rv => "dwd:Niederschlagsradar",
            Self::Lightning => "dwd:Blitzdichte",
            Self::Cloud => "msg_fes:cth",
            Self::Flash => "mtg_fd:li_afa",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Cloud => "Cloud tops",
            Self::Flash => "Flash area",
            Self::Lightning => "Lightning density",
            Self::Wn => "Reflectivity",
            Self::Rv => "Precipitation",
        }
    }
    fn satellite(self) -> bool {
        matches!(self, Self::Cloud | Self::Flash)
    }
    fn bounds(self) -> [f64; 4] {
        if self.satellite() {
            [-2000000., 3500000., 5000000., 10500000.]
        } else {
            [0., 5500000., 2200000., 7800000.]
        }
    }
    fn host(self) -> &'static str {
        if self.satellite() {
            "https://view.eumetsat.int/geoserver/wms"
        } else {
            "https://maps.dwd.de/geoserver/wms"
        }
    }
}
const R: f64 = 6378137.;
fn geo(x: f64, y: f64) -> Point {
    ((y / R).sinh().atan().to_degrees(), (x / R).to_degrees())
}
fn normalized([west, south, east, north]: [f64; 4], (lat, lon): Point) -> Option<(f64, f64)> {
    let x = (R * lon.to_radians() - west) / (east - west);
    let y = (north - R * lat.to_radians().tan().asinh()) / (north - south);
    ((0.0..1.).contains(&x) && (0.0..1.).contains(&y)).then_some((x, y))
}
// EUMETView msg_cth legend, sampled at 490 m intervals between 320 and 16000 m.
// The service supplies rendered RGB, so never present the result as an exact measurement.
fn cloud_height(pixel: [u8; 4]) -> Option<f64> {
    if pixel[3] < 200 {
        return None;
    }
    let palette: [u32; 33] = [
        0x000000, 0x3a1a00, 0x692d05, 0x8c1b4f, 0xaf099c, 0x9a00cc, 0x4f00e5, 0x0000ff, 0x002dff,
        0x005fff, 0x0092ff, 0x00c2ff, 0x00f4ff, 0x00ebb1, 0x00d34d, 0x00c000, 0x3cce00, 0x6ddb00,
        0x9fe700, 0xd0f300, 0xffff00, 0xfecd00, 0xfe9e00, 0xfe6e00, 0xfe3f00, 0xff0000, 0xe92525,
        0xc56060, 0xa69b9b, 0xb7b7b7, 0xcdcdcd, 0xe6e6e6, 0xffffff,
    ];
    let (err, i) = palette
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let d = c.to_be_bytes()[1..]
                .iter()
                .zip(pixel)
                .map(|(&a, b)| (i32::from(a) - i32::from(b)).pow(2))
                .sum::<i32>();
            (d, i)
        })
        .min()?;
    (err <= 60 * 60).then_some(320. + 490. * i as f64)
}
fn read(c: &reqwest::blocking::Client, url: &str) -> Answer<Vec<u8>> {
    let mut bytes = Vec::new();
    const LIMIT: u64 = 12 * 1024 * 1024;
    c.get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.without_url().to_string())?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("WMS response too large".into());
    }
    Ok(bytes)
}
fn stamp(xml: &str, name: &str) -> Answer<DateTime<Utc>> {
    let layer = xml
        .split_once(&format!("<Name>{name}</Name>"))
        .and_then(|(_, s)| s.split_once("</Layer>"))
        .map(|x| x.0)
        .ok_or("Missing WMS layer")?;
    let time = layer
        .split_once("<Dimension name=\"time\" default=\"")
        .and_then(|(_, s)| s.split_once('"'))
        .map(|x| x.0)
        .ok_or("Missing observation time")?;
    time.parse().map_err(|_| "Invalid observation time".into())
}
struct Image {
    pixels: RgbaImage,
    time: DateTime<Utc>,
}
fn fetch(l: Layer) -> Answer<Image> {
    let c = client()?;
    let [a, b, x, y] = l.bounds();
    let time = if l.satellite() {
        let xml = read(
            &c,
            &format!("{}?service=WMS&request=GetCapabilities", l.host()),
        )?;
        stamp(
            std::str::from_utf8(&xml).map_err(|_| "Bad WMS metadata")?,
            l.name(),
        )?
    } else {
        // Use a fixed central pixel to obtain the analysis time. The RV default may
        // refer to a forecast. Never send the station or scatter point to the service.
        let name = l.name();
        let url=format!("{}?service=WMS&version=1.1.1&request=GetFeatureInfo&layers={name}&query_layers={name}&styles=&format=image/png&info_format=application/json&srs=EPSG:3857&bbox={a},{b},{x},{y}&width=1024&height=1024&x=512&y=512",l.host());
        let meta = json(c.get(url))?;
        let props = &meta["features"][0]["properties"];
        let key = if l == Layer::Rv {
            "REFERENCE_TIME"
        } else {
            "TIME"
        };
        props[key]
            .as_str()
            .ok_or("Missing DWD analysis time")?
            .parse()
            .map_err(|_| "Invalid DWD time")?
    };
    let n = if l.satellite() { 1536 } else { 1024 };
    let t = format!("&time={}", time.format("%Y-%m-%dT%H:%M:%SZ"));
    let url=format!("{}?service=WMS&version=1.1.1&request=GetMap&layers={}&styles=&format=image/png&transparent=true&srs=EPSG:3857&bbox={a},{b},{x},{y}&width={n}&height={n}{t}",l.host(),l.name());
    let bytes = read(&c, &url)?;
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(n);
    limits.max_image_height = Some(n);
    reader.limits(limits);
    let pixels = reader
        .decode()
        .map_err(|_| "Invalid WMS image")?
        .into_rgba8();
    if pixels.dimensions() != (n, n) {
        return Err("Unexpected WMS dimensions".into());
    }
    Ok(Image { pixels, time })
}
#[derive(Default)]
struct Overlay {
    kind: Option<Layer>,
    job: Job<Image>,
    data: Option<(Image, TextureHandle)>,
    next: Option<Instant>,
    error: String,
}
impl Overlay {
    fn update(&mut self, ui: &mut Ui, kind: Option<Layer>, refresh: bool) {
        if self.kind != kind {
            *self = Self {
                kind,
                ..Default::default()
            };
        }
        let Some(l) = kind else { return };
        if let Some(result) = self.job.poll() {
            self.next = Some(Instant::now() + Duration::from_secs(300));
            match result {
                Ok(img) => {
                    let pixels = &img.pixels;
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [pixels.width() as usize, pixels.height() as usize],
                        pixels.as_raw(),
                    );
                    self.data = Some((
                        img,
                        ui.ctx()
                            .load_texture(l.name(), image, egui::TextureOptions::NEAREST),
                    ));
                    self.error.clear();
                }
                Err(e) => {
                    self.data = None;
                    self.error = e;
                }
            }
        }
        if !self.job.busy() && (refresh || self.next.is_none_or(|t| Instant::now() >= t)) {
            self.job.start(ui.ctx(), move || fetch(l));
        }
        if self.job.busy() {
            ui.spinner();
        } else if let Some(t) = self.next {
            ui.ctx()
                .request_repaint_after(t.saturating_duration_since(Instant::now()));
        }
        if !self.error.is_empty() {
            ui.label(format!("{}: {}", l.name(), self.error));
        }
        if let Some(t) = self.data.as_ref().map(|(img, _)| img.time) {
            ui.label(format!("{} · {}", l.label(), t.format("%d %b %H:%M UTC")));
            if (Utc::now() - t).num_minutes() > 60 {
                ui.colored_label(Color32::ORANGE, "Layer older than one hour");
            }
        }
    }
    fn paint(&self, ui: &Ui, p: &walkers::Projector<'_>, opacity: f32) {
        let (Some(kind), Some((_, tex))) = (self.kind, &self.data) else {
            return;
        };
        let [w, s, e, n] = kind.bounds();
        let rect = Rect::from_two_pos(screen(p, geo(w, n)), screen(p, geo(e, s)));
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            Color32::from_white_alpha((opacity * 255.) as u8),
        );
    }
}
pub struct Weather {
    pub source: RadarSource,
    radar: Overlay,
    cloud: Overlay,
    lightning: Overlay,
    pub auto: bool,
    show_cloud: bool,
    flash: bool,
    density: bool,
}
impl Default for Weather {
    fn default() -> Self {
        Self {
            source: RadarSource::RainViewer,
            radar: Overlay::default(),
            cloud: Overlay::default(),
            lightning: Overlay::default(),
            auto: false,
            show_cloud: false,
            flash: false,
            density: false,
        }
    }
}
impl Weather {
    pub fn controls(&mut self, ui: &mut Ui) {
        egui::ComboBox::from_label("Radar")
            .selected_text(self.source.label())
            .show_ui(ui, |ui| {
                for v in [
                    RadarSource::RainViewer,
                    RadarSource::Reflectivity,
                    RadarSource::Precipitation,
                    RadarSource::Off,
                ] {
                    ui.selectable_value(&mut self.source, v, v.label());
                }
            });
        ui.checkbox(&mut self.show_cloud, "Cloud tops · Europe");
        ui.checkbox(&mut self.auto, "Use satellite height at SCP");
        ui.checkbox(&mut self.density, "Lightning");
        if self.density {
            ui.checkbox(
                &mut self.flash,
                "Satellite flash area instead of DWD density",
            );
        }
        let radar = match self.source {
            RadarSource::Reflectivity => Some(Layer::Wn),
            RadarSource::Precipitation => Some(Layer::Rv),
            _ => None,
        };
        let clouds = self.auto || self.show_cloud;
        if radar.is_some() || self.density && !self.flash {
            ui.hyperlink_to(
                "© DWD · Germany · latest",
                "https://www.dwd.de/DE/leistungen/geowebservice/geowebservice.html",
            );
        }
        if clouds || self.density && self.flash {
            ui.hyperlink_to("© EUMETSAT · EUMETView", "https://view.eumetsat.int/");
        }
        let refresh = (radar.is_some() || clouds || self.density)
            && ui.button("Refresh live layers").clicked();
        self.radar.update(ui, radar, refresh);
        self.cloud
            .update(ui, clouds.then_some(Layer::Cloud), refresh);
        self.lightning.update(
            ui,
            self.density.then_some(if self.flash {
                Layer::Flash
            } else {
                Layer::Lightning
            }),
            refresh,
        );
    }
    pub fn cloud_at(&self, pt: Point) -> Option<f64> {
        let img = &self.cloud.data.as_ref()?.0;
        if !(0..=3600).contains(&(Utc::now() - img.time).num_seconds()) {
            return None;
        }
        let (x, y) = normalized(Layer::Cloud.bounds(), pt)?;
        cloud_height(
            img.pixels
                .get_pixel(
                    (x * img.pixels.width() as f64) as u32,
                    (y * img.pixels.height() as f64) as u32,
                )
                .0,
        )
    }
    pub fn draw(&self, ui: &Ui, p: &walkers::Projector<'_>, opacity: f32) {
        self.radar.paint(ui, p, opacity);
        if self.show_cloud {
            self.cloud.paint(ui, p, 0.55);
        }
        self.lightning.paint(ui, p, 0.95);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projection_and_cloud_palette() {
        let bounds = Layer::Cloud.bounds();
        let (x, y) = normalized(bounds, geo(1500000., 7000000.)).unwrap();
        assert!((x - 0.5).abs() < 1e-8 && (y - 0.5).abs() < 1e-8);
        assert_eq!(normalized(bounds, (0., 0.)), None);
        assert_eq!(cloud_height([0, 0, 0, 0]), None);
        assert_eq!(cloud_height([255, 255, 255, 255]), Some(16000.));
        assert_eq!(cloud_height([0, 0, 255, 255]), Some(3750.));
    }
    #[test]
    fn observation_is_layer_specific() {
        let xml = r#"<Layer><Name>a</Name></Layer><Layer><Name>b</Name><Dimension name="time" default="2026-12-17T21:00:00Z"/></Layer>"#;
        assert!(stamp(xml, "a").is_err());
        assert!(stamp(xml, "b").is_ok());
    }
    #[test]
    #[ignore = "live WMS endpoints"]
    fn live_layers() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        for l in [
            Layer::Cloud,
            Layer::Flash,
            Layer::Lightning,
            Layer::Rv,
            Layer::Wn,
        ] {
            let img = fetch(l).unwrap_or_else(|e| panic!("{l:?}: {e}"));
            eprintln!(
                "{l:?} {:?} {} visible pixels",
                img.time,
                img.pixels.pixels().filter(|p| p[3] > 0).count()
            );
            if l == Layer::Cloud {
                assert!(img.pixels.pixels().any(|p| cloud_height(p.0).is_some()));
            }
        }
    }
}
