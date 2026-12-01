//! `CrossingHistoryDlg`: calculate all crossings of the SINGLE path in the loaded history, show
//! them per second as a bar chart and export them as CSV (CrossingHistoryDlg.cs), on the shared
//! Designer frame (D-051) at its Designer layout (`CrossingHistoryDlg.Designer.cs`). The work is
//! done by the jobs `Crossings` and `ExportCrossings` (`crossing_history.rs`); `tsl_Main` shows
//! the texts of the dialog's own jobs (D-052); Export writes `<data>/Tmp/<C# name>` (D-055).

use crate::analysis::AnalysisJob;
use crate::app::{AppState, JobOwner};
use crate::crossing_history::{crossing_range, CrossingParams, CrossingResult, STEP_S};
use crate::ui::analysis::analysis_enabled;
use crate::ui::forms::dialog::DesignerDialog;
use crate::ui::forms::geometry::designer_rect;
use crate::ui::forms::{trace, widgets};
use crate::ui::options::fields::whole_number;
use crate::ui::palette;
use as_settings::Analysis;
use chrono::{DateTime, Utc};
use eframe::egui::{self, vec2, Rect};
use egui_plot::{Axis, AxisHints, Bar, BarChart, Plot};
use std::ops::RangeInclusive;
use std::sync::Arc;

/// The modal id of the dialog.
pub const DIALOG_ID: &str = "crossing_history_dlg";

/// The Designer client.
const CLIENT: egui::Vec2 = vec2(893.0, 538.0);

/// `ud_Analysis_AmbiguousGap`: the `NumericUpDown` defaults (no `Minimum`/`Maximum` set).
const GAP_RANGE: RangeInclusive<u32> = 0..=100;

/// `tsl_Main.Text` of the Designer, shown from the open until Calculate.
pub const START: &str = "Press Calculate to start...";
/// The status when Calculate starts (`bw_History_DoWork`'s first report).
pub const CALCULATING: &str = "Calculating Path....";
/// The status when the calculation ended without its result.
pub const CANCELLED: &str = "Cancelled.";
/// The status when Export starts (`btn_History_Export_Click`).
pub const CHECKING: &str = "Checking ambiguous crossings...";

/// What the user did with the dialog this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrossingHistoryResult {
    Open,
    /// "Back" or the window's close button.
    Back,
    Calculate,
    Export,
}

pub struct CrossingHistoryDlg {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub step_s: i64,
    /// The open of the dialog (`AnalysisUi::dlg_seq`); its jobs are owned by
    /// `JobOwner::Crossing { instance }`.
    pub instance: u64,
    /// Id of the job the dialog started last (the calculation or an export).
    pub job_id: u64,
    /// The job `job_id` is an export: closing the dialog lets it finish.
    pub exporting: bool,
    /// The status text of the dialog: the texts of its own jobs.
    pub status: String,
    /// The calculation runs.
    pub running: bool,
    /// The last calculation failed.
    pub error: Option<String>,
    /// The crossings of the last complete calculation; Export needs them.
    pub result: Option<Arc<CrossingResult>>,
    title: String,
}

impl CrossingHistoryDlg {
    /// The constructor of the C# dialog (:38-57) for the player range `min..max`.
    pub fn new(
        min: DateTime<Utc>,
        max: DateTime<Utc>,
        oldest: Option<DateTime<Utc>>,
        my_call: &str,
        dx_call: &str,
    ) -> Self {
        let (from, to, step_s) = crossing_range(min, max, oldest, STEP_S);
        Self {
            from,
            to,
            step_s,
            instance: 0,
            job_id: 0,
            exporting: false,
            status: String::new(),
            running: false,
            error: None,
            result: None,
            title: format!("Path Crossing History: {my_call} >>> {dx_call}"),
        }
    }

    /// A calculation was started as job `id`; an earlier result is dropped (the chart is cleared).
    pub fn begin(&mut self, id: u64) {
        self.job_id = id;
        self.exporting = false;
        self.running = true;
        self.error = None;
        self.result = None;
    }

    pub fn set_result(&mut self, r: CrossingResult) {
        self.running = false;
        self.result = Some(Arc::new(r));
    }

    pub fn fail(&mut self, error: String) {
        self.running = false;
        self.error = Some(error);
    }

    /// The calculation ended without its result (cancelled, or superseded by another job while
    /// the dialog is open): say so; Export stays disabled (`bw_History_RunWorkerCompleted`).
    pub fn cancel(&mut self) {
        if self.running {
            self.running = false;
            self.status = CANCELLED.to_string();
        }
    }

