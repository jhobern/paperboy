use std::path::{Path, PathBuf};

use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders};
use ratatui_explorer::{
    File as ExplorerFile, FileExplorer, FileExplorerBuilder, Theme as ExplorerTheme,
};

use crate::collection::Collection;
use crate::hurl::json_format::Prettified;
use crate::hurl::{FormField, FormFieldKind, HurlEntry, KvRow, METHODS};
use crate::i18n::{Language, Status, Strings};
use crate::persistence::{self, PendingWorkspaceReload, PersistedReport, PersistedState};
use crate::request::{self, AppVars, build_request_json};

use super::app::*;
use super::editor::*;
use super::git_save::GitSaveStage;
use super::new_request::*;
use super::remote::*;
use super::reports::ReportPane;
use super::reports::{ReportView, grid_col_at_x, result_column_widths};
use super::theme::THEME_COLOR_COUNT;
use super::theme_editor::ThemePane;
use crate::remote_flow::{RemoteKind, WorkspaceGitFilter, WorkspaceGitOrigin};
use crate::save_flow::SaveTargetKind;

/// Rows of Settings → Preferences, in the order `draw_overlay` lists them.
/// Named because the submenus have to come *back* to their own row, and a bare
/// index silently pointed at the wrong setting the moment a row was inserted.
const PREF_DISCARD_ON_ESC: usize = 6;
const PREF_DEFAULT_VIEW: usize = 7;
use crate::tui::clipboard::copy_to_clipboard;
use tui_panel_select::wrapcache::TextPos;
use tui_panel_select::{Motion, MouseConfig, MultiSelectPanel};

/// The entry index a Requests-list row addresses, or `None` for a folder or
/// "up" row.
fn row_entry(row: &crate::tree::Row) -> Option<usize> {
    match row {
        crate::tree::Row::Entry(i) => Some(*i),
        _ => None,
    }
}

/// The `(from, to)` entry indices `Alt+↑↓` should swap on a **Workspace** tab.
///
/// A Workspace tab's left pane is the filesystem tree (`ws_rows`), not the
/// loaded collection's request list (`rows`), so `list_cursor` counts folders,
/// collection files, reports and environments as well as requests. Reading the
/// cursor against `rows()` therefore picked an unrelated request — or, in a
/// tree with more rows than the open file has requests, silently nothing — and
/// reordered two requests the user was not pointing at. Everything here is
/// resolved against `ws_rows` for that reason.
///
/// The neighbour has to be a request of the *same* collection file at the
/// *same* tree depth: the tree interleaves several files, and a request can
/// only trade places with one it shares an `entries` list with. Depth keeps a
/// move inside its own title-folder, matching a plain tab, where `rows()` only
/// ever offers the folder being browsed. The scan stops on any row shallower
/// than the cursor, which is the tree's way of saying the folder ended.
fn ws_reorder_pair(col: &crate::collection::Collection, down: bool) -> Option<(usize, usize)> {
    use crate::collection::WsRow;
    let rows = col.ws_rows();
    let (from, file, depth) = match rows.get(col.list_cursor)? {
        WsRow::Request {
            idx,
            collection,
            depth,
            loaded: true,
            ..
        } => (*idx, collection.clone(), *depth),
        _ => return None,
    };
    let mut scan: Box<dyn Iterator<Item = &WsRow>> = if down {
        Box::new(rows.iter().skip(col.list_cursor + 1))
    } else {
        Box::new(rows.iter().take(col.list_cursor).rev())
    };
    scan.find_map(|row| match row {
        WsRow::Request {
            idx,
            collection,
            depth: d,
            loaded: true,
            ..
        } if *d == depth && *collection == file => Some((from, *idx)),
        // A deeper row is inside a subfolder of this one; keep looking past it.
        r if r.depth() > depth => None,
        // Anything at or above this depth ends the folder.
        _ => Some((from, from)),
    })
    .filter(|(f, t)| f != t)
}

impl TuiApp {
    /// What the wizard's clickable rows currently look like: which section is
    /// showing and how many rows each has. Used to notice that a keystroke
    /// moved the furniture, so a click queued behind it isn't resolved against
    /// rects that no longer describe the same cells.
    fn wizard_layout_signature(&self) -> Option<(usize, [usize; 8])> {
        let Some(Overlay::NewRequest(form)) = self.overlay.as_ref() else {
            return None;
        };
        Some((
            form.view_tab as usize,
            [
                form.headers.rows.len(),
                form.cookies.rows.len(),
                form.queries.rows.len(),
                form.options.rows.len(),
                form.form_fields.len(),
                form.asserts.len(),
                form.captures.len(),
                form.reports.len(),
            ],
        ))
    }

    pub(crate) fn on_key(&mut self, key: KeyEvent) {
        // The mouse hit map describes the frame last drawn, and the event loop
        // drains every queued event before drawing again. A keystroke that
        // deletes a wizard row therefore leaves hits pointing at cells that
        // have moved or gone, and a click arriving behind it would land on the
        // wrong one. Retire the map when that has happened and let the next
        // draw rebuild it. (Only when it *has*: the second click of an
        // activation pair has to survive a harmless keystroke, and clicks are
        // paired without a redraw in between.)
        let before = self.wizard_layout_signature();
        self.on_key_dispatch(key);
        if before.is_some() && self.wizard_layout_signature() != before {
            self.invalidate_mouse_hits();
        }
    }

