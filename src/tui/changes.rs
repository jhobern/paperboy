use std::{collections::BTreeSet, path::PathBuf};

use ratatui::{
    Frame,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    layout::{Constraint, Layout},
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};

use crate::{
    changes::{self, Kind, Review},
    collection::WsRow,
    hurl::HurlEntry,
    i18n::{Status, Strings},
};

use super::{
    app::{Overlay, Pane, TuiApp, mnemonic_index},
    theme::Theme,
};

#[derive(Clone)]
enum Target {
    Request {
        collection: u64,
        path: Option<PathBuf>,
        index: usize,
        uid: u64,
    },
    Report(u64),
    Environment(u64),
}

enum Undo {
    Request(HurlEntry),
    Report(String),
    Environment(crate::environment::Environment),
}

pub(crate) struct ChangesView {
    target: Target,
    title: String,
    review: Review,
    horizontal: u16,
    undo: Vec<Undo>,
    environment: Option<crate::environment::Environment>,
    selected_secrets: BTreeSet<usize>,
}

impl ChangesView {
    fn secret_indices(&self) -> Vec<usize> {
        self.environment
            .as_ref()
            .map(|e| {
                e.vars
                    .iter()
                    .enumerate()
                    .filter_map(|(i, v)| v.has_runtime_override().then_some(i))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn row_count(&self) -> usize {
        self.review.lines.len() + self.secret_indices().len()
    }
}

pub(crate) fn menu_items(s: &Strings) -> [&'static str; 3] {
    [
        s.file_save_item_request,
        s.file_save_item_environment,
        s.file_save_item_report,
    ]
}

impl TuiApp {
    pub(crate) fn changes_menu_key(&mut self, key: KeyEvent, sel: usize) {
        let s = Strings::for_language(&self.language);
        match key.code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('q') => {
                self.overlay = Some(Overlay::FileMenu(3));
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.overlay = Some(Overlay::ChangesMenu(sel.saturating_sub(1)));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.overlay = Some(Overlay::ChangesMenu((sel + 1).min(2)));
            }
            KeyCode::Enter | KeyCode::Right => self.open_changes(sel),
            KeyCode::Char(c) => {
                if let Some(index) = mnemonic_index(&menu_items(&s), c) {
                    self.open_changes(index);
                } else {
                    self.overlay = Some(Overlay::ChangesMenu(sel));
                }
            }
            _ => self.overlay = Some(Overlay::ChangesMenu(sel)),
        }
    }

    pub(crate) fn open_changes(&mut self, kind: usize) {
        let s = Strings::for_language(&self.language);
        let target = if kind == 2 {
            self.active_report_index()
                .map(|i| Target::Report(self.reports[i].report.id))
        } else if kind == 0 {
            self.collections.get(self.active_tab).and_then(|col| {
                let (path, index) = if col.is_workspace() && self.focus == Pane::List {
                    match col.ws_rows().get(col.list_cursor) {
                        Some(WsRow::Request {
                            collection, idx, ..
                        }) => (Some(collection.clone()), *idx),
                        _ => return None,
                    }
                } else {
                    (col.path.clone(), col.selected_entry)
                };
                let entries = if path == col.path {
                    &col.entries
                } else {
                    col.workspace_pending.get(path.as_ref()?)?
                };
                let entry = entries.get(index)?;
                Some(Target::Request {
                    collection: col.id,
                    path,
                    index,
                    uid: entry.uid,
                })
            })
        } else {
            self.current_env_id().map(Target::Environment)
        };
        let Some(target) = target else {
            self.status = Some(Status::Error(s.changes_no_target.to_string()));
            return;
        };
        match self.changes_source(&target) {
            Some((title, baseline, current)) => {
                let environment = match &target {
                    Target::Environment(id) => {
                        self.global_envs.iter().find(|e| e.id == *id).cloned()
                    }
                    _ => None,
                };
                self.overlay = Some(Overlay::Changes(Box::new(ChangesView {
                    target,
                    title,
                    review: Review::new(baseline, current),
                    horizontal: 0,
                    undo: Vec::new(),
                    environment,
                    selected_secrets: BTreeSet::new(),
                })));
            }
            None => self.status = Some(Status::Error(s.changes_no_target.to_string())),
        }
    }

    fn changes_request(&self, target: &Target) -> Option<&HurlEntry> {
        let Target::Request {
            collection,
            path,
            index,
            uid,
        } = target
        else {
            return None;
        };
        let col = self.collections.iter().find(|c| c.id == *collection)?;
        let entries = if &col.path == path {
            &col.entries
        } else {
            col.workspace_pending.get(path.as_ref()?)?
        };
        entries.get(*index).filter(|e| e.uid == *uid)
    }

    fn changes_source(&self, target: &Target) -> Option<(String, Option<String>, String)> {
        match target {
            Target::Request { .. } => {
                let e = self.changes_request(target)?;
                Some((e.title.clone(), changes::request_baseline(e), e.to_hurl()))
            }
            Target::Report(id) => {
                let r = &self.reports.iter().find(|r| r.report.id == *id)?.report;
                Some((r.name.clone(), r.baseline.clone(), r.text.clone()))
            }
            Target::Environment(id) => {
                let env = self.global_envs.iter().find(|e| e.id == *id)?;
                Some((
                    env.name.clone(),
                    env.source_baseline()
                        .map(crate::environment::sources_to_text),
                    env.to_vars_text(),
                ))
            }
        }
    }

    fn apply_changes_text(
        &mut self,
        target: &Target,
        text: &str,
        s: &Strings,
    ) -> Result<(), String> {
        match target {
            Target::Request {
                collection,
                path,
                index,
                uid,
            } => {
                let col = self
                    .collections
                    .iter_mut()
                    .find(|c| c.id == *collection)
                    .ok_or_else(|| s.changes_stale.to_string())?;
                let entries = if &col.path == path {
                    &mut col.entries
                } else {
                    col.workspace_pending
                        .get_mut(path.as_ref().ok_or_else(|| s.changes_stale.to_string())?)
                        .ok_or_else(|| s.changes_stale.to_string())?
                };
                let entry = entries
                    .get_mut(*index)
                    .filter(|e| e.uid == *uid)
                    .ok_or_else(|| s.changes_stale.to_string())?;
                changes::apply_request(entry, text, s)?;
                let titles = entries
                    .iter()
                    .map(|e| crate::collection::WsTitle {
                        name: e.title.clone(),
                        url: e.url.clone(),
                        method: e.method.clone(),
                    })
                    .collect();
                if let Some(path) = path {
                    col.workspace_titles.insert(path.clone(), titles);
                }
                col.invalidate_request_json();
                if &col.path == path {
                    col.sync_folder_to_selected();
                }
            }
            Target::Report(id) => {
                changes::validate_report(text, s)?;
                let i = self
                    .reports
                    .iter()
                    .position(|r| r.report.id == *id)
                    .ok_or_else(|| s.changes_stale.to_string())?;
                self.reports[i].set_text_undoable(text.to_string());
                // The source editor normally mirrors every keystroke into the
                // report. Refresh it too, or its next key resurrects old text.
                if let Some(editor) = &mut self.reports[i].editor {
                    editor.replace_text(text, editor.row, editor.col);
                }
                self.revalidate_report(i);
            }
            Target::Environment(id) => {
                let sources = crate::environment::parse_sources(text)
                    .map_err(|e| format!("{}: {e}", s.changes_invalid))?;
                let env = self
                    .global_envs
                    .iter_mut()
                    .find(|e| e.id == *id)
                    .ok_or_else(|| s.changes_stale.to_string())?;
                let pending = env.apply_sources(sources);
                if !pending.is_empty() {
                    self.pending_env
                        .push(crate::environment::spawn_resolution(*id, pending));
                }
                for col in &mut self.collections {
                    col.invalidate_request_json();
                }
            }
        }
        self.save_state();
        Ok(())
    }

    fn changes_snapshot(&self, target: &Target, s: &Strings) -> Result<Undo, String> {
        match target {
            Target::Request { .. } => self.changes_request(target).cloned().map(Undo::Request),
            Target::Report(id) => self
                .reports
                .iter()
                .find(|r| r.report.id == *id)
                .map(|r| Undo::Report(r.report.text.clone())),
            Target::Environment(id) => self
                .global_envs
                .iter()
                .find(|e| e.id == *id)
                .cloned()
                .map(Undo::Environment),
        }
        .ok_or_else(|| s.changes_stale.to_string())
    }

    fn undo_changes(
        &mut self,
        target: &Target,
        snapshot: &Undo,
        s: &Strings,
    ) -> Result<(), String> {
        match (target, snapshot) {
            (
                Target::Request {
                    collection,
                    path,
                    index,
                    uid,
                },
                Undo::Request(original),
            ) => {
                let col = self
                    .collections
                    .iter_mut()
                    .find(|c| c.id == *collection)
                    .ok_or_else(|| s.changes_stale.to_string())?;
                let entries = if &col.path == path {
                    &mut col.entries
                } else {
                    col.workspace_pending
                        .get_mut(path.as_ref().ok_or_else(|| s.changes_stale.to_string())?)
                        .ok_or_else(|| s.changes_stale.to_string())?
                };
                let current = entries
                    .get_mut(*index)
                    .filter(|e| e.uid == *uid)
                    .ok_or_else(|| s.changes_stale.to_string())?;
                let mut restored = original.clone();
                restored.last_run = current.last_run;
                restored.last_response = current.last_response.clone();
                restored.retry_attempt = current.retry_attempt;
                *current = restored;
                let titles = entries
                    .iter()
                    .map(|e| crate::collection::WsTitle {
                        name: e.title.clone(),
                        url: e.url.clone(),
                        method: e.method.clone(),
                    })
                    .collect();
                if let Some(path) = path {
                    col.workspace_titles.insert(path.clone(), titles);
                }
                col.invalidate_request_json();
                if &col.path == path {
                    col.sync_folder_to_selected();
                }
            }
            (Target::Report(id), Undo::Report(text)) => {
                let i = self
                    .reports
                    .iter()
                    .position(|r| r.report.id == *id)
                    .ok_or_else(|| s.changes_stale.to_string())?;
                self.reports[i].set_text_undoable(text.clone());
                if let Some(editor) = &mut self.reports[i].editor {
                    editor.replace_text(text, editor.row, editor.col);
                }
                self.revalidate_report(i);
            }
            (Target::Environment(id), Undo::Environment(snapshot)) => {
                let env = self
                    .global_envs
                    .iter_mut()
                    .find(|e| e.id == *id)
                    .ok_or_else(|| s.changes_stale.to_string())?;
                let pending = env.restore_snapshot(snapshot.clone());
                if !pending.is_empty() {
                    self.pending_env
                        .push(crate::environment::spawn_resolution(*id, pending));
                }
                for col in &mut self.collections {
                    col.invalidate_request_json();
                }
            }
            _ => return Err(s.changes_stale.to_string()),
        }
        self.save_state();
        Ok(())
    }

    pub(crate) fn changes_key(&mut self, key: KeyEvent, mut view: ChangesView) {
        let s = Strings::for_language(&self.language);
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => return,
            KeyCode::Up | KeyCode::Char('k') => {
                view.review.cursor = view.review.cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                view.review.cursor =
                    (view.review.cursor + 1).min(view.row_count().saturating_sub(1));
            }
            KeyCode::PageUp => view.review.cursor = view.review.cursor.saturating_sub(15),
            KeyCode::PageDown => {
                view.review.cursor =
                    (view.review.cursor + 15).min(view.row_count().saturating_sub(1));
            }
            KeyCode::Home => view.review.cursor = 0,
            KeyCode::End => view.review.cursor = view.row_count().saturating_sub(1),
            KeyCode::Left => view.horizontal = view.horizontal.saturating_sub(4),
            KeyCode::Right => view.horizontal = view.horizontal.saturating_add(4),
            KeyCode::Char(' ') => {
                if let Some(index) = view
                    .review
                    .cursor
                    .checked_sub(view.review.lines.len())
                    .and_then(|i| view.secret_indices().get(i).copied())
                {
                    if !view.selected_secrets.remove(&index) {
                        view.selected_secrets.insert(index);
                    }
                } else {
                    view.review.toggle(view.review.cursor);
                }
            }
            KeyCode::Char('a') => {
                view.review.select_all();
                view.selected_secrets = view.secret_indices().into_iter().collect();
            }
            KeyCode::Enter | KeyCode::Char('z')
                if key.code == KeyCode::Enter || key.modifiers.contains(KeyModifiers::CONTROL) =>
            {
                let undo = key.code != KeyCode::Enter;
                let result = (|| {
                    let (_, baseline, current) = self
                        .changes_source(&view.target)
                        .ok_or_else(|| s.changes_stale.to_string())?;
                    view.review
                        .check_current(baseline.as_deref(), &current, &s)?;
                    if let Some(before) = &view.environment {
                        let env = self
                            .global_envs
                            .iter()
                            .find(|e| e.id == before.id)
                            .ok_or_else(|| s.changes_stale.to_string())?;
                        if before.vars.len() != env.vars.len()
                            || before.vars.iter().zip(&env.vars).any(|(a, b)| {
                                a.key != b.key
                                    || a.raw != b.raw
                                    || a.value != b.value
                                    || a.original_value != b.original_value
                                    || a.resolution_id != b.resolution_id
                                    || a.has_runtime_override() != b.has_runtime_override()
                            })
                        {
                            return Err(s.changes_stale.to_string());
                        }
                    }
                    if undo {
                        let snapshot = view
                            .undo
                            .last()
                            .ok_or_else(|| s.status_nothing_to_revert.to_string())?;
                        self.undo_changes(&view.target, snapshot, &s)?;
                        view.undo.pop();
                    } else {
                        let snapshot = self.changes_snapshot(&view.target, &s)?;
                        if let Target::Environment(id) = view.target {
                            self.apply_environment_changes(&view, id, &s)?;
                        } else {
                            let candidate = view.review.candidate(&s)?;
                            self.apply_changes_text(&view.target, &candidate, &s)?;
                        }
                        view.undo.push(snapshot);
                        if view.undo.len() > 20 {
                            view.undo.remove(0);
                        }
                    }
                    let (_, baseline, current) = self
                        .changes_source(&view.target)
                        .ok_or_else(|| s.changes_stale.to_string())?;
                    view.review.refresh(baseline, current);
                    view.selected_secrets.clear();
                    if let Target::Environment(id) = view.target {
                        view.environment = self.global_envs.iter().find(|e| e.id == id).cloned();
                    }
                    Ok::<_, String>(())
                })();
                view.review.error = result.err();
            }
            _ => {}
        }
        self.overlay = Some(Overlay::Changes(Box::new(view)));
    }

    fn apply_environment_changes(
        &mut self,
        view: &ChangesView,
        id: u64,
        s: &Strings,
    ) -> Result<(), String> {
        let env = self
            .global_envs
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| s.changes_stale.to_string())?;
        let mut staged = env.clone();
        let mut pending = Vec::new();
        // Restore runtime overrides before editing source membership, so
        // deleting or moving a variable cannot redirect a selected secret row.
        for index in &view.selected_secrets {
            let var = staged
                .vars
                .get_mut(*index)
                .ok_or_else(|| s.changes_stale.to_string())?;
            if let Some(p) = var.revert_runtime_override(*index) {
                pending.push(p);
            }
        }
        if !view.review.selected.is_empty() {
            let text = view.review.candidate(s)?;
            let sources = crate::environment::parse_sources(&text)
                .map_err(|e| format!("{}: {e}", s.changes_invalid))?;
            pending.extend(staged.apply_sources(sources));
        } else if view.selected_secrets.is_empty() {
            return Err(s.changes_select_lines.to_string());
        }
        // Drop jobs for rows replaced by the same transaction.
        staged.refresh_change_flags();
        pending.retain(|p| {
            staged
                .vars
                .iter()
                .any(|v| v.resolution_id == p.resolution_id)
        });
        let env = self
            .global_envs
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or_else(|| s.changes_stale.to_string())?;
        *env = staged;
        if !pending.is_empty() {
            self.pending_env
                .push(crate::environment::spawn_resolution(id, pending));
        }
        for col in &mut self.collections {
            col.invalidate_request_json();
        }
        self.save_state();
        Ok(())
    }
}

