//! `wp_GeneralCoverage`: the covered area as four `NumericUpDown`s and the `gm_Coverage` map,
//! which draws the area as a magenta rectangle over the locally cached tiles only (plan
//! Decision 2, D-046).

use super::WizardState;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::options::{fitted_label, fitted_wrapped_coloured_label, whole_number_on_commit};
use as_maps::TileStore;
use as_settings::Area;
use eframe::egui::{Color32, Rect, Ui};
use std::sync::Arc;

/// `label17`.
const INTRO: &str =
    "Select a covered area of your interest by entering lat/long values in the numeric boxes below.";

/// `label6` (`\r\n` normalised).
const CAUTION: &str = "CAUTION: Select area of interest just as large to cover a range of 1000-2000km around your qth.\nLarger areas together with SRTM3 and SRTM1 elevation data will result in extensive disk space usage!";

/// Which bound of the [`Area`] a box edits.
#[derive(Clone, Copy)]
enum Bound {
    MinLat,
    MaxLat,
    MinLon,
    MaxLon,
}

/// The four boxes: `(caption name, caption, caption location, caption size, box name, box
/// location, box size, bound)` (`FirstRunWizard.Designer.cs:233-345`; `label1` keeps its
/// double space), in Designer TabIndex order (`ud_MinLon` 1, `ud_MaxLon` 4, `ud_MinLat` 5,
/// `ud_MaxLat` 6) so the egui focus order matches.
#[allow(clippy::type_complexity)]
const BOXES: [(
    &str,
    &str,
    [i32; 2],
    [i32; 2],
    &str,
    [i32; 2],
    [i32; 2],
    Bound,
); 4] = [
    (
        "label1",
        "Min. Longitude (-180 ...  +180):",
        [251, 61],
        [169, 15],
        "ud_MinLon",
        [426, 59],
        [47, 23],
        Bound::MinLon,
    ),
    (
        "label2",
        "Max. Longitude (-180 ... +180):",
        [251, 85],
        [168, 15],
        "ud_MaxLon",
        [424, 83],
        [49, 23],
        Bound::MaxLon,
    ),
    (
        "label3",
        "Min. Latitude (-90 ... +90):",
        [14, 61],
        [143, 15],
        "ud_MinLat",
        [163, 59],
        [49, 23],
        Bound::MinLat,
    ),
    (
        "label4",
        "Max. Latitude (-90 ... + 90):",
        [14, 85],
        [148, 15],
        "ud_MaxLat",
        [163, 83],
        [49, 23],
        Bound::MaxLat,
    ),
];

/// Draw the page in `page`, in Designer TabIndex order: `gm_Coverage` (0) first, then the
/// boxes (see [`BOXES`]), so Tab walks the controls as in the C#; positions stay absolute.
/// Each box edits a copy of the draft area; [`apply_bound`] stores the edit only while the
/// minimum stays at or below its maximum (`ud_*_ValueChanged`, `FirstRunWizard.cs:258-292`), so
/// a refused edit shows the draft again on the next frame. Typed text reaches the copy only
/// when it is committed (Enter, focus loss, also by the click on Next, as the page is drawn
/// before the commands), as a `NumericUpDown` validates it, so the rule judges the typed
/// number, never a partial one. The map is drawn before the edit is
/// stored, so a stored edit asks for one more frame to redraw and refit it (`UpdateCoverage`).
pub(super) fn show(ui: &mut Ui, page: Rect, st: &mut WizardState, store: Option<&Arc<TileStore>>) {
    st.preview.show_at(
        ui,
        "gm_Coverage",
        designer_rect(page, [17, 108], [456, 287]),
        &st.draft,
        store,
    );
    fitted_label(
        ui,
        "label17",
        INTRO,
        designer_rect(page, [14, 6], [504, 15]),
        page.right(),
    );

    let mut edited = st.draft.area;
    for (label, caption, l_at, l_size, field, f_at, f_size, bound) in BOXES {
        let f_rect = designer_rect(page, f_at, f_size);
        let l = fitted_label(
            ui,
            label,
            caption,
            designer_rect(page, l_at, l_size),
            f_rect.left(),
        );
        let (value, range) = match bound {
            Bound::MinLat => (&mut edited.min_lat, -90.0..=90.0),
            Bound::MaxLat => (&mut edited.max_lat, -90.0..=90.0),
            Bound::MinLon => (&mut edited.min_lon, -180.0..=180.0),
            Bound::MaxLon => (&mut edited.max_lon, -180.0..=180.0),
        };
        whole_number_on_commit(ui, field, value, range, f_rect).labelled_by(l.id);
    }
    let before = st.draft.area;
    apply_bound(&mut st.draft.area, edited);
    if !same_area(before, st.draft.area) {
        ui.ctx().request_repaint();
    }

    // `label6.ForeColor = Color.Red` (FirstRunWizard.Designer.cs:218).
    fitted_wrapped_coloured_label(
        ui,
        "label6",
        CAUTION,
        designer_rect(page, [14, 24], [532, 30]),
        Color32::RED,
    );
}

