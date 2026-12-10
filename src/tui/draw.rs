use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Clear, List, ListItem, ListState, Paragraph, WidgetRef, Wrap,
};

use crate::collection::{Collection, WsRow};
use crate::environment::ValueSource;
use crate::hurl::RunStatus;
use crate::i18n::Strings;
use crate::request;
use crate::tree;

use super::app::*;
use super::editor::*;
use super::git_save::*;
use super::listscroll::ListScroll;
use super::new_request::*;
use super::postman::*;
use super::remote::*;
use super::theme::*;
use std::sync::Arc;
use tui_panel_select::WrapMarker;
use tui_panel_select::wrapcache::TextPos;

/// Marks a collection/environment title as loaded from git — shown before the
/// name whenever `Collection::git_origin` / `env_git_origin` is set.
pub(crate) const GIT_ICON: &str = "\u{2387}";
/// Marks an Environments panel row as coming from the open Workspace folder,
/// as opposed to an environment loaded from anywhere else. Deliberately a
/// single-cell BMP glyph (⌂) rather than a folder emoji: several terminals
/// render emoji with double-cell width even without a variation selector,
/// which visually overlaps the very next character.
pub(crate) const WORKSPACE_ICON: &str = "\u{2302}";
/// The end-of-row marker painted in a reserved rightmost column whenever a
/// logical line is soft-wrapped by a body panel (Request/Response), so a
/// wrapped line reads unambiguously as one line rather than several separate
/// ones. Drawn dim so it never competes with the content. Built per-frame
/// from the active theme (see `MultiSelectPanel::set_wrap_marker`).
pub(crate) fn wrap_marker(th: &Theme) -> WrapMarker {
    WrapMarker {
        glyph: '↵',
        style: Style::default().fg(th.dim),
    }
}

/// The display width of a single `char`, measured the same way `ratatui`
/// measures spans (so wide glyphs count as 2). Cheap enough for the capped,
/// modal previews that call [`wrap_lines_with_marker`].
fn char_display_width(ch: char) -> usize {
    Span::raw(ch.to_string()).width().max(1)
}

/// Soft-wrap already-themed `lines` to `width` columns, appending the dim
/// [`wrap_marker`] glyph at every break so a wrapped logical line still reads
/// as one line. This is the manual counterpart of a body panel's wrap marker,
/// for the plain-`Paragraph` overlays (the report dry-run preview) that render
/// outside a `MultiSelectPanel` and so don't get the marker for free. Styles
/// are preserved across breaks; the rightmost column is reserved for the marker
/// (matching the panels), so content wraps at `width - 1`.
pub(crate) fn wrap_lines_with_marker(
    lines: Vec<Line<'static>>,
    width: u16,
    th: &Theme,
) -> Vec<Line<'static>> {
    let width = width as usize;
    if width < 2 {
        return lines;
    }
    let limit = width - 1; // reserve the last column for the marker
    let marker = wrap_marker(th);
    let marker_glyph = marker.glyph.to_string();
    let mut out: Vec<Line<'static>> = Vec::new();
    for line in lines {
        // Lines that already fit pass straight through unchanged.
        if line.width() <= width {
            out.push(line);
            continue;
        }
        let mut row: Vec<Span<'static>> = Vec::new();
        let mut col = 0usize;
        for span in line.spans {
            let style = span.style;
            let mut buf = String::new();
            for ch in span.content.chars() {
                let cw = char_display_width(ch);
                if col + cw > limit {
                    if !buf.is_empty() {
                        row.push(Span::styled(std::mem::take(&mut buf), style));
                    }
                    row.push(Span::styled(marker_glyph.clone(), marker.style));
                    out.push(Line::from(std::mem::take(&mut row)));
                    col = 0;
                }
                buf.push(ch);
                col += cw;
            }
            if !buf.is_empty() {
                row.push(Span::styled(buf, style));
            }
        }
        // The final segment is the logical line's true end — no marker.
        out.push(Line::from(row));
    }
    out
}
/// Marks a subfolder row in the request list tree, and (in the request
/// editor's form) hints that a File-kind field's Value opens a file picker
/// on Enter.
pub(crate) const FOLDER_ICON: &str = "\u{1F4C1}";
/// Chevrons on a Workspace collection file row: expanded (requests inlined)
/// vs collapsed.
const COLLECTION_OPEN_ICON: &str = "\u{25BE}"; // ▾
pub(crate) const COLLECTION_CLOSED_ICON: &str = "\u{25B8}"; // ▸
/// Marks a PaperTrail report file in the Workspace tree (a document/chart glyph).
pub(crate) const REPORT_ICON: &str = "\u{1F4CA}"; // 📊
/// Marks an environment file (`.vars`) in the Workspace tree.
pub(crate) const ENV_ICON: &str = "\u{1F310}"; // 🌐

/// A rendered row of the request list, unifying the ordinary title-folder
/// tree ([`tree::Row`]) and the Workspace file-tree ([`WsRow`]) so
/// [`draw_collection_left`] can lay both out with one loop.
///
/// `WsFolder` is the workspace-specific folder variant (chevron + indented);
/// `Folder` is the non-workspace virtual-folder variant (folder emoji, flat).
/// `depth` on workspace rows drives `"  ".repeat(depth)` indentation in the
/// rendered list.
enum LeftRow {
    /// An expandable folder: a workspace's directory on disk, or a
    /// collection's title-encoded one. Indented by `depth * 2` spaces and
    /// rendered with an expand/collapse chevron.
    WsFolder {
        name: String,
        depth: usize,
        expanded: bool,
    },
    Collection {
        name: String,
        depth: usize,
        open: bool,
        /// True when this is the tab's currently-loaded collection — the one
        /// whose requests render in full colour. Drawn in the accent colour so
        /// it's visually obvious which collection the coloured requests belong
        /// to; other collections (and their request names) render dim.
        loaded: bool,
        /// True when the file holds unsaved edits — either it is the loaded one
        /// and that has been edited, or it was edited and then switched away
        /// from, leaving its entries parked in `workspace_pending`.
        ///
        /// The parked case is the one that matters: a workspace tab shows one
        /// file at a time, so edits to the others are invisible by
        /// construction. The tab's own pencil says *something* is unsaved; this
        /// says which file, which is the question that follows.
        edited: bool,
    },
    Report {
        name: String,
        depth: usize,
    },
    /// An environment file (`.vars`) in a Workspace tree; opening it loads the
    /// file as a global environment.
    Environment {
        name: String,
        depth: usize,
    },
    Entry {
        idx: usize,
        /// Indentation depth: 0 for non-workspace, collection-depth+1 for
        /// workspace requests.
        depth: usize,
    },
    /// A request of an expanded but *not-loaded* workspace collection: its name
    /// and method are cached, so it renders dim apart from the method badge and
    /// its run status. Opening it (Enter/Right) loads its collection.
    WsRequestName {
        name: String,
        method: String,
        depth: usize,
        /// Whether this request of a *parked* collection has unsaved edits.
        /// The loaded collection's requests are `LeftRow::Entry` and read their
        /// markers straight off the entry; these come from the entries parked
        /// in `workspace_pending`, which the cached names were snapshotted
        /// from, so the indices line up.
        edited: bool,
        /// How this request last fared. A run's result outlives the file being
        /// loaded (see [`crate::collection::RunRecord`]), so a request that was
        /// run and then switched away from still shows its tick here — it was
        /// run this session, and which file the tab happens to hold now has
        /// nothing to do with that.
        run: RunStatus,
    },
}

/// The pass/fail marker for a request row: a tick, a cross, a dotted marker
/// while a run is in progress, or a blank the width of one so names stay in
/// their column. Shared by loaded and not-loaded rows, which show the same
/// thing for the same reason.
fn run_marker_span(run: RunStatus, th: &crate::tui::theme::Theme) -> Span<'static> {
    match run {
        RunStatus::Passed => Span::styled("\u{2713} ", Style::default().fg(th.ok)),
        RunStatus::Failed => Span::styled("\u{2717} ", Style::default().fg(th.err)),
        RunStatus::Running => Span::styled("\u{2026} ", Style::default().fg(th.pending)),
        RunStatus::NotRun => Span::raw("  "),
    }
}

impl LeftRow {
    /// The list rows for tab `col`: the Workspace file-tree when it's bound to
    /// a folder, otherwise the title-folder tree.
    fn build(col: &Collection) -> Vec<LeftRow> {
        if col.is_workspace() {
            col.ws_rows()
                .into_iter()
                .map(|r| match r {
                    WsRow::Folder {
                        name,
                        depth,
                        expanded,
                        ..
                    } => LeftRow::WsFolder {
                        name,
                        depth,
                        expanded,
                    },
                    WsRow::Collection {
                        path,
                        name,
                        depth,
                        open,
                    } => {
                        let loaded = col.path.as_deref() == Some(path.as_path());
                        let edited = col.workspace_file_edited(&path);
                        LeftRow::Collection {
                            name,
                            depth,
                            open,
                            loaded,
                            edited,
                        }
                    }
                    WsRow::Report { name, depth, .. } => LeftRow::Report { name, depth },
                    WsRow::Environment { name, depth, .. } => LeftRow::Environment { name, depth },
                    // A virtual folder inside a collection renders exactly like
                    // a filesystem one: it behaves like one in the tree (same
                    // chevron, same expand/collapse keys, same indentation), and
                    // giving it a second look would suggest a distinction the
                    // user can't act on.
                    WsRow::RequestFolder {
                        name,
                        depth,
                        expanded,
                        ..
                    } => LeftRow::WsFolder {
                        name,
                        depth,
                        expanded,
                    },
                    WsRow::Request {
                        idx,
                        depth,
                        loaded: true,
                        ..
                    } => LeftRow::Entry { idx, depth },
                    WsRow::Request {
                        collection,
                        idx,
                        name,
                        method,
                        depth,
                        loaded: false,
                    } => LeftRow::WsRequestName {
                        name,
                        method,
                        depth,
                        edited: col.workspace_request_edited(&collection, idx),
                        run: col.workspace_run_status(&collection, idx),
                    },
                })
                .collect()
        } else {
            // A collection's title-encoded folders draw exactly like a
            // workspace's real ones -- same chevron, same indentation. They
            // behave the same way now, and a user has no reason to care that
            // one kind is a directory and the other is a `/` in a name.
            let entries = &col.entries;
            col.rows()
                .into_iter()
                .map(|r| {
                    let depth = r.depth(entries);
                    match r {
                        tree::Row::Folder { path, expanded } => LeftRow::WsFolder {
                            name: path.last().cloned().unwrap_or_default(),
                            depth,
                            expanded,
                        },
                        tree::Row::Entry(idx) => LeftRow::Entry { idx, depth },
                    }
                })
                .collect()
        }
    }

    /// The entry index if this is a request row (for URL scrolling/substitution).
    fn entry_idx(&self) -> Option<usize> {
        match self {
            LeftRow::Entry { idx, .. } => Some(*idx),
            _ => None,
        }
    }
}

pub(crate) fn panel(title: String, focused: bool, th: &Theme) -> Block<'static> {
    // An unfocused border is structure, not text: `line` rather than `dim` so a
    // theme can quieten its panel edges without also dimming the words it uses
    // `dim` for (see `theme::Theme::line`).
    let border = if focused { th.accent } else { th.line };
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border))
        .title(Span::styled(
            title,
            Style::default().fg(th.text).add_modifier(Modifier::BOLD),
        ))
        .style(Style::default().bg(th.panel))
}

/// Join `parts` — most important first — into a hint that fits on a bordered
/// panel's top or bottom edge.
///
/// Ratatui clips a border title that doesn't fit, which cuts it mid-word ("g go
/// to act") and reads as a rendering fault rather than a shortage of room.
/// Dropping whole items from the end instead keeps whatever *is* shown
/// readable: an undiscovered shortcut costs less than a hint the user can't
/// parse, and the help overlay (`?`) is the complete list either way.
///
/// `width` is the panel's full width; the two border columns are taken off
/// because the corners aren't text, plus one more so the hint never sits flush
/// against the corner glyph.
pub(crate) fn fit_border_hint(parts: &[String], sep: &str, width: u16) -> String {
    let usable = width.saturating_sub(3) as usize;
    let mut n = parts.len();
    while n > 0 {
        let joined = parts[..n].join(sep);
        if joined.chars().count() <= usable {
            return joined;
        }
        n -= 1;
    }
    String::new()
}

/// The width of a dialog's label column: the longest label plus a gap.
///
/// Wizards put the label beside its field rather than above it (the request
/// editor's shape), which halves the rows a form takes and lines every value
/// up on one column.
pub(crate) fn label_column<'a>(labels: impl IntoIterator<Item = &'a str>) -> u16 {
    labels
        .into_iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0) as u16
        + 2
}

/// A focused dialog panel whose shortcut hint sits on the bottom border.
///
/// The convention across the app: keys belong on the frame, not in the body,
/// where they cost no row and never get mistaken for content or for a status
/// message. Pass `style` to override the dim default (the confirm screens use
/// the accent, because there the key *is* the next action).
pub(crate) fn panel_hinted(title: String, hint: &str, th: &Theme) -> Block<'static> {
    panel_hinted_styled(title, hint, Style::default().fg(th.dim), th)
}

pub(crate) fn panel_hinted_styled(
    title: String,
    hint: &str,
    style: Style,
    th: &Theme,
) -> Block<'static> {
    panel(title, true, th)
        .title_bottom(Line::from(Span::styled(format!(" {hint} "), style)).centered())
}

pub(crate) fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let w = width.min(area.width);
    let h = height.min(area.height);
    let x = area.x + (area.width - w) / 2;
    let y = area.y + (area.height - h) / 2;
    Rect::new(x, y, w, h)
}

/// Draw the report column-picker overlay: a scrollable checklist of candidate
/// output columns. The selected row is highlighted; a renamed column shows its
/// underlying source(s) dimmed after a `←`.
fn draw_report_columns_overlay(
    f: &mut Frame,
    picker: &super::reports::ColumnPicker,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    let title = format!("{}  ({})", s.report_columns_title, s.report_columns_hint);
    let n = picker.rows.len();
    let box_w = f.area().width.saturating_sub(6).clamp(40, 90);
    let box_h = (n as u16 + 2).min(f.area().height.saturating_sub(2)).max(3);
    let area = centered_rect(box_w, box_h, f.area());
    f.render_widget(Clear, area);
    let inner_h = area.height.saturating_sub(2) as usize;
    // Scroll just enough to keep the selected row inside the visible window.
    let scroll = if picker.selected >= inner_h {
        picker.selected + 1 - inner_h
    } else {
        0
    };
    let mut lines: Vec<Line> = Vec::new();
    for (i, row) in picker.rows.iter().enumerate().skip(scroll).take(inner_h) {
        let mark = if row.included { "[x]" } else { "[ ]" };
        let base = if i == picker.selected {
            Style::default()
                .fg(th.bg)
                .bg(th.accent)
                .add_modifier(Modifier::BOLD)
        } else if row.included {
            Style::default().fg(th.text)
        } else {
            Style::default().fg(th.dim)
        };
        let mut spans = vec![Span::styled(format!("{mark} {}", row.header), base)];
        let src = row.sources.join("|");
        if src != row.header {
            spans.push(Span::styled(
                format!("  ← {src}"),
                Style::default().fg(th.dim),
            ));
        }
        lines.push(Line::from(spans));
    }
    f.render_widget(Paragraph::new(lines).block(panel(title, true, th)), area);
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
        let inner = Rect {
            x: area.x.saturating_add(1),
            y: area.y.saturating_add(1),
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };
        for row in scroll..picker.rows.len().min(scroll + inner_h) {
            app.push_mouse_hit(
                MouseLayer::Overlay,
                Rect::new(inner.x, inner.y + (row - scroll) as u16, inner.width, 1),
                MouseHitTarget::OverlayRow(row),
            );
        }
    }
    if n > inner_h {
        let bar_area = Rect {
            x: area.x + area.width - 1,
            y: area.y + 1,
            width: 1,
            height: inner_h as u16,
        };
        draw_scrollbar(f, bar_area, n, inner_h, scroll, th);
    }
}

/// Draw the reported-request detail form overlay
/// ([`Overlay::ReportNodeRequest`]): a scrollable form for a `REPORT REQUEST`
/// node — the response-format toggle and alias field on top, then a checklist
/// of the fields the request can emit. The selected row is highlighted; ticked
/// fields are kept, unticked ones are dropped from the node's `SHOW(…)`.
fn draw_report_node_request_overlay(
    f: &mut Frame,
    form: &super::report_nodes::RequestForm,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    use super::report_nodes::FormRow;
    let rows = form.visible_rows();
    let n = rows.len();
    let box_w = f.area().width.saturating_sub(6).clamp(40, 90);
    let box_h = (n as u16 + 2).min(f.area().height.saturating_sub(2)).max(3);
    let area = centered_rect(box_w, box_h, f.area());
    f.render_widget(Clear, area);
    let inner_h = area.height.saturating_sub(2) as usize;
    let selected = form.selected.min(n.saturating_sub(1));
    let scroll = if selected >= inner_h {
        selected + 1 - inner_h
    } else {
        0
    };
    let response_label = match form.response {
        None => s.report_node_response_default,
        Some(crate::report::flow::ResponseFmt::Raw) => "RAW",
        Some(crate::report::flow::ResponseFmt::Pretty) => "PRETTY",
    };
    let alias_shown = if form.alias.is_empty() {
        s.report_node_alias_none
    } else {
        form.alias.as_str()
    };
    let mut lines: Vec<Line> = Vec::new();
    for (i, row) in rows.iter().enumerate().skip(scroll).take(inner_h) {
        let is_sel = i == selected;
        let base = if is_sel {
            Style::default()
                .fg(th.bg)
                .bg(th.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(th.text)
        };
        let line = match *row {
            FormRow::Name => {
                let shown = if form.request.is_empty() {
                    s.report_node_name_none
                } else {
                    form.request.as_str()
                };
                Line::from(Span::styled(
                    format!("{}: ‹{}›", s.report_node_name_label, shown),
                    base,
                ))
            }
            FormRow::Report => {
                let mark = if form.report { "[x]" } else { "[ ]" };
                Line::from(Span::styled(
                    format!("{mark} {}", s.report_node_report_label),
                    base,
                ))
            }
            FormRow::Response => Line::from(Span::styled(
                format!("{}: ‹{}›", s.report_node_response_label, response_label),
                base,
            )),
            FormRow::Alias => {
                let mut text = format!("{}: {}", s.report_node_alias_label, alias_shown);
                if is_sel {
                    text.push('▏');
                }
                Line::from(Span::styled(text, base))
            }
            FormRow::Param(pi) => {
                let pr = &form.params[pi];
                let mark = if pr.required { "[x]" } else { "[ ]" };
                let style = if is_sel {
                    base
                } else if pr.required {
                    Style::default().fg(th.subst)
                } else {
                    Style::default().fg(th.dim)
                };
                // The declared default is shown beside the name because it is
                // what the request does when nothing steers it — the thing an
                // author needs to see to know whether ticking the row matters.
                // No default means the clause requires a name the request
                // doesn't declare, which is an error, so it says so instead.
                let note = match &pr.default {
                    Some(v) => format!(" = {v}"),
                    None => format!(" ({})", s.report_node_param_undeclared),
                };
                Line::from(vec![
                    Span::styled(format!("{mark} USING {}", pr.name), style),
                    Span::styled(
                        note,
                        if is_sel {
                            base
                        } else if pr.default.is_some() {
                            Style::default().fg(th.dim)
                        } else {
                            Style::default().fg(th.err)
                        },
                    ),
                ])
            }
            FormRow::Field(fi) => {
                let fr = &form.fields[fi];
                let mark = if fr.included { "[x]" } else { "[ ]" };
                let style = if is_sel {
                    base
                } else if fr.included {
                    Style::default().fg(th.text)
                } else {
                    Style::default().fg(th.dim)
                };
                // `SHOW` and `HIDE` are two independent clauses over the same
                // field names, so each row names the clause it writes — without
                // it the two blocks of checkboxes are indistinguishable.
                Line::from(Span::styled(format!("{mark} SHOW {}", fr.name), style))
            }
            FormRow::Hidden(fi) => {
                let fr = &form.hide_fields[fi];
                let mark = if fr.included { "[x]" } else { "[ ]" };
                let style = if is_sel {
                    base
                } else if fr.included {
                    Style::default().fg(th.text)
                } else {
                    Style::default().fg(th.dim)
                };
                Line::from(Span::styled(format!("{mark} HIDE {}", fr.name), style))
            }
            FormRow::With(wi) => {
                let text = match form.with.get(wi) {
                    Some(crate::report::flow::WithItem::Field {
                        name, query, stats, ..
                    }) => {
                        let stats = if stats.is_empty() {
                            String::new()
                        } else {
                            format!(
                                "  {}({})",
                                s.report_node_with_stats_label,
                                stats
                                    .iter()
                                    .map(|k| k.keyword())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        };
                        format!("WITH {name}: {query}{stats}")
                    }
                    // A bare `WITH RESPONSE` carries no name/query.
                    _ => "WITH RESPONSE".to_string(),
                };
                Line::from(Span::styled(text, base))
            }
            FormRow::AddWith => Line::from(Span::styled(
                s.report_node_with_add.to_string(),
                if is_sel {
                    base
                } else {
                    Style::default().fg(th.dim)
                },
            )),
            FormRow::OverrideTarget(oi) => {
                let row = &form.overrides[oi];
                let shown = if row.target.is_empty() {
                    s.report_node_override_target_none
                } else {
                    row.target.as_str()
                };
                let mut text = format!("USING {} {shown}", s.report_node_override_target_label);
                if is_sel {
                    text.push('▏');
                }
                // A target that names no part of a request can never work, and
                // the row is the only place that is visible — the clause is
                // dropped rather than written out broken.
                let style = if is_sel {
                    base
                } else if crate::report::edit::override_target_valid(&row.target) {
                    Style::default().fg(th.subst)
                } else {
                    Style::default().fg(th.err)
                };
                Line::from(Span::styled(text, style))
            }
            FormRow::OverrideValue(oi) => {
                let row = &form.overrides[oi];
                let shown = if row.value.is_empty() {
                    s.report_node_override_value_none
                } else {
                    row.value.as_str()
                };
                let mut text = format!("    {} {shown}", s.report_node_override_value_label);
                if is_sel {
                    text.push('▏');
                }
                Line::from(Span::styled(
                    text,
                    if is_sel {
                        base
                    } else {
                        Style::default().fg(th.dim)
                    },
                ))
            }
            FormRow::AddOverride => Line::from(Span::styled(
                s.report_node_override_add.to_string(),
                if is_sel {
                    base
                } else {
                    Style::default().fg(th.dim)
                },
            )),
        };
        lines.push(line);
    }
    // The shortcut hint lives on the bottom border (a dim footer) rather than
    // crammed into the title, so a long request name no longer truncates it.
    // A request that declares no parameters shows an empty USING checklist,
    // which reads as "there is nothing here" rather than "nothing has been
    // declared yet". Say which, and say where the fix is — declaring one
    // happens in the request editor, not here.
    let hint = if form.params.is_empty() {
        format!(
            " {}  ·  {} ",
            s.report_node_request_hint, s.report_node_using_none
        )
    } else {
        format!(" {} ", s.report_node_request_hint)
    };
    let block = panel(s.report_node_config_title.to_string(), true, th)
        .title_bottom(Line::from(Span::styled(hint, Style::default().fg(th.dim))).centered());
    f.render_widget(Paragraph::new(lines).block(block), area);
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
        let inner = Rect {
            x: area.x.saturating_add(1),
            y: area.y.saturating_add(1),
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };
        for row in scroll..rows.len().min(scroll + inner_h) {
            app.push_mouse_hit(
                MouseLayer::Overlay,
                Rect::new(inner.x, inner.y + (row - scroll) as u16, inner.width, 1),
                MouseHitTarget::OverlayRow(row),
            );
        }
    }
    if n > inner_h {
        let bar_area = Rect {
            x: area.x + area.width - 1,
            y: area.y + 1,
            width: 1,
            height: inner_h as u16,
        };
        draw_scrollbar(f, bar_area, n, inner_h, scroll, th);
    }
}

/// The `PARALLEL(n)` max-concurrency row's text, shared by the ENVS and FILES
/// overlays. A blank box is shown as "no limit" rather than as an empty field,
/// since blank is a meaningful value here (fall back to `MAX_PARALLEL`) and not
/// an unfinished one.
fn degree_row_text(degree: &str, s: &Strings, is_sel: bool) -> String {
    let shown = if degree.trim().is_empty() {
        s.report_node_parallel_degree_none.to_string()
    } else {
        degree.to_string()
    };
    let mut text = format!("  {}: {shown}", s.report_node_parallel_degree_label);
    if is_sel {
        text.push('▏');
    }
    text
}

/// Draw the `REPORT <var>` overlay ([`Overlay::ReportNodeVars`]): a checklist of
/// the variables in scope, a free-text row for the ones the static scan can't
/// see, and — for a single picked variable — its `AS` name and statistics.
fn draw_report_node_vars_overlay(
    f: &mut Frame,
    form: &super::report_nodes::VarsForm,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    use super::report_nodes::VarsRow;
    let lines: Vec<(usize, String)> = form
        .visible_rows()
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let text = match row {
                VarsRow::Clause(cr) => clause_text(*cr, &form.clauses, s, i == form.selected),
                VarsRow::Var(vi) => {
                    let r = &form.vars[*vi];
                    let mark = if r.included {
                        s.checkbox_checked
                    } else {
                        s.checkbox_unchecked
                    };
                    format!("{mark} {}", r.name)
                }
                // The two typed rows carry a cursor bar when selected.
                VarsRow::Other => caretted(
                    format!("{}: {}", s.report_node_vars_other_label, form.other),
                    i == form.selected,
                ),
                VarsRow::Alias => caretted(
                    format!("{}: {}", s.report_node_alias_label, form.alias),
                    i == form.selected,
                ),
                VarsRow::Stat(si) => {
                    let (kind, on) = form.stats[*si];
                    let mark = if on {
                        s.checkbox_checked
                    } else {
                        s.checkbox_unchecked
                    };
                    format!(
                        "  {mark} {}({})",
                        s.report_node_with_stats_label,
                        kind.keyword()
                    )
                }
            };
            (i, text)
        })
        .collect();
    // With nothing in scope the checklist is empty, which would read as a bug
    // rather than as "type one below".
    let note = form.vars.is_empty().then_some(s.report_node_vars_none);
    draw_simple_form_overlay(
        f,
        s.report_node_vars_title,
        s.report_node_vars_hint,
        &lines,
        form.selected,
        note,
        th,
        app,
    );
}

/// Draw the `REPORT "<template>" AS <name>` overlay
/// ([`Overlay::ReportNodeComputed`]): the template, the column name and the
/// statistics checklist.
fn draw_report_node_computed_overlay(
    f: &mut Frame,
    form: &super::report_nodes::ComputedForm,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    use super::report_nodes::ComputedRow;
    let lines: Vec<(usize, String)> = form
        .visible_rows()
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let text = match row {
                ComputedRow::Clause(cr) => clause_text(*cr, &form.clauses, s, i == form.selected),
                ComputedRow::Template => caretted(
                    format!(
                        "{}: {}",
                        s.report_node_computed_template_label, form.template
                    ),
                    i == form.selected,
                ),
                ComputedRow::Alias => caretted(
                    format!("{}: {}", s.report_node_computed_name_label, form.alias),
                    i == form.selected,
                ),
                ComputedRow::Stat(si) => {
                    let (kind, on) = form.stats[*si];
                    let mark = if on {
                        s.checkbox_checked
                    } else {
                        s.checkbox_unchecked
                    };
                    format!(
                        "  {mark} {}({})",
                        s.report_node_with_stats_label,
                        kind.keyword()
                    )
                }
            };
            (i, text)
        })
        .collect();
    draw_simple_form_overlay(
        f,
        s.report_node_computed_title,
        s.report_node_computed_hint,
        &lines,
        form.selected,
        None,
        th,
        app,
    );
}

/// Draw the `VARIABLE = VALUE` overlay ([`Overlay::ReportNodeAssign`]): two
/// free-text rows, so a `SET` line's value can be changed without dropping into
/// the raw line editor.
fn draw_report_node_assign_overlay(
    f: &mut Frame,
    form: &super::report_nodes::AssignForm,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    use super::report_nodes::AssignRow;
    let rows = form.visible_rows();
    let lines: Vec<(usize, String)> = rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let text = match row {
                AssignRow::Key => format!("{}: {}", s.node_form_var, form.key),
                AssignRow::Value => format!("{}: {}", s.node_form_value, form.value),
            };
            // Both rows are typed into.
            (i, caretted(text, i == form.selected))
        })
        .collect();
    draw_simple_form_overlay(
        f,
        s.node_assign_title,
        s.report_node_assign_hint,
        &lines,
        form.selected,
        None,
        th,
        app,
    );
}

