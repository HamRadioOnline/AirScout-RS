//! `TrafficDlg`: the routes of all planes of a time range on a map, with the area of interest
//! as a magenta rectangle (TrafficDlg.cs), on the shared Designer frame (D-051) with its
//! anchored layout (`TrafficDlg.Designer.cs`) and a client 8 pt taller than the Designer
//! (Decision 11, D-062). The routes come from the `Traffic` job, which the dialog owns
//! (`JobOwner::Traffic`), so closing the dialog cancels only its job; `tsl_Main` shows the texts
//! of that job (D-052). The map draws from the local tile store first and, while the main map may
//! download, over HTTP like it; else from the store only (Decision 10, D-061).

use crate::analysis::AnalysisJob;
use crate::app::{AppState, JobOwner};
use crate::tiles::{MapLayer, MapTiles, TileProvider};
use crate::traffic::{route_alpha, traffic_range};
use crate::ui::analysis::analysis_enabled;
use crate::ui::forms::dialog::DesignerDialog;
use crate::ui::forms::geometry::{anchored, designer_rect, Anchor};
use crate::ui::forms::time_field::{TimeField, MINUTES};
use crate::ui::forms::{trace, widgets};
use crate::ui::map_geom::{fit_view, thin};
use crate::ui::options::fields::whole_number;
use as_geo::latlon::{GPoint, GRect};
use as_settings::Area;
use chrono::{DateTime, Utc};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Shape, Stroke, Vec2};
use std::ops::RangeInclusive;
use walkers::{lon_lat, Map, MapMemory};

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "traffic_dlg";

/// The C# caption.
pub const CAPTION: &str = "Show All Traffic";

/// The approved initial client (Decision 11): 8 pt taller than the Designer 832×569, so the
/// status strip starts at y 555, where `groupBox2` ends. The anchors keep their far margins from
/// this baseline.
pub const TRAFFIC_BASELINE: Vec2 = vec2(832.0, 577.0);

/// `tsl_Main.Text` of the Designer, shown from the open until Show.
pub const START: &str = "Press Show to start calculation.";

/// The status when Show starts (the job's first report).
pub const GETTING: &str = "Getting positions...";

/// The status when the job ended without its Done or failure.
pub const CANCELLED: &str = "Cancelled.";

/// The `groupBox2` size of the Designer, the parent its buttons are anchored in.
const GROUP2: Vec2 = vec2(808.0, 55.0);

/// The height of `ss_Main`, docked Bottom.
const STRIP_H: f32 = 22.0;

/// Margin around the area when the map is fitted [deg] (:57).
const FIT_PAD_DEG: f64 = 1.0;

/// `ud_Opacity`: `Minimum` 10 (`Designer.cs:205-209`), the default `Maximum` 100.
const OPACITY_RANGE: RangeInclusive<u32> = 10..=100;
const DEFAULT_OPACITY: u32 = 10;

const ALL_SIDES: Anchor = Anchor {
    top: true,
    bottom: true,
    left: true,
    right: true,
};

/// What the user did with the dialog this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrafficResult {
    Open,
    /// Close, Enter (the `AcceptButton`) or the ×.
    Close,
    Show,
}

pub struct TrafficDlg {
    from: TimeField,
    to: TimeField,
    /// Route opacity in percent, 10..=100.
    pub opacity: u32,
    /// The open of the dialog (`AnalysisUi::dlg_seq`); its jobs are owned by
    /// `JobOwner::Traffic { instance }`.
    pub instance: u64,
    /// Id of the job the dialog started last.
    pub job_id: u64,
    /// The status text of the dialog: the texts of its own jobs.
    pub status: String,
    pub error: Option<String>,
    /// The job `job_id` runs.
    pub running: bool,
    /// The thinned routes received so far.
    routes: Vec<Vec<GPoint>>,
    area: Area,
    memory: MapMemory,
    /// The map size the view was last fitted to: the C# fits again on `SizeChanged` (:80-83).
    fitted: Option<Vec2>,
    /// The provider of the map when the dialog has no app policy ([`MapTiles::cache_only`]).
    provider: TileProvider,
    /// The tiles of the map: the local store first, and over HTTP like the main map unless
    /// cache-only (then without a store the map has no layer), with the app's committed
    /// provider ([`MapTiles::like_main_map`]).
    tiles_source: MapTiles,
    tiles: MapLayer,
}

