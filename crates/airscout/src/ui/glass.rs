//! Liquid Glass layout for the AirScout desktop application.
use crate::app::{AppState, BottomTab, MapTab};
use crate::ui::{self, glass_controls, Maps};
use as_glass::backdrop::Editor;
use as_glass::live::{map_shapes, MapGlass, Material};
use as_glass::style::{
    background, brand_with_icon, child, classic_button, row, tab, toolbar_row, ACCENT, INK,
};
use eframe::egui::{self, vec2, Color32, Rect, RichText, Ui};

const APP_ICON: &[u8] = include_bytes!("../../assets/app-icon.rgba");

/// Appearance controller wrapping Classic and Liquid Glass desktop layouts.
/// Keeps the glass splitters independent of the saved classic dimensions.
#[derive(Default)]
pub struct GlassDesktop {
    pub glass: bool,
    material: Option<MapGlass>,
    pub editor: Editor,
    options_snapshot: Option<as_glass::backdrop::Background>,
    side_width: Option<f32>,
    lower_height: Option<f32>,
    map_size: Option<egui::Vec2>,
}

impl GlassDesktop {
    pub fn new(cc: &eframe::CreationContext<'_>, cli_override: Option<bool>) -> Self {
        let editor = Editor::load();
        let glass = as_glass::initial_glass(editor.background.enabled, cli_override);
        Self {
            glass,
            material: MapGlass::try_new(cc),
            editor,
            ..Default::default()
        }
    }

    pub fn is_glass(&self) -> bool {
        self.glass
    }

    fn set_glass(&mut self, enabled: bool) {
        self.glass = enabled;
        self.editor.set_enabled(enabled);
    }

