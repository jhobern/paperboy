//! Session-wide source review. Destinations are captured explicitly so a file
//! picker cannot save whichever tab happens to be active when it returns.

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};

use super::app::{Dialog, GuiApp};
use super::report_editor::ReportOrigin;
use crate::i18n::Status;

#[derive(Clone)]
pub(super) enum Document {
    Collection { id: u64, path: Option<PathBuf> },
    Environment { id: u64, path: Option<PathBuf> },
    OpenReport { id: u64, path: Option<PathBuf> },
    ParkedReport { id: u64, path: PathBuf },
    SessionReport { index: usize, path: Option<PathBuf> },
}

struct Group {
    document: Document,
    name: String,
    kind: &'static str,
    requests: Vec<(usize, String)>,
    structure: bool,
    source: bool,
    overrides: bool,
}

impl Document {
    pub(super) fn path(&self) -> Option<&Path> {
        match self {
            Self::Collection { path, .. }
            | Self::Environment { path, .. }
            | Self::OpenReport { path, .. }
            | Self::SessionReport { path, .. } => path.as_deref(),
            Self::ParkedReport { path, .. } => Some(path),
        }
    }

    fn collection_index(&self, app: &GuiApp) -> Result<usize, String> {
        let Self::Collection { id, path } = self else {
            unreachable!()
        };
        app.session
            .collections
            .iter()
            .position(|c| {
                c.id == *id
                    && (c.path == *path
                        || path
                            .as_ref()
                            .is_some_and(|p| c.workspace_pending.contains_key(p)))
            })
            .ok_or_else(|| app.strings.changes_stale.into())
    }

    fn source(&self, app: &GuiApp) -> Result<String, String> {
        let stale = || app.strings.changes_stale.to_string();
        match self {
            Self::Collection { path, .. } => {
                let ci = self.collection_index(app)?;
                let col = &app.session.collections[ci];
                if col.path == *path {
                    if app.code_edit.key.is_some_and(|(c, _, _)| c == ci)
                        && app.code_edit.error.is_some()
                    {
                        return Err(app.strings.gui_code_parse_error.into());
                    }
                    Ok(col.to_hurl())
                } else {
                    col.workspace_pending
                        .get(path.as_ref().ok_or_else(stale)?)
                        .map(|entries| crate::hurl::collection_to_hurl(entries))
                        .ok_or_else(stale)
                }
            }
            Self::Environment { id, path } => app
                .session
                .global_envs
                .iter()
                .find(|e| e.id == *id && e.path == *path)
                .map(|e| e.to_vars_text())
                .ok_or_else(stale),
            Self::OpenReport { id, path } => app
                .report_editor
                .as_ref()
                .filter(|e| e.report.id == *id && e.report.path == *path)
                .map(|e| e.report.text.clone())
                .ok_or_else(stale),
            Self::ParkedReport { id, path } => app
                .report_pending
                .get(path)
                .filter(|r| r.id == *id)
                .map(|r| r.text.clone())
                .ok_or_else(stale),
            Self::SessionReport { index, path } => app
                .session
                .reports
                .get(*index)
                .filter(|r| r.path.as_deref().map(Path::new) == path.as_deref())
                .map(|r| r.text.clone())
                .ok_or_else(stale),
        }
    }

    fn review(self, app: &mut GuiApp, request: Option<usize>) -> Result<(), String> {
        match &self {
            Self::Collection { path, .. } => {
                let ci = self.collection_index(app)?;
                if app.session.collections[ci].path != *path {
                    // Switching files would overwrite the one Code draft buffer.
                    if app.code_edit.error.is_some() {
                        return Err(app.strings.gui_code_parse_error.into());
                    }
                    let path = path
                        .clone()
                        .ok_or_else(|| app.strings.changes_stale.to_string())?;
                    app.session.collections[ci]
                        .load_workspace_file(path)
                        .map_err(|e| e.to_string())?;
                    app.code_edit = Default::default();
                }
                app.open_request_changes(
                    ci,
                    request.ok_or_else(|| app.strings.changes_no_target.to_string())?,
                );
            }
            Self::Environment { id, .. } => app.open_environment_changes_for(*id),
            Self::OpenReport { .. } => {
                self.source(app)?;
                app.open_report_changes();
            }
            Self::ParkedReport { id, path } => {
                let report = app
                    .report_pending
                    .get(path)
                    .filter(|r| r.id == *id)
                    .cloned()
                    .ok_or_else(|| app.strings.changes_stale.to_string())?;
                let origin = app
                    .session
                    .reports
                    .iter()
                    .position(|r| r.path.as_deref().map(Path::new) == Some(path.as_path()))
                    .map(ReportOrigin::Session)
                    .unwrap_or(ReportOrigin::Workspace);
                app.open_report_editor(origin, report);
                app.open_report_changes();
            }
            Self::SessionReport { index, .. } => {
                self.source(app)?;
                let report = app.session.reports[*index].clone().into_report();
                app.open_report_editor(ReportOrigin::Session(*index), report);
                app.open_report_changes();
            }
        }
        // Opening a report transfers its source out of parked/session storage.
        let document = if matches!(self, Self::ParkedReport { .. } | Self::SessionReport { .. }) {
            let ed = app.report_editor.as_ref().unwrap();
            Self::OpenReport {
                id: ed.report.id,
                path: ed.report.path.clone(),
            }
        } else {
            self
        };
        if let Some(Dialog::Changes(state)) = &mut app.dialog {
            state.overview = Some(document);
        }
        Ok(())
    }