impl TrafficDlg {
    /// The dialog over `area` for `from..to`, its map drawn from `tiles_source` with `provider`.
    pub fn new(
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        area: Area,
        provider: TileProvider,
        tiles_source: MapTiles,
    ) -> Self {
        Self {
            from: TimeField::new(from, MINUTES),
            to: TimeField::new(to, MINUTES),
            opacity: DEFAULT_OPACITY,
            instance: 0,
            job_id: 0,
            status: String::new(),
            error: None,
            running: false,
            routes: Vec::new(),
            area,
            memory: MapMemory::default(),
            fitted: None,
            provider,
            tiles_source,
            tiles: MapLayer::default(),
        }
    }

    /// The range of the fields; `None` while one is not a date.
    pub fn range(&self) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
        Some((self.from.value()?, self.to.value()?))
    }

    /// Show was clicked: the routes are cleared (:90) and `id` is the new job.
    pub fn begin(&mut self, id: u64) {
        self.job_id = id;
        self.running = true;
        self.error = None;
        self.routes.clear();
    }

    /// Routes arrive thinned for drawing (`map_geom::thin`).
    pub fn add_routes(&mut self, routes: Vec<Vec<GPoint>>) {
        self.routes.extend(routes.into_iter().map(thin));
    }

    pub fn route_count(&self) -> usize {
        self.routes.len()
    }

    pub fn fail(&mut self, error: String) {
        self.running = false;
        self.error = Some(error);
    }

    /// The job ended with its Done.
    pub fn finish(&mut self) {
        self.running = false;
    }

    /// The job ended without its Done or failure (cancelled, or superseded by another job while
    /// the dialog is open): say so; Show can run again.
    pub fn cancel(&mut self) {
        if self.running {
            self.running = false;
            self.status = CANCELLED.to_string();
        }
    }

    /// Draw the dialog; `idle` is true while no other job runs. Close, Enter (the
    /// `AcceptButton`, `Designer.cs:221`) and the × are Close; the form has no `CancelButton`.
    pub fn show(&mut self, ctx: &egui::Context, idle: bool) -> TrafficResult {
        let ready = idle && !self.running;
        let ((show, close), input) = DesignerDialog::new(DIALOG_ID, CAPTION, TRAFFIC_BASELINE)
            .accept_button(true)
            .live_client(true)
            .show(ctx, |ui, client| self.body(ui, client.rect, ready));
        // Decided after the body took the pass's input; Close wins over Show.
        if close || input.close || input.enter {
            TrafficResult::Close
        } else if show && ready && self.range().is_some() {
            TrafficResult::Show
        } else {
            TrafficResult::Open
        }
    }

    /// The Designer controls anchored in the client `r`; returns whether Show and Close were
    /// clicked.
    fn body(&mut self, ui: &mut egui::Ui, r: Rect, ready: bool) -> (bool, bool) {
        let g1 = anchored(TRAFFIC_BASELINE, r, [12, 12], [808, 482], ALL_SIDES);
        widgets::group_box(ui, "groupBox1", "Traftic Map", g1, |ui| {
            // `gm_Options_Traffic` docks Fill in the group's display rectangle.
            let map = Rect::from_min_max(g1.min + vec2(3.0, 16.0), g1.max - vec2(3.0, 3.0));
            trace::scope(ui, "gm_Options_Traffic", map, |ui| self.map(ui, map));
        });
        let g2 = anchored(
            TRAFFIC_BASELINE,
            r,
            [12, 500],
            [808, 55],
            Anchor {
                top: false,
                bottom: true,
                left: true,
                right: true,
            },
        );
        let clicked = widgets::group_box(ui, "groupBox2", "Traffic Data", g2, |ui| {
            let start = designer_rect(g2, [55, 18], [128, 20]);
            let label1 = widgets::auto_label(
                ui,
                "label1",
                "From:",
                designer_rect(g2, [14, 22], [33, 13]),
                start.left(),
            );
            self.from
                .show(ui, "dtp_Options_Traffic_Start", start, true)
                .labelled_by(label1.id);
            let stop = designer_rect(g2, [258, 18], [131, 20]);
            let label2 = widgets::auto_label(
                ui,
                "label2",
                "To:",
                designer_rect(g2, [226, 22], [23, 13]),
                stop.left(),
            );
            self.to
                .show(ui, "dtp_Options_Traffic_Stop", stop, true)
                .labelled_by(label2.id);
            let ud = designer_rect(g2, [481, 18], [53, 20]);
            let label3 = widgets::auto_label(
                ui,
                "label3",
                "Opacity[%]:",
                designer_rect(g2, [415, 22], [60, 13]),
                ud.left(),
            );
            whole_number(ui, "ud_Opacity", &mut self.opacity, OPACITY_RANGE, ud)
                .labelled_by(label3.id);
            let top_right = Anchor {
                top: true,
                bottom: false,
                left: false,
                right: true,
            };
            let can_show = ready && self.range().is_some();
            let show = ui
                .add_enabled_ui(can_show, |ui| {
                    widgets::grown_button(
                        ui,
                        "btn_Options_Traffic_Show",
                        "Show",
                        anchored(GROUP2, g2, [630, 19], [75, 23], top_right),
                    )
                })
                .inner
                .clicked();
            let close = widgets::grown_button(
                ui,
                "btn_Options_Traffic_Close",
                "Close",
                anchored(GROUP2, g2, [711, 19], [75, 23], top_right),
            )
            .clicked();
            (show, close)
        });
        // `ss_Main` docks Bottom; a failure shows once, as "error: …" (`on_job_event`).
        widgets::status_strip(
            ui,
            "ss_Main",
            "tsl_Main",
            &self.status,
            Rect::from_min_max(pos2(r.left(), r.bottom() - STRIP_H), r.max),
        );
        clicked
    }

    /// `gm_Options_Traffic` at `rect`: the tiles of `tiles_source`, the routes and the
    /// area as a magenta 3 pt rectangle (:46-55), fitted to the area ±1° whenever its size
    /// changes (:57, :80-83), and the provider credit as on the main map.
    fn map(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let a = self.area;
        if self.fitted != Some(rect.size()) {
            let fit = GRect::new(
                a.min_lat - FIT_PAD_DEG,
                a.min_lon - FIT_PAD_DEG,
                a.max_lat + FIT_PAD_DEG,
                a.max_lon + FIT_PAD_DEG,
            );
            let (centre, zoom) = fit_view(fit, rect.width(), rect.height());
            let _ = self.memory.set_zoom(zoom);
            self.memory.center_at(lon_lat(centre.lon, centre.lat));
            self.fitted = Some(rect.size());
        }
        self.tiles.update(
            ui,
            "gm_Options_Traffic",
            &self.tiles_source,
            self.provider.clone(),
        );
        let credit = self.tiles.credit();
        let Self {
            memory,
            tiles,
            routes,
            opacity,
            ..
        } = self;
        let centre = memory.detached().unwrap_or(lon_lat(
            (a.min_lon + a.max_lon) / 2.0,
            (a.min_lat + a.max_lat) / 2.0,
        ));
        let mut map = Map::new(None, memory, centre);
        if let Some(t) = tiles.tiles_mut() {
            // `GMapControl.Opacity` is 1 (`Designer.cs:80`).
            map = map.with_layer(t, 1.0);
        }
        let stroke = Stroke::new(
            1.0,
            Color32::from_black_alpha(route_alpha((*opacity).clamp(10, 100))),
        );
        widgets::scoped(ui, rect, |ui| {
            map.show(ui, |ui, _response, projector, _| {
                let to_pos =
                    |p: GPoint| -> Pos2 { projector.project(lon_lat(p.lon, p.lat)).to_pos2() };
                let painter = ui.painter();
                for r in routes.iter() {
                    painter.add(Shape::line(r.iter().map(|&p| to_pos(p)).collect(), stroke));
                }
                let corners = [
                    GPoint::new(a.min_lat, a.min_lon),
                    GPoint::new(a.min_lat, a.max_lon),
                    GPoint::new(a.max_lat, a.max_lon),
                    GPoint::new(a.max_lat, a.min_lon),
                ];
                painter.add(Shape::closed_line(
                    corners.iter().map(|&p| to_pos(p)).collect(),
                    Stroke::new(3.0, Color32::MAGENTA),
                ));
                crate::ui::map::draw_credit(painter, projector.map_rect(), credit.as_deref());
            })
        });
    }
}

