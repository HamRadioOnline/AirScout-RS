//! Shared background editor and appearance persistence for all AirScout-RS GUIs.
use eframe::egui::{self, pos2, vec2, Color32, Rect, Shape, Ui};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pattern {
    Waves,
    Linear,
    Soft,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Background {
    #[serde(default)]
    pub enabled: bool,
    pub map: u8,
    pub strength: u8,
    pub angle: u16,
    pub colors: [[u8; 3]; 2],
    pub pattern: Pattern,
}

impl Default for Background {
    fn default() -> Self {
        Self {
            enabled: false,
            map: 45,
            strength: 70,
            angle: 0,
            colors: [[10, 192, 230], [151, 92, 250]],
            pattern: Pattern::Waves,
        }
    }
}

fn quad(mesh: &mut egui::Mesh, i: usize, j: usize, stride: usize) {
    if i > 0 && j > 0 {
        let k = (j * stride + i) as u32;
        let up = k - stride as u32;
        mesh.add_triangle(up - 1, up, k);
        mesh.add_triangle(up - 1, k, k - 1);
    }
}

impl Background {
    pub fn parse(text: &str) -> Option<Self> {
        toml::from_str::<Self>(text)
            .ok()
            .filter(|bg| bg.map <= 100 && bg.strength <= 100 && bg.angle <= 360)
    }

    pub fn save_to(self, path: &Path) -> Result<(), String> {
        let text = toml::to_string(&self).map_err(|e| e.to_string())?;
        as_settings::write_private_atomic(path, &text).map_err(|e| e.to_string())
    }

    pub fn map_only(self) -> bool {
        self.map == 100
    }

    pub fn visual_eq(self, other: Self) -> bool {
        self.map == other.map
            && self.strength == other.strength
            && self.angle == other.angle
            && self.colors == other.colors
            && self.pattern == other.pattern
    }

    fn color(self, x: f32, y: f32) -> Color32 {
        let (s, c) = f32::from(self.angle).to_radians().sin_cos();
        let (x, y) = (x - 0.5, y - 0.5);
        let (x, y) = (0.5 + x * c - y * s, 0.5 + x * s + y * c);
        let (a, b) = match self.pattern {
            Pattern::Waves => {
                // A broad coloured falloff and a narrower band of light.
                let band =
                    |d: f32| 0.15 + 0.54 * (-d.abs() * 5.).exp() + 0.45 * (-d.abs() * 48.).exp();
                (
                    band(y - 0.64 + 0.38 * (x * 4.3 + 0.45).sin() + 0.26 * x),
                    band(y - 0.94 + 0.27 * (x * 5.7 + 1.6).cos() + 0.82 * x),
                )
            }
            Pattern::Linear => {
                let t = (0.5 + 0.72 * (x - 0.5) + 0.28 * (y - 0.5)).clamp(0., 1.);
                (0.75 * (1. - t), 0.75 * t)
            }
            Pattern::Soft => {
                let t = x + 0.66 * y + 0.10 * (5. * y + 3. * x).sin();
                let glow = |d: f32| (-d * d).exp();
                (
                    0.10 + 0.70 * (glow((t - 0.39) / 0.22) + glow((t - 1.42) / 0.21)),
                    0.12 + 0.82 * glow((t - 0.93) / 0.19),
                )
            }
        };
        let [first, second] = self.colors;
        let channel = |i: usize, base: f32| {
            let v = f32::from(first[i]) * a + f32::from(second[i]) * b;
            (base + v * f32::from(self.strength) / 100.) as u8
        };
        Color32::from_rgb(channel(0, 9.), channel(1, 17.), channel(2, 38.))
    }

    // Keep the entire pattern visible even when the map hides most of it.
    fn swatch_height(self, ui: &mut Ui, height: f32) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::hover());
        let mut mesh = egui::Mesh::default();
        for j in 0..=20 {
            for i in 0..=60 {
                let uv = vec2(i as f32 / 60., j as f32 / 20.);
                mesh.colored_vertex(rect.min + uv * rect.size(), self.color(uv.x, uv.y));
                quad(&mut mesh, i, j, 61);
            }
        }
        ui.painter().add(Shape::mesh(mesh));
    }

    fn swatch(self, ui: &mut Ui) {
        self.swatch_height(ui, 52.);
    }

    /// Compact Liquid Glass controls sized to fit inside AirScout's Options → General column.
    pub fn controls_compact(&mut self, ui: &mut Ui) -> bool {
        let before = *self;
        let inner_w = (ui.available_width() - 4.).max(120.);
        ui.set_max_width(inner_w);
        ui.spacing_mut().item_spacing = vec2(4., 5.);
        ui.spacing_mut().slider_width = (inner_w - 98.).max(44.);
        ui.strong("Liquid Glass");
        self.swatch_height(ui, 28.);
        let w = ((inner_w - 8.) / 3.).max(42.);
        ui.horizontal(|ui| {
            for (title, value) in [("Grad", 0), ("Blend", 45), ("Map", 100)] {
                if ui
                    .add_sized([w, 22.], egui::Button::selectable(self.map == value, title))
                    .clicked()
                {
                    self.map = value;
                }
            }
        });
        ui.add(
            egui::Slider::new(&mut self.map, 0..=100)
                .suffix("%")
                .text("Map"),
        );
        ui.horizontal(|ui| {
            for (pattern, label) in [
                (Pattern::Waves, "Waves"),
                (Pattern::Linear, "Linear"),
                (Pattern::Soft, "Soft"),
            ] {
                if ui
                    .add_sized(
                        [w, 22.],
                        egui::Button::selectable(self.pattern == pattern, label),
                    )
                    .clicked()
                {
                    self.pattern = pattern;
                }
            }
        });
        ui.horizontal(|ui| {
            for (color, label) in self.colors.iter_mut().zip(["1st", "2nd"]) {
                let button = ui.color_edit_button_srgb(color);
                button.labelled_by(ui.label(label).id);
            }
        });
        ui.add(
            egui::Slider::new(&mut self.strength, 0..=100)
                .suffix("%")
                .text("Intensity"),
        );
        ui.add(
            egui::Slider::new(&mut self.angle, 0..=360)
                .suffix("°")
                .text("Angle"),
        );
        if ui.button("Reset glass").clicked() {
            let enabled = self.enabled;
            *self = Background {
                enabled,
                ..Background::default()
            };
        }
        let changed = *self != before;
        if changed {
            ui.ctx().request_repaint();
        }
        changed
    }

    /// Full-surface opaque gradient mesh for windows without an underlying map (e.g. PlaneServer).
    pub fn full_layer(self, surface: Rect) -> Shape {
        let mut mesh = egui::Mesh::default();
        let cols = 64usize;
        let rows = 40usize;
        mesh.reserve_vertices((cols + 1) * (rows + 1));
        mesh.reserve_triangles(2 * cols * rows);
        for j in 0..=rows {
            for i in 0..=cols {
                let uv = vec2(i as f32 / cols as f32, j as f32 / rows as f32);
                let p = surface.min + uv * surface.size();
                mesh.colored_vertex(p, self.color(uv.x, uv.y));
                quad(&mut mesh, i, j, cols + 1);
            }
        }
        Shape::mesh(mesh)
    }

    /// The same colours feed the glass shader and the exposed gaps between
    /// panels. Insert vertices at each map edge to keep its interior untouched.
    pub fn layers(self, surface: Rect, map: Rect) -> [Shape; 2] {
        let axis = |min: f32, max: f32, lo: f32, hi: f32| {
            let mut v: Vec<_> = (0..=96)
                .map(|i| egui::lerp(min..=max, i as f32 / 96.))
                .collect();
            v.extend([(lo - 9.).max(min), lo, hi, (hi + 9.).min(max)]);
            v.sort_by(f32::total_cmp);
            v.dedup();
            v
        };
        let xs = axis(surface.left(), surface.right(), map.left(), map.right());
        let ys = axis(surface.top(), surface.bottom(), map.top(), map.bottom());
        let mut meshes = [egui::Mesh::default(), egui::Mesh::default()];
        for mesh in &mut meshes {
            mesh.reserve_vertices(xs.len() * ys.len());
            mesh.reserve_triangles(2 * (xs.len() - 1) * (ys.len() - 1));
        }
        let mix = 1. - f32::from(self.map) / 100.;
        for (j, &y) in ys.iter().enumerate() {
            for (i, &x) in xs.iter().enumerate() {
                let p = pos2(x, y);
                let uv = (p - surface.min) / surface.size();
                let rgb = self.color(uv.x, uv.y);
                let edge = (map.distance_to_pos(p) / 9.).min(1.);
                meshes[0].colored_vertex(p, rgb.gamma_multiply(mix));
                meshes[1].colored_vertex(p, rgb.gamma_multiply(mix * edge));
                quad(&mut meshes[0], i, j, xs.len());
                // Both map edges are on the grid, so we can skip fully transparent cells.
                if !map.contains(p) || x == map.left() || y == map.top() {
                    quad(&mut meshes[1], i, j, xs.len());
                }
            }
        }
        meshes.map(Shape::mesh)
    }
}