    pub(super) fn request_save(self, app: &mut GuiApp) -> Result<(), String> {
        let text = self.source(app)?;
        let request = SaveRequest {
            document: self,
            text,
        };
        if let Some(path) = request.document.path().map(Path::to_path_buf) {
            return request.save_to(app, &path);
        }
        let (name, extension) = match request.document {
            Self::Collection { .. } => ("collection.hurl", "hurl"),
            Self::Environment { .. } => ("environment.vars", "vars"),
            _ => ("report.trail", "trail"),
        };
        app.request_pick(
            super::filepick::PickKind::Save {
                default_name: name.into(),
                filters: vec![(extension.into(), vec![extension.into()])],
            },
            app.strings.gui_save_ellipsis,
            None,
            super::menu::PickAction::ChangesSave(Box::new(request)),
        );
        Ok(())
    }
}

pub(crate) struct SaveRequest {
    document: Document,
    text: String,
}

impl SaveRequest {
    pub(super) fn save_to(self, app: &mut GuiApp, path: &Path) -> Result<(), String> {
        if self.document.source(app)? != self.text {
            return Err(app.strings.changes_stale.into());
        }
        std::fs::write(path, &self.text).map_err(|e| format!("{}: {e}", path.display()))?;
        match self.document {
            Document::Collection { id, path: original } => {
                let col = app
                    .session
                    .collections
                    .iter_mut()
                    .find(|c| c.id == id)
                    .unwrap();
                if col.path == original {
                    col.path = Some(path.to_path_buf());
                    col.mark_saved();
                    if col.is_workspace() {
                        col.snapshot_loaded_titles();
                    }
                } else if let Some(original) = original {
                    col.workspace_pending.remove(&original);
                    col.workspace_structure_modified.remove(&original);
                    col.workspace_baselines.remove(&original);
                }
            }
            Document::Environment { id, .. } => {
                let env = app
                    .session
                    .global_envs
                    .iter_mut()
                    .find(|e| e.id == id)
                    .unwrap();
                env.path = Some(path.to_path_buf());
                env.mark_saved();
            }
            Document::OpenReport { .. } => {
                let ed = app.report_editor.as_mut().unwrap();
                ed.report.path = Some(path.to_path_buf());
                ed.report.mark_saved();
                if let ReportOrigin::Session(i) = ed.origin {
                    app.session.reports[i] =
                        crate::persistence::PersistedReport::from_report(&ed.report);
                }
            }
            Document::ParkedReport { path: original, .. } => {
                if let Some(mut report) = app.report_pending.remove(&original) {
                    report.mark_saved_text(self.text.clone());
                    app.update_parked_report_source(&report, None);
                }
                for report in &mut app.session.reports {
                    if report.path.as_deref().map(Path::new) == Some(original.as_path()) {
                        report.baseline = Some(self.text.clone());
                    }
                }
            }
            Document::SessionReport { index, .. } => {
                let report = &mut app.session.reports[index];
                report.path = Some(path.to_string_lossy().into_owned());
                report.baseline = Some(self.text);
                let report = report.clone().into_report();
                app.update_parked_report_source(&report, Some(index));
            }
        }
        app.session.save();
        app.session.status = Some(Status::Saved);
        Ok(())
    }
}

