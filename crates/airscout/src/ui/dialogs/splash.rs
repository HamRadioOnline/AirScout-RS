//! The splash screen (`Splash`): `pb_Main` docked Fill over the 522×394 client, the version
//! text, the status label, a 2 s fade-in, hidden by a click or after 60 s (`Splash.cs`).
//!
//! Decision 6 (D-050): no bitmap. A plain dark background carries the lettering of the C#
//! `Intro` bitmap as text; the version and status texts sit at their C# positions.

use crate::ui::forms::trace;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontSelection, Galley, Id, Order, Pos2, Rect, RichText,
    Sense, TextWrapMode, Ui, Vec2, WidgetText,
};
use std::sync::Arc;

/// The background in place of the bitmap (Decision 6 option 1).
const BACKGROUND: Color32 = Color32::from_rgb(28, 52, 84);
/// `Brushes.DimGray`, the version text's shadow (`Splash.cs:115`).
const DIM_GRAY: Color32 = Color32::from_rgb(105, 105, 105);
/// The fade-in: opacity 0.01 per 20 ms tick (`ti_Animation`, `Splash.cs:95-107`).
const FADE_SECONDS: f64 = 2.0;
/// `ti_Close` (`Splash.Designer.cs:52-56`).
const CLOSE_SECONDS: f64 = 60.0;
/// The space between the lettering and the status label: the italic status text is a little
/// taller than its 14 pt label.
const LETTERING_GAP: f32 = 2.0;

/// Where the painted texts of the splash sit in its client.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplashLayout {
    /// The dim gray version text (`Splash.cs:115`).
    pub shadow: Pos2,
    /// The white version text (`Splash.cs:116`).
    pub version: Pos2,
    /// The status label (`Splash.cs:52-54`).
    pub status: Rect,
}

/// The rects the painted texts take in the client (their galleys at their positions).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplashTexts {
    /// "AIRSCOUT", "AIRCRAFT SCATTER PREDICTION", "(C) 2013 BY DL2ALF", top to bottom.
    pub lettering: [Rect; 3],
    /// The dim gray version text.
    pub shadow: Rect,
    /// The white version text.
    pub version: Rect,
    /// The status text; `None` while the status is empty.
    pub status: Option<Rect>,
}

/// The splash state: its fade, its status text and whether it was hidden.
#[derive(Debug)]
pub struct Splash {
    /// The time of the first [`Splash::tick`].
    shown_at: Option<f64>,
    opacity: f32,
    hidden: bool,
    /// The one `OnTop` frame (the main window drawn under the splash) has run.
    shown_on_top: bool,
    status: String,
    colour: Color32,
}

impl Default for Splash {
    fn default() -> Self {
        Self::new()
    }
}

impl Splash {
    /// The client (`Splash.Designer.cs:45,68`).
    pub const SIZE: Vec2 = vec2(522.0, 394.0);

    /// Fully transparent, an empty white status (`Splash.cs:47-58`).
    pub fn new() -> Self {
        Self {
            shown_at: None,
            opacity: 0.0,
            hidden: false,
            shown_on_top: false,
            status: String::new(),
            colour: Color32::WHITE,
        }
    }

    /// Advance the fade to `now` (seconds); the first call starts the clock. After 60 s the
    /// splash hides (`ti_Close_Tick`).
    pub fn tick(&mut self, now: f64) {
        let start = *self.shown_at.get_or_insert(now);
        let elapsed = (now - start).max(0.0);
        self.opacity = (elapsed / FADE_SECONDS).min(1.0) as f32;
        if elapsed >= CLOSE_SECONDS {
            self.hidden = true;
        }
    }

    /// Fully opaque: the point where `MapDlg_Load` goes on loading (`MapDlg.cs:1720-1724`).
    pub fn faded_in(&self) -> bool {
        self.opacity >= 1.0
    }

    /// Hidden by a click or by the close timer.
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    pub fn opacity(&self) -> f32 {
        self.opacity
    }

    /// The status text and its colour.
    pub fn status(&self) -> (&str, Color32) {
        (&self.status, self.colour)
    }

    /// `Splash.Status(s, color)` (`Splash.cs:61-72`).
    pub fn set_status(&mut self, text: &str, colour: Color32) {
        self.status = text.to_owned();
        self.colour = colour;
    }

    /// Mark the one frame with the main window under the splash; true the first time only.
    pub(crate) fn take_on_top(&mut self) -> bool {
        !std::mem::replace(&mut self.shown_on_top, true)
    }

    /// The positions of the painted texts in `client`.
    pub fn layout(client: Rect) -> SplashLayout {
        SplashLayout {
            shadow: client.min + vec2(140.0, 10.0),
            version: client.min + vec2(138.0, 8.0),
            status: Rect::from_min_size(
                client.min + vec2(84.0, Self::SIZE.y - 20.0),
                vec2(350.0, 14.0),
            ),
        }
    }

