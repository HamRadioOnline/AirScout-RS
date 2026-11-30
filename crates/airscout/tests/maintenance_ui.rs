//! Maintenance dialogs through egui_kittest: Options Database tab, table list, station delete.
mod maint_common;
use airscout::app::AppState;
use airscout::jobs::JobEvent;
use airscout::maintenance::{DbId, MaintenanceJob};
use airscout::services::ServiceEvent;
use airscout::ui::dialogs::db_maintenance::find_next;
use airscout::ui::dialogs::delete_station::DeleteStationDlg;
use airscout::ui::forms::trace;
use airscout::ui::options::OptionsTab;
use eframe::egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use maint_common::*;
#[test]
fn options_database_tab_buttons_ask_first() {
    let (mut h, rec) = harness();
    h.get_by_label("Options").click();
    h.run();
    // opening the dialog reads the sizes
    assert!(matches!(rec.0.borrow().maint[0].1, MaintenanceJob::Sizes));
    let id = rec.0.borrow().maint[0].0;
    h.state_mut().on_event(ServiceEvent::Job {
        id,
        event: JobEvent::Sizes(
            DbId::all()
                .into_iter()
                .map(|d| (d, format!("/data/{}", d.file_name()), 2.0))
                .collect(),
        ),
    });
    h.state_mut().options_dlg.as_mut().unwrap().tab = OptionsTab::Database;
    h.run();
    h.get_by_label("total:");
    h.get_by_label("Delete All Elevation Paths").click();
    h.run();
    assert_eq!(rec.0.borrow().maint.len(), 1, "asked, not run");
    h.get_by_label_contains("delete all precalculated elevation paths");
    h.get_by_label("No").click();
    h.run();
    assert_eq!(rec.0.borrow().maint.len(), 1);
    h.get_by_label("Delete All Elevation Paths").click();
    h.run();
    h.get_by_label("Yes").click();
    h.run();
    let log = rec.0.borrow();
    assert_eq!(log.maint.len(), 2);
    assert_eq!(log.maint[1].1, MaintenanceJob::DeleteElevationPaths);
}

#[test]
fn maintenance_dialog_delete_all_and_view_ask_first() {
    let (mut h, rec) = harness();
    h.state_mut().open_db_maintenance(DbId::Stations);
    h.run();
    assert_eq!(
        rec.0.borrow().maint[0].1,
        MaintenanceJob::Tables(DbId::Stations)
    );
    let id = rec.0.borrow().maint[0].0;
    h.state_mut().on_event(ServiceEvent::Job {
        id,
        event: JobEvent::Tables(
            DbId::Stations,
            vec![("Location".into(), "Holds location information.".into(), 3)],
        ),
    });
    h.run();
    h.get_by_label("Holds location information.");
    // The form has no Close button: its × closes it (D-051).
    assert_eq!(
        h.query_all_by_role_and_label(Role::Button, "Close").count(),
        0
    );
    h.get_by_label("Delete All").click();
    h.run();
    h.get_by_label_contains("Do you really want to delete all entries of table Location?");
    assert_eq!(rec.0.borrow().maint.len(), 1);
    h.get_by_label("No").click();
    h.run();
    assert_eq!(rec.0.borrow().maint.len(), 1, "No deletes nothing");
    h.get_by_label("Delete All").click();
    h.run();
    h.get_by_label("Yes").click();
    h.run();
    assert_eq!(
        rec.0.borrow().maint[1].1,
        MaintenanceJob::ClearTable(DbId::Stations, "Location".into())
    );
    // the answer refreshes the counts
    let id = rec.0.borrow().maint[1].0;
    h.state_mut().on_event(ServiceEvent::Job {
        id,
        event: JobEvent::Tables(
            DbId::Stations,
            vec![("Location".into(), "Holds location information.".into(), 0)],
        ),
    });
    h.run();
    // View: CAUTION first, then a read-only grid
    h.get_by_label("View").click();
    h.run();
    h.get_by_label_contains("CAUTION! Pressing \"View\"");
    h.get_by_label("Yes").click();
    h.run();
    assert_eq!(
        rec.0.borrow().maint[2].1,
        MaintenanceJob::View(DbId::Stations, "Location".into())
    );
    let id = rec.0.borrow().maint[2].0;
    h.state_mut().on_event(ServiceEvent::Job {
        id,
        event: JobEvent::View {
            columns: vec!["Call".into(), "Loc".into()],
            rows: vec![vec!["TE1ST".into(), "JO00AA".into()]],
            total: 1,
        },
    });
    h.run();
    h.get_by_label("Edit Database");
    h.get_by_label("TE1ST");
    h.get_by_label("Find next (F3)");
}