fn groups(app: &GuiApp) -> Vec<Group> {
    let mut groups = Vec::new();
    for (ci, col) in app.session.collections.iter().enumerate() {
        let mut add = |path: Option<PathBuf>,
                       entries: &[crate::hurl::HurlEntry],
                       structure: bool,
                       live: bool| {
            let requests: Vec<_> = entries
                .iter()
                .enumerate()
                .filter(|(i, e)| {
                    e.modified
                        || e.user_added
                        || (live
                            && app.code_edit.key.is_some_and(|(c, index, hurl)| {
                                c == ci
                                    && index == *i
                                    && (app.code_edit.error.is_some()
                                        || hurl && app.code_edit.buf != e.to_hurl())
                            }))
                })
                .map(|(i, e)| {
                    (
                        i,
                        if e.title.is_empty() {
                            format!("{} {}", e.method, e.url)
                        } else {
                            e.title.clone()
                        },
                    )
                })
                .collect();
            if !requests.is_empty() || structure {
                groups.push(Group {
                    name: path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|| col.name.clone()),
                    document: Document::Collection { id: col.id, path },
                    kind: app.strings.file_kind_collection,
                    requests,
                    structure,
                    source: true,
                    overrides: false,
                });
            }
        };
        add(col.path.clone(), &col.entries, col.structure_modified, true);
        let mut parked: Vec<_> = col.workspace_pending.iter().collect();
        parked.sort_by_key(|(path, _)| *path);
        for (path, entries) in parked {
            if col.path.as_ref() != Some(path) {
                add(
                    Some(path.clone()),
                    entries,
                    col.workspace_structure_modified.contains(path),
                    false,
                );
            }
        }
    }
    for env in &app.session.global_envs {
        if env.has_local_changes() {
            groups.push(Group {
                document: Document::Environment {
                    id: env.id,
                    path: env.path.clone(),
                },
                name: env.name.clone(),
                kind: app.strings.file_kind_environment,
                requests: Vec::new(),
                structure: false,
                source: env.has_source_changes(),
                overrides: env.vars.iter().any(|v| v.has_runtime_override()),
            });
        }
    }
    let mut report = |document, name| {
        groups.push(Group {
            document,
            name,
            kind: app.strings.file_kind_report,
            requests: Vec::new(),
            structure: false,
            source: true,
            overrides: false,
        })
    };
    let active = app.report_editor.as_ref();
    if let Some(ed) = active
        && ed.report.dirty
    {
        report(
            Document::OpenReport {
                id: ed.report.id,
                path: ed.report.path.clone(),
            },
            ed.report.name.clone(),
        );
    }
    let mut parked: Vec<_> = app.report_pending.iter().collect();
    parked.sort_by_key(|(path, _)| *path);
    for (path, r) in parked {
        if r.dirty && !active.is_some_and(|e| e.report.path.as_ref() == Some(path)) {
            report(
                Document::ParkedReport {
                    id: r.id,
                    path: path.clone(),
                },
                r.name.clone(),
            );
        }
    }
    for (index, r) in app.session.reports.iter().enumerate() {
        let path = r.path.as_deref().map(PathBuf::from);
        if active.is_some_and(|e| {
            matches!(e.origin, ReportOrigin::Session(i) if i == index)
                || path.is_some() && e.report.path == path
        }) || path
            .as_ref()
            .is_some_and(|p| app.report_pending.contains_key(p))
        {
            continue;
        }
        if r.baseline.as_deref() != Some(r.text.as_str()) {
            report(Document::SessionReport { index, path }, r.name.clone());
        }
    }
    groups
}

