//! Unread state belongs to the retained result, not the editor or window focus.

use eframe::egui::{self, RichText};

use super::app::GuiApp;
use super::report_editor::{EditorView, ReportOrigin};
use super::report_run::RunKey;

#[derive(Clone)]
pub(super) struct Ready {
    pub completed: chrono::DateTime<chrono::Local>,
    errors: bool,
    partial: bool,
}

impl Ready {
    pub fn new(result: &crate::report::model::ReportResult) -> Self {
        Self {
            completed: chrono::Local::now(),
            errors: !result.errors.is_empty()
                || result.rows.iter().any(|r| !r.errors.is_empty())
                || result.baseline_errors.values().any(|e| !e.is_empty()),
            partial: result.partial.is_some(),
        }
    }

    fn outcome<'a>(&self, s: &'a crate::i18n::Strings) -> &'a str {
        if self.partial {
            s.gui_ready_partial
        } else if self.errors {
            s.gui_ready_failed
        } else {
            s.gui_ready_complete
        }
    }
}

#[derive(Clone)]
pub(super) struct Location {
    pub report: crate::report::Report,
    pub session_index: Option<usize>,
}

impl GuiApp {
    #[cfg(any(target_os = "macos", test))]
    pub(super) fn sync_ready_badge(&mut self, set_badge: impl FnOnce(Option<&str>)) {
        let count = self
            .report_runs
            .values()
            .filter(|run| run.ready.is_some() && run.location.is_some())
            .count()
            + usize::from(
                self.report_editor
                    .as_ref()
                    .is_some_and(|ed| ed.ready.is_some()),
            );
        if self.ready_badge_count != Some(count) {
            let label = (count > 0).then(|| count.to_string());
            set_badge(label.as_deref());
            self.ready_badge_count = Some(count);
        }
    }

