//! In-memory, line-selective source review. Runtime secret values never enter
//! the diff; their overrides are separate, always-masked actions.

use std::path::PathBuf;

use eframe::egui::{self, RichText};

use crate::changes::{Kind, Review};
use crate::environment::EnvVar;
use crate::hurl::HurlEntry;
use crate::i18n::Status;

use super::app::{CodeEdit, Dialog, GuiApp};

const UNDO_LIMIT: usize = 32;

enum Target {
    Request {
        collection: u64,
        path: Option<PathBuf>,
        index: usize,
        uid: u64,
    },
    Environment {
        id: u64,
        path: Option<PathBuf>,
    },
    Report {
        id: u64,
        path: Option<PathBuf>,
    },
}

#[derive(Clone)]
enum Snapshot {
    Request {
        entry: Box<HurlEntry>,
        code: Option<CodeEdit>,
    },
    Environment(Vec<EnvVar>),
    Report(String),
}

pub(crate) struct Changes {
    pub(super) overview: Option<super::change_list::Document>,
    target: Target,
    pub(super) review: Review,
    expected: Snapshot,
    undo: Vec<Snapshot>,
}

fn overrides(vars: &[EnvVar]) -> Vec<(usize, &str, &str, &str)> {
    vars.iter()
        .enumerate()
        .filter(|(_, v)| v.has_runtime_override())
        .map(|(i, v)| (i, v.key.as_str(), v.raw.as_str(), v.value.as_str()))
        .collect()
}

impl GuiApp {
    pub(super) fn open_changes(&mut self) {
        if self.focus == super::Focus::GlobalEnv {
            self.open_environment_changes();
        } else if self.report_editor.is_some() {
            self.open_report_changes();
        } else if self.show_reports {
            self.session.status = Some(Status::Error(self.strings.changes_no_target.into()));
        } else {
            let ci = self.active_ci();
            if let Some(col) = self.session.collections.get(ci) {
                self.open_request_changes(ci, col.selected_entry);
            }
        }
    }

    pub(super) fn open_request_changes(&mut self, ci: usize, index: usize) {
        let Some(col) = self.session.collections.get(ci) else {
            return;
        };
        let Some(entry) = col.entries.get(index) else {
            return;
        };
        let target = Target::Request {
            collection: col.id,
            path: col.path.clone(),
            index,
            uid: entry.uid,
        };
        self.open_changes_target(target);
    }

    pub(super) fn open_report_changes(&mut self) {
        let Some(ed) = &self.report_editor else {
            return;
        };
        self.open_changes_target(Target::Report {
            id: ed.report.id,
            path: ed.report.path.clone(),
        });
    }

    pub(super) fn open_environment_changes_for(&mut self, id: u64) {
        let Some(env) = self.session.global_envs.iter().find(|e| e.id == id) else {
            return;
        };
        self.open_changes_target(Target::Environment {
            id,
            path: env.path.clone(),
        });
    }

    pub(super) fn open_environment_changes(&mut self) {
        let id = self
            .session
            .collections
            .get(self.active_ci())
            .and_then(|c| c.env_id);
        if let Some(id) = id {
            self.open_environment_changes_for(id);
        } else {
            self.session.status = Some(Status::Error(self.strings.changes_no_target.into()));
        }
    }

    fn open_changes_target(&mut self, target: Target) {
        match target.read(self) {
            Ok((baseline, current, expected)) => {
                self.dialog = Some(Dialog::Changes(Box::new(Changes {
                    overview: None,
                    target,
                    review: Review::new(baseline, current),
                    expected,
                    undo: Vec::new(),
                })));
            }
            Err(error) => self.session.status = Some(Status::Error(error)),
        }
    }
}

impl Target {
    fn request_position(&self, app: &GuiApp) -> Result<(usize, usize), String> {
        let Self::Request {
            collection,
            path,
            index,
            uid,
        } = self
        else {
            unreachable!()
        };
        let ci = app
            .session
            .collections
            .iter()
            .position(|c| c.id == *collection && c.path == *path)
            .ok_or_else(|| app.strings.changes_stale.to_string())?;
        if !app.session.collections[ci]
            .entries
            .get(*index)
            .is_some_and(|e| e.uid == *uid)
        {
            return Err(app.strings.changes_stale.into());
        }
        Ok((ci, *index))
    }

