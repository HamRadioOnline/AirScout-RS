//! Shared toolbar material, typography and window styling for all Liquid Glass views.
use eframe::egui::{self, vec2, Color32, Rect, RichText, Ui};

pub const PANEL: Color32 = Color32::from_rgb(34, 37, 41);
pub const CANVAS: Color32 = Color32::from_rgb(24, 27, 31);
pub const RULE: Color32 = Color32::from_rgb(76, 84, 94);
pub const ACCENT: Color32 = Color32::from_rgb(156, 214, 255);
pub const MUTED: Color32 = Color32::from_rgb(206, 214, 224);
pub const INK: Color32 = Color32::from_rgb(242, 245, 248);

pub fn background(ui: &mut Ui, full: Rect) {
    ui.set_clip_rect(full);
    ui.painter().rect_filled(full, 0., CANVAS);
    apply_glass_visuals(ui);
}

/// Apply crisp dark-glass visuals to a root UI or floating popup/modal.
pub fn apply_glass_visuals(ui: &mut Ui) {
    apply_glass_visuals_to_style(ui.style_mut());
}

/// Apply crisp dark-glass visuals directly to an `egui::Style`.
pub fn apply_glass_visuals_to_style(style: &mut egui::Style) {
    let table = style.visuals.table;
    style.visuals = egui::Visuals::dark();
    style.visuals.table = table;
    style.visuals.override_text_color = Some(INK);
    style.visuals.hyperlink_color = ACCENT;
    style.visuals.weak_text_color = Some(MUTED);
    style.visuals.error_fg_color = Color32::from_rgb(255, 168, 158);
    style.visuals.warn_fg_color = Color32::from_rgb(255, 210, 128);
    style.visuals.extreme_bg_color = Color32::from_rgba_unmultiplied(15, 21, 29, 175);
    style.visuals.faint_bg_color = Color32::from_white_alpha(10);
    style.visuals.selection.bg_fill = Color32::from_rgb(42, 88, 125);
    style.visuals.window_fill = Color32::from_rgba_unmultiplied(20, 31, 44, 215);
    style.visuals.panel_fill = Color32::from_rgba_unmultiplied(20, 31, 44, 215);
    style.visuals.window_stroke = egui::Stroke::new(1., Color32::from_white_alpha(52));
    style.visuals.menu_corner_radius = egui::CornerRadius::same(12);
    style.visuals.popup_shadow = egui::Shadow::NONE;
    let w = &mut style.visuals.widgets;
    w.noninteractive.bg_stroke.color = Color32::from_white_alpha(62);
    for (state, weak_alpha, fill_alpha, stroke_alpha) in [
        (&mut w.inactive, 24, 150, 64),
        (&mut w.hovered, 44, 185, 96),
        (&mut w.active, 68, 210, 128),
    ] {
        state.corner_radius = egui::CornerRadius::same(5);
        state.weak_bg_fill = Color32::from_white_alpha(weak_alpha);
        state.bg_fill = Color32::from_rgba_unmultiplied(24, 34, 46, fill_alpha);
        state.bg_stroke = egui::Stroke::new(1., Color32::from_white_alpha(stroke_alpha));
    }
}

#[derive(Clone, Default)]
struct SavedClassicStyles {
    light: Option<std::sync::Arc<egui::Style>>,
    dark: Option<std::sync::Arc<egui::Style>>,
}

fn saved_classic_style_id() -> egui::Id {
    egui::Id::unique("as_glass::saved_classic_styles")
}

/// Returns `true` while the global context style is synchronized for Liquid Glass.
pub fn is_glass_active(ctx: &egui::Context) -> bool {
    ctx.data(|d| {
        d.get_temp::<SavedClassicStyles>(saved_classic_style_id())
            .is_some()
    })
}

/// Synchronize the global `egui::Context` style so every dropdown menu, ComboBox,
/// color picker, and tooltip uses dark-glass typography and frameless shadows while
/// Liquid Glass is active, restoring the exact Classic style when switched off.
pub fn sync_context_style(ctx: &egui::Context, glass: bool) {
    let id = saved_classic_style_id();
    if glass {
        let theme = ctx.theme();
        let mut saved = ctx
            .data(|d| d.get_temp::<SavedClassicStyles>(id))
            .unwrap_or_default();
        let slot = match theme {
            egui::Theme::Light => &mut saved.light,
            egui::Theme::Dark => &mut saved.dark,
        };
        if slot.is_none() {
            *slot = Some(ctx.style_of(theme));
        }
        ctx.data_mut(|d| d.insert_temp(id, saved));
        ctx.style_mut_of(theme, apply_glass_visuals_to_style);
    } else if let Some(saved) = ctx.data_mut(|d| {
        let prev = d.get_temp::<SavedClassicStyles>(id);
        if prev.is_some() {
            d.remove::<SavedClassicStyles>(id);
        }
        prev
    }) {
        if let Some(light) = saved.light {
            ctx.set_style_of(egui::Theme::Light, light);
        }
        if let Some(dark) = saved.dark {
            ctx.set_style_of(egui::Theme::Dark, dark);
        }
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

/// Shared toolbar row with frameless idle menu/action buttons for consistent
/// Liquid Glass headers across all four GUI applications.
pub fn toolbar_row(ui: &mut Ui, area: Rect) -> Ui {
    let mut bar = row(ui, area.shrink2(vec2(12., 0.)));
    bar.spacing_mut().item_spacing.x = 6.;
    let inactive = &mut bar.visuals_mut().widgets.inactive;
    inactive.weak_bg_fill = Color32::TRANSPARENT;
    inactive.bg_stroke = egui::Stroke::NONE;
    bar
}

/// Primary action button with subtle accent fill and crisp border for glass surfaces.
pub fn primary_button(label: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(label)
        .fill(Color32::from_rgba_unmultiplied(46, 118, 176, 215))
        .stroke(egui::Stroke::new(
            1.,
            Color32::from_rgba_unmultiplied(156, 214, 255, 165),
        ))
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