pub(super) fn show(app: &mut GuiApp, ctx: &egui::Context) {
    let groups = groups(app);
    let mut review = None;
    let mut save = None;
    let mut close = false;
    let frame =
        super::widgets::dialog_resizable(ctx, app.strings.changes_view_all, [780.0, 560.0], |ui| {
            ui.label(app.strings.changes_overview_hint);
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    if groups.is_empty() {
                        ui.label(app.strings.changes_empty);
                    }
                    for (i, group) in groups.iter().enumerate() {
                        ui.push_id(i, |ui| {
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!("{}: {}", group.kind, group.name))
                                        .strong(),
                                );
                                if !matches!(group.document, Document::Collection { .. })
                                    && ui.button(app.strings.changes_view).clicked()
                                {
                                    review = Some((group.document.clone(), None));
                                }
                                if ui
                                    .add_enabled(
                                        group.source,
                                        egui::Button::new(if group.document.path().is_some() {
                                            app.strings.gui_save
                                        } else {
                                            app.strings.gui_save_ellipsis
                                        }),
                                    )
                                    .on_hover_text(app.strings.changes_save_file)
                                    .clicked()
                                {
                                    save = Some(group.document.clone());
                                }
                            });
                            if let Some(path) = group.document.path() {
                                ui.label(
                                    RichText::new(path.display().to_string())
                                        .small()
                                        .color(app.theme.dim),
                                );
                            }
                            if group.structure {
                                ui.colored_label(app.theme.pending, app.strings.changes_structure);
                            }
                            if group.overrides {
                                ui.colored_label(app.theme.pending, app.strings.changes_secret);
                            }
                            for (index, name) in &group.requests {
                                if super::widgets::selectable_row(ui, false, name.as_str())
                                    .clicked()
                                {
                                    review = Some((group.document.clone(), Some(*index)));
                                }
                            }
                        });
                    }
                });
            close = ui.button(app.strings.changes_keep_editing).clicked();
        });
    if close || frame.dismissed {
        return;
    }
    app.dialog = Some(Dialog::AllChanges);
    let result = if let Some((document, request)) = review {
        document.review(app, request)
    } else if let Some(document) = save {
        document.request_save(app)
    } else {
        Ok(())
    };
    if let Err(error) = result {
        app.session.status = Some(Status::Error(error));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> GuiApp {
        super::super::requests::tests::redirect_saved_state();
        GuiApp::for_test(crate::session::Session::default())
    }

    fn edited_entries() -> Vec<crate::hurl::HurlEntry> {
        let mut entries = crate::hurl::parse_hurl("GET https://example.test/old\n");
        entries[0].url = "https://example.test/new".into();
        entries[0].mark_edited();
        entries
    }

    #[test]
    fn overview_includes_parked_structural_and_report_edits_without_duplicates() {
        let mut app = app();
        let col = &mut app.session.collections[0];
        col.entries = edited_entries();
        col.path = Some("workspace/live.hurl".into());
        let parked = PathBuf::from("workspace/parked.hurl");
        col.workspace_pending.insert(parked.clone(), Vec::new());
        col.workspace_structure_modified.insert(parked);
        let mut report = crate::report::Report::from_text("same name", "REQUEST old\n");
        report.path = Some("workspace/report.trail".into());
        report.set_text("REQUEST new\n");
        app.session
            .reports
            .push(crate::persistence::PersistedReport::from_report(&report));
        app.open_report_editor(ReportOrigin::Session(0), report);
        assert_eq!(groups(&app).len(), 3);
        assert!(
            groups(&app)
                .iter()
                .any(|g| g.structure && g.requests.is_empty())
        );
        app.close_report_editor();
        assert_eq!(
            groups(&app).len(),
            3,
            "parked/session copies are one report"
        );

        let report_group = groups(&app)
            .into_iter()
            .find(|g| matches!(g.document, Document::ParkedReport { .. }))
            .unwrap();
        report_group.document.review(&mut app, None).unwrap();
        assert!(matches!(
            app.report_editor.as_ref().unwrap().origin,
            ReportOrigin::Session(0)
        ));
        assert!(matches!(&app.dialog, Some(Dialog::Changes(s)) if s.overview.is_some()));
    }

    #[test]
    fn saving_one_parked_file_preserves_other_edits_and_the_active_document() {
        let mut app = app();
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.hurl");
        let second = dir.path().join("second.hurl");
        let col = &mut app.session.collections[0];
        col.workspace_root = Some(dir.path().into());
        col.path = Some(dir.path().join("live.hurl"));
        col.entries = edited_entries();
        col.workspace_pending
            .insert(first.clone(), edited_entries());
        col.workspace_pending
            .insert(second.clone(), edited_entries());
        col.workspace_structure_modified.insert(first.clone());
        let document = Document::Collection {
            id: col.id,
            path: Some(first.clone()),
        };
        document.request_save(&mut app).unwrap();
        assert!(std::fs::read_to_string(&first).unwrap().contains("/new"));
        assert!(!second.exists());
        let col = &app.session.collections[0];
        assert!(!col.workspace_pending.contains_key(&first));
        assert!(!col.workspace_structure_modified.contains(&first));
        assert!(col.workspace_pending.contains_key(&second));
        assert!(col.entries[0].modified);
        assert_eq!(col.path, Some(dir.path().join("live.hurl")));
    }

    #[test]
    fn source_save_never_persists_or_clears_temporary_secrets() {
        let mut app = app();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dev.vars");
        let (mut env, pending) =
            crate::environment::parse_vars_pending("dev".into(), "A=old\nTOKEN={{ ssm:/token }}");
        env.path = Some(path.clone());
        env.apply_update(&crate::environment::EnvUpdate {
            env_id: env.id,
            index: 1,
            resolution_id: pending[0].resolution_id,
            value: Some("provider-secret".into()),
        });
        env.vars[0].set_user_value_secrecy("new".into(), false, 0);
        env.vars[1].set_user_value_secrecy("never-write-this-secret".into(), true, 1);
        env.refresh_change_flags();
        let document = Document::Environment {
            id: env.id,
            path: env.path.clone(),
        };
        app.session.global_envs.push(env);
        document.request_save(&mut app).unwrap();
        let saved = std::fs::read_to_string(path).unwrap();
        assert!(saved.contains("A=new"));
        assert!(saved.contains("{{ ssm:/token }}"));
        assert!(!saved.contains("never-write-this-secret"));
        let group = groups(&app).into_iter().find(|g| g.overrides).unwrap();
        assert!(!group.source);
        assert!(app.session.global_envs[0].vars[1].has_runtime_override());
    }

    #[test]
    fn save_picker_is_bound_to_its_document_and_rejects_newer_edits() {
        let mut app = app();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one.hurl");
        app.session.collections[0].entries = edited_entries();
        let doc = Document::Collection {
            id: app.session.collections[0].id,
            path: None,
        };
        let request = SaveRequest {
            text: doc.source(&app).unwrap(),
            document: doc.clone(),
        };
        app.session
            .collections
            .push(crate::collection::Collection::new(
                "other".into(),
                edited_entries(),
            ));
        app.session.active_tab = 1;
        request.save_to(&mut app, &path).unwrap();
        assert_eq!(app.session.collections[0].path, Some(path));
        assert!(!app.session.collections[0].entries[0].modified);
        assert!(app.session.collections[1].entries[0].modified);
        assert!(app.session.collections[1].path.is_none());

        let doc = Document::Collection {
            id: app.session.collections[1].id,
            path: None,
        };
        let request = SaveRequest {
            text: doc.source(&app).unwrap(),
            document: doc,
        };
        app.session.collections[1].entries[0].url.push_str("/newer");
        let stale_path = dir.path().join("stale.hurl");
        assert!(request.save_to(&mut app, &stale_path).is_err());
        assert!(!stale_path.exists());
    }

    #[test]
    fn invalid_drafts_and_write_failures_leave_edits_unsaved() {
        let mut app = app();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing").join("file.hurl");
        let col = &mut app.session.collections[0];
        col.path = Some(path.clone());
        col.entries = edited_entries();
        let doc = Document::Collection {
            id: col.id,
            path: col.path.clone(),
        };
        assert!(doc.clone().request_save(&mut app).is_err());
        assert!(app.session.collections[0].entries[0].modified);
        app.code_edit = super::super::app::CodeEdit {
            key: Some((0, 0, true)),
            buf: "invalid draft".into(),
            error: Some("parse error".into()),
        };
        assert!(doc.source(&app).is_err());
        assert!(!path.exists());
        assert_eq!(app.code_edit.buf, "invalid draft");
    }

    #[test]
    fn saving_a_parked_session_report_preserves_ready_results_and_the_saved_baseline() {
        let mut app = app();
        let mut report = crate::report::Report::from_text("scratch", "REQUEST old\n");
        report.set_text("REQUEST new\n");
        app.session
            .reports
            .push(crate::persistence::PersistedReport::from_report(&report));
        app.open_report_editor(ReportOrigin::Session(0), report);
        let result = crate::report::model::ReportResult::default();
        let ed = app.report_editor.as_mut().unwrap();
        ed.ready = Some(super::super::ready::Ready::new(&result));
        ed.result = Some(result);
        app.close_report_editor();
        let doc = Document::SessionReport {
            index: 0,
            path: None,
        };
        let request = SaveRequest {
            text: doc.source(&app).unwrap(),
            document: doc,
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("saved.trail");
        request.save_to(&mut app, &path).unwrap();
        assert!(app.report_ready(Some(&path), None));
        let report = app.session.reports[0].clone().into_report();
        app.open_report_editor(ReportOrigin::Session(0), report);
        let ed = app.report_editor.as_ref().unwrap();
        assert!(!ed.report.dirty);
        assert!(ed.ready.is_some());
        assert!(ed.result.is_some());
        assert!(app.report_runs.is_empty());
    }
}
