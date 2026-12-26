//! Reuse the map's GPU textures (or a standalone gradient backdrop) in egui_glass.
//! The twin never runs a second map widget, handles input, or downloads tiles.
use crate::backdrop::Background;
use crate::style::{CANVAS, PANEL, RULE};
use eframe::{
    egui::{self, Color32, Rect, Shape, TextureId, Ui},
    egui_wgpu::RenderState,
};
use egui_glass::{GlassStyle, LiveBackdrop, LiveBackdropQuality};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

struct Layers {
    surface: Rect,
    map: Rect,
    settings: Background,
    shapes: [Shape; 2],
}

struct FullLayer {
    surface: Rect,
    settings: Background,
    shape: Shape,
}

pub struct MapGlass {
    rs: RenderState,
    live: LiveBackdrop,
    mirrored: HashMap<TextureId, TextureId>,
    layers: Option<Layers>,
    full_layer: Option<FullLayer>,
}

impl MapGlass {
    pub fn try_new(cc: &eframe::CreationContext<'_>) -> Option<Self> {
        let rs = cc.wgpu_render_state.as_ref()?;
        egui_glass::init(rs, 1);
        Some(Self {
            rs: rs.clone(),
            live: LiveBackdrop::new(rs, None),
            mirrored: HashMap::new(),
            layers: None,
            full_layer: None,
        })
    }

    // Managed images are uploaded by eframe after layout. New tiles appear in
    // the reflection on the following frame. Only views of visible textures
    // are retained, and their GPU storage is shared with the main renderer.
    fn mirror(&mut self, id: TextureId) -> Option<TextureId> {
        if let Some(&native) = self.mirrored.get(&id) {
            return Some(native);
        }
        let view = self
            .rs
            .renderer
            .read()
            .texture(&id)?
            .texture
            .as_ref()?
            .create_view(&Default::default());
        let native = egui_glass::register_native_texture(&self.rs, &view);
        self.mirrored.insert(id, native);
        Some(native)
    }

    pub fn backdrop(
        &mut self,
        ui: &mut Ui,
        surface: Rect,
        map: Rect,
        shapes: Vec<Shape>,
        settings: Background,
    ) {
        let mut used = HashSet::new();
        let mut page = Vec::with_capacity(shapes.len());
        for mut shape in shapes {
            if let Shape::Mesh(mesh) = &mut shape {
                let id = mesh.texture_id;
                if id != TextureId::default() {
                    used.insert(id);
                    let Some(native) = self.mirror(id) else {
                        ui.request_repaint();
                        continue;
                    };
                    Arc::make_mut(mesh).texture_id = native;
                }
            }
            page.push(shape);
        }
        self.mirrored.retain(|id, native| {
            if used.contains(id) {
                return true;
            }
            egui_glass::free_native_texture_id(&self.rs, native);
            false
        });
        if !settings.map_only() {
            if self.layers.as_ref().is_none_or(|l| {
                l.surface != surface || l.map != map || !l.settings.visual_eq(settings)
            }) {
                self.layers = Some(Layers {
                    surface,
                    map,
                    settings,
                    shapes: settings.layers(surface, map),
                });
            }
            if let Some(layers) = &self.layers {
                page.push(layers.shapes[0].clone());
                ui.painter().add(layers.shapes[1].clone());
            }
        }
        let original = ui.ctx().clone();
        self.live
            .run_with_quality(ui, CANVAS, LiveBackdropQuality::Performance, |twin| {
                if twin.ctx() != &original {
                    twin.painter()
                        .with_clip_rect(surface)
                        .extend(page.iter().cloned());
                }
            });
    }

