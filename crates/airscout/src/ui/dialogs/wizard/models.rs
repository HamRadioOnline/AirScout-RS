//! The five elevation model pages `wp_GLOBE`, `wp_SRTM3`, `wp_SRTM1`, `wp_ASTER3` and
//! `wp_ASTER1`: the model's name, its "keep tiles" check box, the status label and the coverage
//! map `gm_<M>` with the Rust-only "Show coverage" button (plan Decisions 1 and 8, D-047).
//!
//! Entering a page fits the map, draws the area and, while "Download missing elevation data" is
//! on, loads the tile catalogue; else it loads on the click (`super::WizardState::show_coverage`).

use super::WizardState;
use crate::tiles::MapTiles;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::widgets;
use crate::ui::options::{fitted_checkbox, fitted_label, CoverageAction};
use as_elevation::ElevationModel;
use eframe::egui::{Rect, Ui};

/// `cb_<M>_EnableCache` (`FirstRunWizard.Designer.cs:498-790`).
const KEEP_TILES: &str = "Keep downloaded elevation tiles in cache";

/// Designer geometry of a model page.
struct Layout {
    /// The model's name label: `(name, text, location, size)`.
    label: (&'static str, &'static str, [i32; 2], [i32; 2]),
    /// `cb_<M>_EnableCache` location (243×19).
    keep: [i32; 2],
    /// `lbl_<M>_Status` location (40×15, grown to the page width).
    status: [i32; 2],
    /// `gm_<M>` location and size.
    map: ([i32; 2], [i32; 2]),
}

/// The layout of the page of `model` (`FirstRunWizard.Designer.cs:459-830`).
fn layout(model: ElevationModel) -> Layout {
    match model {
        ElevationModel::Srtm3 => Layout {
            label: (
                "label21",
                "(S)huttle (R)adar (T)opography (M)ission 3 arcsec",
                [3, 13],
                [358, 21],
            ),
            keep: [7, 43],
            status: [4, 65],
            map: ([3, 84], [480, 311]),
        },
        ElevationModel::Srtm1 => Layout {
            label: (
                "label7",
                "(S)huttle (R)adar (T)opography (M)ission 1 arcsec",
                [3, 9],
                [357, 21],
            ),
            keep: [7, 38],
            status: [4, 60],
            map: ([3, 84], [480, 314]),
        },
        ElevationModel::Aster3 => Layout {
            label: (
                "label23",
                "(A)dvanced (S)paceborne (T)hermal (E)mission and (R)eflection 3 arcsec",
                [53, 8],
                [459, 19],
            ),
            keep: [57, 38],
            status: [54, 60],
            map: ([53, 79], [480, 311]),
        },
        ElevationModel::Aster1 => Layout {
            label: (
                "label25",
                "(A)dvanced (S)paceborne (T)hermal (E)mission and (R)eflection 1 arcsec",
                [53, 8],
                [458, 19],
            ),
            keep: [57, 38],
            status: [54, 60],
            map: ([53, 79], [480, 311]),
        },
        // GLOBE; `None` has no page.
        ElevationModel::Globe | ElevationModel::None => Layout {
            label: (
                "label5",
                "(G)lobal (L)and (O)ne-km (B)ase (E)levation Project",
                [3, 6],
                [371, 21],
            ),
            keep: [7, 36],
            status: [4, 58],
            map: ([0, 84], [480, 311]),
        },
    }
}

/// The C# disk estimate per missing tile in bytes: the tile size × 3 / 2 in integer
/// arithmetic (`FirstRunWizard.cs:397,559,714,870,1018`).
pub(super) fn per_tile(model: ElevationModel) -> u64 {
    let size = match model {
        ElevationModel::Globe => 250,
        ElevationModel::Srtm3 | ElevationModel::Aster3 => 10_000,
        ElevationModel::Srtm1 | ElevationModel::Aster1 => 100_000,
        ElevationModel::None => 0,
    };
    size * 3 / 2
}

/// Draw the page of `model` in `page` in Designer TabIndex order: `gm_<M>` (with the
/// Rust-only button after it), then `cb_<M>_EnableCache`, then the labels. `store` gives the
/// tiles of the map (always cache-only in the wizard, D-046). The click on "Show coverage".
pub(super) fn show(
    ui: &mut Ui,
    page: Rect,
    model: ElevationModel,
    st: &mut WizardState,
    store: &MapTiles,
) -> Option<CoverageAction> {
    let l = layout(model);
    let m = model.dir_name();
    let (map_at, map_size) = l.map;
    let action = st.coverage.show_inline(
        ui,
        designer_rect(page, map_at, map_size),
        &st.draft,
        store,
        &format!("gm_{m}"),
        &format!("btn_{m}_ShowCoverage"),
    );

    // Each box binds its own model (Decision 8; the C# binds the SRTM1/ASTER3/ASTER1 boxes to
    // the SRTM3 setting, `FirstRunWizard.Designer.cs:643-644,715-716,787-788`).
    let keep = &mut st.draft.elevation_keep_tiles;
    let value = match model {
        ElevationModel::Srtm3 => &mut keep.srtm3,
        ElevationModel::Srtm1 => &mut keep.srtm1,
        ElevationModel::Aster3 => &mut keep.aster3,
        ElevationModel::Aster1 => &mut keep.aster1,
        ElevationModel::Globe | ElevationModel::None => &mut keep.globe,
    };
    fitted_checkbox(
        ui,
        &format!("cb_{m}_EnableCache"),
        KEEP_TILES,
        value,
        designer_rect(page, l.keep, [243, 19]),
        page,
    );

    let (name, text, at, size) = l.label;
    fitted_label(ui, name, text, designer_rect(page, at, size), page.right());
    // The status grows from its Designer 40×15 to the page's right edge, on one line.
    let status = designer_rect(page, l.status, [586 - l.status[0], 15]);
    widgets::label_truncated(ui, &format!("lbl_{m}_Status"), &st.model_status, status);
    action
}

#[cfg(test)]
mod tests {
    use super::per_tile;
    use as_elevation::ElevationModel;

    #[test]
    fn per_tile_matches_csharp() {
        assert_eq!(per_tile(ElevationModel::Globe), 375);
        assert_eq!(per_tile(ElevationModel::Srtm3), 15_000);
        assert_eq!(per_tile(ElevationModel::Aster3), 15_000);
        assert_eq!(per_tile(ElevationModel::Srtm1), 150_000);
        assert_eq!(per_tile(ElevationModel::Aster1), 150_000);
    }
}