/// The table read and a failed job show in the status strip (`ss_Main`/`tsl_Status`), not in
/// labels of their own.
#[test]
fn maintenance_dialog_status_in_strip() {
    let (mut h, rec) = harness();
    trace::enable(&h.ctx);
    h.state_mut().open_db_maintenance(DbId::Stations);
    h.run();
    assert_eq!(status(&mut h), "reading tables ...");
    let id = rec.0.borrow().maint[0].0;
    h.state_mut().on_event(ServiceEvent::Job {
        id,
        event: JobEvent::Failed("no database".into()),
    });
    h.run();
    assert_eq!(status(&mut h), "no database");
}

/// A successful read of no tables ends the read: `tsl_Status` goes back to the Designer text
/// "Status" instead of "reading tables ..." for good (`maintenance.rs` can return no tables).
#[test]
fn maintenance_dialog_empty_table_read_ends_the_read() {
    let (mut h, rec) = harness();
    trace::enable(&h.ctx);
    h.state_mut().open_db_maintenance(DbId::Stations);
    h.run();
    assert_eq!(status(&mut h), "reading tables ...");
    let id = rec.0.borrow().maint[0].0;
    h.state_mut().on_event(ServiceEvent::Job {
        id,
        event: JobEvent::Tables(DbId::Stations, Vec::new()),
    });
    h.run();
    assert_eq!(status(&mut h), "Status");
}

/// The text of `tsl_Status`, in `ss_Main`, in the last pass.
fn status(h: &mut egui_kittest::Harness<'static, airscout::app::AppState>) -> String {
    trace::take(&h.ctx);
    h.step();
    let t = trace::take(&h.ctx);
    let e = t
        .iter()
        .find(|e| e.name == "tsl_Status")
        .expect("tsl_Status drawn");
    assert_eq!(e.path, ["ss_Main"]);
    e.text.clone()
}

#[test]
fn find_next_wraps_and_ignores_case() {
    let rows: Vec<Vec<String>> = [["te1st", "JO00AA"], ["XX9", "te1xx"], ["AB", "CD"]]
        .iter()
        .map(|r| r.iter().map(|s| s.to_string()).collect())
        .collect();
    assert_eq!(find_next(&rows, "TE1", None), Some(((0, 0), false)));
    assert_eq!(find_next(&rows, "TE1", Some((0, 0))), Some(((1, 1), false)));
    // after the last hit it wraps to the first
    assert_eq!(find_next(&rows, "TE1", Some((1, 1))), Some(((0, 0), true)));
    assert_eq!(find_next(&rows, "ab", Some((1, 0))), Some(((2, 0), false)));
    assert_eq!(find_next(&rows, "zzz", None), None);
    assert_eq!(find_next(&rows, "", None), None);
    assert_eq!(find_next(&[], "a", None), None);
}

/// The open station dialog of `h`.
fn dlg<'a>(h: &'a mut Harness<'static, AppState>) -> &'a mut DeleteStationDlg {
    h.state_mut().maint.station_dlg.as_mut().unwrap()
}