    fn on_key_dispatch(&mut self, key: KeyEvent) {
        self.last_mouse_row = None;
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.ctrl_c();
            return;
        }
        // Ctrl+Y copies the current status/error line(s) to the clipboard.
        // Error text lives in the two status areas where it can't be
        // mouse-selected, so this is the one-key way to grab it — handy for
        // pasting into a bug report, or straight back into the editor. Two
        // channels are copied: the top status line (`app.status`, grabbed from
        // anywhere it shows) and — in the main view only — the runner error
        // (`response.error`, shown in the topbar; the overlay case is left to an
        // overlay's own Ctrl+Y so it isn't shadowed). Messages are left on
        // screen (not replaced with "Copied") so they stay readable/re-copyable.
        if key.code == KeyCode::Char('y') && key.modifiers.contains(KeyModifiers::CONTROL) {
            let mut parts: Vec<String> = Vec::new();
            if let Some(st) = &self.status {
                parts.push(st.text(&Strings::for_language(&self.language)));
            }
            if self.overlay.is_none() {
                let err = self
                    .response
                    .lock()
                    .unwrap()
                    .error_text(&Strings::for_language(&self.language));
                // Both channels report a refused send, in the same words --
                // copy the finding once (see the topbar in `draw`).
                if !err.is_empty() && !parts.contains(&err) {
                    parts.push(err);
                }
            }
            if !parts.is_empty() {
                copy_to_clipboard(&parts.join("\n"));
                return;
            }
        }
        if self.overlay.is_some() {
            self.on_key_overlay(key);
        } else {
            self.on_key_normal(key);
        }
    }

    /// Drive panel-scoped text selection in the Request JSON / Response
    /// panels. The app captures the mouse itself (see `tui::run`) precisely
    /// so a drag can be confined to whichever panel it started in — a click
    /// outside both panels' cached text areas clears any existing selection
    /// instead of starting a new one. Most overlays don't use the mouse and
    /// ignore these events entirely, except the Raw Mode / Raw JSON Mode
    /// editors (see `on_mouse_raw_text_editor`), which support their own
    /// click-drag selection scoped to their own text.
    ///
    /// A plain click-drag replaces the *entire* selection (clearing every
    /// region in both panels). Alt+Click+Drag instead *adds* a new region:
    /// whichever panel holds the live region has it finalized (kept, but no
    /// longer the draggable one) and a fresh one starts at the click point,
    /// so an arbitrary number of (possibly cross-panel) regions can be built
    /// up one at a time. Alt isn't used by terminals for their own
    /// native-selection bypass (that's Shift) or hyperlink-opening (that's
    /// usually Ctrl), so it's the one modifier that reliably reaches the app
    /// in both cases.
    pub(crate) fn on_mouse(&mut self, ev: MouseEvent) {
        let point = Position::new(ev.column, ev.row);
        match ev.kind {
            MouseEventKind::ScrollUp => {
                self.last_mouse_row = None;
                self.on_mouse_wheel(point, -1);
                return;
            }
            MouseEventKind::ScrollDown => {
                self.last_mouse_row = None;
                self.on_mouse_wheel(point, 1);
                return;
            }
            _ => {}
        }
        if self.overlay_is_raw_text_editor() {
            if matches!(ev.kind, MouseEventKind::Down(_)) {
                self.last_mouse_row = None;
            }
            self.on_mouse_raw_text_editor(ev);
            return;
        }
        // A right-click on an environment — either a Workspace tree's
        // environment file, or a row of the Environments panel — makes it the
        // active one. A terminal has nowhere sensible to hang a context menu,
        // so the one useful entry the GUI's menu offers is bound directly to
        // the gesture instead.
        if matches!(ev.kind, MouseEventKind::Down(MouseButton::Right))
            && self.overlay.is_none()
            && (self.right_click_revert_workspace_row(point)
                || self.right_click_activate_env(point))
        {
            return;
        }
        if matches!(ev.kind, MouseEventKind::Down(MouseButton::Left)) {
            self.mouse_drag_moved = false;
        }
        if matches!(ev.kind, MouseEventKind::Down(MouseButton::Left))
            && !ev.modifiers.contains(KeyModifiers::ALT)
        {
            if self.handle_mouse_down(point) {
                return;
            }
        } else if matches!(ev.kind, MouseEventKind::Down(_)) {
            self.last_mouse_row = None;
        }
        if self.overlay.is_some() {
            // The cell drill-down popup holds a selectable panel like any
            // other: the value it shows is the whole point of opening it, and
            // copying all of a 200-line response body to get one field is not
            // selecting.
            self.on_mouse_cell_popup(ev);
            return;
        }
        // The full-screen report view has its own three panels (source /
        // validation / results) with their own recorded hit-test areas.
        if self.active_is_report() {
            self.on_mouse_report(ev);
            return;
        }
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                // A click on either panel's scrollbar jumps straight to that
                // row's position in the content and starts a drag, without
                // touching any existing text selection.
                if let Some(pane) = self.scrollbar_pane_at(point) {
                    self.scrollbar_drag = Some(pane);
                    self.set_scroll_for_row(pane, ev.row);
                    return;
                }
                let pane = if self.main_text_area.contains(point) {
                    Some(Pane::Main)
                } else if self.resp_text_area.contains(point) {
                    Some(Pane::Response)
                } else {
                    None
                };
                // Clicking a panel selects it, like clicking any other pane —
                // this is how the Main and Response panels are reachable with
                // the mouse at all. (They begin a text selection too; that used
                // to be *all* they did, so they were the only panes you had to
                // reach with the keyboard.)
                if let Some(pane) = pane {
                    self.focus = pane;
                }
                // Two panels share one selection here, so the panel's own
                // `handle_mouse` isn't enough: which panel holds the live
                // region, and whether a click clears the *other* one, are
                // decisions above either of them.
                if ev.modifiers.contains(KeyModifiers::ALT) {
                    // Alt+Click *adds* a region: finalize whichever panel
                    // currently holds the live one (keeping it, and any
                    // earlier regions, painted) before a fresh one starts.
                    if let Some(active) = self.active_selection_pane()
                        && let Some(panel) = self.panel_mut(active)
                    {
                        panel.finalize_active();
                    }
                } else {
                    // A plain click replaces the *entire* selection, across
                    // both panels.
                    self.main_panel.clear();
                    self.resp_panel.clear();
                }
                if let Some(pane) = pane {
                    let area = self.panel_area(pane);
                    if let Some(panel) = self.panel_mut(pane) {
                        panel.begin(area, (ev.column, ev.row));
                    }
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(pane) = self.scrollbar_drag {
                    self.set_scroll_for_row(pane, ev.row);
                    return;
                }
                self.drag_selection_to((ev.column, ev.row));
                self.mouse_drag_moved = true;
            }
            MouseEventKind::Up(MouseButton::Left) => {
                if self.scrollbar_drag.take().is_some() {
                    return;
                }
                self.main_panel.end_drag();
                self.resp_panel.end_drag();
                if self.mouse_drag_moved {
                    self.copy_selection_only();
                }
            }
            _ => {}
        }
    }

    fn handle_mouse_down(&mut self, point: Position) -> bool {
        let Some(target) = self.mouse_hit_at(point) else {
            self.last_mouse_row = None;
            if self.mouse_top_layer.get() == MouseLayer::Popup {
                self.on_key(Self::mouse_key(KeyCode::Esc));
                self.invalidate_mouse_hits();
                return true;
            }
            return self.overlay.is_some();
        };
        let row_activation = match target {
            MouseHitTarget::SelectListRow(_)
            | MouseHitTarget::SelectGlobalEnvRow(_)
            | MouseHitTarget::ReportNodeRow(_)
            | MouseHitTarget::ReportSettingRow(_)
            | MouseHitTarget::ReportParamRow(_) => self.mouse_row_activation(target),
            _ => {
                self.last_mouse_row = None;
                false
            }
        };
        let mut keep_mouse_hits = false;
        let consumed = match target {
            MouseHitTarget::MenuFile => {
                self.overlay = Some(Overlay::FileMenu(0));
                true
            }
            MouseHitTarget::MenuSettings => {
                self.overlay = Some(Overlay::Options(0));
                true
            }
            MouseHitTarget::Tab(idx) => {
                self.focus = Pane::Tabs;
                self.activate_tab(idx);
                true
            }
            MouseHitTarget::FocusPane(pane) => {
                self.focus = pane;
                !matches!(pane, Pane::Main | Pane::Response)
            }
            MouseHitTarget::SelectListRow(row) => {
                self.select_row_in_pane(Pane::List, row);
                if row_activation {
                    self.on_enter();
                } else {
                    keep_mouse_hits = true;
                }
                true
            }
            MouseHitTarget::SelectGlobalEnvRow(row) => {
                self.select_row_in_pane(Pane::GlobalEnv, row);
                if row_activation {
                    self.on_enter();
                } else {
                    keep_mouse_hits = true;
                }
                true
            }
            MouseHitTarget::RunRequest => {
                self.primary_send();
                true
            }
            MouseHitTarget::ReportResultsCell => {
                // Clicking the grid also *selects* the report body, the way
                // clicking any other panel selects it. Without this an
                // embedded report's grid moved its own cell cursor while focus
                // stayed on the workspace tree beside it, so the next keypress
                // went somewhere the user wasn't looking. The cell click is
                // still allowed to decline the event (a click on the pinned
                // header row), which falls through to text selection.
                self.focus = Pane::Main;
                self.on_mouse_results_cell_click(point.x, point.y)
            }
            MouseHitTarget::ReportParamRow(row) => {
                self.focus = Pane::Main;
                if let Some(idx) = self.active_report_index() {
                    if let Some(rt) = self.reports.get_mut(idx) {
                        rt.param_selected = row;
                    }
                    if row_activation {
                        self.configure_selected_param();
                    } else {
                        keep_mouse_hits = true;
                    }
                }
                true
            }
            MouseHitTarget::ReportSettingRow(row) => {
                if let Some(idx) = self.active_report_index() {
                    if let Some(rt) = self.reports.get_mut(idx) {
                        rt.node_setting = Some(row);
                    }
                    if row_activation {
                        self.on_key_report_nodes(Self::mouse_key(KeyCode::Enter), idx);
                    } else {
                        keep_mouse_hits = true;
                    }
                }
                true
            }
            MouseHitTarget::ReportNodeRow(row) => {
                if let Some(idx) = self.active_report_index() {
                    if let Some(rt) = self.reports.get_mut(idx) {
                        rt.node_selected = row;
                        rt.node_setting = None;
                    }
                    if row_activation {
                        self.on_key_report_nodes(Self::mouse_key(KeyCode::Enter), idx);
                    } else {
                        keep_mouse_hits = true;
                    }
                }
                true
            }
            MouseHitTarget::OverlayRow(row) => {
                self.activate_mouse_overlay_row(row);
                true
            }
            MouseHitTarget::ConfirmChoice(choice) => {
                self.activate_mouse_confirm_choice(choice);
                true
            }
            MouseHitTarget::HelpTab(tab) => {
                self.overlay = Some(Overlay::Help(tab));
                self.help_scroll = 0;
                true
            }
            MouseHitTarget::PromptEditor => true,
            MouseHitTarget::PromptSecretCheckbox => {
                self.toggle_prompt_secret_checkbox();
                true
            }
            MouseHitTarget::EnvVarField(on_value) => {
                if let Some(Overlay::EnvVarForm(form)) = self.overlay.as_mut() {
                    form.on_value = on_value;
                }
                true
            }
            MouseHitTarget::BrowserListRow(row) => {
                self.click_browser_row(row);
                true
            }
            MouseHitTarget::BrowserNameField => {
                self.browser_name_focused = true;
                true
            }
            MouseHitTarget::WorkspacePickerRow(row) => {
                self.click_workspace_picker_row(row);
                true
            }
            MouseHitTarget::NewRequestField(field) => {
                self.focus_new_request_field(field);
                true
            }
            MouseHitTarget::NewRequestActivate(field) => {
                self.activate_new_request_field(field);
                true
            }
            MouseHitTarget::NewRequestTab(tab) => {
                self.click_new_request_tab(tab);
                true
            }
            MouseHitTarget::NewRequestDropdown(kind, row) => {
                self.click_new_request_dropdown(kind, row);
                true
            }
            MouseHitTarget::ThemeEditorRow(row) => {
                self.click_theme_editor_row(row);
                true
            }
            MouseHitTarget::ThemeEditorColor(row) => {
                self.click_theme_editor_color(row);
                true
            }
            MouseHitTarget::ThemeEditorColorChoice(row) => {
                self.click_theme_editor_color_choice(row);
                true
            }
            MouseHitTarget::RemoteWizardRow(row) => {
                self.click_remote_wizard_row(row);
                true
            }
            MouseHitTarget::GitSaveWizardRow(row) => {
                self.click_git_save_wizard_row(row);
                true
            }
            MouseHitTarget::Scroll(MouseScrollTarget::Main) => {
                self.focus = Pane::Main;
                false
            }
            MouseHitTarget::Scroll(MouseScrollTarget::Response) => {
                self.focus = Pane::Response;
                false
            }
            MouseHitTarget::Scroll(MouseScrollTarget::ReportPane(_)) => {
                self.focus = Pane::Main;
                false
            }
            MouseHitTarget::Scroll(_) => false,
        };
        if consumed && !keep_mouse_hits {
            self.invalidate_mouse_hits();
        }
        consumed
    }

    fn mouse_row_activation(&mut self, target: MouseHitTarget) -> bool {
        let activate = self.last_mouse_row == Some(target);
        self.last_mouse_row = if activate { None } else { Some(target) };
        activate
    }

    fn mouse_key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn on_mouse_wheel(&mut self, point: Position, dir: i32) {
        let Some(target) = self.mouse_scroll_target_at(point) else {
            return;
        };
        let old_focus = self.focus;
        match target {
            MouseScrollTarget::List => {
                let ci = self.active_tab;
                if let Some(col) = self.collections.get(ci) {
                    let len = if col.is_workspace() {
                        col.ws_rows().len()
                    } else {
                        col.rows().len()
                    };
                    let cur = col.list_cursor;
                    if len > 0 {
                        let next = (cur as i32 + dir).clamp(0, len as i32 - 1) as usize;
                        self.select_row_in_pane(Pane::List, next);
                        self.focus = old_focus;
                    }
                }
            }
            MouseScrollTarget::GlobalEnv => {
                let len = self.env_rows().len();
                if len > 0 {
                    let next = (self.global_env_idx as i32 + dir).clamp(0, len as i32 - 1) as usize;
                    self.select_row_in_pane(Pane::GlobalEnv, next);
                    self.focus = old_focus;
                }
            }
            MouseScrollTarget::Main => {
                let max = self.main_max_scroll as i32;
                let next = (self.main_panel.scroll() as i32 + dir * 3).clamp(0, max) as u16;
                self.main_panel.set_scroll(next);
            }
            MouseScrollTarget::Response => {
                let max = self.resp_max_scroll as i32;
                let next = (self.resp_panel.scroll() as i32 + dir * 3).clamp(0, max) as u16;
                self.resp_panel.set_scroll(next);
            }
            MouseScrollTarget::ReportPane(pane) => {
                if self.active_report_index().is_some()
                    && let Some(panel) = self.report_panel_mut(pane)
                {
                    // Scroll the panel directly (including the results grid):
                    // the wheel moves the *viewport*, leaving the cell cursor
                    // where it is even if that scrolls it off-screen. The draw
                    // code only re-centres on the cursor after keyboard
                    // navigation, so the wheel is no longer fought each frame.
                    let next = (panel.scroll() as i32 + dir * 3)
                        .max(0)
                        .min(u16::MAX as i32);
                    panel.set_scroll(next as u16);
                }
            }
            MouseScrollTarget::Help => {
                self.help_scroll = if dir < 0 {
                    self.help_scroll.saturating_sub(3)
                } else {
                    self.help_scroll.saturating_add(3)
                };
            }
            MouseScrollTarget::ReportCellPopup => self.scroll_result_cell_popup(dir * 3),
            MouseScrollTarget::WizardBody
            | MouseScrollTarget::WizardAllSections
            | MouseScrollTarget::WizardKvd(_)
            | MouseScrollTarget::WizardForm
            | MouseScrollTarget::WizardAsserts
            | MouseScrollTarget::WizardCaptures
            | MouseScrollTarget::WizardReports
            | MouseScrollTarget::WizardComputed => {
                self.on_key(Self::mouse_key(if dir < 0 {
                    KeyCode::Up
                } else {
                    KeyCode::Down
                }));
            }
            MouseScrollTarget::OverlayList
            | MouseScrollTarget::BrowserList
            | MouseScrollTarget::WorkspacePicker
            | MouseScrollTarget::ThemeEditor
            | MouseScrollTarget::RemoteWizard
            | MouseScrollTarget::GitSaveWizard => {
                self.on_key(Self::mouse_key(if dir < 0 {
                    KeyCode::Up
                } else {
                    KeyCode::Down
                }));
            }
        }
        self.invalidate_mouse_hits();
    }

    fn activate_mouse_overlay_row(&mut self, row: usize) {
        match self.overlay.as_mut() {
            Some(Overlay::FileMenu(sel))
            | Some(Overlay::ChangesMenu(sel))
            | Some(Overlay::FileLoadMenu(sel))
            | Some(Overlay::FileImportMenu(sel))
            | Some(Overlay::FileSaveMenu(sel))
            | Some(Overlay::FileLoadSource(_, sel))
            | Some(Overlay::FileSaveDest(_, sel))
            | Some(Overlay::Options(sel))
            | Some(Overlay::Preferences(sel))
            | Some(Overlay::LanguageMenu(sel)) => *sel = row,
            Some(Overlay::RequestViewMenu(sel)) => {
                *sel = row.min(1);
                self.apply_request_view(row.min(1));
            }
            Some(Overlay::EnvPopup(popup)) => {
                popup.idx = row;
                return;
            }
            Some(Overlay::EnvCollision(collision)) => collision.sel = row,
            Some(Overlay::ReportColumns(picker)) => picker.selected = row,
            Some(Overlay::ReportBind(picker)) => picker.selected = row,
            Some(Overlay::ProbeMenu(menu)) => menu.selected = row,
            Some(Overlay::ReportNodeMenu(menu)) => menu.selected = row,
            Some(Overlay::ReportSettingMenu(menu)) => menu.selected = row,
            Some(Overlay::ReportNodeRequest(form)) => form.selected = row,
            Some(Overlay::ReportNodeEnvs(form)) => form.selected = row,
            Some(Overlay::ReportNodeFiles(form)) => form.selected = row,
            Some(Overlay::ReportNodeWithField(form)) => form.selected = row,
            Some(Overlay::ReportNodeAssign(form)) => form.selected = row,
            Some(Overlay::ReportNodeList(form)) => form.selected = row,
            Some(Overlay::ReportNodeVars(form)) => form.selected = row,
            Some(Overlay::ReportNodeComputed(form)) => form.selected = row,
            _ => return,
        }
        self.on_key(Self::mouse_key(KeyCode::Enter));
    }

    fn activate_mouse_confirm_choice(&mut self, choice: usize) {
        match self.overlay.as_mut() {
            Some(Overlay::Confirm { sel, .. })
            | Some(Overlay::CloseGitWorkspace { sel, .. })
            | Some(Overlay::WorkspaceReloadConfirm { sel, .. })
            | Some(Overlay::WorkspaceStorageChoice { sel, .. })
            | Some(Overlay::WorkspaceGitSaveUnsaved { sel, .. })
            | Some(Overlay::WorkspaceSwitchUnsaved { sel, .. })
            | Some(Overlay::StaleBodyNotes { sel, .. }) => {
                *sel = choice;
                self.on_key(Self::mouse_key(KeyCode::Enter));
            }
            _ => {}
        }
    }

    fn toggle_prompt_secret_checkbox(&mut self) {
        if let Some(Overlay::Prompt {
            secret_checkbox: Some(checked),
            ..
        }) = self.overlay.as_mut()
        {
            *checked = !*checked;
        }
    }

    fn scroll_result_cell_popup(&mut self, delta: i32) {
        if let Some(Overlay::ReportCellPopup { panel, .. }) = self.overlay.as_mut() {
            let next = (panel.scroll() as i32 + delta).max(0).min(u16::MAX as i32);
            panel.set_scroll(next as u16);
        }
    }

    fn click_browser_row(&mut self, row: usize) {
        let Some((action, mut ex)) =
            take_overlay!(self, Overlay::Browser(action, ex) => (action, ex))
        else {
            return;
        };
        let len = ex.files().len();
        if row >= len {
            self.overlay = Some(Overlay::Browser(action, ex));
            return;
        }
        let activate = ex.selected_idx() == row;
        ex.set_selected_idx(row);
        self.overlay = Some(Overlay::Browser(action, ex));
        self.browser_name_focused = false;
        if activate {
            self.on_key(Self::mouse_key(KeyCode::Enter));
        }
    }

    fn click_workspace_picker_row(&mut self, row: usize) {
        let Some(mut picker) = take_overlay!(self, Overlay::WorkspacePicker(p) => p) else {
            return;
        };
        let activate = picker.selected == row;
        if picker.entries.get(row).is_some_and(|entry| !entry.is_dir) {
            picker.selected = row;
        }
        self.overlay = Some(Overlay::WorkspacePicker(picker));
        if activate {
            self.on_key(Self::mouse_key(KeyCode::Enter));
        }
    }

    fn focus_new_request_field(&mut self, field: NewField) {
        if let Some(Overlay::NewRequest(form)) = self.overlay.as_mut() {
            if !form.field_exists(field) {
                return;
            }
            let prev_focus = form.focus;
            form.focus = field;
            if form.focus != prev_focus {
                form.suggest_hi = None;
                let landed_on_populated_key = matches!(form.focus, NewField::Kvd(KvdKind::Header, i, HdrCol::Key)
                    if form.headers.get(i).is_some_and(|r| !r.key.text().is_empty()))
                    || matches!(form.focus, NewField::Computed(i, CapCol::Expr)
                    if form.generators.get(i).is_some_and(|r| !r.expr.text().is_empty()));
                form.suggest_hidden = landed_on_populated_key;
                form.gen_browse = false;
                let landed_on_kind = matches!(form.focus, NewField::FormField(i, FormCol::Kind)
                    if form.form_fields.get(i).is_some());
                form.kind_dropdown_hidden = landed_on_kind;
                form.ctype_hi = None;
                let landed_on_populated_ctype = matches!(form.focus, NewField::FormField(i, FormCol::Ctype)
                    if form.form_fields.get(i).is_some_and(|r| !r.ctype.text().is_empty()));
                form.ctype_dropdown_hidden = landed_on_populated_ctype;
            }
        }
    }

    fn activate_new_request_field(&mut self, field: NewField) {
        self.focus_new_request_field(field);
        self.on_key(Self::mouse_key(match field {
            NewField::Method | NewField::Target => KeyCode::Char(' '),
            NewField::Kvd(_, _, HdrCol::Enabled) | NewField::FormField(_, FormCol::Enabled) => {
                KeyCode::Char(' ')
            }
            _ => KeyCode::Enter,
        }));
    }

    fn click_new_request_tab(&mut self, tab: WizardTab) {
        if let Some(Overlay::NewRequest(form)) = self.overlay.as_mut() {
            form.view_tab = tab;
            if tab != WizardTab::All {
                form.focus = form.first_field_of(tab);
            }
        }
    }

    fn click_new_request_dropdown(&mut self, kind: WizardDropdownKind, row: usize) {
        let s = Strings::for_language(&self.language);
        let Some(Overlay::NewRequest(form)) = self.overlay.as_mut() else {
            return;
        };
        match kind {
            WizardDropdownKind::HeaderName => {
                if let Some((_, sugs)) = form.key_dropdown() {
                    if let Some(name) = sugs.get(row).copied() {
                        form.suggest_hi = Some(row);
                        form.accept_suggestion(name);
                        form.focus_next(true, true);
                    }
                }
            }
            WizardDropdownKind::FormKind => {
                if let NewField::FormField(i, FormCol::Kind) = form.focus
                    && let Some(form_row) = form.form_fields.get_mut(i)
                {
                    form_row.kind = match row {
                        1 => FormFieldKind::File,
                        2 => FormFieldKind::Base64File,
                        _ => FormFieldKind::Text,
                    };
                    form.kind_dropdown_hidden = true;
                }
            }
            WizardDropdownKind::ContentType => {
                form.ctype_hi = Some(row);
                form.accept_content_type(&s);
                form.focus_next(true, true);
            }
        }
    }

    fn click_theme_editor_row(&mut self, row: usize) {
        let len = self.theme_picker_len();
        if let Some(Overlay::ThemeEditor(st)) = self.overlay.as_mut() {
            st.pane = ThemePane::List;
            st.list_idx = row.min(len.saturating_sub(1));
        }
        self.on_key(Self::mouse_key(KeyCode::Enter));
    }

    fn click_theme_editor_color(&mut self, row: usize) {
        if let Some(Overlay::ThemeEditor(st)) = self.overlay.as_mut() {
            st.pane = ThemePane::Fields;
            if row >= THEME_COLOR_COUNT {
                st.name_focused = true;
                return;
            }
            st.name_focused = false;
            st.field = row.min(THEME_COLOR_COUNT - 1);
        }
        self.on_key(Self::mouse_key(KeyCode::Enter));
    }

    fn click_theme_editor_color_choice(&mut self, _row: usize) {
        self.on_key(Self::mouse_key(KeyCode::Enter));
    }

    fn click_remote_wizard_row(&mut self, row: usize) {
        let mut activate = false;
        let lang = self.language.clone();
        if let Some(Overlay::RemoteGit(w)) = self.overlay.as_mut() {
            let recent_len = w.recent.len();
            match w.stage() {
                RemoteStage::Connect => {
                    if row == 0 || row == 1 {
                        w.field = row as u8;
                        w.recent_sel = None;
                    } else if row >= 10 {
                        let idx = row - 10;
                        if idx < recent_len {
                            w.recent_sel = Some(idx);
                            activate = true;
                        }
                    }
                }
                RemoteStage::PickRef => {
                    let s = Strings::for_language(&lang);
                    if row < w.flow.ref_choices(&s).len() {
                        w.sel = row;
                        activate = true;
                    }
                }
                RemoteStage::PickFile => {
                    if row < w.flow.pickable_files().len() {
                        w.sel = row;
                        activate = true;
                    }
                }
                RemoteStage::PickWorkspaceFilter => {
                    w.sel = row.min(WorkspaceGitFilter::ALL.len().saturating_sub(1));
                    activate = true;
                }
                _ => {}
            }
        }
        if activate {
            self.on_key(Self::mouse_key(KeyCode::Enter));
        }
    }

    fn click_git_save_wizard_row(&mut self, row: usize) {
        let mut activate = false;
        if let Some(Overlay::GitSave(w)) = self.overlay.as_mut() {
            match w.stage() {
                GitSaveStage::Connect => {
                    w.field = row.min(2) as u8;
                }
                GitSaveStage::ChoosePaths => {
                    w.field = row.min(2) as u8;
                    if row == 1 {
                        w.flow.include_env = !w.flow.include_env;
                    }
                }
                GitSaveStage::ChooseTarget => {
                    if row == 0 {
                        w.flow.target_kind = if w.flow.target_kind == SaveTargetKind::Branch {
                            SaveTargetKind::Tag
                        } else {
                            SaveTargetKind::Branch
                        };
                    } else if row == 1 {
                        w.sel = None;
                    } else if row >= 10 {
                        let idx = row - 10;
                        if idx < w.flow.refs().branches.len() {
                            w.sel = Some(idx);
                            activate = true;
                        }
                    }
                }
                GitSaveStage::CommitMessage => {}
                _ => {}
            }
        }
        if activate {
            self.on_key(Self::mouse_key(KeyCode::Enter));
        }
    }

    /// Which panel (if any) has its scrollbar under `point`.
    fn scrollbar_pane_at(&self, point: Position) -> Option<Pane> {
        if self.main_scrollbar_area.contains(point) {
            Some(Pane::Main)
        } else if self.resp_scrollbar_area.contains(point) {
            Some(Pane::Response)
        } else {
            None
        }
    }

    /// Set `pane`'s scroll offset to whatever position along its scrollbar
    /// track `row` maps to (clamped to the track's own bounds), so clicking
    /// or dragging anywhere in the track jumps/scrolls proportionally —
    /// mirroring how a native scrollbar behaves. The proportional mapping now
    /// lives in `tui-panel-select` (`MultiSelectPanel::scroll_to_track_row`),
    /// which derives the scrollable extent from the track height itself.
    fn set_scroll_for_row(&mut self, pane: Pane, row: u16) {
        let area = match pane {
            Pane::Main => self.main_scrollbar_area,
            Pane::Response => self.resp_scrollbar_area,
            _ => return,
        };
        if let Some(panel) = self.panel_mut(pane) {
            panel.scroll_to_track_row(area, row);
        }
    }

    /// Whether the current overlay is Raw Mode's or Raw JSON Mode's editor —
    /// the only overlays that accept mouse events (for their own click-drag
    /// text selection).
    fn overlay_is_raw_text_editor(&self) -> bool {
        matches!(
            self.overlay,
            Some(Overlay::Prompt {
                kind: PromptKind::Raw { .. } | PromptKind::RawJson(_),
                ..
            })
        )
    }

    /// Drive click-drag text selection inside Raw Mode's / Raw JSON Mode's
    /// editor (the actual Hurl or JSON text opened with Shift+H / Shift+J),
    /// mirroring the Main/Response panels' mouse-selection behavior but
    /// scoped to `prompt_editor_area` and the editor's own
    /// `sel_anchor`/`(row, col)` cursor instead of a `MultiSelectPanel`. A
    /// click outside the editor's text area (e.g. on the border or hint) is
    /// ignored rather than starting a selection at a nonsensical position.
    fn on_mouse_raw_text_editor(&mut self, ev: MouseEvent) {
        let area = self.prompt_editor_area;
        if area.width == 0 || area.height == 0 {
            return;
        }
        let Some(Overlay::Prompt { editor, .. }) = self.overlay.as_mut() else {
            return;
        };
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left)
                if area.contains(Position::new(ev.column, ev.row)) =>
            {
                let (row, col) = editor.point_to_row_col((ev.column, ev.row), area);
                editor.row = row;
                editor.col = col;
                editor.sel_anchor = Some((row, col));
            }
            MouseEventKind::Drag(MouseButton::Left) if editor.sel_anchor.is_some() => {
                let (row, col) = editor.point_to_row_col((ev.column, ev.row), area);
                editor.row = row;
                editor.col = col;
            }
            MouseEventKind::Up(MouseButton::Left) => {
                if let Some(text) = editor.selected_text() {
                    copy_to_clipboard(&text);
                    self.status = Some(Status::Copied);
                }
            }
            _ => {}
        }
    }

    // ===== Report view: mouse selection + scrollbar (full-screen panels) =====

    /// Mouse handling for the full-screen report view. Mirrors [`on_mouse`]'s
    /// Main/Response behaviour, but over the report tab's own three panels
    /// (source / validation / results) using the areas recorded during draw
    /// (`report_pane_areas`/`report_pane_bars`). Selection is offered in
    /// navigation mode only — while the source panel has edit focus, the inline
    /// editor owns keystrokes and the panel isn't the live view.
    fn on_mouse_report(&mut self, ev: MouseEvent) {
        // In edit mode the source isn't rendered through `source_panel`, so
        // there's nothing to select; ignore mouse then.
        if self
            .active_report_index()
            .is_some_and(|i| self.reports[i].editor.is_some())
        {
            return;
        }
        let point = Position::new(ev.column, ev.row);
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(pane) = self.report_scrollbar_pane_at(point) {
                    self.report_scrollbar_drag = Some(pane);
                    self.set_report_scroll_for_row(pane, ev.row);
                    return;
                }
                let pane = self.report_pane_at(point);
                // A plain click on the Results pane in Results-view mode drives
                // the cell cursor (first click selects; click on the same cell
                // opens the popup) rather than starting a text selection.
                // Clicks on the header/border rows, out-of-bounds cells, or
                // Alt+Clicks still fall through to the text-selection path.
                if pane == Some(ReportPane::Results)
                    && !ev.modifiers.contains(KeyModifiers::ALT)
                    && self.active_report_index().is_some_and(|i| {
                        self.reports[i].view == ReportView::Results
                            && self.reports[i].result.is_some()
                    })
                    && self.on_mouse_results_cell_click(ev.column, ev.row)
                {
                    return;
                }
                // Three panels, one selection between them — as in the main
                // view, the clearing and the copying span panels, so this
                // stays hand-wired rather than going through `handle_mouse`.
                if ev.modifiers.contains(KeyModifiers::ALT) {
                    // Alt+Click adds a region: finalize the live one first.
                    if let Some(active) = self.active_report_selection_pane()
                        && let Some(panel) = self.report_panel_mut(active)
                    {
                        panel.finalize_active();
                    }
                } else {
                    self.clear_report_selections();
                }
                if let Some(pane) = pane {
                    // Clicking a report panel selects the report body, exactly
                    // as clicking the Main or Response panel does in the normal
                    // view. For a report embedded in a workspace this is the
                    // difference between the keyboard following the click and
                    // it staying on the tree.
                    self.focus = Pane::Main;
                    let area = self.report_selection_area(pane);
                    // A click on the results grid's pinned band (the metric
                    // summary and the header row) is not on the panel's text at
                    // all — those lines are painted over the top of it. Starting
                    // a selection there anyway clamped it onto the first
                    // scrolling row, so the summary highlighted while the
                    // clipboard quietly got the data row hidden behind it.
                    if area.height == 0 || !area.contains(Position::new(ev.column, ev.row)) {
                        return;
                    }
                    if let Some(panel) = self.report_panel_mut(pane) {
                        panel.begin(area, (ev.column, ev.row));
                    }
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(pane) = self.report_scrollbar_drag {
                    self.set_report_scroll_for_row(pane, ev.row);
                    return;
                }
                self.drag_report_selection_to((ev.column, ev.row));
                self.mouse_drag_moved = true;
            }
            MouseEventKind::Up(MouseButton::Left) => {
                if self.report_scrollbar_drag.take().is_some() {
                    return;
                }
                self.end_report_drags();
                if self.mouse_drag_moved {
                    self.copy_report_selection_only();
                }
            }
            _ => {}
        }
    }

    /// Map a click inside the Results pane to a cell `(data_row, col)` and
    /// update the cell cursor. If the click lands on the already-selected cell,
    /// open the drill-down popup (second-click activation). Returns `true` if
    /// the click was consumed (landed on a valid data cell); `false` means the
    /// click should fall through to the text-selection handler.
    ///
    /// Geometry: the rows that scroll are `report_results_body`, which is the
    /// pane's inner rect minus everything pinned above it — the metric summary
    /// (nothing, or a line per ground-truthed column) and then the grid's
    /// header row. `results_panel.scroll()` counts lines of *that* panel, whose
    /// first line is grid line `report_results_first_line`. So:
    ///   grid_line = (row − body.y) + scroll + first_line
    ///   grid line 0 is the header; data row `n` is grid line `n + 1`
    /// A click above `body` is on the pinned band and falls through.
    fn on_mouse_results_cell_click(&mut self, col: u16, row: u16) -> bool {
        let Some(idx) = self.active_report_index() else {
            return false;
        };
        let area = self.report_pane_areas[ReportPane::Results.idx()];
        let body = self.report_results_body;
        if area.width == 0 || area.height == 0 || body.width == 0 || body.height == 0 {
            return false;
        }
        // The pinned band (and anything past the last rendered row) is not a
        // cell; fall through to the text-selection path.
        if row < body.y || row >= body.y.saturating_add(body.height) {
            return false;
        }
        let Some(result) = &self.reports[idx].result else {
            return false;
        };
        let scroll = self.reports[idx].results_panel.scroll() as usize;
        let grid_line = (row - body.y) as usize + scroll + self.report_results_first_line;
        // Grid line 0 is the header row — only reachable when it isn't pinned.
        if grid_line == 0 {
            return false;
        }
        let data_row = grid_line - 1;
        // The cursor counts rows *on screen*, as the keyboard and the popup do:
        // with a filter up the grid holds fewer rows than the run did, and the
        // lines below the last one — blank pane, or a `STATISTICS` summary row,
        // which is not a data row either — belong to no cell at all. Bounding
        // this against the run's own row count instead let a click on empty
        // space select a row that wasn't being shown.
        let visible = self.reports[idx].visible_result_rows();
        if data_row >= visible.len() {
            return false;
        }
        let header = self.reports[idx]
            .report
            .flow()
            .map(|f| f.header)
            .unwrap_or_default();
        // Reuse the same column-width computation as the renderer so the click
        // lands on the right column.
        let x_off = (col as usize).saturating_sub(area.x as usize);
        let columns = result.resolved_columns(&header);
        let widths = result_column_widths(
            result,
            &header,
            &visible,
            self.reports[idx].shown_sort(),
            &self.reports[idx].baseline_summary(&header, &columns),
        );
        let n_cols = widths.len();
        if n_cols == 0 {
            return false;
        }
        // Always present for a run's grid (see the draw code), so a click maps
        // to the same column whether or not a run is going.
        let show_icons = true;
        let col_offset = self.reports[idx].results_col_offset;
        let clicked_col = grid_col_at_x(&widths, x_off, show_icons, col_offset).min(n_cols - 1);
        let new_cell = (data_row, clicked_col);
        let prev_cell = self.reports[idx].cell_cursor;
        if prev_cell == Some(new_cell) {
            // Second click on the same cell: open the drill-down popup.
            self.open_result_cell_popup();
        } else {
            self.reports[idx].cell_cursor = Some(new_cell);
        }
        true
    }

    /// Which report panel (if any) has `point` inside its recorded text area.
    fn report_pane_at(&self, point: Position) -> Option<ReportPane> {
        ReportPane::ALL
            .into_iter()
            .find(|p| self.report_pane_areas[p.idx()].contains(point))
    }

    /// Which report panel (if any) has its scrollbar under `point`.
    fn report_scrollbar_pane_at(&self, point: Position) -> Option<ReportPane> {
        ReportPane::ALL
            .into_iter()
            .find(|p| self.report_pane_bars[p.idx()].contains(point))
    }

    /// The screen rect a report panel's *selectable text* occupies — what
    /// `begin`/`drag`/`extend` measure a point against.
    ///
    /// For the Source and Validation panes that is simply the pane. The Results
    /// pane is the exception: its metric summary and grid header are pinned
    /// above the rows that scroll and are painted by the panel's *caller*, so
    /// only `report_results_body` holds text the panel knows about. Measuring
    /// against the whole pane instead shifted every row by the pinned height.
    fn report_selection_area(&self, pane: ReportPane) -> Rect {
        match pane {
            ReportPane::Results => self.report_results_body,
            _ => self.report_pane_areas[pane.idx()],
        }
    }

    /// The active report tab's `MultiSelectPanel` for `pane` (mutable).
    fn report_panel_mut(&mut self, pane: ReportPane) -> Option<&mut MultiSelectPanel> {
        let idx = self.active_report_index()?;
        let rt = self.reports.get_mut(idx)?;
        Some(match pane {
            ReportPane::Source => &mut rt.source_panel,
            ReportPane::Validation => &mut rt.validation_panel,
            ReportPane::Results => &mut rt.results_panel,
        })
    }

    /// Which report panel currently holds the live (still-draggable /
    /// -extendable) selection, if any.
    fn active_report_selection_pane(&self) -> Option<ReportPane> {
        let idx = self.active_report_index()?;
        let rt = self.reports.get(idx)?;
        if rt.source_panel.active_selection().is_some() {
            Some(ReportPane::Source)
        } else if rt.validation_panel.active_selection().is_some() {
            Some(ReportPane::Validation)
        } else if rt.results_panel.active_selection().is_some() {
            Some(ReportPane::Results)
        } else {
            None
        }
    }

    fn clear_report_selections(&mut self) {
        if let Some(idx) = self.active_report_index() {
            let rt = &mut self.reports[idx];
            rt.source_panel.clear();
            rt.validation_panel.clear();
            rt.results_panel.clear();
        }
    }

    /// Mouse selection inside the report cell drill-down popup: drag to
    /// select, Alt+Drag to add a second region, release to copy — the same
    /// gestures the panes behind it answer to, so the popup isn't a place
    /// where the mouse stops working.
    ///
    /// A click outside the popup's text is left alone rather than clearing the
    /// selection: the popup is small and centred, so "outside" is usually the
    /// border or the view behind it, and losing a selection to a stray click
    /// there would be the opposite of what the click was for.
    fn on_mouse_cell_popup(&mut self, ev: MouseEvent) {
        let area = self.report_cell_popup_area;
        let copy_on_release =
            matches!(ev.kind, MouseEventKind::Up(MouseButton::Left)) && self.mouse_drag_moved;
        let Some(Overlay::ReportCellPopup { panel, .. }) = self.overlay.as_mut() else {
            return;
        };
        if area.width == 0 || area.height == 0 {
            return;
        }
        if matches!(ev.kind, MouseEventKind::Drag(MouseButton::Left)) {
            self.mouse_drag_moved = true;
        }
        // The panel drives the whole gesture. `copy_on_release` stays off
        // because every copy in this app has to go through our clipboard
        // wrapper (which pins the mode under test); the crate would call its
        // own, unpinned, and the suite would reach the real clipboard.
        let config = MouseConfig {
            copy_on_release: false,
            clear_on_outside_click: false,
            add_region_modifier: Some(KeyModifiers::ALT),
        };
        panel.handle_mouse(ev, area, &config);
        let copied = match copy_on_release {
            true => panel.selected_text(None).filter(|t| !t.is_empty()),
            false => None,
        };
        // Copying is the reason to select at all, and the release is where the
        // rest of the app does it — but the clipboard call needs `self` back.
        if let Some(text) = copied {
            crate::tui::clipboard::copy_to_clipboard(&text);
            self.status = Some(crate::i18n::Status::Copied);
        }
    }

    fn drag_report_selection_to(&mut self, point: (u16, u16)) {
        let Some(pane) = self.active_report_selection_pane() else {
            return;
        };
        let area = self.report_selection_area(pane);
        if let Some(panel) = self.report_panel_mut(pane) {
            panel.drag(area, point);
        }
    }

    fn end_report_drags(&mut self) {
        if let Some(idx) = self.active_report_index() {
            let rt = &mut self.reports[idx];
            rt.source_panel.end_drag();
            rt.validation_panel.end_drag();
            rt.results_panel.end_drag();
        }
    }

    fn set_report_scroll_for_row(&mut self, pane: ReportPane, row: u16) {
        let area = self.report_pane_bars[pane.idx()];
        if let Some(panel) = self.report_panel_mut(pane) {
            panel.scroll_to_track_row(area, row);
        }
    }

    /// Shift+Arrow in the report view: move the end of the active report-panel
    /// selection by a character / line, mirroring [`extend_selection`] for the
    /// Main/Response panels.
    pub(crate) fn extend_report_selection(&mut self, dir: KeyCode) {
        let motion = match dir {
            KeyCode::Left => Motion::Left,
            KeyCode::Right => Motion::Right,
            KeyCode::Up => Motion::Up,
            KeyCode::Down => Motion::Down,
            _ => return,
        };
        let Some(pane) = self.active_report_selection_pane() else {
            return;
        };
        let area = self.report_selection_area(pane);
        if let Some(panel) = self.report_panel_mut(pane) {
            panel.extend(motion, area);
        }
    }

    /// Copy every active report-panel selection region to the clipboard,
    /// falling back — with nothing selected — to the whole text of whichever
    /// panel the current view primarily shows (results grid in the results
    /// view, else the flow source). Bound to `y` and the mouse-release handler,
    /// mirroring [`Self::copy_selection_to_clipboard`].
    pub(crate) fn copy_report_selection_to_clipboard(&mut self) {
        if self.copy_report_selection_only() {
            return;
        }
        if let Some(text) = self.report_whole_view_text()
            && !text.is_empty()
        {
            copy_to_clipboard(&text);
            self.status = Some(Status::Copied);
        }
    }

    /// The whole text of whichever panel the report view primarily shows —
    /// what `y` copies when nothing is selected.
    ///
    /// The results grid is assembled rather than taken: its pinned band (the
    /// score, then the column names) is painted *over* the panel rather than
    /// through it, so the panel's own text is the data rows alone. A copy of
    /// "the results" that starts at the first row, with no header and no
    /// accuracy, is a table the reader has to guess the shape of.
    pub(crate) fn report_whole_view_text(&self) -> Option<String> {
        let idx = self.active_report_index()?;
        let rt = &self.reports[idx];
        match rt.view {
            crate::tui::reports::ReportView::Results => {
                let body = rt.results_panel.whole_text().unwrap_or_default();
                if rt.results_pinned_text.is_empty() {
                    Some(body.to_string())
                } else {
                    Some(format!("{}\n{body}", rt.results_pinned_text.join("\n")))
                }
            }
            crate::tui::reports::ReportView::Source => {
                rt.source_panel.whole_text().map(str::to_string)
            }
            // The node outline isn't a text panel; `y` there is a no-op.
            crate::tui::reports::ReportView::Nodes => None,
        }
    }

    /// The report-view counterpart of [`Self::copy_selection_only`]: copy only
    /// genuinely selected regions, with no whole-panel fallback, so that
    /// releasing a click that selected nothing leaves the clipboard alone.
    pub(crate) fn copy_report_selection_only(&mut self) -> bool {
        let Some(idx) = self.active_report_index() else {
            return false;
        };
        let parts: Vec<String> = {
            let rt = &self.reports[idx];
            let mut parts = rt.source_panel.selected_parts(None);
            parts.extend(rt.validation_panel.selected_parts(None));
            parts.extend(rt.results_panel.selected_parts(None));
            parts
        };
        if parts.is_empty() {
            return false;
        }
        copy_to_clipboard(&parts.join("\n\n"));
        self.status = Some(Status::Copied);
        true
    }

    /// The Main/Response text panel for `pane` (immutable), or `None` for a
    /// pane that holds no selectable body text.
    fn panel(&self, pane: Pane) -> Option<&MultiSelectPanel> {
        match pane {
            Pane::Main => Some(&self.main_panel),
            Pane::Response => Some(&self.resp_panel),
            _ => None,
        }
    }

    /// The Main/Response text panel for `pane` (mutable), or `None` for a
    /// pane that holds no selectable body text.
    fn panel_mut(&mut self, pane: Pane) -> Option<&mut MultiSelectPanel> {
        match pane {
            Pane::Main => Some(&mut self.main_panel),
            Pane::Response => Some(&mut self.resp_panel),
            _ => None,
        }
    }

    /// The screen Rect `pane`'s body was last drawn into (used as the panel's
    /// inner area for begin/drag/extend/highlight). `Rect::default()` for a
    /// pane that holds no selectable body text.
    fn panel_area(&self, pane: Pane) -> Rect {
        match pane {
            Pane::Main => self.main_text_area,
            Pane::Response => self.resp_text_area,
            _ => Rect::default(),
        }
    }

    /// Which of the two body panels currently holds the *live* (active,
    /// still-draggable / -extendable) selection region, if any. At most one
    /// does at a time: starting a plain selection clears both panels first,
    /// and Alt+Click finalizes the live one before beginning the next — so
    /// this is the panel a drag / Shift+Arrow / autoscroll acts on.
    fn active_selection_pane(&self) -> Option<Pane> {
        if self.main_panel.active_selection().is_some() {
            Some(Pane::Main)
        } else if self.resp_panel.active_selection().is_some() {
            Some(Pane::Response)
        } else {
            None
        }
    }

    /// Whether what the Response panel is *showing* differs from what a copy
    /// of it should *produce* — the two cases where `draw` publishes
    /// `resp_full_body` / `resp_compact_line_maps` alongside the panel's own
    /// content.
    ///
    /// Both copy paths — whole-panel ([`Self::whole_panel_text`]) and
    /// drag-selection ([`Self::resp_full_selected_parts`]) — have to agree on
    /// this, or the same gesture on the same screen would yield different
    /// text depending on whether an unrelated toggle happened to be on.
    fn resp_text_is_abridged(&self) -> bool {
        self.response_compact
            || (self.response_section == ResponseSection::Captures && !self.response_reveal)
    }

    /// The entire (unscrolled, unwrapped) text of whichever of Main
    /// (Request JSON) / Response `pane` is — `None` if that panel is
    /// neither, has no content cached yet, or is simply empty. Backs the
    /// "copy the whole panel" fallback that kicks in when `y` is pressed
    /// with no active selection.
    pub(crate) fn whole_panel_text(&self, pane: Pane) -> Option<String> {
        // With the Response compact overview on, the panel holds the *shortened*
        // text; the whole-panel copy fallback must still yield the untruncated
        // body (the "hard mode" of the compact-view feature), so consult the
        // cached full body first. `resp_full_body` is only non-empty on frames
        // that actually drew a compactable body.
        //
        // A masked Captures section is the same bargain — bullets on screen,
        // real values on the clipboard — and caches the same two fields, so one
        // condition covers both.
        if pane == Pane::Response && self.resp_text_is_abridged() && !self.resp_full_body.is_empty()
        {
            return Some(self.resp_full_body.to_string());
        }
        let text = self.panel(pane)?.whole_text()?;
        if text.is_empty() {
            return None;
        }
        Some(text.to_string())
    }

    /// Continue the live selection drag to `point` on whichever panel owns
    /// it. When the drag has moved past that panel's own top/bottom edge, the
    /// panel doesn't just clamp the point back inside (stalling the selection
    /// there): it starts auto-scrolling in that direction, extending the
    /// selection a full line at a time so it keeps growing for as long as the
    /// drag stays outside the bounds — even without further mouse movement,
    /// since [`autoscroll_tick`](Self::autoscroll_tick) is also ticked once
    /// per idle main-loop iteration (see `tui::run`).
    fn drag_selection_to(&mut self, point: (u16, u16)) {
        let Some(pane) = self.active_selection_pane() else {
            return;
        };
        let area = self.panel_area(pane);
        if let Some(panel) = self.panel_mut(pane) {
            // The panel itself handles the "dragged past the edge" case:
            // it starts (and immediately advances) an auto-scroll that the
            // idle main loop keeps ticking (see `autoscroll_tick`).
            panel.drag(area, point);
        }
    }

    /// One "tick" of any panel's auto-scroll — a selection drag being held
    /// past that panel's top/bottom edge. Called once per idle main-loop
    /// iteration (see `tui::run`) so the drag keeps revealing (and selecting)
    /// further lines even without further mouse movement. At most one panel
    /// has a pending auto-scroll at a time (the one with the live drag), but
    /// ticking both is harmless and keeps this policy-free.
    pub(crate) fn autoscroll_tick(&mut self) {
        if self.main_panel.has_pending_autoscroll() {
            let area = self.main_text_area;
            self.main_panel.autoscroll_tick(area);
        }
        if self.resp_panel.has_pending_autoscroll() {
            let area = self.resp_text_area;
            self.resp_panel.autoscroll_tick(area);
        }
    }

    /// Whether any panel has a selection drag held past its edge, waiting for
    /// [`autoscroll_tick`](Self::autoscroll_tick) to keep scrolling — the
    /// idle main loop checks this to decide whether to keep ticking.
    pub(crate) fn has_pending_autoscroll(&self) -> bool {
        self.main_panel.has_pending_autoscroll() || self.resp_panel.has_pending_autoscroll()
    }

    /// Shift+Arrow: move the *end* of the active selection by one character
    /// (Left/Right, crossing line boundaries) or one logical line (Up/Down,
    /// keeping the same column where possible) — a keyboard-only way to
    /// adjust a selection already started with the mouse, without redoing
    /// the whole drag. The panel scrolls itself to keep the moved end in view.
    pub(crate) fn extend_selection(&mut self, dir: KeyCode) {
        let motion = match dir {
            KeyCode::Left => Motion::Left,
            KeyCode::Right => Motion::Right,
            KeyCode::Up => Motion::Up,
            KeyCode::Down => Motion::Down,
            _ => return,
        };
        let Some(pane) = self.active_selection_pane() else {
            return;
        };
        let area = self.panel_area(pane);
        if let Some(panel) = self.panel_mut(pane) {
            panel.extend(motion, area);
        }
    }

    /// Concatenate the extracted text of every active selection region —
    /// across both the Request (`main_panel`) and Response (`resp_panel`)
    /// bodies — in reading order: Main before Response, and within each
    /// panel by where each region actually starts in the text (not the order
    /// the regions were drawn in). So dragging the end of a body first and
    /// then Alt+Click+Dragging the start still copies start-then-end. Pure
    /// (no clipboard I/O), so the multi-region logic is directly
    /// unit-testable; `None` when there's nothing selected anywhere.
    pub(crate) fn concatenated_selection_text(&self) -> Option<String> {
        let mut parts = Vec::new();
        parts.extend(self.main_panel.selected_parts(None));
        // In the Response pane's compact overview, a drag selects *shortened*
        // text — but a copy must still yield the untruncated values, so expand
        // the selection back through the compaction map (see
        // `resp_full_selected_parts`). A masked Captures section is abridged
        // the same way and expands through the same map. Outside both there's
        // nothing to expand and we take the panel's own extracted text.
        if self.resp_text_is_abridged() {
            parts.extend(self.resp_full_selected_parts());
        } else {
            parts.extend(self.resp_panel.selected_parts(None));
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("\n\n"))
        }
    }

    /// The Response pane's selection, expanded so a drag over the *compacted*
    /// overview copies the untruncated values (the "hard mode" of the compact
    /// feature for a partial selection, complementing the whole-panel copy in
    /// [`whole_panel_text`]). Each selected region's logical positions are in
    /// compacted-text coordinates; they're translated through
    /// `resp_compact_line_maps` into full-body coordinates and handed to a
    /// throwaway panel loaded with the full body, so the crate's own
    /// multi-region extraction produces the text. Falls back to the live
    /// panel's `selected_parts` whenever there's no map to expand through
    /// (e.g. a frame that didn't draw a compactable body).
    fn resp_full_selected_parts(&self) -> Vec<String> {
        let maps = &self.resp_compact_line_maps;
        if maps.is_empty() || self.resp_full_body.is_empty() {
            return self.resp_panel.selected_parts(None);
        }
        // Translate one compacted position to its full-body counterpart,
        // clamping into the line map so an out-of-range column can't panic.
        let translate = |pos: TextPos| -> TextPos {
            let Some(line_map) = maps.get(pos.line) else {
                return pos;
            };
            if line_map.is_empty() {
                return pos;
            }
            let idx = pos.col.min(line_map.len() - 1);
            TextPos::new(pos.line, line_map[idx])
        };
        let mut regions: Vec<(TextPos, TextPos)> = self.resp_panel.finalized_selections();
        if let Some(active) = self.resp_panel.active_selection() {
            regions.push(active);
        }
        if regions.is_empty() {
            return Vec::new();
        }
        // Extraction reads logical lines, so the wrap width is irrelevant here;
        // a wide width just avoids any wrapping while the cache is built.
        let mut scratch = MultiSelectPanel::new();
        scratch.set_content(self.resp_full_body.clone(), usize::from(u16::MAX));
        for (anchor, cursor) in regions {
            scratch.push_finalized(translate(anchor), translate(cursor));
        }
        scratch.selected_parts(None)
    }

    /// Copy every active text selection region to the clipboard (see
    /// `concatenated_selection_text`). Bound to the `y` shortcut, which exists
    /// because a copy can silently fail depending on the terminal emulator /
    /// multiplexer, so users need an explicit, repeatable way to retry without
    /// having to redo every drag.
    ///
    /// With nothing selected, `y` falls back to copying the *whole* content
    /// of whichever of the Main (Request JSON) / Response panels currently
    /// has focus — so the whole request/response can be grabbed without
    /// first having to drag-select every line of a possibly huge body. The
    /// mouse-release path deliberately does *not* do this; see
    /// [`Self::copy_selection_only`].
    pub(crate) fn copy_selection_to_clipboard(&mut self) {
        if self.copy_selection_only() {
            return;
        }
        if let Some(text) = self.whole_panel_text(self.focus) {
            copy_to_clipboard(&text);
            self.status = Some(Status::Copied);
        }
    }

    /// Copy only what is genuinely selected, reporting whether anything was.
    ///
    /// This is the mouse-release path, which deliberately has *no* whole-panel
    /// fallback: a release that follows no drag is how a panel is focused, and
    /// filling the clipboard with the entire panel because of it would quietly
    /// throw away whatever the user had copied earlier. The caller gates this
    /// on `mouse_drag_moved` as well, because `begin` always leaves a
    /// degenerate one-character region behind that would otherwise count as a
    /// selection.
    pub(crate) fn copy_selection_only(&mut self) -> bool {
        if let Some(text) = self.concatenated_selection_text() {
            copy_to_clipboard(&text);
            self.status = Some(Status::Copied);
            return true;
        }
        false
    }

    pub(crate) fn on_key_overlay(&mut self, key: KeyEvent) {
        // Unlike the polls, this genuinely wants whatever is open: the match
        // below is exhaustive and every arm either puts an overlay back or
        // deliberately closes one. Taking unconditionally is only safe *because*
        // of that — see `take_overlay!` before copying this shape anywhere that
        // handles a single kind of overlay.
        let Some(overlay) = self.overlay.take() else {
            return;
        };
        match overlay {
            Overlay::ChangesMenu(sel) => self.changes_menu_key(key, sel),
            Overlay::Changes(view) => self.changes_key(key, *view),
            Overlay::Help(tab) => self.help_key_handler(key, tab),
            Overlay::RemoteGit(w) => self.on_key_remote(w, key),
            Overlay::PostmanImport(w) => self.on_key_postman(w, key),
            Overlay::GitSave(w) => self.on_key_git_save(w, key),
            Overlay::EnvPopup(popup) => self.on_key_env_popup(popup, key),
            Overlay::EnvCollision(collision) => self.on_key_env_collision(*collision, key),
            Overlay::ThemeEditor(state) => self.on_key_theme_editor(state, key),
            Overlay::WorkspacePicker(picker) => self.on_key_workspace_picker(picker, key),
            Overlay::CloseGitWorkspace { idx, path, sel } => {
                self.close_git_workspace_key_handler(key, idx, path, sel)
            }
            Overlay::WorkspaceGitSaveUnsaved { ci, sel } => {
                self.workspace_git_save_unsaved_key_handler(key, ci, sel)
            }
            Overlay::WorkspaceSwitchUnsaved { ci, target, sel } => {
                self.workspace_switch_unsaved_key_handler(key, ci, target, sel)
            }
            Overlay::StaleBodyNotes { ci, ei, sel } => {
                self.stale_body_notes_key_handler(key, ci, ei, sel)
            }
            Overlay::WorkspaceReloadConfirm { idx, reload, sel } => {
                self.workspace_reload_confirm_key_handler(key, idx, reload, sel)
            }
            // No key handling while a redownload is running — the user just
            // waits (mirrors `RemoteStage::Loading`, which is also inert).
            Overlay::WorkspaceReloadLoading { .. } => {}
            Overlay::WorkspaceStorageChoice {
                repo,
                name,
                origin,
                sel,
            } => self.workspace_storage_choice_key_handler(key, repo, name, origin, sel),
            Overlay::FileMenu(sel) => self.file_menu_key_handler(key, sel),
            Overlay::FileImportMenu(sel) => self.file_import_menu_key_handler(key, sel),
            Overlay::FileLoadMenu(sel) => self.file_load_menu_key_handler(key, sel),
            Overlay::FileSaveMenu(sel) => self.file_save_menu_key_handler(key, sel),
            Overlay::FileLoadSource(kind, sel) => self.file_load_source_key_handler(key, kind, sel),
            Overlay::FileSaveDest(kind, sel) => self.file_save_dest_key_handler(key, kind, sel),
            Overlay::Options(sel) => self.options_key_handler(key, sel),
            Overlay::Preferences(sel) => self.preferences_key_handler(key, sel),
            Overlay::Confirm { action, sel } => self.confirm_key_handler(key, action, sel),
            Overlay::LanguageMenu(sel) => self.language_menu_key_handler(key, sel),
            Overlay::RequestViewMenu(sel) => self.request_view_menu_key_handler(key, sel),
            Overlay::Prompt {
                kind,
                editor,
                title,
                mask,
                reset_to,
                secret_intact,
                secret_checkbox,
            } => self.prompt_key_handler(
                key,
                kind,
                editor,
                title,
                mask,
                reset_to,
                secret_intact,
                secret_checkbox,
            ),
            Overlay::EnvVarForm(form) => self.env_var_form_key_handler(key, form),
            Overlay::Browser(action, ex) => self.browser_key_handler(key, action, ex),
            Overlay::NewRequest(form) => self.new_request_key_handler(key, form),
            Overlay::ReportCellPopup {
                title,
                content,
                panel,
            } => self.result_cell_popup_key_handler(key, title, content, panel),
            Overlay::ReportColumns(picker) => self.report_columns_key_handler(key, picker),
            Overlay::ReportBind(picker) => self.report_bind_key_handler(key, picker),
            Overlay::ProbeMenu(menu) => self.probe_menu_key_handler(key, menu),
            Overlay::ReportNodeMenu(menu) => self.report_node_menu_key_handler(key, menu),
            Overlay::ReportSettingMenu(menu) => self.report_setting_menu_key_handler(key, menu),
            Overlay::ReportNodeRequest(form) => self.report_node_request_key_handler(key, form),
            Overlay::ReportNodeEnvs(form) => self.report_node_envs_key_handler(key, form),
            Overlay::ReportNodeFiles(form) => self.report_node_files_key_handler(key, form),
            Overlay::ReportNodeWithField(form) => {
                self.report_node_with_field_key_handler(key, form)
            }
            Overlay::ReportNodeAssign(form) => self.report_node_assign_key_handler(key, form),
            Overlay::ReportNodeList(form) => self.report_node_list_key_handler(key, form),
            Overlay::ReportNodeVars(form) => self.report_node_vars_key_handler(key, form),
            Overlay::ReportNodeComputed(form) => self.report_node_computed_key_handler(key, form),
        }
    }

    pub(crate) fn on_key_normal(&mut self, key: KeyEvent) {
        // A standalone report strip tab has an entirely separate (much smaller)
        // key map handled in `reports.rs`; intercept it here before any of the
        // arms below, which freely index `self.collections[self.active_tab]` and
        // would panic on a report's unified tab index.
        if self.active_is_strip_report() {
            self.on_key_report(key);
            return;
        }
        // An embedded workspace report shows in the right pane while the
        // collection tree stays on the left (a valid collection index, so the
        // arms below are safe). When the report body holds focus, route body
        // keys to the report handler; otherwise fall through so the single tree
        // keeps driving tab/pane/tree navigation.
        //
        // The one exception is the run settings: they are a box in the middle
        // of the screen, and a box in the middle of the screen owns the
        // keyboard. They open straight from the tree (the `r`/F5 arm below runs
        // the report without ever entering the body, and a report that asks for
        // values opens its questions instead of running), so gating them on
        // body focus left the questions up while the arrow keys quietly walked
        // the tree behind them.
        if let Some(idx) = self.active_report_index()
            && (self.focus == Pane::Main || self.reports[idx].params_open)
        {
            self.on_key_report_body(key);
            return;
        }
        // Running the report you can see should not depend on which pane the
        // cursor happens to be in. With a report in the right pane, the tree's
        // selection *is* that report -- so the two run keys act on it from the
        // tree as well, saving a Tab in and a Tab back out for the one thing
        // anybody does with a report. Only these two: every other report key
        // (`c`, `b`, `v`, …) already means something to the tree, and quietly
        // changing what a letter does depending on the right pane's contents is
        // how a key map becomes unlearnable. `r` and `d` are unbound here, and
        // F5's "send the selection" reads the same way when the selection is a
        // report.
        if self.active_report_index().is_some()
            && !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT)
            && matches!(
                key.code,
                KeyCode::Char('r') | KeyCode::Char('d') | KeyCode::F(5)
            )
        {
            match key.code {
                KeyCode::Char('d') => self.open_report_dry_run(),
                _ => self.run_active_report(),
            }
            return;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        // Type-to-filter for the Global Environments panel, opened with `/`.
        // It has to swallow keys as a mode rather than filtering on any
        // keypress the way the file browser does: this panel binds bare letters
        // to actions (`a` activate, `x` delete, `u` undo, `q` quit), so typing
        // a name here without a mode would fire half of them. Handled before
        // the main match for the same reason.
        //
        // Gated on the pane still having focus: `on_key_env_filter` lets Tab
        // fall through, so without this the mode would stay armed in a pane the
        // user has walked away from and quietly eat every printable key in the
        // app — including the Requests list's own letter actions, and `q`. The
        // query itself survives, so coming back resumes typing into the filter
        // that is still on screen.
        if self.env_filter_typing
            && self.focus == Pane::GlobalEnv
            && self.on_key_env_filter(key, ctrl, alt)
        {
            return;
        }
        // Type-to-filter for the Requests list, opened with `/`. Same mode
        // treatment and the same reason: the list binds bare letters too (`x`
        // delete, `u` undo, `c` duplicate, `n` new), so a name typed without a
        // mode would set half of them off.
        //
        // Also gated on the pane still having focus, so Tab hands the keyboard
        // back to the rest of the app rather than leaving an invisible capture
        // running in a pane the user has moved away from. The query survives —
        // returning to the list resumes typing into the filter that is still on
        // screen.
        if self.list_filter_typing
            && self.focus == Pane::List
            && self.on_key_list_filter(key, ctrl, alt)
        {
            return;
        }
        match key.code {
            // Esc dismisses every active mouse text selection first (the
            // active one and any additional Alt+Click+Drag regions), so
            // nothing lingers highlighted; only takes effect when there is
            // at least one, so it doesn't shadow any other key's behaviour.
            KeyCode::Esc if self.has_any_selection() => self.clear_selections(),
            // Esc on the Environments panel clears an applied filter. Enter
            // leaves the filter box with the filter still on (so the narrowed
            // list can be navigated), and without this there'd be no way back
            // to the full list short of backspacing the query out.
            KeyCode::Esc if self.focus == Pane::GlobalEnv && !self.env_query.is_empty() => {
                self.env_query.clear();
                self.clamp_env_selection();
            }
            // The same way out of the Requests list's filter, for the same
            // reason — and it must come before the quit arm below, or clearing
            // a filter would close the app.
            KeyCode::Esc
                if self.focus == Pane::List
                    && !self.collections[self.active_tab].list_query.is_empty() =>
            {
                self.clear_list_filter(self.active_tab);
            }
            // With nothing left for it to dismiss, Esc quits exactly as `q`
            // does (confirmation and unsaved-work checks included). Backing out
            // of a TUI with Esc is the near-universal intuition, and it has to
            // come after the two arms above so it only ever fires once Esc has
            // run out of things to close.
            KeyCode::Esc => self.request_quit(),
            // `y` (vim-style "yank") copies to the clipboard on demand — an
            // explicit fallback for terminals where the automatic
            // copy-on-mouse-release OSC 52 write isn't picked up (e.g. no
            // passthrough configured in tmux/screen, or the terminal simply
            // ignores OSC 52). With a selection active, it (re-)copies just
            // that; with none, it copies the *whole* Request JSON / Response
            // panel, whichever currently has focus — `can_copy()` is the
            // single source of truth for "would `y` do anything right now",
            // shared with the footer hint so they can't drift apart.
            KeyCode::Char('y') if self.can_copy() => self.copy_selection_to_clipboard(),
            // `c` (Response pane) toggles the compact overview: long string
            // literals in the body are shortened to a `"head...tail"` form so a
            // body full of long opaque values (tokens, hashes, base64) can be
            // skimmed. Display-only — a whole-panel `y`-copy still yields the
            // full body (see `whole_panel_text`). Scoped to the Response pane so
            // it doesn't clash with `c`'s Requests-list "copy to workspace".
            // Also scoped to the Body section: there are no long string
            // literals to shorten in a header table, and toggling a flag with
            // no visible effect (that then surprises you on the way back to the
            // Body) is worse than doing nothing.
            KeyCode::Char('c')
                if self.focus == Pane::Response
                    && self.response_section == ResponseSection::Body =>
            {
                self.response_compact = !self.response_compact;
            }
            // `m` unmasks the Captures section. Scoped to the Response pane, so
            // it doesn't clash with `m`'s Requests-list "move to workspace", and
            // to the Captures section, where it is the only thing it could mean.
            //
            // Masked by default because a capture is usually a bearer token and
            // carries no "secret" marking of its own to go by (see
            // `TuiApp::response_reveal`). Display-only: `y` still copies the
            // real values, which is the point of being able to see them listed.
            KeyCode::Char('m')
                if self.focus == Pane::Response
                    && self.response_section == ResponseSection::Captures =>
            {
                self.response_reveal = !self.response_reveal;
            }
            // `i` (Response pane) steps the section tab bar — Body → Headers →
            // Body — and Shift+I steps back. Deliberately *not* `[`/`]`: those
            // mean "previous/next collection tab" from every pane, and giving
            // them a second meaning that depends on which panel holds the
            // cursor is exactly the kind of focus-sensitive rebinding that
            // makes a key map unlearnable. A ring rather than a toggle because
            // the runner captures more than Body and Headers (timings, capture
            // values, the redirect chain) and a third tab shouldn't need a
            // third key. Scoped to the Response pane so `i` stays free
            // elsewhere.
            // `a` (Response pane) opens the assert/capture palette: pick a
            // value the reply carried, then say what should be true of it next
            // time — or keep it in a variable for the next request. This is the
            // one action in the app that writes to the *request* from the
            // response, which is why it lives on the response's own pane rather
            // than in the wizard: the values it offers only exist here.
            //
            // Scoped to the Response pane so `a` stays free elsewhere (it adds
            // a node in the report editor).
            KeyCode::Char('a') if !ctrl && self.focus == Pane::Response => {
                self.open_probe_menu();
            }
            KeyCode::Char('i') if !ctrl && self.focus == Pane::Response => {
                self.cycle_response_section(true);
            }
            KeyCode::Char('I') if !ctrl && self.focus == Pane::Response => {
                self.cycle_response_section(false);
            }
            // The section tabs are a row of tabs, and Left/Right are what moves
            // along a row of tabs everywhere else in the app (the collection tab
            // bar, the environment panel). Nothing else claimed them in this
            // pane -- the body scrolls with Up/Down -- so the obvious key does
            // the obvious thing, and `i`/`I` stay as they were for anyone who
            // has learned them.
            KeyCode::Right if !ctrl && !shift && self.focus == Pane::Response => {
                self.cycle_response_section(true);
            }
            KeyCode::Left if !ctrl && !shift && self.focus == Pane::Response => {
                self.cycle_response_section(false);
            }
            // Shift+Arrow moves the *end* of an active selection, letting
            // the user fine-tune (or start extending, one line/char at a
            // time) a selection begun with the mouse, without redoing the
            // whole drag.
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down
                if shift && !ctrl && self.active_selection_pane().is_some() =>
            {
                self.extend_selection(key.code);
            }
            // Ctrl+W closes the active collection tab (an unambiguous alias for
            // `x`, usable regardless of which pane has focus).
            KeyCode::Char('w') if ctrl => self.close_active_tab(),
            // Ctrl+R (Requests list) reverts the selected request to its saved
            // on-disk version, discarding its in-memory edits (#19).
            KeyCode::Char('r') if ctrl && self.focus == Pane::List => self.begin_revert_request(),
            // Ctrl+B (Requests list) resolves body notes that no longer match
            // the body they were written for.
            KeyCode::Char('b') if ctrl && self.focus == Pane::List => {
                self.begin_resolve_body_notes()
            }
            // Ctrl+F (Workspace file-tree) toggles the extension filter that
            // hides non-workspace files (images, build output, …) so the tree
            // shows only `.hurl/.json/.vars/.trail`. Mirrors the picker's Tab
            // toggle, but the tree can't reuse Tab (there it cycles focus).
            KeyCode::Char('f')
                if ctrl
                    && self.focus == Pane::List
                    && self.collections[self.active_tab].is_workspace() =>
            {
                self.toggle_workspace_tree_filter(self.active_tab);
            }
            // `u` undoes the last destructive act *in the focused pane*, and
            // each arm below pairs with the `x` that does the destroying in
            // that same pane. Keeping the two on the same axis is what makes
            // the key predictable: there is no single time-ordered undo stack,
            // so without the pane to disambiguate, a user who deleted a
            // request, moved focus, and pressed `u` would get some unrelated
            // thing back instead — and would have to work out which.
            // Deliberately a plain unmodified key rather than a Ctrl+Shift
            // combo: terminal emulators commonly intercept Ctrl+Shift+T
            // themselves (as "new tab") before it ever reaches the app.
            KeyCode::Char('u') if self.focus == Pane::List => self.restore_deleted_request(),
            // `u` in the Global Environments panel reopens the most recently
            // deleted environment (mirroring how `x` deletes one there).
            KeyCode::Char('u') if self.focus == Pane::GlobalEnv => self.restore_deleted_env(),
            // `g` for "go to the active one". Scoped to the panel, like `o` and
            // `u` beside it, rather than taking an app-wide letter. A no-op
            // when nothing is active — the panel only advertises the key when
            // there is somewhere for it to go.
            KeyCode::Char('g') if self.focus == Pane::GlobalEnv => {
                self.jump_to_active_env();
            }
            // Reopens the most recently closed tab, pairing with the `x` that
            // closes one on the tab bar. Scoped to `Pane::Tabs` even though
            // Ctrl+W can close a tab from anywhere, because both close paths
            // (`finish_close_tab`, `close_active_report_tab`) land the focus on
            // the tab bar afterwards — so the undo is always reachable straight
            // after the close, and the "press (u) to reopen" status hint stays
            // true, without `u` meaning "reopen a tab" in panes that have their
            // own thing to undo.
            KeyCode::Char('u') if self.focus == Pane::Tabs => self.reopen_closed_tab(),
            // `s` would be mnemonic for "source" but is already the global
            // Settings menu. `o` is deliberately scoped to the Environments
            // panel and cycles the row origin filter without stealing a common
            // app-wide shortcut.
            KeyCode::Char('o') if self.focus == Pane::GlobalEnv => {
                if self.has_workspace_env_source() {
                    self.env_source = self.env_source.next();
                    self.clamp_env_selection();
                    self.save_state();
                }
            }
            // Ctrl+Shift+Left/Right reorders the active tab (index 0, the
            // built-in Request tab, never moves).
            KeyCode::Left if ctrl && shift => self.move_active_tab(false),
            KeyCode::Right if ctrl && shift => self.move_active_tab(true),
            KeyCode::Char('q') => self.request_quit(),
            KeyCode::Tab => self.cycle_focus(true),
            KeyCode::BackTab => self.cycle_focus(false),
            KeyCode::Char('f') => self.overlay = Some(Overlay::FileMenu(0)),
            // Ctrl+S saves whatever is in front of the user, by the same code
            // File ▸ Save runs — the shortcut everybody's fingers reach for
            // before they look for a menu. It has to be matched ahead of the
            // bare `s` below, which opens Settings: the two are one modifier
            // apart, and a save reflex landing in the Settings menu is a
            // silent no-op on the keystroke people trust most.
            KeyCode::Char('s') if ctrl => self.save_active(),
            KeyCode::Char('s') => {
                self.overlay = Some(Overlay::Options(0));
            }
            KeyCode::Char('?') | KeyCode::F(1) => {
                self.overlay = Some(Overlay::Help(0));
                self.help_scroll = 0;
                self.help_query.clear();
            }
            KeyCode::Char('b') => self.open_prompt_baseurl(),
            // `p` lays the selected request's JSON body out again. It is not
            // restricted to the Requests list: the body is what the Main panel
            // is showing, so the key means the same thing from either side of
            // the screen.
            KeyCode::Char('p') => self.prettify_selected_body(),
            // Fold the request's captures/asserts/generated summary away. A
            // request with a dozen asserts can otherwise fill the pane with
            // description and leave three rows for the request itself. The flip
            // is against what was last drawn, so the first press always does
            // the visible thing whichever way the automatic choice went.
            // In the Response pane it folds that response's per-assert list
            // instead -- the pane-scoped reading of "show me less of this",
            // matching how `x`, `u` and `/` already mean "the thing in this
            // pane". Both flips are against what was last drawn, so the first
            // press always does the visible thing.
            KeyCode::Char('z') if self.focus == Pane::Response => {
                self.response_asserts_folded = Some(!self.response_asserts_folded_now);
            }
            KeyCode::Char('z') => {
                self.request_meta_folded = Some(!self.request_meta_folded_now);
            }
            // `/` starts filtering the Global Environments panel by name. It
            // also focuses the panel, so it works as "find me an environment"
            // from wherever you are rather than only once the panel is focused
            // — with hundreds of environments that is the whole point of it.
            // `/` finds something in the pane that has focus: a request in the
            // Requests list, a row anywhere in a Workspace tab's tree, and
            // otherwise an environment variable — the pane-scoped reading of
            // "find me one of these", matching how `x` and `u` already mean
            // "the thing in this pane".
            //
            // A Workspace tab used to be excluded on the grounds that its tree
            // "has its own Ctrl+F filter", which was simply wrong: Ctrl+F there
            // toggles which *file types* the tree shows and has never searched
            // anything. The result was that `/` on the Requests panel of a
            // workspace silently jumped the focus to Environments, which is
            // both the commonest way to open a collection and the case where a
            // search is worth most.
            KeyCode::Char('/') if self.focus == Pane::List => {
                self.list_filter_typing = true;
            }
            KeyCode::Char('/') => {
                self.focus = Pane::GlobalEnv;
                self.env_filter_typing = true;
            }
            // Shift+R opens a brand-new PaperTrail report tab (report tabs live
            // after the collection tabs in the same strip). In a Workspace tab
            // it instead opens the new-report folder browser, seeded to the
            // highlighted folder (or the workspace root), so the report is
            // created inside the workspace and shown in the tree — regardless of
            // which pane holds focus, since "new report while viewing a
            // workspace" always means "put it in the workspace". (The browser's
            // Ctrl+N is the escape hatch for an unattached scratch report tab.)
            KeyCode::Char('R') if self.collections[self.active_tab].is_workspace() => {
                self.open_new_report_browser_for_tree(self.active_tab);
            }
            // Shift+N in a Workspace tab creates a new collection, report or
            // environment inside the highlighted folder (or the folder holding
            // the highlighted file). One prompt handles all three: the KIND
            // COMES FROM THE EXTENSION typed (`.hurl`/`.trail`/`.vars`), which
            // suits a keyboard UI better than a menu overlay and matches how
            // the browser's inline filename editor already works.
            KeyCode::Char('N') if self.collections[self.active_tab].is_workspace() => {
                self.open_new_workspace_item_prompt(self.active_tab);
            }
            // Shift+M moves the highlighted workspace FILE OR FOLDER into
            // another folder of the same workspace — the keyboard equivalent of
            // the graphical front-end's drag-and-drop in the tree. Requests
            // aren't files, so they keep the existing `m`/`c` transfer between
            // collections instead.
            KeyCode::Char('M') if self.collections[self.active_tab].is_workspace() => {
                self.start_workspace_item_move();
            }
            KeyCode::Char('R') => self.new_report_tab(),
            KeyCode::Char('+') | KeyCode::Char('=') => {
                self.response_pct = self.response_pct.saturating_sub(5).max(15);
                self.save_state();
            }
            KeyCode::Char('-') => {
                self.response_pct = (self.response_pct + 5).min(75);
                self.save_state();
            }
            KeyCode::Char('>') => {
                self.list_width = (self.list_width + 2).min(80);
                self.save_state();
            }
            KeyCode::Char('<') => {
                self.list_width = self.list_width.saturating_sub(2).max(20);
                self.save_state();
            }
            KeyCode::Char('[') => self.cycle_tab(false),
            KeyCode::Char(']') => self.cycle_tab(true),
            KeyCode::PageUp => self.cycle_tab(false),
            KeyCode::PageDown => self.cycle_tab(true),
            // Ctrl+Left/Right: a third prev/next-tab alias, easier to type
            // than PageUp/PageDown on many keyboards. Safe from any pane —
            // Ctrl+Left/Right's other meaning (jump to start/end of a text
            // field) only ever applies inside overlays, which are handled by
            // a completely separate key-handling path from this one.
            KeyCode::Left if ctrl => self.cycle_tab(false),
            KeyCode::Right if ctrl => self.cycle_tab(true),
            // F2 on the environments panel renames the selected Global
            // Environment; elsewhere it renames the active tab. The panel arm
            // is listed first so it wins when that panel is focused (otherwise
            // the tab-rename shortcut would shadow it).
            KeyCode::F(2) if self.focus == Pane::GlobalEnv && !self.env_rows().is_empty() => {
                if let Some(env_id) = self.selected_env_id() {
                    self.open_prompt_rename_env(env_id);
                }
            }
            // F2 renames the active tab — but, like `x`, only from the tab bar
            // itself. It used to be the fall-through arm, so it also fired
            // from the Requests list and the Request/Response panes, where the
            // thing under the cursor is a request rather than the tab: pressing
            // rename while a request is highlighted and being asked to rename
            // the *collection* is a straightforward misread of what has focus.
            KeyCode::F(2) if self.focus == Pane::Tabs && self.active_tab != 0 => {
                self.open_prompt_rename()
            }
            KeyCode::Char('x') if self.focus == Pane::List => {
                self.request_delete_selected_request()
            }
            // 'x' in the Global Environments panel deletes the selected
            // environment (any collections linked to it become unlinked).
            // Guarded by the confirm-on-delete-env preference; when it's off,
            // delete straight away (still undoable with `u`). A workspace file
            // that isn't loaded has nothing to delete — the panel lists it, but
            // `x` is not a way to delete files off disk.
            KeyCode::Char('x') if self.focus == Pane::GlobalEnv && !self.env_rows().is_empty() => {
                if let Some(idx) = self.selected_env_index() {
                    if self.confirm_on_delete_env {
                        self.overlay = Some(Overlay::Confirm {
                            action: ConfirmAction::DeleteEnv(idx),
                            sel: 1,
                        });
                    } else {
                        self.delete_global_env(idx);
                    }
                }
            }
            // `x` closes the active tab — but only from the Tabs bar itself.
            // It used to be the fall-through arm, so it also fired from the
            // Main and Response panes, where nothing on screen suggests a
            // keypress is aimed at the tab bar: reading a response, pressing
            // `x`, and losing the whole collection is a lot of damage for a
            // stray key. Every other `x` in this match deletes the thing its
            // own pane is about (a request in the list, an environment in the
            // Environments panel), so this one is now scoped the same way.
            // Ctrl+W still closes the active tab from anywhere — that's the
            // OS-wide convention for "close this", and it isn't a key anyone
            // hits by accident while reading.
            KeyCode::Char('x') if self.focus == Pane::Tabs && self.active_tab != 0 => {
                self.close_active_tab()
            }
            // 'm' / 'c' move / copy the highlighted request in a Workspace tab
            // to another collection file in the same workspace (a no-op unless
            // a request row of a workspace tab is highlighted). The workspace
            // picker then chooses the destination and writes it to disk.
            KeyCode::Char('m') if self.focus == Pane::List => self.start_workspace_transfer(true),
            // On a plain tab there is no other collection file to choose from,
            // so `c` means the one case the picker would have offered anyway:
            // duplicate the request where it stands.
            KeyCode::Char('c') if self.focus == Pane::List => {
                if self.collections[self.active_tab].is_workspace() {
                    self.start_workspace_transfer(false);
                } else {
                    self.duplicate_selected_request();
                }
            }
            // 'a' toggles activation of the selected Global Environment (at
            // most one may be active — activating one deactivates any other).
            // On an unopened workspace file it loads the file first: activating
            // it is exactly what you'd want next, and it's what Enter would
            // have had to do anyway.
            KeyCode::Char('a') if self.focus == Pane::GlobalEnv => {
                if self.selected_env_id().is_none() {
                    self.load_selected_env_row();
                }
                if let Some(idx) = self.selected_env_index() {
                    self.toggle_activate_env(idx);
                }
            }
            // 'a' on a Workspace tree's environment file makes it the active
            // environment — the terminal's answer to the GUI's right-click →
            // "Set as active environment". It loads the file first if it isn't
            // open yet, so activating one is a single keystroke from the tree
            // rather than "Enter here, then find it again in the panel".
            KeyCode::Char('a') if self.focus == Pane::List => {
                self.activate_selected_workspace_env();
            }
            // 'v' views the active tab's variables — its Environment's, and
            // the captures the tab has collected — in the same popup used by
            // the Global Environments list. Deliberately available from every
            // pane (not just the Tabs bar) since what `{{ VAR }}` is worth is
            // relevant no matter what's focused.
            //
            // It opens with no environment too. That used to be the one case
            // the key refused, back when the popup only listed an environment's
            // rows; but a tab with no environment can still have captured a
            // token, and refusing to open left the only view of it unreachable.
            KeyCode::Char('v') => {
                let popup = match self.collections[self.active_tab].env_id {
                    Some(env_id) => EnvPopupState::new(env_id),
                    None => EnvPopupState::unlinked(),
                };
                self.overlay = Some(Overlay::EnvPopup(popup));
            }
            // 'w' (re)opens the Workspace file-tree popup for the active
            // tab, so the user can choose a different collection from the
            // same folder — available from any pane, same rationale as 'v'.
            // A no-op on a tab that isn't Workspace-bound (creating a new
            // Workspace tab is only done via File → Load → "(W)orkspace…").
            KeyCode::Char('w') => self.open_workspace_picker_for_active_tab(),
            // Backspace closes the folder the cursor is in and moves onto its
            // row -- the way out of a folder, now that there is no "up" row to
            // press Enter on.
            KeyCode::Backspace if self.focus == Pane::List && self.list_can_go_up() => {
                self.list_folder_up(self.active_tab);
            }
            KeyCode::Char('n') => {
                let s = Strings::for_language(&self.language);
                let names: Vec<String> = self
                    .collections
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        if i == 0 {
                            s.tab_request.to_string()
                        } else {
                            c.name.clone()
                        }
                    })
                    .collect();
                let file_root = self.collections[self.active_tab]
                    .path
                    .as_ref()
                    .and_then(|p| p.parent().map(std::path::PathBuf::from));
                let mut form = NewReq::new(
                    self.vars.base_url.clone(),
                    names,
                    self.active_tab,
                    file_root,
                );
                // Prefill the Name field with the folder currently being
                // browsed, so saving without editing it creates the request
                // right where the user is looking, e.g. "Auth/" + typed name.
                let folder = &self.collections[self.active_tab].cursor_folder();
                if !folder.is_empty() {
                    form.name = Editor::new(&format!("{}/", folder.join("/")), false);
                }
                // A new request lands in the Requests list, so return focus
                // there when the wizard closes rather than the raw request view.
                self.wizard_return_focus = Pane::List;
                self.overlay = Some(Overlay::NewRequest(Box::new(form)));
            }
            // Shift+H opens Raw Mode (the actual Hurl text of the selected
            // request) as a secondary editing path to the Edit Request wizard.
            KeyCode::Char('H')
                if matches!(self.focus, Pane::List | Pane::Main)
                    && !self.collections[self.active_tab].entries.is_empty() =>
            {
                self.open_raw_mode_editor(self.active_tab);
            }
            // Shift+J opens Raw JSON Mode (the same JSON the Main panel
            // previews, in the JSON view) — the JSON-text counterpart to
            // Shift+H's Hurl-text editor, a third editing path alongside the
            // Edit Request wizard (Enter) and Raw Mode (Shift+H).
            KeyCode::Char('J')
                if matches!(self.focus, Pane::List | Pane::Main)
                    && !self.collections[self.active_tab].entries.is_empty() =>
            {
                self.open_raw_json_editor(self.active_tab);
            }
            // Alt+F5 runs every request in the active collection in order, in
            // one Hurl execution — the same "batch" behaviour as the CLI,
            // consistent with plain F5 for a single request.
            KeyCode::F(5) if alt => self.run_all_entries(self.active_tab),
            KeyCode::F(5) => self.primary_send(),
            KeyCode::Enter if ctrl => self.primary_send(),
            KeyCode::Enter => self.on_enter(),
            // Ctrl+↑/↓ scrolls the Response panel by a full page (its
            // current visible height) instead of one line at a time, making
            // it much quicker to move through large responses.
            KeyCode::Up if ctrl && self.focus == Pane::Response => {
                self.nav(-(self.resp_text_area.height.max(1) as i32));
            }
            KeyCode::Down if ctrl && self.focus == Pane::Response => {
                self.nav(self.resp_text_area.height.max(1) as i32);
            }
            // Alt+Up/Down reorder the highlighted request. Alt because the
            // bare arrows move the cursor and the two must not collide; a
            // modifier turning navigation into dragging is the usual idiom.
            // Placed above the plain arrow arms so it wins the match.
            KeyCode::Up if alt && self.focus == Pane::List => self.move_selected_request(false),
            KeyCode::Down if alt && self.focus == Pane::List => self.move_selected_request(true),
            KeyCode::Up | KeyCode::Char('k') => self.nav(-1),
            KeyCode::Down | KeyCode::Char('j') => self.nav(1),
            KeyCode::Left | KeyCode::Char('h') if self.focus == Pane::Tabs => self.cycle_tab(false),
            KeyCode::Right | KeyCode::Char('l') if self.focus == Pane::Tabs => self.cycle_tab(true),
            KeyCode::Left | KeyCode::Char('h') if self.focus == Pane::List => {
                // In a Workspace tab's file-tree, Left collapses an expanded
                // folder or navigates to the parent of a file/collapsed-folder;
                // for ordinary (non-workspace) tabs it scrolls the URL.
                let ci = self.active_tab;
                if self.collections[ci].is_workspace() {
                    self.on_left_workspace_list(ci);
                } else if self.list_on_open_folder(ci) || self.list_hscroll == 0 {
                    // A folder closes; a request scrolls its URL back to the
                    // start and only then steps out of the folder it is in.
                    // Both are what Left means where the cursor is: there is
                    // nothing to scroll on a folder row, and a URL scrolled
                    // half-way is exactly what the user is reading.
                    if self.list_can_go_up() {
                        self.list_folder_up(ci);
                    }
                } else {
                    self.scroll_list_h(-4);
                }
            }
            KeyCode::Right | KeyCode::Char('l') if self.focus == Pane::List => {
                // In a Workspace tab's file-tree, Right opens whatever is
                // highlighted (descend into a folder, or open/expand a
                // collection), matching a file browser; otherwise it
                // horizontally scrolls the selected request's URL.
                let ci = self.active_tab;
                // On an ordinary tab, Right opens the folder under the cursor
                // -- the mirror of Left, and what a file tree does -- and
                // scrolls the URL anywhere else.
                if !self.collections[ci].is_workspace() {
                    let col = &self.collections[ci];
                    if let Some(crate::tree::Row::Folder {
                        path,
                        expanded: false,
                    }) = col.rows().get(col.list_cursor)
                    {
                        let path = path.clone();
                        self.list_folder_toggle(ci, path);
                    } else {
                        self.scroll_list_h(4);
                    }
                    return;
                }
                let col = &self.collections[ci];
                let row = col
                    .is_workspace()
                    .then(|| col.ws_rows().into_iter().nth(col.list_cursor))
                    .flatten();
                match row {
                    // Expand a collapsed folder (Right = expand in tree nav).
                    Some(crate::collection::WsRow::Folder {
                        path,
                        expanded: false,
                        ..
                    })
                    | Some(crate::collection::WsRow::RequestFolder {
                        path,
                        expanded: false,
                        ..
                    }) => {
                        self.collections[ci].workspace_expanded.insert(path);
                        self.workspace_select_highlighted(ci);
                        self.save_state();
                    }
                    // Already expanded: do nothing (use Left to collapse).
                    Some(crate::collection::WsRow::Folder { expanded: true, .. })
                    | Some(crate::collection::WsRow::RequestFolder { expanded: true, .. }) => {}
                    // A collection row: (re)focus that collection. If it is
                    // collapsed this also expands it; if it was opened earlier
                    // but a *different* collection is now the loaded one, this
                    // reloads and refocuses it; if it is already the loaded,
                    // expanded collection this is a harmless no-op. Right never
                    // collapses a collection (use Left or a second Enter).
                    Some(crate::collection::WsRow::Collection { path, .. }) => {
                        if let Some(root) = self.collections[ci].workspace_root.clone() {
                            self.hide_embedded_report_for_root(&root);
                        }
                        self.activate_workspace_collection(ci, path);
                    }
                    // A request of another (expanded but not loaded) collection:
                    // Right loads that collection and lands on this request,
                    // mirroring Enter. (Loading may be deferred by an
                    // unsaved-edits prompt, in which case it lands on the first
                    // request.)
                    Some(crate::collection::WsRow::Request {
                        collection,
                        idx,
                        loaded: false,
                        ..
                    }) => {
                        self.open_workspace_collection(ci, collection.clone());
                        if self.collections[ci].path.as_deref() == Some(collection.as_path()) {
                            let n = self.collections[ci].entries.len();
                            self.collections[ci].selected_entry = idx.min(n.saturating_sub(1));
                            self.collections[ci].sync_folder_to_selected();
                            self.collections[ci].sync_ws_cursor();
                        }
                    }
                    // An environment file: Right opens it as a global
                    // environment (mirrors Enter), same as File → Load → Env.
                    Some(crate::collection::WsRow::Environment { path, .. }) => {
                        self.open_workspace_environment(&path);
                    }
                    // The expanded collection, or a request of the loaded
                    // collection: scroll the URL.
                    _ => self.scroll_list_h(4),
                }
            }
            KeyCode::Left | KeyCode::Char('h') if self.focus == Pane::GlobalEnv => {
                self.scroll_env_h(-4)
            }
            KeyCode::Right | KeyCode::Char('l') if self.focus == Pane::GlobalEnv => {
                self.scroll_env_h(4)
            }
            _ => {}
        }
    }

    pub(crate) fn primary_send(&mut self) {
        self.run_entry(self.active_tab);
    }

    /// Scroll the selected entry's URL horizontally in the collections list so
    /// long request URLs can be read to the end. Clamped so scrolling stops once
    /// the end of the name has come into view (no scrolling into blank space).
    pub(crate) fn scroll_list_h(&mut self, delta: i32) {
        let ci = self.active_tab;
        let sel = self.collections[ci].selected_entry;
        // Measure the SUBSTITUTED display length (what the list actually shows),
        // so scrolling stops once the substituted URL's end is in view.
        let env = self.effective_env(ci);
        let smap = crate::request::subst_map(&self.collections[ci], env.as_ref());
        let len = self.collections[ci]
            .entries
            .get(sel)
            .map(|e| crate::request::subst_display(&e.url, &smap).chars().count())
            .unwrap_or(0);
        self.list_hscroll = clamp_hscroll(self.list_hscroll, delta, len, self.list_scroll_w.get());
    }

    /// Scroll the selected Global Environment's name horizontally in the
    /// Global Environments list, clamped the same way as the collections list.
    pub(crate) fn scroll_env_h(&mut self, delta: i32) {
        let len = self
            .selected_env_row()
            .map(|r| r.name.chars().count())
            .unwrap_or(0);
        self.global_env_hscroll = clamp_hscroll(
            self.global_env_hscroll,
            delta,
            len,
            self.global_env_scroll_w.get(),
        );
    }

    /// Keys for the Global Environments panel's `/` filter, while it is
    /// capturing. Returns `true` when the key was consumed.
    ///
    /// Printable characters extend the query and Backspace trims it, both
    /// re-clamping the selection since the row the cursor was on may no longer
    /// be there. Enter keeps the filter but hands the keyboard back to the
    /// list, so the narrowed list can be navigated and acted on; Esc clears the
    /// filter outright (the way out of a filter you no longer want). Up/Down
    /// move the selection without leaving the filter, so a name can be typed
    /// and a match picked in one go. Everything else falls through to the
    /// panel's normal keys.
    fn on_key_env_filter(&mut self, key: KeyEvent, ctrl: bool, alt: bool) -> bool {
        match key.code {
            KeyCode::Char(c) if !ctrl && !alt && !c.is_control() => {
                self.env_query.push(c);
                self.clamp_env_selection();
            }
            KeyCode::Backspace => {
                self.env_query.pop();
                self.clamp_env_selection();
            }
            KeyCode::Esc => {
                self.env_query.clear();
                self.env_filter_typing = false;
                self.clamp_env_selection();
            }
            KeyCode::Enter => self.env_filter_typing = false,
            KeyCode::Up | KeyCode::Down => {
                let len = self.env_rows().len();
                if len > 0 {
                    // Wrap the way the panel's own j/k navigation does.
                    let cur = self.global_env_idx.min(len - 1) as i32;
                    let delta = if key.code == KeyCode::Down { 1 } else { -1 };
                    let next = (cur + delta).rem_euclid(len as i32) as usize;
                    self.select_row_in_pane(Pane::GlobalEnv, next);
                }
            }
            _ => return false,
        }
        true
    }

    /// Keys for the Requests list's `/` filter, while it is capturing.
    /// Returns `true` when the key was consumed.
    ///
    /// Deliberately the same shape as [`Self::on_key_env_filter`]: printable
    /// characters extend the query, Backspace trims, Enter keeps the filter but
    /// hands the keyboard back to the list, Esc clears it outright, and Up/Down
    /// move the selection without leaving the filter so a name can be typed and
    /// a match picked in one go. Two filters a Tab apart that behaved
    /// differently would be worse than either.
    fn on_key_list_filter(&mut self, key: KeyEvent, ctrl: bool, alt: bool) -> bool {
        let ci = self.active_tab;
        match key.code {
            KeyCode::Char(c) if !ctrl && !alt && !c.is_control() => {
                self.collections[ci].list_query.push(c);
                self.clamp_list_selection(ci);
            }
            KeyCode::Backspace => {
                self.collections[ci].list_query.pop();
                self.clamp_list_selection(ci);
            }
            KeyCode::Esc => {
                self.clear_list_filter(ci);
            }
            KeyCode::Enter => self.list_filter_typing = false,
            KeyCode::Up | KeyCode::Down => {
                let len = self.collections[ci].list_row_count();
                if len > 0 {
                    // Wrap the way the list's own j/k navigation does.
                    let cur = self.collections[ci].list_cursor.min(len - 1) as i32;
                    let delta = if key.code == KeyCode::Down { 1 } else { -1 };
                    let next = (cur + delta).rem_euclid(len as i32) as usize;
                    self.select_row_in_pane(Pane::List, next);
                }
            }
            _ => return false,
        }
        true
    }

    /// Drop the Requests list filter and leave its capture mode, putting the
    /// cursor back on the request that was highlighted.
    ///
    /// Restoring the folder matters: the filtered list is flat, so the match
    /// the user settled on can live somewhere quite different from the folder
    /// that was being browsed when they started typing. Clearing the filter
    /// without following the selection would drop them back where they began,
    /// having thrown away the thing they just went looking for.
    pub(crate) fn clear_list_filter(&mut self, ci: usize) {
        self.list_filter_typing = false;
        let col = &mut self.collections[ci];
        col.list_query.clear();
        // A Workspace tab's tree is not the loaded collection's request list,
        // so `selected_entry` says nothing about which *row* was highlighted —
        // the match could as easily have been a report or another file. Its
        // rows also come back in the same order once the filter goes, so the
        // cursor is simply clamped rather than re-derived.
        if col.is_workspace() {
            col.list_cursor = col.list_cursor.min(col.ws_rows().len().saturating_sub(1));
            return;
        }
        col.sync_folder_to_selected();
        let sel = col.selected_entry;
        col.list_cursor = col
            .rows()
            .iter()
            .position(|r| matches!(r, crate::tree::Row::Entry(i) if *i == sel))
            .unwrap_or(0);
    }

    /// Keep the Requests list selection inside the (possibly just narrowed) row
    /// list, and follow it with `selected_entry` so the right-hand panes show
    /// the request the cursor is actually on.
    fn clamp_list_selection(&mut self, ci: usize) {
        // A Workspace tab's rows are the tree, and its selection is followed by
        // the tree's own handler (which loads a collection, previews a report,
        // and so on) rather than by `selected_entry`; clamping the cursor into
        // the narrowed tree is all that is needed here.
        if self.collections[ci].is_workspace() {
            let len = self.collections[ci].ws_rows().len();
            self.collections[ci].list_cursor =
                self.collections[ci].list_cursor.min(len.saturating_sub(1));
            return;
        }
        let rows = self.collections[ci].rows();
        let cursor = self.collections[ci]
            .list_cursor
            .min(rows.len().saturating_sub(1));
        self.collections[ci].list_cursor = cursor;
        // Typing narrows the list under the cursor, so the row it lands on is
        // usually a different request; the panes to the right follow it, the
        // same as they would if the cursor had been moved by hand.
        if let Some(idx) = rows.get(cursor).and_then(row_entry) {
            let col = &mut self.collections[ci];
            col.selected_entry = idx;
            col.invalidate_request_json();
        }
        self.list_hscroll = 0;
    }

    /// Keep the Environments panel selection inside the (possibly just
    /// narrowed) row list, and reset the name's horizontal scroll since the
    /// selection is now on a different name.
    fn clamp_env_selection(&mut self) {
        self.global_env_idx = self
            .global_env_idx
            .min(self.env_rows().len().saturating_sub(1));
        self.global_env_hscroll = 0;
    }

    /// Put the Environments panel selection on the *active* environment.
    ///
    /// In a workspace of several hundred environments the active one is almost
    /// never on screen, and it is the row people most often want back — to read
    /// it, edit it, or deactivate it. Scrolling to it is hopeless, and
    /// filtering to it means already knowing its name, which is exactly what
    /// has been lost.
    ///
    /// The filters are widened as far as the row needs; see
    /// [`crate::env_panel::reveal_plan`], which the GUI's button follows too so
    /// the two panels behave the same.
    pub(crate) fn jump_to_active_env(&mut self) -> bool {
        let Some(id) = self.collections[self.active_tab].env_id else {
            return false;
        };
        let files = self.workspace_env_files();
        let Some(plan) = crate::env_panel::reveal_plan(
            &self.global_envs,
            &files,
            &self.env_query,
            self.effective_env_source(),
            id,
        ) else {
            return false;
        };
        if plan.clear_filter {
            self.env_query.clear();
        }
        if plan.widen_source {
            self.env_source = crate::env_panel::EnvSource::Both;
        }
        let Some(i) = self.env_rows().iter().position(|r| r.env_id() == Some(id)) else {
            return false;
        };
        self.select_row_in_pane(Pane::GlobalEnv, i);
        self.global_env_hscroll = 0;
        if plan.clear_filter || plan.widen_source {
            self.save_state();
        }
        true
    }

    /// Load the environment file the Environments panel selection is on, for a
    /// workspace row that hasn't been opened yet. Leaves the selection on the
    /// environment it became, so the action that triggered the load (Enter,
    /// `a`) can go straight on to act on it. A no-op on an already-loaded row.
    pub(crate) fn load_selected_env_row(&mut self) {
        let Some(path) = self
            .selected_env_row()
            .and_then(|r| r.file().map(PathBuf::from))
        else {
            return;
        };
        let Some(p) = path.to_str() else {
            return;
        };
        self.do_file_action(FileAction::LoadEnv, p);
        if let Some(id) = self
            .global_envs
            .iter()
            .find(|e| e.path.as_deref() == Some(path.as_path()))
            .map(|e| e.id)
        {
            self.select_env_row_by_id(id);
        }
    }

    pub(crate) fn panes(&self) -> Vec<Pane> {
        // An embedded workspace report replaces the tab's right pane (request +
        // response) with a single report body (`Pane::Main`), so `Tab` rotates
        // List ↔ report-body (↔ the Global Environments panel), skipping the
        // Response pane, which doesn't exist for a report.
        if self.active_report_index().is_some() {
            return vec![Pane::Tabs, Pane::List, Pane::Main, Pane::GlobalEnv];
        }
        // Reading order: top-left (List/Collections) → top-right (Main/Request
        // JSON) → bottom-left (Env/Environments) → bottom-right (Response),
        // with the Tabs bar first since it sits above everything else.
        vec![
            Pane::Tabs,
            Pane::List,
            Pane::Main,
            Pane::GlobalEnv,
            Pane::Response,
        ]
    }

    pub(crate) fn cycle_focus(&mut self, forward: bool) {
        let panes = self.panes();
        let cur = panes.iter().position(|p| *p == self.focus).unwrap_or(0);
        let n = panes.len();
        let next = if forward {
            (cur + 1) % n
        } else {
            (cur + n - 1) % n
        };
        self.focus = panes[next];
    }

    pub(crate) fn cycle_tab(&mut self, forward: bool) {
        let total = self.tab_count();
        let next = if forward {
            (self.active_tab + 1) % total
        } else {
            (self.active_tab + total - 1) % total
        };
        self.activate_tab(next);
    }

    pub(crate) fn activate_tab(&mut self, idx: usize) {
        if idx >= self.tab_count() {
            return;
        }
        self.active_tab = idx;
        self.main_panel.set_scroll(0);
        self.list_hscroll = 0;
        // Global Environments selection/scroll state is independent of the
        // active collection tab, so it is intentionally NOT reset here.
        // The Main/Response panels now show a different tab's content; any
        // selection over the old one is stale.
        self.clear_selections();
        // Keep focus where it is (usually the Tabs bar) so the user can move
        // across several tabs; only correct it if the current pane doesn't exist
        // in the newly-active tab's layout.
        if !self.panes().contains(&self.focus) {
            self.focus = Pane::Tabs;
        }
    }

    /// Closes the active tab (Ctrl+W / `x`) — index 0, the built-in Request
    /// tab, is never closable. A tab bound to a git-downloaded Workspace
    /// folder (see [`Collection::workspace_downloaded_from_git`]) is not
    /// closed immediately: since its folder was downloaded specifically for
    /// this tab (rather than being a folder the user already owned), the user
    /// is asked whether to keep it on disk (so the tab can still be reopened
    /// with `u`/Ctrl+Shift+T later) or delete it now — see
    /// [`Overlay::CloseGitWorkspace`] and [`Self::finish_close_tab`].
    pub(crate) fn close_active_tab(&mut self) {
        let idx = self.active_tab;
        // A standalone report strip tab (unified index past the collections) is
        // closed via its own path — it has no git-workspace folder to reason
        // about and lives in a separate vector. An *embedded* report shares its
        // Workspace collection tab, so Ctrl+W there closes the whole tab below.
        if self.active_is_strip_report() {
            self.close_active_report_tab();
            return;
        }
        if idx == 0 {
            return; // the built-in Request tab is not closable
        }
        if let Some(col) = self.collections.get(idx)
            && col.workspace_downloaded_from_git
            && let Some(path) = col.workspace_root.clone()
        {
            self.overlay = Some(Overlay::CloseGitWorkspace { idx, path, sel: 0 });
            return;
        }
        self.finish_close_tab(idx, false);
    }

    /// Actually removes tab `idx` from `self.collections`, either keeping it
    /// available for undo (`delete_folder == false`, the normal path for
    /// every ordinary tab) or, for a git-downloaded Workspace tab the user
    /// chose to delete, wiping its `workspace_root` folder from disk and
    /// skipping `closed_tabs` entirely — there would be nothing left on disk
    /// for `u`/Ctrl+Shift+T to reopen, so it must not be offered.
    pub(crate) fn finish_close_tab(&mut self, idx: usize, delete_folder: bool) {
        let removed = self.collections.remove(idx);
        // A Workspace tab may have an embedded report living in `self.reports`
        // (shown or hidden in its right pane); it belongs to this tab, so drop
        // it too rather than leaving it orphaned in the reports vector.
        if let Some(root) = removed.workspace_root.clone() {
            self.discard_embedded_reports_for_root(&root);
        }
        if delete_folder {
            if let Some(root) = &removed.workspace_root {
                crate::git_remote::cleanup(root);
            }
        } else {
            // Remember it (with the index it was closed from) so Ctrl+Shift+T
            // can bring it back; capped so this can't grow unbounded in a
            // long session.
            self.closed_tabs
                .push(ClosedTab::Collection(idx, Box::new(removed)));
            if self.closed_tabs.len() > 20 {
                self.closed_tabs.remove(0);
            }
        }
        self.active_tab = idx - 1;
        self.focus = Pane::Tabs;
        // Closing a real tab is reversible via `u` (reopen_closed_tab); flag
        // the undo path in the status bar since it's easy to close by accident.
        // A deleted git-workspace folder can't be reopened, so no hint there.
        if !delete_folder {
            self.status = Some(Status::TabClosed);
        }
        self.save_state();
    }

    /// Reopen the most recently closed tab (Ctrl+Shift+T), restoring it as
    /// close as possible to the index it was closed from and making it active.
    pub(crate) fn reopen_closed_tab(&mut self) {
        let Some(closed) = self.closed_tabs.pop() else {
            return;
        };
        match closed {
            ClosedTab::Collection(idx, col) => {
                let idx = idx.min(self.collections.len());
                self.collections.insert(idx, *col);
                self.active_tab = idx;
            }
            ClosedTab::Report(ridx, rt) => {
                let ridx = ridx.min(self.reports.len());
                self.reports.insert(ridx, *rt);
                // A closed report is always standalone (embedded ones close with
                // their Workspace tab), so map its reports-vec index back to a
                // strip slot past the collections.
                let slot = self
                    .standalone_report_indices()
                    .iter()
                    .position(|&i| i == ridx)
                    .unwrap_or(0);
                self.active_tab = self.collections.len() + slot;
            }
        }
        self.focus = Pane::Tabs;
        self.save_state();
    }

    /// Move the active tab one position left/right among the reorderable tabs
    /// (index 0, the built-in Request tab, is fixed and never moved past).
    pub(crate) fn move_active_tab(&mut self, forward: bool) {
        // Report tabs reorder only among themselves (standalone reports always
        // follow the collection tabs in the unified strip), so a report never
        // swaps across the collection/report boundary. Embedded reports aren't
        // in the strip, so this only fires for a standalone report strip tab.
        if self.active_is_strip_report() {
            let base = self.collections.len();
            let slot = self.active_tab - base;
            let stand = self.standalone_report_indices();
            let target_slot = if forward {
                slot + 1
            } else {
                slot.wrapping_sub(1)
            };
            if forward && target_slot >= stand.len() {
                return;
            }
            if !forward && slot == 0 {
                return;
            }
            // Swap the two standalone reports at their reports-vec positions;
            // the strip slots map through `standalone_report_indices`.
            self.reports.swap(stand[slot], stand[target_slot]);
            self.active_tab = base + target_slot;
            self.save_state();
            return;
        }
        let idx = self.active_tab;
        if idx == 0 {
            return;
        }
        let target = if forward { idx + 1 } else { idx - 1 };
        if target == 0 || target >= self.collections.len() {
            return;
        }
        self.collections.swap(idx, target);
        self.active_tab = target;
        self.save_state();
    }

    /// Begin moving (`is_move == true`) or copying (`is_move == false`) the
    /// currently highlighted request of the active tab into another collection
    /// file in the same workspace. Parks a clone of the request in
    /// [`TuiApp::pending_workspace_transfer`] and opens the workspace picker to
    /// choose a destination. A no-op unless the active tab is a Workspace tab
    /// with a request row (`WsRow::Request`) highlighted — so plain `m`/`c`
    /// never act on non-workspace tabs or folder/collection rows.
    pub(crate) fn start_workspace_transfer(&mut self, is_move: bool) {
        let ci = self.active_tab;
        let col = &self.collections[ci];
        let Some(idx) = col.ws_transfer_target() else {
            return;
        };
        let Some(entry) = col.entries.get(idx).cloned() else {
            return;
        };
        self.pending_workspace_transfer = Some(PendingTransfer {
            entry,
            source_ci: ci,
            source_idx: idx,
            is_move,
        });
        self.open_workspace_transfer_picker(ci, is_move);
    }

    /// Delete the selected request from the active collection (works in any
    /// collection, including the Scratch Space). No-op when it is empty, or
    /// when the Requests list is currently browsing a folder/up row rather
    /// than highlighting an actual request (so `x` never deletes some
    /// unrelated, not-currently-visible entry). Remembers the removed entry
    /// (with the index it was removed from) so `u` can restore it — see
    /// [`Self::restore_deleted_request`].
    /// `x` in the Requests list: delete the highlighted request, asking first
    /// unless the user has turned the confirmation off.
    ///
    /// The row is checked *before* the popup goes up, so `x` on a folder or an
    /// "up" row stays the no-op it always was rather than raising a question
    /// about a request that isn't there. When the preference is off the delete
    /// happens immediately — it stays undoable with `u` either way, which is
    /// what makes turning it off reasonable.
    pub(crate) fn request_delete_selected_request(&mut self) {
        let col = &self.collections[self.active_tab];
        if !matches!(
            col.rows().get(col.list_cursor),
            Some(crate::tree::Row::Entry(_))
        ) {
            return;
        }
        if self.confirm_on_delete_request {
            self.overlay = Some(Overlay::Confirm {
                action: ConfirmAction::DeleteRequest,
                sel: 1,
            });
        } else {
            self.delete_selected_request();
        }
    }

    pub(crate) fn delete_selected_request(&mut self) {
        let ci = self.active_tab;
        let col = &self.collections[ci];
        if !matches!(
            col.rows().get(col.list_cursor),
            Some(crate::tree::Row::Entry(_))
        ) {
            return;
        }
        let col = &mut self.collections[ci];
        let idx = col.selected_entry.min(col.entries.len() - 1);
        let Some(removed) = col.remove_entry_recording_undo(idx) else {
            return;
        };
        let method = removed.method;
        col.selected_entry = idx.min(col.entries.len().saturating_sub(1));
        col.sync_folder_to_selected();
        self.list_hscroll = 0;
        self.collections[ci].invalidate_request_json();
        self.status = Some(Status::RequestDeleted(method));
        self.save_state();
    }

    /// Move the highlighted request one place up or down the Requests list
    /// (`Alt+Up` / `Alt+Down`).
    ///
    /// The order of a collection's entries is what `run_all_entries` follows,
    /// so this is how you put a login ahead of the request that uses the token
    /// it captures. Until this existed the only way was to delete the request
    /// and recreate it further down.
    ///
    /// "One place" means one place *as shown*, which is not the same as one
    /// index: folders are derived from titles (see [`crate::tree`]), so the
    /// next request in this folder can be several entries away in the
    /// underlying vector with other folders' requests in between. The
    /// displayed neighbour is found first and its real index handed to
    /// [`crate::collection::Collection::move_entry`], which shifts rather than
    /// swaps so nothing else is disturbed.
    ///
    /// A no-op on a folder or "up" row (nothing there to move) and at either
    /// end of the list.
    pub(crate) fn move_selected_request(&mut self, down: bool) {
        let ci = self.active_tab;
        let col = &self.collections[ci];
        // A filtered list hides the requests a move would step over, so "one
        // place down" would land the request an unpredictable distance away —
        // past however many non-matching requests happen to sit in the gap,
        // none of them on screen. Refuse and say why rather than perform a move
        // whose result can't be seen.
        if col.list_filter_active() {
            self.status = Some(Status::ReorderNeedsUnfilteredList);
            return;
        }
        let rows = col.rows();
        let (from, to) = if col.is_workspace() {
            let Some(pair) = ws_reorder_pair(col, down) else {
                return;
            };
            pair
        } else {
            let Some(from) = rows.get(col.list_cursor).and_then(row_entry) else {
                return;
            };
            // The adjacent *displayed* request, skipping folder rows — a folder
            // is not something a request can trade places with.
            let neighbour = if down {
                rows.iter().skip(col.list_cursor + 1).find_map(row_entry)
            } else {
                rows.iter().take(col.list_cursor).rev().find_map(row_entry)
            };
            let Some(to) = neighbour else {
                return;
            };
            (from, to)
        };
        let col = &mut self.collections[ci];
        if !col.move_entry(from, to) {
            return;
        }
        self.list_hscroll = 0;
        self.status = Some(Status::RequestMovedInList);
        self.save_state();
    }

    /// Duplicate the highlighted request, landing the copy directly beneath
    /// the original (`c`, List pane, on a non-Workspace tab).
    ///
    /// The copy is the quickest way to build a family of near-identical
    /// requests — the same call with a different header or body per scenario —
    /// which otherwise means retyping the whole thing in the wizard.
    ///
    /// It goes in at `idx + 1` rather than at the end of the collection so it
    /// arrives where the eye already is; appending would put it out of sight in
    /// any collection long enough for duplication to be worth the trouble. The
    /// title is uniqued (see [`crate::collection::unique_entry_title`]) because
    /// two entries sharing one makes the name ambiguous for reports that
    /// address either of them.
    ///
    /// Workspace tabs keep `c`'s existing meaning — copy to a chosen collection
    /// file, of which "this one" is a case — see
    /// [`Self::start_workspace_transfer`].
    pub(crate) fn duplicate_selected_request(&mut self) {
        let ci = self.active_tab;
        let col = &self.collections[ci];
        // Same guard as `delete_selected_request`: the cursor may be on a
        // folder or "up" row, which is nothing to duplicate.
        if !matches!(
            col.rows().get(col.list_cursor),
            Some(crate::tree::Row::Entry(_))
        ) {
            return;
        }
        let col = &mut self.collections[ci];
        let idx = col.selected_entry.min(col.entries.len().saturating_sub(1));
        let Some(mut clone) = col.entries.get(idx).cloned() else {
            return;
        };
        clone.title = crate::collection::unique_entry_title(&col.entries, &clone.title);
        clone.uid = 0;
        clone.user_added = true;
        clone.modified = true;
        // A copy has never been sent, so carrying the original's response over
        // would attribute a result to a request that didn't produce it.
        clone.last_response = None;
        let method = clone.method.clone();
        let title = clone.title.clone();
        col.entries.insert(idx + 1, clone);
        col.selected_entry = idx + 1;
        col.sync_folder_to_selected();
        col.sync_ws_cursor();
        self.list_hscroll = 0;
        self.collections[ci].invalidate_request_json();
        self.status = Some(Status::RequestDuplicated(method, title));
        self.save_state();
    }

    /// Reopen the most recently deleted request in the active collection
    /// (`u`, List pane), restoring it as close as possible to the index it
    /// was deleted from and selecting it. The exact parallel of
    /// [`Self::reopen_closed_tab`] for individual requests.
    pub(crate) fn restore_deleted_request(&mut self) {
        let ci = self.active_tab;
        let col = &mut self.collections[ci];
        let Some(idx) = col.restore_last_deleted() else {
            return;
        };
        col.selected_entry = idx;
        col.sync_folder_to_selected();
        self.list_hscroll = 0;
        self.collections[ci].invalidate_request_json();
        self.status = None;
        self.save_state();
    }

    /// Whether the Requests-list cursor is sitting on an *open* folder row.
    fn list_on_open_folder(&self, ci: usize) -> bool {
        let col = &self.collections[ci];
        matches!(
            col.rows().get(col.list_cursor),
            Some(crate::tree::Row::Folder { expanded: true, .. })
        )
    }

    /// Whether the cursor is somewhere there is a folder to close: inside one,
    /// or on an open one.
    fn list_can_go_up(&self) -> bool {
        let col = &self.collections[self.active_tab];
        if col.is_workspace() || col.list_filter_active() {
            return false;
        }
        !col.cursor_folder().is_empty()
    }

    /// Close the folder the cursor is in, and put the cursor on it.
    ///
    /// Left (and Backspace) on a row inside a folder closes the folder *around*
    /// it rather than the row's own -- which is what "go up" meant in the old
    /// breadcrumb list and what a file tree does everywhere else. On an open
    /// folder row it closes that folder instead, since that is the folder the
    /// cursor is pointing at.
    fn list_folder_up(&mut self, ci: usize) {
        let col = &mut self.collections[ci];
        let on_open_folder = matches!(
            col.rows().get(col.list_cursor),
            Some(crate::tree::Row::Folder { expanded: true, .. })
        );
        let folder = col.cursor_folder();
        let target = if on_open_folder {
            folder
        } else {
            let mut up = folder;
            up.pop();
            up
        };
        if target.is_empty() {
            return;
        }
        col.toggle_folder(&target);
        // The folder just closed is where the cursor belongs: its contents,
        // wherever the cursor was among them, are no longer on the screen.
        col.list_cursor = col
            .rows()
            .iter()
            .position(|r| matches!(r, crate::tree::Row::Folder { path, .. } if *path == target))
            .unwrap_or(0);
    }

    /// Open or close the folder under the cursor, leaving the cursor on it.
    fn list_folder_toggle(&mut self, ci: usize, path: Vec<String>) {
        self.collections[ci].toggle_folder(&path);
    }

    /// Handle Enter on a Workspace tab's file-tree list row.
    ///
    /// - Folder: toggle expand/collapse.
    /// - Collection file: collapse if already open; open otherwise (warns on
    ///   unsaved edits, like the old breadcrumb model did).
    /// - Report file: open node editor (focus moves into the report body).
    /// - Request row: open the edit wizard.
    fn on_enter_workspace_list(&mut self, ci: usize) {
        let cursor = self.collections[ci].list_cursor;
        let Some(row) = self.collections[ci].ws_rows().into_iter().nth(cursor) else {
            self.focus = Pane::Main;
            return;
        };
        // Selection already follows the highlight (see `workspace_select_highlighted`),
        // so the right pane matches the highlighted row before Enter is pressed.
        match row {
            crate::collection::WsRow::Folder { path, expanded, .. }
            | crate::collection::WsRow::RequestFolder { path, expanded, .. } => {
                // Toggle: Enter on an expanded folder collapses it; on a
                // collapsed folder expands it — consistent with typical file
                // tree UX.
                if expanded {
                    self.collections[ci].workspace_expanded.remove(&path);
                    // After collapsing the cursor may be past the new end.
                    let len = self.collections[ci].ws_rows().len();
                    if self.collections[ci].list_cursor >= len {
                        self.collections[ci].list_cursor = len.saturating_sub(1);
                    }
                } else {
                    self.collections[ci].workspace_expanded.insert(path);
                }
                self.workspace_select_highlighted(ci);
                self.save_state();
            }
            crate::collection::WsRow::Collection { path, open, .. } => {
                if let Some(root) = self.collections[ci].workspace_root.clone() {
                    self.hide_embedded_report_for_root(&root);
                }
                if open {
                    // Enter on an expanded collection collapses it (hides its
                    // request names), mirroring folders; the file may still be
                    // the loaded one — collapsing only hides the tree rows.
                    self.collections[ci].workspace_expanded.remove(&path);
                    let len = self.collections[ci].ws_rows().len();
                    if self.collections[ci].list_cursor >= len {
                        self.collections[ci].list_cursor = len.saturating_sub(1);
                    }
                    self.workspace_select_highlighted(ci);
                    self.save_state();
                } else {
                    self.activate_workspace_collection(ci, path);
                }
            }
            crate::collection::WsRow::Report { path, .. } => {
                // The report is already shown (selected by the highlight); Enter
                // opens its structured node editor — moving focus into the report
                // body so the node keys act on it.
                if let Some(root) = self.collections[ci].workspace_root.clone() {
                    self.show_embedded_report(path, root);
                    self.open_report_node_editor();
                    self.focus = Pane::Main;
                }
            }
            crate::collection::WsRow::Environment { path, .. } => {
                // Load the `.vars` file as a global environment — the same path
                // as File → Load → Environment. Focus stays on the tree; the new
                // environment appears in the Global Environments panel.
                self.open_workspace_environment(&path);
            }
            crate::collection::WsRow::Request {
                collection,
                idx,
                loaded,
                ..
            } => {
                if loaded {
                    // A request of the loaded collection: edit it, as before.
                    self.focus = Pane::Main;
                    self.open_edit_request_wizard(ci);
                } else {
                    // A request of another (expanded but not loaded) collection:
                    // load that collection and land on this request. A second
                    // Enter then edits it. If loading is deferred by an
                    // unsaved-edits prompt, we land on the first request instead.
                    self.open_workspace_collection(ci, collection.clone());
                    if self.collections[ci].path.as_deref() == Some(collection.as_path()) {
                        let n = self.collections[ci].entries.len();
                        self.collections[ci].selected_entry = idx.min(n.saturating_sub(1));
                        self.collections[ci].sync_folder_to_selected();
                        self.collections[ci].sync_ws_cursor();
                    }
                }
            }
        }
    }

    /// Open the new-report folder browser for a Workspace tab's tree
    /// (`Shift+R`). The browser starts in the highlighted folder (or the parent
    /// folder of a highlighted file, or the workspace root), so confirming the
    /// filename there creates the report inside the workspace — where it appears
    /// in the tree. `Ctrl+N` inside the browser instead makes a scratch report.
    fn open_new_report_browser_for_tree(&mut self, ci: usize) {
        let col = &self.collections[ci];
        let root = col.workspace_root.clone();
        let seed = col
            .ws_rows()
            .into_iter()
            .nth(col.list_cursor)
            .and_then(|row| match row {
                crate::collection::WsRow::Folder { path, .. } => Some(path),
                crate::collection::WsRow::Collection { path, .. }
                | crate::collection::WsRow::Report { path, .. }
                | crate::collection::WsRow::Environment { path, .. } => {
                    path.parent().map(|p| p.to_path_buf())
                }
                crate::collection::WsRow::Request { collection, .. } => {
                    collection.parent().map(|p| p.to_path_buf())
                }
                // A virtual folder has no directory of its own, so a new report
                // goes beside the collection file holding it.
                crate::collection::WsRow::RequestFolder { collection, .. } => {
                    collection.parent().map(|p| p.to_path_buf())
                }
            })
            .or(root);
        self.new_report_seed_dir = seed;
        self.open_browser(FileAction::NewReportChooseFolder);
    }

    /// The deepest open Workspace root that (lexically) contains `path`, if any.
    /// "Deepest" so a report dropped inside a workspace nested within another
    /// binds to the innermost one — the same rule
    /// [`Self::create_report_at_path`] uses to choose the embed target.
    fn deepest_ws_root_containing(&self, path: &Path) -> Option<PathBuf> {
        self.collections
            .iter()
            .filter_map(|c| c.workspace_root.as_ref())
            .filter(|root| path.starts_with(root))
            .max_by_key(|root| root.components().count())
            .cloned()
    }

    /// Whether the browser is the workspace-scoped new-report chooser sitting at
    /// its enclosing workspace root — the point past which it must not ascend,
    /// so the report can only ever land inside the workspace.
    fn browser_confined_at_root(&self, action: FileAction, ex: &FileExplorer) -> bool {
        action == FileAction::NewReportChooseFolder
            && self.deepest_ws_root_containing(ex.cwd()).as_deref() == Some(ex.cwd().as_path())
    }

    /// Load a workspace `.vars` file as a global environment (reusing the
    /// File → Load → Environment code path). Reports a read error via the status
    /// line if the file can't be read.
    fn open_workspace_environment(&mut self, path: &std::path::Path) {
        if let Some(p) = path.to_str() {
            let before = self.global_envs.len();
            self.do_file_action(FileAction::LoadEnv, p);
            if self.overlay.is_some() {
                return;
            }
            if let Some(env) = self
                .global_envs
                .iter()
                .skip(before)
                .find(|env| env.path.as_deref() == Some(path))
            {
                self.overlay = Some(Overlay::EnvPopup(EnvPopupState::new(env.id)));
            }
        }
    }

    /// Right-click on a row: if it names an environment — a Workspace tree's
    /// environment file, or a row of the Environments panel — select it and
    /// make it active. Returns whether the click was consumed, so any other
    /// right-click keeps its existing behaviour.
    /// A right-click on an *edited* workspace tree row offers to throw its
    /// in-memory changes away and go back to what is on disk — a request row
    /// reverts that request, a collection file row reverts the whole file.
    ///
    /// The GUI hangs this on a context menu; a terminal has nowhere to put one,
    /// so the gesture triggers the action directly. It is safe to do that here
    /// because both paths raise the same confirmation dialog `Ctrl+R` does, so
    /// a stray right-click can't lose an edit.
    ///
    /// Returns `false` for a clean row, leaving the click to whatever else
    /// wants it.
    fn right_click_revert_workspace_row(&mut self, point: Position) -> bool {
        let Some(MouseHitTarget::SelectListRow(row)) = self.mouse_hit_at(point) else {
            return false;
        };
        let ci = self.active_tab;
        let Some(col) = self.collections.get(ci) else {
            return false;
        };
        if !col.is_workspace() {
            return false;
        }
        match col.ws_rows().into_iter().nth(row) {
            // Only the loaded collection's requests can be reverted one at a
            // time: another file's edits are parked as a whole, with no on-disk
            // entry to put back in place of just one of them. Its file row
            // (below) reverts the lot.
            Some(crate::collection::WsRow::Request {
                collection,
                idx,
                loaded: true,
                ..
            }) if col.path.as_deref() == Some(collection.as_path())
                // `modified`, not "edited": a request that was *added* in this
                // session has no saved version to go back to, so reverting it
                // would have nothing to do. The file row still offers to drop
                // it along with the rest of the file's edits.
                && col.entries.get(idx).is_some_and(|e| e.modified) =>
            {
                self.select_row_in_pane(Pane::List, row);
                self.collections[ci].selected_entry = idx;
                self.begin_revert_request();
                true
            }
            Some(crate::collection::WsRow::Collection { path, .. })
                if col.workspace_file_edited(&path) =>
            {
                self.select_row_in_pane(Pane::List, row);
                self.overlay = Some(Overlay::Confirm {
                    action: ConfirmAction::RevertWorkspaceFile(ci, path),
                    sel: 1,
                });
                true
            }
            _ => false,
        }
    }

    fn right_click_activate_env(&mut self, point: Position) -> bool {
        match self.mouse_hit_at(point) {
            Some(MouseHitTarget::SelectListRow(row)) => {
                let ci = self.active_tab;
                let Some(col) = self.collections.get(ci) else {
                    return false;
                };
                if !col.is_workspace()
                    || !matches!(
                        col.ws_rows().into_iter().nth(row),
                        Some(crate::collection::WsRow::Environment { .. })
                    )
                {
                    return false;
                }
                self.select_row_in_pane(Pane::List, row);
                self.activate_selected_workspace_env();
                true
            }
            // In the panel the row may be a workspace file that isn't open yet;
            // `a`'s handler already loads one before activating, so reuse it
            // rather than repeating that logic here.
            Some(MouseHitTarget::SelectGlobalEnvRow(row)) => {
                self.select_row_in_pane(Pane::GlobalEnv, row);
                if self.selected_env_id().is_none() {
                    self.load_selected_env_row();
                }
                let Some(idx) = self.selected_env_index() else {
                    return true;
                };
                // "Make this active", not "toggle": right-clicking the active
                // environment shouldn't turn substitution off.
                if self.collections[self.active_tab].env_id
                    != self.global_envs.get(idx).map(|e| e.id)
                {
                    self.toggle_activate_env(idx);
                }
                true
            }
            _ => false,
        }
    }

    /// Make the Workspace tree's selected environment file the active
    /// environment, loading it if it isn't open yet.
    ///
    /// Unlike [`Self::open_workspace_environment`] this doesn't open the
    /// variables popup: the point of the gesture is to switch environment and
    /// carry on with the request you were looking at, so nothing takes over the
    /// screen. Nothing happens on any other kind of row, which keeps `a` from
    /// doing something surprising elsewhere in the tree.
    fn activate_selected_workspace_env(&mut self) {
        let ci = self.active_tab;
        let col = &self.collections[ci];
        let Some(crate::collection::WsRow::Environment { path, .. }) = col
            .is_workspace()
            .then(|| col.ws_rows().into_iter().nth(col.list_cursor))
            .flatten()
        else {
            return;
        };
        // Reuse an already-open copy rather than loading the file twice, which
        // would leave two rows for one file in the Environments panel.
        let existing = self
            .global_envs
            .iter()
            .position(|e| e.path.as_deref() == Some(path.as_path()));
        let idx = match existing {
            Some(i) => i,
            None => {
                if let Some(p) = path.to_str() {
                    self.do_file_action(FileAction::LoadEnv, p);
                }
                // A prompt (name collision, say) means the load hasn't happened
                // yet; activating would act on the wrong environment.
                if self.overlay.is_some() {
                    return;
                }
                match self
                    .global_envs
                    .iter()
                    .position(|e| e.path.as_deref() == Some(path.as_path()))
                {
                    Some(i) => i,
                    None => return,
                }
            }
        };
        // `toggle_activate_env` would *deactivate* one that's already active,
        // which isn't what "make this the active environment" asks for.
        if self.collections[self.active_tab].env_id != Some(self.global_envs[idx].id) {
            self.toggle_activate_env(idx);
        }
        self.select_env_row_by_id(self.global_envs[idx].id);
    }

    /// Toggle the Workspace tree's extension filter (`Ctrl+F`): on shows only
    /// the workspace's own file types (`.hurl/.json/.vars/.trail`); off shows
    /// every file. Persisted via `workspace_filter_hurl_json` (shared with the
    /// picker), so it survives across sessions and both surfaces agree.
    fn toggle_workspace_tree_filter(&mut self, ci: usize) {
        let on = {
            let col = &mut self.collections[ci];
            col.workspace_filter_hurl_json = !col.workspace_filter_hurl_json;
            col.workspace_filter_hurl_json
        };
        // The visible row set changes with the filter; clamp the cursor to the
        // new length and reconcile the right pane with the newly-highlighted row.
        let len = self.collections[ci].ws_rows().len();
        if self.collections[ci].list_cursor >= len {
            self.collections[ci].list_cursor = len.saturating_sub(1);
        }
        self.workspace_select_highlighted(ci);
        self.save_state();
        self.status = Some(Status::WorkspaceTreeFilter(on));
    }

    /// Reconcile a Workspace tab's right pane with whichever tree row is
    /// currently highlighted — highlighting *is* selecting, exactly as for
    /// requests. A request row of the *loaded* collection points `selected_entry`
    /// at it (the request shows in the pane); a request of another expanded
    /// collection is only previewed by name (loading is deferred to Enter/Right,
    /// so the pane is left alone); a report row shows that report embedded in the
    /// pane (loaded once, then retained); every other row (collection/folder)
    /// returns the pane to the request/response view. Focus stays on the tree
    /// throughout. Called on every cursor move within the tree and after
    /// expand/collapse.
    fn workspace_select_highlighted(&mut self, ci: usize) {
        let cursor = self.collections[ci].list_cursor;
        let row = self.collections[ci].ws_rows().into_iter().nth(cursor);
        let root = self.collections[ci].workspace_root.clone();
        match row {
            Some(crate::collection::WsRow::Request {
                idx, loaded: true, ..
            }) => {
                self.collections[ci].selected_entry = idx;
                if let Some(root) = root {
                    self.hide_embedded_report_for_root(&root);
                }
            }
            Some(crate::collection::WsRow::Report { path, .. }) => {
                if let Some(root) = root {
                    self.show_embedded_report(path, root);
                }
            }
            _ => {
                if let Some(root) = root {
                    self.hide_embedded_report_for_root(&root);
                }
            }
        }
    }

    /// Handle Left on a Workspace tab's file-tree list row.
    ///
    /// - Expanded folder or expanded collection → collapse it (cursor stays on
    ///   the row).
    /// - Collapsed folder/collection, report, or request → move the cursor to
    ///   the nearest preceding row whose depth is one less than the current
    ///   row's depth (the "parent" in the tree hierarchy).  Root-level items
    ///   (depth 0) have no parent, so nothing happens.
    fn on_left_workspace_list(&mut self, ci: usize) {
        let cursor = self.collections[ci].list_cursor;
        let rows = self.collections[ci].ws_rows();
        let Some(row) = rows.get(cursor) else {
            return;
        };

        // Helper to get the display-depth of any WsRow.
        fn row_depth(r: &crate::collection::WsRow) -> usize {
            r.depth()
        }

        // An expanded folder or collection collapses in place; the path is the
        // key removed from `workspace_expanded` in all three cases.
        let expanded_path = match row {
            crate::collection::WsRow::Folder {
                path,
                expanded: true,
                ..
            }
            | crate::collection::WsRow::RequestFolder {
                path,
                expanded: true,
                ..
            }
            | crate::collection::WsRow::Collection {
                path, open: true, ..
            } => Some(path.clone()),
            _ => None,
        };

        if let Some(path) = expanded_path {
            // Collapse the expanded node; cursor stays on it.
            self.collections[ci].workspace_expanded.remove(&path);
            // The fold may have consumed visible rows below: clamp cursor.
            let len = self.collections[ci].ws_rows().len();
            if self.collections[ci].list_cursor >= len {
                self.collections[ci].list_cursor = len.saturating_sub(1);
            }
            self.workspace_select_highlighted(ci);
            self.save_state();
        } else {
            // Navigate to the parent: the nearest preceding row whose depth is
            // current_depth - 1.  Root-level items (depth 0) have no parent; do
            // nothing in that case.
            let depth = row_depth(row);
            if depth == 0 {
                return;
            }
            let parent_depth = depth - 1;
            if let Some(parent_idx) = rows[..cursor]
                .iter()
                .rposition(|r| row_depth(r) == parent_depth)
            {
                self.collections[ci].list_cursor = parent_idx;
                self.workspace_select_highlighted(ci);
            }
        }
    }

    /// "Open" a *collapsed* collection file row in a Workspace tab (Enter or
    /// Right on it): re-expand it if it's the already-loaded file, otherwise
    /// load it (which warns first if the current file has unsaved edits, since
    /// loading replaces its entries wholesale).
    fn activate_workspace_collection(&mut self, ci: usize, path: PathBuf) {
        if self.collections[ci].path.as_deref() == Some(path.as_path()) {
            // Already the loaded file: just re-expand it so its requests show.
            self.collections[ci].workspace_expanded.insert(path);
            self.collections[ci].sync_ws_cursor();
            self.save_state();
        } else {
            self.open_workspace_collection(ci, path);
        }
    }

    /// Load collection `path` into Workspace tab `ci`, first warning (via
    /// [`Overlay::WorkspaceSwitchUnsaved`]) if the currently-loaded file has
    /// unsaved in-memory edits that switching would discard.
    fn open_workspace_collection(&mut self, ci: usize, path: PathBuf) {
        if self.changed_request_count(ci) == 0 || self.collections[ci].path.is_none() {
            self.load_workspace_file(ci, path);
            return;
        }
        // Unsaved in-memory edits would be replaced by loading another file.
        // With "always save" on, auto-pick Save (switch only if the write
        // succeeded); otherwise ask.
        if self.always_save_when_prompted {
            if self.save_workspace_current_file(ci) {
                self.load_workspace_file(ci, path);
            }
            return;
        }
        self.overlay = Some(Overlay::WorkspaceSwitchUnsaved {
            ci,
            target: path,
            sel: 0,
        });
    }

    pub(crate) fn nav(&mut self, delta: i32) {
        let step = |cur: usize, len: usize, d: i32| -> usize {
            if len == 0 {
                return 0;
            }
            let ni = cur as i32 + d;
            ni.clamp(0, len as i32 - 1) as usize
        };
        let ci = self.active_tab;
        match self.focus {
            Pane::Tabs => {}
            Pane::List => {
                let cur = self.collections[ci].list_cursor;
                let len = if self.collections[ci].is_workspace() {
                    self.collections[ci].ws_rows().len()
                } else {
                    self.collections[ci].rows().len()
                };
                self.select_row_in_pane(Pane::List, step(cur, len, delta));
            }
            Pane::GlobalEnv => {
                let len = self.env_rows().len();
                self.select_row_in_pane(Pane::GlobalEnv, step(self.global_env_idx, len, delta));
            }
            Pane::Main => {
                let max = self.main_max_scroll as i32;
                let next = (self.main_panel.scroll() as i32 + delta).clamp(0, max) as u16;
                self.main_panel.set_scroll(next);
            }
            Pane::Response => {
                let max = self.resp_max_scroll as i32;
                let next = (self.resp_panel.scroll() as i32 + delta).clamp(0, max) as u16;
                self.resp_panel.set_scroll(next);
            }
        }
    }

    pub(crate) fn select_row_in_pane(&mut self, pane: Pane, absolute_index: usize) {
        match pane {
            Pane::List => {
                let ci = self.active_tab;
                if self.collections.get(ci).is_none() {
                    return;
                }
                if self.collections[ci].is_workspace() {
                    let len = self.collections[ci].ws_rows().len();
                    if len == 0 {
                        return;
                    }
                    self.collections[ci].list_cursor = absolute_index.min(len - 1);
                    self.workspace_select_highlighted(ci);
                } else {
                    let rows = self.collections[ci].rows();
                    if rows.is_empty() {
                        return;
                    }
                    let next = absolute_index.min(rows.len() - 1);
                    self.collections[ci].list_cursor = next;
                    if let Some(crate::tree::Row::Entry(idx)) = rows.get(next) {
                        self.collections[ci].selected_entry = *idx;
                    }
                }
                self.focus = Pane::List;
                self.main_panel.set_scroll(0);
                self.list_hscroll = 0;
                self.clear_selections();
            }
            Pane::GlobalEnv => {
                let len = self.env_rows().len();
                if len == 0 {
                    return;
                }
                self.global_env_idx = absolute_index.min(len - 1);
                self.focus = Pane::GlobalEnv;
                self.global_env_hscroll = 0;
            }
            _ => {
                self.focus = pane;
            }
        }
    }

    pub(crate) fn on_enter(&mut self) {
        let ci = self.active_tab;
        match self.focus {
            Pane::Response => {}
            // Enter on the tab bar renames the active tab (Left/Right already
            // switch the active tab while browsing, so whichever tab is
            // showing here is the one "selected"); the built-in Request tab
            // can't be renamed, so Enter there just moves focus into the list.
            Pane::Tabs => {
                if self.active_tab != 0 {
                    self.open_prompt_rename();
                } else {
                    self.focus = Pane::List;
                }
            }
            Pane::List => {
                // Enter's meaning depends on what's highlighted. Workspace
                // tabs use the filesystem file-tree (`ws_rows`); ordinary
                // tabs the title-folder tree (`rows`).
                if self.collections[ci].is_workspace() {
                    self.on_enter_workspace_list(ci);
                    return;
                }
                // A folder row descends into it, the "up" row ascends to the
                // parent folder, and a request row jumps straight into
                // editing it (same as pressing Enter again once focused on
                // the panel).
                match self.collections[ci]
                    .rows()
                    .get(self.collections[ci].list_cursor)
                {
                    Some(crate::tree::Row::Folder { path, .. }) => {
                        let path = path.clone();
                        self.list_folder_toggle(ci, path);
                    }
                    Some(crate::tree::Row::Entry(_)) => {
                        // Entering a request focuses the panel showing it and
                        // opens the edit wizard (same as pressing Enter again
                        // once focused on the Main panel). Closing the wizard
                        // returns focus here, to the list.
                        self.wizard_return_focus = Pane::List;
                        self.focus = Pane::Main;
                        self.open_edit_request_wizard(ci);
                    }
                    // An empty list (no folders, no requests): nothing to
                    // edit, but focus still moves onto the request panel.
                    None => self.focus = Pane::Main,
                }
            }
            Pane::GlobalEnv => {
                // Enter on a Global Environments list row opens a popup
                // showing that environment's variables (mirrors the old
                // inline panel's Enter-to-edit-secret behaviour, but scoped
                // to the popup rather than the collection-embedded panel).
                // A workspace file that isn't open yet is loaded first — the
                // panel lists the whole workspace, so Enter is how you open
                // one of them without going back to the tree.
                if self.selected_env_id().is_none() {
                    self.load_selected_env_row();
                }
                if let Some(id) = self.selected_env_id() {
                    self.overlay = Some(Overlay::EnvPopup(EnvPopupState::new(id)));
                }
            }
            Pane::Main => {
                if !self.collections[ci].entries.is_empty() {
                    // Launched from the Main panel — return focus here on close.
                    self.wizard_return_focus = Pane::Main;
                    self.open_edit_request_wizard(ci);
                }
            }
        }
    }

    /// Open the "Edit Request" wizard overlay (the same form used for "New
    /// Request"), prefilled from the active tab's selected entry. This is the
    /// default action of Enter on a request; `open_raw_mode_editor` (Shift+H)
    /// is the secondary, Hurl-text-based editing path.
    fn open_edit_request_wizard(&mut self, ci: usize) {
        let s = Strings::for_language(&self.language);
        let names: Vec<String> = self
            .collections
            .iter()
            .enumerate()
            .map(|(i, c)| {
                if i == 0 {
                    s.tab_request.to_string()
                } else {
                    c.name.clone()
                }
            })
            .collect();
        let col = &self.collections[ci];
        let Some(entry) = col.entries.get(col.selected_entry) else {
            return;
        };
        // The wizard edits fields, and text that was never parsed has none.
        // Raw Mode is the surface that can actually repair it.
        if entry.is_unreadable() {
            self.status = Some(Status::CannotEditUnreadable);
            return;
        }
        let ei = col.selected_entry;
        let file_root = col
            .path
            .as_ref()
            .and_then(|p| p.parent().map(std::path::PathBuf::from));
        let form = NewReq::from_entry(ci, ei, entry, self.vars.base_url.clone(), names, file_root);
        self.overlay = Some(Overlay::NewRequest(Box::new(form)));
    }

    /// Open "Raw Mode": an editor showing the selected entry's actual Hurl-text
    /// representation, reparsed back into the entry on save (`PromptKind::Raw`).
    pub(crate) fn open_raw_mode_editor(&mut self, ci: usize) {
        let s = Strings::for_language(&self.language);
        let col = &self.collections[ci];
        let Some(entry) = col.entries.get(col.selected_entry) else {
            return;
        };
        let text = entry.to_hurl();
        self.overlay = Some(Overlay::Prompt {
            kind: PromptKind::Raw {
                ci,
                before: text.clone(),
            },
            editor: Editor::new(&text, true),
            title: s.entry_raw_hurl.to_string(),
            mask: false,
            reset_to: None,
            secret_intact: false,
            secret_checkbox: None,
        });
    }

    /// Open "Raw JSON Mode": an editor showing the selected entry's JSON
    /// preview (the same text [`build_request_json`] produces — and what the
    /// Main panel itself shows when `default_request_view` is JSON),
    /// reparsed back into the entry on save (`PromptKind::RawJson`). The
    /// JSON-text counterpart to Raw Mode (Shift+H).
    pub(crate) fn open_raw_json_editor(&mut self, ci: usize) {
        let s = Strings::for_language(&self.language);
        let col = &self.collections[ci];
        let Some(entry) = col.entries.get(col.selected_entry) else {
            return;
        };
        let text = build_request_json(entry);
        self.overlay = Some(Overlay::Prompt {
            kind: PromptKind::RawJson(ci),
            editor: Editor::new(&text, true),
            title: s.entry_raw_json.to_string(),
            mask: false,
            reset_to: None,
            secret_intact: false,
            secret_checkbox: None,
        });
    }

    /// Append the request built in the New Request form to the active tab, or
    /// (when `form.editing` is set) apply the edits back onto the existing
    /// entry in place — preserving fields the wizard doesn't expose
    /// (`query_params`/`form_params`/`basic_auth`). The response's `HTTP
    /// <code>` status expectation *is* exposed, as a `status == <code>` assert
    /// row that folds back into `expected_status` here.
    pub(crate) fn submit_new_request(&mut self, form: NewReq) {
        /// The wizard's editable rows as model rows. The Description cell is
        /// carried through like any other: it round-trips to the `.hurl` file
        /// as a `# @desc` line above the row (see [`crate::hurl::KvRow`]), so a
        /// note written here survives a save and reload.
        fn header_rows_to_rows(rows: &[HeaderRow]) -> Vec<KvRow> {
            rows.iter()
                .map(|r| KvRow {
                    key: r.key.text().trim().to_string(),
                    value: r.value.text().trim().to_string(),
                    enabled: r.enabled,
                    desc: r.desc.text().trim().to_string(),
                })
                .filter(|r| !r.key.is_empty())
                .collect()
        }

        let url = form.url.text().trim().to_string();
        if url.is_empty() {
            return; // nothing to create/save
        }
        // An untitled request keeps an empty title so it lives at the root of
        // the folder tree (see `tree::entry_path`). Defaulting the title to
        // the URL used to be convenient, but a URL like `http://h/x` contains
        // slashes, so `entry_path` split it into phantom folders (`http:/…`),
        // filing the new request away in a nested section apart from its
        // siblings. The list already shows the URL for every row, so an empty
        // title loses nothing visually.
        let name = form.name.text().trim().to_string();
        let headers: Vec<KvRow> = header_rows_to_rows(&form.headers);
        let cookies: Vec<KvRow> = header_rows_to_rows(&form.cookies);
        let queries: Vec<KvRow> = header_rows_to_rows(&form.queries);
        let options: Vec<KvRow> = header_rows_to_rows(&form.options);
        let form_fields: Vec<FormField> = form
            .form_fields
            .iter()
            .filter(|r| !r.key.text().trim().is_empty())
            .map(|r| {
                // For File-kind rows the Content-Type cell is the optional
                // Hurl content-type override; for Text rows it's ignored.
                let kind = r.kind;
                let content_type = if kind == FormFieldKind::File {
                    let ct = r.ctype.text().trim().to_string();
                    (!ct.is_empty()).then_some(ct)
                } else {
                    None
                };
                // The Base64 Prefix cell is only meaningful for Base64File
                // rows; store it verbatim (it may legitimately be empty).
                let base64_prefix =
                    (kind == FormFieldKind::Base64File).then(|| r.base64_prefix.text().to_string());
                FormField {
                    key: r.key.text().trim().to_string(),
                    value: r.value.text().trim().to_string(),
                    kind,
                    content_type,
                    base64_prefix,
                    enabled: r.enabled,
                    desc: r.desc.text().trim().to_string(),
                }
            })
            .collect();
        // Collect the assert rows, folding the first `status == <code>` row
        // back into the response's `HTTP <code>` status expectation
        // (`expected_status`). The wizard surfaces that expectation as an
        // editable assert row (see the `NewReq` builder), so on save it must
        // be pulled back out; the remaining rows are ordinary `[Asserts]`.
        let mut expected_status: Option<u16> = None;
        let mut asserts: Vec<String> = Vec::new();
        for expr in form
            .asserts
            .iter()
            .map(|r| r.expr.text().trim().to_string())
            .filter(|e| !e.is_empty())
        {
            match crate::hurl::status_eq_code(&expr) {
                // A request that kept its status check in `[Asserts]` keeps it
                // there: folding it onto the `HTTP` line would rewrite a
                // request the user only looked at.
                Some(code) if expected_status.is_none() && !form.status_in_asserts => {
                    expected_status = Some(code)
                }
                _ => asserts.push(expr),
            }
        }
        let captures: Vec<(String, String)> = form
            .captures
            .iter()
            .filter_map(|r| {
                let n = r.name.text().trim().to_string();
                let e = r.expr.text().trim().to_string();
                (!n.is_empty() && !e.is_empty()).then_some((n, e))
            })
            .collect();
        let reports: Vec<(String, String)> = form
            .reports
            .iter()
            .filter_map(|r| {
                let n = r.name.text().trim().to_string();
                let e = r.expr.text().trim().to_string();
                (!n.is_empty() && !e.is_empty()).then_some((n, e))
            })
            .collect();
        let generators: Vec<(String, String)> = form
            .generators
            .iter()
            .filter_map(|r| {
                let n = r.name.text().trim().to_string();
                let e = r.expr.text().trim().to_string();
                (!n.is_empty() && !e.is_empty()).then_some((n, e))
            })
            .collect();

        if let Some((ci, ei)) = form.editing {
            let Some(col) = self.collections.get_mut(ci) else {
                return;
            };
            let Some(entry) = col.entries.get_mut(ei) else {
                return;
            };
            let method = form.method().to_string();
            let body_text = form.body.text();
            let body = if body_text.trim().is_empty() {
                None
            } else {
                Some(body_text)
            };
            let changed = entry.title != name
                || entry.method != method
                || entry.url != url
                || entry.headers != headers
                || entry.cookies != cookies
                || entry.queries != queries
                || entry.options != options
                || entry.form_fields != form_fields
                || entry.body_src != body
                || entry.expected_status != expected_status
                || entry.asserts != asserts
                || entry.captures != captures
                || entry.reports != reports
                || entry.generators != generators;
            if changed {
                entry.title = name;
                entry.method = method;
                entry.url = url;
                entry.headers = headers;
                entry.cookies = cookies;
                entry.queries = queries;
                entry.options = options;
                entry.form_fields = form_fields;
                entry.body_src = body;
                entry.expected_status = expected_status;
                entry.asserts = asserts;
                entry.captures = captures;
                entry.reports = reports;
                entry.generators = generators;
                // Re-derived against the file, not latched: an edit that ends
                // where it started -- a URL changed and changed back, a header
                // added and removed -- leaves the request identical to the one
                // on disk, and a pencil on it says there is something to save
                // when there is not. `mark_edited` compares the two.
                entry.mark_edited();
            }
            col.invalidate_request_json();
            col.sync_folder_to_selected();
            self.active_tab = ci;
            self.focus = self.wizard_return_focus;
            self.status = None;
            self.save_state();
            return;
        }

        let mut entry =
            HurlEntry::from_fields(&name, form.method(), &url, headers, &form.body.text());
        entry.cookies = cookies;
        entry.queries = queries;
        entry.options = options;
        entry.form_fields = form_fields;
        entry.expected_status = expected_status;
        entry.asserts = asserts;
        entry.captures = captures;
        entry.reports = reports;
        entry.generators = generators;
        let target = form.target_idx.min(self.collections.len() - 1);
        // Requests added to a real collection (not the Scratch Space, tab 0) are
        // marked so they're distinguishable from those loaded from the file.
        entry.user_added = target != 0;

        // A Workspace tab's entries belong to whichever file it currently has
        // loaded, so there's no single obvious destination — park the request
        // and let the user pick (or create) a collection in the workspace
        // tree instead of silently pushing it onto (or losing it against) the
        // loaded file.
        if self.collections[target].workspace_root.is_some() {
            self.pending_workspace_request = Some(entry);
            self.open_workspace_dest_picker(target);
            return;
        }

        self.active_tab = target;
        let col = &mut self.collections[target];
        col.entries.push(entry);
        col.selected_entry = col.entries.len() - 1;
        col.invalidate_request_json();
        col.sync_folder_to_selected();
        self.focus = self.wizard_return_focus;
        self.status = None;
        self.save_state();
    }

    /// Build a `TuiApp`, restoring saved state from the previous session.
    pub(crate) fn restored() -> Self {
        let mut app = Self::default();
        if let Some(state) = persistence::load_state() {
            app.apply_persisted(state);
        }
        app
    }

    /// Overwrite the current tabs / language / base URL from persisted state.
    /// `collections[0]` always remains the built-in Request tab.
    /// Restore from persisted state.
    ///
    /// Everything both front-ends share is restored by
    /// [`Session::apply_persisted`]; what is left here is the terminal UI's own
    /// view of reports, which it holds as richer
    /// [`ReportTab`](crate::tui::reports::ReportTab)s than the plain
    /// `PersistedReport`s the session carries.
    pub(crate) fn apply_persisted(&mut self, mut state: PersistedState) {
        // Taken before the session sees it: the session keeps `PersistedReport`s,
        // but the terminal UI needs to build `ReportTab`s from the same rows, and
        // cloning a whole report's source text twice for that is wasteful.
        let persisted_reports = std::mem::take(&mut state.reports);
        // The session clamps the active tab against *its* tab count, which knows
        // nothing about the report tabs built below; re-clamp once they exist.
        let wanted_tab = state.active_tab;

        self.session.apply_persisted(state);
        self.open_next_pending_workspace_reload();

        self.reports = persisted_reports
            .into_iter()
            .map(|pr| {
                // Re-link a workspace report to its root if the folder still
                // exists (a vanished folder silently degrades to a standalone
                // report tab).
                let root = pr
                    .workspace_root
                    .clone()
                    .map(PathBuf::from)
                    .filter(|p| p.exists());
                let embedded_active = pr.embedded_active;
                let report = pr.into_report();
                match root {
                    Some(root) => {
                        let mut rt = crate::tui::reports::ReportTab::new_in_workspace(report, root);
                        rt.embedded_active = embedded_active;
                        rt
                    }
                    None => crate::tui::reports::ReportTab::new(report),
                }
            })
            .collect();
        // A restored workspace report is embedded in — and (when shown) drawn
        // by — the Workspace collection tab rooted at the same folder. Normally
        // that tab was persisted alongside it, but an older/edge state file
        // might carry the report without its collection tab; create an empty one
        // so the embedded report stays reachable (rather than being an invisible
        // reports-vec entry that's in neither the strip nor a tab). While here,
        // point each shown report's Workspace tree at the report's own row so
        // the tree resumes highlighting it (its `list_cursor` isn't persisted
        // separately — it's derived from the loaded file, which is `None` here).
        let embedded: Vec<(PathBuf, Option<PathBuf>, bool)> = self
            .reports
            .iter()
            .filter_map(|rt| {
                rt.workspace_root
                    .clone()
                    .map(|root| (root, rt.report.path.clone(), rt.embedded_active))
            })
            .collect();
        for (root, path, active) in embedded {
            let ci = self.workspace_collection_tab(root);
            if active && let Some(path) = path {
                self.focus_workspace_tree_on_report(ci, &path);
            }
        }
        self.active_tab = wanted_tab.min(self.tab_count().saturating_sub(1));
        // A workspace collection resumes focused on its tree (`Pane::List`, the
        // default), and so does a workspace report shown in the right pane — the
        // single tree keeps driving navigation. Nothing extra to set here (the
        // default focus is already `Pane::List`); a standalone report routes via
        // `active_is_strip_report` regardless of `focus`.
        for i in 0..self.reports.len() {
            self.revalidate_report(i);
        }
    }

    /// Snapshot the current state for saving (environments are saved in source
    /// form only, so resolved secrets are never written to disk).
    /// Snapshot for saving.
    ///
    /// Everything the two front-ends share is produced by
    /// [`Session::to_persisted`] — there is one writer of that schema, so a
    /// setting added to `Session` is persisted by both without a second edit
    /// here. Only `reports` is overridden, because the terminal UI holds richer
    /// [`ReportTab`](crate::tui::reports::ReportTab)s than the plain
    /// `PersistedReport`s the session carries, and decides which of them are
    /// worth writing out.
    pub(crate) fn to_persisted(&self) -> PersistedState {
        PersistedState {
            // Report tabs are persisted as source-text snapshots (see
            // `PersistedReport`) so an unsaved scratch report survives a restart.
            // Standalone reports and the *shown* embedded report of each
            // Workspace tab are persisted; a merely-retained (hidden) embedded
            // report is dropped **only when clean** — it's a within-session cache
            // that reloads from disk when its row is highlighted again, so
            // persisting every clean report the user glanced at would only bloat
            // the state file. A hidden *dirty* report is kept, however, so its
            // unsaved edits survive the restart (it restores hidden/retained, its
            // `embedded_active` state carried through as-is).
            reports: self
                .reports
                .iter()
                .filter(|rt| rt.workspace_root.is_none() || rt.embedded_active || rt.report.dirty)
                .map(|rt| {
                    let mut pr = PersistedReport::from_report(&rt.report);
                    // Carry the workspace link + shown state (TUI-only state on
                    // the `ReportTab`) so a workspace report re-embeds in the
                    // right pane of its Workspace tab on restart.
                    if let Some(root) = &rt.workspace_root {
                        pr.workspace_root = Some(root.to_string_lossy().into_owned());
                        pr.embedded_active = rt.embedded_active;
                    }
                    pr
                })
                .collect(),
            ..self.session.to_persisted()
        }
    }

    /// Persist the current state.
    ///
    /// Note for anyone reaching for [`Session::save`] instead: it exists, and
    /// `Deref` makes `self.save()` compile, but it would write the session's own
    /// `PersistedReport`s rather than the terminal UI's `ReportTab`s — silently
    /// dropping unsaved report edits. Always go through this one. The
    /// `save_state` name is kept distinct from `save` so the two can't be
    /// confused at a call site.
    pub(crate) fn save_state(&self) {
        persistence::save_state(&self.to_persisted());
    }

    pub(crate) fn open_startup_files(
        &mut self,
        startup: &crate::session::StartupFiles,
    ) -> Result<(), String> {
        self.session.open_startup_files(startup)?;
        (0..self.reports.len()).for_each(|i| self.revalidate_report(i));
        self.save_state();
        Ok(())
    }

    /// Apply and persist the Default Request View submenu's highlighted
    /// index (0 = JSON, 1 = Hurl) — shared by every way of landing on a
    /// row (Up/Down/initial open), so hovering previews the setting live
    /// instead of only taking effect once the user presses Enter.
    fn apply_request_view(&mut self, sel: usize) {
        self.default_request_view = if sel == 0 {
            request::RequestView::Json
        } else {
            request::RequestView::Hurl
        };
        self.save_state();
    }

    /// Close all collections: drop every tab back to an empty Request tab and
    /// reset the base URL. Language and settings are kept and re-saved (so
    /// settings survive this action).
    pub(crate) fn clear_all(&mut self) {
        self.collections = vec![Collection::new("Request".to_string(), Vec::new())];
        self.active_tab = 0;
        self.vars.base_url = AppVars::default().base_url;
        self.focus = Pane::List;
        self.save_state();
    }

    /// Execute a confirmed action and dismiss the confirmation overlay.
    pub(crate) fn run_confirm(&mut self, action: ConfirmAction) {
        self.overlay = None;
        match action {
            ConfirmAction::Exit => self.quit = true,
            ConfirmAction::Clear => {
                self.clear_all();
                self.status = Some(Status::Cleared);
            }
            // Confirmed a "Save As" over an existing file.
            ConfirmAction::Overwrite(save) => {
                if let Some(path) = self.pending_save_path.take() {
                    match save {
                        // Exports write through their own path, not a file
                        // action (see `browser_commit_save`).
                        FileAction::SaveReportCsvChooseFolder => {
                            self.write_active_report_csv(&path)
                        }
                        FileAction::SaveReportBaselineChooseFolder => {
                            self.write_active_report_baseline(&path)
                        }
                        _ => self.do_file_action(save, &path.to_string_lossy()),
                    }
                }
            }
            ConfirmAction::DeleteEnv(idx) => self.delete_global_env(idx),
            ConfirmAction::RefreshEnvVar(env_id, index) => {
                self.refresh_env_var(env_id, index);
                self.overlay = Some(Overlay::EnvPopup(EnvPopupState::new(env_id)));
            }
            ConfirmAction::ReloadEnvironment(collision) => {
                self.replace_environment_in_place(
                    collision.existing_id,
                    collision.new_env,
                    collision.pending,
                );
                self.status = Some(Status::Loaded);
            }
            ConfirmAction::DeleteRequest => self.delete_selected_request(),
            ConfirmAction::RevertRequest(ci, ei) => match self.revert_request_to_saved(ci, ei) {
                Some(method) => self.status = Some(Status::RequestReverted(method)),
                None => self.status = Some(Status::NothingToRevert),
            },
            ConfirmAction::RevertWorkspaceFile(ci, path) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                match self.collections[ci].revert_workspace_file(&path) {
                    Ok(()) => {
                        self.status = Some(Status::FileReverted(name));
                        self.save_state();
                    }
                    Err(e) => {
                        self.status = Some(Status::Error(crate::shared_utils::friendly_error(&e)))
                    }
                }
            }
            ConfirmAction::RevertEnv(env_id) => match self.revert_env_to_saved(env_id) {
                Some(name) => self.status = Some(Status::EnvReverted(name)),
                None => self.status = Some(Status::NothingToRevert),
            },
            // Confirmed discarding unexported report results: start the rerun.
            ConfirmAction::RerunReport => self.start_active_report_run(),
            ConfirmAction::ResumeReport => self.resume_active_report(),
        }
    }

    /// `Ctrl+R` in the Requests list: revert the selected request to its saved
    /// on-disk version, discarding its in-memory edits (#19). Asks to confirm
    /// first (there's no undo); a no-op with a status when there's nothing to
    /// revert (a scratch collection, or an unedited/never-saved request).
    /// `Ctrl+B` (Requests list): resolve the `# [Body]` notes a request is
    /// carrying that no longer describe its body. A no-op when there are none
    /// — the overlay would have nothing to say.
    pub(crate) fn begin_resolve_body_notes(&mut self) {
        let ci = self.active_tab;
        let Some(c) = self.collections.get(ci) else {
            return;
        };
        let ei = c.selected_entry;
        if c.entries
            .get(ei)
            .and_then(|e| e.stale_body_notes())
            .is_none()
        {
            return;
        }
        // Defaults to "leave them alone": both other choices throw something
        // away, and the notes are here precisely because nothing was thrown
        // away without asking.
        self.overlay = Some(Overlay::StaleBodyNotes { ci, ei, sel: 2 });
    }

    fn stale_body_notes_key_handler(&mut self, key: KeyEvent, ci: usize, ei: usize, sel: usize) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.overlay = None,
            KeyCode::Up | KeyCode::Char('k') | KeyCode::Left | KeyCode::BackTab => {
                self.overlay = Some(Overlay::StaleBodyNotes {
                    ci,
                    ei,
                    sel: (sel + 2) % 3,
                });
            }
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Right | KeyCode::Tab => {
                self.overlay = Some(Overlay::StaleBodyNotes {
                    ci,
                    ei,
                    sel: (sel + 1) % 3,
                });
            }
            KeyCode::Enter => {
                self.overlay = None;
                let Some(entry) = self
                    .collections
                    .get_mut(ci)
                    .and_then(|c| c.entries.get_mut(ei))
                else {
                    return;
                };
                let done = match sel {
                    0 => entry.adopt_body_notes().then_some(Status::NotesAdopted),
                    1 => entry.discard_body_notes().then_some(Status::NotesDiscarded),
                    _ => None,
                };
                if done.is_some() {
                    // Re-derived, for the same reason as the wizard: adopting
                    // notes that already match the file changes nothing, and a
                    // pencil claiming otherwise sends the user to save.
                    entry.mark_edited();
                    self.status = done;
                    self.save_state();
                }
            }
            _ => self.overlay = Some(Overlay::StaleBodyNotes { ci, ei, sel }),
        }
    }

    /// Lay the selected request's JSON body out again.
    ///
    /// The body is rewritten in place — there is nothing to confirm, because
    /// nothing is lost: comments, templates, numbers and key order all survive
    /// the reformat (see [`crate::hurl::json_format`]), and an undo is one
    /// `Ctrl+R` revert away for a saved request. Every outcome says something,
    /// including "it was already like that": a key that appears dead is worse
    /// than one that reports doing nothing.
    pub(crate) fn prettify_selected_body(&mut self) {
        let ci = self.active_tab;
        let Some(entry) = self
            .collections
            .get_mut(ci)
            .and_then(|c| c.entries.get_mut(c.selected_entry))
        else {
            return;
        };
        let Some(src) = entry.body_src.as_deref() else {
            self.status = Some(Status::BodyNotJson);
            return;
        };
        match crate::hurl::json_format::prettify_json(src) {
            Prettified::Changed(text) => {
                entry.body_src = Some(text);
                entry.mark_edited();
                if let Some(col) = self.collections.get_mut(ci) {
                    col.invalidate_request_json();
                }
                // The Request JSON preview is cached per selected entry and is
                // not rebuilt while the selection stays put, so without this
                // the Main pane keeps drawing the pre-format body — visibly so
                // for the bodies this feature exists for, where the preview
                // embeds the raw source because it won't parse.
                self.status = Some(Status::BodyPrettified);
                self.save_state();
            }
            Prettified::Unchanged => self.status = Some(Status::BodyAlreadyTidy),
            Prettified::NotJson => self.status = Some(Status::BodyNotJson),
        }
    }

    pub(crate) fn begin_revert_request(&mut self) {
        let ci = self.active_tab;
        let revertable = self.collections.get(ci).is_some_and(|c| {
            c.path.is_some() && c.entries.get(c.selected_entry).is_some_and(|e| e.modified)
        });
        if !revertable {
            self.status = Some(Status::NothingToRevert);
            return;
        }
        let ei = self.collections[ci].selected_entry;
        // The collection has a file and this request is edited, but that is not
        // enough: a request just added to it, or a duplicate that still shares
        // its original's identity, has no saved version of its *own* to go back
        // to (`Collection::revert_request` returns `None` for exactly these).
        // Say so up front rather than confirming a revert we know can't happen
        // and then reporting "nothing to revert" after the user commits.
        if !self.collections[ci].has_saved_version(ei) {
            self.status = Some(Status::RequestHasNoSavedVersion);
            return;
        }
        self.overlay = Some(Overlay::Confirm {
            action: ConfirmAction::RevertRequest(ci, ei),
            sel: 1,
        });
    }

    /// `Ctrl+R` in the entries popup: revert the whole environment to its last
    /// saved values (#19). Asks to confirm first; a no-op with a status when
    /// there's nothing to revert (a never-saved env, or no unsaved changes).
    pub(crate) fn begin_revert_env(&mut self, env_id: u64) {
        let revertable = self
            .global_envs
            .iter()
            .find(|e| e.id == env_id)
            .is_some_and(|e| e.source_baseline().is_some() && e.has_local_changes());
        if !revertable {
            self.status = Some(Status::NothingToRevert);
            return;
        }
        self.overlay = Some(Overlay::Confirm {
            action: ConfirmAction::RevertEnv(env_id),
            sel: 1,
        });
    }

    /// The original file a collection / environment was loaded from (or last
    /// saved to), used by "Save …" to write back in place.
    fn original_save_path(&self, action: FileAction) -> Option<String> {
        let p = match action {
            FileAction::SaveCollection => self.collections.get(self.active_tab)?.path.as_ref(),
            FileAction::SaveEnv => {
                let env_id = self.current_env_id()?;
                self.global_envs
                    .iter()
                    .find(|e| e.id == env_id)?
                    .path
                    .as_ref()
            }
            FileAction::SaveReport => {
                let idx = self.active_report_index()?;
                self.reports.get(idx)?.report.path.as_ref()
            }
            _ => None,
        }?;
        Some(p.to_string_lossy().into_owned())
    }

    /// "Save Collection" / "Save Environment": write to the original file when
    /// one exists, otherwise fall back to "Save As".
    ///
    /// No confirmation, even with unsaved changes: "Save" *means* write my
    /// changes back to the file they came from, so asking again was asking the
    /// user to confirm the thing they had just asked for. "Save As" still
    /// confirms before overwriting a *different* file, which is a genuine
    /// surprise — that one is about the file you didn't choose to change.
    /// Save what is in front of the user, straight back to the file it came
    /// from — the target of `Ctrl+S` in both front-ends.
    ///
    /// An open report wins when there is one: it is the thing being edited, and
    /// it is drawn over the request view. Otherwise it is the active collection
    /// tab. [`Self::begin_save`] falls back to "Save As" when the target has
    /// never been written anywhere, so the shortcut still does something useful
    /// on exactly the documents most likely to need saving; an item that *does*
    /// know its file is written without a dialog, because a save shortcut that
    /// always asks where is no shortcut. Deliberately the same decision the
    /// GUI's `menu::active_save_kind` makes, so `Ctrl+S` cannot come to mean
    /// two different things in the two front-ends.
    pub(crate) fn save_active(&mut self) {
        if self.active_report_index().is_some() {
            self.begin_save(FileAction::SaveReport);
        } else if self.collections.get(self.active_tab).is_some() {
            self.begin_save(FileAction::SaveCollection);
        }
    }

    pub(crate) fn begin_save(&mut self, action: FileAction) {
        if action == FileAction::SaveEnv && self.current_env_id().is_none() {
            self.status = Some(Status::NotEnvironment);
            return;
        }
        if action == FileAction::SaveReport && self.active_report_index().is_none() {
            self.status = Some(Status::NotReport);
            return;
        }
        match self.original_save_path(action) {
            Some(path) => self.do_file_action(action, &path),
            None => self.begin_save_as(action),
        }
    }

    /// "Save … As". Collections open a folder chooser (then a filename prompt);
    /// environments prompt for a path directly (with the extension ghost). On
    /// commit, an existing target triggers an overwrite confirmation.
    pub(crate) fn begin_save_as(&mut self, action: FileAction) {
        if action == FileAction::SaveEnv && self.current_env_id().is_none() {
            self.status = Some(Status::NotEnvironment);
            return;
        }
        if action == FileAction::SaveReport && self.active_report_index().is_none() {
            self.status = Some(Status::NotReport);
            return;
        }
        let s = Strings::for_language(&self.language);
        let ci = self.active_tab;
        match action {
            FileAction::SaveEnv => {
                let default = self.original_save_path(action).unwrap_or_else(|| {
                    let name = self
                        .current_env_id()
                        .and_then(|id| self.global_envs.iter().find(|e| e.id == id))
                        .map(|e| e.name.clone())
                        .unwrap_or_else(|| "environment".to_string());
                    let filename = format!("{name}.vars");
                    // A never-saved env has no path of its own, but the env
                    // picker's last folder is a good guess — seed the prompt
                    // there so "Save Env As" remembers where envs live.
                    match self.last_env_dir.as_ref() {
                        Some(dir) if dir.is_dir() => {
                            dir.join(&filename).to_string_lossy().into_owned()
                        }
                        _ => filename,
                    }
                });
                self.open_path_prompt(action, s.save_environment, &default);
            }
            // Reports pick a destination folder like collections, but write a
            // `.trail` file (the real write routes through `SaveReport`).
            FileAction::SaveReport => self.open_browser(FileAction::SaveReportChooseFolder),
            // Collections (including the Scratch Space) pick a destination
            // folder in the file browser first — the filename is entered in a
            // follow-up prompt seeded with that folder (see the browser's
            // `SaveCollectionChooseFolder` Space handler).
            _ => {
                let _ = ci;
                self.open_browser(FileAction::SaveCollectionChooseFolder);
            }
        }
    }

    /// A sensible default file name for "Save Collection As": the collection's
    /// current file name when it has one, otherwise a name derived from its
    /// display name (the Scratch Space and other never-saved collections land
    /// here). Shown in the folder browser's inline filename editor.
    pub(crate) fn default_save_collection_filename(&self) -> String {
        let ci = self.active_tab;
        self.collections[ci]
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                let name = self.collections[ci].name.trim();
                let base = if name.is_empty() { "collection" } else { name };
                format!("{base}.hurl")
            })
    }

    /// A sensible default file name for "Save Report As": the report's current
    /// file name when it has one, otherwise `<name>.report` from its display
    /// name (a scratch report lands here). Shown in the folder browser's inline
    /// filename editor.
    pub(crate) fn default_save_report_filename(&self) -> String {
        let Some(idx) = self.active_report_index() else {
            return "report.trail".to_string();
        };
        let report = &self.reports[idx].report;
        report
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                let name = report.name.trim();
                let base = if name.is_empty() { "report" } else { name };
                format!("{base}.trail")
            })
    }

    /// Save `action` to `path`, first asking to confirm an overwrite when the
    /// target already exists (collections/environments only).
    /// Finalize a "save to folder" browser: the user Tab'd to the inline
    /// filename editor, typed `name`, and pressed Enter while the browser sat
    /// in `dir`. Collections write `dir/<name>.hurl` (extension added when
    /// missing) through the usual overwrite-confirming path; workspaces copy
    /// their files into `dir/<name>`.
    /// Cycle the report-export folder picker's filename through the supported
    /// output formats ([`OUTPUT_EXTENSIONS`]) by rewriting its extension. The
    /// format *is* the extension (the single source of truth), so this leaves
    /// `write_active_report_csv` — which picks the writer from the extension —
    /// unchanged; typing an extension by hand still works too. `forward` steps
    /// to the next format, else the previous; both wrap around.
    pub(crate) fn cycle_browser_export_format(&mut self, forward: bool) {
        use crate::report::writer::OUTPUT_EXTENSIONS;
        let name = self.browser_name.text();
        let path = std::path::Path::new(&name);
        let cur = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        // Unknown/absent extension is treated as CSV (the writer's fallback),
        // so cycling starts from CSV.
        let idx = cur
            .as_deref()
            .and_then(|e| OUTPUT_EXTENSIONS.iter().position(|&x| x == e))
            .unwrap_or(0);
        let n = OUTPUT_EXTENSIONS.len();
        let next = if forward {
            (idx + 1) % n
        } else {
            (idx + n - 1) % n
        };
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "report".to_string());
        self.browser_name = Editor::new(&format!("{stem}.{}", OUTPUT_EXTENSIONS[next]), false);
    }

    /// Save into the folder the picker is showing, under the name already in
    /// its inline field — what Space (and Enter on a file row) does in a
    /// "save to folder" picker.
    ///
    /// A blank name leaves the picker open: there is nothing to save under it,
    /// and closing on a name the user never typed would write a file called
    /// nothing anywhere they happened to be standing.
    fn browser_commit_current_folder(&mut self, action: FileAction, ex: &FileExplorer) {
        let name = self.browser_name.text().trim().to_string();
        if name.is_empty() {
            self.browser_name_focused = true;
            self.overlay = Some(Overlay::Browser(action, Box::new(ex.clone())));
            return;
        }
        let dir = ex.cwd().clone();
        self.last_browse_dir = Some(dir.clone());
        self.browser_commit_save(action, dir, name);
    }

    pub(crate) fn browser_commit_save(
        &mut self,
        action: FileAction,
        dir: std::path::PathBuf,
        name: String,
    ) {
        // Leaving the picker also clears the inline-editor focus so a later
        // browser opens on the folder list.
        self.browser_name_focused = false;
        match action {
            FileAction::SaveWorkspaceChooseFolder => {
                if let Some(pending) = self.pending_workspace_save.as_mut() {
                    pending.dest_dir = Some(dir);
                }
                self.finish_workspace_save(name);
            }
            FileAction::PostmanDestChooseFolder => self.finish_postman_dest(dir, name),
            FileAction::SaveCollectionChooseFolder => {
                let mut file = std::path::PathBuf::from(&name);
                if file.extension().is_none() {
                    file.set_extension("hurl");
                }
                let path = dir.join(file).to_string_lossy().into_owned();
                self.save_as_path(FileAction::SaveCollection, &path);
            }
            FileAction::SaveReportCsvChooseFolder => {
                let mut file = std::path::PathBuf::from(&name);
                if file.extension().is_none() {
                    file.set_extension("csv");
                }
                let path = dir.join(file);
                if !self.confirm_overwrite_first(action, &path) {
                    self.write_active_report_csv(&path);
                }
            }
            FileAction::SaveReportBaselineChooseFolder => {
                let mut file = std::path::PathBuf::from(&name);
                if file.extension().is_none() {
                    file.set_extension("baseline");
                }
                let path = dir.join(file);
                if !self.confirm_overwrite_first(action, &path) {
                    self.write_active_report_baseline(&path);
                }
            }
            FileAction::SaveReportChooseFolder => {
                let mut file = std::path::PathBuf::from(&name);
                if file.extension().is_none() {
                    file.set_extension("trail");
                }
                let path = dir.join(file).to_string_lossy().into_owned();
                self.save_as_path(FileAction::SaveReport, &path);
            }
            FileAction::NewReportChooseFolder => {
                let mut file = std::path::PathBuf::from(&name);
                if file.extension().is_none() {
                    file.set_extension("trail");
                }
                let path = dir.join(file);
                self.create_report_at_path(&path);
            }
            _ => {}
        }
    }

    /// Ask before writing `action`'s output over an existing `path`: returns
    /// `true` (having put up the confirmation) when it exists, so the caller
    /// writes nothing yet. Confirming routes back through
    /// [`ConfirmAction::Overwrite`].
    fn confirm_overwrite_first(&mut self, action: FileAction, path: &std::path::Path) -> bool {
        if !path.exists() {
            return false;
        }
        self.pending_save_path = Some(path.to_path_buf());
        self.overlay = Some(Overlay::Confirm {
            action: ConfirmAction::Overwrite(action),
            sel: 1,
        });
        true
    }

    pub(crate) fn save_as_path(&mut self, action: FileAction, path: &str) {
        let exists = !path.is_empty() && std::path::Path::new(path).exists();
        if exists
            && matches!(
                action,
                FileAction::SaveCollection | FileAction::SaveEnv | FileAction::SaveReport
            )
        {
            self.pending_save_path = Some(std::path::PathBuf::from(path));
            self.overlay = Some(Overlay::Confirm {
                action: ConfirmAction::Overwrite(action),
                sel: 1,
            });
        } else {
            self.do_file_action(action, path);
        }
    }

    /// Ctrl+C: copy the selection if there is one, otherwise ask about quitting.
    ///
    /// Every other application treats Ctrl+C as "copy", so it gets pressed by
    /// reflex part-way through dragging out a selection — and it used to tear
    /// the TUI down on the spot, without even the confirmation that `q` goes
    /// through. It now does the expected thing when something is selected, and
    /// when nothing is it *always* raises the exit confirmation, even with
    /// `confirm_on_exit` off, so a stray Ctrl+C can never end the session
    /// outright. (Ctrl+C isn't a SIGINT here: raw mode delivers it as an
    /// ordinary key event, so swallowing it is entirely ours to decide.)
    pub(crate) fn ctrl_c(&mut self) {
        // While an overlay owns the screen, swallow Ctrl+C completely: opening
        // the exit popup would replace that overlay and throw away whatever
        // half-finished form or wizard is in it. Esc is the way out of an
        // overlay, and every overlay that holds text has its own copy key.
        if self.overlay.is_some() {
            return;
        }
        if self.copy_report_selection_only() || self.copy_selection_only() {
            return;
        }
        self.confirm_quit();
    }

    /// Raise the exit confirmation unconditionally.
    ///
    /// Split out of [`Self::request_quit`] for the key bindings that can be hit
    /// by accident (Ctrl+C), which must ask even when the user has turned
    /// confirm-on-exit off.
    pub(crate) fn confirm_quit(&mut self) {
        self.overlay = Some(Overlay::Confirm {
            action: ConfirmAction::Exit,
            sel: 1,
        });
    }

    /// Quit, first asking for confirmation when the setting is enabled — or when
    /// there are unsaved secret or request edits that would be lost (even if the
    /// setting is off), so the user is never silently robbed of changes.
    pub(crate) fn request_quit(&mut self) {
        if self.confirm_on_exit
            || self.has_unsaved_secret_changes()
            || self.unsaved_request_edits() > 0
        {
            self.confirm_quit();
        } else {
            self.quit = true;
        }
    }

    pub(crate) fn open_prompt_baseurl(&mut self) {
        let s = Strings::for_language(&self.language);
        self.overlay = Some(Overlay::Prompt {
            kind: PromptKind::BaseUrl,
            editor: Editor::new(&self.vars.base_url, false),
            title: s.base_url.to_string(),
            mask: false,
            reset_to: None,
            secret_intact: false,
            secret_checkbox: None,
        });
    }

    /// Open the two-field (`Key | Value`) form to add a variable by hand to
    /// the Global Environment `env_id` (from the entries popup's `n` key).
    pub(crate) fn open_prompt_add_env(&mut self, env_id: u64) {
        self.overlay = Some(Overlay::EnvVarForm(Box::new(EnvVarForm::new(env_id))));
    }

    /// Key handling for [`Overlay::EnvPopup`] — viewing/editing one Global
    /// Environment's variables (mirrors the shortcuts the old inline
    /// Environment panel had: n=add var, r=refresh provider, Enter=edit
    /// secret/value, F2=rename the environment).
    fn on_key_env_popup(&mut self, mut popup: EnvPopupState, key: KeyEvent) {
        // Selection stays on the environment's rows: the capture group below
        // them is a read-only statement of fact, with nothing to edit, reload
        // or revert, so there is nothing to land on.
        let len = self
            .global_envs
            .iter()
            .find(|e| Some(e.id) == popup.env_id)
            .map(|e| e.vars.len())
            .unwrap_or(0);
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {}
            KeyCode::Up | KeyCode::Char('k') => {
                popup.idx = popup.idx.saturating_sub(1);
                popup.hscroll = 0;
                self.overlay = Some(Overlay::EnvPopup(popup));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if len > 0 {
                    popup.idx = (popup.idx + 1).min(len - 1);
                }
                popup.hscroll = 0;
                self.overlay = Some(Overlay::EnvPopup(popup));
            }
            KeyCode::Left | KeyCode::Char('h') => {
                let row_len = self
                    .global_envs
                    .iter()
                    .find(|e| Some(e.id) == popup.env_id)
                    .and_then(|e| e.vars.get(popup.idx))
                    .map(|v| v.key.chars().count() + 3 + v.display_value().chars().count())
                    .unwrap_or(0);
                popup.hscroll = clamp_hscroll(popup.hscroll, -4, row_len, popup.scroll_w.get());
                self.overlay = Some(Overlay::EnvPopup(popup));
            }
            KeyCode::Right | KeyCode::Char('l') => {
                let row_len = self
                    .global_envs
                    .iter()
                    .find(|e| Some(e.id) == popup.env_id)
                    .and_then(|e| e.vars.get(popup.idx))
                    .map(|v| v.key.chars().count() + 3 + v.display_value().chars().count())
                    .unwrap_or(0);
                popup.hscroll = clamp_hscroll(popup.hscroll, 4, row_len, popup.scroll_w.get());
                self.overlay = Some(Overlay::EnvPopup(popup));
            }
            // Masking is a property of this popup, not of the app: reopening
            // it starts masked again.
            KeyCode::Char('m') => {
                popup.reveal = !popup.reveal;
                self.overlay = Some(Overlay::EnvPopup(popup));
            }
            KeyCode::Char('n') => match popup.env_id {
                Some(env_id) => self.open_prompt_add_env(env_id),
                None => self.overlay = Some(Overlay::EnvPopup(popup)),
            },
            // Ctrl+R reverts the whole environment to its last saved values
            // (#19). Matched before the plain `r` reload arm below, which would
            // otherwise swallow the Ctrl variant.
            KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                if let Some(env_id) = popup.env_id {
                    self.begin_revert_env(env_id);
                }
                // Keep the popup open when the revert was a no-op (no confirm
                // overlay was raised).
                if self.overlay.is_none() {
                    self.overlay = Some(Overlay::EnvPopup(popup));
                }
            }
            KeyCode::Char('r') => {
                self.overlay = Some(Overlay::EnvPopup(popup));
                self.reload_selected_env_var();
            }
            KeyCode::F(2) => match popup
                .env_id
                .filter(|id| self.global_envs.iter().any(|e| e.id == *id))
            {
                Some(env_id) => self.open_prompt_rename_env(env_id),
                None => self.overlay = Some(Overlay::EnvPopup(popup)),
            },
            KeyCode::Enter => {
                if let Some(env_id) = popup.env_id
                    && let Some(var) = self
                        .global_envs
                        .iter()
                        .find(|e| e.id == env_id)
                        .and_then(|e| e.vars.get(popup.idx))
                {
                    // Pre-fill the real value so it can be replaced, but mask its
                    // display for secrets so the value is never shown. Offer a
                    // reset back to the originally-loaded value.
                    let (val, title) = (var.value.clone(), var.key.clone());
                    let mask = var.is_secret();
                    let reset_to = Some(var.original_value.clone());
                    // A checkbox to declassify the value only makes sense for a
                    // variable sourced from a secret provider (1Password / SSM);
                    // it defaults to checked (still secret) — the safe choice.
                    let secret_checkbox = var.is_secret_source().then_some(true);
                    self.overlay = Some(Overlay::Prompt {
                        kind: PromptKind::EnvValue(env_id, popup.idx),
                        editor: Editor::new(&val, false),
                        title,
                        mask,
                        reset_to,
                        secret_intact: mask,
                        secret_checkbox,
                    });
                } else {
                    self.overlay = Some(Overlay::EnvPopup(popup));
                }
            }
            _ => self.overlay = Some(Overlay::EnvPopup(popup)),
        }
    }

    /// Key handling for [`Overlay::EnvCollision`] — resolving a name
    /// collision when loading an environment (Replace / Keep both / Abort /
    /// Rename then add).
    fn on_key_env_collision(&mut self, mut collision: EnvCollision, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {}
            KeyCode::Up | KeyCode::Char('k') => {
                collision.sel = collision.sel.saturating_sub(1);
                self.overlay = Some(Overlay::EnvCollision(Box::new(collision)));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                collision.sel = (collision.sel + 1).min(3);
                self.overlay = Some(Overlay::EnvCollision(Box::new(collision)));
            }
            KeyCode::Enter => self.resolve_env_collision(collision),
            _ => self.overlay = Some(Overlay::EnvCollision(Box::new(collision))),
        }
    }

    /// Key handling for [`Overlay::WorkspacePicker`] — browsing a Workspace
    /// folder's recursive file tree to choose which collection file to load.
    /// Up/Down/j/k move across FILE rows only (directories are unselectable
    /// visual grouping); `Tab` toggles the `.hurl`/`.json` filter and
    /// re-scans; `Enter` loads the highlighted file into the target tab;
    /// Esc/q cancels, leaving the tab exactly as it was (possibly still with
    /// no collection chosen, if this was its first pick).
    fn on_key_workspace_picker(&mut self, mut picker: WorkspacePickerState, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                // Cancelling without picking a file is non-destructive (the
                // tab stays around in its empty state so `w` can reopen this
                // later) — but stop auto-re-prompting every frame; only an
                // explicit `w` press (or switching away and back) should
                // bring the picker back now.
                if let Some(col) = self.collections.get_mut(picker.collection_idx)
                    && col.path.is_none()
                {
                    col.workspace_auto_prompt_dismissed = true;
                }
                // Abandon any parked new request or transfer so an aborted
                // "add/move/copy to workspace" flow doesn't leak state.
                self.pending_workspace_request = None;
                self.pending_workspace_transfer = None;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                picker.nav(-1);
                self.overlay = Some(Overlay::WorkspacePicker(picker));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                picker.nav(1);
                self.overlay = Some(Overlay::WorkspacePicker(picker));
            }
            KeyCode::Tab => {
                picker.filter_hurl_json = !picker.filter_hurl_json;
                picker.rescan();
                if let Some(col) = self.collections.get_mut(picker.collection_idx) {
                    col.workspace_filter_hurl_json = picker.filter_hurl_json;
                }
                self.overlay = Some(Overlay::WorkspacePicker(picker));
            }
            KeyCode::Char('n') | KeyCode::Char('N') => {
                // Create a brand-new collection in this workspace (the parked
                // request, if any, seeds it) instead of loading an existing
                // file — see `open_new_workspace_collection_prompt`.
                self.open_new_workspace_collection_prompt(picker.collection_idx);
            }
            // Create a brand-new report in this workspace. Only in Browse mode
            // (a report can't be a move/copy/add-request target), mirroring the
            // `n` new-collection action. Opens the new-report folder browser
            // (seeded to the highlighted folder / workspace root) rather than a
            // bare name prompt, so the user can choose where it lands — or press
            // Ctrl+N there to keep it as an unattached scratch tab instead.
            KeyCode::Char('R') if picker.mode == WsPickerMode::Browse => {
                let seed = picker
                    .entries
                    .get(picker.selected)
                    .map(|e| {
                        if e.is_dir {
                            e.path.clone()
                        } else {
                            e.path
                                .parent()
                                .map(|p| p.to_path_buf())
                                .unwrap_or_else(|| picker.root.clone())
                        }
                    })
                    .unwrap_or_else(|| picker.root.clone());
                self.new_report_seed_dir = Some(seed);
                self.open_browser(FileAction::NewReportChooseFolder);
            }
            KeyCode::Enter => match picker.entries.get(picker.selected) {
                Some(entry) if !entry.is_dir => {
                    let path = entry.path.clone();
                    let ci = picker.collection_idx;
                    let is_report = crate::workspace::is_report_file(&path);
                    match picker.mode {
                        // A report file can't take part in a request move/copy or
                        // seed a new request — only collections can. Ignore it
                        // (keep the picker open) in those modes.
                        WsPickerMode::MoveRequest | WsPickerMode::CopyRequest if is_report => {
                            self.overlay = Some(Overlay::WorkspacePicker(picker));
                        }
                        WsPickerMode::AddRequest if is_report => {
                            self.overlay = Some(Overlay::WorkspacePicker(picker));
                        }
                        // A report file opens embedded in this Workspace tab's
                        // right pane rather than loading as a collection, with
                        // the pinned tree highlighting it (selection follows the
                        // highlight, so keep them in sync when opening via the
                        // modal picker rather than the tree itself).
                        WsPickerMode::Browse if is_report => {
                            let root = self.collections[ci].workspace_root.clone();
                            if let Some(root) = root {
                                self.show_embedded_report(path.clone(), root);
                                self.focus_workspace_tree_on_report(ci, &path);
                                self.save_state();
                            }
                        }
                        WsPickerMode::MoveRequest | WsPickerMode::CopyRequest => {
                            // Transfer picks write straight to disk and don't
                            // switch the loaded file — the user stays put.
                            self.commit_workspace_transfer(path);
                        }
                        WsPickerMode::AddRequest => {
                            self.load_workspace_file(ci, path.clone());
                            // Only append if the load actually took effect; on
                            // a read error `load_workspace_file` leaves the tab
                            // untouched, so keep the request parked.
                            let loaded_ok =
                                self.collections.get(ci).and_then(|c| c.path.as_deref())
                                    == Some(path.as_path());
                            if loaded_ok {
                                self.append_pending_request_to_loaded(ci);
                            }
                        }
                        WsPickerMode::Browse => {
                            self.load_workspace_file(ci, path);
                        }
                    }
                }
                _ => self.overlay = Some(Overlay::WorkspacePicker(picker)),
            },
            _ => self.overlay = Some(Overlay::WorkspacePicker(picker)),
        }
    }

    pub(crate) fn open_prompt_rename(&mut self) {
        let ci = self.active_tab;
        if ci == 0 {
            return;
        }
        let s = Strings::for_language(&self.language);
        let name = self.collections[ci].name.clone();
        self.overlay = Some(Overlay::Prompt {
            kind: PromptKind::RenameTab(ci),
            editor: Editor::new(&name, false),
            title: s.prompt_rename_title.to_string(),
            mask: false,
            reset_to: None,
            secret_intact: false,
            secret_checkbox: None,
        });
    }

    /// Open the rename prompt for the Global Environment with `env_id`, if it
    /// still exists. Used both from the environments panel (F2) and the open
    /// environment-entries popup (F2).
    pub(crate) fn open_prompt_rename_env(&mut self, env_id: u64) {
        let Some(env) = self.global_envs.iter().find(|e| e.id == env_id) else {
            return;
        };
        let name = env.name.clone();
        let s = Strings::for_language(&self.language);
        self.overlay = Some(Overlay::Prompt {
            kind: PromptKind::RenameEnv(env_id),
            editor: Editor::new(&name, false),
            title: s.env_rename_title.to_string(),
            mask: false,
            reset_to: None,
            secret_intact: false,
            secret_checkbox: None,
        });
    }

    pub(crate) fn activate_file_load_item(&mut self, sel: usize) {
        let s = Strings::for_language(&self.language);
        match sel {
            // Request is local-only, so it skips the source step entirely.
            0 => self.open_path_prompt(FileAction::LoadRequest, s.load_request, ""),
            1 => self.overlay = Some(Overlay::FileLoadSource(FileKind::Collection, 0)),
            2 => self.overlay = Some(Overlay::FileLoadSource(FileKind::Environment, 0)),
            3 => self.overlay = Some(Overlay::FileLoadSource(FileKind::Workspace, 0)),
            // Reports can be loaded locally or from git, so — like a collection
            // — they go through the local/git source step.
            _ => self.overlay = Some(Overlay::FileLoadSource(FileKind::Report, 0)),
        }
    }

    /// The Import submenu: `0` opens a file the user exported from Postman,
    /// `1` connects to their Postman account.
    pub(crate) fn activate_file_import_item(&mut self, sel: usize) {
        if sel == 0 {
            self.open_browser(FileAction::ImportPostmanFile);
        } else {
            self.open_postman_wizard();
        }
    }

    /// Second step of Load: `sel` is `0` for a local file, `1` for git.
    pub(crate) fn activate_file_load_source(&mut self, kind: FileKind, sel: usize) {
        // Workspace has a third source (see `file_load_source_items`); it is
        // handled first so the local/git pairing below stays a simple boolean.
        if kind == FileKind::Workspace && sel == 2 {
            self.open_postman_wizard();
            return;
        }
        let local = sel == 0;
        match (kind, local) {
            (FileKind::Collection, true) => self.open_browser(FileAction::OpenCollection),
            (FileKind::Collection, false) => self.open_remote_wizard(RemoteKind::Collection),
            (FileKind::Environment, true) => self.open_browser(FileAction::LoadEnv),
            (FileKind::Environment, false) => self.open_remote_wizard(RemoteKind::Environment),
            (FileKind::Workspace, true) => self.open_browser(FileAction::OpenWorkspace),
            (FileKind::Workspace, false) => self.open_remote_wizard(RemoteKind::Workspace),
            (FileKind::Report, true) => self.open_browser(FileAction::OpenReport),
            (FileKind::Report, false) => self.open_remote_wizard(RemoteKind::Report),
        }
    }

    pub(crate) fn activate_file_save_item(&mut self, sel: usize) {
        let Some(item) = self.file_save_items().get(sel).copied() else {
            return;
        };
        let s = Strings::for_language(&self.language);
        match item {
            // Request and Response are single-destination path prompts, so
            // they skip the destination step entirely.
            SaveItem::Request => {
                self.open_path_prompt(FileAction::SaveRequest, s.save_request, "request.json")
            }
            SaveItem::Kind(kind) => self.overlay = Some(Overlay::FileSaveDest(kind, 0)),
            SaveItem::Response => {
                self.open_path_prompt(FileAction::SaveResponse, s.save_response, "response.json")
            }
        }
    }

    /// Second step of Save: routes the destination `sel` for `kind`. The item
    /// list (and therefore `sel`) varies per kind — see
    /// [`crate::tui::app::file_save_dest_items`]:
    /// Collection = Save / Save As / To Git; Environment = Save / Save As;
    /// Workspace = Save As / To Git; Report = Save / Save As.
    pub(crate) fn activate_file_save_dest(&mut self, kind: FileKind, sel: usize) {
        match kind {
            // "Save …" writes back to the original file (confirming only when
            // there are changes); "Save … As" always prompts for a name.
            FileKind::Collection => match sel {
                0 => self.begin_save(FileAction::SaveCollection),
                1 => self.begin_save_as(FileAction::SaveCollection),
                _ => self.open_git_save_wizard(),
            },
            FileKind::Environment => match sel {
                0 => self.begin_save(FileAction::SaveEnv),
                _ => self.begin_save_as(FileAction::SaveEnv),
            },
            FileKind::Workspace => match sel {
                0 => self.begin_save_workspace_as(),
                _ => self.open_git_workspace_save_wizard(),
            },
            FileKind::Report => match sel {
                0 => self.begin_save(FileAction::SaveReport),
                1 => self.begin_save_as(FileAction::SaveReport),
                _ => self.open_git_save_report_wizard(),
            },
        }
    }

    pub(crate) fn open_path_prompt(&mut self, action: FileAction, title: &str, default: &str) {
        let s = Strings::for_language(&self.language);
        self.overlay = Some(Overlay::Prompt {
            kind: PromptKind::FilePath(action),
            editor: Editor::new(default, false),
            title: format!("{}  ({})", title.trim_end_matches('…'), s.prompt_enter_path),
            mask: false,
            reset_to: None,
            secret_intact: false,
            secret_checkbox: None,
        });
    }

    pub(crate) fn open_browser(&mut self, action: FileAction) {
        let th = self.theme();
        let s = Strings::for_language(&self.language);
        let label = match action {
            FileAction::OpenCollection => s.open_collection,
            FileAction::ImportPostmanFile => s.postman_export_open_title,
            FileAction::LoadEnv => s.load_environment,
            FileAction::OpenWorkspace => s.open_workspace,
            FileAction::SaveWorkspaceChooseFolder => s.save_workspace,
            FileAction::MoveWorkspaceItemChooseFolder => s.move_workspace_item,
            FileAction::SaveCollectionChooseFolder => s.save_collection_folder,
            FileAction::SaveReportCsvChooseFolder => s.report_export_csv_folder,
            FileAction::SaveReportBaselineChooseFolder => s.report_save_baseline_folder,
            FileAction::OpenReport => s.open_report,
            FileAction::SaveReportChooseFolder => s.save_report_folder,
            FileAction::NewReportChooseFolder => s.new_report_folder,
            FileAction::PickReportNodeFolder => s.report_node_folder_pick,
            FileAction::PickReportHeaderFolder => s.report_header_root_pick,
            FileAction::PickReportHeaderFile => s.report_header_baseline_pick,
            FileAction::PickReportParamFolder | FileAction::PickReportParamFile => {
                s.param_pick_path
            }
            FileAction::PostmanDestChooseFolder => s.postman_dest_folder,
            _ => s.browser_select_file,
        }
        .trim_end_matches('…');
        let hint_body = match action {
            FileAction::OpenWorkspace => s.browser_hint_workspace,
            // Shares the Workspace picker's shape (Space confirms the current
            // directory) but not its meaning — this folder becomes a loop's
            // source, not a Workspace root.
            FileAction::PickReportNodeFolder => s.browser_hint_node_folder,
            // `root:` names a folder (Space confirms the current one);
            // `baseline:` names a file, so it uses the ordinary file hint.
            FileAction::PickReportHeaderFolder | FileAction::PickReportParamFolder => {
                s.browser_hint_header_folder
            }
            FileAction::SaveWorkspaceChooseFolder | FileAction::PostmanDestChooseFolder => {
                s.browser_hint_workspace_save
            }
            FileAction::MoveWorkspaceItemChooseFolder => s.browser_hint_workspace_move,
            FileAction::SaveCollectionChooseFolder
            | FileAction::SaveReportCsvChooseFolder
            | FileAction::SaveReportBaselineChooseFolder
            | FileAction::SaveReportChooseFolder => s.browser_hint_collection_save,
            // The new-report picker adds the `^n scratch tab` note.
            FileAction::NewReportChooseFolder => s.browser_hint_new_report,
            // The load pickers get the `Tab all/matching` filter note.
            _ if browser_filters_by_ext(action) => s.browser_hint_filter,
            _ => s.browser_hint,
        };
        let hint = format!("{label}  ·  {hint_body}");
        self.browser_hint_line = hint.clone();

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(th.accent))
            .style(Style::default().bg(th.panel));
        let ex_theme = ExplorerTheme::default()
            .with_block(block)
            .add_default_title()
            .with_title_bottom(move |_| Line::from(hint.clone()))
            .with_item_style(Style::default().fg(th.text))
            .with_dir_style(Style::default().fg(th.accent).add_modifier(Modifier::BOLD))
            .with_highlight_item_style(
                Style::default()
                    .bg(th.accent)
                    .fg(th.bg)
                    .add_modifier(Modifier::BOLD),
            )
            .with_highlight_dir_style(
                Style::default()
                    .bg(th.accent)
                    .fg(th.bg)
                    .add_modifier(Modifier::BOLD),
            )
            .with_highlight_symbol("› ");

        match FileExplorerBuilder::build_with_theme(ex_theme) {
            Ok(mut ex) => {
                // Reopen in the last-used folder when it still exists. The
                // environment picker prefers the folder its own last file came
                // from; the report-CSV export prefers the report's own
                // directory; both fall back to the shared last-browsed folder.
                let report_dir = matches!(
                    action,
                    FileAction::SaveReportCsvChooseFolder
                        | FileAction::SaveReportBaselineChooseFolder
                )
                .then(|| self.active_report_base_dir())
                .flatten();
                let reopen = match action {
                    FileAction::LoadEnv => {
                        self.last_env_dir.as_ref().or(self.last_browse_dir.as_ref())
                    }
                    FileAction::SaveReportCsvChooseFolder
                    | FileAction::SaveReportBaselineChooseFolder => {
                        report_dir.as_ref().or(self.last_browse_dir.as_ref())
                    }
                    // New report: start in the workspace folder the action was
                    // launched from (highlighted folder / workspace root), else
                    // the shared last-browsed folder.
                    FileAction::NewReportChooseFolder => self
                        .new_report_seed_dir
                        .as_ref()
                        .or(self.last_browse_dir.as_ref()),
                    // Reopen where the wizard's current destination lives, so
                    // browsing starts from the suggestion rather than wherever
                    // the user last opened a file.
                    FileAction::PostmanDestChooseFolder => self
                        .postman_dest_seed_dir
                        .as_ref()
                        .or(self.last_browse_dir.as_ref()),
                    _ => self.last_browse_dir.as_ref(),
                };
                if let Some(dir) = reopen
                    && dir.is_dir()
                {
                    let _ = ex.set_cwd(dir);
                }
                // The seed dir is one-shot — clear it so a later browser opened
                // for a different action doesn't inherit it.
                self.new_report_seed_dir = None;
                self.postman_dest_seed_dir = None;
                // Remember where the browser actually started so `^r` can jump
                // back here after the user navigates away.
                self.browser_origin_dir = Some(ex.cwd().clone());
                self.browser_forward_path = None;
                // Seed the inline filename editor for the "save to folder"
                // pickers (Tab focuses it, Enter saves into the current
                // folder). Focus starts on the folder list.
                self.browser_name_focused = false;
                if action.is_save_to_folder() {
                    let default = match action {
                        FileAction::SaveWorkspaceChooseFolder => self
                            .pending_workspace_save
                            .as_ref()
                            .map(|p| p.default_name.clone())
                            .unwrap_or_default(),
                        FileAction::SaveReportCsvChooseFolder => self.default_report_csv_filename(),
                        FileAction::SaveReportBaselineChooseFolder => {
                            self.default_report_baseline_filename()
                        }
                        FileAction::SaveReportChooseFolder => self.default_save_report_filename(),
                        // A brand-new report always starts from a fresh default
                        // name (never the active report's file name).
                        FileAction::NewReportChooseFolder => "report.trail".to_string(),
                        FileAction::PostmanDestChooseFolder => self
                            .parked_postman
                            .as_ref()
                            .map(|w| w.dest_folder_name())
                            .unwrap_or_default(),
                        _ => self.default_save_collection_filename(),
                    };
                    self.browser_name = Editor::new(&default, false);
                }
                // Load pickers hide files that can't be the thing being opened
                // (a collection can't be a `.trail`, etc.); `Tab` toggles it via
                // `browser_key_handler`. On by default each time the picker opens.
                self.browser_filter_on = true;
                // Start with an empty type-to-filter query each time the picker
                // opens (see `browser_key_handler`).
                self.browser_query.clear();
                if browser_filters_by_ext(action) {
                    let _ = ex.set_filter_map(move |file| {
                        browser_keep_file(action, &file).then_some(file)
                    });
                }
                // The new-report picker is a workspace-scoped *folder* chooser:
                // only folders are selectable (the report name — and an optional
                // `sub/name` path that creates a new subfolder — is typed in the
                // inline field). We still *show* the workspace's own files
                // (collections, environments, reports) greyed alongside the
                // folders, so it's visually obvious the picker is scoped inside
                // the workspace rather than browsing the wider filesystem;
                // non-workspace files (e.g. a stray `notes.txt`) stay hidden.
                // This filter is permanent for the action; unlike the ext
                // filters it isn't Tab-toggleable, because Tab focuses the
                // filename field. Enter on a shown file is inert (see
                // `browser_key_handler`), so files remain non-selectable.
                if action == FileAction::NewReportChooseFolder {
                    let _ = ex.set_filter_map(|file| {
                        (file.is_dir || crate::workspace::is_workspace_file(&file.path))
                            .then_some(file)
                    });
                }
                self.overlay = Some(Overlay::Browser(action, Box::new(ex)));
            }
            Err(e) => self.status = Some(Status::Error(crate::shared_utils::friendly_error(&e))),
        }
    }

    fn help_key_handler(&mut self, key: KeyEvent, tab: usize) {
        // Three tabs: 0 = Shortcuts, 1 = Glossary, 2 = Reports.
        const HELP_TABS: usize = 3;
        match key.code {
            // Tab switching keeps the active filter (so a search can be checked
            // against each tab in turn). Arrow Left/Right switch tabs too; the
            // `h`/`l` letter aliases were dropped so those letters can be typed
            // into the filter instead.
            KeyCode::Tab | KeyCode::Right => {
                self.overlay = Some(Overlay::Help((tab + 1) % HELP_TABS));
                self.help_scroll = 0;
            }
            KeyCode::BackTab | KeyCode::Left => {
                self.overlay = Some(Overlay::Help((tab + HELP_TABS - 1) % HELP_TABS));
                self.help_scroll = 0;
            }
            // Scroll the body instead of closing the popup — on a small
            // terminal the Shortcuts/Glossary body can be taller than
            // the screen, and Up/Down used to just dismiss Help outright
            // (via the catch-all `_` arm below), making the rest of it
            // unreachable.
            KeyCode::Up => {
                self.overlay = Some(Overlay::Help(tab));
                self.help_scroll = self.help_scroll.saturating_sub(1);
            }
            KeyCode::Down => {
                self.overlay = Some(Overlay::Help(tab));
                self.help_scroll = self.help_scroll.saturating_add(1);
            }
            KeyCode::PageUp => {
                self.overlay = Some(Overlay::Help(tab));
                self.help_scroll = self.help_scroll.saturating_sub(10);
            }
            KeyCode::PageDown => {
                self.overlay = Some(Overlay::Help(tab));
                self.help_scroll = self.help_scroll.saturating_add(10);
            }
            KeyCode::Home => {
                self.overlay = Some(Overlay::Help(tab));
                self.help_scroll = 0;
            }
            KeyCode::End => {
                self.overlay = Some(Overlay::Help(tab));
                self.help_scroll = u16::MAX;
            }
            // Type-to-filter: printable characters extend the query and jump
            // back to the top so the first match is visible. A leading space
            // would just be noise, so it's ignored when the query is empty.
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !(c == ' ' && self.help_query.is_empty()) =>
            {
                self.help_query.push(c);
                self.help_scroll = 0;
                self.overlay = Some(Overlay::Help(tab));
            }
            KeyCode::Backspace => {
                self.help_query.pop();
                self.help_scroll = 0;
                self.overlay = Some(Overlay::Help(tab));
            }
            // First Esc clears an active filter; a second Esc (empty query)
            // falls through to the catch-all and closes Help. Mirrors the
            // load-browser filter's clear-then-close behaviour.
            KeyCode::Esc if !self.help_query.is_empty() => {
                self.help_query.clear();
                self.help_scroll = 0;
                self.overlay = Some(Overlay::Help(tab));
            }
            // Any other key (Esc with no filter, Enter, q, …) leaves the overlay
            // taken (see `on_key_overlay`) and so closes Help.
            _ => {}
        }
    }

    fn close_git_workspace_key_handler(
        &mut self,
        key: KeyEvent,
        idx: usize,
        path: PathBuf,
        sel: usize,
    ) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.overlay = None,
            KeyCode::Up | KeyCode::Char('k') => {
                self.overlay = Some(Overlay::CloseGitWorkspace {
                    idx,
                    path,
                    sel: (sel + 2) % 3,
                });
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.overlay = Some(Overlay::CloseGitWorkspace {
                    idx,
                    path,
                    sel: (sel + 1) % 3,
                });
            }
            KeyCode::Left | KeyCode::BackTab => {
                self.overlay = Some(Overlay::CloseGitWorkspace {
                    idx,
                    path,
                    sel: (sel + 2) % 3,
                });
            }
            KeyCode::Right | KeyCode::Tab => {
                self.overlay = Some(Overlay::CloseGitWorkspace {
                    idx,
                    path,
                    sel: (sel + 1) % 3,
                });
            }
            KeyCode::Enter => match sel {
                0 => {
                    self.overlay = None;
                    self.finish_close_tab(idx, false);
                }
                1 => {
                    self.overlay = None;
                    self.finish_close_tab(idx, true);
                }
                _ => self.overlay = None,
            },
            _ => self.overlay = Some(Overlay::CloseGitWorkspace { idx, path, sel }),
        }
    }

    fn workspace_git_save_unsaved_key_handler(&mut self, key: KeyEvent, ci: usize, sel: usize) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.overlay = None,
            KeyCode::Up | KeyCode::Char('k') => {
                self.overlay = Some(Overlay::WorkspaceGitSaveUnsaved {
                    ci,
                    sel: (sel + 2) % 3,
                });
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.overlay = Some(Overlay::WorkspaceGitSaveUnsaved {
                    ci,
                    sel: (sel + 1) % 3,
                });
            }
            KeyCode::Left | KeyCode::BackTab => {
                self.overlay = Some(Overlay::WorkspaceGitSaveUnsaved {
                    ci,
                    sel: (sel + 2) % 3,
                });
            }
            KeyCode::Right | KeyCode::Tab => {
                self.overlay = Some(Overlay::WorkspaceGitSaveUnsaved {
                    ci,
                    sel: (sel + 1) % 3,
                });
            }
            KeyCode::Enter => match sel {
                // Save the in-memory edits to disk first, then push — but
                // only proceed if the save actually succeeded.
                0 => {
                    self.overlay = None;
                    if self.save_workspace_current_file(ci) {
                        self.start_git_workspace_save_wizard(ci);
                    }
                }
                // Push the on-disk version, leaving the edits in memory.
                1 => {
                    self.overlay = None;
                    self.start_git_workspace_save_wizard(ci);
                }
                _ => self.overlay = None,
            },
            _ => self.overlay = Some(Overlay::WorkspaceGitSaveUnsaved { ci, sel }),
        }
    }

    fn workspace_switch_unsaved_key_handler(
        &mut self,
        key: KeyEvent,
        ci: usize,
        target: PathBuf,
        sel: usize,
    ) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.overlay = None,
            KeyCode::Up | KeyCode::Char('k') | KeyCode::Left | KeyCode::BackTab => {
                self.overlay = Some(Overlay::WorkspaceSwitchUnsaved {
                    ci,
                    target,
                    sel: (sel + 2) % 3,
                });
            }
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Right | KeyCode::Tab => {
                self.overlay = Some(Overlay::WorkspaceSwitchUnsaved {
                    ci,
                    target,
                    sel: (sel + 1) % 3,
                });
            }
            KeyCode::Enter => match sel {
                // Save the in-memory edits to disk first, then switch —
                // but only if the save actually succeeded.
                0 => {
                    self.overlay = None;
                    if self.save_workspace_current_file(ci) {
                        self.load_workspace_file(ci, target);
                    }
                }
                // Discard the edits and switch.
                1 => {
                    self.overlay = None;
                    self.load_workspace_file(ci, target);
                }
                _ => self.overlay = None,
            },
            _ => self.overlay = Some(Overlay::WorkspaceSwitchUnsaved { ci, target, sel }),
        }
    }

    fn workspace_reload_confirm_key_handler(
        &mut self,
        key: KeyEvent,
        idx: usize,
        reload: Box<PendingWorkspaceReload>,
        sel: usize,
    ) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('n') | KeyCode::Char('N') => {
                // Declined: same outcome as any other Workspace whose
                // folder vanished — just explain why the tab looks
                // empty. The tab was already reset by `into_collection`.
                let name = reload.tab_name;
                self.overlay = None;
                self.status = Some(Status::WorkspaceFolderMissing(name));
                self.open_next_pending_workspace_reload();
            }
            KeyCode::Up
            | KeyCode::Down
            | KeyCode::Left
            | KeyCode::Right
            | KeyCode::Char('h')
            | KeyCode::Char('l')
            | KeyCode::Char('k')
            | KeyCode::Char('j')
            | KeyCode::Tab
            | KeyCode::BackTab => {
                self.overlay = Some(Overlay::WorkspaceReloadConfirm {
                    idx,
                    reload,
                    sel: 1 - sel,
                });
            }
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                self.start_workspace_redownload(idx, *reload)
            }
            KeyCode::Enter => {
                if sel == 0 {
                    self.start_workspace_redownload(idx, *reload);
                } else {
                    let name = reload.tab_name;
                    self.overlay = None;
                    self.status = Some(Status::WorkspaceFolderMissing(name));
                    self.open_next_pending_workspace_reload();
                }
            }
            _ => self.overlay = Some(Overlay::WorkspaceReloadConfirm { idx, reload, sel }),
        }
    }

    fn workspace_storage_choice_key_handler(
        &mut self,
        key: KeyEvent,
        repo: PathBuf,
        name: String,
        origin: Option<WorkspaceGitOrigin>,
        sel: usize,
    ) {
        match key.code {
            KeyCode::Esc => {
                // Safe default: never lose the just-downloaded files —
                // fall back to keeping it temporary, same as sel == 0.
                self.confirm_workspace_root_from_git(repo, name, origin);
            }
            KeyCode::Up
            | KeyCode::Down
            | KeyCode::Left
            | KeyCode::Right
            | KeyCode::Char('h')
            | KeyCode::Char('l')
            | KeyCode::Char('k')
            | KeyCode::Char('j')
            | KeyCode::Tab
            | KeyCode::BackTab => {
                self.overlay = Some(Overlay::WorkspaceStorageChoice {
                    repo,
                    name,
                    origin,
                    sel: 1 - sel,
                });
            }
            KeyCode::Enter => {
                if sel == 0 {
                    self.confirm_workspace_root_from_git(repo, name, origin);
                } else {
                    self.pending_workspace_save = Some(PendingWorkspaceSave {
                        source_root: repo,
                        default_name: name,
                        target: WorkspaceSaveTarget::NewGitTab { origin },
                        dest_dir: None,
                    });
                    self.open_browser(FileAction::SaveWorkspaceChooseFolder);
                }
            }
            _ => {
                self.overlay = Some(Overlay::WorkspaceStorageChoice {
                    repo,
                    name,
                    origin,
                    sel,
                })
            }
        }
    }

    fn file_menu_key_handler(&mut self, key: KeyEvent, sel: usize) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {}
            KeyCode::Up | KeyCode::Char('k') => {
                self.overlay = Some(Overlay::FileMenu(sel.saturating_sub(1)));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.overlay = Some(Overlay::FileMenu((sel + 1).min(3)));
            }
            KeyCode::Enter | KeyCode::Right => {
                self.overlay = Some(match sel {
                    0 => Overlay::FileLoadMenu(0),
                    1 => Overlay::FileSaveMenu(0),
                    2 => Overlay::FileImportMenu(0),
                    _ => Overlay::ChangesMenu(0),
                });
            }
            KeyCode::Char(c) => {
                let s = Strings::for_language(&self.language);
                match mnemonic_index(&file_menu_items(&s), c) {
                    Some(0) => self.overlay = Some(Overlay::FileLoadMenu(0)),
                    Some(1) => self.overlay = Some(Overlay::FileSaveMenu(0)),
                    Some(2) => self.overlay = Some(Overlay::FileImportMenu(0)),
                    Some(_) => self.overlay = Some(Overlay::ChangesMenu(0)),
                    None => self.overlay = Some(Overlay::FileMenu(sel)),
                }
            }
            _ => self.overlay = Some(Overlay::FileMenu(sel)),
        }
    }

    fn file_import_menu_key_handler(&mut self, key: KeyEvent, sel: usize) {
        let s = Strings::for_language(&self.language);
        let items = file_import_items(&s);
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Left => {
                self.overlay = Some(Overlay::FileMenu(2))
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.overlay = Some(Overlay::FileImportMenu(sel.saturating_sub(1)));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.overlay = Some(Overlay::FileImportMenu((sel + 1).min(items.len() - 1)));
            }
            KeyCode::Enter | KeyCode::Right => self.activate_file_import_item(sel),
            KeyCode::Char(c) => match mnemonic_index(&items, c) {
                Some(i) => self.activate_file_import_item(i),
                None => self.overlay = Some(Overlay::FileImportMenu(sel)),
            },
            _ => self.overlay = Some(Overlay::FileImportMenu(sel)),
        }
    }

    fn file_load_menu_key_handler(&mut self, key: KeyEvent, sel: usize) {
        let s = Strings::for_language(&self.language);
        let items = file_load_items(&s);
        match key.code {
            // Left/Esc backs out to the top File menu; Right/Enter
            // descends into this kind's source (or activates it).
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Left => {
                self.overlay = Some(Overlay::FileMenu(0))
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.overlay = Some(Overlay::FileLoadMenu(sel.saturating_sub(1)));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.overlay = Some(Overlay::FileLoadMenu((sel + 1).min(items.len() - 1)));
            }
            KeyCode::Enter | KeyCode::Right => self.activate_file_load_item(sel),
            KeyCode::Char(c) => match mnemonic_index(&items, c) {
                Some(i) => self.activate_file_load_item(i),
                None => self.overlay = Some(Overlay::FileLoadMenu(sel)),
            },
            _ => self.overlay = Some(Overlay::FileLoadMenu(sel)),
        }
    }

    fn file_save_menu_key_handler(&mut self, key: KeyEvent, sel: usize) {
        let s = Strings::for_language(&self.language);
        let labels: Vec<&str> = self
            .file_save_items()
            .iter()
            .map(|it| it.label(&s))
            .collect();
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Left => {
                self.overlay = Some(Overlay::FileMenu(1))
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.overlay = Some(Overlay::FileSaveMenu(sel.saturating_sub(1)));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.overlay = Some(Overlay::FileSaveMenu(
                    (sel + 1).min(labels.len().saturating_sub(1)),
                ));
            }
            KeyCode::Enter | KeyCode::Right => self.activate_file_save_item(sel),
            KeyCode::Char(c) => match mnemonic_index(&labels, c) {
                Some(i) => self.activate_file_save_item(i),
                None => self.overlay = Some(Overlay::FileSaveMenu(sel)),
            },
            _ => self.overlay = Some(Overlay::FileSaveMenu(sel)),
        }
    }

    fn file_load_source_key_handler(&mut self, key: KeyEvent, kind: FileKind, sel: usize) {
        let s = Strings::for_language(&self.language);
        let items = file_load_source_items(kind, &s);
        match key.code {
            // Left/Esc steps back to the kind list with this kind lit.
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Left => {
                self.overlay = Some(Overlay::FileLoadMenu(file_load_kind_index(kind)));
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.overlay = Some(Overlay::FileLoadSource(kind, sel.saturating_sub(1)));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let n = items.len() - 1;
                self.overlay = Some(Overlay::FileLoadSource(kind, (sel + 1).min(n)));
            }
            KeyCode::Enter | KeyCode::Right => self.activate_file_load_source(kind, sel),
            KeyCode::Char(c) => match mnemonic_index(&items, c) {
                Some(i) => self.activate_file_load_source(kind, i),
                None => self.overlay = Some(Overlay::FileLoadSource(kind, sel)),
            },
            _ => self.overlay = Some(Overlay::FileLoadSource(kind, sel)),
        }
    }

    fn file_save_dest_key_handler(&mut self, key: KeyEvent, kind: FileKind, sel: usize) {
        let s = Strings::for_language(&self.language);
        let items = file_save_dest_items(kind, &s);
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Left => {
                self.overlay = Some(Overlay::FileSaveMenu(self.file_save_kind_index(kind)));
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.overlay = Some(Overlay::FileSaveDest(kind, sel.saturating_sub(1)));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let n = items.len() - 1;
                self.overlay = Some(Overlay::FileSaveDest(kind, (sel + 1).min(n)));
            }
            KeyCode::Enter | KeyCode::Right => self.activate_file_save_dest(kind, sel),
            KeyCode::Char(c) => match mnemonic_index(&items, c) {
                Some(i) => self.activate_file_save_dest(kind, i),
                None => self.overlay = Some(Overlay::FileSaveDest(kind, sel)),
            },
            _ => self.overlay = Some(Overlay::FileSaveDest(kind, sel)),
        }
    }

    fn options_key_handler(&mut self, key: KeyEvent, sel: usize) {
        let s = Strings::for_language(&self.language);
        let items = [
            s.settings_item_language,
            s.settings_item_theme,
            s.settings_item_preferences,
            s.settings_item_clear,
        ];
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {}
            KeyCode::Up | KeyCode::Char('k') => {
                self.overlay = Some(Overlay::Options(sel.saturating_sub(1)));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.overlay = Some(Overlay::Options((sel + 1).min(3)));
            }
            KeyCode::Enter => self.activate_options_item(sel),
            KeyCode::Char(c) => match mnemonic_index(&items, c) {
                Some(i) => self.activate_options_item(i),
                None => self.overlay = Some(Overlay::Options(sel)),
            },
            _ => self.overlay = Some(Overlay::Options(sel)),
        }
    }

    /// Activate one Settings-menu row (shared by Enter and the mnemonic keys).
    fn activate_options_item(&mut self, sel: usize) {
        match sel {
            0 => {
                // Open the Language submenu, preselecting the current language.
                let cur = match self.language {
                    Language::English => 0,
                    Language::French => 1,
                    Language::Danish => 2,
                };
                self.overlay = Some(Overlay::LanguageMenu(cur));
            }
            1 => self.open_theme_editor(),
            2 => self.overlay = Some(Overlay::Preferences(0)),
            _ => {
                // Close all collections, guarded by the confirm setting.
                if self.confirm_on_clear {
                    self.overlay = Some(Overlay::Confirm {
                        action: ConfirmAction::Clear,
                        sel: 1,
                    });
                } else {
                    self.clear_all();
                    self.status = Some(Status::Cleared);
                }
            }
        }
    }

    fn preferences_key_handler(&mut self, key: KeyEvent, sel: usize) {
        let s = Strings::for_language(&self.language);
        let items = [
            s.pref_item_confirm_exit,
            s.pref_item_confirm_clear,
            s.pref_item_confirm_delete_env,
            s.pref_item_confirm_delete_request,
            s.pref_item_always_save,
            s.pref_item_run_all_batch,
            s.pref_item_discard_on_esc,
            s.pref_item_default_view,
        ];
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.overlay = Some(Overlay::Options(2)),
            KeyCode::Up | KeyCode::Char('k') => {
                self.overlay = Some(Overlay::Preferences(sel.saturating_sub(1)));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.overlay = Some(Overlay::Preferences((sel + 1).min(PREF_DEFAULT_VIEW)));
            }
            KeyCode::Enter | KeyCode::Char(' ') => self.activate_preference_item(sel),
            KeyCode::Char(c) => match mnemonic_index(&items, c) {
                Some(i) => self.activate_preference_item(i),
                None => self.overlay = Some(Overlay::Preferences(sel)),
            },
            _ => self.overlay = Some(Overlay::Preferences(sel)),
        }
    }

    /// Toggle or open one Preferences row (shared by Enter/Space and mnemonics).
    fn activate_preference_item(&mut self, sel: usize) {
        match sel {
            0 => {
                self.confirm_on_exit = !self.confirm_on_exit;
                self.save_state();
                self.overlay = Some(Overlay::Preferences(sel));
            }
            1 => {
                self.confirm_on_clear = !self.confirm_on_clear;
                self.save_state();
                self.overlay = Some(Overlay::Preferences(sel));
            }
            2 => {
                self.confirm_on_delete_env = !self.confirm_on_delete_env;
                self.save_state();
                self.overlay = Some(Overlay::Preferences(sel));
            }
            3 => {
                self.confirm_on_delete_request = !self.confirm_on_delete_request;
                self.save_state();
                self.overlay = Some(Overlay::Preferences(sel));
            }
            4 => {
                self.always_save_when_prompted = !self.always_save_when_prompted;
                self.save_state();
                self.overlay = Some(Overlay::Preferences(sel));
            }
            5 => {
                self.run_all_batch_mode = !self.run_all_batch_mode;
                self.save_state();
                self.overlay = Some(Overlay::Preferences(sel));
            }
            PREF_DISCARD_ON_ESC => {
                self.discard_request_edits_on_esc = !self.discard_request_edits_on_esc;
                self.save_state();
                self.overlay = Some(Overlay::Preferences(sel));
            }
            _ => {
                // Open the Default Request View submenu,
                // preselecting the current view.
                let cur = match self.default_request_view {
                    request::RequestView::Json => 0,
                    request::RequestView::Hurl => 1,
                };
                self.overlay = Some(Overlay::RequestViewMenu(cur));
            }
        }
    }

    fn confirm_key_handler(&mut self, key: KeyEvent, action: ConfirmAction, sel: usize) {
        // Resuming a stopped run is a choice between two ways forward, not a
        // yes/no: No starts again from scratch, and only Esc does neither.
        if action == ConfirmAction::ResumeReport
            && (matches!(key.code, KeyCode::Char('n') | KeyCode::Char('N'))
                || (key.code == KeyCode::Enter && sel == 1))
        {
            self.overlay = None;
            self.start_active_report_run();
            return;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.overlay = None,
            KeyCode::Char('n') | KeyCode::Char('N') => self.overlay = None,
            KeyCode::Left
            | KeyCode::Right
            | KeyCode::Char('h')
            | KeyCode::Char('l')
            | KeyCode::Tab
            | KeyCode::BackTab => {
                // Two options (Yes = 0, No = 1); toggle between them. Tab and
                // Shift+Tab move too, because a row of buttons is a form and
                // Tab is how everyone expects to walk one.
                self.overlay = Some(Overlay::Confirm {
                    action,
                    sel: 1 - sel,
                });
            }
            KeyCode::Char('y') | KeyCode::Char('Y') => self.run_confirm(action),
            KeyCode::Enter => {
                if sel == 0 {
                    self.run_confirm(action);
                } else {
                    self.overlay = None;
                }
            }
            _ => self.overlay = Some(Overlay::Confirm { action, sel }),
        }
    }

    fn language_menu_key_handler(&mut self, key: KeyEvent, sel: usize) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.overlay = Some(Overlay::Options(0)),
            KeyCode::Up | KeyCode::Char('k') => {
                self.overlay = Some(Overlay::LanguageMenu(sel.saturating_sub(1)));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.overlay = Some(Overlay::LanguageMenu((sel + 1).min(2)));
            }
            KeyCode::Enter => {
                self.language = match sel {
                    0 => Language::English,
                    1 => Language::French,
                    _ => Language::Danish,
                };
                self.save_state();
            }
            _ => self.overlay = Some(Overlay::LanguageMenu(sel)),
        }
    }

    fn request_view_menu_key_handler(&mut self, key: KeyEvent, sel: usize) {
        match key.code {
            // "Hovering" (moving the highlight with Up/Down) applies the
            // setting immediately, not just on Enter — so the user can
            // see how the Main panel actually renders each view while
            // still browsing the menu, the same live-preview feel as
            // arrowing over a colour swatch. Esc/Enter both just return
            // to Preferences afterwards; there's nothing left to
            // "confirm" or "cancel" since the value's already applied.
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter => {
                self.overlay = Some(Overlay::Preferences(PREF_DEFAULT_VIEW))
            }
            KeyCode::Up | KeyCode::Char('k') => {
                let new_sel = sel.saturating_sub(1);
                Self::apply_request_view(self, new_sel);
                self.overlay = Some(Overlay::RequestViewMenu(new_sel));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let new_sel = (sel + 1).min(1);
                self.apply_request_view(new_sel);
                self.overlay = Some(Overlay::RequestViewMenu(new_sel));
            }
            _ => self.overlay = Some(Overlay::RequestViewMenu(sel)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn prompt_key_handler(
        &mut self,
        key: KeyEvent,
        kind: PromptKind,
        mut editor: Editor,
        title: String,
        mask: bool,
        reset_to: Option<String>,
        mut secret_intact: bool,
        mut secret_checkbox: Option<bool>,
    ) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        {
            enum Act {
                Commit,
                Cancel,
                Edit,
            }
            // A save prompt shows a `.hurl` / `.vars` ghost suffix; Tab, or
            // Right with the cursor at the end, autocompletes it.
            let ghost = kind.save_ghost();
            let at_end = editor.col >= editor.line_len(editor.row);
            let complete_ghost = !ghost.is_empty() && !editor.text().ends_with(ghost);
            let act = match key.code {
                KeyCode::Esc => Act::Cancel,
                KeyCode::F(2) => Act::Commit,
                // Ctrl+T toggles the "still secret?" checkbox (only present
                // when editing a secret-provider-sourced environment value).
                KeyCode::Char('t') if ctrl && secret_checkbox.is_some() => {
                    secret_checkbox = secret_checkbox.map(|v| !v);
                    Act::Edit
                }
                // Ctrl+R resets the field to its originally-loaded value (and,
                // for a secret, back to the fixed-width intact display).
                KeyCode::Char('r') if ctrl => {
                    if let Some(orig) = &reset_to {
                        let ml = editor.multiline;
                        editor = Editor::new(orig, ml);
                        secret_intact = mask;
                    }
                    Act::Edit
                }
                KeyCode::Enter => {
                    if editor.multiline && !ctrl {
                        editor.newline();
                        Act::Edit
                    } else {
                        Act::Commit
                    }
                }
                // Ctrl+Y copies the active in-editor selection (Shift+Arrow) to
                // the clipboard — `y` alone would just type the letter here, so
                // this mirrors the panel copy shortcut with a modifier that
                // can't collide with ordinary typing.
                KeyCode::Char('y') if ctrl => {
                    if let Some(text) = editor.selected_text() {
                        copy_to_clipboard(&text);
                        self.status = Some(Status::Copied);
                    }
                    Act::Edit
                }
                // Ctrl+Backspace deletes the previous word. On terminals without
                // the keyboard-enhancement protocol it arrives as Ctrl+H
                // (`Char('h')`+CONTROL) rather than Backspace+CONTROL, so handle
                // both here — *before* the generic `Char(c)`/`Backspace` arms
                // below, which would otherwise type a literal `h` (the reported
                // bug) or delete only one character. An intact secret is wiped
                // whole, never revealing its length.
                KeyCode::Char('h') | KeyCode::Char('H') | KeyCode::Backspace if ctrl => {
                    if secret_intact {
                        editor = Editor::new("", editor.multiline);
                        secret_intact = false;
                    } else {
                        editor.clear_selection();
                        editor.delete_word_left();
                    }
                    Act::Edit
                }
                KeyCode::Char(c) => {
                    if secret_intact {
                        // Typing replaces the whole secret with fresh input.
                        editor = Editor::new("", editor.multiline);
                        secret_intact = false;
                    }
                    editor.clear_selection();
                    editor.insert(c);
                    Act::Edit
                }
                KeyCode::Backspace => {
                    if secret_intact {
                        // Clear the entire secret at once (never reveal its length).
                        editor = Editor::new("", editor.multiline);
                        secret_intact = false;
                    } else {
                        editor.clear_selection();
                        editor.backspace();
                    }
                    Act::Edit
                }
                // Cursor movement is meaningless while the intact secret is shown.
                // Shift+Arrow extends (or starts) a text selection instead of
                // just moving the cursor; a plain arrow move clears it.
                // Ctrl+Left/Right jump a whole word (matching the report editor)
                // — placed before the plain-arrow arms so the modifier wins.
                KeyCode::Left if ctrl && !secret_intact => {
                    editor.set_selecting(shift);
                    super::editor::word_left(&mut editor);
                    Act::Edit
                }
                KeyCode::Right if ctrl && !secret_intact => {
                    editor.set_selecting(shift);
                    super::editor::word_right(&mut editor);
                    Act::Edit
                }
                KeyCode::Left if !secret_intact => {
                    editor.set_selecting(shift);
                    editor.left();
                    Act::Edit
                }
                KeyCode::Tab if complete_ghost => {
                    editor.clear_selection();
                    editor.insert_str(ghost);
                    Act::Edit
                }
                KeyCode::Right if !secret_intact => {
                    editor.set_selecting(shift);
                    if complete_ghost && at_end {
                        editor.insert_str(ghost);
                    } else {
                        editor.right();
                    }
                    Act::Edit
                }
                KeyCode::Up if !secret_intact => {
                    editor.set_selecting(shift);
                    editor.up();
                    Act::Edit
                }
                KeyCode::Down if !secret_intact => {
                    editor.set_selecting(shift);
                    editor.down();
                    Act::Edit
                }
                KeyCode::Home if !secret_intact => {
                    editor.clear_selection();
                    editor.home();
                    Act::Edit
                }
                KeyCode::End if !secret_intact => {
                    editor.clear_selection();
                    editor.end();
                    Act::Edit
                }
                _ => Act::Edit,
            };
            match act {
                Act::Commit => {
                    // EnvValue/RenameEnv edits happen from within the
                    // entries popup — reopen it afterwards (matching the
                    // old inline panel, which never disappeared) so the
                    // user can keep working with the same environment.
                    let reopen_popup = match kind {
                        PromptKind::EnvValue(env_id, idx) => Some((env_id, idx)),
                        PromptKind::RenameEnv(env_id) => Some((env_id, 0)),
                        _ => None,
                    };
                    self.commit_prompt_with_secrecy(
                        kind,
                        editor.text(),
                        secret_checkbox.unwrap_or(true),
                    );
                    if let Some((env_id, idx)) = reopen_popup {
                        let mut popup = EnvPopupState::new(env_id);
                        popup.idx = idx;
                        self.overlay = Some(Overlay::EnvPopup(popup));
                    }
                }
                Act::Cancel => {
                    if matches!(kind, PromptKind::EnvValue(..) | PromptKind::RenameEnv(..)) {
                        let (env_id, idx) = match kind {
                            PromptKind::EnvValue(env_id, idx) => (env_id, idx),
                            PromptKind::RenameEnv(env_id) => (env_id, 0),
                            _ => unreachable!(),
                        };
                        let mut popup = EnvPopupState::new(env_id);
                        popup.idx = idx;
                        self.overlay = Some(Overlay::EnvPopup(popup));
                    } else if let PromptKind::NewWorkspaceCollection(ci) = kind {
                        // Cancelling the name prompt drops back to the
                        // workspace destination picker (still parked
                        // request, if any), rather than silently aborting
                        // the whole "add request" flow.
                        self.open_workspace_dest_picker(ci);
                    }
                }
                Act::Edit => {
                    self.overlay = Some(Overlay::Prompt {
                        kind,
                        editor,
                        title,
                        mask,
                        reset_to,
                        secret_intact,
                        secret_checkbox,
                    })
                }
            }
        }
    }

    fn env_var_form_key_handler(&mut self, key: KeyEvent, mut form: Box<EnvVarForm>) {
        match key.code {
            KeyCode::Esc => {
                self.overlay = Some(Overlay::EnvPopup(EnvPopupState::new(form.env_id)));
            }
            KeyCode::Enter => {
                let (k, v) = (form.key.text(), form.value.text());
                let env_id = form.env_id;
                self.add_env_var(env_id, k, v);
                // Return to the entries popup so the newly-added variable
                // is visible, selecting it.
                let mut popup = EnvPopupState::new(env_id);
                if let Some(env) = self.global_envs.iter().find(|e| e.id == env_id) {
                    popup.idx = env.vars.len().saturating_sub(1);
                }
                self.overlay = Some(Overlay::EnvPopup(popup));
            }
            // Tab / Shift+Tab move between the Key and Value cells.
            KeyCode::Tab | KeyCode::BackTab => {
                form.on_value = !form.on_value;
                self.overlay = Some(Overlay::EnvVarForm(form));
            }
            _ => {
                apply_edit_key(form.focused_mut(), key);
                self.overlay = Some(Overlay::EnvVarForm(form));
            }
        }
    }

    /// Reapply the load browser's file filter from the current extension-filter
    /// toggle and the type-to-filter query.
    ///
    /// The *extension* filter never hides a directory — it selects what kind of
    /// thing is being opened, and hiding folders by it would make whole subtrees
    /// unreachable. The *type-to-filter query* does apply to folders, though: in
    /// a directory holding hundreds of entries, narrowing only the files still
    /// leaves the matches buried among unrelated folders, which is exactly what
    /// the query is meant to cut through. Clearing the query brings them all
    /// back, and `../` is always exempt so there is never a filter you can't
    /// navigate out of.
    ///
    /// When neither constraint is active the filter is removed entirely.
    fn apply_browser_filter(&self, action: FileAction, ex: &mut FileExplorer) {
        let filter_on = self.browser_filter_on && browser_filters_by_ext(action);
        let query = self.browser_query.to_ascii_lowercase();
        if !filter_on && query.is_empty() {
            let _ = ex.remove_filter_map();
            return;
        }
        let _ = ex.set_filter_map(move |file| {
            if file.is_dir && file.name == "../" {
                // The way out is narrowed by the query like everything else,
                // but matched on what it is *shown* as: its path is the parent
                // directory, whose real name has nothing to do with the ".."
                // being typed at. Hiding it strands nobody — Left still
                // ascends, Backspace trims the query and Esc clears it — and
                // leaving it pinned to the top of a filtered list made it the
                // one row that never answered the question you asked.
                return (query.is_empty() || "../".contains(&query)).then_some(file);
            }
            if !file.is_dir && filter_on && !browser_keep_file(action, &file) {
                return None;
            }
            if !query.is_empty() {
                let name = file
                    .path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if !name.contains(&query) {
                    return None;
                }
            }
            Some(file)
        });
    }

    /// Drop any type-to-filter query after the browser has changed directory.
    ///
    /// A query is typed to find something *here*; it almost never matches
    /// anything inside the folder it just found, so carrying it across a
    /// descent made the new directory look empty (only `../` survives the
    /// filter) with no visible cause. Navigation is the whole point of a folder
    /// picker, so the query is scoped to one directory and cleared on arrival.
    fn browser_clear_query_on_move(&mut self, action: FileAction, ex: &mut FileExplorer) {
        if !self.browser_query.is_empty() {
            self.browser_query.clear();
            self.apply_browser_filter(action, ex);
        }
    }

    fn browser_key_handler(
        &mut self,
        key: KeyEvent,
        action: FileAction,
        mut ex: Box<FileExplorer>,
    ) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // The "save to folder" pickers carry an inline filename editor at the
        // bottom. Tab swaps focus between the folder list and that editor; a
        // focused editor swallows editing keys and saves on Enter.
        let save_folder = action.is_save_to_folder();
        // Ctrl+N in the new-report browser abandons the folder choice and opens
        // an unsaved scratch report tab instead — the "don't attach to a
        // workspace" escape hatch. Handled first so it works even while the
        // inline filename field has focus. Not re-showing the overlay closes it.
        if action == FileAction::NewReportChooseFolder
            && ctrl
            && matches!(key.code, KeyCode::Char('n') | KeyCode::Char('N'))
        {
            self.browser_name_focused = false;
            self.new_report_tab();
            return;
        }
        if save_folder && matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
            self.browser_name_focused = !self.browser_name_focused;
            self.overlay = Some(Overlay::Browser(action, ex));
            return;
        }
        // On a load picker, Tab toggles the extension filter (show all ↔ only
        // matching files) so an oddly-named file can still be picked. Routed
        // through `apply_browser_filter` so any active type-to-filter query is
        // preserved across the toggle.
        if browser_filters_by_ext(action) && matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
            self.browser_filter_on = !self.browser_filter_on;
            self.apply_browser_filter(action, &mut ex);
            self.overlay = Some(Overlay::Browser(action, ex));
            return;
        }
        // Type-to-filter, in every browser: printable keys narrow the list by
        // name (case-insensitive substring) on top of any extension filter, so
        // a crowded folder can be sifted by just typing. Handled before the
        // generic key match below so letters that double as vim motions here
        // (h/j/k/l/q) filter instead of navigating. Backspace trims the query;
        // the first Esc clears it (a second Esc, with an empty query, then
        // cancels via the generic handler).
        //
        // Two carve-outs, both about a key that already means something here:
        //  * a "save to folder" picker has an inline filename editor, so typing
        //    only filters while the *list* has focus — Tab moves to the field,
        //    where the same keys type a name;
        //  * a folder picker takes `Space` as "choose this directory", so a
        //    space never enters the query there (see
        //    [`browser_confirms_on_space`]).
        if !save_folder || !self.browser_name_focused {
            match key.code {
                KeyCode::Char(c)
                    if !ctrl
                        && !key.modifiers.contains(KeyModifiers::ALT)
                        && !c.is_control()
                        && !(c == ' ' && browser_confirms_on_space(action)) =>
                {
                    self.browser_query.push(c);
                    self.apply_browser_filter(action, &mut ex);
                    self.overlay = Some(Overlay::Browser(action, ex));
                    return;
                }
                KeyCode::Backspace if !self.browser_query.is_empty() => {
                    self.browser_query.pop();
                    self.apply_browser_filter(action, &mut ex);
                    self.overlay = Some(Overlay::Browser(action, ex));
                    return;
                }
                KeyCode::Esc if !self.browser_query.is_empty() => {
                    self.browser_query.clear();
                    self.apply_browser_filter(action, &mut ex);
                    self.overlay = Some(Overlay::Browser(action, ex));
                    return;
                }
                _ => {}
            }
        }
        if save_folder && self.browser_name_focused {
            match key.code {
                // Esc backs focus out to the folder list rather than
                // cancelling outright (a second Esc there cancels).
                KeyCode::Esc => {
                    self.browser_name_focused = false;
                    self.overlay = Some(Overlay::Browser(action, ex));
                }
                KeyCode::Enter => {
                    let name = self.browser_name.text().trim().to_string();
                    if name.is_empty() {
                        // Nothing to save under a blank name — keep the picker
                        // open so the user can type one.
                        self.overlay = Some(Overlay::Browser(action, ex));
                    } else {
                        let dir = ex.cwd().clone();
                        self.last_browse_dir = Some(dir.clone());
                        // On success the finalizers leave the overlay closed
                        // (or open an overwrite confirmation); nothing to
                        // re-show here.
                        self.browser_commit_save(action, dir, name);
                    }
                }
                // Up/Down cycle the export format (rewriting the filename's
                // extension) for the report-export picker. The single-line
                // filename editor ignores these keys, so they're free to drive
                // the format strip here; Down steps to the next format.
                KeyCode::Up | KeyCode::Down if action == FileAction::SaveReportCsvChooseFolder => {
                    self.cycle_browser_export_format(key.code == KeyCode::Down);
                    self.overlay = Some(Overlay::Browser(action, ex));
                }
                _ => {
                    apply_edit_key(&mut self.browser_name, key);
                    self.overlay = Some(Overlay::Browser(action, ex));
                }
            }
            return;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                // Cancelling the picker restores the parked wizard (if any)
                // unchanged, rather than discarding it.
                if let Some(form) = self.parked_wizard.take() {
                    self.overlay = Some(Overlay::NewRequest(form));
                } else if let Some(w) = self.parked_postman.take() {
                    // Cancelling the pick keeps the destination the wizard
                    // already had, rather than clearing it.
                    self.overlay = Some(Overlay::PostmanImport(w));
                } else if action == FileAction::SaveWorkspaceChooseFolder {
                    self.cancel_workspace_save();
                } else if matches!(
                    action,
                    FileAction::PickReportHeaderFolder | FileAction::PickReportHeaderFile
                ) {
                    // Abandon the pick; the directive keeps its current value.
                    self.pending_header_path = None;
                } else if matches!(
                    action,
                    FileAction::PickReportParamFolder | FileAction::PickReportParamFile
                ) {
                    // Abandon the pick; the parameter keeps its current value.
                    self.pending_param_path = None;
                } else if action == FileAction::PickReportNodeFolder {
                    // Abandon the folder pick; the node keeps its current dir.
                    self.pending_node_folder = None;
                }
            }
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
                // A query can now match nothing at all — `../` no longer
                // survives every filter — and `current()` indexes the list, so
                // there is nothing here to open.
                if ex.files().is_empty() {
                    self.overlay = Some(Overlay::Browser(action, ex));
                    return;
                }
                let on_parent_row = ex.cwd().parent() == Some(ex.current().path.as_path());
                if ex.current().is_dir && on_parent_row {
                    // The "../" row goes UP, which isn't a descent. Enter
                    // still honours it (the common file-picker idiom), but
                    // the arrow keys stay strictly directional: Right / l
                    // only ever go deeper, so a run of Rights can't bounce
                    // back up once a retrace lands on "../". Use Left (or
                    // Enter) to ascend.
                    if key.code == KeyCode::Enter && !self.browser_confined_at_root(action, &ex) {
                        self.browser_ascend(&mut ex);
                        self.browser_clear_query_on_move(action, &mut ex);
                    }
                    self.overlay = Some(Overlay::Browser(action, ex));
                } else if ex.current().is_dir {
                    // Descend into the directory (handled by the explorer).
                    let target = ex.current().path.clone();
                    let _ = ex.handle(&Event::Key(key));
                    self.browser_clear_query_on_move(action, &mut ex);
                    // If this descent retraces the upward trail, re-select
                    // the next folder down it so a run of Rights unwinds a
                    // run of Lefts exactly. Stepping into any other folder
                    // is a fresh navigation and clears the trail.
                    match self
                        .browser_forward_path
                        .as_ref()
                        .and_then(|trail| child_towards(&target, trail))
                    {
                        Some(next) => {
                            if let Some(idx) = ex.files().iter().position(|f| f.path == next) {
                                ex.set_selected_idx(idx);
                            }
                        }
                        None => self.browser_forward_path = None,
                    }
                    self.overlay = Some(Overlay::Browser(action, ex));
                } else if save_folder {
                    // A file row in a "save to folder" picker: the file itself
                    // can't be the answer (the answer is a folder plus a name),
                    // and Enter here used to do nothing at all. It now means
                    // what Space means -- save into the folder being shown,
                    // under the name in the field -- because a dead key on the
                    // row the user is looking at teaches them the picker is
                    // stuck. Enter on a *folder* row still descends: that is
                    // how you get anywhere.
                    self.browser_commit_current_folder(action, &ex);
                } else if matches!(
                    action,
                    FileAction::OpenWorkspace | FileAction::MoveWorkspaceItemChooseFolder
                ) {
                    // A Workspace root/move destination must be a folder, not a
                    // file, and `Space` is how the current one is confirmed —
                    // so Enter on a file here is a no-op.
                    self.overlay = Some(Overlay::Browser(action, ex));
                } else {
                    // A file is selected — remember its folder so the browser
                    // reopens here next time, then perform the load.
                    self.last_browse_dir = Some(ex.cwd().clone());
                    if action == FileAction::LoadEnv {
                        // Environment picker tracks its own last folder.
                        self.last_env_dir = Some(ex.cwd().clone());
                    }
                    let path = ex.current().path.to_string_lossy().into_owned();
                    self.do_file_action(action, &path);
                    self.save_state();
                }
            }
            // Space saves into the folder on screen, under the name already in
            // the inline field — the decision the picker was opened to confirm.
            // Tab is still there for renaming it first.
            KeyCode::Char(' ') if save_folder => {
                self.browser_commit_current_folder(action, &ex);
            }
            KeyCode::Char(' ') if action == FileAction::OpenWorkspace => {
                // Confirm the CURRENT WORKING DIRECTORY (not necessarily
                // the highlighted child) as the Workspace root — Enter is
                // reserved for descending further into subfolders.
                let root = ex.cwd().clone();
                self.last_browse_dir = Some(root.clone());
                self.confirm_workspace_root(root);
                self.save_state();
            }
            KeyCode::Char(' ') if action == FileAction::MoveWorkspaceItemChooseFolder => {
                // Confirm the CURRENT folder as the move destination, as with
                // `OpenWorkspace` above — the highlighted child may well be the
                // file being moved, so Enter stays "descend into folder".
                let dir = ex.cwd().clone();
                self.overlay = None;
                self.finish_workspace_item_move(dir);
            }
            KeyCode::Char(' ') if action == FileAction::PickReportHeaderFolder => {
                // Confirm the current directory as the report's `# root:`.
                let dir = ex.cwd().clone();
                self.last_browse_dir = Some(dir.clone());
                self.commit_report_header_path(&dir.to_string_lossy());
                self.save_state();
            }
            KeyCode::Char(' ') if action == FileAction::PickReportParamFolder => {
                // Confirm the current directory as the parameter's value.
                let dir = ex.cwd().clone();
                self.last_browse_dir = Some(dir.clone());
                self.commit_report_param_path(&dir.to_string_lossy());
                self.save_state();
            }
            KeyCode::Char(' ') if action == FileAction::PickReportNodeFolder => {
                // Confirm the current directory as the loop's source folder,
                // writing it into the parked `FOR … IN FILES/FOLDERS` node.
                let dir = ex.cwd().clone();
                self.last_browse_dir = Some(dir.clone());
                self.commit_report_node_folder(&dir.to_string_lossy());
                self.save_state();
            }
            KeyCode::Char('r') if ctrl => {
                // Snap back to the folder the browser first opened in —
                // handy after wandering far up/down the tree.
                if let Some(origin) = self.browser_origin_dir.clone()
                    && origin.is_dir()
                {
                    let _ = ex.set_cwd(&origin);
                    self.browser_clear_query_on_move(action, &mut ex);
                }
                self.browser_forward_path = None;
                self.overlay = Some(Overlay::Browser(action, ex));
            }
            KeyCode::Left | KeyCode::Backspace | KeyCode::Char('h') if !ctrl => {
                // Going up a level highlights the folder we just left
                // (rather than "../"), so an accidental Left is undone by
                // Right — instead of descending back into "../" and
                // climbing another level. The workspace-scoped new-report
                // chooser stops at the workspace root: the report must land
                // inside the workspace, so there's nowhere higher to go.
                if !self.browser_confined_at_root(action, &ex) {
                    self.browser_ascend(&mut ex);
                    self.browser_clear_query_on_move(action, &mut ex);
                }
                self.overlay = Some(Overlay::Browser(action, ex));
            }
            _ => {
                // Navigation (j/k, Home/End, Ctrl+h toggle hidden, …). Skipped
                // on an empty list: the explorer's own handlers index it
                // unguarded (`% files.len()`, `files.len() - 1`), so a Down on
                // a filter that matched nothing would panic.
                if !ex.files().is_empty() {
                    let _ = ex.handle(&Event::Key(key));
                }
                self.overlay = Some(Overlay::Browser(action, ex));
            }
        }
    }

    fn new_request_key_handler(&mut self, key: KeyEvent, mut form: Box<NewReq>) {
        // Terminals without the keyboard-enhancement protocol deliver Backspace
        // (and Ctrl+Backspace) as Ctrl+H — `Char('h')`+CONTROL. Left as-is, a
        // text-entry cell's generic `Char(c) => insert(c)` arm types a literal
        // `h` when the user presses Backspace (the reported bug). Normalise it to
        // a plain Backspace up front so every field deletes instead, mirroring
        // the multiline editor's own Ctrl+H handling.
        let key = if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('h') | KeyCode::Char('H'))
        {
            KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE)
        } else {
            key
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let s = Strings::for_language(&self.language);
        // The discard prompt is likewise a modal over the wizard: while it is
        // open every key belongs to it, so a keystroke aimed at the prompt
        // can't also edit the form sitting behind it. It is checked first
        // because it is the outermost layer — Esc only raises it once every
        // dropdown and the extract prompt have already been dismissed.
        if let Some(sel) = form.confirm_discard {
            let choice = match key.code {
                KeyCode::Char('s') | KeyCode::Char('S') => Some(WIZARD_DISCARD_SAVE),
                KeyCode::Char('d') | KeyCode::Char('D') => Some(WIZARD_DISCARD_DISCARD),
                KeyCode::Enter => Some(sel),
                _ => None,
            };
            match choice {
                Some(WIZARD_DISCARD_SAVE) => {
                    // Save behaves exactly as F2 does, refusals included: a
                    // form F2 would reject is not quietly saved just because
                    // the user arrived here via Esc. On refusal the prompt
                    // closes and the wizard stays open on the offending cell.
                    if let Some((field, tab, status)) = form.save_blocker() {
                        self.status = Some(status);
                        form.view_tab = tab;
                        form.focus = field;
                        form.confirm_discard = None;
                        self.overlay = Some(Overlay::NewRequest(form));
                    } else {
                        self.submit_new_request(*form);
                    }
                    return;
                }
                Some(WIZARD_DISCARD_DISCARD) => {
                    // Drop the form: leave the overlay closed and hand focus
                    // back to wherever the wizard was opened from.
                    self.focus = self.wizard_return_focus;
                    return;
                }
                // "Keep editing", by Enter on the third choice.
                Some(_) => form.confirm_discard = None,
                None => match key.code {
                    // All the app's choice popups wrap, and Tab/Shift+Tab walk
                    // the row as well — a row of buttons is a form, and Tab is
                    // how everyone expects to move through one.
                    KeyCode::Left | KeyCode::Char('h') | KeyCode::BackTab => {
                        form.confirm_discard =
                            Some((sel + WIZARD_DISCARD_CHOICES - 1) % WIZARD_DISCARD_CHOICES);
                    }
                    KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
                        form.confirm_discard = Some((sel + 1) % WIZARD_DISCARD_CHOICES);
                    }
                    // Esc backs out of the prompt, not the wizard: the reflex
                    // that opened it must not also answer it, or holding Esc
                    // would discard the form exactly as before.
                    KeyCode::Esc => form.confirm_discard = None,
                    _ => {}
                },
            }
            self.overlay = Some(Overlay::NewRequest(form));
            return;
        }
        // The extract-to-parameter prompt is a modal over the wizard, not
        // another dropdown: while it is open every key belongs to it, so the
        // name being typed can contain anything a variable name can without
        // colliding with the form's own shortcuts.
        if form.extract.is_some() {
            match key.code {
                KeyCode::Esc => form.extract = None,
                KeyCode::Enter => {
                    form.apply_extract();
                }
                KeyCode::Char(c) if !ctrl => {
                    if let Some(p) = form.extract.as_mut() {
                        p.name.insert(c);
                    }
                    form.recheck_extract();
                }
                KeyCode::Backspace => {
                    if let Some(p) = form.extract.as_mut() {
                        p.name.backspace();
                    }
                    form.recheck_extract();
                }
                KeyCode::Left => {
                    if let Some(p) = form.extract.as_mut() {
                        p.name.left();
                    }
                }
                KeyCode::Right => {
                    if let Some(p) = form.extract.as_mut() {
                        p.name.right();
                    }
                }
                _ => {}
            }
            self.overlay = Some(Overlay::NewRequest(form));
            return;
        }
        // Ctrl+P extracts the focused cell's selection — or the whole cell when
        // nothing is selected — into a request parameter. Silently does nothing
        // when there is no text to extract, rather than opening a prompt that
        // could only be cancelled.
        if ctrl && matches!(key.code, KeyCode::Char('p') | KeyCode::Char('P')) {
            form.begin_extract();
            self.overlay = Some(Overlay::NewRequest(form));
            return;
        }
        // Alt+P lays the Body out again. The main view's bare `p` can't be
        // reused here: the Body is a text field, and a printable key that
        // stopped typing would be a worse bug than a less obvious shortcut.
        // Alt is the wizard's established "do something to the form" modifier
        // (Alt+1…0 already move between its sections).
        if alt && matches!(key.code, KeyCode::Char('p') | KeyCode::Char('P')) {
            self.status = Some(form.prettify_body());
            self.overlay = Some(Overlay::NewRequest(form));
            return;
        }
        let prev_focus = form.focus;
        // Remember the last table cell (Headers/Cookies/Queries/Options row or
        // Form-field cell) the user was on, so leaving the multiline Body
        // upward can return to that exact column/row instead of dropping onto
        // the section's "+ Add" row (which loses the column being edited).
        if matches!(form.focus, NewField::Kvd(..) | NewField::FormField(..)) {
            form.last_table_cell = Some(form.focus);
        }
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let submit = key.code == KeyCode::F(2) || (ctrl && key.code == KeyCode::Enter);
        // Arrowing onto an already-populated Key cell keeps the
        // dropdown hidden (see the focus-change handling below) so
        // Down/Up can move between rows instead of getting stuck
        // browsing suggestions. Enter explicitly re-reveals it.
        let reveal_key_dropdown =
            !submit && !ctrl && key.code == KeyCode::Enter && form.key_dropdown_revealable();
        if reveal_key_dropdown {
            form.suggest_hidden = false;
        }
        // Same reveal-on-Enter pattern for the Kind and Content-Type
        // dropdowns: a cell that already holds a value keeps its
        // dropdown hidden so Down/Up can move between rows, but
        // Enter explicitly reopens it for browsing.
        let reveal_kind_dropdown =
            !submit && !ctrl && key.code == KeyCode::Enter && form.kind_dropdown_revealable();
        if reveal_kind_dropdown {
            form.kind_dropdown_hidden = false;
        }
        let reveal_ctype_dropdown =
            !submit && !ctrl && key.code == KeyCode::Enter && form.ctype_dropdown_revealable();
        if reveal_ctype_dropdown {
            form.ctype_dropdown_hidden = false;
        }
        // Enter on an expression cell with nothing half-typed opens the function
        // catalogue. Typing the first letters of a name you already know still
        // works exactly as before; this is for the far commoner case of not
        // knowing what there is to type. Enter rather than Down, because Down
        // is how the rows are moved between and must stay that.
        let open_gen_browse =
            !submit && !ctrl && key.code == KeyCode::Enter && form.gen_browse_openable();
        if open_gen_browse {
            form.gen_browse = true;
            form.suggest_hidden = false;
            form.suggest_hi = Some(0);
        }
        let dropdown = form.key_dropdown();
        let dropdown_open = dropdown.is_some();
        let sug_len = dropdown.as_ref().map(|(_, s)| s.len()).unwrap_or(0);
        let consume_up =
            !ctrl && dropdown_open && key.code == KeyCode::Up && form.suggest_hi.is_some();
        let consume_accept = dropdown_open
            && form.suggest_hi.is_some()
            && matches!(key.code, KeyCode::Enter | KeyCode::Tab);
        let kind_open = form.kind_dropdown_open();
        let ctype_open = form.ctype_dropdown_open();
        let ctype_len = form.ctype_option_count(&s); // +1 for "Auto", filtered by what's typed
        let mut keep = true;
        let mut do_submit = false;
        let mut typed_in_key = false;
        let mut typed_in_ctype = false;

        if key.code == KeyCode::Esc {
            if dropdown_open {
                // Dismiss the suggestion dropdown but keep the form open.
                form.suggest_hidden = true;
                form.suggest_hi = None;
                form.gen_browse = false;
            } else if kind_open {
                form.kind_dropdown_hidden = true;
            } else if ctype_open {
                form.ctype_dropdown_hidden = true;
                form.ctype_hi = None;
            } else if form.is_dirty() && !self.discard_request_edits_on_esc {
                // Esc used to throw the whole form away on one keypress, with
                // no way back — the wizard has no autosave and F2 is the only
                // thing that persists. Ask first, but only when there is
                // something to lose: prompting on an untouched form would make
                // Esc feel broken and train the user to dismiss the prompt
                // without reading it.
                //
                // Settings → Preferences can put the old behaviour back, for
                // the users who close far more forms than they lose work in
                // and had learned Esc as "close this".
                form.confirm_discard = Some(WIZARD_DISCARD_DEFAULT);
            } else {
                keep = false; // nothing typed — cancel the whole form
            }
        } else if submit {
            // Keep the wizard open and point at the offending cell rather than
            // closing on a form that can't be saved — see `save_blocker` for
            // what counts and why.
            if let Some((field, tab, status)) = form.save_blocker() {
                self.status = Some(status);
                form.view_tab = tab;
                form.focus = field;
            } else {
                do_submit = true;
                keep = false;
            }
        } else if open_gen_browse
            || reveal_key_dropdown
            || reveal_kind_dropdown
            || reveal_ctype_dropdown
        {
            // The dropdown was just revealed above; stay put so the
            // user can browse it with Down/Up instead of also
            // advancing focus like a normal Enter would.
        } else if !ctrl && dropdown_open && key.code == KeyCode::Down {
            let last = sug_len - 1;
            form.suggest_hi = Some(match form.suggest_hi {
                None => 0,
                Some(k) => (k + 1).min(last),
            });
        } else if consume_up {
            form.suggest_hi = match form.suggest_hi {
                Some(0) | None => None,
                Some(k) => Some(k - 1),
            };
        } else if consume_accept {
            if let Some((_, sugs)) = dropdown.as_ref() {
                let k = form.suggest_hi.unwrap_or(0).min(sugs.len() - 1);
                let name = sugs[k];
                form.accept_suggestion(name);
            }
            // Accepting a header name finishes the cell, so focus moves on.
            // Accepting a function does not: what went in is `sha256()` with
            // the caret between the brackets, and the argument still has to be
            // typed — leaving the cell would abandon the call half-written, in
            // a row the block then reports as a fault.
            if !matches!(form.focus, NewField::Computed(_, CapCol::Expr)) {
                form.focus_next(true, true);
            }
        } else if !ctrl && kind_open && matches!(key.code, KeyCode::Up | KeyCode::Down) {
            // Step through Text → File → Base64 File (Down) or the
            // reverse (Up), clamped at the ends like a small list.
            if let NewField::FormField(i, FormCol::Kind) = form.focus
                && let Some(row) = form.form_fields.get_mut(i)
            {
                row.kind = if key.code == KeyCode::Down {
                    match row.kind {
                        FormFieldKind::Text => FormFieldKind::File,
                        FormFieldKind::File => FormFieldKind::Base64File,
                        FormFieldKind::Base64File => FormFieldKind::Base64File,
                    }
                } else {
                    match row.kind {
                        FormFieldKind::Base64File => FormFieldKind::File,
                        FormFieldKind::File => FormFieldKind::Text,
                        FormFieldKind::Text => FormFieldKind::Text,
                    }
                };
            }
        } else if kind_open && key.code == KeyCode::Enter {
            if let NewField::FormField(i, _) = form.focus
                && let Some(row) = form.form_fields.get_mut(i)
            {
                if row.kind == FormFieldKind::Base64File {
                    row.ctype = Editor::new("", false);
                    // Auto-infer the content type from the picked file's
                    // extension and set the dropdown to it; the user can
                    // still override it afterwards.
                    let inferred = infer_content_type(&row.value.text()).unwrap_or("");

                    if !inferred.is_empty() {
                        let prefix_default = format!("data:{inferred};base64,");
                        row.base64_prefix = Editor::new(&prefix_default, false);
                    }
                } else {
                    row.base64_prefix = Editor::new("", false);
                }
            }

            // Enter just confirms the picked Type and closes the
            // dropdown — focus stays on the Kind cell since the
            // dropdown arrows can't accidentally steal it back.
            form.kind_dropdown_hidden = true;
        } else if kind_open && key.code == KeyCode::Tab {
            form.kind_dropdown_hidden = true;
            form.focus_next(true, true);
        } else if !ctrl && ctype_open && key.code == KeyCode::Down {
            let last = ctype_len - 1;
            form.ctype_hi = Some(match form.ctype_selected_index(&s) {
                None => 0,
                Some(k) => (k + 1).min(last),
            });
        } else if !ctrl && ctype_open && key.code == KeyCode::Up {
            form.ctype_hi = match form.ctype_selected_index(&s) {
                Some(0) | None => None,
                Some(k) => Some(k - 1),
            };
        } else if ctype_open
            && form.ctype_hi.is_some()
            && matches!(key.code, KeyCode::Enter | KeyCode::Tab)
        {
            form.accept_content_type(&s);
            form.focus_next(true, true);
        } else if !ctrl
            && key.code == KeyCode::Enter
            && let NewField::FormField(i, FormCol::Value) = form.focus
            && form
                .form_fields
                .get(i)
                .map(|r| r.kind)
                .is_some_and(|v| v.is_multipart())
        {
            // Enter on a `File`/`Base64File`-kind Form row's Value
            // cell opens the file picker too, not just Ctrl+F — it's
            // the more discoverable of the two.
            self.parked_wizard = Some(form);
            self.open_browser(FileAction::PickFormFile(i));
            return;
        } else if ctrl && key.code == KeyCode::Char('f') {
            // Ctrl+F opens a file picker for the focused Form row's
            // Value cell (only meaningful for `File`/`Base64File`
            // rows, which both point at a file).
            if let NewField::FormField(i, FormCol::Value) = form.focus
                && form
                    .form_fields
                    .get(i)
                    .map(|r| r.kind)
                    .is_some_and(|v| v.is_multipart())
            {
                self.parked_wizard = Some(form);
                self.open_browser(FileAction::PickFormFile(i));
                return;
            }
        } else if key.code == KeyCode::Tab {
            form.focus_next(true, true);
        } else if key.code == KeyCode::BackTab {
            form.focus_next(false, true);
        } else if key.code == KeyCode::PageDown {
            form.cycle_view_tab(true);
        } else if key.code == KeyCode::PageUp {
            form.cycle_view_tab(false);
        } else if !ctrl
            && !alt
            && matches!(key.code, KeyCode::Char('[') | KeyCode::Char(']'))
            && !form.focus_is_text_entry()
        {
            // `[` / `]` cycle the section-view tab too, mirroring the
            // main view's tab keys (an easier-to-reach alias for
            // PageUp/PageDown). Only active when focus isn't on a
            // text-entry cell, so the brackets can still be typed into
            // URLs, JSON bodies, header/cookie/form values, etc.
            form.cycle_view_tab(key.code == KeyCode::Char(']'));
        } else if ctrl && matches!(key.code, KeyCode::Char('z') | KeyCode::Char('Z')) {
            // Ctrl+Z undoes within the focused text cell, Ctrl+Shift+Z redoes —
            // the same binding the report editor and the main view's text panes
            // use, and the one every text field anywhere has. The wizard's
            // fields bound neither, which mattered most where an edit isn't
            // something the user typed one character at a time: accepting a
            // function suggestion rewrites the cell in one go, and without undo
            // there was no way back to what was being typed.
            //
            // Per-cell, because that is where the history lives: each cell is
            // its own [`Editor`] with its own stack, so this undoes the field
            // you are in and never reaches into one you have left.
            if let Some(ed) = form.active_editor() {
                if shift {
                    ed.redo();
                } else {
                    ed.undo();
                }
            }
        } else if ctrl && key.code == KeyCode::Char('d') {
            // Delete the focused Header/Cookie/Form/Assert/Capture row;
            // focus moves to the row sliding into its place, or the
            // section's "+ Add …" row once it's empty.
            form.delete_focused_row();
        } else if ctrl && key.code == KeyCode::Char('e') {
            // Toggle the focused row's enabled flag in place — focus
            // stays on whichever cell the user was editing instead
            // of jumping to the checkbox, so this can be pressed
            // mid-edit without derailing where they were typing.
            form.toggle_focused_enabled();
        } else if ctrl && matches!(key.code, KeyCode::Up | KeyCode::Down) {
            // Ctrl+Arrow jumps straight to the next/previous section,
            // skipping the rest of the current section's rows/columns.
            form.focus = if key.code == KeyCode::Down {
                form.jump_forward()
            } else {
                form.jump_backward()
            };
        } else if alt && let KeyCode::Char(c @ ('1'..='9' | '0')) = key.code {
            // Alt+1..9 then Alt+0 jumps directly to a section by number
            // (Headers/Cookies/Queries/Options/Form/Body/Asserts/Captures/
            // Reports/Computed), regardless of the current section-view tab — a
            // direct-jump complement to Ctrl+Up/Down's sequential one. Alt
            // (not Ctrl) because Ctrl+<digit> has no standard control-code
            // encoding and most terminals only report it with a
            // modifier when the Kitty keyboard protocol is active;
            // Alt is sent as a plain ESC-prefix almost everywhere, so
            // it works without any special terminal support.
            let tab = match c {
                '1' => WizardTab::Headers,
                '2' => WizardTab::Cookies,
                '3' => WizardTab::Queries,
                '4' => WizardTab::Options,
                '5' => WizardTab::Form,
                '6' => WizardTab::Body,
                '7' => WizardTab::Asserts,
                '8' => WizardTab::Captures,
                '9' => WizardTab::Reports,
                _ => WizardTab::Computed, // '0'
            };
            form.focus = form.first_field_of(tab);
        } else if ctrl && shift && matches!(key.code, KeyCode::Left | KeyCode::Right) {
            // Reorder the active section-view tab, mirroring how
            // collection tabs are reordered.
            form.move_view_tab(key.code == KeyCode::Right);
        } else {
            match form.focus {
                // The section-view tab bar. `[`/`]` already reach here (the bar
                // isn't a text cell), and Left/Right do the same thing so the
                // bar behaves like every other cycler in the form. Down or
                // Enter drops into the section the bar is showing.
                NewField::TabBar => match key.code {
                    KeyCode::Left | KeyCode::Char('h') => form.cycle_view_tab(false),
                    KeyCode::Right | KeyCode::Char('l') => form.cycle_view_tab(true),
                    KeyCode::Down | KeyCode::Enter => {
                        form.focus = form.first_field_of(form.view_tab);
                    }
                    KeyCode::Up => form.focus_next(false, true),
                    _ => {}
                },
                NewField::Method => match key.code {
                    KeyCode::Left | KeyCode::Char('h') => {
                        form.method_idx = (form.method_idx + METHODS.len() - 1) % METHODS.len();
                    }
                    KeyCode::Right | KeyCode::Char('l') | KeyCode::Char(' ') => {
                        form.method_idx = (form.method_idx + 1) % METHODS.len();
                    }
                    KeyCode::Down => form.focus_next(true, true),
                    KeyCode::Up => form.focus_next(false, true),
                    _ => {}
                },
                NewField::Target => match key.code {
                    KeyCode::Left | KeyCode::Char('h') => {
                        let n = form.target_names.len().max(1);
                        form.target_idx = (form.target_idx + n - 1) % n;
                    }
                    KeyCode::Right | KeyCode::Char('l') | KeyCode::Char(' ') => {
                        let n = form.target_names.len().max(1);
                        form.target_idx = (form.target_idx + 1) % n;
                    }
                    KeyCode::Down => form.focus_next(true, true),
                    KeyCode::Up => form.focus_next(false, true),
                    _ => {}
                },
                NewField::AddKvd(kind) => match key.code {
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        form.kvd_mut(kind).push(HeaderRow::new());
                        form.focus = kind.field(form.kvd(kind).len() - 1, HdrCol::Key);
                    }
                    KeyCode::Down => form.focus_next(true, true),
                    KeyCode::Up => form.focus_next(false, true),
                    _ => {}
                },
                NewField::Kvd(kind, i, col) => form.handle_kvd_key(kind, i, col, &key),
                NewField::AddFormField => match key.code {
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        form.form_fields.push(FormRow::new());
                        form.focus = NewField::FormField(form.form_fields.len() - 1, FormCol::Key);
                    }
                    KeyCode::Down => form.focus_next(true, true),
                    KeyCode::Up => form.focus_next(false, true),
                    _ => {}
                },
                NewField::FormField(i, col) => match key.code {
                    KeyCode::Up => {
                        form.focus = if i > 0 {
                            let mut target_col = col;

                            // If the target field is one that the new row doesn't have then
                            // set focus to a field it does have
                            if form.form_fields[i - 1].kind == FormFieldKind::Base64File
                                && col == FormCol::Ctype
                            {
                                target_col = FormCol::Prefix;
                            } else if form.form_fields[i - 1].kind != FormFieldKind::Base64File
                                && col == FormCol::Prefix
                            {
                                target_col = FormCol::Ctype;
                            }

                            NewField::FormField(i - 1, target_col)
                        } else {
                            form.up_into_kvd(KvdKind::Options)
                        };
                    }
                    KeyCode::Down => {
                        form.focus = if i + 1 < form.form_fields.len() {
                            let mut target_col = col;

                            // If the target field is one that the new row doesn't have then
                            // set focus to a field it does have
                            if form.form_fields[i + 1].kind == FormFieldKind::Base64File
                                && col == FormCol::Ctype
                            {
                                target_col = FormCol::Prefix;
                            } else if form.form_fields[i + 1].kind != FormFieldKind::Base64File
                                && col == FormCol::Prefix
                            {
                                target_col = FormCol::Ctype;
                            }
                            NewField::FormField(i + 1, target_col)
                        } else {
                            NewField::AddFormField
                        };
                    }
                    KeyCode::Left => {
                        let at_start = form.form_fields[i]
                            .cell_mut(col)
                            .map(|ed| ed.col == 0)
                            .unwrap_or(true);
                        if !at_start {
                            if let Some(ed) = form.form_fields[i].cell_mut(col) {
                                if ctrl {
                                    ed.home();
                                } else {
                                    ed.left();
                                }
                            }
                        } else if let Some(prev) = form.prev_form_col(i, col) {
                            if let Some(ed) = form.form_fields[i].cell_mut(prev) {
                                ed.end();
                            }
                            // Move straight to the adjacent column (which
                            // includes the Enabled checkbox), rather than
                            // through `focus_next`, whose Tab ordering skips
                            // Enabled and would leak out of the row entirely.
                            form.focus = NewField::FormField(i, prev);
                        }
                    }
                    KeyCode::Right => {
                        let at_end = form.form_fields[i]
                            .cell_mut(col)
                            .map(|ed| ed.col >= ed.line_len(ed.row))
                            .unwrap_or(true);
                        if !at_end {
                            if let Some(ed) = form.form_fields[i].cell_mut(col) {
                                if ctrl {
                                    ed.end();
                                } else {
                                    ed.right();
                                }
                            }
                        } else if let Some(next) = form.next_form_col(i, col) {
                            if let Some(ed) = form.form_fields[i].cell_mut(next) {
                                ed.home();
                            }
                            form.focus = NewField::FormField(i, next);
                        }
                    }
                    KeyCode::Enter => form.focus_next(true, true),
                    KeyCode::Char(' ') if col == FormCol::Enabled => {
                        if let Some(row) = form.form_fields.get_mut(i) {
                            row.enabled = !row.enabled;
                        }
                    }
                    _ => {
                        if let Some(ed) = form.form_fields[i].cell_mut(col) {
                            match key.code {
                                KeyCode::Char(ch) => ed.insert(ch),
                                KeyCode::Backspace => ed.backspace(),
                                KeyCode::Home => ed.home(),
                                KeyCode::End => ed.end(),
                                _ => {}
                            }
                        }
                    }
                },
                NewField::AddAssert => match key.code {
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        form.asserts.push(AssertRow::new());
                        form.focus = NewField::Assert(form.asserts.len() - 1);
                    }
                    KeyCode::Down => form.focus_next(true, true),
                    KeyCode::Up => form.focus_next(false, true),
                    _ => {}
                },
                NewField::Assert(i) => match key.code {
                    KeyCode::Up => {
                        form.focus = if i > 0 {
                            NewField::Assert(i - 1)
                        } else {
                            NewField::Body
                        };
                    }
                    KeyCode::Down => {
                        form.focus = if i + 1 < form.asserts.len() {
                            NewField::Assert(i + 1)
                        } else {
                            NewField::AddAssert
                        };
                    }
                    KeyCode::Enter => form.focus_next(true, true),
                    KeyCode::Char(ch) => {
                        if let Some(row) = form.asserts.get_mut(i) {
                            row.expr.insert(ch);
                        }
                    }
                    KeyCode::Backspace => {
                        if let Some(row) = form.asserts.get_mut(i) {
                            row.expr.backspace();
                        }
                    }
                    KeyCode::Left => {
                        if let Some(row) = form.asserts.get_mut(i) {
                            if ctrl {
                                row.expr.home();
                            } else {
                                row.expr.left();
                            }
                        }
                    }
                    KeyCode::Right => {
                        if let Some(row) = form.asserts.get_mut(i) {
                            if ctrl {
                                row.expr.end();
                            } else {
                                row.expr.right();
                            }
                        }
                    }
                    KeyCode::Home => {
                        if let Some(row) = form.asserts.get_mut(i) {
                            row.expr.home();
                        }
                    }
                    KeyCode::End => {
                        if let Some(row) = form.asserts.get_mut(i) {
                            row.expr.end();
                        }
                    }
                    _ => {}
                },
                NewField::AddCapture => match key.code {
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        form.captures.push(CaptureRow::new());
                        form.focus = NewField::Capture(form.captures.len() - 1, CapCol::Name);
                    }
                    KeyCode::Down => form.focus_next(true, true),
                    KeyCode::Up => form.focus_next(false, true),
                    _ => {}
                },
                NewField::Capture(i, col) => match key.code {
                    KeyCode::Up => {
                        form.focus = if i > 0 {
                            NewField::Capture(i - 1, col)
                        } else {
                            form.up_into_asserts()
                        };
                    }
                    KeyCode::Down => {
                        form.focus = if i + 1 < form.captures.len() {
                            NewField::Capture(i + 1, col)
                        } else {
                            NewField::AddCapture
                        };
                    }
                    KeyCode::Left => {
                        let at_start = form.captures[i].cell_mut(col).col == 0;
                        if !at_start {
                            if ctrl {
                                form.captures[i].cell_mut(col).home();
                            } else {
                                form.captures[i].cell_mut(col).left();
                            }
                        } else if let Some(prev) = form.prev_cap_col(col) {
                            form.captures[i].cell_mut(prev).end();
                            form.focus = NewField::Capture(i, prev);
                        }
                    }
                    KeyCode::Right => {
                        let ed = form.captures[i].cell_mut(col);
                        let at_end = ed.col >= ed.line_len(ed.row);
                        if !at_end {
                            if ctrl {
                                form.captures[i].cell_mut(col).end();
                            } else {
                                form.captures[i].cell_mut(col).right();
                            }
                        } else if let Some(next) = form.next_cap_col(col) {
                            form.captures[i].cell_mut(next).home();
                            form.focus = NewField::Capture(i, next);
                        }
                    }
                    KeyCode::Enter => form.focus_next(true, true),
                    KeyCode::Char(ch) => form.captures[i].cell_mut(col).insert(ch),
                    KeyCode::Backspace => form.captures[i].cell_mut(col).backspace(),
                    KeyCode::Home => form.captures[i].cell_mut(col).home(),
                    KeyCode::End => form.captures[i].cell_mut(col).end(),
                    _ => {}
                },
                NewField::AddReport => match key.code {
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        form.reports.push(ReportRow::new());
                        form.focus = NewField::Report(form.reports.len() - 1, CapCol::Name);
                    }
                    KeyCode::Down => form.focus_next(true, true),
                    KeyCode::Up => form.focus_next(false, true),
                    _ => {}
                },
                NewField::Report(i, col) => match key.code {
                    KeyCode::Up => {
                        form.focus = if i > 0 {
                            NewField::Report(i - 1, col)
                        } else {
                            form.up_into_captures()
                        };
                    }
                    KeyCode::Down => {
                        form.focus = if i + 1 < form.reports.len() {
                            NewField::Report(i + 1, col)
                        } else {
                            NewField::AddReport
                        };
                    }
                    KeyCode::Left => {
                        let at_start = form.reports[i].cell_mut(col).col == 0;
                        if !at_start {
                            if ctrl {
                                form.reports[i].cell_mut(col).home();
                            } else {
                                form.reports[i].cell_mut(col).left();
                            }
                        } else if let Some(prev) = form.prev_cap_col(col) {
                            form.reports[i].cell_mut(prev).end();
                            form.focus = NewField::Report(i, prev);
                        }
                    }
                    KeyCode::Right => {
                        let ed = form.reports[i].cell_mut(col);
                        let at_end = ed.col >= ed.line_len(ed.row);
                        if !at_end {
                            if ctrl {
                                form.reports[i].cell_mut(col).end();
                            } else {
                                form.reports[i].cell_mut(col).right();
                            }
                        } else if let Some(next) = form.next_cap_col(col) {
                            form.reports[i].cell_mut(next).home();
                            form.focus = NewField::Report(i, next);
                        }
                    }
                    KeyCode::Enter => form.focus_next(true, true),
                    KeyCode::Char(ch) => form.reports[i].cell_mut(col).insert(ch),
                    KeyCode::Backspace => form.reports[i].cell_mut(col).backspace(),
                    KeyCode::Home => form.reports[i].cell_mut(col).home(),
                    KeyCode::End => form.reports[i].cell_mut(col).end(),
                    _ => {}
                },
                NewField::AddComputed => match key.code {
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        form.generators.push(ReportRow::new());
                        form.focus = NewField::Computed(form.generators.len() - 1, CapCol::Name);
                    }
                    KeyCode::Down => form.focus_next(true, true),
                    KeyCode::Up => form.focus_next(false, true),
                    _ => {}
                },
                NewField::Computed(i, col) => match key.code {
                    KeyCode::Up => {
                        form.focus = if i > 0 {
                            NewField::Computed(i - 1, col)
                        } else {
                            form.up_into_reports()
                        };
                    }
                    KeyCode::Down => {
                        form.focus = if i + 1 < form.generators.len() {
                            NewField::Computed(i + 1, col)
                        } else {
                            NewField::AddComputed
                        };
                    }
                    KeyCode::Left => {
                        let at_start = form.generators[i].cell_mut(col).col == 0;
                        if !at_start {
                            if ctrl {
                                form.generators[i].cell_mut(col).home();
                            } else {
                                form.generators[i].cell_mut(col).left();
                            }
                        } else if let Some(prev) = form.prev_cap_col(col) {
                            form.generators[i].cell_mut(prev).end();
                            form.focus = NewField::Computed(i, prev);
                        }
                    }
                    KeyCode::Right => {
                        let ed = form.generators[i].cell_mut(col);
                        let at_end = ed.col >= ed.line_len(ed.row);
                        if !at_end {
                            if ctrl {
                                form.generators[i].cell_mut(col).end();
                            } else {
                                form.generators[i].cell_mut(col).right();
                            }
                        } else if let Some(next) = form.next_cap_col(col) {
                            form.generators[i].cell_mut(next).home();
                            form.focus = NewField::Computed(i, next);
                        }
                    }
                    KeyCode::Enter => form.focus_next(true, true),
                    KeyCode::Char(ch) => form.generators[i].cell_mut(col).insert(ch),
                    KeyCode::Backspace => form.generators[i].cell_mut(col).backspace(),
                    KeyCode::Home => form.generators[i].cell_mut(col).home(),
                    KeyCode::End => form.generators[i].cell_mut(col).end(),
                    _ => {}
                },
                _ => {
                    // Ghost Base URL: Right arrow on an empty URL field commits it.
                    if form.focus == NewField::Url
                        && key.code == KeyCode::Right
                        && form.url.text().is_empty()
                        && !form.base_url.is_empty()
                    {
                        form.url = Editor::new(&form.base_url, false);
                    } else if matches!(key.code, KeyCode::Up | KeyCode::Down) {
                        // Up/Down move between form sections. In the
                        // multiline Body they move the cursor within the
                        // text first, only leaving at the top/bottom edge.
                        let down = key.code == KeyCode::Down;
                        let leave = match form.active_editor() {
                            Some(ed) if ed.multiline => {
                                if down {
                                    if ed.row + 1 >= ed.lines.len() {
                                        true
                                    } else {
                                        ed.down();
                                        false
                                    }
                                } else if ed.row == 0 {
                                    true
                                } else {
                                    ed.up();
                                    false
                                }
                            }
                            _ => true, // single-line fields always move sections
                        };
                        if leave {
                            // Arrowing up out of the multiline Body returns to
                            // the last table cell the user was editing (its
                            // exact column/row) rather than the section's
                            // "+ Add" row; other cases fall back to normal
                            // section navigation.
                            if !down
                                && form.focus == NewField::Body
                                && let Some(cell) = form.valid_last_table_cell()
                            {
                                form.focus = cell;
                            } else {
                                form.focus_next(down, true);
                            }
                        }
                    } else if let Some(ed) = form.active_editor() {
                        let single = !ed.multiline;
                        // Shift+←/→ selects, in the free-text fields only: the
                        // URL and the Body are where *part* of the value varies
                        // and so where "extract to parameter" needs to be told
                        // which part. A table cell holds one value, so there is
                        // nothing to narrow and its own ←/→ keep stepping
                        // between cells at the edges.
                        if matches!(key.code, KeyCode::Left | KeyCode::Right) {
                            ed.set_selecting(shift);
                        } else {
                            ed.clear_selection();
                        }
                        match key.code {
                            KeyCode::Enter if single => {}
                            KeyCode::Enter => ed.newline(),
                            KeyCode::Char(ch) => ed.insert(ch),
                            KeyCode::Backspace => ed.backspace(),
                            KeyCode::Left => ed.left(),
                            KeyCode::Right => ed.right(),
                            KeyCode::Home => ed.home(),
                            KeyCode::End => ed.end(),
                            _ => {}
                        }
                        if single && key.code == KeyCode::Enter {
                            form.focus_next(true, true);
                        }
                    }
                }
            }
            // Typing in the Key cell (re)opens the dropdown for the new text.
            // The Computed expression cell shares the same suggestion machinery
            // (its function menu), so typing there must re-offer the matches
            // too — including after Esc has dismissed the list, which is what
            // makes continuing to type bring it back rather than trapping the
            // user until they leave the cell and return.
            if matches!(form.focus, NewField::Kvd(KvdKind::Header, _, HdrCol::Key))
                && matches!(key.code, KeyCode::Char(_) | KeyCode::Backspace)
            {
                typed_in_key = true;
            }
            if matches!(form.focus, NewField::Computed(_, CapCol::Expr))
                && matches!(key.code, KeyCode::Char(_) | KeyCode::Backspace)
            {
                typed_in_key = true;
            }
            // Same for a File-kind row's Content-Type cell: typing
            // re-filters (and re-reveals, if a prior Enter/landing
            // had hidden it) the MIME-type dropdown for the new text.
            if let NewField::FormField(i, FormCol::Ctype) = form.focus
                && form.form_fields.get(i).map(|r| r.kind) == Some(FormFieldKind::File)
                && matches!(key.code, KeyCode::Char(_) | KeyCode::Backspace)
            {
                typed_in_ctype = true;
            }
        }

        if do_submit {
            self.submit_new_request(*form);
        } else if keep {
            // Confine navigation to the active section tab: normal
            // dispatch above may have moved focus into a different
            // section (e.g. Tab off the last row, or Enter on a row's
            // last cell) which would be invisible while a single
            // section tab is showing. Snap back within the section
            // instead, wrapping to its first/last field depending on
            // which direction the key was moving.
            if form.view_tab != WizardTab::All
                && matches!(
                    key.code,
                    KeyCode::Tab | KeyCode::BackTab | KeyCode::Up | KeyCode::Down | KeyCode::Enter
                )
                && form.focus.wizard_section() != Some(form.view_tab)
            {
                let forward = matches!(key.code, KeyCode::Tab | KeyCode::Down | KeyCode::Enter);
                form.focus = if forward {
                    form.first_field_of(form.view_tab)
                } else {
                    form.view_tab.last_field()
                };
            }
            // Leaving a cell ends its undo run: coming back to it and typing
            // again is a second step, and one Ctrl+Z should take back only
            // what was just typed rather than everything the cell ever held.
            if form.focus != prev_focus
                && let Some(ed) = form.editor_at(prev_focus)
            {
                ed.end_run();
            }
            if typed_in_key {
                form.suggest_hi = None;
                form.suggest_hidden = false;
            } else if form.focus != prev_focus {
                // Moving to a different field resets the highlight, but
                // only auto-*shows* the dropdown when landing on an
                // empty Key cell (e.g. a freshly added header row).
                // Arrowing onto a Key cell — or a Computed expression cell —
                // that already has text must not immediately trap Down/Up in
                // the dropdown; Enter can still reveal it explicitly
                // (`reveal_key_dropdown`). This mirrors the mouse-focus path in
                // `focus_new_request_field`.
                form.suggest_hi = None;
                let landed_on_populated_key = matches!(form.focus, NewField::Kvd(KvdKind::Header, i, HdrCol::Key)
                            if form.headers.get(i).is_some_and(|r| !r.key.text().is_empty()))
                    || matches!(form.focus, NewField::Computed(i, CapCol::Expr)
                            if form.generators.get(i).is_some_and(|r| !r.expr.text().is_empty()));
                form.suggest_hidden = landed_on_populated_key;
                form.gen_browse = false;
            }
            if form.focus != prev_focus {
                // Moving onto (or off of) the Kind cell resets its
                // dropdown, but it never auto-*shows*: a Kind cell
                // always has Text/File already picked (defaults to
                // Text on a fresh row), so landing on it always
                // leaves the dropdown hidden; Enter can still reveal
                // it explicitly (`reveal_kind_dropdown`).
                let landed_on_kind = matches!(form.focus, NewField::FormField(i, FormCol::Kind)
                            if form.form_fields.get(i).is_some());
                form.kind_dropdown_hidden = landed_on_kind;
            }
            if form.focus != prev_focus {
                // Moving onto (or off of) a File-kind Content-Type
                // cell resets its dropdown the same way: hidden if
                // the cell already has an override typed in, shown
                // for a fresh, empty cell.
                form.ctype_hi = None;
                let landed_on_populated_ctype = matches!(form.focus, NewField::FormField(i, FormCol::Ctype)
                            if form.form_fields.get(i).is_some_and(|r| !r.ctype.text().is_empty()));
                form.ctype_dropdown_hidden = landed_on_populated_ctype;
            } else if typed_in_ctype {
                // Typing on the same, already-focused Ctype cell:
                // reset the highlight and make sure the (now
                // re-filtered) dropdown is visible, even if it had
                // been hidden by a prior accept/landing.
                form.ctype_hi = None;
                form.ctype_dropdown_hidden = false;
            }
            self.overlay = Some(Overlay::NewRequest(form));
        } else {
            // The form was cancelled (Esc) — it stays closed; return focus to
            // wherever the wizard was launched from (normally the Requests
            // list) instead of leaving it stranded on the Main panel, which
            // Enter-to-edit had moved it to when opening the wizard.
            self.focus = self.wizard_return_focus;
        }
    }

    /// Walk the file browser up one level, re-selecting the folder we just
    /// left (so an accidental step up is undone by stepping straight back in)
    /// and anchoring the retrace trail on the first step of an upward walk.
    /// No-op at the filesystem root, where there is nowhere further up to go.
    fn browser_ascend(&mut self, ex: &mut FileExplorer) {
        let here = ex.cwd().clone();
        if here.parent().is_some() {
            // The first step of a walk anchors the deepest folder as the trail
            // to retrace; later steps keep it (we're still climbing the chain).
            if self.browser_forward_path.is_none() {
                self.browser_forward_path = Some(here.clone());
            }
            let _ = ex.set_working_file(&here);
        }
    }
}