    fn env_position(&self, app: &GuiApp) -> Result<usize, String> {
        let Self::Environment { id, path } = self else {
            unreachable!()
        };
        app.session
            .global_envs
            .iter()
            .position(|e| e.id == *id && e.path == *path)
            .ok_or_else(|| app.strings.changes_stale.to_string())
    }

    fn read(&self, app: &GuiApp) -> Result<(Option<String>, String, Snapshot), String> {
        match self {
            Self::Request { .. } => {
                let (ci, index) = self.request_position(app)?;
                let entry = &app.session.collections[ci].entries[index];
                let code = app
                    .code_edit
                    .key
                    .filter(|&(c, i, _)| c == ci && i == index)
                    .map(|_| app.code_edit.clone());
                let current = code
                    .as_ref()
                    .filter(|c| c.key.is_some_and(|(_, _, hurl)| hurl))
                    .map(|c| c.buf.clone())
                    .unwrap_or_else(|| entry.to_hurl());
                Ok((
                    crate::changes::request_baseline(entry),
                    current,
                    Snapshot::Request {
                        entry: Box::new(entry.clone()),
                        code,
                    },
                ))
            }
            Self::Environment { .. } => {
                let env = &app.session.global_envs[self.env_position(app)?];
                Ok((
                    env.source_baseline()
                        .map(crate::environment::sources_to_text),
                    env.to_vars_text(),
                    Snapshot::Environment(env.vars.clone()),
                ))
            }
            Self::Report { id, path } => {
                let ed = app
                    .report_editor
                    .as_ref()
                    .filter(|e| e.report.id == *id && e.report.path == *path)
                    .ok_or_else(|| app.strings.changes_stale.to_string())?;
                Ok((
                    ed.report.baseline.clone(),
                    ed.report.text.clone(),
                    Snapshot::Report(ed.report.text.clone()),
                ))
            }
        }
    }
}

impl Changes {
    fn check(&self, app: &GuiApp) -> Result<(), String> {
        let (baseline, current, snapshot) = self.target.read(app)?;
        self.review
            .check_current(baseline.as_deref(), &current, &app.strings)?;
        let matches = match (&self.expected, snapshot) {
            (
                Snapshot::Request { entry, code },
                Snapshot::Request {
                    entry: live,
                    code: live_code,
                },
            ) => {
                entry.to_hurl() == live.to_hurl()
                    && entry.baseline == live.baseline
                    && entry.user_added == live.user_added
                    && *code == live_code
            }
            (Snapshot::Environment(vars), Snapshot::Environment(live)) => {
                overrides(vars) == overrides(&live)
            }
            (Snapshot::Report(_), Snapshot::Report(_)) => true,
            _ => false,
        };
        if matches {
            Ok(())
        } else {
            Err(app.strings.changes_stale.into())
        }
    }

    fn refresh(&mut self, app: &GuiApp) -> Result<(), String> {
        let (baseline, current, snapshot) = self.target.read(app)?;
        self.review.refresh(baseline, current);
        self.expected = snapshot;
        Ok(())
    }

    fn push_undo(&mut self) {
        if self.undo.len() == UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(self.expected.clone());
    }

    fn revert(&mut self, app: &mut GuiApp) -> Result<(), String> {
        self.check(app)?;
        let text = self.review.candidate(&app.strings)?;
        match &self.target {
            Target::Request { .. } => {
                let (ci, index) = self.target.request_position(app)?;
                // JSON is a different representation, possibly containing an
                // invalid draft. Do not reset it behind the user's back.
                if app.code_edit.key == Some((ci, index, false)) && app.code_edit.error.is_some() {
                    return Err(app.strings.gui_code_parse_error.into());
                }
                crate::changes::apply_request(
                    &mut app.session.collections[ci].entries[index],
                    &text,
                    &app.strings,
                )?;
                app.session.collections[ci].invalidate_request_json();
                if app.session.collections[ci].is_workspace() {
                    app.session.collections[ci].snapshot_loaded_titles();
                }
                if app
                    .code_edit
                    .key
                    .is_some_and(|(c, i, _)| c == ci && i == index)
                {
                    if app.code_edit.key == Some((ci, index, true)) {
                        app.code_edit.buf = text;
                        app.code_edit.error = None;
                    } else {
                        app.code_edit.buf = crate::request::build_request_json(
                            &app.session.collections[ci].entries[index],
                        );
                        app.code_edit.error = None;
                    }
                }
            }
            Target::Environment { .. } => {
                let sources = crate::environment::parse_sources(&text)
                    .map_err(|e| format!("{}: {e}", app.strings.changes_invalid))?;
                let index = self.target.env_position(app)?;
                let env = &mut app.session.global_envs[index];
                let pending = env.apply_sources(sources);
                let id = env.id;
                queue_environment(app, id, pending);
            }
            Target::Report { .. } => {
                crate::changes::validate_report(&text, &app.strings)?;
                let mut ed = app.report_editor.take().unwrap();
                ed.apply_review_text(app, text);
                app.report_editor = Some(ed);
            }
        }
        self.push_undo();
        self.refresh(app)
    }