    /// Draw the dialog at its Designer layout (893×538). `idle` is true while no other job runs;
    /// the two settings of the dialog are edited in place, as the C# binds them, and only when
    /// the user changes them. Back, Escape (the `CancelButton`) and the × are Back; Export with a
    /// result without crossings does nothing (`btn_History_Export_Click`).
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        idle: bool,
        analysis: &mut Analysis,
    ) -> CrossingHistoryResult {
        let title = self.title.clone();
        let ((calculate, export, back), input) = DesignerDialog::new(DIALOG_ID, &title, CLIENT)
            .cancel_button(true)
            .show(ctx, |ui, client| self.body(ui, client.rect, idle, analysis));
        if back || input.close || input.escape {
            CrossingHistoryResult::Back
        } else if calculate {
            CrossingHistoryResult::Calculate
        } else if export
            && self
                .result
                .as_ref()
                .is_some_and(|r| !r.crossings.is_empty())
        {
            CrossingHistoryResult::Export
        } else {
            CrossingHistoryResult::Open
        }
    }

    /// The caption: "Path Crossing History: <my> >>> <dx>" (`CrossingHistoryDlg.cs:54`).
    pub fn caption(&self) -> &str {
        &self.title
    }

    /// The Designer controls; returns whether Calculate, Export and Back were clicked.
    fn body(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        idle: bool,
        analysis: &mut Analysis,
    ) -> (bool, bool, bool) {
        // `ch_Crossing_History` docks Fill: the client above `panel1`.
        let chart_rect = designer_rect(r, [0, 0], [893, 416]);
        trace::scope(ui, "ch_Crossing_History", chart_rect, |ui| {
            chart(ui, chart_rect, self.result.as_deref());
        });
        let p = designer_rect(r, [0, 416], [893, 100]);
        let clicked = trace::scope(ui, "panel1", p, |ui| {
            widgets::grown_checkbox(
                ui,
                "cb_Analysis_CrossingHistory_WithSignlaLevel",
                "Consider crossings with recorded signal level only",
                &mut analysis.crossing_with_signal_level,
                designer_rect(p, [12, 21], [258, 17]),
                designer_rect(p, [616, 0], [0, 0]).left(),
            );
            let gap = designer_rect(p, [318, 49], [60, 20]);
            let label1 = widgets::auto_label(
                ui,
                "label1",
                "Timespan within two crossings considered as ambiguous:",
                designer_rect(p, [9, 51], [276, 13]),
                gap.left(),
            );
            // `Minimum`/`Maximum` are the WinForms defaults 0..100 (`Designer.cs:113-118`); a
            // stored value outside them is kept until the user types.
            whole_number(
                ui,
                "ud_Analysis_AmbiguousGap",
                &mut analysis.crossing_ambiguous_gap_s,
                GAP_RANGE,
                gap,
            )
            .labelled_by(label1.id);
            let calculate_rect = designer_rect(p, [616, 41], [75, 23]);
            widgets::auto_label(
                ui,
                "label2",
                "secs.",
                designer_rect(p, [393, 51], [32, 13]),
                calculate_rect.left(),
            );
            let calculate = ui
                .add_enabled_ui(idle && !self.running, |ui| {
                    widgets::grown_button(ui, "btn_History_Calculate", "Calculate", calculate_rect)
                })
                .inner
                .clicked();
            let can_export = idle && !self.running && self.result.is_some();
            let export = ui
                .add_enabled_ui(can_export, |ui| {
                    widgets::grown_button(
                        ui,
                        "btn_History_Export",
                        "Export to CSV",
                        designer_rect(p, [697, 41], [92, 23]),
                    )
                })
                .inner
                .clicked();
            let back = widgets::grown_button(
                ui,
                "btn_History_Cancel",
                "Back",
                designer_rect(p, [795, 41], [75, 23]),
            )
            .clicked();
            (calculate, export, back)
        });
        // A failure shows once, as the status text "error: …" (`on_job_event`).
        widgets::status_strip(
            ui,
            "ss_Main",
            "tsl_Main",
            &self.status,
            designer_rect(r, [0, 516], [893, 22]),
        );
        clicked
    }
}