/// Show All Traffic (MapDlg.cs:6688-6692): the dialog for the whole loaded history. Its map
/// takes the app's map tiles ([`AppState::map_tiles`]), so it follows the main map's download
/// policy and committed provider while it is open.
pub fn open(state: &mut AppState) {
    let Some(h) = &state.history else { return };
    let positions = &h.data.positions;
    let (from, to) = traffic_range(
        positions.first().map(|p| p.time),
        positions.last().map(|p| p.time),
        Utc::now(),
    );
    let provider = state.dialog_tile_provider();
    let mut dlg = TrafficDlg::new(from, to, state.settings.area, provider, state.map_tiles());
    dlg.instance = state.analysis_ui.next_instance();
    dlg.status = START.into();
    state.analysis_ui.traffic_dlg = Some(dlg);
}

/// Draw the dialog and act on what the user did; called every frame by the analysis tab.
pub fn show(ctx: &egui::Context, state: &mut AppState) {
    let Some(mut dlg) = state.analysis_ui.traffic_dlg.take() else {
        return;
    };
    let idle = analysis_enabled(state).traffic;
    let owner = JobOwner::Traffic {
        instance: dlg.instance,
    };
    // the job ended without its Done or failure (cancelled or superseded): "Cancelled."
    if dlg.running && !state.owns_running_job(owner, dlg.job_id) {
        dlg.cancel();
    }
    match dlg.show(ctx, idle) {
        TrafficResult::Open => {}
        TrafficResult::Close => {
            // `Close` cancels the worker (:163-170); never a job that started or ended since
            state.close_dialog_job(owner, dlg.job_id, false);
            return;
        }
        TrafficResult::Show => {
            if let (true, Some((from, to))) = (idle, dlg.range()) {
                dlg.status = GETTING.into();
                let id = state.run_owned_job(AnalysisJob::Traffic { from, to }, owner);
                dlg.begin(id);
            }
        }
    }
    state.analysis_ui.traffic_dlg = Some(dlg);
}

/// The Traffic job (current job `id`) delivered routes.
pub fn on_routes(state: &mut AppState, id: u64, routes: Vec<Vec<GPoint>>) {
    if let Some(d) = dlg_of(state, id) {
        d.add_routes(routes);
    }
}

/// The Traffic job ended with its Done.
pub fn on_done(state: &mut AppState, id: u64) {
    if let Some(d) = dlg_of(state, id) {
        d.finish();
    }
}

/// The Traffic job failed.
pub fn on_failed(state: &mut AppState, id: u64, error: &str) {
    if let Some(d) = dlg_of(state, id) {
        d.fail(error.to_string());
    }
}

fn dlg_of(state: &mut AppState, id: u64) -> Option<&mut TrafficDlg> {
    state
        .analysis_ui
        .traffic_dlg
        .as_mut()
        .filter(|d| d.job_id == id)
}