/// Draw the `LIST NAME = [ … ]` overlay ([`Overlay::ReportNodeList`]): the list
/// name and one row per scalar element, plus an "add" row.
fn draw_report_node_list_overlay(
    f: &mut Frame,
    form: &super::report_nodes::ListForm,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    use super::report_nodes::ListRow;
    let rows = form.visible_rows();
    let lines: Vec<(usize, String)> = rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let sel = i == form.selected;
            let text = match row {
                ListRow::Name => caretted(format!("{}: {}", s.node_form_list_name, form.name), sel),
                ListRow::Value(vi) => caretted(format!("  {}", form.values[*vi]), sel),
                // The add row is a button, not a field.
                ListRow::Add => s.report_node_list_add.to_string(),
            };
            (i, text)
        })
        .collect();
    draw_simple_form_overlay(
        f,
        s.node_list_title,
        s.report_node_list_hint,
        &lines,
        form.selected,
        None,
        th,
        app,
    );
}

/// Append a cursor bar to `text` when the row is selected, marking it as a
/// field being typed into rather than one toggled with Space.
fn caretted(mut text: String, selected: bool) -> String {
    if selected {
        text.push('▏');
    }
    text
}

/// Draw a plain list-of-rows overlay: a centred, scrolling box with one text
/// line per row, the selected row highlighted, and the shortcut hint on the
/// bottom border. The `WITH`/`ENVS`/`FILES` overlays each style their rows
/// individually, but the simple text forms have no such needs and would
/// otherwise be three copies of this scaffolding.
///
/// `note` is an optional dim, unselectable line above the rows, for saying why
/// a list is empty. Callers append their own cursor bar to text-entry rows —
/// only they know which rows are typed into rather than ticked.
#[allow(clippy::too_many_arguments)]
fn draw_simple_form_overlay(
    f: &mut Frame,
    title: &str,
    hint: &str,
    lines: &[(usize, String)],
    selected: usize,
    note: Option<&str>,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    // The note occupies a line but no row index, so the scroll window and the
    // box height must both count it while selection ignores it.
    let note_h = usize::from(note.is_some());
    let n = lines.len() + note_h;
    let box_w = f.area().width.saturating_sub(6).clamp(40, 90);
    let box_h = (n as u16 + 2).min(f.area().height.saturating_sub(2)).max(3);
    let area = centered_rect(box_w, box_h, f.area());
    f.render_widget(Clear, area);
    let inner_h = area.height.saturating_sub(2) as usize;
    let selected = selected.min(lines.len().saturating_sub(1));
    // Scroll is measured in drawn lines, so the selected row's line is its row
    // index plus the note above it.
    let sel_line = selected + note_h;
    let scroll = if sel_line >= inner_h {
        sel_line + 1 - inner_h
    } else {
        0
    };
    let mut all: Vec<Line> = Vec::with_capacity(n);
    if let Some(note) = note {
        all.push(Line::from(Span::styled(
            format!("  {note}"),
            Style::default().fg(th.dim),
        )));
    }
    all.extend(lines.iter().map(|(i, text)| {
        let style = if *i == selected {
            Style::default()
                .fg(th.bg)
                .bg(th.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(th.text)
        };
        Line::from(Span::styled(text.clone(), style))
    }));
    let rendered: Vec<Line> = all.into_iter().skip(scroll).take(inner_h).collect();
    let block = panel(title.to_string(), true, th).title_bottom(
        Line::from(Span::styled(
            format!(" {hint} "),
            Style::default().fg(th.dim),
        ))
        .centered(),
    );
    f.render_widget(Paragraph::new(rendered).block(block), area);
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
        let inner = Rect {
            x: area.x.saturating_add(1),
            y: area.y.saturating_add(1),
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };
        for line in scroll..n.min(scroll + inner_h) {
            // The note line is not a row, so it gets no hit target.
            let Some(row) = line.checked_sub(note_h) else {
                continue;
            };
            app.push_mouse_hit(
                MouseLayer::Overlay,
                Rect::new(inner.x, inner.y + (line - scroll) as u16, inner.width, 1),
                MouseHitTarget::OverlayRow(row),
            );
        }
    }
    if n > inner_h {
        let bar_area = Rect {
            x: area.x + area.width - 1,
            y: area.y + 1,
            width: 1,
            height: inner_h as u16,
        };
        draw_scrollbar(f, bar_area, n, inner_h, scroll, th);
    }
}

/// Draw the `WITH` field overlay ([`Overlay::ReportNodeWithField`]): the column
/// Render one row of the shared `TRUTH`/`IMAGE`/`DETAIL` clause block.
///
/// Lives here rather than in each of the three column forms so the block looks
/// and behaves the same wherever it appears -- a `WITH` field, a `REPORT … AS`
/// and a computed column all attach the same clauses.
fn clause_text(
    row: super::report_nodes::ClauseRow,
    c: &crate::report::edit::ClauseForm,
    s: &Strings,
    is_sel: bool,
) -> String {
    use super::report_nodes::ClauseRow;
    let check = |on: bool| {
        if on {
            s.checkbox_checked
        } else {
            s.checkbox_unchecked
        }
    };
    // The sizing rows are children of the IMAGE toggle, so they are indented
    // under it exactly as the STATISTICS checkboxes are under theirs.
    let text = match row {
        // Blank is the normal case -- most columns have nothing to be scored
        // against -- so an empty row says so rather than showing an
        // unexplained gap.
        ClauseRow::Truth => {
            let shown = if c.truth.trim().is_empty() && !is_sel {
                s.report_node_clause_truth_none.to_string()
            } else {
                c.truth.clone()
            };
            let mut t = format!("{}: {shown}", s.report_node_clause_truth_label);
            if is_sel {
                t.push('▏');
            }
            t
        }
        ClauseRow::Detail => format!("{} {}", check(c.detail), s.report_node_clause_detail_toggle),
        ClauseRow::Image => format!(
            "{} {}",
            check(c.image_on),
            s.report_node_clause_image_toggle
        ),
        ClauseRow::Fit => format!("    {} {}", check(c.fit), s.report_node_clause_fit),
        ClauseRow::Height | ClauseRow::Width => {
            let (label, value) = if matches!(row, ClauseRow::Height) {
                (s.report_node_clause_height, &c.height)
            } else {
                (s.report_node_clause_width, &c.width)
            };
            // A blank size means "leave this dimension to the writer", which
            // is worth saying out loud: an empty field otherwise looks like a
            // value that failed to load.
            let shown = if value.is_empty() && !is_sel {
                s.report_node_clause_size_auto.to_string()
            } else {
                value.clone()
            };
            let mut t = format!("    {label}: {shown}");
            if is_sel {
                t.push('▏');
            }
            t
        }
    };
    text
}

/// name, the Hurl query behind it and the `STATISTICS(…)` checklist. Opened
/// from a `WITH` row of the request form and returns there on Enter or Esc.
fn draw_report_node_with_field_overlay(
    f: &mut Frame,
    form: &super::report_nodes::WithFieldForm,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    use super::report_nodes::WithFieldRow;
    let rows = form.visible_rows();
    let n = rows.len();
    let box_w = f.area().width.saturating_sub(6).clamp(40, 90);
    let box_h = (n as u16 + 2).min(f.area().height.saturating_sub(2)).max(3);
    let area = centered_rect(box_w, box_h, f.area());
    f.render_widget(Clear, area);
    let inner_h = area.height.saturating_sub(2) as usize;
    let selected = form.selected.min(n.saturating_sub(1));
    let scroll = if selected >= inner_h {
        selected + 1 - inner_h
    } else {
        0
    };
    let mut lines: Vec<Line> = Vec::new();
    for (i, row) in rows.iter().enumerate().skip(scroll).take(inner_h) {
        let is_sel = i == selected;
        let base = if is_sel {
            Style::default()
                .fg(th.bg)
                .bg(th.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(th.text)
        };
        let line = match *row {
            WithFieldRow::Name => {
                let mut text = format!("{}: {}", s.report_node_with_name_label, form.name);
                if is_sel {
                    text.push('▏');
                }
                Line::from(Span::styled(text, base))
            }
            WithFieldRow::Query => {
                // An empty query is legal — it reports the whole response — so
                // it is labelled rather than left as a blank field.
                let shown = if form.query.trim().is_empty() && !is_sel {
                    s.report_node_with_query_none.to_string()
                } else {
                    form.query.clone()
                };
                let mut text = format!("{}: {shown}", s.report_node_with_query_label);
                if is_sel {
                    text.push('▏');
                }
                Line::from(Span::styled(text, base))
            }
            WithFieldRow::Clause(cr) => Line::from(Span::styled(
                clause_text(cr, &form.clauses, s, is_sel),
                base,
            )),
            // The toggle sits flush left and the checkboxes it reveals are
            // indented under it, so the list reads as its contents rather than
            // as six more peers of Column name and Query.
            WithFieldRow::Stats => {
                let mark = if form.stats_on {
                    s.checkbox_checked
                } else {
                    s.checkbox_unchecked
                };
                Line::from(Span::styled(
                    format!("{mark} {}", s.report_node_with_stats_toggle),
                    base,
                ))
            }
            WithFieldRow::Stat(si) => {
                let (kind, on) = form.stats[si];
                let mark = if on {
                    s.checkbox_checked
                } else {
                    s.checkbox_unchecked
                };
                let style = if is_sel {
                    base
                } else if on {
                    Style::default().fg(th.text)
                } else {
                    Style::default().fg(th.dim)
                };
                Line::from(Span::styled(
                    format!("    {mark} {}", kind.keyword()),
                    style,
                ))
            }
        };
        lines.push(line);
    }
    let block = panel(s.report_node_with_title.to_string(), true, th).title_bottom(
        Line::from(Span::styled(
            format!(" {} ", s.report_node_with_hint),
            Style::default().fg(th.dim),
        ))
        .centered(),
    );
    f.render_widget(Paragraph::new(lines).block(block), area);
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
        let inner = Rect {
            x: area.x.saturating_add(1),
            y: area.y.saturating_add(1),
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };
        for row in scroll..rows.len().min(scroll + inner_h) {
            app.push_mouse_hit(
                MouseLayer::Overlay,
                Rect::new(inner.x, inner.y + (row - scroll) as u16, inner.width, 1),
                MouseHitTarget::OverlayRow(row),
            );
        }
    }
    if n > inner_h {
        let bar_area = Rect {
            x: area.x + area.width - 1,
            y: area.y + 1,
            width: 1,
            height: inner_h as u16,
        };
        draw_scrollbar(f, bar_area, n, inner_h, scroll, th);
    }
}

/// Draw the ENVS-loop configure overlay ([`Overlay::ReportNodeEnvs`]): the loop
/// variable and Iterate/Compare mode on top, then one row per chosen
/// environment. In Compare mode each env row shows its `[Baseline]` /
/// `[Comparison]` role; env names are picked from the loaded environments.
fn draw_report_node_envs_overlay(
    f: &mut Frame,
    form: &super::report_nodes::EnvsForm,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    use super::report_nodes::EnvsRow;
    let rows = form.visible_rows();
    let n = rows.len();
    let box_w = f.area().width.saturating_sub(6).clamp(40, 90);
    let box_h = (n as u16 + 2).min(f.area().height.saturating_sub(2)).max(3);
    let area = centered_rect(box_w, box_h, f.area());
    f.render_widget(Clear, area);
    let inner_h = area.height.saturating_sub(2) as usize;
    let selected = form.selected.min(n.saturating_sub(1));
    let scroll = if selected >= inner_h {
        selected + 1 - inner_h
    } else {
        0
    };
    let mode_label = if form.compare {
        s.report_node_envs_mode_roles
    } else {
        s.report_node_envs_mode_plain
    };
    let mut lines: Vec<Line> = Vec::new();
    for (i, row) in rows.iter().enumerate().skip(scroll).take(inner_h) {
        let is_sel = i == selected;
        let base = if is_sel {
            Style::default()
                .fg(th.bg)
                .bg(th.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(th.text)
        };
        let line = match *row {
            EnvsRow::Var => {
                let mut text = format!("{}: {}", s.report_node_envs_var_label, form.var);
                if is_sel {
                    text.push('▏');
                }
                Line::from(Span::styled(text, base))
            }
            EnvsRow::Mode => Line::from(Span::styled(
                format!("{}: ‹{}›", s.report_node_envs_mode_label, mode_label),
                base,
            )),
            EnvsRow::Parallel => {
                let mark = if form.parallel {
                    s.checkbox_checked
                } else {
                    s.checkbox_unchecked
                };
                Line::from(Span::styled(
                    format!("{} {}", mark, s.report_node_parallel_label),
                    base,
                ))
            }
            EnvsRow::Degree => {
                Line::from(Span::styled(degree_row_text(&form.degree, s, is_sel), base))
            }
            EnvsRow::BaselineShow(fi) => {
                let row = &form.baseline_show[fi];
                let mark = if row.included {
                    s.checkbox_checked
                } else {
                    s.checkbox_unchecked
                };
                // Indented under the env rows and prefixed with the clause it
                // writes, so it reads as "SHOW, on the baseline" rather than as
                // another field list belonging to the loop as a whole.
                Line::from(Span::styled(
                    format!(
                        "  {} {} {}",
                        mark, s.report_node_baseline_show_label, row.name
                    ),
                    base,
                ))
            }
            EnvsRow::Env(ei) => {
                let entry = &form.entries[ei];
                let shown = if entry.name.is_empty() {
                    s.report_node_envs_none
                } else {
                    entry.name.as_str()
                };
                // A snapshot reference reads as `FILE(‹…›)` so it mirrors the
                // grammar it serializes to; a live env is just `‹name›`.
                let value = if entry.file {
                    format!("{}(‹{shown}›)", s.report_node_envs_file)
                } else {
                    format!("‹{shown}›")
                };
                let text = if form.compare {
                    let role = if entry.baseline {
                        s.report_node_envs_baseline
                    } else {
                        s.report_node_envs_comparison
                    };
                    format!("  [{role}] {value}")
                } else {
                    format!("  {value}")
                };
                Line::from(Span::styled(text, base))
            }
        };
        lines.push(line);
    }
    let block = panel(s.report_node_envs_title.to_string(), true, th).title_bottom(
        Line::from(Span::styled(
            format!(" {} ", s.report_node_envs_hint),
            Style::default().fg(th.dim),
        ))
        .centered(),
    );
    f.render_widget(Paragraph::new(lines).block(block), area);
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
        let inner = Rect {
            x: area.x.saturating_add(1),
            y: area.y.saturating_add(1),
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };
        for row in scroll..rows.len().min(scroll + inner_h) {
            app.push_mouse_hit(
                MouseLayer::Overlay,
                Rect::new(inner.x, inner.y + (row - scroll) as u16, inner.width, 1),
                MouseHitTarget::OverlayRow(row),
            );
        }
    }
    if n > inner_h {
        let bar_area = Rect {
            x: area.x + area.width - 1,
            y: area.y + 1,
            width: 1,
            height: inner_h as u16,
        };
        draw_scrollbar(f, bar_area, n, inner_h, scroll, th);
    }
}

/// Draw the FILES-loop configure overlay ([`Overlay::ReportNodeFiles`]): the
/// loop variable, the source folder (opened via the file picker), an optional
/// `MATCH` glob and the `PARALLEL` toggle — the file analogue of the ENVS
/// overlay above.
fn draw_report_node_files_overlay(
    f: &mut Frame,
    form: &super::report_nodes::FilesForm,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    use super::report_nodes::FilesRow;
    let rows = form.visible_rows();
    let n = rows.len();
    let box_w = f.area().width.saturating_sub(6).clamp(40, 90);
    let box_h = (n as u16 + 2).min(f.area().height.saturating_sub(2)).max(3);
    let area = centered_rect(box_w, box_h, f.area());
    f.render_widget(Clear, area);
    let inner_h = area.height.saturating_sub(2) as usize;
    let selected = form.selected.min(n.saturating_sub(1));
    let scroll = if selected >= inner_h {
        selected + 1 - inner_h
    } else {
        0
    };
    let mut lines: Vec<Line> = Vec::new();
    for (i, row) in rows.iter().enumerate().skip(scroll).take(inner_h) {
        let is_sel = i == selected;
        let base = if is_sel {
            Style::default()
                .fg(th.bg)
                .bg(th.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(th.text)
        };
        let line = match *row {
            FilesRow::Var => {
                let mut text = format!("{}: {}", s.report_node_files_var_label, form.var);
                if is_sel {
                    text.push('▏');
                }
                Line::from(Span::styled(text, base))
            }
            FilesRow::Folder => {
                let shown = if form.dir.trim().is_empty() {
                    s.report_node_files_none
                } else {
                    form.dir.as_str()
                };
                Line::from(Span::styled(
                    format!("{}: ‹{shown}›", s.report_node_files_folder_label),
                    base,
                ))
            }
            FilesRow::Match => {
                let mut text = format!("{}: {}", s.report_node_files_match_label, form.glob);
                if is_sel {
                    text.push('▏');
                }
                Line::from(Span::styled(text, base))
            }
            FilesRow::Parallel => {
                let mark = if form.parallel {
                    s.checkbox_checked
                } else {
                    s.checkbox_unchecked
                };
                Line::from(Span::styled(
                    format!("{} {}", mark, s.report_node_parallel_label),
                    base,
                ))
            }
            FilesRow::Degree => {
                Line::from(Span::styled(degree_row_text(&form.degree, s, is_sel), base))
            }
        };
        lines.push(line);
    }
    // One form serves both producers, so the title says which one is open.
    let title = if form.folders {
        s.report_node_folders_title
    } else {
        s.report_node_files_title
    };
    let block = panel(title.to_string(), true, th).title_bottom(
        Line::from(Span::styled(
            format!(" {} ", s.report_node_files_hint),
            Style::default().fg(th.dim),
        ))
        .centered(),
    );
    f.render_widget(Paragraph::new(lines).block(block), area);
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
        let inner = Rect {
            x: area.x.saturating_add(1),
            y: area.y.saturating_add(1),
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };
        for row in scroll..rows.len().min(scroll + inner_h) {
            app.push_mouse_hit(
                MouseLayer::Overlay,
                Rect::new(inner.x, inner.y + (row - scroll) as u16, inner.width, 1),
                MouseHitTarget::OverlayRow(row),
            );
        }
    }
    if n > inner_h {
        let bar_area = Rect {
            x: area.x + area.width - 1,
            y: area.y + 1,
            width: 1,
            height: inner_h as u16,
        };
        draw_scrollbar(f, bar_area, n, inner_h, scroll, th);
    }
}

fn draw_report_bind_overlay(
    f: &mut Frame,
    picker: &super::reports::ReportBindPicker,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    let title = format!("{}  ({})", s.report_bind_title, s.report_bind_hint);
    let n = picker.options.len();
    let box_w = f.area().width.saturating_sub(6).clamp(40, 90);
    let box_h = (n as u16 + 2).min(f.area().height.saturating_sub(2)).max(3);
    let area = centered_rect(box_w, box_h, f.area());
    f.render_widget(Clear, area);
    let inner_h = area.height.saturating_sub(2) as usize;
    let scroll = if picker.selected >= inner_h {
        picker.selected + 1 - inner_h
    } else {
        0
    };
    let mut lines: Vec<Line> = Vec::new();
    for (i, opt) in picker.options.iter().enumerate().skip(scroll).take(inner_h) {
        let base = if i == picker.selected {
            Style::default()
                .fg(th.bg)
                .bg(th.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(th.text)
        };
        let mut spans = vec![Span::styled(opt.name.clone(), base)];
        let detail = opt
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| s.report_bind_unsaved.to_string());
        spans.push(Span::styled(
            format!("  {detail}"),
            Style::default().fg(th.dim),
        ));
        lines.push(Line::from(spans));
    }
    f.render_widget(Paragraph::new(lines).block(panel(title, true, th)), area);
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
        let inner = Rect {
            x: area.x.saturating_add(1),
            y: area.y.saturating_add(1),
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };
        for row in scroll..picker.options.len().min(scroll + inner_h) {
            app.push_mouse_hit(
                MouseLayer::Overlay,
                Rect::new(inner.x, inner.y + (row - scroll) as u16, inner.width, 1),
                MouseHitTarget::OverlayRow(row),
            );
        }
    }
    if n > inner_h {
        let bar_area = Rect {
            x: area.x + area.width - 1,
            y: area.y + 1,
            width: 1,
            height: inner_h as u16,
        };
        draw_scrollbar(f, bar_area, n, inner_h, scroll, th);
    }
}

/// Draw the node editor's settings menu ([`Overlay::ReportSettingMenu`]): the
/// list of report-header directives left to add, or the values one of them can
/// take. Deliberately the same shape as the node palette beside it — both are
/// "pick one of these" and there is no reason for them to look different.
fn draw_report_setting_menu_overlay(
    f: &mut Frame,
    menu: &super::report_nodes::SettingMenu,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    // The typed filter goes in the title, where it reads as part of the
    // question ("TARGET_ENV  /stag") rather than as another row of the list.
    let typed = if menu.filter.is_empty() {
        String::new()
    } else {
        format!("  /{}", menu.filter)
    };
    let title = format!("{}{typed}  ({})", menu.title(s), s.report_setting_menu_hint);
    let visible = menu.visible();
    let n = visible.len().max(1);
    let box_w = f.area().width.saturating_sub(6).clamp(40, 90);
    let box_h = (n as u16 + 2).min(f.area().height.saturating_sub(2)).max(3);
    let area = centered_rect(box_w, box_h, f.area());
    f.render_widget(Clear, area);
    let inner_h = area.height.saturating_sub(2) as usize;
    let scroll = menu.selected.saturating_sub(inner_h.saturating_sub(1));
    let mut lines: Vec<Line> = Vec::new();
    if visible.is_empty() {
        // Say so rather than drawing an empty box, which reads as "broken"
        // instead of "nothing is called that".
        lines.push(Line::from(Span::styled(
            s.report_setting_menu_no_match.to_string(),
            Style::default().fg(th.dim),
        )));
    }
    for (i, opt) in visible.iter().enumerate().skip(scroll).take(inner_h) {
        let style = if i == menu.selected {
            Style::default()
                .fg(th.bg)
                .bg(th.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(th.text)
        };
        lines.push(Line::from(Span::styled((*opt).clone(), style)));
    }
    f.render_widget(Paragraph::new(lines).block(panel(title, true, th)), area);
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
        let inner = Rect {
            x: area.x.saturating_add(1),
            y: area.y.saturating_add(1),
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };
        for row in scroll..visible.len().min(scroll + inner_h) {
            app.push_mouse_hit(
                MouseLayer::Overlay,
                Rect::new(inner.x, inner.y + (row - scroll) as u16, inner.width, 1),
                MouseHitTarget::OverlayRow(row),
            );
        }
    }
}

/// Draw the Response pane's assert/capture palette ([`Overlay::ProbeMenu`]).
///
/// Two columns on step one — what the value is called, and what it currently
/// is — because a path on its own rarely settles "is this the field I mean?",
/// and the value is what the offered equality assert will contain. Step two
/// shows the assert lines themselves, verbatim, so the row is a preview of the
/// text about to be written into the file.
fn draw_probe_menu_overlay(
    f: &mut Frame,
    menu: &super::probe_menu::ProbeMenu,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    use super::probe_menu::ProbeStep;
    use crate::probe::verb_label;
    let step_one = menu.step == ProbeStep::PickSubject;
    // The typed filter goes in the title, where it reads as part of the
    // question rather than as another row of the list.
    let typed = if menu.filter.is_empty() || !step_one {
        String::new()
    } else {
        format!("  /{}", menu.filter)
    };
    let hint = if step_one {
        s.probe_menu_hint
    } else {
        s.probe_verb_hint
    };
    let visible = menu.visible();
    let n = menu.row_count().max(1);
    let box_w = f.area().width.saturating_sub(6).clamp(40, 100);
    let box_h = (n as u16 + 2).min(f.area().height.saturating_sub(2)).max(3);
    let area = centered_rect(box_w, box_h, f.area());
    f.render_widget(Clear, area);
    let inner_h = area.height.saturating_sub(2) as usize;
    let inner_w = area.width.saturating_sub(2) as usize;
    let scroll = menu.selected.saturating_sub(inner_h.saturating_sub(1));
    // A JSON body of any size gives more rows than fit, and a list that scrolls
    // with no sign of it looks like the whole list: "7/214" is the difference
    // between "that field is not offered" and "keep pressing Down". Only shown
    // while something is actually off-screen, so short lists stay quiet.
    let position = if menu.row_count() > inner_h {
        format!("  {}/{}", menu.selected + 1, menu.row_count())
    } else {
        String::new()
    };
    let title = format!("{}{typed}{position}  ({hint})", menu.title(s));
    let mut lines: Vec<Line> = Vec::new();
    let row_style = |i: usize| {
        if i == menu.selected {
            Style::default()
                .fg(th.bg)
                .bg(th.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(th.text)
        }
    };
    if menu.row_count() == 0 {
        // Say so rather than drawing an empty box, which reads as "broken"
        // instead of "nothing matches".
        lines.push(Line::from(Span::styled(
            s.probe_menu_no_match.to_string(),
            Style::default().fg(th.dim),
        )));
    }
    if step_one {
        // The name column is as wide as the longest visible name, capped so a
        // deeply nested path can't push every value off the right edge.
        let name_w = visible
            .iter()
            .map(|row| row.label(s).chars().count())
            .max()
            .unwrap_or(0)
            .min(inner_w.saturating_sub(12).max(8));
        for (i, row) in visible.iter().enumerate().skip(scroll).take(inner_h) {
            let name = row.label(s);
            let name = if name.chars().count() > name_w {
                // Truncate from the *left*: the tail of a jsonpath is the field
                // being named, and the head is shared with its neighbours.
                let tail: String = name
                    .chars()
                    .skip(name.chars().count() - name_w.saturating_sub(1))
                    .collect();
                format!("…{tail}")
            } else {
                format!("{name:name_w$}")
            };
            let value = row.value(inner_w.saturating_sub(name_w + 2).max(4), s);
            let style = row_style(i);
            lines.push(Line::from(vec![
                Span::styled(name, style),
                Span::styled("  ", style),
                Span::styled(
                    value,
                    if i == menu.selected {
                        style
                    } else {
                        Style::default().fg(th.dim)
                    },
                ),
            ]));
        }
    } else {
        let subject = menu.chosen.as_ref().map(|p| p.subject.clone());
        for (i, verb) in menu.verbs.iter().enumerate().skip(scroll).take(inner_h) {
            let label = match &subject {
                Some(subject) => verb_label(subject, verb, s),
                None => String::new(),
            };
            lines.push(Line::from(Span::styled(label, row_style(i))));
        }
    }
    f.render_widget(Paragraph::new(lines).block(panel(title, true, th)), area);
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
        let inner = Rect {
            x: area.x.saturating_add(1),
            y: area.y.saturating_add(1),
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };
        for row in scroll..menu.row_count().min(scroll + inner_h) {
            app.push_mouse_hit(
                MouseLayer::Overlay,
                Rect::new(inner.x, inner.y + (row - scroll) as u16, inner.width, 1),
                MouseHitTarget::OverlayRow(row),
            );
        }
    }
}

/// Draw the node editor's insert / request-pick palette
/// ([`Overlay::ReportNodeMenu`]): a simple selectable list — node kinds when
/// adding, request titles when choosing a request name.
fn draw_report_node_menu_overlay(
    f: &mut Frame,
    menu: &super::report_nodes::NodeMenu,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    let hint = match menu.step {
        super::report_nodes::NodeMenuStep::PickKind => s.node_menu_hint,
        super::report_nodes::NodeMenuStep::PickRequest => s.node_pick_request_hint,
    };
    let title = format!("{}  ({})", menu.title(s), hint);
    let n = menu.options.len().max(1);
    let box_w = f.area().width.saturating_sub(6).clamp(40, 90);
    let box_h = (n as u16 + 2).min(f.area().height.saturating_sub(2)).max(3);
    let area = centered_rect(box_w, box_h, f.area());
    f.render_widget(Clear, area);
    let inner_h = area.height.saturating_sub(2) as usize;
    let scroll = if menu.selected >= inner_h {
        menu.selected + 1 - inner_h
    } else {
        0
    };
    let mut lines: Vec<Line> = Vec::new();
    if menu.options.is_empty() {
        lines.push(Line::from(Span::styled(
            s.node_pick_request_none.to_string(),
            Style::default().fg(th.dim),
        )));
    }
    for (i, opt) in menu.options.iter().enumerate().skip(scroll).take(inner_h) {
        let style = if i == menu.selected {
            Style::default()
                .fg(th.bg)
                .bg(th.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(th.text)
        };
        lines.push(Line::from(Span::styled(opt.clone(), style)));
    }
    f.render_widget(Paragraph::new(lines).block(panel(title, true, th)), area);
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
        let inner = Rect {
            x: area.x.saturating_add(1),
            y: area.y.saturating_add(1),
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };
        for row in scroll..menu.options.len().min(scroll + inner_h) {
            app.push_mouse_hit(
                MouseLayer::Overlay,
                Rect::new(inner.x, inner.y + (row - scroll) as u16, inner.width, 1),
                MouseHitTarget::OverlayRow(row),
            );
        }
    }
    if n > inner_h {
        let bar_area = Rect {
            x: area.x + area.width - 1,
            y: area.y + 1,
            width: 1,
            height: inner_h as u16,
        };
        draw_scrollbar(f, bar_area, n, inner_h, scroll, th);
    }
}