    pub fn show(&mut self, ui: &mut Ui, state: &mut AppState, maps: &mut Maps) {
        let full = ui.ctx().viewport_rect();
        as_glass::style::sync_context_style(ui.ctx(), self.glass);
        if !self.glass {
            as_glass::popup::set_active(ui.ctx(), None);
            let mut enable_glass = false;
            ui::show_with_view(ui, state, maps, |ui| {
                ui.separator();
                if ui.button("Liquid Glass").clicked() {
                    enable_glass = true;
                    ui.close();
                }
            });
            if enable_glass {
                self.set_glass(true);
            }
            return;
        }
        let dark_map = ui.ctx().theme() == egui::Theme::Dark;
        background(ui, full);
        let pad = if full.width() < 860. || full.height() < 680. {
            6.
        } else {
            12.
        };
        let (above_footer, footer) = full.split_top_bottom_at_y(full.bottom() - 28.);
        let surface = full;
        let outer = above_footer.shrink(pad);
        // Inline station labels need room for the complete locator and dropdown.
        let width = if outer.height() < 617. { 214. } else { 182. };
        let mut side_width = self.side_width.unwrap_or(width);
        let (work, side) = split(ui, outer, true, &mut side_width, width, 490.);
        let (header, mut map) = work.split_top_bottom_at_y(work.top() + 40.);
        map.set_top(header.bottom() + pad);
        if side_width != self.side_width.unwrap_or(width) {
            self.side_width = Some(side_width);
        }
        let mut lower = None;
        if !state.lower_panel_collapsed() {
            // Reserve the navigation strip, giving unused plot space back to the map.
            let empty = state.bottom_tab == BottomTab::Profile
                && state.single_path().is_none()
                && !state.is_playing();
            let previous = self.lower_height.unwrap_or(map.height() * 0.31);
            let mut height = previous;
            let (top, bottom) = if empty {
                map.split_top_bottom_at_y(map.bottom() - 40.)
            } else {
                split(ui, map, false, &mut height, 155., 165.)
            };
            if height != previous {
                self.lower_height = Some(height);
            }
            map = top;
            lower = Some(bottom);
        }
        if self.map_size.replace(map.size()) != Some(map.size())
            && state.settings.gui.map_auto_center
        {
            maps.main.request_fit();
        }
        if self.editor.is_open()
            || state.options_dlg.is_some()
            || state.watchlist_dlg.is_some()
            || state.obstructions_dlg.is_some()
            || state.set_time_dlg.is_some()
            || state.horizon_dlg.is_some()
        {
            as_glass::popup::request_center_backdrop(ui.ctx());
        }
        let glass = if state.map_tab == MapTab::Map {
            let shapes = map_shapes(ui, surface, map, |canvas| {
                canvas.visuals_mut().dark_mode = dark_map;
                canvas.visuals_mut().widgets.inactive.weak_bg_fill =
                    Color32::from_rgba_unmultiplied(13, 27, 42, 224);
                maps.main.show_in(canvas, state, map);
            });
            let dark = self.material.as_mut().map(|material| {
                material.backdrop(ui, surface, map, shapes, self.editor.background);
                maps.main.tiles_dark(ui)
            });
            Material::for_map(dark)
        } else {
            let glass = match self.material.as_mut() {
                Some(material) => {
                    material.gradient_backdrop(ui, surface, self.editor.background);
                    Material::for_gradient(true)
                }
                None => {
                    ui.painter().add(self.editor.background.full_layer(surface));
                    Material::Solid
                }
            };
            glass.panel(ui, map);
            ui::show_news(
                &mut child(ui, map.shrink(14.)),
                &state.settings.gui.news_url,
            );
            glass
        };
        as_glass::popup::set_active(ui.ctx(), Some(glass));
        glass.toolbar(ui, header);
        self.header(ui, header, state);
        glass.panel(ui, side);
        let mut column = child(ui, side.shrink(8.));
        column.visuals_mut().widgets.noninteractive.bg_stroke.color = Color32::from_white_alpha(48);
        column.visuals_mut().disabled_alpha = 0.84;
        column.spacing_mut().button_padding.x = 7.;
        ui::control::show_adaptive(&mut column, state);
        if let Some(bottom) = lower {
            glass.panel(ui, bottom);
            bottom_panel(&mut child(ui, bottom.shrink2(vec2(7., 2.))), state, maps);
        }
        let footer_bar = footer.shrink2(vec2(pad, 2.));
        glass.strip(ui, footer_bar);
        let strip = footer_bar.shrink2(vec2(10., 0.));
        let mut status = child(ui, strip);
        status.spacing_mut().item_spacing.x = 5.;
        if strip.width() < 920. {
            status.style_mut().override_font_id = Some(egui::FontId::proportional(11.));
            status.spacing_mut().item_spacing.x = 3.;
        }
        ui::status::show(&mut status, state, strip);
        self.editor.show(ui.ctx());
        if state.options_dlg.is_some() && self.options_snapshot.is_none() {
            self.options_snapshot = Some(self.editor.background);
        }
        match ui::show_dialogs_with_glass(ui.ctx(), state, &mut self.editor.background) {
            Some(true) => {
                self.options_snapshot = None;
                self.editor.save_if_backed();
            }
            Some(false) => {
                if let Some(prev) = self.options_snapshot.take() {
                    self.editor.background = prev;
                }
            }
            None if state.options_dlg.is_none() => {
                self.options_snapshot = None;
            }
            None => {}
        }
        as_glass::popup::glassify_popups(ui, glass);
    }