/// `ch_Crossing_History` at `rect`: the crossings per second, lo (everything but potential 100)
/// blue, hi red (`CrossingHistoryDlg.cs:278-300`); empty before the first result.
fn chart(ui: &mut egui::Ui, rect: Rect, r: Option<&CrossingResult>) {
    let series = r.and_then(|r| {
        let (first, last) = (r.count_hi.first()?, r.count_hi.last()?);
        Some((r, first.0, last.0))
    });
    let start = series.map(|(_, first, _)| first);
    let dark = ui.visuals().dark_mode;
    let x_axis = AxisHints::new_x().formatter(move |mark, _| match start {
        Some(start) => {
            let t = start + chrono::Duration::seconds(mark.value as i64);
            t.format("%Y-%m-%d\n%H:%M:%S").to_string()
        }
        None => String::new(),
    });
    let plot = Plot::new("crossing_history_chart")
        .width(rect.width())
        .height(rect.height())
        .allow_scroll(false)
        .custom_x_axes(vec![palette::chart_axis(x_axis, Axis::X, dark)])
        .custom_y_axes(vec![palette::chart_axis(
            AxisHints::new_y().label("crossings"),
            Axis::Y,
            dark,
        )]);
    let (lo, hi) = (
        palette::CHART_COUNT_LO.of(ui),
        palette::CHART_COUNT_HI.of(ui),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        plot.show(ui, |pu| {
            let Some((r, first, last)) = series else {
                return;
            };
            let origin = first.timestamp();
            // one second is invisible over hours: widen the bars with the span
            let width = (((last.timestamp() - origin) as f64) / 400.0).max(1.0);
            let bars = |v: &[(DateTime<Utc>, u32)]| -> Vec<Bar> {
                v.iter()
                    .map(|(t, n)| {
                        Bar::new((t.timestamp() - origin) as f64, f64::from(*n)).width(width)
                    })
                    .collect()
            };
            pu.bar_chart(BarChart::new("Count_Lo", bars(&r.count_lo)).color(lo));
            pu.bar_chart(BarChart::new("Count_Hi", bars(&r.count_hi)).color(hi));
        });
    });
}

/// Crossing History button (MapDlg.cs:6827-6837): needs a loaded history with `max > min`.
pub fn open(state: &mut AppState) {
    if state.data_dir.is_none() {
        state.status = "No data directory".into();
        return;
    }
    let Some(h) = &state.history else { return };
    if h.max <= h.min || h.data.positions.is_empty() {
        return;
    }
    let s = &state.settings;
    let mut dlg = CrossingHistoryDlg::new(h.min, h.max, h.data.oldest, &s.my_call, &s.dx_call);
    dlg.instance = state.analysis_ui.next_instance();
    dlg.status = START.into();
    state.analysis_ui.crossing_dlg = Some(dlg);
}

/// Draw the dialog and act on what the user did; called every frame by the analysis tab.
pub fn show(ctx: &egui::Context, state: &mut AppState) {
    let Some(mut dlg) = state.analysis_ui.crossing_dlg.take() else {
        return;
    };
    let Some(h) = &state.history else {
        // HISTORY was left: nothing to calculate on
        return;
    };
    let data = h.data.clone();
    let idle = analysis_enabled(state).crossing;
    let owner = JobOwner::Crossing {
        instance: dlg.instance,
    };
    // the calculation ended without its result (it was cancelled or superseded): "Cancelled."
    if dlg.running && !state.owns_running_job(owner, dlg.job_id) {
        dlg.cancel();
    }
    match dlg.show(ctx, idle, &mut state.settings.analysis) {
        CrossingHistoryResult::Open => {}
        CrossingHistoryResult::Back => {
            // `FormClosing` cancels the worker; a running export finishes in the app status;
            // never a job that started or ended since
            state.close_dialog_job(owner, dlg.job_id, dlg.exporting);
            return;
        }
        CrossingHistoryResult::Calculate => {
            if idle && !dlg.running {
                let s = &state.settings;
                let params = CrossingParams::from_settings(s, dlg.from, dlg.to, dlg.step_s);
                let job = AnalysisJob::Crossings {
                    data,
                    params: Box::new(params),
                    settings: Box::new(s.clone()),
                };
                dlg.status = CALCULATING.into();
                let id = state.run_owned_job(job, owner);
                dlg.begin(id);
            }
        }
        CrossingHistoryResult::Export => {
            if let (true, Some(result)) = (idle, dlg.result.clone()) {
                let s = &state.settings;
                let job = AnalysisJob::ExportCrossings {
                    result,
                    gap_s: f64::from(s.analysis.crossing_ambiguous_gap_s),
                    from: dlg.from,
                    to: dlg.to,
                    my_call: s.my_call.clone(),
                    dx_call: s.dx_call.clone(),
                };
                dlg.status = CHECKING.into();
                dlg.job_id = state.run_owned_job(job, owner);
                dlg.exporting = true;
                state.analysis_ui.files = None;
            }
        }
    }
    state.analysis_ui.crossing_dlg = Some(dlg);
}