pub(crate) fn draw(f: &mut Frame, app: &mut TuiApp) {
    app.begin_mouse_frame();
    let s = Strings::for_language(&app.language);
    let th = app.theme();

    app.refresh_json(app.active_tab);
    app.maybe_auto_open_workspace_picker();

    f.render_widget(Block::default().style(Style::default().bg(th.bg)), f.area());

    // No banner row. It used to spend three rows (a bordered block) on the
    // app name, a `[English]` tag and the occasional runner error -- the name
    // now rides the footer with the shortcuts, the language is evident from
    // every other word on screen, and the error joins the status message on
    // the menu row, which is where the eye already goes for "what just
    // happened". Three rows back for the request and its response.
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(3),
        Constraint::Min(3),
        Constraint::Length(1),
    ])
    .split(f.area());

    draw_menu(f, rows[0], app, &s, &th);
    draw_tabs(f, rows[1], app, &s, &th);
    draw_body(f, rows[2], app, &s, &th);
    draw_footer(f, rows[3], app, &s, &th);

    // Painted after the panels themselves so it reflects this frame's
    // content (the Main/Response caches used to compute it are refreshed by
    // `draw_collection_main`/`draw_response` inside `draw_body` above).
    paint_selection_highlight(f, app, &th);
    paint_probe_anchor(f, app, &th);

    // The report's questions are asked *over* the report, not instead of it:
    // the point of asking on the way to a run is that you can still see what
    // you're about to run. Drawn before `draw_overlay` so a value editor
    // opened from a row (an overlay proper) lands on top of the box.
    if let Some(idx) = app.active_report_index()
        && app.reports[idx].params_open
    {
        super::reports::draw_report_run_settings_overlay(f, app, idx, &s, &th);
    }

    if app.overlay.is_some() {
        draw_overlay(f, app, &s, &th);
    } else {
        app.prompt_editor_area = Rect::default();
    }
}

/// Paint every active text selection region — the active one
/// (`text_selection`) and any additional Alt+Click+Drag regions in
/// `extra_selections` — with a flat, explicit highlight colour (see
/// `Theme::select_bg`/`select_fg`) rather than `Modifier::REVERSED`, so it
/// reads as unambiguously the app's own highlight instead of looking like a
/// terminal's own native (usually plain reverse-video) selection. Each
/// region is confined to its own panel's cached text area/rows, so a
/// highlight can never bleed into a neighbouring panel or the rest of the
/// terminal row.
/// Underline the value the assert palette's cursor is on, where the response
/// pane is showing it (see `probe_anchor`).
///
/// Underlined rather than washed like a selection: the palette is a list of
/// paths, and the response behind it is being *read* while the list is moved
/// through, so the mark has to be findable at a glance without repainting a
/// block of the body in another colour every time the cursor moves. It is also
/// not a selection — `y` still copies whatever the user selected by hand.
fn paint_probe_anchor(f: &mut Frame, app: &TuiApp, th: &Theme) {
    let Some((start, end)) = app.resp_probe_anchor else {
        return;
    };
    let Some(wrap) = app.resp_panel.wrap() else {
        return;
    };
    let cells = tui_panel_select::selection::highlight_cells(
        start,
        end,
        wrap,
        app.resp_text_area,
        app.resp_panel.scroll(),
    );
    let buf = f.buffer_mut();
    for (row, from, to) in cells {
        for col in from..to {
            if let Some(cell) = buf.cell_mut((col, row)) {
                cell.set_style(
                    Style::default()
                        .fg(th.accent)
                        .add_modifier(Modifier::UNDERLINED | Modifier::BOLD),
                );
            }
        }
    }
}

fn paint_selection_highlight(f: &mut Frame, app: &TuiApp, th: &Theme) {
    if !app.has_any_selection() {
        return;
    }
    let style = Style::default().bg(th.select_bg).fg(th.select_fg);
    // Each panel projects its own logical regions onto the current frame's
    // screen cells (bounded to its own text area), so a highlight can never
    // bleed into a neighbouring panel or the rest of the terminal row.
    let mut cells = app.main_panel.highlight_regions(app.main_text_area);
    cells.extend(app.resp_panel.highlight_regions(app.resp_text_area));
    // The full-screen report view has its own three panels (source /
    // validation / results); paint their selections the same way. Only the
    // active report tab's panels can be showing, and only the panes drawn this
    // frame have a non-default area, so this is safe for every tab kind.
    if let Some(rt) = app.active_report() {
        use crate::tui::reports::ReportPane;
        cells.extend(
            rt.source_panel
                .highlight_regions(app.report_pane_areas[ReportPane::Source.idx()]),
        );
        cells.extend(
            rt.validation_panel
                .highlight_regions(app.report_pane_areas[ReportPane::Validation.idx()]),
        );
        cells.extend(
            rt.results_panel
                // Bounded to the scrolling rows, not the whole pane: the pinned
                // summary and header are drawn over the top of it and hold no
                // selectable text of their own.
                .highlight_regions(app.report_results_body),
        );
    }
    paint_regions(f, &cells, style);
}

/// Restyle every screen cell a panel's selection covers.
fn paint_regions(f: &mut Frame, cells: &[(u16, u16, u16)], style: Style) {
    let buf = f.buffer_mut();
    for &(row, from, to) in cells {
        for col in from..to {
            if let Some(cell) = buf.cell_mut((col, row)) {
                cell.set_style(style);
            }
        }
    }
}

pub(crate) fn draw_menu(f: &mut Frame, area: Rect, app: &TuiApp, s: &Strings, th: &Theme) {
    let base = Style::default().fg(th.accent).add_modifier(Modifier::BOLD);
    let mut spans = vec![Span::raw(" ")];
    let file_w = Line::from(mnemonic_spans(s.file_menu_label, base)).width() as u16;
    spans.extend(mnemonic_spans(s.file_menu_label, base));
    spans.push(Span::raw("   "));
    let settings_w = Line::from(mnemonic_spans(s.options_menu_label, base)).width() as u16;
    spans.extend(mnemonic_spans(s.options_menu_label, base));
    if let Some(st) = &app.status {
        spans.push(Span::raw("     "));
        let c = if st.is_ok() { th.ok } else { th.err };
        spans.push(Span::styled(st.text(s), Style::default().fg(c)));
        // Advertise the copy shortcut so the (mouse-unselectable) status text
        // can be grabbed — especially useful for long parse-error messages.
        spans.push(Span::styled(
            format!("  ({} {})", s.status_copy_key, s.status_copy_hint),
            Style::default().fg(th.dim),
        ));
    }
    // The last runner error (transport failure / failed assert / parse error)
    // rides here too, so it is never silently swallowed.
    //
    // `error_text`, not `error`: a request refused because a `# [Gen]` row
    // failed reports that in the reader's language, under the heading the
    // pre-flight check uses. And not at all when the status message beside it
    // is already saying it, word for word -- a refused send reports the same
    // finding through both channels (the check that saw it coming and the
    // response that carries the refusal), and printing it twice on one row
    // reads as two things having gone wrong.
    let error = { app.response.lock().unwrap().error_text(s) };
    let echoes_status = app.status.as_ref().is_some_and(|st| st.text(s) == error);
    if !error.is_empty() && !echoes_status {
        spans.push(Span::styled(
            format!("     {error}"),
            Style::default().fg(th.err).add_modifier(Modifier::BOLD),
        ));
    }
    f.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(th.panel)),
        area,
    );
    let file_x = area.x.saturating_add(1);
    if file_x < area.right() {
        app.push_mouse_hit(
            MouseLayer::Base,
            Rect::new(file_x, area.y, file_w.min(area.right() - file_x), 1),
            MouseHitTarget::MenuFile,
        );
    }
    let settings_x = file_x.saturating_add(file_w).saturating_add(3);
    if settings_x < area.right() {
        app.push_mouse_hit(
            MouseLayer::Base,
            Rect::new(
                settings_x,
                area.y,
                settings_w.min(area.right() - settings_x),
                1,
            ),
            MouseHitTarget::MenuSettings,
        );
    }
}

/// Icon prefix shown before a tab's name (in both the tab bar and the
/// Requests-list panel title): the ⎇ git-branch icon if the tab (or, for a
/// Workspace, the folder itself) was loaded from git, the folder icon if
/// it's bound to a Workspace — a git-downloaded Workspace tab shows both,
/// in that order.
fn tab_icons(col: &crate::collection::Collection) -> String {
    let mut icons = String::new();
    if col.git_origin.is_some() || col.workspace_downloaded_from_git {
        icons.push_str(GIT_ICON);
        icons.push(' ');
    }
    if col.workspace_root.is_some() {
        icons.push_str(FOLDER_ICON);
        icons.push(' ');
    }
    icons
}

/// The trailing "unsaved" pencil for a collection tab, or an empty string.
///
/// Every other unsaved change in the terminal UI announces itself where it
/// happened — a `✚` on an added request, a `✎` on an edited one, a `●` on a
/// report tab — but a *structural* change (a request reordered, deleted or
/// restored) belongs to no single request, so nothing on screen carried it. The
/// quit prompt still counted it, which left the user told they had unsaved work
/// and given nowhere to look for it. The tab is the right place: it is the unit
/// that prompt talks about, and for a Workspace tab it is the only row that
/// speaks for the files parked out of sight.
///
/// `unsaved_edit_count` rather than `has_unsaved_edits` for exactly that
/// reason — a workspace holding edits in a file it isn't currently showing is
/// still a tab that would lose something.
fn tab_dirty_marker(col: &crate::collection::Collection, s: &Strings) -> String {
    if col.unsaved_edit_count() > 0 {
        format!(" {}", s.tab_unsaved_marker)
    } else {
        String::new()
    }
}

pub(crate) fn draw_tabs(f: &mut Frame, area: Rect, app: &TuiApp, s: &Strings, th: &Theme) {
    // A *standalone* report strip tab always keeps focus on its body (the tab
    // bar is never a focus stop), so its tab-bar highlight is never lit. An
    // embedded report rides a collection tab, whose Tabs focus works normally.
    let focused = !app.active_is_strip_report() && app.focus == Pane::Tabs;
    let mk = |label: String, active: bool| -> Span {
        if active {
            Span::styled(
                format!(" {label} "),
                Style::default()
                    .bg(th.accent)
                    .fg(th.bg)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(format!(" {label} "), Style::default().fg(th.dim))
        }
    };
    // Build every tab span up front, tracking the running character offset so
    // the active tab's position within the full strip is known — that lets the
    // bar scroll horizontally to keep the active tab visible when the tabs
    // overflow the available width (otherwise later tabs are unreachable).
    let mut spans: Vec<Span> = Vec::new();
    let mut tab_hits: Vec<(usize, usize, usize)> = Vec::new();
    let mut pos = 0usize;
    let mut active_start = 0usize;
    let mut active_w = 0usize;
    for (i, col) in app.collections.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("│"));
            pos += 1;
        }
        // The tab's own name is persistent (renameable with F2) and never
        // changes when the user picks a different collection within a
        // Workspace — only the Requests-list panel title below reflects
        // that (see `draw_collection_left`).
        let name = if i == 0 {
            format!("{}{}", s.tab_request, tab_dirty_marker(col, s))
        } else {
            format!("{}{}{}", tab_icons(col), col.name, tab_dirty_marker(col, s))
        };
        let w = name.chars().count() + 2; // " {name} "
        if app.active_tab == i {
            active_start = pos;
            active_w = w;
        }
        tab_hits.push((i, pos, w));
        spans.push(mk(name, app.active_tab == i));
        pos += w;
    }
    // Standalone report tabs follow the collection tabs in the same strip
    // (unified index: `collections.len() + strip_slot`). Workspace-embedded
    // reports aren't in the strip (they ride inside their Workspace collection
    // tab), so they're skipped here. A leading icon distinguishes report tabs,
    // and a dirty marker flags unsaved source edits.
    let report_base = app.collections.len();
    for (slot, ri) in app.standalone_report_indices().into_iter().enumerate() {
        let rt = &app.reports[ri];
        spans.push(Span::raw("│"));
        pos += 1;
        // Unsaved edits get a trailing dot (with a leading space so it never
        // crowds the name); the report icon leads — the same 📊 icon the
        // Workspace tree uses for report files (`REPORT_ICON`), so a report
        // reads the same whether it's a standalone tab or a workspace row.
        let marker = if rt.report.dirty {
            format!(" {}", s.report_dirty_marker)
        } else {
            String::new()
        };
        let name = format!("{REPORT_ICON} {}{}", rt.report.name, marker);
        let idx = report_base + slot;
        let w = name.chars().count() + 2;
        if app.active_tab == idx {
            active_start = pos;
            active_w = w;
        }
        tab_hits.push((idx, pos, w));
        spans.push(mk(name, app.active_tab == idx));
        pos += w;
    }
    let total_w = pos;
    // Content width available inside the panel borders.
    let avail = area.width.saturating_sub(2) as usize;

    let (line, hit_scroll, hit_content_x, hit_content_w) = if total_w <= avail || avail == 0 {
        (Line::from(spans), 0usize, area.x.saturating_add(1), avail)
    } else {
        // Scroll so the active tab is fully visible. Reserve up to two columns
        // for the ‹ / › overflow markers when deciding the target window, so
        // the active tab never hides behind a marker.
        let target_w = avail.saturating_sub(2).max(1);
        let mut scroll = 0usize;
        if active_start + active_w > scroll + target_w {
            scroll = (active_start + active_w).saturating_sub(target_w);
        }
        if active_start < scroll {
            scroll = active_start;
        }
        // Mirror the collection-list URL scroll: a ‹ marks hidden tabs to the
        // left, a › hidden tabs to the right, each costing one column.
        let show_left = scroll > 0;
        let content_w_before_right = avail.saturating_sub(show_left as usize);
        let remaining = total_w.saturating_sub(scroll);
        let show_right = remaining > content_w_before_right;
        let content_w = content_w_before_right.saturating_sub(show_right as usize);
        let mut out: Vec<Span> = Vec::new();
        if show_left {
            out.push(Span::styled("\u{2039}", Style::default().fg(th.accent)));
        }
        out.extend(take_display(skip_display(spans, scroll), content_w));
        if show_right {
            out.push(Span::styled("\u{203a}", Style::default().fg(th.accent)));
        }
        let content_x = area.x + 1 + u16::from(show_left);
        (Line::from(out), scroll, content_x, content_w)
    };
    f.render_widget(
        Paragraph::new(line).block(panel(s.tabs_heading.to_string(), focused, th)),
        area,
    );
    let hit_y = area.y.saturating_add(1);
    for (idx, start, w) in tab_hits {
        let end = start + w;
        let win_start = hit_scroll;
        let win_end = hit_scroll + hit_content_w;
        let from = start.max(win_start);
        let to = end.min(win_end);
        if from < to {
            app.push_mouse_hit(
                MouseLayer::Base,
                Rect::new(
                    hit_content_x + (from - win_start) as u16,
                    hit_y,
                    (to - from) as u16,
                    1,
                ),
                MouseHitTarget::Tab(idx),
            );
        }
    }
}

pub(crate) fn draw_body(f: &mut Frame, area: Rect, app: &mut TuiApp, s: &Strings, th: &Theme) {
    // A *standalone* report strip tab takes the whole body (no
    // list/environment/response panels) — branch before the collection-tab
    // layout below, which indexes `app.collections[app.active_tab]` and would
    // panic on a report's unified tab index.
    if app.active_is_strip_report() {
        super::reports::draw_report_body(f, area, app, s, th);
        return;
    }
    // Otherwise it's a collection tab: always draw its left column (the request
    // list / Workspace file-tree). For a Workspace tab showing an *embedded*
    // report, the right column is the report body; otherwise it's the usual
    // request editor + response split.
    let cols =
        Layout::horizontal([Constraint::Length(app.list_width), Constraint::Min(10)]).split(area);
    let ci = app.active_tab;
    draw_collection_left(f, cols[0], app, ci, s, th);
    if let Some(idx) = app.active_report_index() {
        super::reports::draw_report_content(f, cols[1], app, idx, s, th);
        return;
    }
    let right = Layout::vertical([Constraint::Min(4), Constraint::Percentage(app.response_pct)])
        .split(cols[1]);
    draw_collection_main(f, right[0], app, ci, s, th);
    draw_response(f, right[1], app, ci, s, th);
}

pub(crate) fn draw_collection_left(
    f: &mut Frame,
    area: Rect,
    app: &TuiApp,
    ci: usize,
    s: &Strings,
    th: &Theme,
) {
    // Use the same split percentage as the right column so the divider between
    // the list and Environment panels lines up with the Main/Response divider
    // (and stays aligned when the response pane is resized with +/-).
    let panes = Layout::vertical([Constraint::Min(3), Constraint::Percentage(app.response_pct)])
        .split(area);

    // Entry list. For an ordinary tab this is the title-folder tree
    // (`col.rows()`); for a Workspace tab it's the real filesystem file-tree
    // with the open collection's requests inlined (`col.ws_rows()`). Both are
    // unified into `LeftRow` so a single loop lays them out — either way
    // deeply nested content stays a flat, scannable list.
    let focused = app.focus == Pane::List;
    let col = &app.collections[ci];
    let view_rows = LeftRow::build(col);
    let sel = col.list_cursor.min(view_rows.len().saturating_sub(1));
    // An active filter takes a one-line strip below the list, so it's obvious
    // the list is being narrowed (and by what) rather than mysteriously short —
    // the same treatment the Environments panel's filter gets. The strip is
    // kept while typing even with an empty query, so `/` visibly does
    // something before the first character is typed.
    let filtering = !col.list_query.is_empty() || (app.list_filter_typing && focused);
    let (list_area, filter_area) = if filtering {
        let parts = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(panes[0]);
        (parts[0], Some(parts[1]))
    } else {
        (panes[0], None)
    };
    // Classify every `{{ VAR }}` the requests reference so the list URLs can be
    // substituted and colour-coded by whether their value is loaded.
    let env = app.effective_env(ci);
    let smap = crate::request::subst_map(col, env.as_ref());
    // A request that computes values behaves differently from its neighbours --
    // it can fail before it is even sent, and its URL holds a value that does
    // not exist yet -- but the list said nothing about it, so the one request
    // in a collection that had a `# [Gen]` block looked exactly like the rest.
    // The column only appears when some request in this tab has one, so
    // collections that compute nothing keep the width for their URLs.
    let any_computed = col.entries.iter().any(|e| !e.generators.is_empty());
    // Columns available for the URL text (after the border, user-added marker
    // and the fixed method column). The selected row is shown highlighted
    // rather than with a leftmost caret, so no column is reserved for one.
    // Recorded so h-scrolling can be clamped to stop once the URL's end is
    // visible (no blank overscroll).
    // The computed column, when shown, takes two more of them.
    let url_w = list_area
        .width
        .saturating_sub(2 + 2 + 5 + if any_computed { 2 } else { 0 });
    app.list_scroll_w.set(url_w);
    // Scroll is measured against the SUBSTITUTED display length (what's shown).
    // Folder/Up/collection rows have no scrollable URL text. A row that shows a
    // request's name (title) instead of its URL isn't horizontally scrolled
    // (names are short display labels), so its scroll length is zero.
    let sel_len = view_rows
        .get(sel)
        .and_then(LeftRow::entry_idx)
        .and_then(|idx| col.entries.get(idx))
        .map(|e| {
            if crate::tree::entry_path(&e.title)
                .pop()
                .unwrap_or_default()
                .is_empty()
            {
                crate::request::subst_display(&e.url, &smap).chars().count()
            } else {
                0
            }
        })
        .unwrap_or(0);
    let max_scroll = sel_len.saturating_sub((url_w as usize).saturating_sub(1));
    let hscroll = (app.list_hscroll as usize).min(max_scroll);
    let items: Vec<ListItem> = view_rows
        .iter()
        .enumerate()
        .map(|(i, row)| match row {
            // Workspace filesystem folder with expand/collapse chevron and
            // depth-based indentation.
            LeftRow::WsFolder {
                name,
                depth,
                expanded,
            } => {
                let indent = "  ".repeat(*depth);
                let chevron = if *expanded {
                    COLLECTION_OPEN_ICON
                } else {
                    COLLECTION_CLOSED_ICON
                };
                ListItem::new(Line::from(Span::styled(
                    format!("{indent}{chevron} {name}/"),
                    Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
                )))
            }
            LeftRow::Collection {
                name,
                depth,
                open,
                loaded,
                edited,
            } => {
                let indent = "  ".repeat(*depth);
                let chevron = if *open {
                    COLLECTION_OPEN_ICON
                } else {
                    COLLECTION_CLOSED_ICON
                };
                // The loaded collection (the one with coloured requests) is
                // drawn in the accent colour so it clearly reads as the one in
                // focus; every other collection recedes to dim, matching its
                // dim request names.
                let colour = if *loaded { th.accent } else { th.dim };
                // The same pencil the requests use, in the same accent colour,
                // trailing rather than leading: a leading mark would push the
                // chevron out of the column its siblings line up in.
                let mut spans = vec![Span::styled(
                    format!("{indent}{chevron} {name}"),
                    Style::default().fg(colour).add_modifier(Modifier::BOLD),
                )];
                if *edited {
                    spans.push(Span::styled(
                        format!(" {}", s.tab_unsaved_marker),
                        Style::default().fg(th.accent),
                    ));
                }
                ListItem::new(Line::from(spans))
            }
            LeftRow::Report { name, depth } => {
                let indent = "  ".repeat(*depth);
                ListItem::new(Line::from(Span::styled(
                    format!("{indent}{REPORT_ICON} {name}"),
                    Style::default().fg(th.accent),
                )))
            }
            LeftRow::Environment { name, depth } => {
                let indent = "  ".repeat(*depth);
                ListItem::new(Line::from(Span::styled(
                    format!("{indent}{ENV_ICON} {name}"),
                    Style::default().fg(th.accent),
                )))
            }
            // A request of an expanded but not-loaded collection. Its name is
            // dim — the loaded collection is the one in focus — but the method
            // is coloured like everywhere else: which row is the POST is the
            // question the badge answers, and it is worth answering before the
            // file has been opened. The two-space pad lines the name up under
            // the loaded rows' names.
            LeftRow::WsRequestName {
                name,
                method,
                depth,
                edited,
                run,
            } => {
                let indent = "  ".repeat(*depth);
                // The pencil takes the two-space pad that otherwise lines these
                // names up under the loaded collection's, so a marked row keeps
                // the same width as an unmarked one and the methods stay in
                // their column.
                let marker = if *edited {
                    Span::styled(
                        format!("{} ", s.tab_unsaved_marker),
                        Style::default().fg(th.accent),
                    )
                } else {
                    Span::raw("  ".to_string())
                };
                ListItem::new(Line::from(vec![
                    Span::raw(indent),
                    marker,
                    Span::styled(
                        format!("{method:<5}"),
                        Style::default()
                            .fg(method_color(method))
                            .add_modifier(Modifier::BOLD),
                    ),
                    run_marker_span(*run, th),
                    Span::styled(name.clone(), Style::default().fg(th.dim)),
                ]))
            }
            LeftRow::Entry { idx, depth } => {
                let e = &col.entries[*idx];
                // Text the file could not be read at is not a request: it has
                // no method to colour and no URL to show. It gets a row of its
                // own so it is visible and repairable rather than silently
                // missing, and is marked so it is never mistaken for one that
                // would actually send.
                if e.is_unreadable() {
                    let indent = "  ".repeat(*depth);
                    let name = if e.title.trim().is_empty() {
                        s.entry_unreadable.to_string()
                    } else {
                        e.title.trim().to_string()
                    };
                    return ListItem::new(Line::from(vec![
                        Span::raw(indent),
                        Span::styled("\u{26a0} ", Style::default().fg(th.err)),
                        Span::styled(name, Style::default().fg(th.err)),
                        Span::styled(
                            format!(" [{}]", s.entry_unreadable),
                            Style::default().fg(th.dim),
                        ),
                    ]));
                }
                // A plus marks a request the user added by hand (in a real
                // collection); a pencil marks one edited away from its loaded
                // state — matching the environment-panel convention.
                let (marker, marker_fg) = if e.user_added {
                    ("\u{271a} ", th.ok)
                } else if e.modified {
                    ("\u{270e} ", th.accent)
                } else {
                    ("  ", th.text)
                };
                // Workspace request rows carry a `depth` that reflects their
                // position in the tree (collection depth + 1); non-workspace
                // rows are always depth 0.  Two spaces per level matches the
                // folder/collection indent above.
                let mut spans = Vec::new();
                if *depth > 0 {
                    spans.push(Span::raw("  ".repeat(*depth)));
                }
                spans.push(Span::styled(marker, Style::default().fg(marker_fg)));
                spans.push(Span::styled(
                    format!("{:<5}", e.method),
                    Style::default()
                        .fg(method_color(&e.method))
                        .add_modifier(Modifier::BOLD),
                ));
                // Pass/fail from the most recent "Run All" (Alt+F5); a
                // dotted marker while a run is still in progress; blank
                // until a batch run has actually covered this entry.
                spans.push(run_marker_span(e.last_run, th));
                if any_computed {
                    // ƒ, in the same violet the request preview paints computed
                    // substitutions in, so the two read as one idea.
                    spans.push(if e.generators.is_empty() {
                        Span::raw("  ")
                    } else {
                        Span::styled("\u{0192} ", Style::default().fg(th.computed))
                    });
                }
                // Show the request's name when it has one; otherwise fall back
                // to the URL. A title encodes a folder path (`Auth/Login`), and
                // those folders are already rows in the tree, so only the leaf
                // segment (the request's own name within its folder) is shown
                // here — never the redundant folder prefix.
                //
                // Unless the list is filtered: that view is flat, with no
                // folder rows left to supply the context, and two folders may
                // well hold a `Login` apiece. Then the whole title is the name.
                let name = if col.list_filter_active() {
                    e.title.trim().to_string()
                } else {
                    crate::tree::entry_path(&e.title).pop().unwrap_or_default()
                };
                if !name.is_empty() {
                    spans.push(Span::styled(name, Style::default().fg(th.text)));
                    ListItem::new(Line::from(spans))
                } else {
                    // The URL, with `{{ VAR }}` substituted + colour-coded by status.
                    let mut seen = SubstSeen::default();
                    let url_spans = highlight_spans(&e.url, &smap, th, &mut seen);
                    // Horizontally scroll only the selected row so its full (possibly
                    // long) URL can be read with ← / →; other rows show from the start.
                    // Arrow hints appear on whichever side still has hidden text so
                    // it's clear more can be scrolled into view in that direction.
                    if i == sel {
                        let avail = url_w as usize;
                        let show_left = hscroll > 0;
                        let content_w_before_right = avail.saturating_sub(show_left as usize);
                        let remaining = sel_len.saturating_sub(hscroll);
                        let show_right = remaining > content_w_before_right;
                        let content_w = content_w_before_right.saturating_sub(show_right as usize);
                        if show_left {
                            spans.push(Span::styled("\u{2039}", Style::default().fg(th.dim))); // ‹ = scrolled
                        }
                        spans.extend(take_display(skip_display(url_spans, hscroll), content_w));
                        if show_right {
                            spans.push(Span::styled("\u{203a}", Style::default().fg(th.dim)));
                            // › = more to the right
                        }
                    } else {
                        spans.extend(url_spans);
                    }
                    ListItem::new(Line::from(spans))
                }
            }
        })
        .collect();
    // A Workspace-bound tab with no collection chosen yet would otherwise
    // just show a blank list — a friendly hint (and `w`'s reminder) is much
    // less confusing than empty panels with no obvious next step.
    let items: Vec<ListItem> =
        if items.is_empty() && col.workspace_root.is_some() && col.path.is_none() {
            vec![ListItem::new(Line::styled(
                s.workspace_empty_state.to_string(),
                Style::default().fg(th.dim),
            ))]
        } else if items.is_empty() && col.list_filter_active() {
            // "The filter hid everything" and "this collection is empty" look
            // identical otherwise, and have completely different fixes. Two
            // rows rather than one sentence because a list row can't wrap, and
            // the panel is narrow enough that one line would be cut in half.
            vec![
                ListItem::new(Line::styled(
                    s.list_filter_no_matches.to_string(),
                    Style::default().fg(th.dim),
                )),
                ListItem::new(Line::styled(
                    s.list_filter_no_matches_hint.to_string(),
                    Style::default().fg(th.dim),
                )),
            ]
        } else {
            items
        };
    let title = if ci == 0 {
        s.tab_request.to_string()
    } else {
        // Unlike the tab bar (which always shows the tab's own, renameable
        // name), a Workspace-bound tab shows whichever collection file is
        // currently loaded here — this is the one name that's expected to
        // change every time the user picks a different collection within
        // the Workspace, without touching the tab's own name.
        let display_name = if col.workspace_root.is_some() {
            col.path
                .as_deref()
                .map(|p| collection_name_from_path(&p.to_string_lossy(), &col.name))
                .unwrap_or_else(|| col.name.clone())
        } else {
            col.name.clone()
        };
        format!("{}{}", tab_icons(col), display_name)
    };
    // No breadcrumb on either kind of tab: both draw a real expand/collapse
    // tree, so there is no single "current folder" to name — the open folders
    // are on the screen, indented, saying it better than a title could.
    // A tab with an environment shows that environment's name (green) in this
    // panel's title bar, so it's visible at a glance which environment its
    // requests will substitute from — the trailing "(v)" hints at the key that
    // opens the tab's full variables popup (works from any pane).
    //
    // Joined by a dim middot, the separator the Environment panel's own title
    // uses. It was a 🔗 back when an environment was *linked* to a collection as
    // a second layer over an app-wide active one, and the icon carried that
    // relationship. There is now exactly one environment per tab and nothing to
    // link, so the icon was naming a feature that no longer exists — and it
    // cost two columns of a title bar that is the first thing to run out of
    // room.
    let mut title_spans = vec![Span::styled(
        title.clone(),
        Style::default().fg(th.text).add_modifier(Modifier::BOLD),
    )];
    if let Some(env) = col
        .env_id
        .and_then(|id| app.global_envs.iter().find(|e| e.id == id))
    {
        let env_suffix = " (v)";
        title_spans.push(Span::styled(" \u{00b7} ", Style::default().fg(th.dim)));
        title_spans.push(Span::styled(
            env.name.clone(),
            Style::default().fg(th.ok).add_modifier(Modifier::BOLD),
        ));
        title_spans.push(Span::styled(env_suffix, Style::default().fg(th.dim)));
    }
    // The "w to browse" reminder used to be repeated here in the title bar as
    // well, on the theory that new users would notice it sooner next to the
    // folder icon. But the title already carries the collection name, the
    // folder breadcrumb and the tab's environment, so the hint was the first
    // thing squeezed out — present for a short name, silently absent for a long
    // one, which is worse than consistently living in one place. It now appears
    // only on the bottom border below, where it competes with hints instead of
    // with content.
    // Run/Run All hints live on this panel's bottom border (rather than the
    // global footer, which was getting overcrowded) since they act on
    // whichever collection is shown here regardless of which pane has focus.
    let run_key = if app.enhanced_keys { "^Enter/F5" } else { "F5" };
    let run_primary_hint = format!("{run_key} {}", s.foot_run);
    // In priority order: the last entry is the one dropped first when the panel
    // is too narrow (see `fit_border_hint`). The Workspace-browse hint is not
    // here — this border is only ~33 usable columns at the default panel width,
    // which the two run hints alone very nearly fill, so `w` would be dropped
    // in the common case. It lives in the footer instead (see `draw_footer`),
    // which spans the terminal.
    let hint_parts = [
        run_primary_hint.clone(),
        format!("Alt+F5 {}", s.foot_run_all),
    ];
    let run_hint = fit_border_hint(&hint_parts, " \u{00b7} ", list_area.width);
    // The "F5 run" words are clickable (see `MouseHitTarget::RunRequest`), so
    // the hit region has to track whatever `fit_border_hint` actually kept: on
    // a panel too narrow even for the run hint there is nothing on screen to
    // click, and a region over blank border would be a trap.
    let run_hit_w = if run_hint.starts_with(run_primary_hint.as_str()) {
        (Line::from(run_primary_hint.clone())
            .width()
            .min(u16::MAX as usize) as u16)
            .min(list_area.width.saturating_sub(2))
    } else {
        0
    };
    // An unfocused border is structure, not text: `line` rather than `dim` so a
    // theme can quieten its panel edges without also dimming the words it uses
    // `dim` for (see `theme::Theme::line`).
    let border = if focused { th.accent } else { th.line };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border))
        .title(Line::from(title_spans))
        .style(Style::default().bg(th.panel))
        .title_bottom(Line::styled(run_hint, Style::default().fg(th.dim)));
    let list = List::new(items).block(block).highlight_style(
        Style::default()
            .bg(th.accent)
            .fg(th.bg)
            .add_modifier(Modifier::BOLD),
    );
    // The viewport is carried across frames (see `ListScroll`), tagged with
    // this tab so another tree's scroll position doesn't leak into it.
    let sel = if view_rows.is_empty() {
        None
    } else {
        Some(sel)
    };
    let list_offset =
        app.list_scroll
            .render_ctx(f, list_area, list, sel, view_rows.len(), ci as u64);
    let list_inner = Rect {
        x: list_area.x.saturating_add(1),
        y: list_area.y.saturating_add(1),
        width: list_area.width.saturating_sub(2),
        height: list_area.height.saturating_sub(2),
    };
    app.push_mouse_hit(
        MouseLayer::Base,
        list_inner,
        MouseHitTarget::FocusPane(Pane::List),
    );
    app.push_mouse_hit(
        MouseLayer::Base,
        list_inner,
        MouseHitTarget::Scroll(MouseScrollTarget::List),
    );
    let first = list_offset;
    let visible = list_inner.height as usize;
    for row in first..view_rows.len().min(first + visible) {
        app.push_mouse_hit(
            MouseLayer::Base,
            Rect::new(
                list_inner.x,
                list_inner.y + (row - first) as u16,
                list_inner.width,
                1,
            ),
            MouseHitTarget::SelectListRow(row),
        );
    }
    if run_hit_w > 0 {
        app.push_mouse_hit(
            MouseLayer::Base,
            Rect::new(
                list_area.x.saturating_add(1),
                list_area.y + list_area.height.saturating_sub(1),
                run_hit_w,
                1,
            ),
            MouseHitTarget::RunRequest,
        );
    }
    if let Some(strip) = filter_area {
        let mut spans = vec![
            Span::styled(s.list_filter_label, Style::default().fg(th.dim)),
            Span::styled(
                col.list_query.clone(),
                Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
            ),
        ];
        // While typing, a block cursor marks where the next character lands —
        // the strip is the only thing with focus, so without it there is no
        // sign the keyboard is being captured.
        if app.list_filter_typing && focused {
            spans.push(Span::styled(
                "\u{2588}",
                Style::default()
                    .fg(th.accent)
                    .add_modifier(Modifier::SLOW_BLINK),
            ));
        }
        // A filter that matches nothing leaves an empty list, which on its own
        // reads as "this collection is empty" — the list itself says which of
        // the two it is (see the empty-state rows above), so the strip only has
        // to carry the query.
        f.render_widget(
            Paragraph::new(Line::from(spans)).style(Style::default().bg(th.panel)),
            strip,
        );
    }

    // Environment panel
    draw_env_panel(f, panes[1], app, s, th);
}