/// The direct child of `ancestor` that lies on the path down to `descendant`,
/// or `None` when `ancestor` is not a strict prefix of `descendant` (including
/// when they are equal). Used by the file browser to retrace an upward walk:
/// e.g. `child_towards("/a/b", "/a/b/c/d")` is `Some("/a/b/c")`.
fn child_towards(ancestor: &Path, descendant: &Path) -> Option<PathBuf> {
    let rest = descendant.strip_prefix(ancestor).ok()?;
    let first = rest.components().next()?;
    Some(ancestor.join(first))
}

/// Whether `Space` confirms the current directory for this action, rather than
/// being an ordinary character. The folder pickers have no filename to type, so
/// they took `Space` as "choose this folder"; type-to-filter must therefore
/// leave it alone in exactly these three, and only these three.
fn browser_confirms_on_space(action: FileAction) -> bool {
    // A "save to folder" picker confirms on Space too, with the name already
    // sitting in its inline field. That field is seeded with the name the
    // caller wanted in the first place, so the common case -- "yes, here,
    // called that" -- was three keystrokes (Tab, Enter, and the Tab back if
    // you'd changed your mind) for a decision the user had already made.
    action.is_save_to_folder() || {
        matches!(
            action,
            FileAction::OpenWorkspace
                | FileAction::MoveWorkspaceItemChooseFolder
                | FileAction::PickReportNodeFolder
                | FileAction::PickReportHeaderFolder
                | FileAction::PickReportParamFolder
        )
    }
}