    /// Paint a standalone gradient backdrop (for windows without a map, such as PlaneServer)
    /// and feed the same mesh into the live glass blur/refraction pyramid.
    pub fn gradient_backdrop(&mut self, ui: &mut Ui, surface: Rect, settings: Background) {
        if self
            .full_layer
            .as_ref()
            .is_none_or(|l| l.surface != surface || !l.settings.visual_eq(settings))
        {
            self.full_layer = Some(FullLayer {
                surface,
                settings,
                shape: settings.full_layer(surface),
            });
        }
        let Some(layer) = &self.full_layer else {
            return;
        };
        let shape = layer.shape.clone();
        ui.painter().add(shape.clone());
        let original = ui.ctx().clone();
        self.live
            .run_with_quality(ui, CANVAS, LiveBackdropQuality::Performance, |twin| {
                if twin.ctx() != &original {
                    twin.painter().with_clip_rect(surface).add(shape.clone());
                }
            });
    }
}

pub fn map_shapes(
    ui: &mut Ui,
    surface: Rect,
    visible: Rect,
    draw_map: impl FnOnce(&mut Ui),
) -> Vec<Shape> {
    // Walkers projects around the rectangle center. Extend both sides
    // equally so that auto-fit stays centered in the clear area.
    let extra = (surface.max - visible.max).max(visible.min - surface.min);
    let mut canvas = ui.new_child(egui::UiBuilder::new().max_rect(visible.expand2(extra)));
    canvas.shrink_clip_rect(visible);
    let layer = ui.layer_id();
    let start = ui.painter().add(Shape::Noop);
    draw_map(&mut canvas);
    // Keep hit-testing, scroll and fit within the unobstructed area. Only
    // the painted map extends under the floating controls.
    let include_center = crate::popup::needs_center_backdrop(ui.ctx());
    if !include_center {
        crate::popup::mark_center_skipped(ui.ctx());
    }
    ui.ctx().graphics_mut(|layers| {
        let mut shapes = Vec::new();
        if let Some(list) = layers.get_mut(layer) {
            for i in start.0 + 1..list.next_idx().0 {
                list.mutate_shape(egui::layers::ShapeIdx(i), |entry| {
                    if entry.clip_rect != visible {
                        return;
                    }
                    // Fonts belong to the main egui atlas. Leave text out
                    // of the blurred pass, including tooltips and controls.
                    let mirror = match &entry.shape {
                        Shape::Mesh(_)
                        | Shape::LineSegment { .. }
                        | Shape::Path(_)
                        | Shape::Circle(_) => true,
                        Shape::Rect(r) if r.fill_texture_id() == TextureId::default() => true,
                        Shape::Text(_) => false,
                        _ => return,
                    };
                    entry.clip_rect = surface;
                    if mirror {
                        let bounds = entry.shape.visual_bounding_rect();
                        if bounds.intersects(surface)
                            && (include_center || !visible.shrink(36.).contains_rect(bounds))
                        {
                            shapes.push(entry.shape.clone());
                        }
                    }
                });
            }
        }
        shapes
    })
}

#[derive(Clone, Copy)]
pub enum Material {
    DarkMap,
    LightMap,
    Gradient,
    Solid,
}

impl Material {
    pub fn for_map(dark: Option<bool>) -> Self {
        match dark {
            Some(true) => Self::DarkMap,
            Some(false) => Self::LightMap,
            None => Self::Solid,
        }
    }

    pub fn for_gradient(has_gpu: bool) -> Self {
        if has_gpu {
            Self::Gradient
        } else {
            Self::Solid
        }
    }

    pub fn toolbar(self, ui: &Ui, rect: Rect) {
        self.paint(ui, rect, true);
    }

    pub fn panel(self, ui: &Ui, rect: Rect) {
        self.paint(ui, rect, false);
    }