/// Whether `a` and `b` hold the same bounds bit for bit (a stored NaN equals itself).
fn same_area(a: Area, b: Area) -> bool {
    [a.min_lat, a.max_lat, a.min_lon, a.max_lon].map(f64::to_bits)
        == [b.min_lat, b.max_lat, b.min_lon, b.max_lon].map(f64::to_bits)
}

/// Store the bounds of `edited` that differ from `area` and keep `min <= max` against the
/// stored opposite bound (C# `ud_*_ValueChanged`); any other edit is dropped.
pub(super) fn apply_bound(area: &mut Area, edited: Area) {
    if edited.min_lat != area.min_lat && edited.min_lat <= area.max_lat {
        area.min_lat = edited.min_lat;
    }
    if edited.max_lat != area.max_lat && edited.max_lat >= area.min_lat {
        area.max_lat = edited.max_lat;
    }
    if edited.min_lon != area.min_lon && edited.min_lon <= area.max_lon {
        area.min_lon = edited.min_lon;
    }
    if edited.max_lon != area.max_lon && edited.max_lon >= area.min_lon {
        area.max_lon = edited.max_lon;
    }
}

#[cfg(test)]
mod tests {
    use super::apply_bound;
    use as_settings::Area;

    const AREA: Area = Area {
        min_lat: 40.0,
        max_lat: 55.0,
        min_lon: -10.0,
        max_lon: 20.0,
    };

    /// `AREA` with `edit` applied to a copy, run through [`apply_bound`].
    fn edit(edit: impl FnOnce(&mut Area)) -> Area {
        let mut edited = AREA;
        edit(&mut edited);
        let mut area = AREA;
        apply_bound(&mut area, edited);
        area
    }

    #[test]
    fn apply_bound_keeps_min_below_max() {
        // ud_MinLat
        assert_eq!(edit(|a| a.min_lat = 60.0), AREA);
        assert_eq!(edit(|a| a.min_lat = 50.0).min_lat, 50.0);
        assert_eq!(edit(|a| a.min_lat = 55.0).min_lat, 55.0, "equal is allowed");
        // ud_MaxLat
        assert_eq!(edit(|a| a.max_lat = 30.0), AREA);
        assert_eq!(edit(|a| a.max_lat = 45.0).max_lat, 45.0);
        assert_eq!(edit(|a| a.max_lat = 40.0).max_lat, 40.0, "equal is allowed");
        // ud_MinLon
        assert_eq!(edit(|a| a.min_lon = 25.0), AREA);
        assert_eq!(edit(|a| a.min_lon = 0.0).min_lon, 0.0);
        assert_eq!(edit(|a| a.min_lon = 20.0).min_lon, 20.0, "equal is allowed");
        // ud_MaxLon
        assert_eq!(edit(|a| a.max_lon = -15.0), AREA);
        assert_eq!(edit(|a| a.max_lon = 10.0).max_lon, 10.0);
        assert_eq!(
            edit(|a| a.max_lon = -10.0).max_lon,
            -10.0,
            "equal is allowed"
        );
        // no edit, no change
        assert_eq!(edit(|_| {}), AREA);
    }

    #[test]
    fn apply_bound_keeps_a_stored_invalid_area_without_edit() {
        // A stored area with min above max (or a NaN) is not touched by a frame without edit.
        let stored = Area {
            min_lat: 60.0,
            max_lat: 50.0,
            min_lon: f64::NAN,
            max_lon: 20.0,
        };
        let mut area = stored;
        apply_bound(&mut area, stored);
        assert_eq!((area.min_lat, area.max_lat), (60.0, 50.0));
        assert!(area.min_lon.is_nan());
        assert_eq!(area.max_lon, 20.0);
    }
}
