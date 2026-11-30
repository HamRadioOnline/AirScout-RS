//! Text contrast of a drawn pass: every text against the colour it is drawn on.

use airscout::ui::palette::contrast_ratio;
use eframe::egui::{self, epaint::Shape, Color32, Pos2, Rect};
use egui_kittest::kittest::{By, Queryable};
use egui_kittest::Harness;

/// The least contrast a text may have (WCAG 2, AA for normal text).
pub const MIN_RATIO: f32 = 4.5;

/// A text section below [`MIN_RATIO`].
#[derive(Clone, Debug)]
pub struct LowText {
    pub text: String,
    pub fg: Color32,
    pub bg: Color32,
    pub ratio: f32,
}

/// Every text section of `output` with a contrast below [`MIN_RATIO`] against what lies under
/// it. Shapes are walked in paint order. The text colour is `override_text_color`, else the
/// section colour (`PLACEHOLDER` resolved to `fallback_color`). The background is `base` with
/// every earlier filled rect over the galley centre blended on, then the section background.
/// Glyphs and section background are both faded by the opacity factor, as epaint does. A text
/// whose last earlier container is a textured mesh or rect (map tiles, images) is skipped; a
/// filled rect drawn after the texture is blended over `base` instead. A text whose galley
/// centre lies inside one of the `skip` rects or outside its clip is skipped too.
pub fn low_contrast(output: &egui::FullOutput, base: Color32, skip: &[Rect]) -> Vec<LowText> {
    judge(&flat_shapes(output), 0, base, skip)
}

/// As [`low_contrast`], but only the texts drawn from the first shape `from` accepts on, such
/// as the backdrop of a modal dialog: the texts of the dialog and the layers above it. The
/// earlier shapes still make up the background. Panics when `from` accepts no shape.
pub fn low_contrast_from(
    output: &egui::FullOutput,
    base: Color32,
    skip: &[Rect],
    from: impl Fn(&Shape) -> bool,
) -> Vec<LowText> {
    let flat = flat_shapes(output);
    let start = flat
        .iter()
        .position(|(_, s)| from(s))
        .expect("a shape starts the judged texts");
    judge(&flat, start, base, skip)
}

/// The shapes of `output` with their clip rect, flattened in paint order.
fn flat_shapes(output: &egui::FullOutput) -> Vec<(Rect, &Shape)> {
    let mut flat = Vec::new();
    for clipped in &output.shapes {
        flatten(clipped.clip_rect, &clipped.shape, &mut flat);
    }
    flat
}

/// The low-contrast texts of `flat` from index `start` on.
fn judge(flat: &[(Rect, &Shape)], start: usize, base: Color32, skip: &[Rect]) -> Vec<LowText> {
    let mut low = Vec::new();
    for (i, (clip, shape)) in flat.iter().enumerate().skip(start) {
        let Shape::Text(t) = shape else { continue };
        let centre = t.visual_bounding_rect().center();
        if !clip.contains(centre) || skip.iter().any(|r| r.contains(centre)) {
            continue;
        }
        let Some(under) = background(&flat[..i], centre, base) else {
            continue;
        };
        for section in &t.galley.job.sections {
            let range = section.byte_range.start.0..section.byte_range.end.0;
            let text = &t.galley.job.text[range];
            if text.trim().is_empty() {
                continue;
            }
            let color = match t.override_text_color {
                Some(c) => c,
                None if section.format.color == Color32::PLACEHOLDER => t.fallback_color,
                None => section.format.color,
            };
            // epaint fades the glyphs and the inline background alike.
            let bg = over(
                section.format.background.gamma_multiply(t.opacity_factor),
                under,
            );
            let fg = over(color.gamma_multiply(t.opacity_factor), bg);
            let ratio = contrast_ratio(fg, bg);
            if ratio < MIN_RATIO {
                low.push(LowText {
                    text: text.to_owned(),
                    fg,
                    bg,
                    ratio,
                });
            }
        }
    }
    low
}

/// The rects of the disabled widgets of the last pass. WCAG 1.4.3 exempts inactive controls
/// from the contrast minimum, and egui draws them faded by `Visuals::disabled_alpha`, so pass
/// these as `skip` rects.
pub fn disabled_rects<State>(harness: &Harness<'_, State>) -> Vec<Rect> {
    harness
        .query_all(By::new().predicate(|n| n.is_disabled()))
        .map(|n| n.rect())
        .collect()
}

/// `shape` and the shapes nested in it, with their clip rect, in paint order.
fn flatten<'a>(clip: Rect, shape: &'a Shape, out: &mut Vec<(Rect, &'a Shape)>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|s| flatten(clip, s, out)),
        s => out.push((clip, s)),
    }
}

/// The opaque colour under `at` after the `earlier` shapes, or `None` when the last container
/// is a texture. A translucent rect over a texture is blended over `base`.
fn background(earlier: &[(Rect, &Shape)], at: Pos2, base: Color32) -> Option<Color32> {
    let mut under = Some(base);
    for (clip, shape) in earlier {
        if !clip.contains(at) {
            continue;
        }
        match shape {
            Shape::Rect(r) if r.rect.contains(at) && r.blur_width == 0.0 => {
                if r.brush.is_some() {
                    under = None;
                } else if r.fill.a() == 255 {
                    under = Some(r.fill);
                } else if r.fill.a() > 0 {
                    under = Some(over(r.fill, under.unwrap_or(base)));
                }
            }
            Shape::Mesh(m)
                if m.texture_id != egui::TextureId::default() && m.calc_bounds().contains(at) =>
            {
                under = None;
            }
            _ => {}
        }
    }
    under
}

/// The premultiplied colour `src` drawn over the opaque colour `dst`.
fn over(src: Color32, dst: Color32) -> Color32 {
    let keep = 1.0 - f32::from(src.a()) / 255.0;
    let mix = |s: u8, d: u8| (f32::from(s) + f32::from(d) * keep).round().min(255.0) as u8;
    Color32::from_rgb(
        mix(src.r(), dst.r()),
        mix(src.g(), dst.g()),
        mix(src.b(), dst.b()),
    )
}