    fn revert_override(&mut self, app: &mut GuiApp, row: usize) -> Result<(), String> {
        self.check(app)?;
        let index = self.target.env_position(app)?;
        let env = &mut app.session.global_envs[index];
        let var = env
            .vars
            .get_mut(row)
            .ok_or_else(|| app.strings.changes_stale.to_string())?;
        if !var.has_runtime_override() {
            return Err(app.strings.changes_stale.into());
        }
        let pending = var.revert_runtime_override(row).into_iter().collect();
        env.refresh_change_flags();
        let id = env.id;
        queue_environment(app, id, pending);
        self.push_undo();
        self.refresh(app)
    }

    fn undo(&mut self, app: &mut GuiApp) -> Result<(), String> {
        self.check(app)?;
        let Some(previous) = self.undo.last().cloned() else {
            return Ok(());
        };
        match previous {
            Snapshot::Request { mut entry, code } => {
                let (ci, index) = self.target.request_position(app)?;
                let live = &mut app.session.collections[ci].entries[index];
                // Runs can finish while this modal is open. Undo source edits,
                // not a response that arrived afterwards.
                entry.last_run = live.last_run;
                entry.last_response = live.last_response.clone();
                entry.retry_attempt = live.retry_attempt;
                *live = *entry;
                if let Some(code) = code {
                    app.code_edit = code;
                } else if app
                    .code_edit
                    .key
                    .is_some_and(|(c, i, _)| c == ci && i == index)
                {
                    app.code_edit.key = None;
                }
                app.session.collections[ci].invalidate_request_json();
                if app.session.collections[ci].is_workspace() {
                    app.session.collections[ci].snapshot_loaded_titles();
                }
            }
            Snapshot::Environment(mut vars) => {
                let index = self.target.env_position(app)?;
                let env = &mut app.session.global_envs[index];
                let mut current = env.vars.clone();
                for old in &mut vars {
                    if !old.has_runtime_override()
                        && let Some(index) = current.iter().position(|v| {
                            v.key == old.key && v.raw == old.raw && !v.has_runtime_override()
                        })
                    {
                        *old = current.remove(index);
                    }
                }
                let mut snapshot = env.clone();
                snapshot.vars = vars;
                let pending = env.restore_snapshot(snapshot);
                let id = env.id;
                queue_environment(app, id, pending);
            }
            Snapshot::Report(text) => {
                let mut ed = app.report_editor.take().unwrap();
                ed.apply_review_text(app, text);
                app.report_editor = Some(ed);
            }
        }
        self.undo.pop();
        self.refresh(app)
    }
}

fn queue_environment(app: &mut GuiApp, id: u64, pending: Vec<crate::environment::PendingSecret>) {
    if !pending.is_empty() {
        app.session
            .pending_env
            .push(crate::environment::spawn_resolution(id, pending));
    }
    for col in &mut app.session.collections {
        col.invalidate_request_json();
    }
}