/// The Environments panel's pinned first line: which environment the next run
/// will substitute from.
///
/// The panel is a scrolling list — with a few hundred environments in it (a
/// whole Postman workspace imports that many), the one with the checkmark is
/// almost never on screen, and a filter can hide it outright. The answer to
/// "what am I running against?" must not depend on scrolling to find it, so it
/// is pinned above the list and drawn even when nothing is active: "nothing is
/// active" is the answer people most need to be told, and a line that comes and
/// goes would shift the list under the cursor.
fn active_env_line(app: &TuiApp, s: &Strings, th: &Theme, width: u16) -> Line<'static> {
    let active = app
        .collections
        .get(app.active_tab)
        .and_then(|c| c.env_id)
        .and_then(|id| app.global_envs.iter().find(|e| e.id == id));
    let mut spans = vec![Span::styled(
        s.env_active_label,
        Style::default().fg(th.dim),
    )];
    match active {
        Some(env) => {
            let icon = if env.git_origin.is_some() {
                format!("{GIT_ICON} ")
            } else {
                String::new()
            };
            // Room for the label, the checkmark and the icon; anything left
            // over is the name, tail-elided so the start (which is what tells
            // two environments apart) always survives.
            let used = s.env_active_label.chars().count() + 2 + icon.chars().count();
            let avail = (width as usize).saturating_sub(used);
            spans.push(Span::styled(
                format!("\u{2713} {icon}{}", elide(&env.name, avail)),
                Style::default().fg(th.ok).add_modifier(Modifier::BOLD),
            ));
        }
        None => spans.push(Span::styled(s.env_active_none, Style::default().fg(th.dim))),
    }
    Line::from(spans)
}

/// Truncate `text` to `max` columns, marking the cut with an ellipsis.
fn elide(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let keep = max.saturating_sub(1);
    text.chars()
        .take(keep)
        .chain(std::iter::once('\u{2026}'))
        .collect()
}

pub(crate) fn draw_env_panel(f: &mut Frame, area: Rect, app: &TuiApp, s: &Strings, th: &Theme) {
    let focused = app.focus == Pane::GlobalEnv;
    // The activate/deactivate hint lives on this panel's bottom border (same
    // convention as the Requests list's Run/Run All hint) since it acts on
    // whichever row is selected here, regardless of which pane has focus.
    //
    // Built as a list in priority order and fitted to the border, because this
    // hint had no width check at all: on a narrow panel ratatui simply clipped
    // it, leaving "g go to act" hanging mid-word.
    let mut hint_parts = vec![
        format!("a {}", s.foot_env_activate),
        format!("/ {}", s.foot_env_filter),
    ];
    let source = app.effective_env_source();
    let source_label = match source {
        crate::env_panel::EnvSource::Both => s.env_source_all,
        crate::env_panel::EnvSource::Global => s.env_source_global,
        crate::env_panel::EnvSource::Workspace => s.env_source_workspace,
    };
    // With hundreds of rows the active environment is rarely on screen, and it
    // is the one people want back most often. Announced only when something is
    // active, so the key is never advertised with nowhere to go.
    if app.collections[app.active_tab].env_id.is_some() {
        hint_parts.push(format!("g {}", s.foot_env_goto_active));
    }
    let title = if app.has_workspace_env_source() {
        // The panel title says *which* source is showing, but nothing said the
        // filter was yours to change — the key was only in the help screen, so
        // a list that looked short for no reason stayed that way. Announced
        // only when there is a workspace to switch between: with global
        // environments alone the key does nothing, and offering it would be a
        // false lead.
        hint_parts.push(format!("o {}", s.foot_env_source));
        format!("{} · {}", s.env_heading, source_label)
    } else {
        s.env_heading.to_string()
    };
    let activate_hint = fit_border_hint(&hint_parts, "  ", area.width);
    let block = panel(title, focused, th)
        .title_bottom(Line::styled(activate_hint, Style::default().fg(th.dim)));
    let rows = app.env_rows();
    if rows.is_empty() {
        let all_rows =
            crate::env_panel::rows(&app.global_envs, &app.workspace_env_files(), "", source);
        let any_rows = crate::env_panel::rows(
            &app.global_envs,
            &app.workspace_env_files(),
            "",
            crate::env_panel::EnvSource::Both,
        );
        // There are now three empty states with different fixes: load or create
        // any environment, switch the source toggle, or clear/narrow the text
        // filter. Say which one applies rather than sending the user to the
        // wrong control.
        let (first, hint) = if any_rows.is_empty() {
            (
                s.env_no_envs.to_string(),
                format!("{} \u{2192} {}", s.file_menu, s.load_environment),
            )
        } else if all_rows.is_empty() {
            (
                format!("{}{}", s.env_source_label, source_label),
                s.env_source_no_matches.to_string(),
            )
        } else {
            (
                format!("{}{}", s.env_filter_label, app.env_query),
                s.env_filter_no_matches.to_string(),
            )
        };
        let p = Paragraph::new(vec![
            active_env_line(app, s, th, area.width.saturating_sub(2)),
            Line::styled(first, Style::default().fg(th.dim)),
            Line::styled(hint, Style::default().fg(th.dim)),
        ])
        .block(block)
        .wrap(Wrap { trim: false });
        f.render_widget(p, area);
        let inner = Rect {
            x: area.x.saturating_add(1),
            y: area.y.saturating_add(1),
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };
        app.push_mouse_hit(
            MouseLayer::Base,
            inner,
            MouseHitTarget::FocusPane(Pane::GlobalEnv),
        );
        return;
    }
    // An active filter takes a one-line strip below the list, so it's obvious
    // the list is being narrowed (and by what) rather than mysteriously short —
    // the same treatment the file browser's and Help's filters get.
    let show_source_strip =
        app.has_workspace_env_source() && source != crate::env_panel::EnvSource::Both;
    let (list_area, filter_area) =
        if app.env_query.is_empty() && !(app.env_filter_typing && focused) && !show_source_strip {
            (area, None)
        } else {
            let parts = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(area);
            (parts[0], Some(parts[1]))
        };
    let sel = app.global_env_idx.min(rows.len().saturating_sub(1));
    // Columns available for the name text (after the border, the leftmost
    // pencil column and the active-marker column). The selected row is shown
    // highlighted rather than with a leftmost caret, so no column is reserved
    // for one. Used to clamp scrolling.
    let text_w = list_area.width.saturating_sub(2 + 2 + 2);
    app.global_env_scroll_w.set(text_w);
    let sel_len = rows.get(sel).map(|r| r.name.chars().count()).unwrap_or(0);
    let max_scroll = sel_len.saturating_sub((text_w as usize).saturating_sub(1));
    let hscroll = (app.global_env_hscroll as usize).min(max_scroll);
    let items: Vec<ListItem> = rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let env = row
                .env_id()
                .and_then(|id| app.global_envs.iter().find(|e| e.id == id));
            let tab_env = app.collections[app.active_tab].env_id;
            let is_active = row.env_id().is_some() && tab_env == row.env_id();
            // Active: green name + a checkmark marker; git origin shows the
            // same ⎇ icon convention used elsewhere.
            let (marker, marker_fg) = if is_active {
                ("\u{2713} ", th.ok)
            } else {
                ("  ", th.dim)
            };
            // A workspace environment that hasn't been opened yet is dimmed:
            // it is a file the panel is offering, not something loaded that
            // could be activated or edited until Enter opens it.
            let name_color = if is_active {
                th.ok
            } else if env.is_none() {
                th.dim
            } else {
                th.text
            };
            let selected = i == sel;
            let mark_fg = if selected { th.bg } else { marker_fg };
            // A pencil in the leftmost column flags an environment with unsaved
            // (added or modified) variables — placed left of the name so it
            // matches the Requests list's modified/added marker convention
            // (and stays put rather than trailing a scrolling name).
            let dirty = env.is_some_and(|e| app.changed_env_count(e.id) > 0);
            let (pencil, pencil_fg) = if dirty {
                ("\u{270e} ", th.accent)
            } else {
                ("  ", th.dim)
            };
            let pencil_fg = if selected { th.bg } else { pencil_fg };
            // The two sources this panel merges are told apart by a leading
            // icon: ⌂ for "from the open workspace folder", ⎇ for "from a git
            // remote". A plain loaded environment gets neither.
            let prefix = if row.workspace {
                format!("{WORKSPACE_ICON} ")
            } else if env.is_some_and(|e| e.git_origin.is_some()) {
                format!("{GIT_ICON} ")
            } else {
                String::new()
            };
            let mut spans = vec![
                Span::styled(pencil, Style::default().fg(pencil_fg)),
                Span::styled(marker, Style::default().fg(mark_fg)),
            ];
            let full = format!("{prefix}{}", row.name);
            if selected {
                // Same truncate-with-arrow-hints convention as the Requests
                // list / entries popup: scroll the whole name so a very long
                // one can still be read end-to-end.
                let avail = text_w as usize;
                let show_left = hscroll > 0;
                let content_w_before_right = avail.saturating_sub(show_left as usize);
                let remaining = sel_len.saturating_sub(hscroll);
                let show_right = remaining > content_w_before_right;
                let content_w = content_w_before_right.saturating_sub(show_right as usize);
                let visible: String = full.chars().skip(hscroll).take(content_w).collect();
                let mut text = String::new();
                if show_left {
                    text.push('\u{2039}');
                }
                text.push_str(&visible);
                if show_right {
                    text.push('\u{203a}');
                }
                let fg = if selected { th.bg } else { name_color };
                spans.push(Span::styled(text, Style::default().fg(fg)));
            } else {
                spans.push(Span::styled(full, Style::default().fg(name_color)));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();
    // The block is rendered here rather than through the list, so the first
    // row inside the border can be held back for the pinned active line.
    let inner_all = block.inner(list_area);
    f.render_widget(block, list_area);
    let (pin_area, items_area) = if inner_all.height > 1 {
        let parts = Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).split(inner_all);
        (Some(parts[0]), parts[1])
    } else {
        (None, inner_all)
    };
    if let Some(pin) = pin_area {
        f.render_widget(Paragraph::new(active_env_line(app, s, th, pin.width)), pin);
    }
    let list = List::new(items)
        .highlight_style(Style::default().bg(th.accent).add_modifier(Modifier::BOLD));
    let env_offset = app
        .env_list_scroll
        .render(f, items_area, list, Some(sel), rows.len());
    if let Some(strip) = filter_area {
        // While typing, a block cursor marks where the next character lands —
        // the strip is the only thing with focus, so without it there is no
        // sign the keyboard is being captured.
        let mut spans = vec![
            Span::styled(s.env_source_label, Style::default().fg(th.dim)),
            Span::styled(source_label, Style::default().fg(th.accent)),
            Span::raw("  "),
            Span::styled(s.env_filter_label, Style::default().fg(th.dim)),
            Span::styled(
                app.env_query.clone(),
                Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
            ),
        ];
        // Only while the panel actually holds the keyboard: the mode flag
        // outlives a Tab away from here, and a cursor blinking in a pane that
        // no longer captures keys advertises a capture that isn't happening.
        if app.env_filter_typing && focused {
            spans.push(Span::styled(
                "\u{2588}",
                Style::default()
                    .fg(th.accent)
                    .add_modifier(Modifier::SLOW_BLINK),
            ));
        }
        f.render_widget(
            Paragraph::new(Line::from(spans)).style(Style::default().bg(th.panel)),
            strip,
        );
    }
    app.push_mouse_hit(
        MouseLayer::Base,
        inner_all,
        MouseHitTarget::FocusPane(Pane::GlobalEnv),
    );
    app.push_mouse_hit(
        MouseLayer::Base,
        inner_all,
        MouseHitTarget::Scroll(MouseScrollTarget::GlobalEnv),
    );
    // Clicking the pinned line goes to the active environment's row — the
    // reason to look at it is usually to get back to it.
    if let Some(pin) = pin_area
        && let Some(row) = rows.iter().position(|r| {
            r.env_id().is_some() && r.env_id() == app.collections[app.active_tab].env_id
        })
    {
        app.push_mouse_hit(
            MouseLayer::Base,
            pin,
            MouseHitTarget::SelectGlobalEnvRow(row),
        );
    }
    let first = env_offset;
    let visible = items_area.height as usize;
    for row in first..rows.len().min(first + visible) {
        app.push_mouse_hit(
            MouseLayer::Base,
            Rect::new(
                items_area.x,
                items_area.y + (row - first) as u16,
                items_area.width,
                1,
            ),
            MouseHitTarget::SelectGlobalEnvRow(row),
        );
    }
}

/// The popup answering "what is `{{ VAR }}` worth right now?" for the active
/// tab (opened via Enter on a Global Environments list row, or `v` anywhere).
///
/// Two groups, because substitution reads two sources:
/// [`crate::request::collection_vars`] is the environment's variables
/// **overridden by** the tab's capture pool. The environment's rows come first
/// and keep the Environment panel's rendering — a status dot per variable
/// (orange=loading, cyan=literal, green=loaded, red=failed), a marker column
/// (➕ user-added, ✎ modified), and horizontal scrolling of the selected row's
/// `key = value` text with ‹/› arrow hints. The capture group follows, masked
/// until `m` and not selectable: there is nothing about a capture to edit,
/// reload or revert.
///
/// An environment row that a capture shadows is marked, since the value printed
/// beside it is then *not* the one that gets sent — the popup listed exactly
/// that misleading row, and only that row, before the capture group existed.
/// The popup also opens with no environment at all, which the `v` key used to
/// refuse; a tab can have captures without one.
/// A group heading inside the Variables popup: the label centred in a hairline
/// spanning the row.
///
/// Centred rather than left-aligned because the variable rows are themselves
/// left-aligned — a label starting at the same column as the content reads as
/// one more row of it, which is how the first version of this got lost among
/// the variables it was introducing.
///
/// The rule is drawn *through* the row rather than under the label.
/// A `ListItem`'s style is painted across the whole width of its row, so
/// `Modifier::UNDERLINED` drew a line the full width of the popup along the
/// bottom of the heading — a divider adrift between the heading and the values
/// it introduces, rather than part of the heading itself.
fn vars_group_header<'a>(label: &str, width: u16, th: &Theme) -> ListItem<'a> {
    let rule_w = (width as usize).saturating_sub(label.chars().count() + 2);
    let left = rule_w / 2;
    let line = Style::default().fg(th.line);
    ListItem::new(Line::from(vec![
        Span::styled("\u{2500}".repeat(left), line),
        Span::styled(
            format!(" {label} "),
            Style::default().fg(th.dim).add_modifier(Modifier::BOLD),
        ),
        Span::styled("\u{2500}".repeat(rule_w - left), line),
    ]))
}

pub(crate) fn draw_env_popup(
    f: &mut Frame,
    app: &TuiApp,
    popup: &EnvPopupState,
    s: &Strings,
    th: &Theme,
) {
    let env = app.global_envs.iter().find(|e| Some(e.id) == popup.env_id);
    // Captures belong to a collection, and the popup is always about one tab's
    // variables, so the pool comes from the active tab rather than from
    // whichever environment happens to be shown.
    let captures = app
        .collections
        .get(app.active_tab)
        .map(|c| crate::vars_view::capture_rows(c, env))
        .unwrap_or_default();
    let vars: &[crate::environment::EnvVar] = env.map(|e| e.vars.as_slice()).unwrap_or(&[]);
    let area = centered_rect(78, 20.min(f.area().height.saturating_sub(2)), f.area());
    f.render_widget(Clear, area);
    let title = match env {
        Some(e) if e.git_origin.is_some() => format!("{} — {GIT_ICON} {}", s.vars_heading, e.name),
        Some(e) => format!("{} — {}", s.vars_heading, e.name),
        None => s.vars_heading.to_string(),
    };
    if vars.is_empty() && captures.is_empty() {
        let block = panel(title, true, th);
        let p = Paragraph::new(Line::styled(
            if env.is_some() {
                s.env_no_env.to_string()
            } else {
                s.vars_none.to_string()
            },
            Style::default().fg(th.dim),
        ))
        .block(block)
        .wrap(Wrap { trim: false });
        f.render_widget(p, area);
        return;
    }
    let sel = popup.idx.min(vars.len().saturating_sub(1));
    // Columns available for the `key = value` text (after the border,
    // highlight symbol, marker and status dot); used to clamp scrolling.
    let text_w = area.width.saturating_sub(2 + 2 + 2 + 2);
    popup.scroll_w.set(text_w);
    let sel_len = vars
        .get(sel)
        .map(|v| v.key.chars().count() + 3 + v.display_value().chars().count())
        .unwrap_or(0);
    let max_scroll = sel_len.saturating_sub((text_w as usize).saturating_sub(1));
    let hscroll = (popup.hscroll as usize).min(max_scroll);
    let mut items: Vec<ListItem> = vars
        .iter()
        .enumerate()
        .map(|(i, v)| {
            // Status dot, colour-matched to the request substitution
            // scheme: orange = loading, cyan = literal, green = loaded
            // from a source (env/1Password/SSM), red = failed to resolve.
            let dot = if v.loading {
                th.pending
            } else if v.resolved {
                match v.source {
                    ValueSource::Literal => th.subst,
                    _ => th.ok,
                }
            } else {
                th.err
            };
            let val_color = if v.resolved { th.text } else { th.pending };
            let shown = if v.loading {
                s.env_loading.to_string()
            } else {
                v.display_value()
            };
            // Marker column (left of the status dot): a plus marks a
            // hand-added variable; otherwise a pencil marks a value the
            // user has edited away from its loaded value.
            let (marker, marker_fg) = if v.user_added {
                ("\u{271a} ", th.ok)
            } else if v.modified {
                ("\u{270e} ", th.accent)
            } else {
                ("  ", th.dim)
            };
            // The selected row is highlighted with a background only (see
            // `highlight_style` below), so text spans get a legible dark
            // foreground here while the STATUS DOT keeps its own colour —
            // that colour must stay visible even when the row is selected.
            let selected = i == sel;
            let mark_fg = if selected { th.bg } else { marker_fg };
            let mut spans = vec![
                Span::styled(marker, Style::default().fg(mark_fg)),
                Span::styled("● ", Style::default().fg(dot)),
            ];
            if selected {
                // The selected row scrolls its whole `key = value` so long
                // entries can be read end-to-end (rendered as one span in
                // the highlight foreground). Arrow hints appear on
                // whichever side still has hidden text.
                let combined = format!("{} = {}", v.key, shown);
                let avail = text_w as usize;
                let show_left = hscroll > 0;
                let content_w_before_right = avail.saturating_sub(show_left as usize);
                let remaining = sel_len.saturating_sub(hscroll);
                let show_right = remaining > content_w_before_right;
                let content_w = content_w_before_right.saturating_sub(show_right as usize);
                let visible: String = combined.chars().skip(hscroll).take(content_w).collect();
                let mut text = String::new();
                if show_left {
                    text.push('\u{2039}');
                }
                text.push_str(&visible);
                if show_right {
                    text.push('\u{203a}');
                }
                spans.push(Span::styled(text, Style::default().fg(th.bg)));
            } else {
                spans.push(Span::styled(v.key.clone(), Style::default().fg(th.text)));
                spans.push(Span::styled(" = ", Style::default().fg(th.dim)));
                spans.push(Span::styled(shown, Style::default().fg(val_color)));
            }
            // A capture of the same name wins over this row (see
            // `request::collection_vars`), so the value beside it is not the one
            // that gets sent. Saying so is the whole point of listing captures
            // here: without the note the row is not merely incomplete, it is
            // wrong, and it was wrong before this view existed.
            if captures.iter().any(|c| c.shadows_env && c.key == v.key) {
                spans.push(Span::styled(
                    format!(" {}", s.vars_overridden),
                    Style::default().fg(if selected { th.bg } else { th.pending }),
                ));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();
    // Width available to a group heading: the popup less its borders, the
    // column `highlight_symbol` reserves on every row, and a matching gap on
    // the right so the rule is inset by the same amount at both ends.
    let group_w = area.width.saturating_sub(6);
    // Rows above the first variable, which the selection and the mouse map both
    // have to step over to reach it.
    let header_rows = usize::from(!vars.is_empty());
    if header_rows > 0 {
        items.insert(0, vars_group_header(s.vars_group_env, group_w, th));
    }
    if !captures.is_empty() {
        items.push(vars_group_header(s.vars_group_captures, group_w, th));
        for c in &captures {
            items.push(ListItem::new(Line::from(vec![
                Span::styled("  ", Style::default().fg(th.dim)),
                // Green: a capture is a value that was resolved from a live
                // response, which is what `SubstKind::Loaded` colours.
                Span::styled("● ", Style::default().fg(th.ok)),
                Span::styled(c.key.clone(), Style::default().fg(th.text)),
                Span::styled(" = ", Style::default().fg(th.dim)),
                Span::styled(
                    crate::vars_view::shown_value(&c.value, popup.reveal),
                    Style::default().fg(th.ok),
                ),
            ])));
        }
    } else if !vars.is_empty() {
        items.push(ListItem::new(Line::styled(
            format!("  {}", s.vars_no_captures),
            Style::default().fg(th.dim),
        )));
    }
    let items_len = items.len();
    let list = List::new(items)
        .block(panel(title, true, th))
        // Background + bold only (no fg): patching fg would overwrite the
        // status dot's colour, which must remain visible when selected.
        .highlight_style(Style::default().bg(th.accent).add_modifier(Modifier::BOLD))
        .highlight_symbol("› ");
    // Tagged with the environment: opening a different one shows it from the
    // top rather than wherever the last one happened to be scrolled to.
    let var_offset = app.env_var_scroll.render_ctx(
        f,
        area,
        list,
        (!vars.is_empty()).then_some(sel + header_rows),
        items_len,
        popup.env_id.unwrap_or(0),
    );
    app.set_mouse_layer(MouseLayer::Overlay);
    let inner = Rect {
        x: area.x.saturating_add(1),
        y: area.y.saturating_add(1),
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(2),
    };
    app.push_mouse_hit(
        MouseLayer::Overlay,
        inner,
        MouseHitTarget::Scroll(MouseScrollTarget::OverlayList),
    );
    let first = var_offset;
    let visible = inner.height as usize;
    // Only the environment rows are clickable — see `on_key_env_popup`, where
    // the selection deliberately stops at the end of them. `first` counts list
    // items, so the group heading has to be skipped to get back to a variable.
    for item in first..(vars.len() + header_rows).min(first + visible) {
        let Some(var) = item.checked_sub(header_rows) else {
            continue;
        };
        app.push_mouse_hit(
            MouseLayer::Overlay,
            Rect::new(inner.x, inner.y + (item - first) as u16, inner.width, 1),
            MouseHitTarget::OverlayRow(var),
        );
    }
}

/// The colour for a substitution of the given [`SubstKind`].
fn subst_color(kind: crate::request::SubstKind, th: &Theme) -> Color {
    use crate::request::SubstKind;
    match kind {
        SubstKind::Literal => th.subst,     // cyan
        SubstKind::Loaded => th.ok,         // green
        SubstKind::Computed => th.computed, // violet: a value it will have, once sent
        SubstKind::Pending => th.pending,   // orange
        SubstKind::Failed => th.err,        // red
        SubstKind::Undefined => th.err,     // red
    }
}

/// Tracks which [`SubstKind`]s were actually rendered while highlighting a
/// request's text, so the status legend can show only the dots that are
/// relevant to it instead of all four unconditionally.
#[derive(Default)]
struct SubstSeen {
    loaded: bool,
    literal: bool,
    pending: bool,
    failed: bool,
    /// At least one referenced `{{ VAR }}` is defined nowhere at all.
    undefined: bool,
    /// At least one `{{ VAR }}` is computed by the request's `# [Gen]` block.
    computed: bool,
}

impl SubstSeen {
    fn mark(&mut self, kind: crate::request::SubstKind) {
        use crate::request::SubstKind;
        match kind {
            SubstKind::Loaded => self.loaded = true,
            SubstKind::Computed => self.computed = true,
            SubstKind::Literal => self.literal = true,
            SubstKind::Pending => self.pending = true,
            SubstKind::Failed => self.failed = true,
            SubstKind::Undefined => self.undefined = true,
        }
    }

    fn any(&self) -> bool {
        self.loaded
            || self.literal
            || self.pending
            || self.failed
            || self.undefined
            || self.computed
    }
}

/// Split one line of raw request text into styled spans, colour-coding each
/// *known* `{{ VAR }}` by its resolution status: a resolved value is substituted
/// (green = loaded from a source, cyan = literal); an unavailable one keeps the
/// `{{ VAR }}` placeholder (orange = loading, red = failed / not initialised).
/// A placeholder nothing defines keeps its braces too and is painted red.
/// Marks `seen` with the
/// status of every known variable that was rendered.
/// Repaint a line's ordinary text without touching what `highlight_spans`
/// deliberately coloured: a substituted `{{ var }}` keeps its status colour
/// (that is the whole point of the legend), everything else takes `to`.
fn recolor_base(
    spans: Vec<Span<'static>>,
    to: Color,
    bold: bool,
    base: Color,
) -> Vec<Span<'static>> {
    spans
        .into_iter()
        .map(|mut sp| {
            if sp.style.fg.is_none() || sp.style.fg == Some(base) {
                sp.style = sp.style.fg(to);
            }
            if bold {
                sp.style = sp.style.add_modifier(Modifier::BOLD);
            }
            sp
        })
        .collect()
}

fn highlight_spans(
    text: &str,
    vars: &std::collections::HashMap<String, crate::request::SubstInfo>,
    th: &Theme,
    seen: &mut SubstSeen,
) -> Vec<Span<'static>> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        let Some(close_rel) = rest[open + 2..].find("}}") else {
            break;
        };
        let close = open + 2 + close_rel; // index of the closing "}}"
        let end = close + 2; // just past "}}"
        let inner = rest[open + 2..close].trim();
        if open > 0 {
            spans.push(Span::styled(
                rest[..open].to_string(),
                Style::default().fg(th.text),
            ));
        }
        match vars.get(inner) {
            Some(info) => {
                seen.mark(info.kind);
                let color = subst_color(info.kind, th);
                match &info.shown {
                    // Resolved: show the value in its status colour.
                    Some(val) => {
                        spans.push(Span::styled(val.clone(), Style::default().fg(color)));
                    }
                    // Unavailable: keep `{{ VAR }}` in its status colour.
                    None => {
                        spans.push(Span::styled(
                            rest[open..end].to_string(),
                            Style::default().fg(color),
                        ));
                    }
                }
            }
            // Defined nowhere: kept as `{{ VAR }}` and painted as the error it
            // is. Drawing these in the default colour made an undefined
            // variable the one broken thing on screen that looked fine.
            None => {
                seen.mark(crate::request::SubstKind::Undefined);
                spans.push(Span::styled(
                    rest[open..end].to_string(),
                    Style::default().fg(subst_color(crate::request::SubstKind::Undefined, th)),
                ));
            }
        }
        rest = &rest[end..];
    }
    if !rest.is_empty() {
        spans.push(Span::styled(rest.to_string(), Style::default().fg(th.text)));
    }
    spans
}