    fn header(&mut self, ui: &mut Ui, rect: Rect, state: &mut AppState) {
        let mut bar = toolbar_row(ui, rect);
        bar.spacing_mut().item_spacing.x = 5.;
        if rect.width() > 655. {
            brand_with_icon(&mut bar, "airscout-icon", "AirScout", APP_ICON);
            bar.add_space(8.);
        }
        let (menu, _) = bar.allocate_exact_size(vec2(89., 24.), egui::Sense::hover());
        let mut disable_glass = false;
        ui::menu_bar_with_view(&mut bar, state, menu, |ui| {
            ui.separator();
            self.editor.menu(ui);
            if ui.button("Classic layout").clicked() {
                disable_glass = true;
                ui.close();
            }
        });
        bar.add_space(8.);
        for (page, name, w) in [
            (MapTab::Map, "Map", 51.),
            (MapTab::News, "Latest News", 96.),
        ] {
            let (r, _) = bar.allocate_exact_size(vec2(w, rect.height()), egui::Sense::hover());
            if tab(ui, r, name, state.map_tab == page, !state.is_playing()) {
                state.set_map_tab(page);
            }
        }
        bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if classic_button(ui) {
                disable_glass = true;
            }
            system_menu(ui, state);
            ui.menu_button("Aircraft", |ui| {
                let height = (ui.ctx().viewport_rect().height() - 110.).min(480.);
                let (area, _) = ui.allocate_exact_size(vec2(300., height), egui::Sense::hover());
                glass_controls::aircraft(&mut child(ui, area), state);
            });
        });
        if disable_glass {
            self.set_glass(false);
        }
    }
}

fn bottom_panel(ui: &mut Ui, state: &mut AppState, maps: &mut Maps) {
    let area = ui.max_rect();
    let (bar, mut content) = area.split_top_bottom_at_y(area.top() + 36.);

    let mut tabs = row(ui, bar.shrink2(vec2(5., 0.)));
    tabs.spacing_mut().item_spacing.x = 3.;
    for (page, label, w) in [
        (BottomTab::Profile, "Path Profile", 93.),
        (BottomTab::Spectrum, "Spectrum", 84.),
        (BottomTab::Analysis, "Analysis", 75.),
        (BottomTab::Planes, "Planes", 64.),
    ] {
        let (r, _) = tabs.allocate_exact_size(vec2(w, bar.height()), egui::Sense::hover());
        if tab(ui, r, label, state.bottom_tab == page, !state.is_playing()) {
            state.set_bottom_tab(page);
        }
    }
    if content.height() < 9. {
        return;
    }
    content = content.shrink2(vec2(9., 7.));
    let ui = &mut child(ui, content);
    if matches!(state.bottom_tab, BottomTab::Profile | BottomTab::Spectrum) {
        ui.visuals_mut().extreme_bg_color = Color32::from_rgba_unmultiplied(12, 18, 26, 130);
    }
    match state.bottom_tab {
        BottomTab::Profile => ui::profile::show(ui, state),
        BottomTab::Spectrum => ui::spectrum::show(ui, state, &mut maps.nearest),
        BottomTab::Analysis => ui::analysis::show(ui, state),
        BottomTab::Planes => ui::planes::show(ui, state),
    }
}

fn system_menu(ui: &mut Ui, state: &AppState) {
    let db_error = state
        .leds
        .iter()
        .any(|(_, s, _)| *s == crate::background::LedState::Error);
    let problem = db_error
        || state.track_status == crate::tracking::TrackStatus::Error
        || state.rot_status == crate::tracking::RotStatus::Error
        || state.cat_status == as_cat::RigStatus::Error;
    let tint = if problem { Color32::LIGHT_RED } else { INK };
    ui.menu_button(RichText::new("System").color(tint), |ui| {
        ui.set_min_width(245.);
        ui.label(format!("Feed · {}", state.feed_status));
        ui.label(format!(
            "{} shown · {} active",
            state.tick.shown.len(),
            state.tick.active.len()
        ));
        if !state.calculations.is_empty() {
            ui.label(&state.calculations);
        }
        ui.separator();
        for (led, status, details) in &state.leds {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(10., 10.), egui::Sense::hover());
                ui.painter()
                    .circle_filled(r.center(), 4., ui::palette::led(*status).of(ui));
                ui.label(led.label());
                ui.label(crate::background::led_text(*status))
                    .on_hover_text(details);
            });
        }
        ui.separator();
        ui.label(format!(
            "Tracking · {:?}     Rotor · {:?}",
            state.track_status, state.rot_status
        ));
        ui.label(state.cat_tooltip());
    });
}