pub(super) fn show(app: &mut GuiApp, ctx: &egui::Context, mut state: Box<Changes>) {
    let mut revert = false;
    let mut undo = false;
    let mut override_row = None;
    let mut close = false;
    let mut back = false;
    let mut save = false;
    let th = app.theme;
    let s = &app.strings;
    let frame = super::widgets::dialog_resizable(ctx, s.changes_view, [820.0, 560.0], |ui| {
        ui.label(s.changes_memory_only);
        ui.label(s.changes_select_lines);
        if let Some(path) = state.overview.as_ref().and_then(|d| d.path()) {
            ui.label(
                RichText::new(path.display().to_string())
                    .small()
                    .color(th.dim),
            );
        }
        if matches!(&state.expected, Snapshot::Request { code: Some(code), .. }
            if code.key.is_some_and(|(_, _, hurl)| !hurl) && code.error.is_some())
        {
            ui.colored_label(th.err, s.gui_code_parse_error);
        }
        ui.horizontal(|ui| {
            ui.label(format!("− {}    + {}", s.changes_before, s.changes_current));
            if ui.button(s.changes_all).clicked() {
                state.review.select_all();
            }
        });
        if state.review.baseline.is_none() {
            ui.colored_label(th.pending, s.changes_unavailable);
        } else if !state.review.changed() {
            ui.label(s.changes_empty);
        } else if state.review.baseline.as_deref() == Some("") {
            ui.colored_label(th.pending, s.changes_new);
        }
        egui::ScrollArea::both()
            .id_salt("source_changes")
            .max_height(360.0)
            .show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                let mut rows = Vec::with_capacity(state.review.lines.len());
                for index in 0..state.review.lines.len() {
                    let line = &state.review.lines[index];
                    let color = match line.kind {
                        Kind::Context => th.dim,
                        Kind::Added => th.ok,
                        Kind::Removed => th.err,
                    };
                    let text = format!(
                        "{:>4} {:>4} {} {}",
                        line.old.map(|n| n.to_string()).unwrap_or_default(),
                        line.new.map(|n| n.to_string()).unwrap_or_default(),
                        line.prefix(),
                        line.text.trim_end_matches(['\n', '\r'])
                    );
                    let background = ui.painter().add(egui::Shape::Noop);
                    let response = super::widgets::selectable_row(
                        ui,
                        state.review.selected.contains(&index),
                        RichText::new(text).monospace().color(color),
                    );
                    if response.clicked() {
                        state.review.cursor = index;
                        state.review.toggle(index);
                    }
                    rows.push((background, response));
                }
                if let Some(index) = rows.iter().position(|(_, response)| response.hovered())
                    && let Some(paired) = state.review.replacement_pair(index)
                {
                    // Paint after hit-testing both rows, but behind their text:
                    // the partner may precede the hovered row in the diff.
                    let visuals = ui.visuals().widgets.hovered;
                    for index in [index, paired] {
                        let (background, response) = &rows[index];
                        if !state.review.selected.contains(&index) {
                            ui.painter().set(
                                *background,
                                egui::Shape::rect_filled(
                                    response.rect,
                                    visuals.corner_radius,
                                    visuals.weak_bg_fill,
                                ),
                            );
                        }
                        ui.painter().rect_stroke(
                            response.rect,
                            visuals.corner_radius,
                            visuals.bg_stroke,
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                if let Snapshot::Environment(vars) = &state.expected {
                    for (i, var) in vars
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| v.has_runtime_override())
                    {
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "{}: {} {}",
                                var.key,
                                s.changes_secret,
                                crate::environment::SECRET_MASK
                            ));
                            if ui.button(s.changes_secret_revert).clicked() {
                                override_row = Some(i);
                            }
                        });
                    }
                }
            });
        if let Some(error) = &state.review.error {
            ui.colored_label(th.err, error);
        }
        ui.label(format!(
            "{} {}",
            s.changes_selected,
            state.review.selected.len()
        ));
        ui.horizontal(|ui| {
            if state.overview.is_some() {
                back = ui.button(s.changes_view_all).clicked();
                save = ui
                    .button(s.gui_save)
                    .on_hover_text(s.changes_save_file)
                    .clicked();
            }
            revert = ui
                .add_enabled(
                    !state.review.selected.is_empty(),
                    egui::Button::new(s.changes_revert),
                )
                .clicked();
            undo = ui
                .add_enabled(!state.undo.is_empty(), egui::Button::new(s.changes_undo))
                .clicked();
            close = ui
                .button(if state.overview.is_some() {
                    s.changes_keep_editing
                } else {
                    s.gui_close
                })
                .clicked();
        });
    });
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
        undo = true;
    }
    let result = if undo {
        state.undo(app)
    } else if let Some(row) = override_row {
        state.revert_override(app, row)
    } else if revert {
        state.revert(app)
    } else {
        Ok(())
    };
    if let Err(error) = result {
        state.review.error = Some(error);
    }
    if save && let Some(document) = state.overview.clone() {
        match state.check(app).and_then(|()| document.request_save(app)) {
            Ok(()) => back = true,
            Err(error) => state.review.error = Some(error),
        }
    }
    if back && !close && !frame.dismissed {
        app.dialog = Some(Dialog::AllChanges);
        return;
    }
    if !close && !frame.dismissed {
        app.dialog = Some(Dialog::Changes(state));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request_app() -> GuiApp {
        let mut session = crate::session::Session::default();
        session.collections[0].entries =
            crate::hurl::parse_hurl("GET https://example.test/old\nX-Keep: old\n");
        session.collections[0].reset_structure_baseline();
        let e = &mut session.collections[0].entries[0];
        e.url = "https://example.test/new".into();
        e.headers[0].value = "new".into();
        e.mark_edited();
        GuiApp::for_test(session)
    }

    fn take(app: &mut GuiApp) -> Box<Changes> {
        let Some(Dialog::Changes(state)) = app.dialog.take() else {
            panic!("review is open")
        };
        state
    }

    #[test]
    fn request_selected_revert_undo_and_stale_identity_are_atomic() {
        let mut app = request_app();
        app.open_request_changes(0, 0);
        let mut state = take(&mut app);
        for i in 0..state.review.lines.len() {
            if state.review.lines[i].kind == Kind::Added
                && state.review.lines[i].text.starts_with("X-Keep:")
            {
                state.review.toggle(i);
            }
        }
        let original = app.session.collections[0].entries[0].to_hurl();
        let uid = app.session.collections[0].entries[0].uid;
        let baseline = app.session.collections[0].entries[0].baseline.clone();
        state.revert(&mut app).unwrap();
        let e = &app.session.collections[0].entries[0];
        assert_eq!(e.url, "https://example.test/new");
        assert_eq!(e.headers[0].value, "old");
        assert_eq!(e.uid, uid);
        assert_eq!(e.baseline, baseline);
        assert!(e.modified);
        state.undo(&mut app).unwrap();
        assert_eq!(app.session.collections[0].entries[0].to_hurl(), original);
        state.review.select_all();
        app.session.collections[0].path = Some("other.hurl".into());
        assert!(state.revert(&mut app).is_err());
        assert_eq!(app.session.collections[0].entries[0].to_hurl(), original);
    }

    #[test]
    fn reverting_the_green_method_restores_it_and_new_request_deletion_is_rejected() {
        let mut app = request_app();
        app.open_request_changes(0, 0);
        let mut state = take(&mut app);
        let i = state
            .review
            .lines
            .iter()
            .position(|l| l.kind == Kind::Added && l.text.starts_with("GET "))
            .unwrap();
        state.review.toggle(i);
        state.revert(&mut app).unwrap();
        assert_eq!(
            app.session.collections[0].entries[0].url,
            "https://example.test/old"
        );
        assert_eq!(
            app.session.collections[0].entries[0].headers[0].value,
            "new"
        );
        app.session.collections[0].entries[0].user_added = true;
        app.open_request_changes(0, 0);
        let mut state = take(&mut app);
        state.review.select_all();
        assert!(state.revert(&mut app).is_err());
        assert_eq!(app.session.collections[0].entries.len(), 1);
    }

    #[test]
    fn workspace_revert_and_undo_refresh_cached_titles() {
        let mut app = request_app();
        let path = PathBuf::from("workspace/collection.hurl");
        app.session.collections[0].workspace_root = Some("workspace".into());
        app.session.collections[0].path = Some(path.clone());
        app.open_request_changes(0, 0);
        let mut state = take(&mut app);
        state.review.select_all();
        state.revert(&mut app).unwrap();
        assert_eq!(
            app.session.collections[0].workspace_titles[&path][0].url,
            "https://example.test/old"
        );
        state.undo(&mut app).unwrap();
        assert_eq!(
            app.session.collections[0].workspace_titles[&path][0].url,
            "https://example.test/new"
        );
    }

    #[test]
    fn invalid_code_drafts_survive_open_revert_and_undo() {
        let mut app = request_app();
        app.code_edit = CodeEdit {
            key: Some((0, 0, true)),
            buf: "invalid draft\n".into(),
            error: Some("parse".into()),
        };
        let draft = app.code_edit.clone();
        let original = app.session.collections[0].entries[0].to_hurl();
        app.open_request_changes(0, 0);
        assert_eq!(app.code_edit.buf, draft.buf);
        let mut state = take(&mut app);
        assert_eq!(state.review.current, draft.buf);
        state.review.select_all();
        app.code_edit.buf.push_str("newer draft\n");
        let newer = app.code_edit.clone();
        assert!(state.revert(&mut app).is_err());
        assert!(app.code_edit == newer);
        assert_eq!(app.session.collections[0].entries[0].to_hurl(), original);
        app.code_edit = draft.clone();
        state.revert(&mut app).unwrap();
        assert!(app.code_edit.error.is_none());
        state.undo(&mut app).unwrap();
        assert!(app.code_edit == draft);
        assert_eq!(app.session.collections[0].entries[0].to_hurl(), original);

        app.code_edit.key = Some((0, 0, false));
        app.open_request_changes(0, 0);
        let mut state = take(&mut app);
        state.review.select_all();
        assert!(state.revert(&mut app).is_err());
        assert_eq!(app.code_edit.buf, draft.buf);
        assert_eq!(app.session.collections[0].entries[0].to_hurl(), original);
    }

    #[test]
    fn environment_revert_undo_preserves_unselected_sources_and_baseline() {
        let mut app = GuiApp::for_test(crate::session::Session::default());
        let (mut env, _) = crate::environment::parse_vars_pending("env".into(), "A=old\nB=old");
        env.apply_sources(crate::environment::parse_sources("A=new\nB=new").unwrap());
        let id = env.id;
        let baseline = env.source_baseline.clone();
        app.session.global_envs.push(env);
        app.open_environment_changes_for(id);
        let mut state = take(&mut app);
        for i in 0..state.review.lines.len() {
            if state.review.lines[i].kind == Kind::Added
                && state.review.lines[i].text.starts_with("A=")
            {
                state.review.toggle(i);
            }
        }
        state.revert(&mut app).unwrap();
        assert_eq!(app.session.global_envs[0].to_vars_text(), "A=old\nB=new");
        assert_eq!(app.session.global_envs[0].source_baseline, baseline);
        state.undo(&mut app).unwrap();
        assert_eq!(app.session.global_envs[0].to_vars_text(), "A=new\nB=new");
    }

    #[test]
    fn report_revert_updates_ast_and_undo_restores_dirty_source() {
        let mut app = GuiApp::for_test(crate::session::Session::default());
        let mut report = crate::report::Report::from_text("r", "REQUEST old\n");
        report.set_text("REQUEST new\n");
        app.open_report_editor(super::super::report_editor::ReportOrigin::Workspace, report);
        app.open_report_changes();
        let mut state = take(&mut app);
        state.review.select_all();
        state.revert(&mut app).unwrap();
        let ed = app.report_editor.as_ref().unwrap();
        assert_eq!(ed.report.text, "REQUEST old\n");
        assert!(!ed.report.dirty);
        assert!(ed.flow.is_some());
        state.undo(&mut app).unwrap();
        assert_eq!(
            app.report_editor.as_ref().unwrap().report.text,
            "REQUEST new\n"
        );
        assert!(app.report_editor.as_ref().unwrap().report.dirty);
        app.report_editor
            .as_mut()
            .unwrap()
            .report
            .set_text("invalid source");
        app.open_report_changes();
        let mut state = take(&mut app);
        state.review.select_all();
        state.revert(&mut app).unwrap();
        state.undo(&mut app).unwrap();
        let ed = app.report_editor.as_ref().unwrap();
        assert_eq!(ed.report.text, "invalid source");
        assert!(ed.flow.is_none());
        assert!(ed.parse_error.is_some());
    }

    fn drawn_text(shapes: &[egui::epaint::ClippedShape]) -> String {
        fn collect(shape: &egui::Shape, out: &mut String) {
            match shape {
                egui::Shape::Text(t) => out.push_str(&t.galley.job.text),
                egui::Shape::Vec(v) => {
                    for s in v {
                        collect(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = String::new();
        for s in shapes {
            collect(&s.shape, &mut out);
        }
        out
    }

    #[test]
    fn review_rows_stay_in_place_on_hover_and_selection() {
        fn rows(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::Shape::Text(t)
                    if t.galley.text().contains("https://example.test/")
                        || t.galley.text().contains("X-Keep:") =>
                {
                    out.push((
                        t.galley.text().to_string(),
                        egui::Rect::from_min_size(t.pos, t.galley.size()),
                    ));
                }
                egui::Shape::Vec(v) => v.iter().for_each(|s| rows(s, out)),
                _ => {}
            }
        }
        fn highlights(shape: &egui::Shape, fill: egui::Color32, out: &mut Vec<egui::Rect>) {
            match shape {
                egui::Shape::Rect(rect) if rect.fill == fill => out.push(rect.rect),
                egui::Shape::Vec(v) => v.iter().for_each(|s| highlights(s, fill, out)),
                _ => {}
            }
        }
        let mut app = request_app();
        app.open_request_changes(0, 0);
        let ctx = egui::Context::default();
        app.theme.apply(&ctx);
        let hover_fill = ctx
            .style_of(egui::Theme::Dark)
            .visuals
            .widgets
            .hovered
            .weak_bg_fill;
        let mut time = 0.0;
        let mut frame = |events| {
            time += 0.1;
            let output = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, 800.0),
                    )),
                    events,
                    ..Default::default()
                },
                |_ui| super::super::menu::show_dialog(&mut app, &ctx),
            );
            let mut found = Vec::new();
            let mut hovered = Vec::new();
            for shape in output.shapes {
                rows(&shape.shape, &mut found);
                highlights(&shape.shape, hover_fill, &mut hovered);
            }
            (found, hovered)
        };
        for _ in 0..4 {
            frame(vec![]);
        }
        let before = frame(vec![]).0;
        assert_eq!(before.len(), 4);
        for (text, rect) in &before {
            for pass in 0..3 {
                let (rows, hovered) = frame(vec![egui::Event::PointerMoved(rect.center())]);
                assert_eq!(rows, before);
                if pass < 2 {
                    continue; // egui resolves hover from the previous frame's widgets.
                }
                for (other, rect) in &rows {
                    let paired = text.contains("X-Keep:") == other.contains("X-Keep:");
                    assert_eq!(
                        hovered.iter().any(|r| r.contains(rect.center())),
                        paired,
                        "hovering {text:?} must highlight only its replacement pair: {other:?}, rect={rect:?}, highlights={hovered:?}"
                    );
                }
            }
        }
        let pos = before[0].1.center();
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        assert_eq!(frame(vec![egui::Event::PointerGone]).0, before);
        assert_eq!(take(&mut app).review.selected.len(), 2);
    }

    #[test]
    fn masked_override_rendering_and_undo_do_not_expose_values() {
        let mut app = GuiApp::for_test(crate::session::Session::default());
        let (mut env, _) = crate::environment::parse_vars_pending(
            "env".into(),
            "TOKEN={{ env:PAPERBOY_CHANGES_ABSENT_TEST }}",
        );
        env.vars[0].value = "never-render-this-secret".into();
        env.vars[0].runtime_override = true;
        env.vars[0].resolved = true;
        let id = env.id;
        app.session.global_envs.push(env);
        app.open_environment_changes_for(id);
        assert!(app.dialog_is_open());
        let ctx = egui::Context::default();
        let mut text = String::new();
        for _ in 0..2 {
            let out = ctx.run_ui(egui::RawInput::default(), |_ui| {
                super::super::menu::show_dialog(&mut app, &ctx)
            });
            text.push_str(&drawn_text(&out.shapes));
        }
        assert!(text.contains(app.strings.changes_secret));
        assert!(!text.contains("never-render-this-secret"));
        let mut state = take(&mut app);
        state.revert_override(&mut app, 0).unwrap();
        assert!(!app.session.global_envs[0].vars[0].has_runtime_override());
        state.undo(&mut app).unwrap();
        assert_eq!(
            app.session.global_envs[0].vars[0].value,
            "never-render-this-secret"
        );
        assert!(app.session.global_envs[0].vars[0].has_runtime_override());
    }

    #[test]
    fn review_modal_consumes_report_undo_before_background_editor() {
        let mut app = GuiApp::for_test(crate::session::Session::default());
        let mut report = crate::report::Report::from_text("r", "REQUEST old\n");
        report.set_text("REQUEST new\n");
        app.open_report_editor(super::super::report_editor::ReportOrigin::Workspace, report);
        app.report_editor
            .as_mut()
            .unwrap()
            .undo
            .push("REQUEST unrelated\n".into());
        app.open_report_changes();
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Z,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                }],
                ..Default::default()
            },
            |ui| app.draw(ui),
        );
        assert_eq!(
            app.report_editor.as_ref().unwrap().report.text,
            "REQUEST new\n"
        );
        assert!(app.dialog_is_open());
    }

    #[test]
    fn request_pencil_is_clickable_without_changing_selection_or_draft() {
        let mut app = request_app();
        let other = app.session.collections[0].entries[0].clone();
        app.session.collections[0].entries.push(other);
        app.code_edit = CodeEdit {
            key: Some((0, 0, true)),
            buf: "invalid draft".into(),
            error: Some("parse".into()),
        };
        let ctx = egui::Context::default();
        let frame = |events| egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        fn pencil(shape: &egui::Shape) -> Option<egui::Pos2> {
            match shape {
                egui::Shape::Text(t) if t.galley.job.text == super::super::icons::EDITED => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                egui::Shape::Vec(v) => v.iter().rev().find_map(pencil),
                _ => None,
            }
        }
        let out = ctx.run_ui(frame(Vec::new()), |ui| {
            super::super::requests::ui(&mut app, ui)
        });
        let pos = out
            .shapes
            .iter()
            .rev()
            .find_map(|s| pencil(&s.shape))
            .expect("edited pencil");
        for pressed in [true, false] {
            let _ = ctx.run_ui(
                frame(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]),
                |ui| super::super::requests::ui(&mut app, ui),
            );
        }
        assert!(matches!(app.dialog, Some(Dialog::Changes(_))));
        assert_eq!(app.session.collections[0].selected_entry, 0);
        assert_eq!(app.code_edit.buf, "invalid draft");
    }

    #[test]
    fn revert_history_is_bounded_and_replacements_do_not_duplicate_environment_keys() {
        let mut app = GuiApp::for_test(crate::session::Session::default());
        let baseline = (0..40)
            .map(|i| format!("K{i}=old"))
            .collect::<Vec<_>>()
            .join("\n");
        let current = baseline.replace("=old", "=new");
        let (mut env, _) = crate::environment::parse_vars_pending("env".into(), &baseline);
        env.apply_sources(crate::environment::parse_sources(&current).unwrap());
        let id = env.id;
        app.session.global_envs.push(env);
        app.open_environment_changes_for(id);
        let mut state = take(&mut app);
        let removed = state
            .review
            .lines
            .iter()
            .position(|l| l.kind == Kind::Removed)
            .unwrap();
        state.review.toggle(removed);
        state.revert(&mut app).unwrap();
        assert_eq!(
            app.session.global_envs[0]
                .vars
                .iter()
                .filter(|v| v.key == "K0")
                .count(),
            1
        );
        state.undo(&mut app).unwrap();
        assert_eq!(app.session.global_envs[0].to_vars_text(), current);
        for n in 0..40 {
            for i in 0..state.review.lines.len() {
                if state.review.lines[i].kind == Kind::Added
                    && state.review.lines[i].text.starts_with(&format!("K{n}="))
                {
                    state.review.toggle(i);
                }
            }
            state.revert(&mut app).unwrap();
        }
        assert_eq!(state.undo.len(), UNDO_LIMIT);
        for _ in 0..UNDO_LIMIT {
            state.undo(&mut app).unwrap();
        }
        assert!(state.undo.is_empty());
        assert!(
            app.session.global_envs[0]
                .to_vars_text()
                .starts_with("K0=old\n")
        );
        assert!(
            app.session.global_envs[0]
                .to_vars_text()
                .contains("K39=new")
        );
    }
}
