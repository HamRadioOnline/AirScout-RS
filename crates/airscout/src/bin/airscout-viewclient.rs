//! Remote display for an AirScout web server (Classic and Liquid Glass layouts).
#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]

use airscout::viewclient::View;
use as_glass::backdrop::Editor;
use as_glass::live::{map_shapes, MapGlass, Material};
use as_glass::style::{
    background, brand_with_icon, classic_button, pane, toolbar_row, ACCENT, CANVAS, INK, MUTED,
};
use eframe::egui::{self, vec2, Rect, RichText, Ui};

const APP_ICON: &[u8] = include_bytes!("../../assets/app-icon.rgba");

struct ViewClientApp {
    view: View,
    glass: bool,
    material: Option<MapGlass>,
    editor: Editor,
}

impl ViewClientApp {
    fn new(cc: &eframe::CreationContext<'_>, cli_override: Option<bool>) -> Self {
        let editor = Editor::load();
        let glass = as_glass::initial_glass(editor.background.enabled, cli_override);
        Self {
            view: View::new(&cc.egui_ctx),
            glass,
            material: MapGlass::try_new(cc),
            editor,
        }
    }

    fn set_glass(&mut self, enabled: bool) {
        self.glass = enabled;
        self.editor.set_enabled(enabled);
    }

    fn draw(&mut self, ui: &mut Ui) {
        as_glass::style::sync_context_style(ui.ctx(), self.glass);
        if !self.glass {
            as_glass::popup::set_active(ui.ctx(), None);
            let mut enable_glass = false;
            self.view.classic_ui_with_toggle(ui, || enable_glass = true);
            if enable_glass {
                self.set_glass(true);
            }
            return;
        }
        self.view.poll(ui);
        let full = ui.max_rect();
        background(ui, full);
        let style = ui.style_mut();
        style.spacing.button_padding = vec2(11., 5.);
        style.spacing.item_spacing = vec2(7., 6.);
        style.spacing.interact_size.y = 26.;
        let pad = if full.width() < 860. { 6. } else { 12. };
        let outer = full.shrink(pad);
        let (header, mut body) = outer.split_top_bottom_at_y(outer.top() + 46.);
        body.set_top(header.bottom() + pad);
        let (side, mut map) = body.split_left_right_at_x(body.left() + 294.);
        map.set_left(side.right() + pad);
        let lower = self.view.has_profile().then(|| {
            let mut profile = map;
            profile.set_top(map.bottom() - (map.height() * 0.32).clamp(156., 295.));
            map.set_bottom(profile.top() - pad);
            profile
        });
        if self.editor.is_open() {
            as_glass::popup::request_center_backdrop(ui.ctx());
        }
        let glass = if self.view.has_data() {
            let shapes = map_shapes(ui, full, map, |ui| self.view.map_ui(ui));
            match self.material.as_mut() {
                Some(material) => {
                    material.backdrop(ui, full, map, shapes, self.editor.background);
                    Material::for_map(Some(false))
                }
                None => Material::Solid,
            }
        } else {
            match self.material.as_mut() {
                Some(material) => {
                    material.gradient_backdrop(ui, full, self.editor.background);
                    Material::for_gradient(true)
                }
                None => {
                    ui.painter().add(self.editor.background.full_layer(full));
                    Material::Solid
                }
            }
        };
        as_glass::popup::set_active(ui.ctx(), Some(glass));
        glass.toolbar(ui, header);
        let mut bar = toolbar_row(ui, header);
        brand_with_icon(&mut bar, "airscout-icon", "AirScout", APP_ICON);
        bar.label(RichText::new("ViewClient").size(16.).color(INK));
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
            if self.view.live() {
                ui.label(RichText::new("Live").color(ACCENT));
            }
        });
        glass.panel(ui, side);
        pane(ui, side, 14., |ui| self.view.sidebar(ui));
        if !self.view.has_data() {
            let card = Rect::from_center_size(
                map.center(),
                vec2((map.width() - 48.).clamp(260., 400.), 112.),
            );
            glass.panel(ui, card);
            pane(ui, card, 18., |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(6.);
                    ui.label(
                        RichText::new(if self.view.is_busy() {
                            "Connecting to AirScout web server…"
                        } else {
                            "Connect to an AirScout web server"
                        })
                        .size(16.)
                        .strong()
                        .color(INK),
                    );
                    ui.add_space(6.);
                    ui.label(
                        RichText::new(
                            "Enable the web server in AirScout (default port 9880), then press Connect.",
                        )
                        .color(MUTED),
                    );
                });
            });
        }
        self.editor.show(ui.ctx());
        if let Some(profile) = lower {
            glass.panel(ui, profile);
            pane(ui, profile, 15., |ui| {
                ui.visuals_mut().extreme_bg_color =
                    egui::Color32::from_rgba_unmultiplied(12, 18, 26, 130);
                self.view.profile_ui(ui);
            });
        }
        as_glass::popup::glassify_popups(ui, glass);
        if disable_glass {
            self.set_glass(false);
        }
    }
}

impl eframe::App for ViewClientApp {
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
    airscout::companion::run("AirScout ViewClient", |cc, appearance| {
        Box::new(ViewClientApp::new(cc, appearance))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{kittest::Queryable, Harness};

    #[test]
    fn viewclient_defaults_to_classic_and_toggles_glass_with_background_editor() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let app = ViewClientApp {
            view: View::new(&egui::Context::default()),
            glass: false,
            material: None,
            editor: Editor::default(),
        };
        let mut h = Harness::builder()
            .with_size(vec2(1024., 760.))
            .build_ui_state(|ui, app: &mut ViewClientApp| app.draw(ui), app);
        // The view connects on its first frame, and its spinner repaints until the request
        // ends (a refused connection takes seconds on Windows). Pause drops the request.
        h.get_by_label("Pause").click();
        h.run();
        assert!(!h.state().glass);
        h.get_by_label("Liquid Glass").click();
        h.run();
        assert!(h.state().glass);
        let initial = h.state().editor.background;
        for label in ["View", "Glass background…", "Gradient", "Soft"] {
            h.get_by_label(label).click();
            h.run();
        }
        assert_ne!(h.state().editor.background, initial);
        h.get_by_label("Classic").click();
        h.run();
        assert!(!h.state().glass);
    }
}