    pub(super) fn update_parked_report_source(
        &mut self,
        report: &crate::report::Report,
        session_index: Option<usize>,
    ) {
        for run in self.report_runs.values_mut() {
            if let Some(location) = &mut run.location
                && (session_index.is_some() && location.session_index == session_index
                    || report.path.is_some() && location.report.path == report.path)
            {
                let id = location.report.id;
                location.report = report.clone();
                location.report.id = id;
            }
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn set_dock_badge(label: Option<&str>) {
        use objc2::MainThreadMarker;
        use objc2_app_kit::NSApplication;
        use objc2_foundation::NSString;

        // Called only by eframe's native UI callback, never by report workers or
        // headless render tests: AppKit requires the application's main thread.
        let main_thread = MainThreadMarker::new().expect("the GUI runs on the main thread");
        let label = label.map(NSString::from_str);
        NSApplication::sharedApplication(main_thread)
            .dockTile()
            .setBadgeLabel(label.as_deref());
    }

    fn ready_results(&self) -> Vec<(RunKey, Ready, Location)> {
        let mut results: Vec<_> = self
            .report_runs
            .iter()
            .filter_map(|(key, run)| Some((key.clone(), run.ready.clone()?, run.location.clone()?)))
            .collect();
        if let Some(ed) = &self.report_editor
            && let Some(ready) = &ed.ready
        {
            results.push((ed.run_key(), ready.clone(), ed.run_location()));
        }
        results.sort_by(|a, b| {
            b.1.completed
                .cmp(&a.1.completed)
                .then_with(|| a.2.report.name.cmp(&b.2.report.name))
        });
        results
    }

    pub(super) fn report_ready(
        &self,
        path: Option<&std::path::Path>,
        session: Option<usize>,
    ) -> bool {
        let matches = |location: &Location| {
            path.is_some_and(|p| location.report.path.as_deref() == Some(p))
                || session.is_some() && location.session_index == session
        };
        self.report_editor.as_ref().is_some_and(|ed| {
            ed.ready.is_some()
                && (path.is_some_and(|p| ed.report.path.as_deref() == Some(p))
                    || matches!(ed.origin, ReportOrigin::Session(i) if session == Some(i)))
        }) || self
            .report_runs
            .values()
            .any(|r| r.ready.is_some() && r.location.as_ref().is_some_and(matches))
    }
}

#[cfg(test)]
mod tests {
    use super::super::report_run::{RunUpdate, test_handle};
    use super::*;
    use crate::report::model::{ReportResult, ReportRow};

    fn app() -> GuiApp {
        super::super::requests::tests::redirect_saved_state();
        GuiApp::for_test(crate::session::Session::default())
    }

    fn report(path: &str) -> crate::report::Report {
        let mut r =
            crate::report::Report::from_text("same name", crate::report::report::SCRATCH_TEMPLATE);
        r.path = Some(path.into());
        r
    }

    fn result() -> ReportResult {
        ReportResult {
            finalized: true,
            rows: vec![ReportRow::default()],
            ..Default::default()
        }
    }

    fn frame(app: &mut GuiApp, ctx: &egui::Context, focused: bool) {
        let _ = ctx.run_ui(
            egui::RawInput {
                focused,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 850.0),
                )),
                ..Default::default()
            },
            |ui| super::super::report_editor::ui(app, ui),
        );
    }

    #[test]
    fn dock_badge_tracks_unread_results_and_clears_after_viewing() {
        let mut app = app();
        let mut labels = Vec::new();
        let mut sync = |app: &mut GuiApp| {
            app.sync_ready_badge(|label| labels.push(label.map(str::to_owned)));
            assert_eq!(app.ready_badge_count, Some(app.ready_results().len()));
        };
        sync(&mut app);
        sync(&mut app);

        app.open_report_editor(ReportOrigin::Workspace, report("/workspace/one.trail"));
        let (handle, tx) = test_handle();
        app.report_editor.as_mut().unwrap().run = Some(handle);
        sync(&mut app); // A running report is not ready.
        tx.send(RunUpdate::Done(result())).unwrap();
        let ctx = egui::Context::default();
        frame(&mut app, &ctx, false);
        sync(&mut app);
        sync(&mut app);

        app.close_report_editor();
        sync(&mut app); // Parking a result must not duplicate it.
        app.open_report_editor(ReportOrigin::Workspace, report("/workspace/two.trail"));
        let (handle, tx) = test_handle();
        app.report_editor.as_mut().unwrap().run = Some(handle);
        app.close_report_editor();
        tx.send(RunUpdate::Done(result())).unwrap();
        let second = RunKey::Path("/workspace/two.trail".into());
        app.report_runs.get_mut(&second).unwrap().pump();
        sync(&mut app);

        app.open_ready_result(&second);
        sync(&mut app); // Navigation alone does not acknowledge the result.
        frame(&mut app, &ctx, true);
        sync(&mut app);
        app.open_ready_result(&RunKey::Path("/workspace/one.trail".into()));
        frame(&mut app, &ctx, true);
        sync(&mut app);
        sync(&mut app);

        assert_eq!(
            labels,
            vec![
                None,
                Some("1".into()),
                Some("2".into()),
                Some("1".into()),
                None
            ],
            "clear initially and at zero; update only when the unread count changes"
        );
    }

    #[test]
    fn only_focused_visible_results_acknowledge_a_completion() {
        let mut app = app();
        app.open_report_editor(ReportOrigin::Workspace, report("/workspace/one.trail"));
        let (handle, tx) = test_handle();
        let ed = app.report_editor.as_mut().unwrap();
        ed.run = Some(handle);
        ed.view = EditorView::Results;
        tx.send(RunUpdate::Done(result())).unwrap();
        let ctx = egui::Context::default();
        frame(&mut app, &ctx, false);
        assert_eq!(app.ready_results().len(), 1);
        for view in [EditorView::Source, EditorView::Blocks] {
            app.report_editor.as_mut().unwrap().view = view;
            frame(&mut app, &ctx, true);
            assert_eq!(app.ready_results().len(), 1);
        }
        app.report_editor.as_mut().unwrap().view = EditorView::Results;
        app.dialog = Some(super::super::app::Dialog::AllChanges);
        frame(&mut app, &ctx, true);
        assert_eq!(app.ready_results().len(), 1, "a modal obscures the result");
        app.dialog = None;
        frame(&mut app, &ctx, true);
        assert!(app.ready_results().is_empty());
        assert!(app.report_editor.as_ref().unwrap().result.is_some());

        let (handle, tx) = test_handle();
        app.report_editor.as_mut().unwrap().run = Some(handle);
        tx.send(RunUpdate::Done(result())).unwrap();
        frame(&mut app, &ctx, false);
        assert_eq!(
            app.ready_results().len(),
            1,
            "a newer completion is unread again"
        );
        frame(&mut app, &ctx, false);
        assert_eq!(
            app.ready_results().len(),
            1,
            "polling does not duplicate the completion"
        );
    }

    #[test]
    fn parked_results_with_duplicate_names_open_and_clear_independently() {
        let mut app = app();
        for path in ["/one/same.trail", "/two/same.trail"] {
            app.open_report_editor(ReportOrigin::Workspace, report(path));
            let (handle, tx) = test_handle();
            app.report_editor.as_mut().unwrap().run = Some(handle);
            app.close_report_editor();
            tx.send(RunUpdate::Done(result())).unwrap();
            let parked = app.report_runs.get_mut(&RunKey::Path(path.into())).unwrap();
            assert!(!parked.pump());
            assert!(!parked.pump());
            assert!(app.report_ready(Some(std::path::Path::new(path)), None));
        }
        assert_eq!(app.ready_results().len(), 2);
        let key = RunKey::Path("/two/same.trail".into());
        app.open_ready_result(&key);
        assert_eq!(app.report_editor.as_ref().unwrap().run_key(), key);
        assert_eq!(
            app.ready_results().len(),
            2,
            "navigation alone does not acknowledge"
        );
        frame(&mut app, &egui::Context::default(), true);
        assert_eq!(app.ready_results().len(), 1);
        assert_eq!(
            app.ready_results()[0].0,
            RunKey::Path("/one/same.trail".into())
        );
        app.close_report_editor();
        assert_eq!(
            app.ready_results().len(),
            1,
            "parking a read result does not mark it unread"
        );
    }

    #[test]
    fn unsaved_session_reports_retain_their_result_identity_when_reopened() {
        let mut app = app();
        let report =
            crate::report::Report::from_text("scratch", crate::report::report::SCRATCH_TEMPLATE);
        app.session
            .reports
            .push(crate::persistence::PersistedReport::from_report(&report));
        app.open_report_editor(ReportOrigin::Session(0), report);
        let key = app.report_editor.as_ref().unwrap().run_key();
        let (handle, tx) = test_handle();
        app.report_editor.as_mut().unwrap().run = Some(handle);
        app.close_report_editor();
        tx.send(RunUpdate::Done(result())).unwrap();
        app.report_runs.get_mut(&key).unwrap().pump();
        assert!(app.report_ready(None, Some(0)));
        let restored = app.session.reports[0].clone().into_report();
        app.open_report_editor(ReportOrigin::Session(0), restored);
        assert_eq!(app.report_editor.as_ref().unwrap().run_key(), key);
        assert!(app.report_editor.as_ref().unwrap().result.is_some());
        assert_eq!(app.ready_results().len(), 1);
        assert!(app.report_runs.is_empty());
    }

    #[test]
    fn result_outcomes_include_execution_errors_and_partial_outputs() {
        let app = app();
        let mut r = result();
        r.rows[0].errors.push("request failed".into());
        assert_eq!(
            Ready::new(&r).outcome(&app.strings),
            app.strings.gui_ready_failed
        );
        r.rows[0].errors.clear();
        r.baseline_errors.insert(0, vec!["baseline failed".into()]);
        assert_eq!(
            Ready::new(&r).outcome(&app.strings),
            app.strings.gui_ready_failed
        );
        r.partial = Some(crate::report::model::Partial {
            rows_completed: 1,
            rows_planned: 2,
        });
        assert_eq!(
            Ready::new(&r).outcome(&app.strings),
            app.strings.gui_ready_partial
        );
    }
}