/// Drop the first `skip` displayed characters from a run of spans (used to apply
/// horizontal scrolling to the coloured, substituted collection-list URL).
fn skip_display(spans: Vec<Span<'static>>, mut skip: usize) -> Vec<Span<'static>> {
    if skip == 0 {
        return spans;
    }
    let mut out: Vec<Span<'static>> = Vec::new();
    for sp in spans {
        let len = sp.content.chars().count();
        if skip >= len {
            skip -= len;
            continue;
        }
        if skip > 0 {
            let kept: String = sp.content.chars().skip(skip).collect();
            out.push(Span::styled(kept, sp.style));
            skip = 0;
        } else {
            out.push(sp);
        }
    }
    out
}

/// Keep only the first `take` displayed characters from a run of spans,
/// dropping everything after. Used together with [`skip_display`] to reserve
/// a column for a "more text this way" arrow hint when a horizontally
/// scrolled line is still truncated on the right.
fn take_display(spans: Vec<Span<'static>>, mut take: usize) -> Vec<Span<'static>> {
    let mut out: Vec<Span<'static>> = Vec::new();
    for sp in spans {
        if take == 0 {
            break;
        }
        let len = sp.content.chars().count();
        if len <= take {
            take -= len;
            out.push(sp);
        } else {
            let kept: String = sp.content.chars().take(take).collect();
            out.push(Span::styled(kept, sp.style));
            take = 0;
        }
    }
    out
}

/// Word-wrap `text` to `width` columns, never splitting a word across lines
/// unless the word alone is longer than `width` (in which case it's
/// hard-broken so it doesn't just overflow the box). Unlike `wrap_line`
/// (used for raw Request/Response body text, where character-exact
/// wrapping is correct), Help popup descriptions are prose, so wrapping on
/// word boundaries reads far more naturally.
pub(crate) fn word_wrap(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return vec![text.to_string()];
    }
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if word.chars().count() > width {
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            let mut rest = word;
            while rest.chars().count() > width {
                let take: String = rest.chars().take(width).collect();
                let take_len = take.len();
                lines.push(take);
                rest = &rest[take_len..];
            }
            cur = rest.to_string();
            continue;
        }
        let candidate_len = if cur.is_empty() {
            word.chars().count()
        } else {
            cur.chars().count() + 1 + word.chars().count()
        };
        if candidate_len > width {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

/// A section-heading line for the Help popup: the title flanked by thin
/// grey horizontal rules filling the rest of `width`, e.g.
/// "── Navigation ─────────────────────". Used instead of a bold heading
/// line + a following blank line, so each titled section costs one line
/// instead of two while still reading as clearly divided from the section
/// above/below it.
pub(crate) fn help_section_divider(title: &str, width: usize, th: &Theme) -> Line<'static> {
    const LEFT_RULE: usize = 2;
    let title_w = Span::raw(title.to_string()).width();
    let right_rule = width.saturating_sub(LEFT_RULE + 2 + title_w).max(2);
    Line::from(vec![
        Span::styled("─".repeat(LEFT_RULE), Style::default().fg(th.dim)),
        Span::raw(" "),
        Span::styled(
            title.to_string(),
            Style::default().fg(th.text).add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled("─".repeat(right_rule), Style::default().fg(th.dim)),
    ])
}

/// Build one Help popup shortcut entry: the shortcut left-padded to the
/// fixed key column (or left as-is if it's itself longer than the column),
/// followed by its description word-wrapped to fit `width`. Any wrapped
/// continuation line is indented so it lines up under the description
/// column instead of wrapping back to column 0.
pub(crate) fn help_entry_lines(shortcut: &str, desc: &str, width: usize) -> Vec<Line<'static>> {
    help_entry_lines_col(shortcut, desc, 17, width)
}

/// Like [`help_entry_lines`] but with a caller-supplied key-column width. A
/// group of entries whose left-hand sides are longer than the default 17-column
/// shortcut layout (e.g. the report grammar, `REPORT REQUEST NAME [AS COL]`)
/// can pass its *own* widest key so every description in that group still lines
/// up in one column instead of each row's description starting wherever its key
/// happens to end.
pub(crate) fn help_entry_lines_col(
    key: &str,
    desc: &str,
    key_col: usize,
    width: usize,
) -> Vec<Line<'static>> {
    let indent = key.chars().count().max(key_col) + 1;
    let desc_width = width.saturating_sub(indent).max(1);
    let wrapped = word_wrap(desc, desc_width);
    let mut out = Vec::with_capacity(wrapped.len().max(1));
    for (i, chunk) in wrapped.iter().enumerate() {
        if i == 0 {
            out.push(Line::raw(format!("{key:<key_col$} {chunk}")));
        } else {
            out.push(Line::raw(format!("{:indent$}{chunk}", "")));
        }
    }
    out
}

/// Builds one Help "Glossary" tab entry: a coloured icon + bolded label
/// (e.g. "● loaded"), followed by its wrapped description — the glossary
/// counterpart to `help_entry_lines`, styled so the icon/label colour
/// matches exactly what's shown inline next to a substituted variable.
pub(crate) fn glossary_entry_lines(
    icon: &str,
    color: Color,
    label: &str,
    desc: &str,
    width: usize,
) -> Vec<Line<'static>> {
    const KEY_COL: usize = 17;
    let header = format!("{icon} {label}");
    // Use *display* width (columns), not `.chars().count()`: a couple of
    // glossary icons (folder, link) are double-width emoji, so counting
    // chars would under-measure the header by one column for those rows.
    // That one-column error used to throw off the description's own
    // word-wrap budget on its first line only (continuation lines are
    // padded with plain ASCII spaces, so they were never affected) — the
    // visible symptom was the first line starting one column further right
    // than the wrapped lines beneath it, which could shove the last word
    // (often the "—" separator) onto its own orphaned continuation line.
    let header_w = Span::raw(header.clone()).width();
    let indent = header_w.max(KEY_COL) + 1;
    let desc_width = width.saturating_sub(indent).max(1);
    let wrapped = word_wrap(desc, desc_width);
    // Total spaces after the header needed to reach the description's start
    // column (`indent`) — replaces the old `format!("{:<pad_width$}")` (which
    // pads by char count) + a separate literal space, so wide-icon rows are
    // padded by exactly as many columns as narrow-icon ones are.
    let pad = " ".repeat(indent.saturating_sub(header_w));
    let mut out = Vec::with_capacity(wrapped.len().max(1));
    for (i, chunk) in wrapped.iter().enumerate() {
        if i == 0 {
            out.push(Line::from(vec![
                Span::styled(
                    header.clone(),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ),
                Span::raw(pad.clone()),
                Span::raw(chunk.clone()),
            ]));
        } else {
            out.push(Line::raw(format!("{:indent$}{chunk}", "")));
        }
    }
    out
}

pub(crate) fn draw_collection_main(
    f: &mut Frame,
    area: Rect,
    app: &mut TuiApp,
    ci: usize,
    s: &Strings,
    th: &Theme,
) {
    let focused = app.focus == Pane::Main;
    let hurl_view = app.default_request_view == request::RequestView::Hurl;
    let title = if hurl_view {
        s.entry_request_hurl
    } else {
        s.entry_request_json
    };
    let block = panel(title.to_string(), focused, th);
    let inner = block.inner(area);
    f.render_widget(block, area);

    if app.collections[ci].entries.is_empty() {
        app.main_max_scroll = 0;
        app.main_panel
            .set_content(Arc::from(""), inner.width.max(1) as usize);
        app.main_panel.clear();
        app.main_panel.set_scroll(0);
        app.main_text_area = Rect::default();
        app.main_scrollbar_area = Rect::default();
        app.push_mouse_hit(
            MouseLayer::Base,
            inner,
            MouseHitTarget::FocusPane(Pane::Main),
        );
        f.render_widget(
            Paragraph::new(Line::styled(
                s.no_requests_hint.to_string(),
                Style::default().fg(th.dim),
            )),
            inner,
        );
        return;
    }

    let col = &app.collections[ci];
    let idx = col.selected_entry.min(col.entries.len() - 1);
    let entry = &col.entries[idx];
    let method = entry.method.clone();
    let url = entry.url.clone();
    // Enabled rows only: a disabled `[Options]` row round-trips as a comment and
    // is not applied, exactly like a disabled header.
    let options: Vec<(String, String)> = entry
        .options
        .iter()
        .filter(|r| r.enabled)
        .map(|r| (r.key.clone(), r.value.clone()))
        .collect();
    let captures = entry.captures.clone();
    let asserts = entry.asserts.clone();
    let generators = entry.generators.clone();
    let expected_status = entry.expected_status;
    // A raw body plus form fields can't both be sent (see
    // `HurlEntry::body_form_conflict`), and the run refuses it. Said here too,
    // beside the request rather than only when Send is pressed: the whole
    // problem is that the combination looks fine until something silently
    // doesn't arrive.
    let body_form_conflict = entry.body_form_conflict();
    // The Hurl view always renders (it's actual Hurl syntax, not JSON, so the
    // "invalid JSON" check below is meaningless for it and skipped entirely).
    let (buf, valid) = if hurl_view {
        (entry.to_hurl(), true)
    } else {
        let buf = col.request_json_buf.clone();
        let valid = serde_json::from_str::<serde_json::Value>(&buf).is_ok();
        (buf, valid)
    };
    // How each `{{ VAR }}` should be shown/coloured in the preview (secrets masked).
    let env = app.effective_env(ci);
    let dvars = crate::request::subst_map(&app.collections[ci], env.as_ref());
    // `col`/`entry` borrows end here — everything needed is cloned above.

    let mut seen = SubstSeen::default();
    // Top region: method/url (with substitutions) + run hint, then [Captures]/[Asserts].
    let mut top_lines: Vec<Line> = Vec::new();
    let mut first: Vec<Span> = vec![Span::styled(
        format!("{method} "),
        Style::default()
            .fg(method_color(&method))
            .add_modifier(Modifier::BOLD),
    )];
    first.extend(highlight_spans(&url, &dvars, th, &mut seen));
    first.push(Span::styled(
        format!(
            "   [ {} — {} ]",
            s.run_entry.trim(),
            if app.enhanced_keys {
                "^Enter / F5"
            } else {
                "F5"
            }
        ),
        Style::default().fg(th.accent),
    ));
    top_lines.push(Line::from(first));
    // Build the (highlighted) JSON body; this also flags whether anything was
    // substituted so we can show the legend.
    // A `# [Gen]` block is a section of the request that happens to be spelled
    // as comments (that is the only way the file stays runnable by `hurl`
    // itself). Colouring it like one keeps the `#` — copy this pane and you
    // still get valid Hurl — while stopping the block from reading as inert
    // prose. Counted the way the parser counts it, so a block that wouldn't
    // load isn't dressed up as one that would.
    let mut gen_rows_left = 0usize;
    let mut body_lines: Vec<Line> = buf
        .lines()
        .map(|l| {
            let spans = highlight_spans(l, &dvars, th, &mut seen);
            let marker = crate::hurl::parse_gen_marker(l).filter(|n| *n > 0);
            let row = gen_rows_left > 0 && crate::hurl::parse_gen_row(l).is_some();
            if row {
                gen_rows_left -= 1;
            } else if let Some(n) = marker {
                gen_rows_left = n;
            } else {
                gen_rows_left = 0;
            }
            if marker.is_some() || row {
                let bold = marker.is_some() && !row;
                return Line::from(recolor_base(spans, th.computed, bold, th.text));
            }
            Line::from(spans)
        })
        .collect();
    // `body_lines` is what the panel actually renders — i.e. `buf` with every
    // resolved `{{ VAR }}` already substituted in, exactly like the user sees
    // on screen — rather than `buf` itself, which still has the raw
    // `{{ VAR }}` moustache syntax. The panel derives its plain text from
    // these lines (joined by `\n`), which is what backs its scroll geometry,
    // mouse-selection extraction, and the whole-panel copy fallback, so a
    // copied/selected value always matches what's visually shown instead of
    // the underlying template.
    //
    // `buf.lines()` drops a trailing newline just like `str::lines()` always
    // does, so re-add it as an empty trailing line — otherwise a whole-panel
    // copy of Hurl text would silently lose the trailing newline the raw
    // buffer actually had (and its geometry would be one row short).
    if buf.ends_with('\n') {
        body_lines.push(Line::from(""));
    }
    if body_form_conflict {
        top_lines.push(Line::styled(
            s.body_form_conflict_hint.to_string(),
            Style::default().fg(th.err),
        ));
    }
    // Notes that came unstuck from their body are kept rather than deleted, so
    // without a word here the only sign of it is comments that quietly stop
    // following the body around.
    if entry.stale_body_notes().is_some() {
        top_lines.push(Line::styled(
            s.body_notes_stale_hint.to_string(),
            // The "not settled yet" orange rather than the error red: the file
            // is perfectly valid and the request runs, it is only the notes
            // that have come loose.
            Style::default().fg(th.pending),
        ));
    }
    top_lines.push(if valid {
        Line::styled(
            format!("Enter {}", s.json_enter_to_edit),
            Style::default().fg(th.dim),
        )
    } else {
        Line::styled(s.json_invalid.to_string(), Style::default().fg(th.err))
    });
    if seen.any() {
        let segments = [
            (seen.loaded, s.subst_hint_loaded, th.ok),
            (seen.literal, s.subst_hint_literal, th.subst),
            (seen.pending, s.subst_hint_loading, th.pending),
            (seen.failed, s.subst_hint_missing, th.err),
            (seen.undefined, s.subst_hint_undefined, th.err),
            (seen.computed, s.subst_hint_generated, th.computed),
        ];
        let mut spans: Vec<Span<'static>> = Vec::new();
        for (present, word, color) in segments {
            if !present {
                continue;
            }
            if !spans.is_empty() {
                spans.push(Span::raw(" "));
            }
            spans.push(Span::styled(
                format!("\u{25cf} {word}"),
                Style::default().fg(color),
            ));
        }
        top_lines.push(Line::from(spans));
    }
    // The three sections below describe the request rather than being part of
    // its text, and a thoroughly covered request easily has more rows of them
    // than the request itself has lines — at which point the pane is all
    // description and barely any request. So they fold: `z` toggles them, and
    // until the user says otherwise they fold themselves as soon as they would
    // eat more than a third of the pane. Folded, they leave a one-line summary
    // rather than vanishing — the counts are how you notice a request has
    // captures at all.
    let mut meta_lines: Vec<Line> = Vec::new();
    // (section label, row count) for that folded summary line.
    let mut meta_counts: Vec<(String, usize)> = Vec::new();
    // First, because these are the only rows that change what *happens* rather
    // than describing what came back -- and because nothing else in the UI says
    // so. A request carrying `retry: 5` and `retry-interval: 10000` can sit on
    // "Sending…" for the best part of a minute, and without this the reader has
    // no way to know that is the request doing as it was told.
    if !options.is_empty() {
        meta_counts.push(("[Options]".to_string(), options.len()));
        meta_lines.push(Line::styled(
            "[Options]",
            Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
        ));
        for (name, value) in &options {
            meta_lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(name.clone(), Style::default().fg(th.text)),
                Span::styled(": ", Style::default().fg(th.dim)),
                Span::styled(value.clone(), Style::default().fg(th.dim)),
            ]));
        }
    }
    if !captures.is_empty() {
        meta_counts.push(("[Captures]".to_string(), captures.len()));
        meta_lines.push(Line::styled(
            "[Captures]",
            Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
        ));
        for (name, expr) in &captures {
            meta_lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(name.clone(), Style::default().fg(th.text)),
                Span::styled(" ← ", Style::default().fg(th.dim)),
                Span::styled(expr.clone(), Style::default().fg(th.dim)),
            ]));
        }
    }
    if !asserts.is_empty() || expected_status.is_some() {
        meta_counts.push((
            "[Asserts]".to_string(),
            asserts.len() + usize::from(expected_status.is_some()),
        ));
        meta_lines.push(Line::styled(
            "[Asserts]",
            Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
        ));
        // Surface the `HTTP <code>` response line (stored separately as
        // `expected_status`) as a synthesized `status == <code>` assert row so
        // the status check reads as one of the asserts, matching how Hurl
        // evaluates it.
        if let Some(code) = expected_status {
            meta_lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(format!("status == {code}"), Style::default().fg(th.dim)),
            ]));
        }
        for a in &asserts {
            meta_lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(a.clone(), Style::default().fg(th.dim)),
            ]));
        }
    }
    // Generated rows are summarised here beside the captures for the same
    // reason the legend below has a "generated" dot: they are part of the
    // request even though the file has to carry them as comments (a `[Gen]`
    // section isn't Hurl syntax — see `HurlEntry::to_hurl`). Read from the
    // block below, the `#` makes them look like somebody's note.
    let shown_gens: Vec<&(String, String)> = generators
        .iter()
        .filter(|(name, expr)| !name.trim().is_empty() || !expr.trim().is_empty())
        .collect();
    if !shown_gens.is_empty() {
        meta_counts.push((format!("[{}]", s.field_generated), shown_gens.len()));
        meta_lines.push(Line::styled(
            format!("[{}]", s.field_generated),
            Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
        ));
        for (name, expr) in shown_gens {
            meta_lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(name.clone(), Style::default().fg(th.text)),
                // "=" rather than the captures' "←": a generated value is
                // worked out here, not taken out of a response.
                Span::styled(" = ", Style::default().fg(th.dim)),
                Span::styled(expr.clone(), Style::default().fg(th.dim)),
            ]));
        }
    }
    // Folded until asked otherwise. A summary that opens itself only when it is
    // small is a summary whose height nobody can predict, and the rows it holds
    // are reference material -- worth a glance when you are working on the
    // asserts, in the way of the request the rest of the time.
    let folded = !meta_lines.is_empty() && app.request_meta_folded.unwrap_or(true);
    // Recorded so `z` can flip whatever is actually on screen, rather than
    // needing to work the automatic choice out a second time.
    app.request_meta_folded_now = folded;
    if folded {
        let mut spans: Vec<Span<'static>> = Vec::new();
        for (label, n) in &meta_counts {
            if !spans.is_empty() {
                spans.push(Span::styled(" · ", Style::default().fg(th.dim)));
            }
            spans.push(Span::styled(
                label.clone(),
                Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(format!(" {n}"), Style::default().fg(th.dim)));
        }
        spans.push(Span::styled(
            format!("   z {}", s.foot_meta_show),
            Style::default().fg(th.dim),
        ));
        top_lines.push(Line::from(spans));
    } else {
        // The top region is capped so the request keeps a few rows, and a
        // Paragraph simply stops drawing at the bottom — an unfolded list
        // longer than the cap would otherwise end mid-way with nothing to say
        // it had. Trade the last row for a count of what didn't fit.
        let room =
            (inner.height.saturating_sub(3).max(2) as usize).saturating_sub(top_lines.len() + 1);
        if room >= 2 && meta_lines.len() > room {
            let hidden = meta_lines.len() - (room - 1);
            meta_lines.truncate(room - 1);
            meta_lines.push(Line::styled(
                format!("  … +{hidden}"),
                Style::default().fg(th.dim),
            ));
        }
        // The hint rides on the first section header rather than a line of its
        // own: a line spent saying how to save lines would be self-defeating.
        if let Some(first) = meta_lines.first_mut() {
            first.spans.push(Span::styled(
                format!("   z {}", s.foot_meta_hide),
                Style::default().fg(th.dim),
            ));
        }
        top_lines.extend(meta_lines);
    }

    // Push a dim line to visually separate the Request meta-information from
    // the raw request itself
    top_lines.push(Line::from(vec![Span::styled(
        "─".repeat(area.width as usize),
        Style::default().fg(th.dim),
    )]));

    // Keep at least 3 rows for the JSON body when the panel is tall enough.
    let cap = inner.height.saturating_sub(3).max(2);
    let top_h = (top_lines.len() as u16).clamp(2, cap);
    let split = Layout::vertical([Constraint::Length(top_h), Constraint::Min(1)]).split(inner);
    f.render_widget(Paragraph::new(top_lines), split[0]);

    // Clamp scrolling so the user can't scroll past the last line into blank space.
    let text_area = split[1];
    let width = text_area.width as usize;
    // Push the styled body into the panel (rebuilt fresh every frame — the
    // content is always small). The end-of-row wrap marker makes a soft wrap
    // read unambiguously as one logical line rather than several. The panel
    // wraps only the visible window internally, so scrolling/dragging stays
    // responsive even for a large body.
    app.main_panel.set_wrap_marker(Some(wrap_marker(th)));
    app.main_panel.set_styled_content(&body_lines, width);
    let total_lines = app.main_panel.total_rows().min(u16::MAX as u32) as u16;
    let max_scroll = app.main_panel.clamp_scroll(text_area.height);
    app.main_max_scroll = max_scroll;
    let scroll = app.main_panel.scroll();
    let height = text_area.height as usize;
    let visible_wrapped = app.main_panel.visible_rows(text_area.height);

    // Overlay a scrollbar on the panel's right border (not stealing an inner
    // text column) whenever the body has more wrapped rows than fit, so it's
    // visually obvious there's more to see and roughly where in the body the
    // visible window currently sits.
    if max_scroll > 0 {
        let bar_area = Rect {
            x: area.x + area.width - 1,
            y: text_area.y,
            width: 1,
            height: text_area.height,
        };
        draw_scrollbar(
            f,
            bar_area,
            total_lines as usize,
            height,
            scroll as usize,
            th,
        );
        app.main_scrollbar_area = bar_area;
        app.push_mouse_hit(
            MouseLayer::Base,
            bar_area,
            MouseHitTarget::Scroll(MouseScrollTarget::Main),
        );
    } else {
        app.main_scrollbar_area = Rect::default();
    }

    // Record the panel's Rect so mouse selection can map coordinates back to
    // real, copyable text — scoped to this panel only.
    app.main_text_area = text_area;
    app.push_mouse_hit(
        MouseLayer::Base,
        text_area,
        MouseHitTarget::FocusPane(Pane::Main),
    );
    app.push_mouse_hit(
        MouseLayer::Base,
        text_area,
        MouseHitTarget::Scroll(MouseScrollTarget::Main),
    );

    f.render_widget(
        Paragraph::new(visible_wrapped).style(Style::default().fg(th.text)),
        text_area,
    );
}

/// Where the row under the assert palette's cursor is written in the section
/// on view, as a `(start, end)` position pair.
///
/// The palette lists paths; the response shows text. Naming `$.data[0].token`
/// to someone looking at a body with six plausible tokens in it leaves them to
/// solve the puzzle by reading, which is exactly the work the palette exists to
/// save. `None` when there is nothing to point at: a subject that isn't written
/// in this section (a header while the body is on view, or the status, which is
/// not in the response text at all), or the compact view, whose text is not the
/// body -- an offset into it would land on the wrong field.
fn probe_anchor(
    app: &TuiApp,
    body: &str,
    headers: &[(String, String)],
) -> Option<(TextPos, TextPos)> {
    use crate::probe::Subject;
    let Some(Overlay::ProbeMenu(menu)) = app.overlay.as_ref() else {
        return None;
    };
    // Step two is about a subject already chosen; step one follows the cursor.
    let probe = menu.chosen.clone().or_else(|| menu.choice())?;
    match (&probe.subject, app.response_section) {
        (Subject::Json(_) | Subject::JsonCount(_), ResponseSection::Body) => {
            if app.response_compact {
                return None;
            }
            let span = crate::probe::span_of(body, &probe.subject)?;
            Some((text_pos_at(body, span.start), text_pos_at(body, span.end)))
        }
        (Subject::Header(name), ResponseSection::Headers) => {
            // The headers section is one `key: value` line per header, built a
            // few lines below; the value is what the assert is about.
            let line = headers.iter().position(|(k, _)| k == name)?;
            let start = name.chars().count() + 2;
            let end = start + headers[line].1.chars().count();
            Some((TextPos::new(line, start), TextPos::new(line, end)))
        }
        _ => None,
    }
}

/// A byte offset into a text, as the panel's (line, char column) position.
fn text_pos_at(text: &str, offset: usize) -> TextPos {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count();
    let col = before
        .rsplit_once('\n')
        .map(|(_, last)| last)
        .unwrap_or(before)
        .chars()
        .count();
    TextPos::new(line, col)
}

