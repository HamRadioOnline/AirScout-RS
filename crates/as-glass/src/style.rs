//! Shared toolbar material, typography and window styling for all Liquid Glass views.
use eframe::egui::{self, vec2, Color32, Rect, RichText, Ui};

pub const PANEL: Color32 = Color32::from_rgb(34, 37, 41);
pub const CANVAS: Color32 = Color32::from_rgb(24, 27, 31);
pub const RULE: Color32 = Color32::from_rgb(63, 67, 73);
pub const ACCENT: Color32 = Color32::from_rgb(140, 202, 255);
pub const MUTED: Color32 = Color32::from_rgb(172, 180, 190);
pub const INK: Color32 = Color32::from_rgb(239, 242, 245);

pub fn background(ui: &mut Ui, full: Rect) {
    ui.set_clip_rect(full);
    ui.painter().rect_filled(full, 0., CANVAS);
    apply_glass_visuals(ui);
}

/// Apply crisp dark-glass visuals to a root UI or floating popup/modal.
pub fn apply_glass_visuals(ui: &mut Ui) {
    let style = ui.style_mut();
    style.visuals = egui::Visuals::dark();
    style.visuals.override_text_color = Some(INK);
    style.visuals.hyperlink_color = ACCENT;
    style.visuals.weak_text_color = Some(MUTED);
    style.visuals.extreme_bg_color = Color32::from_rgb(19, 22, 25);
    style.visuals.selection.bg_fill = Color32::from_rgb(42, 88, 125);
    let w = &mut style.visuals.widgets;
    w.noninteractive.bg_stroke.color = RULE;
    for (state, alpha) in [
        (&mut w.inactive, 17),
        (&mut w.hovered, 36),
        (&mut w.active, 58),
    ] {
        state.corner_radius = egui::CornerRadius::same(5);
        state.weak_bg_fill = Color32::from_white_alpha(alpha);
        state.bg_stroke = egui::Stroke::new(1., Color32::from_white_alpha(30));
    }
}

/// Visuals for floating Liquid Glass popups and modals: translucent backgrounds
/// so inner scroll areas and frames let the refracted glass shine through.
pub fn apply_popup_visuals(ui: &mut Ui) {
    apply_glass_visuals(ui);
    let visuals = &mut ui.style_mut().visuals;
    visuals.window_fill = Color32::TRANSPARENT;
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.extreme_bg_color = Color32::from_rgba_unmultiplied(15, 20, 27, 175);
    visuals.faint_bg_color = Color32::from_white_alpha(10);
    visuals.widgets.noninteractive.bg_stroke.color = Color32::from_white_alpha(52);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_white_alpha(24);
    visuals.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(24, 34, 46, 170);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_white_alpha(44);
    visuals.widgets.active.weak_bg_fill = Color32::from_white_alpha(68);
}

pub fn brand_with_icon(bar: &mut Ui, texture_name: &str, title: &str, rgba: &[u8]) {
    let id = egui::Id::unique(texture_name);
    let icon = bar
        .ctx()
        .data(|d| d.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let image = egui::ColorImage::from_rgba_unmultiplied([32, 32], rgba);
            let icon = bar
                .ctx()
                .load_texture(texture_name, image, Default::default());
            bar.ctx().data_mut(|d| d.insert_temp(id, icon.clone()));
            icon
        });
    bar.image((icon.id(), vec2(24., 24.)));
    bar.label(RichText::new(title).size(17.).strong());
}

pub fn classic_button(ui: &mut Ui) -> bool {
    ui.add(egui::Button::new(RichText::new("Classic").color(INK)).frame(false))
        .on_hover_text("Switch to the classic layout")
        .clicked()
}

pub fn glass_button(ui: &mut Ui) -> bool {
    ui.button("Liquid Glass")
        .on_hover_text("Switch to the Liquid Glass layout")
        .clicked()
}

pub fn child(ui: &mut Ui, area: Rect) -> Ui {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.shrink_clip_rect(area);
    child
}

pub fn pane(ui: &mut Ui, rect: Rect, padding: f32, contents: impl FnOnce(&mut Ui)) {
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(padding)));
    inner.shrink_clip_rect(rect);
    contents(&mut inner);
}

pub fn row(ui: &mut Ui, area: Rect) -> Ui {
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(area)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    row.shrink_clip_rect(area);
    row
}

pub fn tab(ui: &mut Ui, rect: Rect, label: &str, selected: bool, enabled: bool) -> bool {
    let mut cell = child(ui, rect);
    let tint = if selected { INK } else { MUTED };
    let button =
        egui::Button::new(RichText::new(label).size(14.).color(tint)).frame_when_inactive(false);
    let resp = cell.put(rect.shrink2(vec2(0., 3.)), button);
    if selected {
        let line = rect.shrink2(vec2(8., 0.));
        ui.painter()
            .hline(line.x_range(), rect.bottom() - 1., (2., ACCENT));
    }
    if !enabled && !selected {
        resp.on_hover_text("Pause playback or check the locator to switch tabs");
        false
    } else {
        resp.clicked()
    }
}
