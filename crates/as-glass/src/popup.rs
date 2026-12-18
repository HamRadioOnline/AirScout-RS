//! Liquid Glass rendering for modal dialogs and floating popup windows.
use crate::live::Material;
use crate::style::{apply_popup_visuals, RULE};
use eframe::egui::{self, vec2, Color32, Context, Id, Margin, Rect, Shape, Ui};

fn active_id() -> Id {
    Id::unique("as_glass::active_material")
}

fn center_backdrop_id() -> Id {
    Id::unique("as_glass::center_backdrop_pass")
}

fn center_skipped_id() -> Id {
    Id::unique("as_glass::center_skipped_pass")
}

#[derive(Clone, Copy)]
struct ActiveState {
    pass_nr: u64,
    material: Material,
}

/// Record whether Liquid Glass is active for the current frame and which
/// glass material floating popups/modals should use.
pub fn set_active(ctx: &Context, material: Option<Material>) {
    let pass_nr = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| match material {
        Some(material) => {
            d.insert_temp(active_id(), ActiveState { pass_nr, material });
        }
        None => {
            d.remove::<ActiveState>(active_id());
        }
    });
}

/// Returns the active Liquid Glass material for the current frame, or `None` in Classic mode.
pub fn active_material(ctx: &Context) -> Option<Material> {
    let state: ActiveState = ctx.data(|d| d.get_temp(active_id()))?;
    (state.pass_nr == ctx.cumulative_pass_nr()).then_some(state.material)
}

/// Request that the current frame's map backdrop include the central map area
/// (not only the edges under toolbars/sidebars), so floating glass popups over
/// the middle of the map refract real map pixels with zero dark holes.
pub fn request_center_backdrop(ctx: &Context) {
    let pass_nr = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(center_backdrop_id(), pass_nr));
}

pub(crate) fn needs_center_backdrop(ctx: &Context) -> bool {
    let pass_nr = ctx.cumulative_pass_nr();
    let requested = ctx
        .data(|d| d.get_temp::<u64>(center_backdrop_id()))
        .is_some_and(|p| p == pass_nr || p + 1 == pass_nr);
    requested || ctx.memory(|m| m.top_modal_layer().is_some())
}

pub(crate) fn mark_center_skipped(ctx: &Context) {
    let pass_nr = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(center_skipped_id(), pass_nr));
}

fn ensure_center_backdrop(ctx: &Context) {
    let pass_nr = ctx.cumulative_pass_nr();
    request_center_backdrop(ctx);
    let skipped = ctx
        .data(|d| d.get_temp::<u64>(center_skipped_id()))
        .is_some_and(|p| p == pass_nr);
    if skipped {
        ctx.request_repaint();
    }
}

fn expand_margin(rect: Rect, m: Margin) -> Rect {
    Rect::from_min_max(
        rect.min - vec2(f32::from(m.left), f32::from(m.top)),
        rect.max + vec2(f32::from(m.right), f32::from(m.bottom)),
    )
}

/// Show an `egui::Modal` using a Liquid Glass card when Liquid Glass is active,
/// or unchanged native styling in Classic mode.
pub fn show_modal<T>(
    ctx: &Context,
    modal: egui::Modal,
    content: impl FnOnce(&mut Ui) -> T,
) -> egui::ModalResponse<T> {
    let Some(material) = active_material(ctx) else {
        return modal.show(ctx, content);
    };
    ensure_center_backdrop(ctx);
    let margin = Margin::same(12);
    modal
        .backdrop_color(Color32::from_black_alpha(76))
        .frame(egui::Frame::NONE.inner_margin(margin))
        .show(ctx, |ui| {
            let bg = ui.painter().add(Shape::Noop);
            apply_popup_visuals(ui);
            ui.spacing_mut().menu_margin = margin;
            let inner = content(ui);
            let outer = expand_margin(ui.min_rect(), margin);
            ui.painter().set(bg, material.popup_shape(ui, outer));
            inner
        })
}

/// Show a movable floating Liquid Glass popup window with a custom title row and close button.
pub fn show_glass_window(
    ctx: &Context,
    id: &str,
    title: &str,
    open: &mut bool,
    default_pos: egui::Pos2,
    width: f32,
    content: impl FnOnce(&mut Ui),
) {
    if !*open {
        return;
    }
    let material = active_material(ctx).unwrap_or(Material::Solid);
    ensure_center_backdrop(ctx);
    let margin = Margin::same(14);
    let mut keep_open = *open;
    egui::Window::new(title)
        .id(Id::unique(id))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .default_pos(default_pos)
        .default_width(width)
        .frame(egui::Frame::NONE.inner_margin(margin))
        .show(ctx, |ui| {
            let bg = ui.painter().add(Shape::Noop);
            apply_popup_visuals(ui);
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.strong(title);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new("×").frame(false))
                        .on_hover_text("Close")
                        .clicked()
                    {
                        keep_open = false;
                    }
                });
            });
            let sep = ui.available_rect_before_wrap();
            ui.painter()
                .hline(sep.x_range(), sep.top() + 2., (1., RULE));
            ui.add_space(6.);
            content(ui);
            let outer = expand_margin(ui.min_rect(), margin);
            ui.painter().set(bg, material.popup_shape(ui, outer));
        });
    *open = keep_open;
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{kittest::Queryable, Harness};

    #[test]
    fn glass_window_closes_from_title_button_and_requests_center_backdrop() {
        let mut h = Harness::builder()
            .with_size(vec2(640., 480.))
            .build_ui_state(
                |ui, open: &mut bool| {
                    set_active(ui.ctx(), Some(Material::Solid));
                    show_glass_window(
                        ui.ctx(),
                        "test_glass_window",
                        "Test popup",
                        open,
                        egui::pos2(20., 20.),
                        240.,
                        |ui| {
                            ui.label("Popup content");
                        },
                    );
                },
                true,
            );
        h.run();
        assert!(*h.state());
        assert!(needs_center_backdrop(&h.ctx));
        assert!(h.query_by_label("Popup content").is_some());
        h.get_by_label("×").click();
        h.run();
        assert!(!*h.state());
        assert!(h.query_by_label("Popup content").is_none());
    }

    #[test]
    fn modal_uses_glass_only_when_active() {
        let mut h = Harness::builder()
            .with_size(vec2(640., 480.))
            .build_ui_state(
                |ui, glass: &mut bool| {
                    set_active(ui.ctx(), glass.then_some(Material::Solid));
                    show_modal(ui.ctx(), egui::Modal::new(Id::unique("test_modal")), |ui| {
                        ui.label("Inside modal");
                        if *glass {
                            assert_eq!(ui.visuals().panel_fill, Color32::TRANSPARENT);
                        } else {
                            assert_ne!(ui.visuals().panel_fill, Color32::TRANSPARENT);
                        }
                    });
                },
                false,
            );
        h.run();
        assert!(h.query_by_label("Inside modal").is_some());
        *h.state_mut() = true;
        h.run();
        assert!(h.query_by_label("Inside modal").is_some());
        assert!(needs_center_backdrop(&h.ctx));
    }
}