pub(crate) fn draw(f: &mut Frame, view: &ChangesView, s: &Strings, th: &Theme) {
    let area = f.area();
    f.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" {}: {} ", s.changes_view, view.title))
        .style(Style::default().bg(th.bg).fg(th.text));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let areas = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(1),
        Constraint::Length(5),
    ])
    .split(inner);
    let heading = format!(
        "--- {}\n+++ {}\n{} {}",
        s.changes_before,
        s.changes_current,
        s.changes_selected,
        view.review.selected.len() + view.selected_secrets.len()
    );
    f.render_widget(Paragraph::new(heading), areas[0]);
    let secrets = view.secret_indices();
    let message = if view.review.baseline.is_none() && secrets.is_empty() {
        Some(s.changes_unavailable)
    } else if !view.review.changed() && secrets.is_empty() {
        Some(s.changes_empty)
    } else {
        None
    };
    if let Some(message) = message {
        f.render_widget(Paragraph::new(message).wrap(Wrap { trim: false }), areas[1]);
    } else {
        let height = areas[1].height.max(1) as usize;
        let start = view.review.cursor.saturating_sub(height - 1);
        let source_lines = view.review.lines.iter().enumerate().map(|(i, line)| {
            let color = match line.kind {
                Kind::Context => th.dim,
                Kind::Added => th.ok,
                Kind::Removed => th.err,
            };
            let marker = if view.review.selected.contains(&i) {
                "[x]"
            } else if line.kind != Kind::Context {
                "[ ]"
            } else {
                "   "
            };
            let text: String = line
                .text
                .trim_end_matches(['\r', '\n'])
                .chars()
                .skip(view.horizontal as usize)
                .collect();
            let content = format!(
                "{marker} {:>4} {:>4} {} {text}",
                line.old.map(|n| n.to_string()).unwrap_or_default(),
                line.new.map(|n| n.to_string()).unwrap_or_default(),
                line.prefix()
            );
            let style = if i == view.review.cursor {
                Style::default().fg(th.select_fg).bg(th.select_bg)
            } else {
                Style::default().fg(color)
            };
            Line::from(Span::styled(content, style))
        });
        let secret_lines = secrets.iter().enumerate().map(|(offset, index)| {
            let key = view
                .environment
                .as_ref()
                .and_then(|e| e.vars.get(*index))
                .map(|v| v.key.as_str())
                .unwrap_or("");
            let marker = if view.selected_secrets.contains(index) {
                "[x]"
            } else {
                "[ ]"
            };
            let style = if view.review.cursor == view.review.lines.len() + offset {
                Style::default().fg(th.select_fg).bg(th.select_bg)
            } else {
                Style::default().fg(th.pending)
            };
            Line::from(Span::styled(
                format!("{marker} {key}: {}", s.changes_secret),
                style,
            ))
        });
        let lines: Vec<Line> = source_lines
            .chain(secret_lines)
            .skip(start)
            .take(height)
            .collect();
        f.render_widget(Paragraph::new(lines), areas[1]);
    }

    f.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(
                view.review
                    .error
                    .as_deref()
                    .unwrap_or(if view.review.baseline.is_none() {
                        s.changes_unavailable
                    } else if view.review.baseline.as_deref() == Some("") {
                        s.changes_new
                    } else {
                        s.changes_memory_only
                    }),
                Style::default().fg(if view.review.error.is_some() {
                    th.err
                } else {
                    th.dim
                }),
            )),
            Line::from(s.changes_hint),
        ])
        .wrap(Wrap { trim: false }),
        areas[2],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::Collection;

    fn app() -> TuiApp {
        let mut app = TuiApp::default();
        app.collections.push(Collection::new(
            "API".into(),
            crate::hurl::parse_hurl("# Original\nGET https://example.test\nX-Test: before\n"),
        ));
        app.active_tab = 1;
        let entry = &mut app.collections[1].entries[0];
        entry.url = "https://example.test/edited".into();
        entry.headers[0].value = "after".into();
        entry.mark_edited();
        app
    }

    fn press(app: &mut TuiApp, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    #[test]
    fn changes_tui_partial_request_revert_and_undo_preserve_other_edits() {
        let mut app = app();
        let uid = app.collections[1].entries[0].uid;
        app.open_changes(0);
        let Some(Overlay::Changes(view)) = app.overlay.as_mut() else {
            panic!()
        };
        for i in 0..view.review.lines.len() {
            if view.review.lines[i].kind == Kind::Added
                && view.review.lines[i].text.starts_with("X-Test:")
            {
                view.review.toggle(i);
            }
        }
        press(&mut app, KeyCode::Enter);
        let Some(Overlay::Changes(view)) = &app.overlay else {
            panic!()
        };
        assert!(view.review.error.is_none(), "{:?}", view.review.error);
        let entry = &app.collections[1].entries[0];
        assert_eq!(entry.headers[0].value, "before");
        assert_eq!(entry.url, "https://example.test/edited");
        assert_eq!(entry.uid, uid);
        assert!(entry.modified);
        app.on_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
        assert_eq!(app.collections[1].entries[0].headers[0].value, "after");
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Enter);
        assert!(!app.collections[1].entries[0].modified);
    }

    #[test]
    fn changes_tui_rejects_stale_selection_without_mutation() {
        let mut app = app();
        app.open_changes(0);
        press(&mut app, KeyCode::Char('a'));
        app.collections[1].entries[0].url = "https://example.test/newer".into();
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            app.collections[1].entries[0].url,
            "https://example.test/newer"
        );
        let Some(Overlay::Changes(view)) = &app.overlay else {
            panic!()
        };
        assert!(view.review.error.is_some());
    }

    #[test]
    fn changes_tui_file_menu_opens_viewer_and_renders_diff() {
        let mut app = app();
        app.overlay = Some(Overlay::FileMenu(3));
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.overlay, Some(Overlay::ChangesMenu(0))));
        press(&mut app, KeyCode::Enter);
        let Some(Overlay::Changes(view)) = &app.overlay else {
            panic!()
        };
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 25)).unwrap();
        terminal
            .draw(|f| draw(f, view, &Strings::for_language(&app.language), &app.theme()))
            .unwrap();
        let painted = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(painted.contains("Last loaded/saved"));
        assert!(painted.contains("X-Test: before"));
        assert!(painted.contains("X-Test: after"));
    }

    #[test]
    fn changes_tui_report_revert_is_undoable_even_from_invalid_source() {
        let mut app = TuiApp::default();
        let mut report =
            crate::report::Report::from_text("Report", "# collection: a.hurl\nREQUEST a\n");
        report.set_text("INVALID !\n");
        app.open_loaded_report(report);
        app.open_changes(2);
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Enter);
        assert!(!app.reports[0].report.dirty);
        app.on_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
        assert_eq!(app.reports[0].report.text, "INVALID !\n");
        assert!(app.reports[0].report.dirty);
    }

    #[test]
    fn changes_tui_environment_source_revert_restores_membership_and_is_undoable() {
        let mut app = TuiApp::default();
        let (mut env, _) = crate::environment::parse_vars_pending("env".into(), "A=old\nB=keep");
        env.apply_sources(crate::environment::parse_sources("A=new\nC=added").unwrap());
        let id = env.id;
        app.global_envs.push(env);
        app.select_env_row_by_id(id);
        app.open_changes(1);
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.global_envs[0].to_vars_text(), "A=old\nB=keep");
        assert!(!app.global_envs[0].has_source_changes());
        app.on_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
        assert_eq!(app.global_envs[0].to_vars_text(), "A=new\nC=added");
    }

    #[test]
    fn changes_tui_secret_override_is_masked_and_revertible_without_source_changes() {
        let mut app = TuiApp::default();
        let (mut env, _) = crate::environment::parse_vars_pending(
            "env".into(),
            "TOKEN={{ op://vault/item/token }}",
        );
        let var = &mut env.vars[0];
        var.value = "original-sensitive-token".into();
        var.original_value = var.value.clone();
        var.resolved = true;
        var.loading = false;
        var.set_user_value_secrecy("temporary-sensitive-token".into(), true, 0);
        let id = env.id;
        app.global_envs.push(env);
        app.select_env_row_by_id(id);
        app.open_changes(1);
        let Some(Overlay::Changes(view)) = &app.overlay else {
            panic!()
        };
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(110, 25)).unwrap();
        terminal
            .draw(|f| draw(f, view, &Strings::for_language(&app.language), &app.theme()))
            .unwrap();
        let painted = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(painted.contains("Temporary secret override"));
        assert!(!painted.contains("sensitive-token"));
        press(&mut app, KeyCode::End);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.global_envs[0].vars[0].value, "original-sensitive-token");
        assert!(!app.global_envs[0].vars[0].has_runtime_override());
        app.on_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
        assert_eq!(
            app.global_envs[0].vars[0].value,
            "temporary-sensitive-token"
        );
        assert!(app.global_envs[0].vars[0].has_runtime_override());
        let saved = crate::persistence::PersistedEnv::from_environment(&app.global_envs[0]);
        assert!(
            !serde_json::to_string(&saved)
                .unwrap()
                .contains("sensitive-token")
        );
    }
}