impl GuiApp {
    pub(super) fn open_ready_result(&mut self, key: &RunKey) {
        if !self
            .report_editor
            .as_ref()
            .is_some_and(|ed| ed.run_key() == *key)
        {
            let Some(location) = self.report_runs.get(key).and_then(|r| r.location.clone()) else {
                self.session.status = Some(crate::i18n::Status::Error(
                    self.strings.gui_ready_missing.into(),
                ));
                return;
            };
            let origin = if let Some(index) = location.session_index {
                ReportOrigin::Session(index)
            } else {
                if let Some(path) = &location.report.path
                    && let Some(ci) = self.session.collections.iter().position(|c| {
                        c.workspace_root
                            .as_ref()
                            .is_some_and(|root| path.starts_with(root))
                    })
                {
                    self.session.activate_tab(ci);
                    self.session.collections[ci].workspace_selected = Some(path.clone());
                }
                ReportOrigin::Workspace
            };
            self.open_report_editor(origin, location.report);
        }
        if let Some(ed) = &mut self.report_editor {
            ed.view = EditorView::Results;
            ed.dry_run = None;
        }
        self.focus = super::Focus::Main;
    }
}

pub(super) fn menu(app: &mut GuiApp, ui: &mut egui::Ui) {
    let results = app.ready_results();
    let mut open = None;
    ui.menu_button(
        format!(
            "{} {} ({})",
            super::icons::READY,
            app.strings.gui_ready_results,
            results.len()
        ),
        |ui| {
            ui.set_max_width(480.0);
            if results.is_empty() {
                ui.label(app.strings.gui_ready_empty);
            }
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    for (key, ready, location) in &results {
                        ui.push_id(key, |ui| {
                            if super::widgets::selectable_row(
                                ui,
                                false,
                                RichText::new(&location.report.name).strong(),
                            )
                            .clicked()
                            {
                                open = Some(key.clone());
                                ui.close();
                            }
                            let origin = location
                                .report
                                .path
                                .as_ref()
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| app.strings.gui_ready_session.to_string());
                            ui.label(RichText::new(origin).small().color(app.theme.dim));
                            ui.label(format!(
                                "{} · {}",
                                ready.completed.format("%H:%M:%S"),
                                ready.outcome(&app.strings)
                            ));
                            ui.separator();
                        });
                    }
                });
        },
    )
    .response
    .on_hover_text(app.strings.gui_ready_hint);
    if let Some(key) = open {
        app.open_ready_result(&key);
    }
}