/// Whether the local load browser filters by extension for this action. The
/// three "open an existing X" pickers hide files that can't be that X; the
/// save-to-folder and folder-pick actions don't (they list everything). See
/// [`browser_keep_file`].
fn browser_filters_by_ext(action: FileAction) -> bool {
    matches!(
        action,
        FileAction::OpenCollection
            | FileAction::ImportPostmanFile
            | FileAction::LoadEnv
            | FileAction::OpenReport
    )
}

/// Whether `file` should show in the load browser for `action` when the
/// extension filter is on: directories always pass (so you can navigate into
/// them), files must match the action's extension set. Mirrors the git
/// picker's sets in [`crate::tui::remote::relevant_files`].
fn browser_keep_file(action: FileAction, file: &ExplorerFile) -> bool {
    if file.is_dir {
        return true;
    }
    let path = &file.path;
    let ext = path.extension().and_then(|e| e.to_str());
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    match action {
        FileAction::OpenCollection => {
            matches!(ext, Some(e) if e.eq_ignore_ascii_case("hurl") || e.eq_ignore_ascii_case("json"))
        }
        // Postman writes both kinds of export as `.json`; which one this is is
        // read off the content once it is chosen.
        FileAction::ImportPostmanFile => {
            matches!(ext, Some(e) if e.eq_ignore_ascii_case("json"))
        }
        FileAction::LoadEnv => {
            matches!(ext, Some(e) if e.eq_ignore_ascii_case("vars")
                || e.eq_ignore_ascii_case("env")
                // Postman exports an environment as JSON; the content check on
                // load rejects a `.json` that turns out to be something else.
                || e.eq_ignore_ascii_case("json"))
                || name.eq_ignore_ascii_case(".env")
                || name.to_ascii_lowercase().starts_with(".env.")
        }
        FileAction::OpenReport => matches!(ext, Some(e) if e.eq_ignore_ascii_case("trail")),
        // Not a filtered action — everything shows.
        _ => true,
    }
}

/// Apply a horizontal-scroll `delta` to `current`, clamped to `[0, max]` where
/// `max` stops scrolling once the end of a `text_len`-char string is visible in
/// `content_w` columns (one column is reserved for the `‹` scrolled-off marker).
fn clamp_hscroll(current: u16, delta: i32, text_len: usize, content_w: u16) -> u16 {
    let max = text_len.saturating_sub((content_w as usize).saturating_sub(1)) as i32;
    (current as i32 + delta).clamp(0, max) as u16
}