    /// Slim frosted Liquid Glass strip (e.g. AirScout's bottom status bar).
    pub fn strip(self, ui: &Ui, rect: Rect) {
        let tint = match self {
            Self::Solid => {
                ui.painter().rect_filled(rect, 11., PANEL);
                return;
            }
            Self::LightMap => 212,
            Self::DarkMap => 168,
            Self::Gradient => 164,
        };
        egui_glass::paint_glass(
            ui,
            rect,
            &GlassStyle {
                corner_radius: 11.,
                refraction: 18.,
                edge_width: 8.,
                blur: 9.,
                saturation: 1.30,
                brightness: 1.15,
                chromatic: 0.,
                tint: Color32::from_rgba_unmultiplied(20, 31, 44, tint),
                border: 0.50,
                specular: 0.78,
                shadow: 0.30,
                shadow_radius: 10.,
                ..GlassStyle::dark()
            },
        );
    }

    /// Build a Liquid Glass shape for dropdown menus, ComboBoxes, color pickers, and tooltips.
    pub fn menu_shape(self, ui: &Ui, rect: Rect, opacity: f32) -> Shape {
        let tint = match self {
            Self::Solid => {
                return Shape::Rect(egui::epaint::RectShape::new(
                    rect,
                    egui::CornerRadius::same(12),
                    PANEL.gamma_multiply(opacity),
                    egui::Stroke::new(1., RULE.gamma_multiply(opacity)),
                    egui::StrokeKind::Inside,
                ));
            }
            Self::LightMap => 218,
            Self::DarkMap => 192,
            Self::Gradient => 186,
        };
        let style = GlassStyle {
            corner_radius: 12.,
            refraction: 22.,
            edge_width: 11.,
            blur: 13.,
            saturation: 1.32,
            brightness: 1.18,
            chromatic: 0.,
            tint: Color32::from_rgba_unmultiplied(19, 30, 43, tint),
            border: 0.56,
            specular: 0.88,
            shadow: 0.45,
            shadow_radius: 14.,
            ..GlassStyle::dark()
        };
        egui_glass::glass_shape_with_opacity(ui, rect, &style, opacity)
    }

    /// Build a Liquid Glass shape sized for a floating popup or modal dialog.
    /// Placed into a `Shape::Noop` slot behind the dialog's controls.
    pub fn popup_shape(self, ui: &Ui, rect: Rect) -> Shape {
        let tint = match self {
            Self::Solid => {
                return Shape::Rect(egui::epaint::RectShape::new(
                    rect,
                    egui::CornerRadius::same(18),
                    PANEL,
                    egui::Stroke::new(1., RULE),
                    egui::StrokeKind::Inside,
                ));
            }
            Self::LightMap => 210,
            Self::DarkMap => 172,
            Self::Gradient => 164,
        };
        let style = GlassStyle {
            corner_radius: 18.,
            refraction: 28.,
            edge_width: 14.,
            blur: 14.,
            saturation: 1.32,
            brightness: 1.18,
            chromatic: 0.,
            tint: Color32::from_rgba_unmultiplied(20, 31, 44, tint),
            border: 0.58,
            specular: 0.90,
            shadow: 0.48,
            shadow_radius: 18.,
            ..GlassStyle::dark()
        };
        egui_glass::glass_shape(ui, rect, &style)
    }

    fn paint(self, ui: &Ui, rect: Rect, toolbar: bool) {
        let tint = match self {
            Self::Solid => {
                ui.painter().rect_filled(rect, 18., PANEL);
                return;
            }
            Self::LightMap => 204,
            Self::DarkMap if toolbar => 128,
            Self::DarkMap => 142,
            Self::Gradient if toolbar => 116,
            Self::Gradient => 148,
        };
        egui_glass::paint_glass(
            ui,
            rect,
            &GlassStyle {
                corner_radius: if toolbar { 21. } else { 18. },
                refraction: 26.,
                edge_width: 13.,
                blur: if toolbar { 6. } else { 10. },
                saturation: 1.35,
                brightness: 1.22,
                chromatic: 0.,
                tint: Color32::from_rgba_unmultiplied(25, 37, 51, tint),
                border: 0.53,
                specular: 0.85,
                shadow: 0.38,
                shadow_radius: 12.,
                ..GlassStyle::dark()
            },
        );
    }
}