#[test]
fn delete_station_dialog_looks_up_and_asks_first() {
    let (mut h, rec) = harness();
    h.state_mut().open_delete_station();
    h.run();
    // one character: the drop-down asks nothing
    dlg(&mut h).call = "T".into();
    assert_eq!(dlg(&mut h).dropdown_query(), None);
    h.run();
    assert!(rec.0.borrow().maint.is_empty());
    // typing asks nothing; the drop-down asks for the field
    dlg(&mut h).call = "TE1".into();
    h.run();
    assert!(rec.0.borrow().maint.is_empty());
    assert_eq!(dlg(&mut h).dropdown_query(), Some("%TE1%".into()));
    h.run();
    assert_eq!(
        rec.0.borrow().maint[0].1,
        MaintenanceJob::Locations("%TE1%".into())
    );
    let id = rec.0.borrow().maint[0].0;
    h.state_mut().on_event(ServiceEvent::Job {
        id,
        event: JobEvent::Locations(vec![
            ("TE1ST".into(), "JO00AA".into()),
            ("TE1ST".into(), "JO00AB".into()),
            ("TE1XY".into(), "JO00CC".into()),
        ]),
    });
    h.run();
    // picking the call from the list keeps the matches: the locators of that call only
    h.get_by_role_and_label(Role::ComboBox, "Call:").click();
    h.run();
    h.get_by_label("TE1ST").click();
    h.run();
    {
        let st = h.state().maint.station_dlg.as_ref().unwrap();
        assert_eq!(st.call, "TE1ST");
        assert_eq!(st.locs().cloned().collect::<Vec<_>>(), ["JO00AA", "JO00AB"]);
        assert_eq!(st.loc, "JO00AA");
    }
    h.get_by_label_contains("CAUTION: You can only remove own entries permanently.");
    // the second opening of the list asked again; answer it
    let id = rec.0.borrow().maint.last().unwrap().0;
    h.state_mut().on_event(ServiceEvent::Job {
        id,
        event: JobEvent::Locations(vec![]),
    });
    h.run();
    h.get_by_label("Delete").click();
    h.run();
    assert!(
        rec.0
            .borrow()
            .maint
            .iter()
            .all(|(_, j)| !matches!(j, MaintenanceJob::DeleteStation { .. })),
        "asked, not run"
    );
    h.get_by_label("Yes").click();
    h.run();
    let log = rec.0.borrow();
    assert_eq!(
        log.maint.last().unwrap().1,
        MaintenanceJob::DeleteStation {
            call: "TE1ST".into(),
            loc: "JO00AA".into()
        }
    );
    drop(log);
    // its answer clears the selection, and the next drop-down asks again
    answer(&mut h, &rec, &MaintenanceJob::Sizes);
    h.run();
    assert_eq!(h.state().maint.station_dlg.as_ref().unwrap().loc, "");
    assert_eq!(dlg(&mut h).dropdown_query(), Some("%TE1ST%".into()));
    h.run();
    assert_eq!(
        rec.0.borrow().maint.last().unwrap().1,
        MaintenanceJob::Locations("%TE1ST%".into())
    );
}

#[test]
fn options_ok_cancel_disabled_while_destructive_job_runs() {
    let (mut h, rec) = harness();
    h.get_by_label("Options").click();
    h.run();
    // finish the Sizes read (a read never disables OK/Cancel)
    let id = rec.0.borrow().maint[0].0;
    h.state_mut().on_event(ServiceEvent::Job {
        id,
        event: JobEvent::Sizes(Vec::new()),
    });
    h.run();
    assert!(!h.get_by_label("OK").accesskit_node().is_disabled());

    // a destructive delete disables OK/Cancel until it ends (#155)
    h.state_mut().options_dlg.as_mut().unwrap().tab = OptionsTab::Database;
    h.run();
    h.get_by_label("Delete All Elevation Paths").click();
    h.run();
    h.get_by_label("Yes").click();
    h.run();
    assert_eq!(rec.0.borrow().maint.len(), 2, "Sizes then the delete");
    assert!(h.get_by_label("OK").accesskit_node().is_disabled());
    assert!(h.get_by_label("Cancel").accesskit_node().is_disabled());

    // its answer re-enables them
    let id = rec.0.borrow().maint[1].0;
    h.state_mut().on_event(ServiceEvent::Job {
        id,
        event: JobEvent::Done("0 elevation paths deleted".into()),
    });
    h.run();
    assert!(!h.get_by_label("OK").accesskit_node().is_disabled());
    assert!(!h.get_by_label("Cancel").accesskit_node().is_disabled());
}

#[test]
fn copyright_and_license_windows() {
    let (mut h, _rec) = harness();
    h.get_by_label("Options").click();
    h.run();
    h.state_mut().options_dlg.as_mut().unwrap().tab = OptionsTab::Globe;
    h.run();
    assert_eq!(
        h.get_all_by_label("Licence/Copyright \nInformation")
            .count(),
        1
    );
    h.get_by_label("Licence/Copyright \nInformation").click();
    h.run();
    h.get_by_label("GLOBE Copyright Information");
    h.get_by_label_contains("GLOBE Task Team and others");
    // ElevationCopyrightDlg has no buttons: its × (drawn last, above Options) closes it.
    h.get_all_by_label("×").last().unwrap().click();
    h.run();
    assert!(h.query_by_label("GLOBE Copyright Information").is_none());
    h.state_mut().options_dlg.as_mut().unwrap().tab = OptionsTab::Info;
    h.run();
    h.get_by_label("Click here to see the complete license information.")
        .click();
    h.run();
    h.get_by_label("LicenseDlg");
    h.get_by_label_contains("GNU GENERAL PUBLIC LICENSE");
}