#[derive(Default)]
pub struct Editor {
    pub background: Background,
    path: Option<PathBuf>,
    open: bool,
    message: Option<Result<(), String>>,
}

impl Editor {
    pub fn default_path() -> PathBuf {
        as_settings::Settings::default_path().with_file_name("glass-background.toml")
    }

    pub fn load() -> Self {
        Self::load_from(Self::default_path())
    }

    pub fn load_from(path: PathBuf) -> Self {
        let mut editor = Self {
            path: Some(path.clone()),
            ..Self::default()
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => match Background::parse(&text) {
                Some(bg) => editor.background = bg,
                None => {
                    editor.message =
                        Some(Err("Invalid background settings. Using defaults.".into()))
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => editor.message = Some(Err(e.to_string())),
        }
        editor
    }

    /// Persist a Classic ↔ Liquid Glass switch when backed by a config path.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.background.enabled = enabled;
        self.save_if_backed();
    }

    /// Persist the current background settings when backed by a config path.
    pub fn save_if_backed(&self) {
        if let Some(path) = &self.path {
            let _ = self.background.save_to(path);
        }
    }

    /// Inline controls for embedding inside an app's own Options / General tab.
    pub fn controls_inline(&mut self, ui: &mut Ui, has_map: bool) {
        let width = ui.available_width().min(320.);
        ui.allocate_ui_with_layout(
            vec2(width, 0.),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(width);
                self.controls_body(ui, has_map);
            },
        );
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open_dialog(&mut self) {
        self.open = true;
    }

    pub fn menu(&mut self, ui: &mut Ui) {
        if ui.button("Glass background…").clicked() {
            self.open = true;
            ui.close();
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        self.show_inner(ctx, true);
    }

    pub fn show_gradient_only(&mut self, ctx: &egui::Context) {
        self.show_inner(ctx, false);
    }

    fn show_inner(&mut self, ctx: &egui::Context, has_map: bool) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        crate::popup::show_glass_window(
            ctx,
            "glass_background_window",
            "Glass background",
            &mut open,
            pos2(46., 82.),
            296.,
            |ui| self.controls_body(ui, has_map),
        );
        self.open = open;
    }

    fn controls_body(&mut self, ui: &mut Ui, has_map: bool) {
        let bg = &mut self.background;
        let before = *bg;
        ui.spacing_mut().item_spacing = vec2(8., 8.);
        ui.spacing_mut().interact_size.y = 24.;
        if has_map {
            ui.label("Background behind the controls");
            ui.horizontal(|ui| {
                for (title, value) in [("Gradient", 0), ("Blend", 45), ("Map", 100)] {
                    if ui
                        .add_sized([92., 26.], egui::Button::selectable(bg.map == value, title))
                        .clicked()
                    {
                        bg.map = value;
                    }
                }
            });
            ui.spacing_mut().slider_width = 130.;
            ui.add(
                egui::Slider::new(&mut bg.map, 0..=100)
                    .suffix("%")
                    .text("Map visibility"),
            );
            ui.separator();
        } else {
            ui.label("Backdrop behind the glass panels");
            ui.spacing_mut().slider_width = 130.;
        }
        bg.swatch(ui);
        ui.horizontal(|ui| {
            for (pattern, label) in [
                (Pattern::Waves, "Waves"),
                (Pattern::Linear, "Linear"),
                (Pattern::Soft, "Soft"),
            ] {
                if ui
                    .add_sized(
                        [92., 26.],
                        egui::Button::selectable(bg.pattern == pattern, label),
                    )
                    .clicked()
                {
                    bg.pattern = pattern;
                }
            }
        });
        ui.columns(2, |cols| {
            for ((ui, color), label) in cols
                .iter_mut()
                .zip(&mut bg.colors)
                .zip(["First colour", "Second colour"])
            {
                ui.horizontal(|ui| {
                    let button = ui.color_edit_button_srgb(color);
                    button.labelled_by(ui.label(label).id);
                });
            }
        });
        ui.add(
            egui::Slider::new(&mut bg.strength, 0..=100)
                .suffix("%")
                .text("Intensity"),
        );
        ui.add(
            egui::Slider::new(&mut bg.angle, 0..=360)
                .suffix("°")
                .text("Angle"),
        );
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Reset").clicked() {
                let enabled = bg.enabled;
                *bg = Background {
                    enabled,
                    ..Background::default()
                };
            }
            if *bg != before {
                self.message = None;
                ui.ctx().request_repaint();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button("Save as default")
                    .on_hover_text("Use for all AirScout-RS apps at startup")
                    .clicked()
                {
                    let path = self.path.clone().unwrap_or_else(Self::default_path);
                    self.message = Some(bg.save_to(&path));
                }
            });
        });
        if let Some(result) = &self.message {
            match result {
                Ok(()) => {
                    ui.label("Saved for all AirScout-RS apps.");
                }
                Err(e) => {
                    ui.colored_label(Color32::LIGHT_RED, e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_settings_round_trip_and_reject_invalid_values() {
        let custom = Background {
            enabled: true,
            pattern: Pattern::Soft,
            map: 32,
            strength: 91,
            angle: 117,
            colors: [[255, 85, 80], [42, 0, 77]],
        };
        let parse = |bg| Background::parse(&toml::to_string(&bg).unwrap());
        assert_eq!(parse(custom), Some(custom));
        // Older files without `enabled` default to Classic (`enabled = false`).
        let legacy = "map = 45\nstrength = 70\nangle = 0\ncolors = [[10, 192, 230], [151, 92, 250]]\npattern = \"Waves\"\n";
        assert_eq!(Background::parse(legacy), Some(Background::default()));
        assert_eq!(
            parse(Background {
                angle: 361,
                ..custom
            }),
            None
        );
        assert_eq!(
            parse(Background {
                strength: 101,
                ..custom
            }),
            None
        );
        assert_eq!(parse(Background { map: 101, ..custom }), None);
        assert_eq!(Background::parse("map = 42"), None);
    }

    #[test]
    fn linear_gradient_turns_with_the_angle() {
        let bg = Background {
            pattern: Pattern::Linear,
            strength: 100,
            colors: [[200, 0, 0], [0, 200, 0]],
            ..Background::default()
        };
        let reversed = Background { angle: 180, ..bg };
        assert!(bg.color(0., 0.).r() > bg.color(1., 1.).r());
        assert!(reversed.color(0., 0.).g() > reversed.color(1., 1.).g());
    }

    #[test]
    fn gradient_stays_outside_the_working_map() {
        let surface = Rect::from_min_size(pos2(0., 12.), vec2(920., 648.));
        let map = Rect::from_min_max(pos2(11., 81.), pos2(719., 503.));
        for (visibility, alpha) in [(0, 255), (45, 140), (100, 0)] {
            let bg = Background {
                map: visibility,
                ..Background::default()
            };
            assert_eq!(bg.map_only(), visibility == 100);
            let [Shape::Mesh(glass), Shape::Mesh(gaps)] = bg.layers(surface, map) else {
                panic!("expected gradient meshes")
            };
            for mesh in [&glass, &gaps] {
                assert!(mesh.is_valid());
                assert_eq!(mesh.calc_bounds(), surface);
                assert_eq!(mesh.vertices[0].color.a(), alpha);
            }
            assert!(glass.vertices.iter().all(|v| v.color.a() == alpha));
            assert!(gaps
                .vertices
                .iter()
                .filter(|v| map.contains(v.pos))
                .all(|v| v.color.a() == 0));
            for tri in gaps.indices.as_chunks::<3>().0 {
                let mut bounds = Rect::NOTHING;
                for &index in tri {
                    bounds.extend_with(gaps.vertices[index as usize].pos);
                }
                assert!(!bounds.intersects(map.shrink(0.01)));
            }
        }
    }

    #[test]
    fn full_layer_covers_non_map_surface() {
        let surface = Rect::from_min_size(pos2(0., 0.), vec2(640., 480.));
        let Shape::Mesh(mesh) = Background::default().full_layer(surface) else {
            panic!("expected gradient mesh");
        };
        assert!(mesh.is_valid());
        assert_eq!(mesh.calc_bounds(), surface);
        assert!(mesh.vertices.iter().all(|v| v.color.a() == 255));
    }

    #[test]
    fn editor_persists_enabled_toggle_to_custom_path() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("glass-background.toml");
        let mut editor = Editor::load_from(path.clone());
        assert!(!editor.background.enabled);
        editor.set_enabled(true);
        let reloaded = Editor::load_from(path);
        assert!(reloaded.background.enabled);
    }
}