pub(crate) fn draw_response(
    f: &mut Frame,
    area: Rect,
    app: &mut TuiApp,
    ci: usize,
    s: &Strings,
    th: &Theme,
) {
    let focused = app.focus == Pane::Response;
    // The section tabs live *in the panel's top border*, alongside the heading,
    // rather than on a row of their own. The Response pane is routinely only
    // three rows tall (at 80×24 with the default split it's exactly that), so a
    // dedicated tab row would spend a third of the pane on chrome — and the
    // border row is already being drawn regardless. It also makes them read
    // more like tabs, sitting on the panel's edge.
    let block = response_panel_block(app, focused, s, th);
    let inner = block.inner(area);
    f.render_widget(block, area);

    // The in-flight spinner now tracks the *selected entry* rather than a single
    // shared "loading" flag: an entry is "sending" while its `last_run` is
    // `Running`. So a request that's still in flight shows the spinner, while
    // selecting a *different* entry (whether idle or already finished) shows
    // that entry's own last response — even if some other request is mid-send.
    let entry = app
        .collections
        .get(ci)
        .and_then(|col| col.entries.get(col.selected_entry));
    let loading = entry
        .map(|e| e.last_run == RunStatus::Running)
        .unwrap_or(false);
    // Copied out here, not read in the loading branch below: `entry` borrows
    // `app`, which that branch writes to.
    let entry_retry = entry.and_then(|e| e.retry_attempt);
    let (status, status_text, body, error, asserts, duration, headers, captures) =
        match entry.and_then(|e| e.last_response.as_ref()) {
            Some(r) => (
                r.status,
                r.status_text.clone(),
                r.body.clone(),
                // Already headed and localised -- see `ApiResponse::error_text`.
                // The panel form: one fault per line, since unlike the status
                // bar there is room for them (`ApiResponse::error_detail`).
                r.error_detail(s),
                r.assert_results.clone(),
                r.duration_ms,
                r.headers.clone(),
                r.captures.clone(),
            ),
            None => (
                0,
                String::new(),
                Arc::from(""),
                String::new(),
                Vec::new(),
                None,
                Vec::new(),
                Vec::new(),
            ),
        };

    // Cleared here so every early-return path (loading / no-response / error)
    // leaves it empty; only the compact body branch below sets it. This is what
    // the whole-panel `y`-copy consults to return the untruncated body while the
    // panel shows the compacted overview.
    app.resp_full_body = Arc::from("");
    app.resp_compact_line_maps = Vec::new();
    // Same reason: every early return below leaves nothing to point at.
    app.resp_probe_anchor = None;

    if loading {
        app.resp_max_scroll = 0;
        app.resp_text_area = Rect::default();
        app.resp_panel
            .set_content(Arc::from(""), area.width.max(1) as usize);
        app.resp_panel.clear();
        app.resp_panel.set_scroll(0);
        app.resp_scrollbar_area = Rect::default();
        // A retried request says nothing until the poll settles, so without
        // this a `retry: 30, retry-interval: 2000` poll is a minute of
        // "Sending…" that looks exactly like a hung request. A single send
        // reports through the shared response; a "Run All" pass reports
        // through the entry it is retrying.
        let retry = entry_retry.or_else(|| app.response.lock().ok().and_then(|r| r.retry_attempt));
        let text = match retry {
            Some((attempt, limit)) => {
                let hint = match limit.total() {
                    Some(total) => s
                        .retry_attempt
                        .replace("{n}", &attempt.to_string())
                        .replace("{m}", &total),
                    None => s.retry_attempt_open.replace("{n}", &attempt.to_string()),
                };
                format!("⟳ {} ({hint})", s.sending)
            }
            None => format!("⟳ {}", s.sending),
        };
        f.render_widget(
            Paragraph::new(Line::styled(text, Style::default().fg(th.accent))),
            inner,
        );
        return;
    }
    if status == 0 {
        // No response was received. A transport/parse failure (or a build error
        // like the Body/Form conflict) leaves an error string but no response,
        // so surface it here; otherwise show the neutral placeholder. A failed
        // assert or status mismatch, by contrast, still produces a real
        // response (status != 0) and is rendered in full below — with the
        // failing checks marked — rather than replacing the response with the
        // error text.
        if !error.is_empty() {
            // Render the runner error *through* the selectable response panel
            // (not a plain Paragraph) so it can be mouse-selected and `y`-copied
            // like any response body — the red fg is applied as the paragraph's
            // fallback style, and the panel still owns wrapping/scrolling for
            // long errors.
            let content: Arc<str> = Arc::from(error.clone());
            app.resp_panel.set_wrap_marker(Some(wrap_marker(th)));
            app.resp_panel
                .set_content(content, inner.width.max(1) as usize);
            app.resp_max_scroll = app.resp_panel.clamp_scroll(inner.height);
            app.resp_scrollbar_area = Rect::default();
            let visible_wrapped = app.resp_panel.visible_rows(inner.height);
            app.resp_text_area = inner;
            f.render_widget(
                Paragraph::new(visible_wrapped).style(Style::default().fg(th.err)),
                inner,
            );
            return;
        }
        app.resp_max_scroll = 0;
        app.resp_text_area = Rect::default();
        app.resp_panel
            .set_content(Arc::from(""), area.width.max(1) as usize);
        app.resp_panel.clear();
        app.resp_panel.set_scroll(0);
        app.resp_scrollbar_area = Rect::default();
        f.render_widget(
            Paragraph::new(Line::styled(
                s.no_response_yet.to_string(),
                Style::default().fg(th.dim),
            )),
            inner,
        );
        return;
    }

    let color = match status {
        200..=299 => th.ok,
        400..=599 => th.err,
        _ => Color::Gray,
    };

    // Status line, with an [Asserts] pass/fail badge supplemental to the status.
    let mut status_spans = vec![
        Span::styled(format!("{} ", s.status_label), Style::default().fg(th.text)),
        Span::styled(
            format!("{status} {status_text}"),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ),
    ];
    let passed = asserts.iter().filter(|a| a.passed).count();
    let total = asserts.len();
    if total > 0 {
        let all_ok = passed == total;
        let badge = if all_ok { th.ok } else { th.err };
        let mark = if all_ok { "\u{2713}" } else { "\u{2717}" };
        status_spans.push(Span::raw("   "));
        status_spans.push(Span::styled(
            format!("[Asserts] {mark} {passed}/{total}"),
            Style::default().fg(badge).add_modifier(Modifier::BOLD),
        ));
    }
    // Response time, when the runner reported one — the same figure reports
    // show as the per-request "Time" column, surfaced here for a single run.
    if let Some(ms) = duration {
        status_spans.push(Span::raw("   "));
        status_spans.push(Span::styled(
            format!("{} {ms} ms", s.response_time_label),
            Style::default().fg(th.dim),
        ));
    }

    // A run with a dozen checks on it lists a dozen rows above the body, and
    // when they all passed every one of them says what the `✓ 12/12` badge
    // beside the status has already said -- so the reader pays most of the
    // panel to be told twice. Folded when they all passed, open when one did
    // not: a `✗` names the check and carries the reason, which is the thing
    // that was worth coming for. `z` overrides either way, as it does for the
    // request's own summary.
    let folded = !asserts.is_empty()
        && app
            .response_asserts_folded
            .unwrap_or(passed == total && error.is_empty());
    app.response_asserts_folded_now = folded;
    // One line per assert (✓/✗ with the expression and, on failure, the actual).
    let assert_lines: Vec<Line> = asserts
        .iter()
        .map(|a| {
            let (mark, c) = if a.passed {
                ("\u{2713}", th.ok)
            } else {
                ("\u{2717}", th.err)
            };
            let mut spans = vec![
                Span::styled(format!("  {mark} "), Style::default().fg(c)),
                Span::styled(a.expr.clone(), Style::default().fg(th.text)),
            ];
            if !a.detail.is_empty() {
                spans.push(Span::styled(
                    format!("  {}", a.detail),
                    Style::default().fg(th.dim),
                ));
            }
            Line::from(spans)
        })
        .collect();

    // Layout: status (1) · error (0/1) · asserts (capped, keeping ≥1 content
    // row) · section content (rest). The section tabs are on the top border
    // (see `response_panel_block`), so they cost no rows here. A runner error
    // that *isn't* already spelled out by a failed assert row — a failed
    // `[Captures]`, a transport oddity that still returned a response — gets
    // one error-coloured line so it isn't lost now that a non-empty error no
    // longer replaces the whole response. When an assert failed (passed <
    // total) that ✗ row already carries the reason, so the extra line would
    // just be noise and is skipped.
    //
    // The status/error/assert rows sit above the section content, and outside
    // the tabs, because they describe the response as a whole rather than any
    // one section: the status of a request is as relevant while reading its
    // headers as its body.
    let show_err_line = !error.is_empty() && passed == total;
    let err_h: u16 = u16::from(show_err_line);
    let assert_h = if folded {
        0
    } else {
        (assert_lines.len() as u16).min(inner.height.saturating_sub(2).saturating_sub(err_h))
    };
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(err_h),
        Constraint::Length(assert_h),
        Constraint::Min(1),
    ])
    .split(inner);

    f.render_widget(Paragraph::new(Line::from(status_spans)), rows[0]);
    if show_err_line {
        f.render_widget(
            Paragraph::new(Line::styled(error.clone(), Style::default().fg(th.err))),
            rows[1],
        );
    }
    if assert_h > 0 {
        f.render_widget(Paragraph::new(assert_lines), rows[2]);
    }

    // Feed whichever section is on view through the *same* selectable panel the
    // body has always used, rather than giving headers a second, half-featured
    // viewer: scrolling, the scrollbar, mouse drag-selection and `y`-copy all
    // come along for free and behave identically in both sections.
    let headers_text: Arc<str> = Arc::from(
        headers
            .iter()
            .map(|(k, v)| format!("{k}: {v}"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    // What *this* request captured, last time it ran. A snapshot, not the live
    // pool: the response keeps it for as long as the entry keeps its
    // `last_response`, so running some other request that captures the same
    // name leaves this figure on screen looking current. `is_superseded` is
    // what stops it lying — the row says so rather than quietly aging. The
    // whole pool, and what each name is worth *now*, is the `v` popup's job.
    let (captures_shown, captures_full, captures_maps) =
        captures_view(&captures, app.collections.get(ci), app.response_reveal, s);
    let captures_text: Arc<str> = Arc::from(captures_shown);
    let (content, empty_note) = match app.response_section {
        ResponseSection::Body => (body.clone(), s.resp_empty_body),
        ResponseSection::Headers => (headers_text, s.resp_no_headers),
        ResponseSection::Captures => (captures_text, s.resp_no_captures),
    };

    // Wrap long lines to the body width and clamp scrolling so the user can't
    // scroll past the last line into blank space. The panel caches the
    // wrap/line structure (`set_content` → `rebuild_if_needed`) and reuses it
    // across frames as long as `body`'s identity and the panel width haven't
    // changed, and even a rebuild only wraps the rows actually on screen —
    // this is what keeps dragging a selection or scrolling responsive
    // regardless of how large an "obscenely large" response body is. The
    // end-of-row wrap marker makes a soft wrap read as one logical line.
    let body_area = rows[3];
    let width = body_area.width as usize;
    app.resp_panel.set_wrap_marker(Some(wrap_marker(th)));
    // Compact view (toggled with `c`) shortens long string literals for
    // skimming. It's display-only: cache the full body so a whole-panel
    // `y`-copy still returns the untruncated text (see `whole_panel_text`).
    // Body-only — `c` is refused in the other sections, and leaving
    // `resp_full_body`/`resp_compact_line_maps` empty here is what makes the
    // copy paths fall back to the panel's own text (see
    // `resp_full_selected_parts`).
    if app.response_compact && app.response_section == ResponseSection::Body {
        app.resp_full_body = content.clone();
        let (compacted, line_maps) = crate::shared_utils::compact_long_strings_mapped(&content);
        app.resp_compact_line_maps = line_maps;
        app.resp_panel.set_content(Arc::from(compacted), width);
    } else {
        // A masked Captures section is the same shape of problem as the compact
        // body — what is on screen is not what a copy should produce — so it
        // reuses the same two caches rather than growing a second mechanism.
        // `captures_view` has already built both texts and the column map
        // between them; `content` is the masked one, so only the full text and
        // the map need publishing.
        if app.response_section == ResponseSection::Captures && !app.response_reveal {
            app.resp_full_body = Arc::from(captures_full);
            app.resp_compact_line_maps = captures_maps;
        }
        app.resp_panel.set_content(content.clone(), width);
    }
    let total_lines = app.resp_panel.total_rows().min(u16::MAX as u32) as u16;
    // Scrolled to *before* the window is taken, so the row the palette is
    // pointing at is on screen in the same frame the palette names it. Only
    // when it isn't already visible: moving the pane under a user who can
    // already see the value would be worse than not moving it at all.
    let anchor = probe_anchor(app, &body, &headers);
    if let Some((start, _)) = anchor
        && let Some(row) = app.resp_panel.wrap().map(|w| w.textpos_to_row_col(start).0)
    {
        let scroll = u32::from(app.resp_panel.scroll());
        let height = u32::from(body_area.height);
        if row < scroll || row >= scroll + height {
            // A third of the way down rather than at the very top: the value
            // is nearly always read together with what surrounds it.
            let want = row.saturating_sub(height / 3).min(u32::from(u16::MAX));
            app.resp_panel.set_scroll(want as u16);
        }
    }
    app.resp_probe_anchor = anchor;
    let max_scroll = app.resp_panel.clamp_scroll(body_area.height);
    app.resp_max_scroll = max_scroll;
    let scroll = app.resp_panel.scroll();

    let visible_wrapped = app.resp_panel.visible_rows(body_area.height);

    // Overlay a scrollbar on the panel's right border (not stealing an inner
    // text column, and safely outside `resp_text_area` so it can never be
    // clicked into as part of a text selection) whenever the body has more
    // wrapped rows than fit.
    if max_scroll > 0 {
        let bar_area = Rect {
            x: area.x + area.width - 1,
            y: body_area.y,
            width: 1,
            height: body_area.height,
        };
        draw_scrollbar(
            f,
            bar_area,
            total_lines as usize,
            body_area.height as usize,
            scroll as usize,
            th,
        );
        app.resp_scrollbar_area = bar_area;
        app.push_mouse_hit(
            MouseLayer::Base,
            bar_area,
            MouseHitTarget::Scroll(MouseScrollTarget::Response),
        );
    } else {
        app.resp_scrollbar_area = Rect::default();
    }

    // Cache the geometry so mouse selection can map coordinates back to real,
    // copyable text — scoped to this panel's own Rect only.
    app.resp_text_area = body_area;
    app.push_mouse_hit(
        MouseLayer::Base,
        body_area,
        MouseHitTarget::FocusPane(Pane::Response),
    );
    app.push_mouse_hit(
        MouseLayer::Base,
        body_area,
        MouseHitTarget::Scroll(MouseScrollTarget::Response),
    );

    f.render_widget(
        Paragraph::new(visible_wrapped).style(Style::default().fg(th.text)),
        body_area,
    );
    // A section with nothing in it — a 204 or a bare error status with no body,
    // a response that carried no headers — would otherwise leave the pane
    // completely blank, indistinguishable from PaperBoy having lost the
    // content. Say so instead. Drawn over the panel rather than through it so
    // the note is never mouse-selectable or picked up by a whole-panel
    // `y`-copy: it isn't part of the response.
    if content.trim().is_empty() {
        f.render_widget(
            Paragraph::new(Line::styled(
                empty_note.to_string(),
                Style::default().fg(th.dim),
            )),
            body_area,
        );
    }
}

/// Build the Response panel's block, with the section tabs (`Body │ Headers`)
/// rendered into the top border next to the heading.
///
/// The tabs go on the border rather than on a row of their own because the
/// Response pane is often only two or three rows tall, and chrome that eats a
/// third of the content is worse than no chrome — the border is drawn either
/// way, so this is free.
///
/// Stepped with `i` / `Shift+I` while the Response pane holds focus —
/// deliberately not `[`/`]` or Ctrl+Left/Right, both of which mean
/// "previous/next collection tab" from *every* pane and would become
/// focus-dependent if they were reused here (the collection tab bar stays on
/// screen just above this one, so there'd be no telling which a press was aimed
/// at). While the pane is unfocused the active tab is shown in plain accent
/// rather than reverse video, so it still says which section is on view without
/// implying the keys will reach it from wherever the cursor actually is.
/// The Captures section's text, in both the masked form shown on screen and the
/// unmasked form the copy paths must yield, plus the per-line column map that
/// translates a selection made in the first into a range of the second.
///
/// Three returns rather than one because masking a value changes its *width*:
/// a token of forty characters becomes eight bullets, so a selection's columns
/// mean different things in the two texts. The map has the shape
/// `compact_long_strings_mapped` produces — `maps[line][shown_col] = full_col`,
/// with a past-the-end sentinel closing each line — precisely so the existing
/// expansion path (`resp_full_selected_parts`) can consume it unchanged.
///
/// One entry per rendered *line*, which is not one entry per capture: a value
/// may carry newlines of its own (a PEM, or a whole captured body) and then
/// spans several lines. Since the expansion path looks the map up by line and
/// keeps the line number, folding those into a single entry would translate
/// every selection made below a multi-line value against the wrong capture —
/// copying a neighbour's value instead of the one under the cursor.
///
/// Mask columns are clamped to the real value's length (`min(j, len)`) rather
/// than mapped straight through. Without the clamp a value shorter than the
/// mask would map its later bullets past its own end, and the map would stop
/// being non-decreasing — which is the one property a range translation needs.
fn captures_view(
    captures: &[(String, String)],
    col: Option<&Collection>,
    reveal: bool,
    s: &Strings,
) -> (String, String, Vec<Vec<usize>>) {
    let mut rows: Vec<(String, String, Vec<usize>)> = Vec::new();

    for (key, value) in captures {
        let label = format!("{key}: ");
        let label_w = label.chars().count();
        let mut shown = label.clone();
        let mut full = label;
        // The label reads the same in both texts, so it maps to itself.
        let mut map: Vec<usize> = (0..label_w).collect();
        let mut full_col = label_w;

        for (i, line) in value.split('\n').enumerate() {
            if i > 0 {
                map.push(full_col);
                rows.push((
                    std::mem::take(&mut shown),
                    std::mem::take(&mut full),
                    std::mem::take(&mut map),
                ));
                full_col = 0;
                if !reveal {
                    // Indent the continuation under the first run of bullets,
                    // so it still reads as this capture's value rather than as
                    // a nameless second entry. Only while masked: a revealed
                    // value is copied straight off the panel, and padding it
                    // would put spaces into the clipboard that were never in
                    // the response.
                    shown.push_str(&" ".repeat(label_w));
                    map.resize(label_w, 0);
                }
            }
            let start = full_col;
            let len = line.chars().count();
            if reveal {
                shown.push_str(line);
                full.push_str(line);
                map.extend(start..start + len);
            } else {
                for (j, c) in crate::environment::SECRET_MASK.chars().enumerate() {
                    map.push(start + j.min(len));
                    shown.push(c);
                }
                full.push_str(line);
            }
            full_col = start + len;
        }

        // Superseded against the *live* pool, not against anything on the
        // response: the response's own copy is by definition what it captured.
        if col.is_some_and(|c| crate::vars_view::is_superseded(c, key, value)) {
            for c in format!("  ({})", s.resp_capture_superseded).chars() {
                map.push(full_col);
                shown.push(c);
                full.push(c);
                full_col += 1;
            }
        }
        map.push(full_col);
        rows.push((shown, full, map));
    }

    let join = |pick: fn(&(String, String, Vec<usize>)) -> &String| {
        rows.iter()
            .map(|r| pick(r).as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let shown = join(|r| &r.0);
    let full = join(|r| &r.1);
    let maps = rows.into_iter().map(|r| r.2).collect();
    (shown, full, maps)
}

fn response_panel_block(app: &TuiApp, focused: bool, s: &Strings, th: &Theme) -> Block<'static> {
    let border = if focused { th.accent } else { th.line };
    let mut spans = vec![
        Span::styled(
            s.response_heading.to_string(),
            Style::default().fg(th.text).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" ", Style::default().fg(border)),
    ];
    for sec in ResponseSection::ALL {
        let style = if sec == app.response_section && focused {
            Style::default()
                .fg(th.bg)
                .bg(th.accent)
                .add_modifier(Modifier::BOLD)
        } else if sec == app.response_section {
            Style::default().fg(th.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(th.dim)
        };
        spans.push(Span::styled(format!(" {} ", sec.label(s)), style));
    }
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border))
        .title(Line::from(spans))
        .style(Style::default().bg(th.panel))
}

pub(crate) fn draw_footer(f: &mut Frame, area: Rect, app: &TuiApp, s: &Strings, th: &Theme) {
    // Run/Run All (F5 / Alt+F5) now live on the Collections panel's bottom
    // border (see draw_collection_left), and the base-URL row above already
    // shows its own "b" hint — kept out of here to leave room for the rest.
    //
    // `↑↓ move` and `Enter edit` used to lead this row and have been dropped:
    // arrow keys moving a highlight and Enter opening the highlighted thing are
    // the two most universal conventions in any list UI, so spending a third of
    // a single-line footer restating them crowded out the hints that are
    // genuinely PaperBoy-specific and were being truncated off the end at 80
    // columns.
    // The invariant hints lead the row and never move: Tab/?/q/n are present in
    // every pane and every state, so anything that shifted them — changing tab,
    // moving focus, painting a selection — made four fixed landmarks appear to
    // jump about. Everything context-dependent is appended after them, where it
    // can come and go without disturbing what the eye has already learned to
    // find on the left.
    let mut hint = vec![
        format!("Tab {}", s.foot_focus),
        format!("? {}", s.foot_help),
        format!("q {}", s.foot_quit),
        format!("n {}", s.foot_new),
    ];
    // F2 renames whatever the focused pane is about — the active tab from the
    // tab bar, the selected environment in the Environments panel — and, like
    // `x`, does nothing elsewhere, so it's only advertised where it bites.
    let can_rename = match app.focus {
        Pane::Tabs => app.active_tab != 0,
        Pane::GlobalEnv => !app.env_rows().is_empty(),
        _ => false,
    };
    if can_rename {
        hint.push(format!("F2 {}", s.foot_rename));
    }
    // `x` deletes whatever the focused pane is about — a request, an
    // environment, or the active tab from the tab bar — and does nothing at
    // all in the Main/Response panes, so it's only advertised where it bites.
    let can_delete = match app.focus {
        Pane::Tabs => app.active_tab != 0,
        Pane::List => true,
        Pane::GlobalEnv => !app.env_rows().is_empty(),
        _ => false,
    };
    if can_delete {
        hint.push(format!(
            "x {}",
            if app.focus == Pane::GlobalEnv {
                s.env_close
            } else {
                s.foot_close
            }
        ));
    }
    // Only shown while `y` would actually do something — the rest of the
    // footer is a fixed set of always-available shortcuts, but `y` copies
    // either the active selection or, with none, the whole Request JSON /
    // Response panel that currently has focus (see `TuiApp::can_copy`).
    if app.can_copy() {
        hint.push(format!("y {}", s.foot_copy_selection));
    }
    // `c` toggles the Response body's compact overview — only meaningful (and
    // only shown) while the Response pane holds focus, on the Body section.
    if app.focus == Pane::Response && app.response_section == ResponseSection::Body {
        hint.push(format!("c {}", s.foot_compact));
    }
    // `m` shows or hides the captured values. Worded for the direction it is
    // about to go, since a toggle that always reads the same says nothing about
    // its own state.
    if app.focus == Pane::Response && app.response_section == ResponseSection::Captures {
        let verb = if app.response_reveal {
            s.foot_hide
        } else {
            s.foot_reveal
        };
        hint.push(format!("m {verb}"));
    }
    // `a` builds an assert or a capture out of the reply under the cursor. It
    // is the only entry point to that palette, and a key nothing advertises is
    // a key nobody finds -- but it is worth a footer slot only while there is
    // a response for it to read.
    if app.focus == Pane::Response
        && app
            .collections
            .get(app.active_tab)
            .and_then(|c| c.entries.get(c.selected_entry))
            .is_some_and(|e| e.last_response.is_some())
    {
        hint.push(format!("a {}", s.foot_probe));
    }
    // In the Response pane the same key folds that response's assert list, so
    // the slot describes whichever of the two `z` would act on.
    let response_asserts = app.focus == Pane::Response
        && app
            .collections
            .get(app.active_tab)
            .and_then(|c| {
                c.entries
                    .get(c.selected_entry.min(c.entries.len().saturating_sub(1)))
            })
            .and_then(|e| e.last_response.as_ref())
            .is_some_and(|r| !r.assert_results.is_empty());
    if response_asserts {
        hint.push(format!(
            "z {}",
            if app.response_asserts_folded_now {
                s.foot_meta_show
            } else {
                s.foot_meta_hide
            }
        ));
    }
    // `z` shows or hides the captures/asserts/generated summary above the
    // request. It is folded by default, so without a slot here the only trace
    // of those rows is one line the eye reads as a heading — and a key nothing
    // advertises is a key nobody finds. Only offered while the selected request
    // actually has some of them.
    let has_meta = app
        .collections
        .get(app.active_tab)
        .and_then(|c| {
            c.entries
                .get(c.selected_entry.min(c.entries.len().saturating_sub(1)))
        })
        .is_some_and(|e| {
            !e.captures.is_empty()
                || !e.asserts.is_empty()
                || e.expected_status.is_some()
                || e.generators
                    .iter()
                    .any(|(n, v)| !n.trim().is_empty() || !v.trim().is_empty())
        });
    if has_meta && !response_asserts {
        hint.push(format!(
            "z {}",
            if app.request_meta_folded_now {
                s.foot_meta_show
            } else {
                s.foot_meta_hide
            }
        ));
    }
    // The arrows step the Response section tabs — likewise only meaningful (and
    // only shown) while the Response pane holds focus. Advertised as the arrows
    // rather than as `i`: a footer is where a key is learned, and "←/→" needs no
    // learning at all.
    if app.focus == Pane::Response {
        hint.push(format!("\u{2190}/\u{2192} {}", s.foot_response_section));
    }
    // `c` duplicates the highlighted request — but only where there is a
    // request under the cursor to duplicate; on a folder or "up" row it does
    // nothing, and on a Workspace tab it opens the destination picker instead
    // (advertised in the help overlay, since it needs more words than a footer
    // slot allows).
    if app.focus == Pane::List
        && app.collections.get(app.active_tab).is_some_and(|c| {
            !c.is_workspace()
                && matches!(
                    c.rows().get(c.list_cursor),
                    Some(crate::tree::Row::Entry(_))
                )
        })
    {
        hint.push(format!("c {}", s.foot_duplicate));
    }
    // On a Workspace tab `c` means something else again — copy the highlighted
    // request into another collection file in the workspace — and the branch
    // above deliberately skips it. That left the workspace meaning advertised
    // nowhere but the help overlay, even though it is the one place `c` reaches
    // outside the open collection, so it gets its own hint with its own wording
    // rather than borrowing "duplicate", which is not what it does.
    if app.focus == Pane::List
        && app
            .collections
            .get(app.active_tab)
            .is_some_and(|c| c.ws_transfer_target().is_some())
    {
        hint.push(format!("c {}", s.foot_copy_request));
    }
    // Alt+arrows reorder the highlighted request, and the order is what Run
    // All follows — worth advertising, since nothing else on screen says the
    // list order means anything. Only shown when there is more than one
    // request, since a single one has nowhere to go.
    if app.focus == Pane::List
        && app.collections.get(app.active_tab).is_some_and(|c| {
            c.entries.len() > 1
                && !c.list_filter_active()
                && matches!(
                    c.rows().get(c.list_cursor),
                    Some(crate::tree::Row::Entry(_))
                )
        })
    {
        hint.push(format!("Alt+\u{2191}\u{2193} {}", s.foot_reorder));
    }
    // `/` finds a request anywhere in the collection, not just in the folder
    // being browsed — which is the part worth advertising, since the list
    // otherwise shows one folder at a time. On a Workspace tab it searches the
    // whole tree instead (files, reports, environments, and the requests of the
    // collections already open). Not offered while the filter is already up,
    // where Esc is the key that matters.
    if app.focus == Pane::List
        && app
            .collections
            .get(app.active_tab)
            .is_some_and(|c| c.list_query.is_empty() && (c.is_workspace() || c.entries.len() > 1))
    {
        hint.push(format!("/ {}", s.foot_find_request));
    }
    // `w` opens the workspace tree, and only Workspace-bound tabs have one.
    //
    // This used to sit beside the collection name on the Requests panel's
    // title, where it was shown only if the name left room for it — so on a
    // long workspace name it vanished, with nothing to say why. The footer runs
    // the width of the terminal and is where every other pane-independent
    // shortcut already is, so the hint has somewhere to be seen.
    if app
        .collections
        .get(app.active_tab)
        .is_some_and(|c| c.workspace_root.is_some())
    {
        hint.push(format!("w {}", s.foot_workspace));
    }
    let hint = hint.join(" · ");
    f.render_widget(
        Paragraph::new(Line::styled(hint, Style::default().fg(th.dim)))
            .style(Style::default().bg(th.panel)),
        area,
    );
}

/// Draw a browser's file list into `area`.
///
/// Normally this is just the `ratatui_explorer` widget, but that widget calls
/// `FileExplorer::current()` — an unguarded `files[selected]` — while
/// rendering, so it **panics on an empty list**. Since a type-to-filter query
/// now narrows the `../` row away like any other, "matched nothing" is a state
/// the user can reach by typing, and it has to draw. The placeholder rebuilds
/// the explorer's own frame (accent border, panel fill, cwd on top, the action
/// label and keys along the bottom) so only the rows change: the keys that get
/// you out of an empty list are exactly the ones you need to still be able to
/// read.
fn draw_browser_list(
    f: &mut Frame,
    app: &TuiApp,
    ex: &ratatui_explorer::FileExplorer,
    area: Rect,
    s: &Strings,
    th: &Theme,
) {
    if !ex.files().is_empty() {
        ex.widget().render_ref(area, f.buffer_mut());
        return;
    }
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(th.accent))
        .style(Style::default().bg(th.panel))
        .title(Line::from(ex.cwd().display().to_string()))
        .title_bottom(Line::from(app.browser_hint_line.clone()));
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            s.browser_no_matches,
            Style::default().fg(th.dim).add_modifier(Modifier::ITALIC),
        )))
        .block(block)
        .style(Style::default().bg(th.panel)),
        area,
    );
}