/// Keep the entire separator draggable, including at the minimum window size.
fn split(
    ui: &mut Ui,
    rect: Rect,
    vertical: bool,
    extent: &mut f32,
    min: f32,
    keep: f32,
) -> (Rect, Rect) {
    const GAP: f32 = 10.;
    let length = if vertical {
        rect.width()
    } else {
        rect.height()
    };
    let max = (length - keep - GAP).max(min);
    let size = extent.clamp(min, max);
    let (a, gap, b, cursor) = if vertical {
        let (left, right) = rect.split_left_right_at_x(rect.right() - size);
        let (left, gap) = left.split_left_right_at_x(left.right() - GAP);
        (left, gap, right, egui::CursorIcon::ResizeHorizontal)
    } else {
        let (top, bottom) = rect.split_top_bottom_at_y(rect.bottom() - size);
        let (top, gap) = top.split_top_bottom_at_y(top.bottom() - GAP);
        (top, gap, bottom, egui::CursorIcon::ResizeVertical)
    };
    let response = ui
        .interact(
            gap,
            ui.make_persistent_id(("glass-split", vertical)),
            egui::Sense::drag(),
        )
        .on_hover_cursor(cursor);
    if response.dragged() {
        let delta = response.drag_delta();
        *extent = (size - if vertical { delta.x } else { delta.y }).clamp(min, max);
    }
    if response.hovered() || response.dragged() {
        let handle = if vertical {
            vec2(3., 40.)
        } else {
            vec2(40., 3.)
        };
        ui.ctx()
            .layer_painter(egui::LayerId::new(egui::Order::Middle, response.id))
            .rect_filled(Rect::from_center_size(gap.center(), handle), 2., ACCENT);
    }
    (a, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{BottomTab, ControlTab, Services};
    use as_aircraft::PlaneInfoCache;
    use as_settings::Settings;
    use egui_kittest::{kittest::Queryable, Harness};
    use std::sync::Arc;

    struct Offline;
    impl Services for Offline {
        fn request_path(&mut self, _: crate::services::PathRequest) {}
        fn start_feed(
            &mut self,
            _: u64,
            _: &Settings,
            _: Arc<PlaneInfoCache>,
        ) -> Result<(), String> {
            Ok(())
        }
        fn stop_feed(&mut self) {}
    }

    fn harness(size: egui::Vec2, glass: bool) -> Harness<'static, (GlassDesktop, AppState, Maps)> {
        let state = AppState::new(
            Settings::default(),
            None,
            Box::new(Offline),
            Arc::new(PlaneInfoCache::new()),
        );
        let layout = GlassDesktop {
            glass,
            ..Default::default()
        };
        Harness::builder().with_size(size).build_ui_state(
            |ui, (layout, state, maps): &mut (GlassDesktop, AppState, Maps)| {
                layout.show(ui, state, maps)
            },
            (layout, state, Maps::without_tiles()),
        )
    }

    #[test]
    fn defaults_to_classic_and_switches_via_view_menu() {
        let mut h = harness(vec2(1008., 754.), false);
        h.run();
        assert!(!h.state().0.is_glass());
        h.get_by_label("View").click();
        h.run();
        h.get_by_label("Liquid Glass").click();
        h.run();
        assert!(h.state().0.is_glass());
        h.get_by_label("Classic").click();
        h.run();
        assert!(!h.state().0.is_glass());
    }

    #[test]
    fn glass_extends_map_paint_but_preserves_fit_and_input_bounds() {
        let mut h = Harness::builder()
            .with_size(vec2(940., 670.))
            .build_ui(|ui| {
                let surface = ui.max_rect();
                let visible = Rect::from_min_max(
                    surface.min + vec2(12., 60.),
                    surface.max - vec2(300., 180.),
                );
                let under_panel = visible.right_center() + vec2(80., 0.);
                let shapes = map_shapes(ui, surface, visible, |canvas| {
                    assert_eq!(canvas.max_rect().center(), visible.center());
                    assert!(canvas.max_rect().contains_rect(surface));
                    assert_eq!(canvas.clip_rect(), visible);
                    canvas.painter().circle_filled(under_panel, 6., INK);
                    canvas.painter().circle_filled(visible.center(), 6., INK);
                    canvas.painter().text(
                        under_panel,
                        egui::Align2::CENTER_CENTER,
                        "Label",
                        egui::FontId::default(),
                        INK,
                    );
                });
                assert_eq!(shapes.len(), 1);
                assert!(matches!(&shapes[0], egui::Shape::Circle(c) if c.center == under_panel));
            });
        h.run();
    }

    #[test]
    fn background_editor_changes_and_resets_the_session() {
        let mut h = harness(vec2(740., 560.), true);
        h.run();
        let initial = h.state().0.editor.background;
        for label in ["View", "Glass background…", "Gradient", "Linear"] {
            h.get_by_label(label).click();
            h.run();
        }
        assert_ne!(h.state().0.editor.background, initial);
        assert!(h.get_by_label("Save as default").rect().bottom() <= 560.);
        h.get_by_label("Reset").click();
        h.run();
        assert_eq!(h.state().0.editor.background, initial);
    }

    #[test]
    fn switching_appearance_keeps_tabs_zoom_and_playback() {
        let mut h = harness(vec2(930., 1030.), true);
        h.run();
        h.get_by_label("Planes").click();
        h.run();
        assert_eq!(h.state().1.bottom_tab, BottomTab::Planes);
        h.get_by_label("Play").click();
        h.run();
        assert!(h.state().1.is_playing());
        h.get_by_label("+").click();
        h.run();
        let zoom = h.state().1.map_zoom;
        h.get_by_label("Classic").click();
        h.run();
        assert!(!h.state().0.glass);
        assert!(h.state().1.is_playing());
        h.get_by_label("View").click();
        h.run();
        h.get_by_label("Liquid Glass").click();
        h.run();
        assert!(h.state().0.glass);
        assert_eq!(h.state().1.map_zoom, zoom);
        assert_eq!(h.state().1.bottom_tab, BottomTab::Planes);
        h.get_by_label("Pause").click();
        h.run();
        assert!(!h.state().1.is_playing());
        h.set_size(vec2(740., 560.));
        h.run();
        h.get_by_label("Multi").click();
        h.run();
        assert!(h.state().1.lower_panel_collapsed());
        assert!(h.query_by_label("Path Profile").is_none());
    }

    #[test]
    fn station_column_follows_airscout_order_at_both_sizes() {
        for size in [vec2(740., 560.), vec2(1200., 820.)] {
            let mut h = harness(size, true);
            h.run();
            let mut previous = 0.;
            for label in [
                "UTC",
                "Band",
                "Single",
                "My Call",
                "My Loc",
                "DX Call",
                "DX Loc",
                "QRB",
                "QTF",
                "+",
                "Auto Center",
                "Options",
                "Save",
                "Play",
            ] {
                let r = h.get_by_label(label).rect();
                assert!(
                    r.left() > size.x - 225. && r.right() <= size.x,
                    "{label}: {r:?}"
                );
                assert!(
                    r.top() >= previous && r.bottom() <= size.y - 28.,
                    "{label}: {r:?}"
                );
                previous = r.bottom();
            }
            assert!(h.get_by_label("Latest News").rect().right() < size.x - 225.);
            for label in ["TRK", "ROT", "CAT"] {
                assert!(h.get_by_label(label).rect().top() >= size.y - 28.);
            }
        }
    }

    #[test]
    fn compact_controls_keep_both_stations_and_filters_reachable() {
        let mut h = harness(vec2(740., 560.), true);
        h.run();
        for field in ["My Call", "My Loc", "DX Call", "DX Loc", "Save", "Options"] {
            assert!(h.query_by_label(field).is_some(), "{field}");
        }
        h.get_by_label("Opt").click();
        h.run();
        assert_eq!(h.state().1.control_tab, ControlTab::Opt);
        let before = h.state().1.settings.gui.alarm_activate;
        h.get_by_label("Activate Alarms").click();
        h.run();
        assert_ne!(before, h.state().1.settings.gui.alarm_activate);
        h.get_by_label("Single").click();
        h.run();
        h.get_by_label("System").click();
        h.run();
        assert!(h.query_by_label("System").is_some());
    }

    #[test]
    fn compact_column_keeps_playback_and_zoom_independent() {
        let mut h = harness(vec2(740., 560.), true);
        h.run();
        h.get_by_label("Play").click();
        h.run();
        assert!(h.state().1.is_playing());
        let zoom = h.state().1.map_zoom;
        h.get_by_label("+").click();
        h.run();
        assert!(h.state().1.map_zoom > zoom);
        h.get_by_label("-").click();
        h.run();
        assert!((h.state().1.map_zoom - zoom).abs() < 1e-9);
        h.get_by_label("Pause").click();
        h.run();
        assert!(h.query_by_label("DX Loc").is_some());
    }

    #[test]
    fn selecting_aircraft_uses_its_hex_even_after_the_list_changes() {
        let mut h = harness(vec2(1280., 850.), true);
        h.state_mut().1.tick.shown = vec![as_aircraft::PlaneInfo {
            hex: "ABC123".into(),
            call: "TEST42".into(),
            potential: 75,
            ..Default::default()
        }];
        h.run();
        assert!(h.query_by_label("TEST42").is_none());
        h.get_by_label("Aircraft").click();
        h.run();
        h.get_by_label("TEST42").click();
        h.run();
        assert_eq!(h.state().1.selected.as_deref(), Some("ABC123"));
        h.state_mut().1.tick.shown.push(as_aircraft::PlaneInfo {
            hex: "ABC321".into(),
            call: "TEST41".into(),
            potential: 100,
            ..Default::default()
        });
        h.run();
        if h.query_by_label("TEST42").is_none() {
            h.get_by_label("Aircraft").click();
            h.run();
        }
        h.get_by_label("TEST42").click();
        h.run();
        assert!(h.state().1.selected.is_none());
    }

    #[test]
    fn options_general_shows_liquid_glass_controls_only_in_glass_mode() {
        // Classic mode keeps Options → General free of Liquid Glass controls.
        let mut classic = harness(vec2(1008., 754.), false);
        classic.run();
        classic.get_by_label("Options").click();
        classic.run();
        assert!(classic.query_by_label("Reset glass").is_none());

        // Liquid Glass mode embeds the controls in Options → General with Cancel/OK semantics.
        let mut glass = harness(vec2(1008., 754.), true);
        glass.run();
        let initial = glass.state().0.editor.background;
        glass.get_by_label("Options").click();
        glass.run();
        assert!(glass.query_by_label("Reset glass").is_some());
        assert!(
            glass.get_by_label("Reset glass").rect().bottom()
                < glass.get_by_label("Min. Longitude:").rect().top()
        );
        glass.get_by_label("Grad").click();
        glass.run();
        assert_ne!(glass.state().0.editor.background, initial);
        glass.get_by_label("Cancel").click();
        glass.run();
        assert_eq!(glass.state().0.editor.background, initial);

        glass.get_by_label("Options").click();
        glass.run();
        glass.get_by_label("Grad").click();
        glass.run();
        assert_ne!(glass.state().0.editor.background, initial);
        glass.key_press(egui::Key::Escape);
        glass.run();
        assert!(glass.state().1.options_dlg.is_none());
        assert_eq!(glass.state().0.editor.background, initial);

        glass.get_by_label("Options").click();
        glass.run();
        glass.get_by_label("Linear").click();
        glass.run();
        glass.get_by_label("OK").click();
        glass.run();
        assert_ne!(glass.state().0.editor.background, initial);
    }
}