    /// Draw the splash centred in the window, in front of everything, at its opacity. A click
    /// on it hides it (`pb_Main_Click`).
    pub fn show(&mut self, ctx: &egui::Context) {
        let screen = ctx.content_rect();
        let min = screen.center() - Self::SIZE / 2.0;
        let min = pos2(min.x.round(), min.y.round()).max(screen.min);
        let client = Rect::from_min_size(min, Self::SIZE);
        egui::Area::new(Id::unique("airscout_splash"))
            .order(Order::Foreground)
            .fixed_pos(client.min)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_opacity(self.opacity);
                let (_, response) = ui.allocate_exact_size(Self::SIZE, Sense::click());
                trace::record_window(ui, client);
                trace::scope(ui, "pb_Main", client, |ui| self.paint(ui, client));
                if response.clicked() {
                    self.hidden = true;
                }
            });
    }

    /// The rects the painted texts take in `client`, laid out with the fonts of `ui`.
    pub fn texts(&self, ui: &Ui, client: Rect) -> SplashTexts {
        let rect = |(pos, g): &(Pos2, Arc<Galley>)| Rect::from_min_size(*pos, g.size());
        let p = self.place(ui, client);
        SplashTexts {
            lettering: p.lettering.each_ref().map(rect),
            shadow: rect(&p.shadow),
            version: rect(&p.version),
            status: p.status.as_ref().map(rect),
        }
    }

    /// Lay out the painted texts in `client`.
    fn place(&self, ui: &Ui, client: Rect) -> Placed {
        let layout = Self::layout(client);

        // The bitmap's lettering, centred in the bottom quarter above the status label, kept
        // `LETTERING_GAP` clear of the label; the band grows upward if the block is taller.
        // `.strong()` before `.color(..)` gives no bold: egui's strong only picks the strong
        // colour, which the explicit colour overrides (kept, D-050: the font has no bold face).
        let lines = [
            RichText::new("AIRSCOUT").size(40.0).strong(),
            RichText::new("AIRCRAFT SCATTER PREDICTION")
                .size(16.0)
                .strong(),
            RichText::new("(C) 2013 BY DL2ALF").size(12.0),
        ];
        let galleys = lines.map(|t| galley(ui, t.color(Color32::WHITE)));
        let height: f32 = galleys.iter().map(|g| g.size().y).sum();
        let band_bottom = layout.status.min.y - LETTERING_GAP;
        let band_top = (client.min.y + Self::SIZE.y * 0.75).min(band_bottom - height);
        let band = Rect::from_x_y_ranges(client.x_range(), band_top..=band_bottom);
        let mut y = band.center().y - height / 2.0;
        let lettering = galleys.map(|g| {
            let pos = pos2(client.center().x - g.size().x / 2.0, y);
            y += g.size().y;
            (pos, g)
        });

        // "Version " + the version, 24 pt bold italic, dim gray then white (`Splash.cs:109-118`);
        // as above, `.strong()` before `.color(..)` gives no bold
        let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
        let version_galley = |colour| {
            let text = RichText::new(&version)
                .size(24.0)
                .strong()
                .italics()
                .color(colour);
            galley(ui, text)
        };

        // the status label: italic, centred (`ContentAlignment.MiddleCenter`)
        let status = (!self.status.is_empty()).then(|| {
            let g = galley(ui, RichText::new(&self.status).italics().color(self.colour));
            let pos = Align2::CENTER_CENTER
                .align_size_within_rect(g.size(), layout.status)
                .min;
            (pos, g)
        });

        Placed {
            lettering,
            shadow: (layout.shadow, version_galley(DIM_GRAY)),
            version: (layout.version, version_galley(Color32::WHITE)),
            status,
        }
    }

    /// The background, the lettering, the version text and the status (`pb_Main_Paint`). None
    /// of these is a Designer control: nothing is traced.
    fn paint(&self, ui: &Ui, client: Rect) {
        let painter = ui.painter_at(client);
        painter.rect_filled(client, 0.0, BACKGROUND);
        let p = self.place(ui, client);
        for (pos, g) in p.lettering {
            painter.galley(pos, g, Color32::WHITE);
        }
        painter.galley(p.shadow.0, p.shadow.1, DIM_GRAY);
        painter.galley(p.version.0, p.version.1, Color32::WHITE);
        if let Some((pos, g)) = p.status {
            painter.galley(pos, g, self.colour);
        }
    }
}

/// The painted texts of the splash with their positions.
struct Placed {
    lettering: [(Pos2, Arc<Galley>); 3],
    shadow: (Pos2, Arc<Galley>),
    version: (Pos2, Arc<Galley>),
    status: Option<(Pos2, Arc<Galley>)>,
}

/// One line of `text`, not wrapped.
fn galley(ui: &Ui, text: RichText) -> Arc<Galley> {
    WidgetText::from(text).into_galley(
        ui,
        Some(TextWrapMode::Extend),
        f32::INFINITY,
        FontSelection::Default,
    )
}