/// Render the report-export format strip (`CSV JSON HTML XLSX`) into `row`,
/// highlighting the format that matches `filename`'s extension (an unknown or
/// absent extension highlights CSV, the writer's fallback). Cycled with ↑/↓
/// while the filename field is focused — see `cycle_browser_export_format`.
/// The one-line "Filter: <query>" strip drawn beneath a browser's list while a
/// type-to-filter query is active, so it is obvious the list is being narrowed
/// (and by what) rather than mysteriously short.
fn draw_browser_filter_strip(f: &mut Frame, row: Rect, query: &str, s: &Strings, th: &Theme) {
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(s.browser_filter_label, Style::default().fg(th.dim)),
            Span::styled(
                query.to_string(),
                Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
            ),
        ]))
        // Fill the theme panel background (like the export-format strip and the
        // Help filter) so the strip blends with the explorer's own `th.panel`
        // block instead of showing the terminal's default background.
        .style(Style::default().bg(th.panel)),
        row,
    );
}

fn draw_export_format_strip(f: &mut Frame, row: Rect, filename: &str, s: &Strings, th: &Theme) {
    use crate::report::writer::OUTPUT_EXTENSIONS;
    let cur = std::path::Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    let known = cur
        .as_deref()
        .map(|c| OUTPUT_EXTENSIONS.contains(&c))
        .unwrap_or(false);
    let mut spans = vec![Span::styled(
        format!(" {}  ", s.report_export_format_hint),
        Style::default().fg(th.dim),
    )];
    for ext in OUTPUT_EXTENSIONS {
        let active = cur.as_deref() == Some(ext) || (!known && ext == "csv");
        let style = if active {
            Style::default()
                .bg(th.accent)
                .fg(th.bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(th.text)
        };
        spans.push(Span::styled(format!(" {} ", ext.to_uppercase()), style));
        spans.push(Span::raw(" "));
    }
    f.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(th.panel)),
        row,
    );
}

pub(crate) fn draw_overlay(f: &mut Frame, app: &mut TuiApp, s: &Strings, th: &Theme) {
    app.set_mouse_layer(MouseLayer::Overlay);
    // `ReportCellPopup` needs a mutable borrow of its `MultiSelectPanel` to
    // update scroll/content each frame, so it is handled before the immutable
    // `as_ref()` match below.
    if let Some(Overlay::ReportCellPopup {
        title,
        content,
        panel,
    }) = app.overlay.as_mut()
    {
        let inner = super::reports::draw_result_cell_popup_overlay(f, title, content, panel, s, th);
        app.report_cell_popup_area = inner;
        // The popup's own selection has to be painted here rather than with
        // every other panel's: `paint_selection_highlight` ran before this
        // overlay was drawn, so anything it painted underneath has just been
        // covered over.
        if let Some(Overlay::ReportCellPopup { panel, .. }) = app.overlay.as_ref() {
            let regions = panel.highlight_regions(inner);
            paint_regions(
                f,
                &regions,
                Style::default().bg(th.select_bg).fg(th.select_fg),
            );
        }
        app.push_mouse_hit(
            MouseLayer::Overlay,
            inner,
            MouseHitTarget::Scroll(MouseScrollTarget::ReportCellPopup),
        );
        return;
    }
    match app.overlay.as_ref().unwrap() {
        Overlay::Changes(view) => super::changes::draw(f, view, s, th),
        Overlay::ChangesMenu(sel) => {
            let items = super::changes::menu_items(s);
            draw_menu_popup(f, s.changes_view, &items, *sel, th, Some(app));
        }
        Overlay::FileMenu(sel) => {
            let items = file_menu_items(s);
            draw_menu_popup(f, s.file_menu, &items, *sel, th, Some(app));
        }
        Overlay::FileLoadMenu(sel) => {
            let items = file_load_items(s);
            draw_menu_popup(f, s.file_load_menu, &items, *sel, th, Some(app));
        }
        Overlay::FileImportMenu(sel) => {
            let items = file_import_items(s);
            draw_menu_popup(f, s.file_import_menu, &items, *sel, th, Some(app));
        }
        Overlay::FileSaveMenu(sel) => {
            let items = app.file_save_items();
            let labels: Vec<&str> = items.iter().map(|it| it.label(s)).collect();
            draw_menu_popup(f, s.file_save_menu, &labels, *sel, th, Some(app));
        }
        Overlay::FileLoadSource(kind, sel) => {
            let items = file_load_source_items(*kind, s);
            let title = format!("{} {}", s.file_load_menu, kind.name(s));
            draw_menu_popup(f, &title, &items, *sel, th, Some(app));
        }
        Overlay::FileSaveDest(kind, sel) => {
            let items = file_save_dest_items(*kind, s);
            let title = format!("{} {}", s.file_save_menu, kind.name(s));
            draw_menu_popup(f, &title, &items, *sel, th, Some(app));
        }
        Overlay::Options(sel) => {
            let items = [
                s.settings_item_language,
                s.settings_item_theme,
                s.settings_item_preferences,
                s.settings_item_clear,
            ];
            draw_menu_popup(f, s.options_menu, &items, *sel, th, Some(app));
        }
        Overlay::Preferences(sel) => {
            let mark = |b: bool| if b { "[x]" } else { "[ ]" };
            let exit_item = format!("{} {}", mark(app.confirm_on_exit), s.pref_item_confirm_exit);
            let clear_item = format!(
                "{} {}",
                mark(app.confirm_on_clear),
                s.pref_item_confirm_clear
            );
            let delete_env_item = format!(
                "{} {}",
                mark(app.confirm_on_delete_env),
                s.pref_item_confirm_delete_env
            );
            let delete_request_item = format!(
                "{} {}",
                mark(app.confirm_on_delete_request),
                s.pref_item_confirm_delete_request
            );
            let view_label = match app.default_request_view {
                request::RequestView::Json => "JSON",
                request::RequestView::Hurl => "Hurl",
            };
            let view_item = format!("{}: {view_label}", s.pref_item_default_view);
            let always_save_item = format!(
                "{} {}",
                mark(app.always_save_when_prompted),
                s.pref_item_always_save
            );
            let run_all_batch_item = format!(
                "{} {}",
                mark(app.run_all_batch_mode),
                s.pref_item_run_all_batch
            );
            let discard_on_esc_item = format!(
                "{} {}",
                mark(app.discard_request_edits_on_esc),
                s.pref_item_discard_on_esc
            );
            let items = [
                exit_item.as_str(),
                clear_item.as_str(),
                delete_env_item.as_str(),
                delete_request_item.as_str(),
                always_save_item.as_str(),
                run_all_batch_item.as_str(),
                discard_on_esc_item.as_str(),
                view_item.as_str(),
            ];
            draw_menu_popup(f, s.preferences_menu, &items, *sel, th, Some(app));
        }
        Overlay::Confirm { action, sel } => {
            let question: String = match action {
                ConfirmAction::Exit => {
                    let mut q = s.confirm_exit_q.to_string();
                    // Fold the secret-loss warning into the exit popup (rather
                    // than a second popup) when there are unsaved secret edits.
                    if app.has_unsaved_secret_changes() {
                        q.push(' ');
                        q.push_str(s.confirm_exit_secrets);
                    }
                    // Same treatment for in-memory request edits: they have no
                    // file behind them, so quitting is the moment they vanish.
                    let edits = app.unsaved_request_edits();
                    if edits > 0 {
                        q.push(' ');
                        q.push_str(&s.confirm_exit_edits.replace("{n}", &edits.to_string()));
                    }
                    q
                }
                ConfirmAction::Clear => s.confirm_clear_q.to_string(),
                ConfirmAction::Overwrite(_) => {
                    let name = app
                        .pending_save_path
                        .as_ref()
                        .map(|p| {
                            p.file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| p.to_string_lossy().into_owned())
                        })
                        .unwrap_or_default();
                    s.confirm_overwrite_q.replace("{f}", &name)
                }
                ConfirmAction::DeleteEnv(_) => s.env_delete_confirm.to_string(),
                ConfirmAction::RefreshEnvVar(_, _) => s.env_refresh_override_confirm.to_string(),
                ConfirmAction::ReloadEnvironment(_) => s.env_reload_edits_confirm.to_string(),
                ConfirmAction::DeleteRequest => s.request_delete_confirm.to_string(),
                ConfirmAction::RevertWorkspaceFile(_, path) => {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    s.confirm_revert_file_q.replace("{f}", &name)
                }
                ConfirmAction::RevertRequest(ci, ei) => {
                    let name = app
                        .collections
                        .get(*ci)
                        .and_then(|c| c.entries.get(*ei))
                        .map(|e| {
                            let leaf = crate::tree::entry_path(&e.title).pop().unwrap_or_default();
                            if leaf.is_empty() { e.url.clone() } else { leaf }
                        })
                        .unwrap_or_default();
                    s.confirm_revert_request_q.replace("{r}", &name)
                }
                ConfirmAction::RevertEnv(env_id) => {
                    let (name, n) = app
                        .global_envs
                        .iter()
                        .find(|e| e.id == *env_id)
                        .map(|e| (e.name.clone(), app.changed_env_count(e.id)))
                        .unwrap_or_default();
                    s.confirm_revert_env_q
                        .replace("{e}", &name)
                        .replace("{n}", &n.to_string())
                }
                ConfirmAction::RerunReport => s.confirm_rerun_report_q.to_string(),
                ConfirmAction::ResumeReport => s.confirm_resume_q.to_string(),
            };
            draw_confirm_popup(
                f,
                &question,
                &[s.confirm_yes, s.confirm_no],
                *sel,
                th,
                Some(app),
            );
        }
        Overlay::LanguageMenu(sel) => {
            let items = [s.lang_english, s.lang_french, s.lang_danish];
            draw_menu_popup(f, s.language_label, &items, *sel, th, Some(app));
        }
        Overlay::ThemeEditor(state) => {
            let entries = app.theme_picker_entries(s);
            super::theme_editor::draw_theme_editor(f, state, &entries, s, th, Some(app));
        }
        Overlay::RequestViewMenu(sel) => {
            let items = [s.view_json_label, s.view_hurl_label];
            draw_menu_popup(f, s.default_request_view_label, &items, *sel, th, Some(app));
        }
        Overlay::Help(tab) => {
            // Widen the popup on spacious terminals so long descriptions
            // need to wrap less often (`centered_rect` clamps this further
            // to whatever's actually available on narrow terminals).
            let box_w = f.area().width.saturating_sub(6).clamp(64, 100);
            let inner_w = (box_w as usize).saturating_sub(2); // minus the left/right border

            // Active type-to-filter query (see `TuiApp::help_query`). A row is
            // kept when any of its text columns contains the query (case-
            // insensitively); an empty query keeps everything.
            let query = app.help_query.to_ascii_lowercase();
            let filtering = !query.is_empty();
            let matches = |texts: &[&str]| -> bool {
                query.is_empty()
                    || texts
                        .iter()
                        .any(|t| t.to_ascii_lowercase().contains(query.as_str()))
            };

            let tab_bar = |active: usize| {
                Line::from(vec![
                    Span::styled(
                        format!(" {} ", s.help_tab_shortcuts),
                        if active == 0 {
                            Style::default()
                                .bg(th.accent)
                                .fg(th.bg)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(th.dim)
                        },
                    ),
                    Span::raw(" "),
                    Span::styled(
                        format!(" {} ", s.help_tab_glossary),
                        if active == 1 {
                            Style::default()
                                .bg(th.accent)
                                .fg(th.bg)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(th.dim)
                        },
                    ),
                    Span::raw(" "),
                    Span::styled(
                        format!(" {} ", s.help_tab_reports),
                        if active == 2 {
                            Style::default()
                                .bg(th.accent)
                                .fg(th.bg)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(th.dim)
                        },
                    ),
                    Span::raw("   "),
                    Span::styled(s.help_tab_switch_hint, Style::default().fg(th.dim)),
                ])
            };

            let shortcuts_body = || {
                // Grouped into short, titled sections (mirroring the
                // Glossary tab's two-heading layout) instead of one long
                // flat list — new users found the un-grouped list hard to
                // scan for the shortcut they needed.
                let groups: [(&str, &[(&str, &str)]); 8] = [
                    (
                        s.help_group_navigation,
                        &[
                            ("Tab / Shift+Tab", s.help_focus),
                            ("↑ ↓  / j k", s.help_move),
                            ("^\u{2191} ^\u{2193}", s.help_page_response),
                            ("← \u{2192}  / h l", s.help_switch_tabs),
                        ],
                    ),
                    (
                        s.help_group_tabs,
                        &[
                            ("[ / ], PgUp/PgDn, ^\u{2190}/\u{2192}", s.help_prev_next_tab),
                            ("F2 / x", s.help_rename_close),
                            ("^W", s.help_tab_close),
                            ("u (Tab bar)", s.help_tab_manage),
                            ("^Shift+\u{2190} \u{2192}", s.help_tab_reorder),
                        ],
                    ),
                    (
                        s.help_group_requests,
                        &[
                            ("Enter", s.help_select),
                            (
                                if app.enhanced_keys {
                                    "^Enter, F5"
                                } else {
                                    "F5"
                                },
                                s.help_run,
                            ),
                            ("Alt+F5", s.help_run_all),
                            ("n", s.help_new),
                            ("Shift+H", s.help_raw_mode),
                            ("Shift+J", s.help_raw_json),
                            ("b", s.help_base_url),
                            ("z", s.help_fold_meta),
                            ("u (List pane)", s.help_restore_request),
                            ("^r (List pane)", s.help_revert_request),
                            ("^b (List pane)", s.help_resolve_body_notes),
                            ("^f (workspace, List pane)", s.help_workspace_file_filter),
                            (
                                "Backspace (workspace, List pane)",
                                s.help_workspace_folder_up,
                            ),
                            ("p", s.help_prettify_body),
                            ("m (workspace, List pane)", s.help_move_request),
                            ("c (workspace, List pane)", s.help_copy_request),
                            ("c (List pane)", s.help_duplicate_request),
                            (
                                "Alt+\u{2191} / Alt+\u{2193} (List pane)",
                                s.help_reorder_request,
                            ),
                            ("/ (List pane)", s.help_find_request),
                        ],
                    ),
                    (
                        s.help_group_menus,
                        &[
                            ("f / s", s.help_menus),
                            ("Ctrl+S", s.help_save_active),
                            ("\u{2190} / \u{2192} (File menu)", s.help_menu_submenu_nav),
                            ("w", s.help_workspace_browse),
                            ("\u{2192} / Enter (Workspace)", s.help_workspace_open),
                            ("Shift+N (Workspace)", s.help_workspace_new_item),
                            ("Shift+M (Workspace)", s.help_workspace_move_item),
                            ("^r (File browser)", s.help_browser_reset),
                        ],
                    ),
                    (
                        s.help_group_environments,
                        &[
                            ("r (Env popup)", s.help_reload_var),
                            ("^r (Env popup)", s.help_revert_env),
                            ("F2 (Env panel)", s.help_env_rename),
                            ("a", s.help_env_activate),
                            (
                                "a / right-click (workspace, List pane)",
                                s.help_env_activate_workspace,
                            ),
                            ("/", s.help_env_filter),
                            ("o", s.help_env_source),
                            ("g", s.help_env_goto_active),
                            ("x", s.help_env_delete),
                            ("u (Env panel)", s.help_env_reopen),
                            ("v", s.help_env_view_vars),
                            ("m (v popup)", s.help_reveal_captures),
                        ],
                    ),
                    (
                        s.help_group_editing,
                        &[
                            ("", s.help_row_toggle_delete),
                            ("Ctrl+Z", s.help_text_undo),
                            ("y", s.help_copy_selection),
                            ("Ctrl+C", s.help_ctrl_c),
                            ("^Y", s.help_copy_status),
                            ("a (Response pane)", s.help_text_probe),
                            ("c (Response pane)", s.help_compact),
                            ("m (Captures tab)", s.help_reveal_values),
                            ("\u{2192} / i (Response pane)", s.help_response_section),
                            ("Alt+Click+Drag", s.help_multi_select),
                            ("F2", s.help_save_editor),
                            ("Alt+P", s.help_prettify_body_wizard),
                        ],
                    ),
                    (
                        s.help_group_reports,
                        &[
                            ("Shift+R", s.help_report_new),
                            ("e (report)", s.help_report_edit),
                            ("Enter (report)", s.help_report_nodes),
                            ("r / F5 (report)", s.help_report_run),
                            ("d (report)", s.help_report_dry_run),
                            ("v (report)", s.help_report_view),
                            ("a / Del / Shift+↑↓ (nodes)", s.help_report_nodes_edit),
                            ("Enter (nodes)", s.help_report_nodes_forms),
                            ("Tab / Shift+Tab (report)", s.help_report_focus_cycle),
                            ("↑↓←→ / Home / End (grid)", s.help_report_grid),
                            ("^↑ / ^↓ (grid)", s.help_report_grid_page),
                            ("↑↓ / Enter (ws tree)", s.help_report_workspace_tree),
                            ("/ (report)", s.help_report_filter),
                            ("o (grid)", s.help_report_sort),
                            ("x (grid)", s.help_report_rerun_row),
                            ("Space (grid)", s.help_report_mark_row),
                            ("X (grid)", s.help_report_rerun_failed),
                            ("Ctrl+E (report)", s.help_report_export),
                            ("Ctrl+O (report)", s.help_report_open_export),
                            ("B (report)", s.help_report_baseline),
                            ("c (report)", s.help_report_columns),
                            ("F (report)", s.help_report_reformat),
                            ("b (report)", s.help_report_bind),
                            ("p (report)", s.help_report_params),
                            ("Esc (report)", s.help_report_leave_edit),
                            ("Ctrl+←/→ (report)", s.help_report_word_move),
                            ("→ (report)", s.help_report_complete),
                        ],
                    ),
                    (
                        s.help_group_panels,
                        &[
                            ("+ / -", s.help_resize),
                            ("< / >", s.help_resize_width),
                            ("Esc", s.help_cancel),
                            ("q / Esc", s.help_quit),
                        ],
                    ),
                ];
                let mut body = Vec::new();
                for (heading, entries) in groups.iter() {
                    let kept: Vec<&(&str, &str)> = entries
                        .iter()
                        .filter(|(k, d)| matches(&[k, d, heading]))
                        .collect();
                    if kept.is_empty() {
                        continue;
                    }
                    if !body.is_empty() {
                        body.push(Line::raw(""));
                    }
                    body.push(help_section_divider(heading, inner_w, th));
                    for &(shortcut, desc) in kept {
                        body.extend(help_entry_lines(shortcut, desc, inner_w));
                    }
                }
                body
            };

            let glossary_body = || {
                let render_group =
                    |body: &mut Vec<Line<'static>>,
                     heading: &str,
                     entries: &[(&str, Color, &str, &str)]| {
                        let kept: Vec<&(&str, Color, &str, &str)> = entries
                            .iter()
                            .filter(|(_, _, label, desc)| matches(&[label, desc, heading]))
                            .collect();
                        if kept.is_empty() {
                            return;
                        }
                        if !body.is_empty() {
                            body.push(Line::raw(""));
                        }
                        body.push(help_section_divider(heading, inner_w, th));
                        for &&(icon, color, label, desc) in kept.iter() {
                            body.extend(glossary_entry_lines(icon, color, label, desc, inner_w));
                        }
                    };

                let mut body: Vec<Line<'static>> = Vec::new();
                let entries: [(&str, Color, &str, &str); 4] = [
                    (
                        "\u{25cf}",
                        th.subst,
                        s.glossary_label_literal,
                        s.glossary_desc_literal,
                    ),
                    (
                        "\u{25cf}",
                        th.ok,
                        s.glossary_label_loaded,
                        s.glossary_desc_loaded,
                    ),
                    (
                        "\u{25cf}",
                        th.pending,
                        s.glossary_label_pending,
                        s.glossary_desc_pending,
                    ),
                    (
                        "\u{25cf}",
                        th.err,
                        s.glossary_label_failed,
                        s.glossary_desc_failed,
                    ),
                ];
                render_group(&mut body, s.glossary_heading, &entries);
                // A second group covers every other icon shown around the
                // app (list rows, tab bar, form editor) so this one tab is
                // a complete legend rather than just the substitution dots.
                let icon_entries: [(&str, Color, &str, &str); 8] = [
                    (
                        "\u{270e}",
                        th.accent,
                        s.glossary_label_modified,
                        s.glossary_desc_modified,
                    ),
                    (
                        "\u{271a}",
                        th.ok,
                        s.glossary_label_added,
                        s.glossary_desc_added,
                    ),
                    (
                        "\u{2713}",
                        th.ok,
                        s.glossary_label_passed,
                        s.glossary_desc_passed,
                    ),
                    (
                        "\u{2717}",
                        th.err,
                        s.glossary_label_run_failed,
                        s.glossary_desc_run_failed,
                    ),
                    (
                        "\u{2026}",
                        th.pending,
                        s.glossary_label_running,
                        s.glossary_desc_running,
                    ),
                    (GIT_ICON, th.text, s.glossary_label_git, s.glossary_desc_git),
                    (
                        FOLDER_ICON,
                        th.accent,
                        s.glossary_label_folder,
                        s.glossary_desc_folder,
                    ),
                    (
                        "\u{2039}\u{203a}",
                        th.dim,
                        s.glossary_label_scroll_hint,
                        s.glossary_desc_scroll_hint,
                    ),
                ];
                render_group(&mut body, s.glossary_heading_icons, &icon_entries);
                body
            };

            let reports_body = || {
                // Render one titled group whose descriptions all align to that
                // group's own widest key (so long grammar left-hand sides don't
                // shove their descriptions out of line with the short ones).
                // Under an active filter, only matching rows are kept and a
                // group with no matches is dropped entirely.
                let group = |body: &mut Vec<Line<'static>>,
                             heading: &'static str,
                             entries: &[(&'static str, &'static str)]| {
                    let kept: Vec<&(&'static str, &'static str)> = entries
                        .iter()
                        .filter(|(k, d)| matches(&[k, d, heading]))
                        .collect();
                    if kept.is_empty() {
                        return;
                    }
                    if !body.is_empty() {
                        body.push(Line::raw(""));
                    }
                    body.push(help_section_divider(heading, inner_w, th));
                    let key_col = kept
                        .iter()
                        .map(|(k, _)| k.chars().count())
                        .max()
                        .unwrap_or(0)
                        .clamp(6, 34);
                    for &&(code, desc) in kept.iter() {
                        body.extend(help_entry_lines_col(code, desc, key_col, inner_w));
                    }
                };

                let mut body: Vec<Line<'static>> = Vec::new();
                // The prose intro is orientation, not a searchable entry, so it's
                // hidden while filtering to keep the results tight.
                if !filtering {
                    body.push(help_section_divider(
                        s.help_reports_about_heading,
                        inner_w,
                        th,
                    ));
                    for para in [s.help_reports_about_1, s.help_reports_about_2] {
                        body.push(Line::from(Span::styled(para, Style::default().fg(th.text))));
                        body.push(Line::raw(""));
                    }
                    // Drop the trailing blank so the first group's own leading
                    // blank isn't doubled up.
                    body.pop();
                }

                group(
                    &mut body,
                    s.help_reports_shortcuts_heading,
                    &[
                        ("Shift+R", s.help_report_new),
                        ("e", s.help_report_edit),
                        ("Enter", s.help_report_nodes),
                        ("r / F5", s.help_report_run),
                        ("d", s.help_report_dry_run),
                        ("v", s.help_report_view),
                        ("a / Del / Shift+↑↓ (nodes)", s.help_report_nodes_edit),
                        ("Enter (nodes)", s.help_report_nodes_forms),
                        ("Tab / Shift+Tab", s.help_report_focus_cycle),
                        ("↑↓←→ / Home / End (grid)", s.help_report_grid),
                        ("^↑ / ^↓ (grid)", s.help_report_grid_page),
                        ("↑↓ / Enter (ws tree)", s.help_report_workspace_tree),
                        ("/", s.help_report_filter),
                        ("Ctrl+E", s.help_report_export),
                        ("Ctrl+O", s.help_report_open_export),
                        ("B", s.help_report_baseline),
                        ("c", s.help_report_columns),
                        ("F", s.help_report_reformat),
                        ("b", s.help_report_bind),
                        ("p", s.help_report_params),
                        ("Esc", s.help_report_leave_edit),
                        ("Ctrl+←/→", s.help_report_word_move),
                        ("→", s.help_report_complete),
                    ],
                );
                group(
                    &mut body,
                    s.help_reports_grammar_heading,
                    &[
                        ("# collection: PATH", s.help_grammar_collection),
                        ("# name: TEXT / TEXT_{time}", s.help_grammar_name),
                        ("# environment: NAME", s.help_grammar_environment),
                        ("KEY = value", s.help_grammar_assign),
                        ("REQUEST NAME", s.help_grammar_request),
                        ("REPORT REQUEST NAME [AS COL]", s.help_grammar_report),
                        ("REPORT REQUEST NAME SHOW(a, b)", s.help_grammar_show),
                        ("REPORT REQUEST NAME HIDE(a, b)", s.help_grammar_hide),
                        (
                            "REPORT COL AS N STATISTICS(MEAN)",
                            s.help_grammar_statistics,
                        ),
                        ("REPORT COL AS N IMAGE(HEIGHT 110)", s.help_grammar_image),
                        ("WITH Name: query [STATISTICS]", s.help_grammar_with),
                        ("Result", s.help_grammar_result),
                        ("PARALLEL[(n)] FOR …", s.help_grammar_parallel),
                    ],
                );
                group(
                    &mut body,
                    s.help_reports_loops_heading,
                    &[
                        ("FOR VAR IN SRC … END", s.help_grammar_for),
                        ("FOR (A, B) IN SRC", s.help_grammar_for_tuple),
                        ("FOR (A, _, ...) IN SRC", s.help_grammar_pattern),
                        ("LIST NAME = SRC", s.help_grammar_list),
                        ("[ \"a\", (\"x\",\"y\") ]", s.help_grammar_list_literal),
                        ("FILES \"dir\" [MATCH \"g\"]", s.help_grammar_files),
                        (
                            "FOLDERS \"dir\" [MATCH \"g\"] [WITH r=\"g\"[?]]",
                            s.help_grammar_folders,
                        ),
                        ("TUPLES FROM \"data.csv\"", s.help_grammar_tuples),
                        ("ZIP(a, b, …)", s.help_grammar_zip),
                        ("CONCAT(a, b, …)", s.help_grammar_concat),
                        ("ENVS \"au\", \"eu\"", s.help_grammar_envs),
                        (
                            "BASELINE(FILE(\"snap.baseline\"))",
                            s.help_grammar_baseline_file,
                        ),
                    ],
                );
                body
            };

            let mut lines = vec![
                Line::styled(
                    s.help_heading,
                    Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
                ),
                tab_bar(*tab),
            ];
            // Show the active filter (and let the user see what they've typed)
            // on its own line just under the tab strip.
            if filtering {
                lines.push(Line::from(vec![
                    Span::styled(s.help_filter_label, Style::default().fg(th.dim)),
                    Span::styled(
                        app.help_query.clone(),
                        Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
                    ),
                ]));
            }
            let body = match *tab {
                0 => shortcuts_body(),
                1 => glossary_body(),
                _ => reports_body(),
            };
            // A filter that matches nothing on this tab would otherwise leave a
            // blank void — say so, and point out the filter spans every tab.
            if filtering && body.is_empty() {
                lines.push(Line::raw(""));
                lines.push(Line::styled(
                    s.help_filter_no_matches,
                    Style::default().fg(th.dim),
                ));
            } else {
                lines.extend(body);
            }

            // With no filter, all three tabs share one fixed height (the
            // tallest body) so switching tabs doesn't resize the popup out
            // from under the user — a stable box makes the tab strip read as
            // one steady window rather than a jarring resize on every switch.
            // Under a filter the bodies shrink to the matches, so the popup is
            // sized to the current (filtered) content instead. `centered_rect`
            // further caps this to the terminal's own height on small
            // terminals, in which case the body is scrolled (Up/Down) with a
            // scrollbar on the right border rather than clipping off the
            // bottom silently.
            let content_len = if filtering {
                lines.len()
            } else {
                lines
                    .len()
                    .max(2 + shortcuts_body().len())
                    .max(2 + glossary_body().len())
                    .max(2 + reports_body().len())
            };
            let box_h = content_len as u16 + 2;
            let area = centered_rect(box_w, box_h, f.area());
            f.render_widget(Clear, area);
            // The app names itself here rather than in a row of its own: the
            // overlay is already a titled panel, and "what is this, and which
            // version" is the question its reader is closest to asking.
            let title = format!(
                "{} {} — {} — {}",
                s.app_heading,
                env!("CARGO_PKG_VERSION"),
                s.help_title,
                match *tab {
                    0 => s.help_tab_shortcuts,
                    1 => s.help_tab_glossary,
                    _ => s.help_tab_reports,
                }
            );
            let visible_rows = area.height.saturating_sub(2) as usize;
            let max_scroll = content_len.saturating_sub(visible_rows) as u16;
            if app.help_scroll > max_scroll {
                app.help_scroll = max_scroll;
            }
            let scroll = app.help_scroll;
            f.render_widget(
                Paragraph::new(lines)
                    .block(panel(title, true, th))
                    .wrap(Wrap { trim: false })
                    .scroll((scroll, 0)),
                area,
            );
            if max_scroll > 0 {
                let bar_area = Rect {
                    x: area.x + area.width - 1,
                    y: area.y + 1,
                    width: 1,
                    height: visible_rows as u16,
                };
                draw_scrollbar(f, bar_area, content_len, visible_rows, scroll as usize, th);
            }
            if scroll <= 1 {
                let tab_y = area.y + 1 + (1 - scroll);
                if tab_y < area.bottom().saturating_sub(1) {
                    let labels = [
                        (0, s.help_tab_shortcuts),
                        (1, s.help_tab_glossary),
                        (2, s.help_tab_reports),
                    ];
                    let mut x = area.x.saturating_add(1);
                    for (i, label) in labels {
                        let w = label.chars().count() as u16 + 2;
                        if x < area.right().saturating_sub(1) {
                            app.push_mouse_hit(
                                MouseLayer::Overlay,
                                Rect::new(x, tab_y, w.min(area.right() - 1 - x), 1),
                                MouseHitTarget::HelpTab(i),
                            );
                        }
                        x = x.saturating_add(w).saturating_add(1);
                    }
                }
            }
            app.push_mouse_hit(
                MouseLayer::Overlay,
                area,
                MouseHitTarget::Scroll(MouseScrollTarget::Help),
            );
        }
        Overlay::ReportColumns(picker) => {
            draw_report_columns_overlay(f, picker, s, th, Some(app));
        }
        Overlay::ReportBind(picker) => {
            draw_report_bind_overlay(f, picker, s, th, Some(app));
        }
        Overlay::ProbeMenu(menu) => {
            draw_probe_menu_overlay(f, menu, s, th, Some(app));
        }
        Overlay::ReportNodeMenu(menu) => {
            draw_report_node_menu_overlay(f, menu, s, th, Some(app));
        }
        Overlay::ReportSettingMenu(menu) => {
            draw_report_setting_menu_overlay(f, menu, s, th, Some(app));
        }
        Overlay::ReportNodeRequest(form) => {
            draw_report_node_request_overlay(f, form, s, th, Some(app));
        }
        Overlay::ReportNodeEnvs(form) => {
            draw_report_node_envs_overlay(f, form, s, th, Some(app));
        }
        Overlay::ReportNodeWithField(form) => {
            draw_report_node_with_field_overlay(f, form, s, th, Some(app));
        }
        Overlay::ReportNodeAssign(form) => {
            draw_report_node_assign_overlay(f, form, s, th, Some(app));
        }
        Overlay::ReportNodeList(form) => {
            draw_report_node_list_overlay(f, form, s, th, Some(app));
        }
        Overlay::ReportNodeVars(form) => {
            draw_report_node_vars_overlay(f, form, s, th, Some(app));
        }
        Overlay::ReportNodeComputed(form) => {
            draw_report_node_computed_overlay(f, form, s, th, Some(app));
        }
        Overlay::ReportNodeFiles(form) => {
            draw_report_node_files_overlay(f, form, s, th, Some(app));
        }
        Overlay::Prompt {
            kind,
            editor,
            title,
            mask,
            reset_to,
            secret_intact,
            secret_checkbox,
        } => {
            let ml = editor.multiline;
            // Grow the box by one line to fit the "still secret?" checkbox row.
            let h = if ml {
                14
            } else if secret_checkbox.is_some() {
                5
            } else {
                3
            };
            // Build the title/hint first so the box can be widened to fit it:
            // long titles (e.g. the workspace "New report (path relative to
            // workspace)" prompt — longer still in other languages) were being
            // clipped by the panel border on the fixed-width single-line box.
            let mut hint = if matches!(kind, PromptKind::Raw { .. }) {
                format!("{title}  ({})", s.raw_mode_hint)
            } else if matches!(kind, PromptKind::RawJson(_)) {
                format!("{title}  ({})", s.raw_json_hint)
            } else if ml {
                format!("{title}  ({})", s.prompt_save_hint_ml)
            } else {
                format!("{title}  ({})", s.prompt_save_hint_sl)
            };
            // Offer a reset only when the field has been changed from its
            // originally-loaded value.
            if reset_to
                .as_deref()
                .is_some_and(|orig| orig != editor.text())
            {
                hint.push_str(&format!("  ·  {}", s.prompt_reset_hint));
            }
            if secret_checkbox.is_some() {
                hint.push_str(&format!("  ·  {}", s.env_still_secret_hint));
            }
            let base_w = if ml {
                (f.area().width * 8 / 10).max(30)
            } else {
                64
            };
            // Widen to fit the title on the top border — 2 columns for the
            // corners plus a little breathing room — but never past the
            // terminal width (centered_rect clamps too).
            let title_w = Line::from(hint.as_str()).width() as u16;
            let w = base_w.max(title_w.saturating_add(4)).min(f.area().width);
            let area = centered_rect(w, h, f.area());
            f.render_widget(Clear, area);
            let block = panel(hint, true, th);
            let inner = block.inner(area);
            f.render_widget(block, area);
            // Reserve the last inner row for the checkbox when applicable.
            let (editor_area, checkbox_area) = if let Some(checked) = secret_checkbox {
                let rows =
                    Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).split(inner);
                (rows[0], Some((rows[1], checked)))
            } else {
                (inner, None)
            };
            if *mask && *secret_intact {
                // Draw the untouched secret as a fixed-width mask so its length
                // is not leaked (the value itself is never shown).
                f.render_widget(
                    Paragraph::new(crate::environment::SECRET_MASK)
                        .style(Style::default().fg(th.text)),
                    editor_area,
                );
                let cx = editor_area.x + crate::environment::SECRET_MASK.chars().count() as u16;
                f.set_cursor_position(ratatui::layout::Position::new(
                    cx.min(editor_area.right().saturating_sub(1)),
                    editor_area.y,
                ));
            } else {
                render_editor(f, editor_area, editor, *mask, th);
                // Show the dimmed save-extension ghost (".hurl"/".vars") after the
                // filename when it hasn't been typed yet, so Tab/Right can complete
                // it. Only for single-line, unmasked file prompts that still fit.
                let ghost = kind.save_ghost();
                if !ml && !*mask && !ghost.is_empty() {
                    let text = editor.text();
                    let len = text.chars().count() as u16;
                    if !text.ends_with(ghost) && len < editor_area.width {
                        let gx = editor_area.x + len;
                        let avail = editor_area.right().saturating_sub(gx);
                        if avail > 0 {
                            let shown: String = ghost.chars().take(avail as usize).collect();
                            f.render_widget(
                                Paragraph::new(shown).style(Style::default().fg(th.dim)),
                                Rect::new(gx, editor_area.y, avail, 1),
                            );
                        }
                    }
                }
            }
            // Only Raw Mode's / Raw JSON Mode's editor supports mouse
            // click-drag text selection (see `TuiApp::on_mouse`); recording
            // this Rect for every other prompt kind would be harmless but
            // meaningless, so it's scoped to the two cases that actually
            // hit-test against it.
            app.prompt_editor_area =
                if matches!(kind, PromptKind::Raw { .. } | PromptKind::RawJson(_)) {
                    editor_area
                } else {
                    Rect::default()
                };
            app.push_mouse_hit(
                MouseLayer::Overlay,
                editor_area,
                MouseHitTarget::PromptEditor,
            );
            if let Some((area, checked)) = checkbox_area {
                let mark = if *checked { "[x]" } else { "[ ]" };
                let fg = if *checked { th.pending } else { th.ok };
                f.render_widget(
                    Paragraph::new(format!(
                        "{mark} {}",
                        if *checked {
                            s.env_still_secret
                        } else {
                            s.env_store_literal
                        }
                    ))
                    .style(Style::default().fg(fg)),
                    area,
                );
                app.push_mouse_hit(
                    MouseLayer::Overlay,
                    area,
                    MouseHitTarget::PromptSecretCheckbox,
                );
            }
        }
        Overlay::Browser(action, ex) => {
            let w = (f.area().width * 7 / 10).max(50);
            let h = (f.area().height * 7 / 10).max(10);
            let area = centered_rect(w, h, f.area());
            f.render_widget(Clear, area);
            app.set_mouse_layer(MouseLayer::Overlay);
            if action.is_save_to_folder() {
                // Reserve a bordered filename box at the bottom that the user
                // can Tab to and press Enter to save into the current folder.
                // The report-export picker also gets a one-line format strip
                // above it (CSV/JSON/HTML/XLSX; the active one derived from the
                // typed extension, cycled with ↑/↓ while the name is focused).
                let show_formats = *action == FileAction::SaveReportCsvChooseFolder;
                // The type-to-filter strip only appears while a query is
                // active, so it takes a row of its own between the list and
                // whatever sits below it rather than reserving space always.
                let show_query = !app.browser_query.is_empty();
                let mut heights = vec![Constraint::Min(3)];
                if show_query {
                    heights.push(Constraint::Length(1));
                }
                if show_formats {
                    heights.push(Constraint::Length(1));
                }
                heights.push(Constraint::Length(3));
                let rows = Layout::vertical(heights).split(area);
                draw_browser_list(f, app, ex, rows[0], s, th);
                let mut next = 1;
                if show_query {
                    draw_browser_filter_strip(f, rows[next], &app.browser_query, s, th);
                    next += 1;
                }
                if show_formats {
                    draw_export_format_strip(f, rows[next], &app.browser_name.text(), s, th);
                    next += 1;
                }
                let name_row = rows[next];
                let focused = app.browser_name_focused;
                let label = if *action == FileAction::SaveWorkspaceChooseFolder {
                    s.browser_foldername_label
                } else {
                    s.browser_filename_label
                };
                let title = if focused {
                    format!("{label}  ({})", s.browser_name_hint)
                } else {
                    label.to_string()
                };
                // Use the shared themed panel (accent border + bold title when
                // focused, dim otherwise, panel background) so the field looks
                // like every other bordered box in the app.
                let block = panel(title, focused, th);
                let inner = block.inner(name_row);
                f.render_widget(block, name_row);
                if focused {
                    render_editor(f, inner, &app.browser_name, false, th);
                } else {
                    // The folder list owns the cursor while unfocused; render
                    // the pending name statically (no caret) so it's clear the
                    // field isn't the active pane.
                    f.render_widget(
                        Paragraph::new(app.browser_name.text()).style(Style::default().fg(th.dim)),
                        inner,
                    );
                }
                app.push_mouse_hit(MouseLayer::Overlay, inner, MouseHitTarget::BrowserNameField);
                register_browser_hits(app, ex, rows[0]);
            } else if !app.browser_query.is_empty() {
                // An active type-to-filter query gets a one-line strip beneath
                // the list so it's obvious the list is being filtered (and by
                // what) rather than mysteriously short.
                let rows =
                    Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(area);
                draw_browser_list(f, app, ex, rows[0], s, th);
                register_browser_hits(app, ex, rows[0]);
                draw_browser_filter_strip(f, rows[1], &app.browser_query, s, th);
            } else {
                draw_browser_list(f, app, ex, area, s, th);
                register_browser_hits(app, ex, area);
            }
        }
        Overlay::NewRequest(form) => {
            draw_new_request_with_hits(f, form, s, th, app.enhanced_keys, Some(app))
        }
        Overlay::EnvVarForm(form) => draw_env_var_form(f, form, s, th, Some(app)),
        Overlay::RemoteGit(w) => draw_remote_wizard_with_hits(f, w, s, th, Some(app)),
        Overlay::PostmanImport(w) => draw_postman_wizard(f, w, s, th),
        Overlay::GitSave(w) => draw_git_save_wizard_with_hits(f, w, s, th, Some(app)),
        Overlay::EnvPopup(popup) => draw_env_popup(f, app, popup, s, th),
        Overlay::EnvCollision(collision) => draw_env_collision(f, collision, s, th, Some(app)),
        Overlay::WorkspacePicker(picker) => draw_workspace_picker(f, picker, s, th, Some(app)),
        Overlay::CloseGitWorkspace { path, sel, .. } => {
            let question = s
                .close_git_workspace_q
                .replace("{p}", &path.to_string_lossy());
            let choices = [
                s.close_git_workspace_keep,
                s.close_git_workspace_delete,
                s.close_git_workspace_cancel,
            ];
            draw_confirm_popup(f, &question, &choices, *sel, th, Some(app));
        }
        Overlay::WorkspaceReloadConfirm { reload, sel, .. } => {
            let ref_label = if reload.origin.ref_kind == crate::git_remote::RefKind::Branch {
                s.git_branches
            } else {
                s.git_tags
            };
            let question = s
                .workspace_reload_confirm_q
                .replace("{name}", &reload.tab_name)
                .replace(
                    "{ref}",
                    &format!("[{ref_label}] {}", reload.origin.ref_name),
                )
                .replace("{url}", &reload.origin.repo_url);
            draw_confirm_popup(
                f,
                &question,
                &[s.confirm_yes, s.confirm_no],
                *sel,
                th,
                Some(app),
            );
        }
        Overlay::WorkspaceReloadLoading { idx } => {
            let name = app
                .collections
                .get(*idx)
                .map(|c| c.name.as_str())
                .unwrap_or("");
            let text = format!("{} ({name})", s.workspace_reload_loading);
            let w = (text.chars().count() as u16 + 4).max(30);
            let area = centered_rect(w, 5, f.area());
            f.render_widget(Clear, area);
            let block = Block::default().borders(Borders::ALL);
            f.render_widget(
                Paragraph::new(text)
                    .block(block)
                    .wrap(Wrap { trim: true })
                    .alignment(ratatui::layout::Alignment::Center),
                area,
            );
        }
        Overlay::WorkspaceStorageChoice { sel, .. } => {
            let choices = [s.git_workspace_storage_temp, s.git_workspace_storage_choose];
            draw_confirm_popup(f, s.git_workspace_storage_q, &choices, *sel, th, Some(app));
        }
        Overlay::WorkspaceGitSaveUnsaved { sel, .. } => {
            let choices = [
                s.git_save_ws_unsaved_save,
                s.git_save_ws_unsaved_ignore,
                s.git_save_ws_unsaved_cancel,
            ];
            draw_confirm_popup(f, s.git_save_ws_unsaved_q, &choices, *sel, th, Some(app));
        }
        Overlay::WorkspaceSwitchUnsaved { sel, .. } => {
            let choices = [
                s.ws_switch_unsaved_save,
                s.ws_switch_unsaved_discard,
                s.ws_switch_unsaved_cancel,
            ];
            draw_confirm_popup(f, s.ws_switch_unsaved_q, &choices, *sel, th, Some(app));
        }
        Overlay::StaleBodyNotes { ci, ei, sel } => {
            // The first choice is spelled differently when the notes can't be
            // taken back, so the reason is on the choice itself rather than
            // left for the user to discover by picking it.
            let adopt = app
                .collections
                .get(*ci)
                .and_then(|c| c.entries.get(*ei))
                .is_some_and(|e| e.can_adopt_body_notes());
            let choices = [
                if adopt {
                    s.notes_stale_adopt
                } else {
                    s.notes_stale_adopt_blocked
                },
                s.notes_stale_discard,
                s.notes_stale_cancel,
            ];
            draw_confirm_popup(f, s.notes_stale_title, &choices, *sel, th, Some(app));
        }
        // Handled by the early-return above — unreachable in practice.
        Overlay::ReportCellPopup { .. } => unreachable!("ReportCellPopup is drawn above"),
    }
}

fn register_browser_hits(app: &TuiApp, ex: &ratatui_explorer::FileExplorer, area: Rect) {
    let inner = Rect {
        x: area.x.saturating_add(1),
        y: area.y.saturating_add(1),
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(2),
    };
    app.push_mouse_hit(
        MouseLayer::Overlay,
        inner,
        MouseHitTarget::Scroll(MouseScrollTarget::BrowserList),
    );
    let len = ex.files().len();
    if len == 0 || inner.height == 0 {
        return;
    }
    let visible = inner.height as usize;
    let selected = ex.selected_idx().min(len - 1);
    let first = if selected >= visible {
        selected + 1 - visible
    } else {
        0
    };
    for row in first..len.min(first + visible) {
        app.push_mouse_hit(
            MouseLayer::Overlay,
            Rect::new(inner.x, inner.y + (row - first) as u16, inner.width, 1),
            MouseHitTarget::BrowserListRow(row),
        );
    }
}

/// The "add environment variable" popup: a two-column `Key | Value` table with
/// one editable row. The focused cell shows a cursor and a subtle background.
pub(crate) fn draw_env_var_form(
    f: &mut Frame,
    form: &EnvVarForm,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    let area = centered_rect(70, 7, f.area());
    f.render_widget(Clear, area);
    let block = panel(s.env_add_var_title.to_string(), true, th);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let rows = Layout::vertical([
        Constraint::Length(1), // column headers
        Constraint::Length(1), // input cells
        Constraint::Min(0),    // spacer
        Constraint::Length(1), // key hint
    ])
    .split(inner);
    let split = |r: Rect| {
        Layout::horizontal([Constraint::Percentage(40), Constraint::Percentage(60)])
            .spacing(2)
            .split(r)
    };
    let head = split(rows[0]);
    let cells = split(rows[1]);
    let lbl = |t: &str| {
        Paragraph::new(Span::styled(
            t.to_string(),
            Style::default().fg(th.dim).add_modifier(Modifier::BOLD),
        ))
    };
    f.render_widget(lbl(s.hdr_key), head[0]);
    f.render_widget(lbl(s.hdr_value), head[1]);
    render_line_field(f, cells[0], &form.key, !form.on_value, false, th);
    render_line_field(f, cells[1], &form.value, form.on_value, false, th);
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
        app.push_mouse_hit(
            MouseLayer::Overlay,
            cells[0],
            MouseHitTarget::EnvVarField(false),
        );
        app.push_mouse_hit(
            MouseLayer::Overlay,
            cells[1],
            MouseHitTarget::EnvVarField(true),
        );
    }

    let hint = format!("Tab {} · {}", s.env_var_switch, s.prompt_save_hint_sl);
    f.render_widget(
        Paragraph::new(Span::styled(hint, Style::default().fg(th.dim))),
        rows[3],
    );
}

/// The 4-choice popup shown when loading an environment whose name collides
/// with one already in the Global Environments list.
pub(crate) fn draw_env_collision(
    f: &mut Frame,
    collision: &EnvCollision,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    let items = [
        s.env_collision_replace,
        s.env_collision_keep_both,
        s.env_collision_abort,
        s.env_collision_rename,
    ];
    draw_menu_popup(f, s.env_collision_title, &items, collision.sel, th, app);
}

/// The recursive file-tree popup used both to auto-prompt (when a Workspace
/// tab has no collection chosen yet) and on-demand (global `w` key) to pick
/// which `.hurl`/`.json` file inside a Workspace folder to load. Directory
/// rows are unselectable visual grouping (bold, folder icon); file rows are
/// the only ones `nav()`/Enter act on.
pub(crate) fn draw_workspace_picker(
    f: &mut Frame,
    picker: &WorkspacePickerState,
    s: &Strings,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    let w = (f.area().width * 7 / 10).max(50);
    let h = (f.area().height * 7 / 10).max(10);
    let area = centered_rect(w, h, f.area());
    f.render_widget(Clear, area);
    let filter_label = if picker.filter_hurl_json {
        s.workspace_filter_on
    } else {
        s.workspace_filter_off
    };
    let title = format!(
        "{} [{filter_label}] — {}",
        s.workspace_picker_title,
        picker.root.display()
    );
    let block = panel(title, true, th);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let rows = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).split(inner);
    if picker.entries.is_empty() {
        f.render_widget(
            Paragraph::new(s.workspace_no_files).style(Style::default().fg(th.dim)),
            rows[0],
        );
        return;
    }
    let items: Vec<ListItem> = picker
        .entries
        .iter()
        .map(|e| {
            let indent = "  ".repeat(e.depth);
            if e.is_dir {
                ListItem::new(Line::styled(
                    format!("{indent}{FOLDER_ICON} {}/", e.display_name),
                    Style::default().fg(th.accent).add_modifier(Modifier::BOLD),
                ))
            } else if crate::workspace::is_report_file(&e.path) {
                ListItem::new(Line::styled(
                    format!("{indent}{REPORT_ICON} {}", e.display_name),
                    Style::default().fg(th.accent),
                ))
            } else {
                ListItem::new(Line::styled(
                    format!("{indent}{}", e.display_name),
                    Style::default().fg(th.text),
                ))
            }
        })
        .collect();
    let list = List::new(items)
        .highlight_style(
            Style::default()
                .bg(th.accent)
                .fg(th.bg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("› ");
    // Tagged with the folder and filter this listing came from, so a picker
    // reopened somewhere else (or with the filter toggled, which rebuilds the
    // whole list) starts at the top instead of in the middle of nowhere.
    let ctx = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        picker.root.hash(&mut h);
        picker.filter_hurl_json.hash(&mut h);
        h.finish()
    };
    let fallback = ListScroll::default();
    let scroll = app.map_or(&fallback, |a| &a.ws_picker_scroll);
    let picker_offset = scroll.render_ctx(
        f,
        rows[0],
        list,
        Some(picker.selected),
        picker.entries.len(),
        ctx,
    );
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
        app.push_mouse_hit(
            MouseLayer::Overlay,
            rows[0],
            MouseHitTarget::Scroll(MouseScrollTarget::WorkspacePicker),
        );
        let first = picker_offset;
        let visible = rows[0].height as usize;
        for row in first..picker.entries.len().min(first + visible) {
            app.push_mouse_hit(
                MouseLayer::Overlay,
                Rect::new(
                    rows[0].x,
                    rows[0].y + (row - first) as u16,
                    rows[0].width,
                    1,
                ),
                MouseHitTarget::WorkspacePickerRow(row),
            );
        }
    }
    let hint = Paragraph::new(Line::styled(
        match picker.mode {
            WsPickerMode::AddRequest => s.workspace_picker_hint_add,
            WsPickerMode::MoveRequest => s.workspace_picker_hint_move,
            WsPickerMode::CopyRequest => s.workspace_picker_hint_copy,
            WsPickerMode::Browse => s.workspace_picker_hint,
        },
        Style::default().fg(th.dim),
    ));
    f.render_widget(hint, rows[1]);
}

/// Renders a menu label written with the "(X)" mnemonic convention (see
/// `app::menu_mnemonic`, which parses the very same strings for key
/// matching) as plain text with the mnemonic letter underlined and the
/// surrounding parens dropped — e.g. `"En(v)ironment…"` renders as
/// "Environment…" with the "v" underlined. Replaces the old bracketed look
/// (which several users found visually distracting) without touching the
/// underlying i18n strings or the key-matching logic, which both keep
/// working against the original "(X)" text. Labels with no such marker
/// (e.g. Preferences toggle rows) render unchanged.
pub(crate) fn mnemonic_spans(label: &str, style: Style) -> Vec<Span<'static>> {
    // Only a mnemonic marker when exactly one char sits between the
    // parens — matches `app::menu_mnemonic`'s own check.
    if let Some(open) = label.find('(')
        && let Some(close) = label[open + 1..]
            .find(')')
            .map(|r| open + 1 + r)
            .filter(|&close| close == open + 2)
    {
        let before = label[..open].to_string();
        let letter = label[open + 1..close].to_string();
        let after = label[close + 1..].to_string();
        let mut spans = Vec::with_capacity(3);
        if !before.is_empty() {
            spans.push(Span::styled(before, style));
        }
        spans.push(Span::styled(
            letter,
            style.add_modifier(Modifier::UNDERLINED),
        ));
        if !after.is_empty() {
            spans.push(Span::styled(after, style));
        }
        return spans;
    }
    vec![Span::styled(label.to_string(), style)]
}

pub(crate) fn draw_menu_popup(
    f: &mut Frame,
    title: &str,
    items: &[&str],
    sel: usize,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
    }
    let width = items
        .iter()
        .map(|i| i.len())
        .max()
        .unwrap_or(10)
        .max(title.len()) as u16
        + 6;
    let height = items.len() as u16 + 2;
    let area = centered_rect(width, height, f.area());
    f.render_widget(Clear, area);
    let list_items: Vec<ListItem> = items
        .iter()
        .map(|i| ListItem::new(Line::from(mnemonic_spans(i, Style::default().fg(th.text)))))
        .collect();
    let list = List::new(list_items)
        .block(panel(title.to_string(), true, th))
        .highlight_style(
            Style::default()
                .bg(th.accent)
                .fg(th.bg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("› ");
    let mut st = ListState::default();
    st.select(Some(sel));
    f.render_stateful_widget(list, area, &mut st);
    if let Some(app) = app {
        let inner = Rect {
            x: area.x.saturating_add(1),
            y: area.y.saturating_add(1),
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };
        app.push_mouse_hit(
            MouseLayer::Overlay,
            inner,
            MouseHitTarget::Scroll(MouseScrollTarget::OverlayList),
        );
        let first = st.offset();
        let visible = inner.height as usize;
        for row in first..items.len().min(first + visible) {
            app.push_mouse_hit(
                MouseLayer::Overlay,
                Rect::new(inner.x, inner.y + (row - first) as u16, inner.width, 1),
                MouseHitTarget::OverlayRow(row),
            );
        }
    }
}

/// A small confirmation popup with 2+ choices, laid out in a row and
/// selected with Left/Right/Up/Down/Enter. `sel` is the highlighted index.
/// `question` may contain embedded `\n`s for explicit line breaks (e.g. to
/// put a long path on its own line) — each is wrapped independently.
pub(crate) fn draw_confirm_popup(
    f: &mut Frame,
    question: &str,
    choices: &[&str],
    sel: usize,
    th: &Theme,
    app: Option<&TuiApp>,
) {
    if let Some(app) = app {
        app.set_mouse_layer(MouseLayer::Overlay);
    }
    let choices_len: usize = choices.iter().map(|c| c.len() + 3).sum();
    let q_lines: Vec<&str> = question.split('\n').collect();
    let max_line_len = q_lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let width = max_line_len.max(choices_len + 4).clamp(24, 76) as u16 + 4;
    let width = width.min(f.area().width.max(1));
    // Grow the popup vertically so the whole (possibly long) question fits: the
    // Save confirmation is much longer than the Exit/Clear ones. Estimate the
    // wrapped line count for the inner text width (matches `Wrap`'s word
    // breaks), for each explicit line of `question` in turn.
    let text_w = width.saturating_sub(2).max(1) as usize;
    let mut lines = 0usize;
    for q_line in &q_lines {
        let mut line_wraps = 1usize;
        let mut col = 0usize;
        for word in q_line.split_whitespace() {
            let wlen = word.chars().count();
            if col == 0 {
                col = wlen;
            } else if col + 1 + wlen <= text_w {
                col += 1 + wlen;
            } else {
                line_wraps += 1;
                col = wlen;
            }
        }
        lines += line_wraps;
    }
    // question lines + a blank spacer + the choices row + the two borders.
    let height = (lines as u16).saturating_add(4);
    let area = centered_rect(width, height, f.area());
    f.render_widget(Clear, area);
    let block = panel("".to_string(), true, th);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let rows = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).split(inner);
    f.render_widget(
        Paragraph::new(question)
            .style(Style::default().fg(th.text))
            .wrap(Wrap { trim: true }),
        rows[0],
    );
    let hl = Style::default()
        .bg(th.accent)
        .fg(th.bg)
        .add_modifier(Modifier::BOLD);
    let normal = Style::default().fg(th.text);
    let mut spans = Vec::with_capacity(choices.len() * 2);
    for (i, choice) in choices.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("   "));
        }
        spans.push(Span::styled(
            format!(" {choice} "),
            if sel == i { hl } else { normal },
        ));
    }
    f.render_widget(
        Paragraph::new(Line::from(spans)).alignment(ratatui::layout::Alignment::Center),
        rows[1],
    );
    if let Some(app) = app {
        let line_w = choices.iter().map(|c| c.chars().count() + 2).sum::<usize>()
            + 3 * choices.len().saturating_sub(1);
        let mut x = rows[1]
            .x
            .saturating_add(rows[1].width.saturating_sub(line_w as u16) / 2);
        for (i, choice) in choices.iter().enumerate() {
            if i > 0 {
                x = x.saturating_add(3);
            }
            let w = choice.chars().count() as u16 + 2;
            app.push_mouse_hit(
                MouseLayer::Overlay,
                Rect::new(x, rows[1].y, w, 1),
                MouseHitTarget::ConfirmChoice(i),
            );
            x = x.saturating_add(w);
        }
    }
}
