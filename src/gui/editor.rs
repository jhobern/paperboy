//! Centre-top panel: the request editor. A Postman-style method/URL bar plus
//! section tabs (Params, Headers, Body, Auth, Cookies, Options, Asserts,
//! Captures, Code) editing the selected [`HurlEntry`] in place.

use std::collections::{HashMap, HashSet};

use eframe::egui::text::LayoutJob;
use eframe::egui::{self, Color32, FontId, RichText, TextFormat};

use crate::hurl::json_format::Prettified;
use crate::hurl::{FormField, FormFieldKind, HurlEntry, KvRow};
use crate::i18n::{Status, Strings};
use crate::request::{SubstInfo, SubstKind, apply_request_json, build_request_json};

use super::app::{EditorSection, GuiApp};
use super::theme::GuiTheme;
use super::widgets;

/// Which substitution [`SubstKind`]s were actually rendered in the Code
/// preview, so the legend shows only the relevant dots.
#[derive(Default)]
struct SubstSeen {
    loaded: bool,
    literal: bool,
    pending: bool,
    failed: bool,
    undefined: bool,
    /// At least one `{{ VAR }}` is computed by the request's `# [Gen]` block.
    computed: bool,
}

impl SubstSeen {
    fn mark(&mut self, kind: SubstKind) {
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

/// The colour a substitution is drawn in, by resolution status — mirrors the
/// terminal UI's `subst_color` so both front-ends agree.
fn subst_color(kind: SubstKind, th: &GuiTheme) -> Color32 {
    match kind {
        SubstKind::Literal => th.subst,
        SubstKind::Loaded => th.ok,
        SubstKind::Computed => th.computed,
        SubstKind::Pending => th.pending,
        SubstKind::Failed => th.err,
        SubstKind::Undefined => th.err,
    }
}

/// Render the substitution legend (a coloured dot for each status present)
/// beneath the Code preview, matching the terminal UI.
fn subst_legend(ui: &mut egui::Ui, seen: &SubstSeen, th: &GuiTheme, s: &Strings) {
    if !seen.any() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (present, word, color) in [
            (seen.loaded, s.subst_hint_loaded, th.ok),
            (seen.literal, s.subst_hint_literal, th.subst),
            (seen.pending, s.subst_hint_loading, th.pending),
            (seen.failed, s.subst_hint_missing, th.err),
            (seen.undefined, s.subst_hint_undefined, th.err),
            (seen.computed, s.subst_hint_generated, th.computed),
        ] {
            if present {
                // Dot and word are one item, so a wrap can't strand a bare
                // dot at the end of a line.
                ui.horizontal(|ui| {
                    super::widgets::status_dot(ui, color);
                    ui.colored_label(color, word);
                });
            }
        }
    });
}

/// Colour-code every `{{ VAR }}` token *in place* — i.e. without substituting
/// its value or inserting any marker — so the produced [`LayoutJob`] lays out
/// exactly the characters it was given. This is what an editable Code buffer
/// needs: egui's `TextEdit` layouter must return a galley for the buffer's own
/// text (a length change would corrupt the cursor). Known placeholders are
/// tinted by resolution status; unknown ones keep the default colour. `seen`
/// records which statuses appeared, for the legend.
fn highlight_code_editable(
    text: &str,
    vars: &HashMap<String, SubstInfo>,
    th: &GuiTheme,
    font: FontId,
    seen: &mut SubstSeen,
) -> LayoutJob {
    let fmt = |color: Color32| TextFormat::simple(font.clone(), color);
    let mut job = LayoutJob::default();
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        let Some(close_rel) = rest[open + 2..].find("}}") else {
            break;
        };
        let close = open + 2 + close_rel;
        let end = close + 2;
        let inner = rest[open + 2..close].trim();
        if open > 0 {
            job.append(&rest[..open], 0.0, fmt(th.text));
        }
        let token = &rest[open..end];
        match vars.get(inner) {
            Some(info) => {
                seen.mark(info.kind);
                job.append(token, 0.0, fmt(subst_color(info.kind, th)));
            }
            // Nothing defines this one. It used to fall through as ordinary
            // body text, which made the only variable the user *can't* fix by
            // waiting the only one that looked perfectly fine.
            None => {
                seen.mark(SubstKind::Undefined);
                job.append(token, 0.0, fmt(subst_color(SubstKind::Undefined, th)));
            }
        }
        rest = &rest[end..];
    }
    if !rest.is_empty() {
        job.append(rest, 0.0, fmt(th.text));
    }
    job
}

/// Which substitution statuses appear in `text` — the legend's whole input.
///
/// The legend used to be collected by running the *highlighter* over the buffer
/// and throwing the resulting [`LayoutJob`] away, so every frame paid for a
/// second full colouring pass to learn four booleans. This walks the same
/// placeholders without building anything, and stops as soon as it has seen
/// everything there is to see.
fn substitution_statuses(text: &str, vars: &HashMap<String, SubstInfo>) -> SubstSeen {
    let mut seen = SubstSeen::default();
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        let Some(close_rel) = rest[open + 2..].find("}}") else {
            break;
        };
        let close = open + 2 + close_rel;
        let inner = rest[open + 2..close].trim();
        match vars.get(inner) {
            Some(info) => seen.mark(info.kind),
            None => seen.mark(SubstKind::Undefined),
        }
        rest = &rest[close + 2..];
    }
    seen
}

/// [`highlight_code_editable`], reused between frames while nothing it depends
/// on has changed. See the report source editor's equivalent for why: the
/// layouter is asked for a job on every frame, and rebuilding it re-scans the
/// whole buffer.
fn cached_code_job(
    ui: &egui::Ui,
    text: &str,
    vars: &HashMap<String, SubstInfo>,
    th: &GuiTheme,
    font: FontId,
) -> LayoutJob {
    use std::hash::{Hash, Hasher};
    let id = egui::Id::new("code_edit_highlight");
    let mut h = std::collections::hash_map::DefaultHasher::new();
    crate::gui::report_editor::fnv1a(text.as_bytes(), crate::gui::report_editor::FNV_OFFSET)
        .hash(&mut h);
    font.size.to_bits().hash(&mut h);
    // A hash map, so combine each entry order-independently.
    let mut refs = 0u64;
    for (k, info) in vars {
        // Only the name and the kind, deliberately: the *editable* highlighter
        // leaves `{{ VAR }}` in place and merely colours it, so the resolved
        // value never reaches the buffer and hashing it would be dead cost.
        // (`highlight_code`, which does substitute, is not cached through here.)
        refs ^= crate::gui::report_editor::fnv1a(
            k.as_bytes(),
            crate::gui::report_editor::FNV_OFFSET ^ info.kind as u64,
        );
    }
    refs.hash(&mut h);
    // The colours themselves come from the theme.
    format!("{:?}", (th.text, th.subst, th.pending, th.err, th.ok)).hash(&mut h);
    let key = h.finish();

    if let Some((cached_key, job)) = ui.data(|d| d.get_temp::<(u64, LayoutJob)>(id))
        && cached_key == key
    {
        return job;
    }
    let mut ignored = SubstSeen::default();
    let job = highlight_code_editable(text, vars, th, font, &mut ignored);
    ui.data_mut(|d| d.insert_temp(id, (key, job.clone())));
    job
}

/// Re-parse edited Code-view `text` back into the selected entry. On success it
/// applies the result (preserving the UI-only `user_added` flag for Hurl; the
/// JSON view carries over the fields it doesn't expose from the current entry)
/// and clears the error; on failure it keeps the buffer untouched and records
/// the parse error. Returns whether the entry actually changed.
fn apply_code_edit(
    session: &mut crate::session::Session,
    code_edit: &mut super::app::CodeEdit,
    strings: &Strings,
    ci: usize,
    sel: usize,
    show_hurl: bool,
    text: &str,
) -> bool {
    if show_hurl {
        if let Some(error) = crate::hurl::parse_hurl_error(text) {
            // The recovery parser preserves malformed text as an unreadable
            // entry. That is useful on load, but applying it mid-keystroke
            // would replace this editor with the unreadable-request view.
            code_edit.error = Some(error);
            return false;
        }
        let entries = crate::hurl::parse_hurl(text);
        if entries.len() == 1 {
            let mut parsed = entries.into_iter().next().unwrap();
            let entry = &mut session.collections[ci].entries[sel];
            // None of these are written to Hurl text, so a reparse always
            // drops them; carry them over from the live entry. `baseline` and
            // `uid` matter beyond the marker: without the baseline the entry
            // has nothing to compare against and the pencil latches on for
            // good (even after typing the text back), and a `uid` of zero
            // reads as "this request was not in the list that was saved", so
            // the collection claims its *structure* changed too.
            parsed.user_added = entry.user_added;
            parsed.baseline = entry.baseline.take();
            parsed.uid = entry.uid;
            parsed.last_run = std::mem::take(&mut entry.last_run);
            parsed.last_response = entry.last_response.take();
            *entry = parsed;
            code_edit.error = None;
            true
        } else {
            code_edit.error = Some(
                crate::hurl::parse_hurl_error(text)
                    .unwrap_or_else(|| strings.gui_code_parse_error.to_string()),
            );
            false
        }
    } else {
        let base = session.collections[ci].entries[sel].clone();
        match apply_request_json(&base, text) {
            Ok(parsed) => {
                session.collections[ci].entries[sel] = parsed;
                code_edit.error = None;
                true
            }
            Err(e) => {
                code_edit.error = Some(e);
                false
            }
        }
    }
}

/// The editable Code section: a full-height `TextEdit` holding either the Hurl
/// source or the resolved-JSON preview of the selected request, re-parsed on
/// every edit back into the entry. The buffer is the source of truth while you
/// type (never clobbered mid-edit); it re-syncs from the entry when you switch
/// request/representation or return to the tab. A parse failure keeps your text
/// and shows the error instead of discarding it. Returns whether the entry
/// changed.
#[allow(clippy::too_many_arguments)]
fn draw_code_section(
    app: &mut GuiApp,
    ui: &mut egui::Ui,
    theme: &GuiTheme,
    ci: usize,
    sel: usize,
    code_show_hurl: &mut bool,
    subst_vars: &HashMap<String, SubstInfo>,
) -> bool {
    let mut changed = false;

    // Representation toggle (Hurl source vs. resolved JSON), mirroring the TUI.
    let (lbl_json, lbl_hurl) = (
        app.strings.gui_code_repr_json,
        app.strings.gui_code_repr_hurl,
    );
    ui.horizontal(|ui| {
        if widgets::selectable(ui, !*code_show_hurl, lbl_json).clicked() {
            *code_show_hurl = false;
            app.code_edit.key = None;
        }
        if widgets::selectable(ui, *code_show_hurl, lbl_hurl).clicked() {
            *code_show_hurl = true;
            app.code_edit.key = None;
        }
    });
    ui.add_space(4.0);

    // Re-sync the buffer from the entry when it reflects a different
    // request/representation than we're now showing; otherwise leave the user's
    // in-progress edits untouched.
    let key = (ci, sel, *code_show_hurl);
    if app.code_edit.key != Some(key) {
        let entry = &app.session.collections[ci].entries[sel];
        app.code_edit.buf = if *code_show_hurl {
            entry.to_hurl()
        } else {
            build_request_json(entry)
        };
        app.code_edit.key = Some(key);
        app.code_edit.error = None;
    }

    // Legend: which substitution statuses appear in the current buffer.
    let seen = substitution_statuses(&app.code_edit.buf, subst_vars);

    // A fixed-height editor that fills the panel (not shrink-wrapped to its
    // text), leaving room below for the legend and any parse error.
    let row_h = ui.text_style_height(&egui::TextStyle::Monospace);
    // Keep room for an error even while valid, so incomplete syntax doesn't
    // resize the editor as the user types.
    let reserved = 68.0;
    let editor_h = (ui.available_height() - reserved).max(row_h * 6.0);
    let rows = (editor_h / row_h).floor().max(6.0) as usize;

    let subst_vars_l = subst_vars;
    let theme_l = theme;
    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let mut job = cached_code_job(ui, buf.as_str(), subst_vars_l, theme_l, font);
        job.wrap.max_width = wrap;
        ui.fonts_mut(|f| f.layout_job(job))
    };

    let resp = egui::ScrollArea::vertical()
        .max_height(editor_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut app.code_edit.buf)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(rows)
                    .layouter(&mut layouter),
            )
        });

    if resp.inner.changed() {
        let text = app.code_edit.buf.clone();
        if apply_code_edit(
            &mut app.session,
            &mut app.code_edit,
            &app.strings,
            ci,
            sel,
            *code_show_hurl,
            &text,
        ) {
            changed = true;
        }
    }

    ui.add_space(4.0);
    if let Some(err) = &app.code_edit.error {
        ui.colored_label(theme.err, format!("\u{26a0} {err}"));
    }
    subst_legend(ui, &seen, theme, &app.strings);
    changed
}

pub fn ui(app: &mut GuiApp, ui: &mut egui::Ui) {
    let ci = app.active_ci();
    let theme = app.theme;

    if app.session.collections[ci].entries.is_empty() {
        let no_requests = app.strings.gui_no_requests_editor;
        let new_request_btn = format!("{} {}", super::icons::PLUS, app.strings.gui_new_request_btn);
        let new_request_title = app.strings.gui_new_request;
        ui.vertical_centered(|ui| {
            ui.add_space(30.0);
            ui.colored_label(theme.dim, no_requests);
            if ui.button(new_request_btn).clicked() {
                let mut e = HurlEntry::default();
                e.method = "GET".into();
                e.url = app.session.vars.base_url.clone();
                e.title = new_request_title.into();
                e.user_added = true;
                let col = &mut app.session.collections[ci];
                col.entries.push(e);
                col.selected_entry = 0;
                col.invalidate_request_json();
            }
        });
        return;
    }

    let sel = app.session.collections[ci]
        .selected_entry
        .min(app.session.collections[ci].entries.len() - 1);

    // Text the file could not be read at has no fields to edit. Showing the
    // usual form would invite the user to fill in a method and a URL that
    // would then be written over text they have not seen — so the text itself
    // is shown, exactly as it was read, and editing it repairs the request.
    if app.session.collections[ci].entries[sel].is_unreadable() {
        let msg = app.strings.cannot_edit_unreadable;
        ui.add_space(6.0);
        ui.colored_label(theme.err, msg);
        ui.add_space(6.0);
        let mut raw = app.session.collections[ci].entries[sel]
            .unparsed
            .clone()
            .unwrap_or_default();
        let resp = ui.add(
            egui::TextEdit::multiline(&mut raw)
                .code_editor()
                .desired_width(f32::INFINITY),
        );
        if resp.changed() {
            // Reparsing on every keystroke is what lets a request heal the
            // moment its text becomes valid, rather than needing a separate
            // "try again" the user has to know to press.
            let entries = crate::hurl::parse_hurl(&raw);
            let col = &mut app.session.collections[ci];
            match &entries[..] {
                [only] if !only.is_unreadable() => {
                    let mut healed = only.clone();
                    // Reparsed text is a fresh struct with no baseline of its
                    // own; the one that matters belongs to the request it is
                    // replacing.
                    healed.baseline = col.entries[sel].baseline.clone();
                    healed.mark_edited();
                    col.entries[sel] = healed;
                }
                _ => col.entries[sel].unparsed = Some(raw),
            }
            col.invalidate_request_json();
        }
        return;
    }

    let mut changed = false;
    let mut send = false;
    let mut copy_curl = false;
    // A right-click "Extract to parameter…" anywhere in the editor lands here
    // and is turned into a dialog below, once the borrow of the entry the menu
    // was drawn over has ended.
    let mut extract: Option<PendingExtract> = None;
    let ex_label = app.strings.gui_extract_parameter;
    let section = app.editor_section;
    // Local copy of the Code-view toggle; written back after the borrow of the
    // selected entry ends (egui closures can't borrow `app` again mid-frame).
    let mut code_show_hurl = app.show_hurl;

    // ── Name / Method / URL / Send bar ────────────────────────────────────
    // Mirrors the TUI edit-request wizard, which shows the request Name above
    // the Method/URL row. The Name is the display title in the request tree.
    let send_label = format!("{} {}", app.strings.gui_send, super::icons::PLAY);
    // The keyboard shortcuts have nowhere else to announce themselves.
    let app_strings_send_tooltip = app.strings.gui_send_tooltip;
    {
        let entry = &mut app.session.collections[ci].entries[sel];
        let name_label = app.strings.gui_name;
        let url_hint = app.strings.gui_hint_url;
        ui.horizontal(|ui| {
            ui.label(RichText::new(name_label).color(theme.dim));
            let copy_w = widgets::button_width(ui, app.strings.gui_copy_as_curl);
            let name_w = (ui.available_width() - copy_w - ui.spacing().item_spacing.x).max(60.0);
            let name = widgets::flat_fields(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut entry.title)
                        .desired_width(name_w)
                        .hint_text(name_label),
                )
            });
            if name.changed() {
                changed = true;
            }
            copy_curl = ui
                .button(app.strings.gui_copy_as_curl)
                .on_hover_text(app.strings.gui_copy_as_curl_hint)
                .clicked();
        });
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if widgets::method_combo(ui, &theme, "method", &mut entry.method) {
                changed = true;
            }
            let send_w = 92.0;
            // Wrapped, not scrolled: a URL with a path, a query string and a
            // couple of `{{ variables }}` in it is the single longest thing on
            // this screen, and reading it a dozen characters at a time through
            // a one-line viewport was the worst case of the problem.
            let url = widgets::wrapping_field_font(
                ui,
                (ui.available_width() - send_w).max(80.0),
                &mut entry.url,
                url_hint,
                theme.text,
                egui::TextStyle::Monospace,
            );
            if url.changed() {
                changed = true;
            }
            // Usually only a segment of a URL varies, so a selection narrows
            // the extraction the same way it does in the body.
            extract_menu(
                &url,
                ex_label,
                ExtractTarget::Url,
                &entry.url,
                true,
                &mut extract,
            );
            let btn = ui
                .add_sized(
                    [80.0, 24.0],
                    egui::Button::new(RichText::new(send_label).strong().color(theme.select_fg))
                        .fill(theme.accent),
                )
                .on_hover_text(app_strings_send_tooltip);
            if btn.clicked() {
                send = true;
            }
        });
    }

    ui.add_space(4.0);

    // ── Section tabs ──────────────────────────────────────────────────────
    {
        let entry = &app.session.collections[ci].entries[sel];
        let params_n = entry.queries.len();
        let headers_n = entry.headers.len();
        let cookies_n = entry.cookies.len();
        let options_n = entry.options.len();
        let asserts_n = entry.asserts.len();
        let captures_n = entry.captures.len();
        let computed_n = entry.generators.len();
        let has_body = entry
            .body_src
            .as_ref()
            .map(|b| !b.is_empty())
            .unwrap_or(false)
            || !entry.form_fields.is_empty();
        let has_auth = entry.basic_auth.is_some();
        let mut cur = app.editor_section;
        let st = &app.strings;
        let tabs = [
            (EditorSection::All, st.tab_all.to_string()),
            (
                EditorSection::Params,
                format!("{}{}", st.gui_sec_params, widgets::count_suffix(params_n)),
            ),
            (
                EditorSection::Headers,
                format!("{}{}", st.gui_sec_headers, widgets::count_suffix(headers_n)),
            ),
            (
                EditorSection::Body,
                format!("{}{}", st.gui_sec_body, if has_body { " •" } else { "" }),
            ),
            (
                EditorSection::Auth,
                format!("{}{}", st.gui_sec_auth, if has_auth { " •" } else { "" }),
            ),
            (
                EditorSection::Cookies,
                format!("{}{}", st.gui_sec_cookies, widgets::count_suffix(cookies_n)),
            ),
            (
                EditorSection::Options,
                format!("{}{}", st.gui_sec_options, widgets::count_suffix(options_n)),
            ),
            (
                EditorSection::Asserts,
                format!("{}{}", st.gui_sec_asserts, widgets::count_suffix(asserts_n)),
            ),
            (
                EditorSection::Captures,
                format!(
                    "{}{}",
                    st.gui_sec_captures,
                    widgets::count_suffix(captures_n)
                ),
            ),
            (
                EditorSection::Computed,
                format!(
                    "{}{}",
                    st.gui_sec_generated,
                    widgets::count_suffix(computed_n)
                ),
            ),
            (EditorSection::Code, st.gui_sec_code.to_string()),
        ];
        ui.horizontal_wrapped(|ui| {
            for (value, label) in &tabs {
                let selected = cur == *value;
                let mut text = RichText::new(label);
                text = if selected {
                    text.strong().color(theme.text)
                } else {
                    text.color(theme.dim)
                };
                if super::widgets::selectable(ui, selected, text).clicked() {
                    cur = *value;
                }
            }
        });
        app.editor_section = cur;
    }
    ui.separator();

    // Substitution preview data for the Code view: how each `{{ VAR }}` should
    // be shown/coloured. Computed here
    // (before the entry is mutably borrowed by the section closure) and only
    // when the Code tab is active, since it borrows the whole collection.
    //
    // Deliberately rebuilt each frame rather than cached: measured at 39us for
    // a 60-request collection against a 40-variable environment, and a cache
    // key would have to walk the same entries and variables to notice a change,
    // so it would cost about what it saved. The highlighter downstream *is*
    // cached, which is where the frame time actually went.
    // The names a `[Gen]` expression may read: everything substitution knows
    // about, which is the environment's variables and the collection's
    // captures. Worked out here, before the entry is borrowed mutably, for the
    // same reason `subst_vars` is -- and only for the sections that show a
    // block, since it walks every entry and every variable.
    let gen_vars: Vec<String> = if matches!(section, EditorSection::Computed | EditorSection::All) {
        let env = app.session.effective_env(ci);
        let mut names: Vec<String> =
            crate::request::subst_map(&app.session.collections[ci], env.as_ref())
                .into_keys()
                .collect();
        // Substitution knows about this request's own `[Gen]` names too, but a
        // row may only read the rows *above* it, and the table adds those as it
        // is drawn. Leaving them in here would offer a row itself, and offer
        // rows below it -- both of which `generators::check` calls an error.
        let own: HashSet<String> = app.session.collections[ci].entries[sel]
            .generators
            .iter()
            .map(|(n, _)| n.trim().to_string())
            .collect();
        names.retain(|n| !own.contains(n));
        names.sort();
        names
    } else {
        Vec::new()
    };
    let subst_vars = if section == EditorSection::Code {
        let env = app.session.effective_env(ci);
        crate::request::subst_map(&app.session.collections[ci], env.as_ref())
    } else {
        HashMap::new()
    };

    // ── Section body ──────────────────────────────────────────────────────
    // The editable Code buffer only mirrors the Code tab; drop its identity
    // whenever we leave so returning to Code re-syncs from the entry (which may
    // have been edited from another section in the meantime).
    if section != EditorSection::Code {
        app.code_edit.key = None;
    }
    if section == EditorSection::Code {
        // The Code editor needs mutable access to both `app.code_edit` and the
        // collection (to apply reparsed text), so it can't run inside the
        // closure below that borrows the selected entry.
        if draw_code_section(app, ui, &theme, ci, sel, &mut code_show_hurl, &subst_vars) {
            changed = true;
        }
    } else {
        // Resolved up front: the section body borrows the collection mutably,
        // so the session can't be consulted from inside it.
        // Which Form/Multipart file value asked for a picker this frame, if
        // any. Collected below, once the body has released the collection.
        let mut browse: Option<usize> = None;
        // What a Format click came to, reported below for the same reason.
        let mut prettify: Option<Status> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let entry = &mut app.session.collections[ci].entries[sel];
                let st = &app.strings;
                match section {
                    EditorSection::All => {
                        // The combined view stacks every section, mirroring the
                        // TUI wizard's default "All" tab so the whole request is
                        // visible and editable without switching tabs.
                        const STACK: [EditorSection; 9] = [
                            EditorSection::Params,
                            EditorSection::Headers,
                            EditorSection::Body,
                            EditorSection::Auth,
                            EditorSection::Cookies,
                            EditorSection::Options,
                            EditorSection::Asserts,
                            EditorSection::Captures,
                            EditorSection::Computed,
                        ];
                        for (i, sec) in STACK.iter().enumerate() {
                            if i > 0 {
                                ui.add_space(8.0);
                                ui.separator();
                            }
                            ui.label(
                                RichText::new(section_title(*sec, st))
                                    .strong()
                                    .color(theme.text),
                            );
                            if draw_section(
                                *sec,
                                ui,
                                &theme,
                                st,
                                entry,
                                &gen_vars,
                                &mut browse,
                                &mut extract,
                                &mut prettify,
                            ) {
                                changed = true;
                            }
                        }
                    }
                    other => {
                        if draw_section(
                            other,
                            ui,
                            &theme,
                            st,
                            entry,
                            &gen_vars,
                            &mut browse,
                            &mut extract,
                            &mut prettify,
                        ) {
                            changed = true;
                        }
                    }
                }
            });
        if let Some(outcome) = prettify {
            app.session.status = Some(outcome);
        }
        if let Some(field) = browse {
            let seed = app.session.collections[ci].entries[sel]
                .form_fields
                .get(field)
                .and_then(|f| super::filepick::seed_dir(&f.value))
                .or_else(|| {
                    app.session
                        .picker_dir(crate::session::PickerKind::Other)
                        .map(|p| p.to_path_buf())
                });
            app.request_pick(
                super::filepick::PickKind::File {
                    filters: Vec::new(),
                },
                app.strings.gui_browse,
                seed.as_deref(),
                super::menu::PickAction::FormFieldFile {
                    ci,
                    entry: sel,
                    field,
                },
            );
        }
    }

    if let Some(p) = extract {
        // The name is only ever a suggestion, so it is offered in a dialog
        // rather than applied: extracting is two edits that have to agree, and
        // the one thing the user cares about is what the parameter is called.
        let declared = app.session.collections[ci].entries[sel].variable_defaults();
        let name = crate::hurl::suggest_parameter_name(&p.value, &declared);
        app.dialog = Some(super::app::Dialog::ExtractParameter {
            ci,
            entry: sel,
            target: p.target,
            value: p.value,
            range: p.range,
            name,
        });
    }

    app.show_hurl = code_show_hurl;
    if changed {
        let col = &mut app.session.collections[ci];
        col.entries[sel].mark_edited();
        col.invalidate_request_json();
    }
    if copy_curl {
        super::curl::copy(app, ui.ctx(), ci, sel);
    }
    if send {
        app.session.collections[ci].selected_entry = sel;
        app.run_active();
    }
}

/// The in-editor error for a request that carries both a raw body and form
/// fields. Returns whether the user asked to drop the body.
///
/// Deliberately an error rather than the advisory note this used to be: the
/// request still *sends*, and sends wrongly, so a line of quiet text at the top
/// of a section it may not even be looking at is not enough. The action is here
/// because the usual cause is a body that is a single stray space — invisible,
/// and not something anyone would think to go and delete.
fn conflict_notice(ui: &mut egui::Ui, theme: &super::theme::GuiTheme, st: &Strings) -> bool {
    let mut clear = false;
    egui::Frame::new()
        .fill(theme.panel)
        .stroke(egui::Stroke::new(1.0, theme.err))
        .inner_margin(6.0)
        .corner_radius(4.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(st.gui_body_conflict_headline)
                    .color(theme.err)
                    .strong(),
            );
            ui.label(RichText::new(st.gui_body_conflict_detail).color(theme.text));
            if ui.button(st.gui_body_conflict_clear).clicked() {
                clear = true;
            }
        });
    clear
}

/// Notice for `# [Body]` notes that no longer describe the body they were
/// written for. Two ways out, because there are genuinely two right answers:
/// the body is the newer truth (delete the notes), or the notes are (take them
/// back). Nothing happens on its own — the notes are still here precisely
/// because they were not thrown away without asking.
fn stale_notes_notice(
    ui: &mut egui::Ui,
    theme: &super::theme::GuiTheme,
    st: &Strings,
    can_adopt: bool,
) -> Option<bool> {
    let mut choice = None;
    egui::Frame::new()
        .fill(theme.panel)
        // The "not settled yet" orange rather than the error red: the request
        // runs perfectly well, it is only the notes that have come loose.
        .stroke(egui::Stroke::new(1.0, theme.pending))
        .inner_margin(6.0)
        .corner_radius(4.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(st.gui_notes_stale_headline)
                    .color(theme.pending)
                    .strong(),
            );
            ui.label(RichText::new(st.gui_notes_stale_detail).color(theme.text));
            ui.horizontal(|ui| {
                // Adopting notes that no longer strip to JSON would write a
                // body with its comments still in it, so the button says why
                // it is off rather than failing after the click.
                let adopt = ui.add_enabled(
                    can_adopt,
                    egui::Button::new(if can_adopt {
                        st.notes_stale_adopt
                    } else {
                        st.notes_stale_adopt_blocked
                    }),
                );
                if adopt.clicked() {
                    choice = Some(true);
                }
                if ui.button(st.notes_stale_discard).clicked() {
                    choice = Some(false);
                }
            });
        });
    choice
}

/// Human-readable heading for a section, used above each block in the "All"
/// combined view. Reads the same i18n tab labels as the section tab bar.
fn section_title(section: EditorSection, s: &Strings) -> &'static str {
    match section {
        EditorSection::All => s.tab_all,
        EditorSection::Params => s.gui_sec_params,
        EditorSection::Headers => s.gui_sec_headers,
        EditorSection::Body => s.gui_sec_body,
        EditorSection::Auth => s.gui_sec_auth,
        EditorSection::Cookies => s.gui_sec_cookies,
        EditorSection::Options => s.gui_sec_options,
        EditorSection::Asserts => s.gui_sec_asserts,
        EditorSection::Captures => s.gui_sec_captures,
        EditorSection::Computed => s.gui_sec_generated,
        EditorSection::Code => s.gui_sec_code,
    }
}

/// Draw one editable request section into `ui`, returning whether the entry
/// changed. Shared by the single-section tabs and the combined "All" view.
/// `All` and `Code` are handled by the caller (they need extra state) and are
/// no-ops here.
/// Which of the request editor's text fields an in-flight "extract to
/// parameter" came from. Recorded rather than acted on immediately: the field
/// is being rendered inside a closure that already borrows the entry, and the
/// name still has to be confirmed in a dialog, so the write-back happens a
/// frame later through [`apply_extract_parameter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExtractTarget {
    Url,
    Body,
    FormField(usize),
    Kv(KvSectionKind, usize),
}

/// Which `[Options]`-style table a [`ExtractTarget::Kv`] row belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KvSectionKind {
    Query,
    Header,
    Cookie,
    Option,
}

/// A field the user asked to extract, before the name has been chosen.
pub(super) struct PendingExtract {
    pub target: ExtractTarget,
    /// The text that will be replaced by `{{NAME}}`.
    pub value: String,
    /// Byte range of `value` within the field, or `None` for the whole field.
    /// Only the free-text fields (URL, Body) can be partially extracted; a
    /// table cell holds one value, so there is nothing to narrow.
    pub range: Option<std::ops::Range<usize>>,
}

/// Attach the "Extract to parameter…" context menu to a just-drawn text field.
///
/// `selectable` fields report the user's selection so only the varying part of
/// a URL or body is pulled out; everything else extracts whole. The selection
/// is read from the `TextEdit`'s own state via the response's id, which is the
/// same id the widget stored it under — no explicit `.id()` needed, because we
/// only look *after* the field has been drawn.
fn extract_menu(
    resp: &egui::Response,
    label: &str,
    target: ExtractTarget,
    full: &str,
    selectable: bool,
    out: &mut Option<PendingExtract>,
) {
    resp.context_menu(|ui| {
        if ui.button(label).clicked() {
            let range = selectable
                .then(|| egui::TextEdit::load_state(ui.ctx(), resp.id))
                .flatten()
                .and_then(|st| st.cursor.char_range())
                .map(|r| r.as_sorted_char_range())
                .and_then(|r| char_range_to_bytes(full, r.start.0..r.end.0))
                .filter(|r| !full[r.clone()].trim().is_empty());
            let value = match &range {
                Some(r) => full[r.clone()].to_string(),
                None => full.to_string(),
            };
            if !value.trim().is_empty() {
                *out = Some(PendingExtract {
                    target,
                    value,
                    range,
                });
            }
            ui.close();
        }
    });
}

/// Translate a char range (what egui's cursor speaks) into the byte range the
/// same text is spliced by. An empty or out-of-range selection yields `None`,
/// which the caller reads as "extract the whole field".
/// Turn a `kv_editor`'s "the value on row *i* was right-clicked" into a
/// [`PendingExtract`] naming which of the request's tables that row is in.
fn kv_extract(
    kind: KvSectionKind,
    row: Option<usize>,
    rows: &[KvRow],
    out: &mut Option<PendingExtract>,
) {
    let Some(i) = row else { return };
    let Some(r) = rows.get(i) else { return };
    if r.value.trim().is_empty() {
        return;
    }
    *out = Some(PendingExtract {
        target: ExtractTarget::Kv(kind, i),
        value: r.value.clone(),
        range: None,
    });
}

fn char_range_to_bytes(
    text: &str,
    chars: std::ops::Range<usize>,
) -> Option<std::ops::Range<usize>> {
    if chars.start >= chars.end {
        return None;
    }
    let mut it = text
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(text.len()));
    let start = it.by_ref().nth(chars.start)?;
    let end = it.nth(chars.end - chars.start - 1)?;
    Some(start..end)
}

fn draw_section(
    section: EditorSection,
    ui: &mut egui::Ui,
    theme: &super::theme::GuiTheme,
    st: &Strings,
    entry: &mut HurlEntry,
    // The variable names a `[Gen]` expression may read, for its completion
    // list. Resolved by the caller because the section body holds the
    // collection mutably and so cannot ask the session anything.
    vars: &[String],
    // Where a `[Form]` file picker opens when the field is still blank.
    browse: &mut Option<usize>,
    // Where a right-click "Extract to parameter…" lands, to be confirmed in a
    // dialog once the borrow of `entry` has ended.
    extract: &mut Option<PendingExtract>,
    // What to say about a Format click, reported once the borrow of `entry`
    // has ended for the same reason.
    prettify: &mut Option<Status>,
) -> bool {
    let mut changed = false;
    let ex_label = st.gui_extract_parameter;
    // A stable identity for this request, mixed into every row table's ids so
    // a cell's caret and undo history (which egui keys by widget id) belong to
    // this request rather than to the table slot — otherwise switching to
    // another request in the list hands its first row the previous request's
    // undo stack. Named the way `body_mode` names a request.
    let req = egui::Id::new((
        "req",
        entry.uid,
        entry.title.as_str(),
        entry.method.as_str(),
        entry.url.as_str(),
    ));
    match section {
        EditorSection::All | EditorSection::Code => {}
        EditorSection::Params => {
            ui.label(RichText::new(st.gui_query_parameters).color(theme.dim));
            let mut hit = None;
            if widgets::kv_editor(
                ui,
                theme,
                st,
                ("params", req),
                &mut entry.queries,
                st.gui_hint_key,
                st.gui_hint_value,
                st.hdr_key,
                st.hdr_value,
                ex_label,
                &mut hit,
                &[],
            ) {
                changed = true;
            }
            kv_extract(KvSectionKind::Query, hit, &entry.queries, extract);
        }
        EditorSection::Headers => {
            let mut hit = None;
            if widgets::kv_editor(
                ui,
                theme,
                st,
                ("headers", req),
                &mut entry.headers,
                st.gui_hint_header,
                st.gui_hint_value,
                st.gui_hint_header,
                st.hdr_value,
                ex_label,
                &mut hit,
                crate::http::COMMON_HEADERS,
            ) {
                changed = true;
            }
            kv_extract(KvSectionKind::Header, hit, &entry.headers, extract);
        }
        EditorSection::Body => {
            // A raw body and form fields are mutually exclusive on the wire
            // (see `HurlEntry::body_form_conflict`), so the section shows one
            // or the other rather than stacking both: a request that posts a
            // form gets the whole panel for its fields instead of half of it,
            // and the choice being a control makes the exclusivity something
            // the user can see rather than something they read about.
            //
            // Which one is showing is remembered per request (keyed by what
            // names it) rather than being global, so switching between a JSON
            // request and a form one doesn't keep flipping the panel; the
            // default follows whatever the request already carries.
            let id = egui::Id::new((
                "body_mode",
                entry.title.as_str(),
                entry.method.as_str(),
                entry.url.as_str(),
            ));
            let default_form = !entry.form_fields.is_empty();
            let mut form_mode =
                ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || default_form));
            ui.horizontal(|ui| {
                if super::widgets::selectable(ui, !form_mode, st.gui_body_mode_raw).clicked() {
                    form_mode = false;
                }
                if super::widgets::selectable(ui, form_mode, st.gui_body_mode_form).clicked() {
                    form_mode = true;
                }
                // Raw mode only: a form has no text to lay out. Offered
                // whatever the body holds rather than appearing and
                // disappearing as it is typed — pressing it and being told
                // "only a JSON body can be formatted" teaches the rule, a
                // button that flickers teaches nothing.
                if !form_mode
                    && ui
                        .button(st.gui_prettify_body)
                        .on_hover_text(st.gui_prettify_body_tooltip)
                        .clicked()
                {
                    let src = entry.body_src.clone().unwrap_or_default();
                    *prettify = Some(match crate::hurl::json_format::prettify_json(&src) {
                        Prettified::Changed(text) => {
                            entry.body_src = Some(text);
                            changed = true;
                            Status::BodyPrettified
                        }
                        Prettified::Unchanged => Status::BodyAlreadyTidy,
                        Prettified::NotJson => Status::BodyNotJson,
                    });
                }
            });
            ui.data_mut(|d| d.insert_temp(id, form_mode));
            // Shown in both modes, and regardless of which one the offending
            // content is in: the whole point is that the half you can't see is
            // the half that breaks the request.
            if entry.body_form_conflict() {
                let cleared = conflict_notice(ui, theme, st);
                if cleared {
                    entry.body_src = None;
                    changed = true;
                }
                ui.add_space(4.0);
            }
            // Shown next to the body rather than in the comments, because the
            // body is what the notes disagree with and what the user has to
            // look at to decide which of the two is right.
            if entry.stale_body_notes().is_some() {
                match stale_notes_notice(ui, theme, st, entry.can_adopt_body_notes()) {
                    Some(true) => changed |= entry.adopt_body_notes(),
                    Some(false) => changed |= entry.discard_body_notes(),
                    None => {}
                }
                ui.add_space(4.0);
            }
            if form_mode {
                if ui
                    .push_id(("form", req), |ui| {
                        form_editor(
                            ui,
                            theme,
                            st,
                            &mut entry.form_fields,
                            browse,
                            ex_label,
                            extract,
                        )
                    })
                    .inner
                {
                    changed = true;
                }
            } else {
                let mut body = entry.body_src.take().unwrap_or_default();
                let resp = ui.add(
                    egui::TextEdit::multiline(&mut body)
                        .code_editor()
                        .desired_rows(10)
                        .desired_width(f32::INFINITY)
                        .hint_text(st.gui_raw_body_hint),
                );
                if resp.changed() {
                    changed = true;
                }
                // The body is the one place a *part* of the field is usually
                // what varies, so a selection narrows the extraction.
                extract_menu(&resp, ex_label, ExtractTarget::Body, &body, true, extract);
                entry.body_src = if body.is_empty() { None } else { Some(body) };
            }
        }
        EditorSection::Auth => {
            let mut enabled = entry.basic_auth.is_some();
            if ui.checkbox(&mut enabled, st.gui_basic_auth).changed() {
                entry.basic_auth = if enabled {
                    Some((String::new(), String::new()))
                } else {
                    None
                };
                changed = true;
            }
            if let Some((user, pass)) = entry.basic_auth.as_mut() {
                egui::Grid::new("auth").num_columns(2).show(ui, |ui| {
                    ui.label(st.gui_username);
                    if ui.text_edit_singleline(user).changed() {
                        changed = true;
                    }
                    ui.end_row();
                    ui.label(st.gui_password);
                    if ui
                        .add(egui::TextEdit::singleline(pass).password(true))
                        .changed()
                    {
                        changed = true;
                    }
                    ui.end_row();
                });
            }
        }
        EditorSection::Cookies => {
            let mut hit = None;
            if widgets::kv_editor(
                ui,
                theme,
                st,
                ("cookies", req),
                &mut entry.cookies,
                st.gui_hint_name,
                st.gui_hint_value,
                st.hdr_name,
                st.hdr_value,
                ex_label,
                &mut hit,
                &[],
            ) {
                changed = true;
            }
            kv_extract(KvSectionKind::Cookie, hit, &entry.cookies, extract);
        }
        EditorSection::Options => {
            ui.label(RichText::new(st.gui_per_request_options).color(theme.dim));
            // A `variable:` row is not an ordinary option: it declares a
            // parameter — a default this request uses on its own, and a name a
            // PaperTrail report can steer it by. That is invisible in a table of
            // key/value rows, so the section says which names it has declared
            // (or, when it has none, how to declare one).
            let params = entry.variable_defaults();
            let note = if params.is_empty() {
                st.gui_options_declare_parameter.to_string()
            } else {
                let names = params
                    .iter()
                    .map(|(n, _)| n.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                crate::i18n::fill(st.gui_options_parameters, &[&names])
            };
            ui.label(RichText::new(note).color(theme.dim));
            let mut hit = None;
            if widgets::kv_editor(
                ui,
                theme,
                st,
                ("options", req),
                &mut entry.options,
                st.gui_hint_option,
                st.gui_hint_value,
                st.hdr_option,
                st.hdr_value,
                ex_label,
                &mut hit,
                &[],
            ) {
                changed = true;
            }
            kv_extract(KvSectionKind::Option, hit, &entry.options, extract);
        }
        EditorSection::Asserts => {
            ui.label(RichText::new(st.gui_response_assertions).color(theme.dim));
            if ui
                .push_id(("asserts", req), |ui| {
                    assert_editor(ui, theme, st, &mut entry.asserts)
                })
                .inner
            {
                changed = true;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(st.gui_expected_status);
                let mut s = entry
                    .expected_status
                    .map(|v| v.to_string())
                    .unwrap_or_default();
                if ui
                    .add(egui::TextEdit::singleline(&mut s).desired_width(60.0))
                    .changed()
                {
                    entry.expected_status = s.trim().parse::<u16>().ok();
                    changed = true;
                }
            });
        }
        EditorSection::Captures => {
            ui.label(RichText::new(st.gui_captures_help).color(theme.dim));
            if widgets::pair_editor(
                ui,
                theme,
                st,
                ("captures", req),
                &mut entry.captures,
                st.gui_hint_name,
                st.gui_hint_query,
                st.hdr_name,
                st.hdr_query,
            ) {
                changed = true;
            }
        }
        EditorSection::Computed => {
            ui.label(RichText::new(st.gui_generated_help).color(theme.dim));
            if widgets::computed_editor(ui, theme, st, req, &mut entry.generators, vars) {
                changed = true;
            }
        }
    }
    changed
}

/// Editable list of `[Asserts]` expression strings.
fn assert_editor(
    ui: &mut egui::Ui,
    theme: &super::theme::GuiTheme,
    s: &Strings,
    asserts: &mut Vec<String>,
) -> bool {
    let mut changed = false;
    let mut remove = None;
    let mut reorder = widgets::ReorderRows::new(ui, "assert_rows", asserts);
    // Reserve the ✕'s width and give the field the rest, rather than laying the
    // row out right-to-left (see `pair_editor`). A right-to-left child region
    // takes the whole remaining height of the panel and centres its content in
    // it, which stranded a single assert in the middle of the tab and pushed
    // "+ Add assert" off the bottom; it also right-aligns the field, so the
    // margin `wrapping_field_font` doesn't use showed up as a left indent that
    // the neighbouring tables don't have.
    let x_w = widgets::remove_width(ui);
    let row_h = ui.spacing().interact_size.y;
    widgets::table_rows(ui, |ui| {
        for i in 0..asserts.len() {
            reorder.row(ui, theme, s, i, |ui| {
                let val_w = (ui.available_width() - x_w - 8.0).max(40.0);
                let r = widgets::wrapping_field_font(
                    ui,
                    val_w,
                    &mut asserts[i],
                    s.gui_hint_assert,
                    theme.text,
                    egui::TextStyle::Monospace,
                );
                if r.changed() {
                    changed = true;
                }
                let hit = widgets::flat_buttons(ui, |ui| {
                    ui.add_sized(
                        [x_w, row_h],
                        egui::Button::new(RichText::new(super::icons::CLOSE).color(theme.err)),
                    )
                });
                if hit.clicked() {
                    remove = Some(i);
                }
            });
        }
    });
    changed |= reorder.finish(ui, asserts, remove);
    if ui.button(s.gui_add_assert).clicked() {
        asserts.push(String::new());
        changed = true;
    }
    changed
}

/// Editable list of `[Form]`/`[Multipart]` fields.
fn form_editor(
    ui: &mut egui::Ui,
    theme: &super::theme::GuiTheme,
    s: &Strings,
    fields: &mut Vec<FormField>,
    browse: &mut Option<usize>,
    ex_label: &str,
    extract: &mut Option<PendingExtract>,
) -> bool {
    let mut changed = false;
    let mut remove = None;
    let mut reorder = widgets::ReorderRows::new(ui, "form_rows", fields);
    // Explicit column widths (not a `ui.horizontal` that lets each cell take
    // what it likes) keep every column aligned across rows: the kind ComboBox
    // is taller than the text cells, so laying each row out freely let the
    // dropdowns and values drift down the further right they sat. The key gets
    // ~40% of the free width — see `widgets::split_key_width`.
    let key_w = super::widgets::split_key_width(ui, 160.0 + widgets::ROW_DRAG_SPACE);
    let kind_w = 80.0;
    let check_w = ui.spacing().interact_size.y + 4.0;
    let x_w = super::widgets::remove_width(ui);
    let row_h = ui.spacing().interact_size.y;
    let browse_w = super::widgets::button_width(ui, s.gui_browse);
    super::widgets::table_rows(ui, |ui| {
        for i in 0..fields.len() {
            reorder.row(ui, theme, s, i, |ui| {
                ui.vertical(|ui| {
                    super::widgets::table_row(ui, |ui| {
                        if ui.checkbox(&mut fields[i].enabled, "").changed() {
                            changed = true;
                        }
                        // Grey a disabled form field's key/value so it reads as inactive
                        // (it isn't sent), matching the terminal UI.
                        let row_color = if fields[i].enabled {
                            theme.text
                        } else {
                            theme.dim
                        };
                        if super::widgets::sized_key(
                            ui,
                            key_w,
                            &mut fields[i].key,
                            s.gui_hint_field,
                            row_color,
                        )
                        .changed()
                        {
                            changed = true;
                        }
                        // Kind picker.
                        let mut kind = fields[i].kind;
                        egui::ComboBox::from_id_salt("formkind")
                            .selected_text(match kind {
                                FormFieldKind::Text => s.gui_kind_text,
                                FormFieldKind::File => s.gui_kind_file,
                                FormFieldKind::Base64File => s.gui_kind_base64,
                            })
                            .width(kind_w)
                            .show_ui(ui, |ui| {
                                for (k, label) in [
                                    (FormFieldKind::Text, s.gui_kind_text),
                                    (FormFieldKind::File, s.gui_kind_file),
                                    (FormFieldKind::Base64File, s.gui_kind_base64),
                                ] {
                                    if super::widgets::selectable(ui, kind == k, label).clicked() {
                                        kind = k;
                                        changed = true;
                                    }
                                }
                            });
                        fields[i].kind = kind;
                        let is_file =
                            matches!(kind, FormFieldKind::File | FormFieldKind::Base64File);
                        let hint = match kind {
                            FormFieldKind::Text => s.gui_hint_value,
                            _ => s.gui_hint_file_path,
                        };
                        // The value fills what the ✕ (and, for a path, Browse) leave.
                        let mut spare = ui.available_width() - x_w - 8.0;
                        if is_file {
                            spare -= browse_w + 8.0;
                        }
                        // A form value is often a path or a long token, so it
                        // wraps rather than hiding its tail.
                        let val = super::widgets::wrapping_field(
                            ui,
                            spare.max(40.0),
                            &mut fields[i].value,
                            hint,
                            row_color,
                        );
                        if val.changed() {
                            changed = true;
                        }
                        // A form row's value *is* the path — the kind and content-type
                        // live in their own columns — so there is nothing to select
                        // within it and the whole cell is what gets extracted.
                        extract_menu(
                            &val,
                            ex_label,
                            ExtractTarget::FormField(i),
                            &fields[i].value,
                            false,
                            extract,
                        );
                        super::widgets::flat_buttons(ui, |ui| {
                            // File/Base64 values are paths — offer a native file picker
                            // (the terminal UI has its in-app browser for the same).
                            if is_file
                                && ui
                                    .add_sized([browse_w, row_h], egui::Button::new(s.gui_browse))
                                    .clicked()
                            {
                                // Recorded rather than opened: the picker needs `app`,
                                // which the section body has already borrowed mutably.
                                // See `super::filepick`.
                                *browse = Some(i);
                            }
                            if ui
                                .add_sized(
                                    [x_w, row_h],
                                    egui::Button::new(
                                        RichText::new(super::icons::CLOSE).color(theme.err),
                                    ),
                                )
                                .clicked()
                            {
                                remove = Some(i);
                            }
                        });
                    });
                    if fields[i].kind == FormFieldKind::Base64File {
                        super::widgets::table_row(ui, |ui| {
                            ui.add_space(check_w);
                            ui.add_sized(
                                [key_w, row_h],
                                egui::Label::new(
                                    RichText::new(s.gui_base64_prefix).color(theme.dim).small(),
                                ),
                            );
                            ui.add_space(kind_w);
                            let mut prefix = fields[i].base64_prefix.clone().unwrap_or_default();
                            let w = (ui.available_width() - x_w - 8.0).max(40.0);
                            if super::widgets::wrapping_field(ui, w, &mut prefix, "", theme.text)
                                .changed()
                            {
                                fields[i].base64_prefix = if prefix.is_empty() {
                                    None
                                } else {
                                    Some(prefix)
                                };
                                changed = true;
                            }
                        });
                    }
                });
            });
        }
    });
    changed |= reorder.finish(ui, fields, remove);
    if ui.button(s.gui_add_field).clicked() {
        fields.push(FormField {
            enabled: true,
            ..Default::default()
        });
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;
    use crate::session::Session;
    use eframe::egui::FontId;

    fn session_with_entry() -> Session {
        let mut s = Session::default();
        let mut e = HurlEntry::default();
        e.method = "GET".into();
        e.url = "https://example.com/api".into();
        e.title = "Demo".into();
        s.collections[0].entries = vec![e];
        s.collections[0].selected_entry = 0;
        s
    }

    /// The in-place highlighter is used as a `TextEdit` layouter, so its galley
    /// must lay out *exactly* the buffer's characters — a length change would
    /// desync the cursor. This asserts the produced job text is identical to
    /// the input, `{{ VAR }}` tokens included (i.e. never substituted).
    /// Every string a frame painted, so a section can be checked for by what
    /// the user reads rather than by poking at internal state.
    fn painted(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        fn walk(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
            match shape {
                egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for c in shapes {
            walk(&c.shape, &mut out);
        }
        out
    }

    /// Draw the Body section for `entry` and report what it painted.
    /// A request carrying `# [Body]` notes that no longer describe its body:
    /// the block still parses, but what it strips down to is not what the file
    /// actually sends, so the parser leaves it as prose.
    fn entry_with_stale_notes() -> HurlEntry {
        let text = "POST http://h/a\n\
                    # [Body] 3\n\
                    # {\n\
                    #   \"a\": 1 // mine\n\
                    # }\n\
                    {\n  \"b\": 2\n}\n";
        crate::hurl::parse_hurl(text).remove(0)
    }

    /// The body section says the notes have come loose, rather than leaving
    /// the only clue to be comments that quietly stop following the body.
    #[test]
    fn the_body_section_says_when_notes_no_longer_match() {
        let st = Strings::for_language(&Language::English);
        let mut entry = entry_with_stale_notes();
        let out = draw_body_section(&mut entry);
        assert!(
            out.iter().any(|t| t.contains(st.gui_notes_stale_headline)),
            "expected the stale-notes notice, painted: {out:?}"
        );
        assert!(
            out.iter().any(|t| t.contains(st.notes_stale_adopt)),
            "expected the adopt button, painted: {out:?}"
        );

        // And nothing of the sort for a request whose body is its own.
        let mut plain = HurlEntry {
            body_src: Some("{\"a\": 1}".into()),
            ..Default::default()
        };
        let out = draw_body_section(&mut plain);
        assert!(!out.iter().any(|t| t.contains(st.gui_notes_stale_headline)));
    }

    /// Notes that would not survive being written back as a body offer only
    /// the discard route, and say why the other one is shut.
    #[test]
    fn notes_that_cannot_be_adopted_say_so_on_the_button() {
        let st = Strings::for_language(&Language::English);
        // Four claimed lines, so the closing brace falls outside the block and
        // what is left no longer reads as JSON.
        let text = "POST http://h/a\n\
                    # [Body] 4\n\
                    # {\n\
                    #   //extra\n\
                    #   \"a\": 1 // mine\n\
                    #\n\
                    # }\n\
                    {\n  \"b\": 2\n}\n";
        let mut entry = crate::hurl::parse_hurl(text).remove(0);
        assert!(!entry.can_adopt_body_notes());

        let out = draw_body_section(&mut entry);
        assert!(
            out.iter().any(|t| t.contains(st.notes_stale_adopt_blocked)),
            "the blocked reason should be on the button, painted: {out:?}"
        );
    }

    fn draw_body_section(entry: &mut HurlEntry) -> Vec<String> {
        let th = GuiTheme::from_spec(&crate::theme::default_preset());
        let st = Strings::for_language(&Language::English);
        let ctx = egui::Context::default();
        th.apply(&ctx);
        let mut browse = None;
        let mut out = Vec::new();
        // Twice: the first pass is what sizes the fields.
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            };
            let full = ctx.run_ui(input, |ui| {
                draw_section(
                    EditorSection::Body,
                    ui,
                    &th,
                    &st,
                    entry,
                    &[],
                    &mut browse,
                    &mut None,
                    &mut None,
                );
            });
            out = painted(&full.shapes);
        }
        out
    }

    /// The centre of the first painted text that matches `needle`, which is
    /// where a click on it has to land.
    fn text_center(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<egui::Pos2> {
        fn walk(s: &egui::epaint::Shape, needle: &str, out: &mut Option<egui::Pos2>) {
            match s {
                egui::epaint::Shape::Text(t) if out.is_none() => {
                    if t.galley.text() == needle {
                        *out = Some(t.visual_bounding_rect().center());
                    }
                }
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, needle, out)),
                _ => {}
            }
        }
        let mut out = None;
        for c in shapes {
            walk(&c.shape, needle, &mut out);
        }
        out
    }

    /// Drive the Body section and click the thing whose painted text is
    /// `needle`, returning what the click reported.
    fn click_in_body_section(entry: &mut HurlEntry, needle: &str) -> Option<Status> {
        let th = GuiTheme::from_spec(&crate::theme::default_preset());
        let st = Strings::for_language(&Language::English);
        let ctx = egui::Context::default();
        th.apply(&ctx);
        let mut browse = None;
        let mut outcome = None;
        let mut at: Option<egui::Pos2> = None;
        // Three passes: size the fields, find the button, then click it.
        for pass in 0..3 {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            };
            input.time = Some(pass as f64 * 0.05);
            if pass == 2 {
                let pos = at.expect("the button was painted");
                input.events = vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: Default::default(),
                    },
                ];
            }
            let full = ctx.run_ui(input, |ui| {
                draw_section(
                    EditorSection::Body,
                    ui,
                    &th,
                    &st,
                    entry,
                    &[],
                    &mut browse,
                    &mut None,
                    &mut outcome,
                );
            });
            if pass == 1 {
                at = text_center(&full.shapes, needle);
            }
        }
        outcome
    }

    /// The GUI's half of prettify. The button is the whole gesture there, so it
    /// has to be reachable by a real click, not merely wired up in principle.
    #[test]
    fn the_format_button_lays_the_body_out_and_says_so() {
        let st = Strings::for_language(&Language::English);
        let mut entry = HurlEntry {
            body_src: Some(r#"{"a":1,"b":[2]}"#.into()),
            ..Default::default()
        };
        let said = click_in_body_section(&mut entry, st.gui_prettify_body);
        assert!(matches!(said, Some(Status::BodyPrettified)), "{said:?}");
        assert_eq!(
            entry.body_src.as_deref(),
            Some("{\n  \"a\": 1,\n  \"b\": [\n    2\n  ]\n}")
        );

        // A second click changes nothing, and says so rather than going quiet.
        let said = click_in_body_section(&mut entry, st.gui_prettify_body);
        assert!(matches!(said, Some(Status::BodyAlreadyTidy)), "{said:?}");
    }

    /// A GraphQL body is the case that must not be touched: its `//` is data.
    #[test]
    fn the_format_button_refuses_a_body_that_is_not_json() {
        let st = Strings::for_language(&Language::English);
        let src = "query { user // not a comment\n}";
        let mut entry = HurlEntry {
            body_src: Some(src.into()),
            ..Default::default()
        };
        let said = click_in_body_section(&mut entry, st.gui_prettify_body);
        assert!(matches!(said, Some(Status::BodyNotJson)), "{said:?}");
        assert_eq!(
            entry.body_src.as_deref(),
            Some(src),
            "the body must come back untouched"
        );
    }

    /// The form editor has no text to lay out, so the button has no business
    /// being there — and a request that posts a form opens on that editor.
    #[test]
    fn the_format_button_is_absent_in_form_mode() {
        let st = Strings::for_language(&Language::English);
        let mut entry = HurlEntry {
            form_fields: vec![crate::hurl::FormField {
                key: "grant_type".into(),
                value: "client_credentials".into(),
                enabled: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let out = draw_body_section(&mut entry);
        assert!(
            !out.iter().any(|t| t == st.gui_prettify_body),
            "painted: {out:?}"
        );
    }

    /// A raw body and form fields are mutually exclusive on the wire, so the
    /// section shows one or the other — and opens on whichever the request
    /// already uses, rather than always giving half the panel to an empty body
    /// box.
    #[test]
    fn the_body_section_opens_on_the_form_when_the_request_posts_one() {
        let mut entry = HurlEntry {
            form_fields: vec![crate::hurl::FormField {
                key: "grant_type".into(),
                value: "client_credentials".into(),
                enabled: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let shown = draw_body_section(&mut entry);
        assert!(
            shown.iter().any(|t| t == "grant_type"),
            "the form field is shown: {shown:?}"
        );
        let st = Strings::for_language(&Language::English);
        assert!(
            !shown.iter().any(|t| t == st.gui_raw_body_hint),
            "the empty body box is not taking up the panel: {shown:?}"
        );
    }

    /// …and on the body when there are no fields, so a JSON request is not
    /// made to hunt for its own editor.
    #[test]
    fn the_body_section_opens_on_the_body_when_there_are_no_form_fields() {
        let mut entry = HurlEntry::default();
        let shown = draw_body_section(&mut entry);
        let st = Strings::for_language(&Language::English);
        assert!(
            shown.iter().any(|t| t == st.gui_raw_body_hint),
            "the raw body editor is shown: {shown:?}"
        );
    }

    /// The half that is hidden is exactly the half that breaks the request, so
    /// carrying both has to be said out loud whichever one is on screen.
    #[test]
    fn carrying_both_a_body_and_form_fields_is_reported_in_the_section() {
        let mut entry = HurlEntry {
            body_src: Some(" ".into()),
            form_fields: vec![crate::hurl::FormField {
                key: "grant_type".into(),
                enabled: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let shown = draw_body_section(&mut entry);
        let st = Strings::for_language(&Language::English);
        assert!(
            shown.iter().any(|t| t == st.gui_body_conflict_headline),
            "the conflict is named: {shown:?}"
        );
        assert!(
            shown.iter().any(|t| t == st.gui_body_conflict_clear),
            "and the fix is offered: {shown:?}"
        );
    }

    #[test]
    fn editable_highlighter_preserves_the_buffer_text_verbatim() {
        let th = GuiTheme::from_spec(&Session::default().active_theme_spec());
        let vars = HashMap::new();
        let mut seen = SubstSeen::default();
        for text in [
            "GET https://x/{{ host }}/api\nAuthorization: {{ token }}",
            "no placeholders here",
            "trailing {{ unclosed",
            "{{a}}{{b}} back to back",
        ] {
            let job = highlight_code_editable(text, &vars, &th, FontId::monospace(12.0), &mut seen);
            assert_eq!(job.text, text, "layouter must not alter the buffer text");
        }
    }

    /// The Code tab replaces the entry with a freshly parsed one, and a parse
    /// only ever recovers what Hurl text can say. `baseline` and `uid` cannot,
    /// so dropping them left the request permanently pencilled (nothing to
    /// compare against) and the collection claiming its request list had
    /// changed shape.
    #[test]
    fn editing_the_hurl_buffer_keeps_what_the_text_cannot_say() {
        let strings = Strings::for_language(&Language::English);
        let mut session = session_with_entry();
        let mut code = super::super::app::CodeEdit::default();
        {
            let e = &mut session.collections[0].entries[0];
            e.baseline = Some(e.to_hurl());
            e.uid = 42;
            e.user_added = true;
        }
        let saved = session.collections[0].entries[0].baseline.clone();

        // Add a header, then take it away again: the entry ends up matching
        // the file, so nothing should be left marked.
        let mut edited = session.collections[0].entries[0].clone();
        edited.headers.push(KvRow::toggled("X-Test", "hello", true));
        let text = edited.to_hurl();
        assert!(apply_code_edit(
            &mut session,
            &mut code,
            &strings,
            0,
            0,
            true,
            &text
        ));
        session.collections[0].entries[0].mark_edited();
        assert!(
            session.collections[0].entries[0].modified,
            "a real change is marked"
        );

        let back = saved.clone().unwrap();
        assert!(apply_code_edit(
            &mut session,
            &mut code,
            &strings,
            0,
            0,
            true,
            &back
        ));
        session.collections[0].entries[0].mark_edited();

        let e = &session.collections[0].entries[0];
        assert_eq!(
            e.baseline, saved,
            "the file's text has to survive a reparse"
        );
        assert_eq!(e.uid, 42, "and the entry's identity in the list");
        assert!(e.user_added, "and the UI-only marker");
        assert!(
            !e.modified,
            "back to what the file says, so there is nothing to save"
        );
    }

    #[test]
    fn editing_the_hurl_buffer_roundtrips_a_new_header_into_the_entry() {
        let strings = Strings::for_language(&Language::English);
        let mut session = session_with_entry();
        let mut code = super::super::app::CodeEdit::default();

        // The same request, plus one extra header, serialised back to Hurl.
        let mut edited = session.collections[0].entries[0].clone();
        edited.headers.push(KvRow::toggled("X-Test", "hello", true));
        let text = edited.to_hurl();

        let changed = apply_code_edit(&mut session, &mut code, &strings, 0, 0, true, &text);
        assert!(changed, "a valid edit should report a change");
        assert!(code.error.is_none(), "a valid edit clears the error");
        let hdrs = &session.collections[0].entries[0].headers;
        assert!(
            hdrs.iter().any(|r| r.key == "X-Test" && r.value == "hello"),
            "expected the new header to be applied, got {hdrs:?}"
        );
    }

    #[test]
    fn invalid_hurl_keeps_the_entry_and_records_an_error() {
        let strings = Strings::for_language(&Language::English);
        let mut session = session_with_entry();
        let before = session.collections[0].entries[0].clone();
        let mut code = super::super::app::CodeEdit::default();

        // Lowercase "not" is not a valid HTTP method → zero parsed entries.
        let changed = apply_code_edit(
            &mut session,
            &mut code,
            &strings,
            0,
            0,
            true,
            "not a request",
        );
        assert!(!changed, "an unparseable edit must not report a change");
        assert!(code.error.is_some(), "an unparseable edit records an error");
        let entry = &session.collections[0].entries[0];
        assert_eq!(entry.method, before.method);
        assert_eq!(entry.url, before.url);
        assert_eq!(entry.headers, before.headers);
    }

    #[test]
    fn wrapping_a_file_variable_keeps_invalid_drafts_out_of_the_live_entry() {
        let strings = Strings::for_language(&Language::English);
        let mut session = session_with_entry();
        let mut code = super::super::app::CodeEdit::default();
        let source = |value: &str| {
            format!(
                "POST https://example.test/upload\n[Multipart]\nfront_side_file: file,{value}; image/jpeg\n"
            )
        };
        let initial = source("DFA_FILE");
        assert!(apply_code_edit(
            &mut session,
            &mut code,
            &strings,
            0,
            0,
            true,
            &initial
        ));
        session.collections[0].entries[0].baseline = Some(initial.clone());
        session.collections[0].entries[0].uid = 42;
        // Wrapping either end first passes through incomplete Hurl templates.
        for value in ["{{DFA_FILE", "{{DFA_FILE}", "DFA_FILE}", "DFA_FILE}}"] {
            code.buf = source(value);
            let draft = code.buf.clone();
            assert!(crate::hurl::parse_hurl_error(&draft).is_some(), "{value}");
            assert!(!apply_code_edit(
                &mut session,
                &mut code,
                &strings,
                0,
                0,
                true,
                &draft
            ));
            assert_eq!(code.buf, draft);
            assert!(code.error.is_some());
            let entry = &session.collections[0].entries[0];
            assert!(!entry.is_unreadable(), "{value}");
            assert_eq!(entry.form_fields[0].value, "DFA_FILE");
            assert_eq!(entry.baseline.as_deref(), Some(initial.as_str()));
            assert_eq!(entry.uid, 42);
        }
        code.buf = source("{{DFA_FILE}}");
        let complete = code.buf.clone();
        assert!(apply_code_edit(
            &mut session,
            &mut code,
            &strings,
            0,
            0,
            true,
            &complete
        ));
        assert!(code.error.is_none());
        assert_eq!(
            session.collections[0].entries[0].form_fields[0].value,
            "{{DFA_FILE}}"
        );
        assert_eq!(code.buf, complete);
    }

    #[test]
    fn editing_the_json_buffer_roundtrips_the_method_into_the_entry() {
        let strings = Strings::for_language(&Language::English);
        let mut session = session_with_entry();
        let mut code = super::super::app::CodeEdit::default();

        let mut edited = session.collections[0].entries[0].clone();
        edited.method = "POST".into();
        let text = build_request_json(&edited);

        let changed = apply_code_edit(&mut session, &mut code, &strings, 0, 0, false, &text);
        assert!(changed, "a valid JSON edit should report a change");
        assert!(code.error.is_none());
        assert_eq!(session.collections[0].entries[0].method, "POST");
    }

    #[test]
    fn invalid_json_keeps_the_entry_and_records_an_error() {
        let strings = Strings::for_language(&Language::English);
        let mut session = session_with_entry();
        let before_method = session.collections[0].entries[0].method.clone();
        let mut code = super::super::app::CodeEdit::default();

        let changed = apply_code_edit(&mut session, &mut code, &strings, 0, 0, false, "{ not json");
        assert!(!changed, "malformed JSON must not report a change");
        assert!(code.error.is_some(), "malformed JSON records an error");
        assert_eq!(session.collections[0].entries[0].method, before_method);
    }
}

#[cfg(test)]
mod highlight_cache_tests {
    use super::*;
    use crate::gui::theme::GuiTheme;
    use crate::request::{SubstInfo, SubstKind};

    fn vars() -> HashMap<String, SubstInfo> {
        [
            (
                "BASE",
                SubstInfo {
                    shown: Some("https://x".into()),
                    kind: SubstKind::Literal,
                },
            ),
            (
                "TOKEN",
                SubstInfo {
                    shown: None,
                    kind: SubstKind::Pending,
                },
            ),
            (
                "SECRET",
                SubstInfo {
                    shown: Some("s".into()),
                    kind: SubstKind::Loaded,
                },
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }

    /// The legend used to be built by running the highlighter over the whole
    /// buffer and throwing the coloured job away. The cheap scan that replaced
    /// it has to report exactly what that pass did, or the legend would start
    /// listing the wrong statuses.
    #[test]
    fn the_legend_scan_agrees_with_the_highlighter_it_replaced() {
        let vars = vars();
        for text in [
            "",
            "GET {{ BASE }}/a",
            "GET {{BASE}}/a\nAuth: {{ TOKEN }}\nX: {{ SECRET }}\n",
            "{{ UNKNOWN }} and an unclosed {{ one",
            "no placeholders at all",
        ] {
            let mut from_highlighter = SubstSeen::default();
            let _ = highlight_code_editable(
                text,
                &vars,
                &GuiTheme::from_spec(&crate::theme::default_preset()),
                FontId::monospace(12.0),
                &mut from_highlighter,
            );
            let scanned = substitution_statuses(text, &vars);
            assert_eq!(
                (
                    scanned.loaded,
                    scanned.literal,
                    scanned.pending,
                    scanned.failed,
                ),
                (
                    from_highlighter.loaded,
                    from_highlighter.literal,
                    from_highlighter.pending,
                    from_highlighter.failed,
                ),
                "disagreed on {text:?}"
            );
        }
    }

    /// The cache keys on a variable's name and kind but not its value, which is
    /// only safe because the editable highlighter leaves the `{{ VAR }}` token
    /// in the buffer rather than substituting into it. Pin that, so the key
    /// would have to be widened if the Code view ever started substituting.
    #[test]
    fn the_editable_highlighter_shows_the_placeholder_not_the_value() {
        let th = GuiTheme::from_spec(&crate::theme::default_preset());
        let ctx = egui::Context::default();
        let font = FontId::monospace(12.0);
        let text = "GET {{ BASE }}/a";

        let render = |shown: &str| {
            let vars: HashMap<String, SubstInfo> = [(
                "BASE".to_string(),
                SubstInfo {
                    shown: Some(shown.to_string()),
                    kind: SubstKind::Literal,
                },
            )]
            .into_iter()
            .collect();
            let mut out = String::new();
            for _ in 0..2 {
                let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                    out = cached_code_job(ui, text, &vars, &th, font.clone()).text;
                });
            }
            out
        };

        assert_eq!(
            render("https://staging"),
            text,
            "the buffer keeps its placeholders; only their colour comes from the value"
        );
        assert_eq!(render("https://staging"), render("https://prod"));
    }

    /// The cached job must be the one the highlighter would have built, and must
    /// follow an edit rather than holding on to the previous buffer.
    #[test]
    fn the_cached_job_matches_a_freshly_built_one_and_follows_an_edit() {
        let vars = vars();
        let th = GuiTheme::from_spec(&crate::theme::default_preset());
        let ctx = egui::Context::default();
        let font = FontId::monospace(12.0);

        let sections = |text: &str| {
            let mut got = Vec::new();
            // Twice, so the second pass is the one served from the cache.
            for _ in 0..2 {
                let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let job = cached_code_job(ui, text, &vars, &th, font.clone());
                    got = job
                        .sections
                        .iter()
                        .map(|s| (s.byte_range.clone(), s.format.color))
                        .collect();
                });
            }
            got
        };

        let fresh = |text: &str| {
            let mut ignored = SubstSeen::default();
            highlight_code_editable(text, &vars, &th, font.clone(), &mut ignored)
                .sections
                .iter()
                .map(|s| (s.byte_range.clone(), s.format.color))
                .collect::<Vec<_>>()
        };

        let one = "GET {{ BASE }}/a";
        assert_eq!(sections(one), fresh(one), "same colouring, cached or not");

        let two = "GET {{ TOKEN }}/a";
        assert_eq!(
            sections(two),
            fresh(two),
            "an edit re-colours rather than serving the previous buffer"
        );
        assert_ne!(
            sections(one),
            sections(two),
            "and the two really do colour differently"
        );
    }
}

/// Commit an "extract to parameter": replace `range` (or the whole field) in
/// `target` with `{{name}}`, and declare `name` as a request parameter unless
/// the request already declares it with this very value — in which case the two
/// fields simply come to share one parameter, which is the point.
///
/// Every index is re-checked rather than trusted, for the same reason as
/// [`apply_picked_form_file`]: the dialog is modal to the user, not to the
/// program, and the row it named may be gone by the time it is answered.
pub(super) fn apply_extract_parameter(
    app: &mut GuiApp,
    ci: usize,
    entry: usize,
    target: ExtractTarget,
    range: Option<std::ops::Range<usize>>,
    value: &str,
    name: &str,
) {
    let name = name.trim();
    let Some(col) = app.session.collections.get_mut(ci) else {
        return;
    };
    let Some(e) = col.entries.get_mut(entry) else {
        return;
    };
    if crate::hurl::check_parameter_name(name, value, &e.variable_defaults()).is_some() {
        return;
    }
    let already = e.declares_variable(name);
    let placeholder = format!("{{{{{name}}}}}");
    // Splicing the recorded range only if the text there is still what was
    // extracted: the field is editable while the dialog is up, and replacing
    // whatever now occupies those bytes would be a silent corruption.
    let replace = |field: &mut String| -> bool {
        match &range {
            Some(r) if field.get(r.clone()) == Some(value) => {
                field.replace_range(r.clone(), &placeholder);
                true
            }
            Some(_) => false,
            None if field == value => {
                *field = placeholder.clone();
                true
            }
            None => false,
        }
    };
    let applied = match target {
        ExtractTarget::Url => replace(&mut e.url),
        ExtractTarget::Body => match e.body_src.as_mut() {
            Some(b) => replace(b),
            None => false,
        },
        ExtractTarget::FormField(i) => match e.form_fields.get_mut(i) {
            Some(f) => replace(&mut f.value),
            None => false,
        },
        ExtractTarget::Kv(kind, i) => {
            let rows = match kind {
                KvSectionKind::Query => &mut e.queries,
                KvSectionKind::Header => &mut e.headers,
                KvSectionKind::Cookie => &mut e.cookies,
                KvSectionKind::Option => &mut e.options,
            };
            match rows.get_mut(i) {
                Some(r) => replace(&mut r.value),
                None => false,
            }
        }
    };
    if !applied {
        return;
    }
    if !already {
        e.options.push(KvRow::toggled(
            "variable".to_string(),
            format!("{name}={value}"),
            true,
        ));
    }
    e.mark_edited();
    col.invalidate_request_json();
}

/// Write back the file a Form/Multipart value's Browse dialog returned.
///
/// Every index is re-checked rather than trusted: the user can switch request,
/// close the collection or delete the row while the dialog is up, and writing a
/// path into whatever now sits at that index would be worse than dropping it.
pub(super) fn apply_picked_form_file(
    app: &mut GuiApp,
    ci: usize,
    entry: usize,
    field: usize,
    picked: Option<std::path::PathBuf>,
) {
    let Some(path) = picked else {
        return; // cancelled
    };
    let Some(col) = app.session.collections.get_mut(ci) else {
        return;
    };
    let Some(e) = col.entries.get_mut(entry) else {
        return;
    };
    let Some(f) = e.form_fields.get_mut(field) else {
        return;
    };
    f.value = path.to_string_lossy().into_owned();
    e.mark_edited();
    col.invalidate_request_json();
}

#[cfg(test)]
mod pick_tests {
    use super::*;

    fn app_with_form_field(value: &str) -> GuiApp {
        let mut session = crate::session::Session::default();
        session.collections.clear();
        let entry = crate::hurl::HurlEntry {
            title: "A".into(),
            url: "http://127.0.0.1:1/".into(),
            form_fields: vec![crate::hurl::FormField {
                key: "f".into(),
                kind: crate::hurl::FormFieldKind::File,
                value: value.into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        session.collections.push(crate::collection::Collection::new(
            "api".into(),
            vec![entry],
        ));
        GuiApp::for_test(session)
    }

    #[test]
    fn a_picked_form_file_lands_in_its_field_and_marks_it_modified() {
        let mut app = app_with_form_field("");
        apply_picked_form_file(&mut app, 0, 0, 0, Some("/tmp/face.jpg".into()));
        assert_eq!(
            app.session.collections[0].entries[0].form_fields[0].value,
            "/tmp/face.jpg"
        );
        assert!(app.session.collections[0].entries[0].modified);
    }

    /// Cancelling must leave the value the user already typed alone -- backing
    /// out of a picker is not a request to clear the field.
    #[test]
    fn cancelling_leaves_the_field_untouched() {
        let mut app = app_with_form_field("kept.jpg");
        apply_picked_form_file(&mut app, 0, 0, 0, None);
        assert_eq!(
            app.session.collections[0].entries[0].form_fields[0].value,
            "kept.jpg"
        );
        assert!(!app.session.collections[0].entries[0].modified);
    }

    /// The dialog outlives its context: by the time a path arrives the row it
    /// was opened for may be gone, and the path must be dropped rather than
    /// written into whatever now sits at that index.
    #[test]
    fn a_path_for_a_row_that_no_longer_exists_is_dropped() {
        let mut app = app_with_form_field("");
        apply_picked_form_file(&mut app, 0, 0, 7, Some("/tmp/x.jpg".into()));
        apply_picked_form_file(&mut app, 0, 9, 0, Some("/tmp/x.jpg".into()));
        apply_picked_form_file(&mut app, 5, 0, 0, Some("/tmp/x.jpg".into()));
        assert_eq!(
            app.session.collections[0].entries[0].form_fields[0].value,
            ""
        );
        assert!(!app.session.collections[0].entries[0].modified);
    }
}

#[cfg(test)]
mod extract_tests {
    use super::*;
    use crate::hurl::{FormField, FormFieldKind, HurlEntry, KvRow};

    fn app_with(entry: HurlEntry) -> GuiApp {
        let mut session = crate::session::Session::default();
        session.collections.clear();
        session.collections.push(crate::collection::Collection::new(
            "api".into(),
            vec![entry],
        ));
        GuiApp::for_test(session)
    }

    fn form_entry(value: &str) -> HurlEntry {
        HurlEntry {
            title: "upload".into(),
            url: "http://h/upload".into(),
            form_fields: vec![FormField {
                key: "document".into(),
                kind: FormFieldKind::File,
                value: value.into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    /// The whole point: one action does both halves. Done by hand they are two
    /// edits that have to agree, and the field silently sends nothing useful if
    /// they don't.
    #[test]
    fn extracting_a_form_value_replaces_it_and_declares_the_parameter() {
        let mut app = app_with(form_entry("./samples/example.pdf"));
        apply_extract_parameter(
            &mut app,
            0,
            0,
            ExtractTarget::FormField(0),
            None,
            "./samples/example.pdf",
            "FILE",
        );
        let e = &app.session.collections[0].entries[0];
        assert_eq!(e.form_fields[0].value, "{{FILE}}");
        assert_eq!(
            e.variable_defaults(),
            vec![("FILE".to_string(), "./samples/example.pdf".to_string())]
        );
        assert!(e.modified, "the request now differs from the file on disk");
    }

    /// A selection in a URL pulls out only the part that varies — the rest of
    /// the URL is still the request's own.
    #[test]
    fn extracting_a_url_selection_leaves_the_rest_of_the_url_alone() {
        let mut app = app_with(HurlEntry {
            url: "http://h/orders/12345/items".into(),
            ..form_entry("x")
        });
        let range = "http://h/orders/".len().."http://h/orders/12345".len();
        apply_extract_parameter(
            &mut app,
            0,
            0,
            ExtractTarget::Url,
            Some(range),
            "12345",
            "ORDER",
        );
        let e = &app.session.collections[0].entries[0];
        assert_eq!(e.url, "http://h/orders/{{ORDER}}/items");
        assert_eq!(
            e.variable_defaults(),
            vec![("ORDER".to_string(), "12345".to_string())]
        );
    }

    /// Two fields carrying the same file should come to read the same
    /// parameter, not declare it twice and then drift apart.
    #[test]
    fn extracting_the_same_value_twice_reuses_the_one_declaration() {
        let mut entry = form_entry("./samples/example.pdf");
        entry
            .headers
            .push(KvRow::toggled("X-Source", "./samples/example.pdf", true));
        let mut app = app_with(entry);
        for target in [
            ExtractTarget::FormField(0),
            ExtractTarget::Kv(KvSectionKind::Header, 0),
        ] {
            apply_extract_parameter(
                &mut app,
                0,
                0,
                target,
                None,
                "./samples/example.pdf",
                "FILE",
            );
        }
        let e = &app.session.collections[0].entries[0];
        assert_eq!(e.form_fields[0].value, "{{FILE}}");
        assert_eq!(e.headers[0].value, "{{FILE}}");
        assert_eq!(e.variable_defaults().len(), 1, "one declaration, shared");
    }

    /// Reusing a name that already means something else would silently repoint
    /// the field at the other one's default — refused, not merged.
    #[test]
    fn a_name_that_already_means_something_else_is_refused() {
        let mut entry = form_entry("./samples/other.pdf");
        entry.options.push(KvRow::toggled(
            "variable",
            "FILE=./samples/example.pdf",
            true,
        ));
        let mut app = app_with(entry);
        apply_extract_parameter(
            &mut app,
            0,
            0,
            ExtractTarget::FormField(0),
            None,
            "./samples/other.pdf",
            "FILE",
        );
        let e = &app.session.collections[0].entries[0];
        assert_eq!(
            e.form_fields[0].value, "./samples/other.pdf",
            "the field is untouched"
        );
        assert_eq!(e.variable_defaults().len(), 1, "and nothing was declared");
    }

    /// The dialog is modal to the user, not to the program: the field can be
    /// edited, or the row deleted, while it is up. Writing `{{NAME}}` over
    /// whatever now sits there would be a silent corruption.
    #[test]
    fn a_field_that_changed_under_the_dialog_is_left_alone() {
        let mut app = app_with(form_entry("./samples/changed.pdf"));
        apply_extract_parameter(
            &mut app,
            0,
            0,
            ExtractTarget::FormField(0),
            None,
            "./samples/example.pdf",
            "FILE",
        );
        let e = &app.session.collections[0].entries[0];
        assert_eq!(e.form_fields[0].value, "./samples/changed.pdf");
        assert!(e.variable_defaults().is_empty(), "and nothing was declared");
        assert!(!e.modified);
    }

    /// A row index that no longer exists is dropped rather than applied to
    /// whatever slid into its place.
    #[test]
    fn a_row_that_no_longer_exists_is_dropped() {
        let mut app = app_with(form_entry("./samples/example.pdf"));
        apply_extract_parameter(
            &mut app,
            0,
            0,
            ExtractTarget::FormField(7),
            None,
            "./samples/example.pdf",
            "FILE",
        );
        let e = &app.session.collections[0].entries[0];
        assert_eq!(e.form_fields[0].value, "./samples/example.pdf");
        assert!(e.variable_defaults().is_empty());
    }

    /// egui's cursor speaks characters; the text is spliced by bytes. A
    /// multi-byte character before the selection used to shift the splice.
    #[test]
    fn a_char_range_over_multibyte_text_maps_to_the_right_bytes() {
        let text = "héllo wörld";
        let chars: Vec<char> = text.chars().collect();
        let start = 6; // 'w'
        let end = 11;
        let r = char_range_to_bytes(text, start..end).expect("a non-empty range");
        assert_eq!(&text[r], chars[start..end].iter().collect::<String>());
        assert_eq!(
            char_range_to_bytes(text, 3..3),
            None,
            "an empty range is no selection"
        );
    }
}

#[cfg(test)]
mod unreadable_tests {
    use super::*;
    use crate::gui::app::GuiApp;
    use crate::i18n::Language;

    pub(super) fn painted(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        fn walk(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
            match shape {
                egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for c in shapes {
            walk(&c.shape, &mut out);
        }
        out
    }

    fn app_with_unreadable() -> GuiApp {
        let mut session = crate::session::Session::default();
        session.collections.clear();
        let entries = crate::hurl::parse_hurl("POST http://h/a\n[Captures]\nx: jsonpath \"$.a\"\n");
        assert!(entries[0].is_unreadable());
        session
            .collections
            .push(crate::collection::Collection::new("api".into(), entries));
        GuiApp::for_test(session)
    }

    /// Text the file could not be read at has no fields, so the editor shows
    /// the text itself and says why — rather than an empty form whose first
    /// keystroke would overwrite something the user never saw.
    #[test]
    fn the_editor_shows_the_text_and_says_it_could_not_be_read() {
        let mut app = app_with_unreadable();
        let st = Strings::for_language(&Language::English);
        let th = GuiTheme::from_spec(&crate::theme::default_preset());
        let ctx = egui::Context::default();
        th.apply(&ctx);
        let mut out = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(900.0, 700.0),
                )),
                ..Default::default()
            };
            let full = ctx.run_ui(input, |u| super::ui(&mut app, u));
            out = painted(&full.shapes);
        }
        assert!(
            out.iter().any(|t| t.contains(st.cannot_edit_unreadable)),
            "expected the explanation, painted: {out:?}"
        );
        assert!(
            out.iter().any(|t| t.contains("[Captures]")),
            "expected the request's own text, painted: {out:?}"
        );
    }
}

/// The request editor's Computed section: the `# [Gen]` block, authored
/// rather than imported.
#[cfg(test)]
mod computed_tests {
    use super::unreadable_tests::painted;
    use super::*;
    use crate::i18n::Language;

    /// The GUI could open a request carrying a `# [Gen]` block, save it, and
    /// never show it — the block survived only because the editor writes back
    /// what it parsed. A computed value is authored, not just imported, so it
    /// needs a section of its own like every other part of the request.
    #[test]
    fn the_editor_has_a_section_for_computed_values() {
        let mut session = crate::session::Session::default();
        let mut entry = HurlEntry::default();
        entry.method = "GET".into();
        entry.url = "https://h/a".into();
        entry.title = "Demo".into();
        entry.generators = vec![("nonce".into(), "random_hex(16)".into())];
        session.collections[0].entries = vec![entry];
        session.collections[0].selected_entry = 0;
        let mut app = GuiApp::for_test(session);
        app.editor_section = EditorSection::Computed;
        let st = Strings::for_language(&Language::English);
        let th = GuiTheme::from_spec(&crate::theme::default_preset());
        let ctx = egui::Context::default();
        th.apply(&ctx);
        let mut out = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(900.0, 700.0),
                )),
                ..Default::default()
            };
            let full = ctx.run_ui(input, |u| super::ui(&mut app, u));
            out = painted(&full.shapes);
        }
        assert!(
            out.iter().any(|t| t.contains(st.gui_sec_generated)),
            "expected the section tab, painted: {out:?}"
        );
        assert!(
            out.iter().any(|t| t.contains("random_hex(16)")),
            "expected the row itself, painted: {out:?}"
        );
    }

    /// The same warning the terminal UI gives while the row is being typed,
    /// so neither front-end lets a block that cannot run reach a send.
    #[test]
    fn the_computed_section_says_when_a_row_cannot_run() {
        let mut session = crate::session::Session::default();
        let mut entry = HurlEntry::default();
        entry.method = "GET".into();
        entry.url = "https://h/a".into();
        entry.title = "Demo".into();
        entry.generators = vec![("sig".into(), "hmac_sha526(k, m)".into())];
        session.collections[0].entries = vec![entry];
        session.collections[0].selected_entry = 0;
        let mut app = GuiApp::for_test(session);
        app.editor_section = EditorSection::Computed;
        let st = Strings::for_language(&Language::English);
        let th = GuiTheme::from_spec(&crate::theme::default_preset());
        let ctx = egui::Context::default();
        th.apply(&ctx);
        let mut out = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(900.0, 700.0),
                )),
                ..Default::default()
            };
            let full = ctx.run_ui(input, |u| super::ui(&mut app, u));
            out = painted(&full.shapes);
        }
        assert!(
            out.iter().any(|t| t.contains(st.gui_generated_faults)),
            "expected the heading, painted: {out:?}"
        );
        assert!(
            out.iter().any(|t| t.contains("hmac_sha526")),
            "and the offending name, painted: {out:?}"
        );
    }

    /// A row whose name isn't a variable Hurl can resolve is dropped when the
    /// block is saved. Rather than let the user's typing vanish silently, the
    /// name is painted in the error colour the moment it stops being valid.
    #[test]
    fn a_name_that_is_not_a_variable_is_painted_as_an_error() {
        fn coloured(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Color32)> {
            fn walk(shape: &egui::epaint::Shape, out: &mut Vec<(String, egui::Color32)>) {
                match shape {
                    egui::epaint::Shape::Text(t) => {
                        let colour = t
                            .galley
                            .job
                            .sections
                            .first()
                            .map(|s| s.format.color)
                            .unwrap_or(egui::Color32::PLACEHOLDER);
                        out.push((t.galley.text().to_string(), colour));
                    }
                    egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                    _ => {}
                }
            }
            let mut out = Vec::new();
            for c in shapes {
                walk(&c.shape, &mut out);
            }
            out
        }

        let mut session = crate::session::Session::default();
        let mut entry = HurlEntry::default();
        entry.method = "GET".into();
        entry.url = "https://h/a".into();
        entry.title = "Demo".into();
        // A valid name and an invalid one, side by side.
        entry.generators = vec![
            ("good".into(), "uuid".into()),
            ("no spaces".into(), "uuid".into()),
        ];
        session.collections[0].entries = vec![entry];
        session.collections[0].selected_entry = 0;
        let mut app = GuiApp::for_test(session);
        app.editor_section = EditorSection::Computed;
        let th = GuiTheme::from_spec(&crate::theme::default_preset());
        let ctx = egui::Context::default();
        th.apply(&ctx);
        let mut out = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(900.0, 700.0),
                )),
                ..Default::default()
            };
            let full = ctx.run_ui(input, |u| super::ui(&mut app, u));
            out = coloured(&full.shapes);
        }
        let err = th.err;
        let good = out
            .iter()
            .find(|(t, _)| t == "good")
            .expect("valid name painted");
        let bad = out
            .iter()
            .find(|(t, _)| t == "no spaces")
            .expect("invalid name painted");
        assert_ne!(good.1, err, "a valid name is not flagged");
        assert_eq!(bad.1, err, "an invalid name is painted in the error colour");
    }
}

/// A `[Gen]` cell's caret and undo history live in egui's per-widget state, so
/// the widget id must belong to the *row* (and the *request*), not to the table
/// slot the row currently occupies. These check that deleting a row above, or
/// switching to another request, doesn't hand a cell someone else's history.
#[cfg(test)]
mod computed_cell_identity_tests {
    use super::*;

    fn app_with_rows(rows: &[(&str, &str)]) -> GuiApp {
        let mut session = crate::session::Session::default();
        let mut entry = HurlEntry::default();
        entry.method = "GET".into();
        entry.url = "https://h/a".into();
        entry.title = "Demo".into();
        entry.generators = rows
            .iter()
            .map(|(n, e)| (n.to_string(), e.to_string()))
            .collect();
        session.collections[0].entries = vec![entry];
        session.collections[0].selected_entry = 0;
        let mut app = GuiApp::for_test(session);
        app.editor_section = EditorSection::Computed;
        app
    }

    fn raw(events: Vec<egui::Event>) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(900.0, 700.0),
            )),
            events,
            ..Default::default()
        }
    }

    fn placed(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Rect)> {
        fn walk(shape: &egui::epaint::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::epaint::Shape::Text(t) => {
                    out.push((t.galley.text().to_string(), t.visual_bounding_rect()))
                }
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for c in shapes {
            walk(&c.shape, &mut out);
        }
        out
    }

    fn click(pos: egui::Pos2) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            },
        ]
    }

    /// Click into the expression cell holding `needle` and return the id egui
    /// gave that text field.
    fn focus_cell(app: &mut GuiApp, ctx: &egui::Context, needle: &str) -> egui::Id {
        let mut at = None;
        for _ in 0..3 {
            let out = ctx.run_ui(raw(vec![]), |u| super::ui(app, u));
            at = placed(&out.shapes)
                .into_iter()
                .find(|(t, _)| t == needle)
                .map(|(_, r)| r.center());
        }
        let at = at.unwrap_or_else(|| panic!("{needle} was never painted"));
        let _ = ctx.run_ui(raw(click(at)), |u| super::ui(app, u));
        let _ = ctx.run_ui(raw(vec![]), |u| super::ui(app, u));
        ctx.memory(|m| m.focused())
            .unwrap_or_else(|| panic!("clicking {needle} focused nothing"))
    }

    /// The row a cell's undo history belongs to must be the row, not the slot:
    /// after the first row is removed, the second slides up into its widget id
    /// and — with it — its caret and its undo stack.
    #[test]
    fn a_removed_rows_undo_history_is_not_inherited_by_the_row_below() {
        let mut app = app_with_rows(&[("nonce", "uuid"), ("stamp", "timestamp")]);
        let th = GuiTheme::from_spec(&crate::theme::default_preset());
        let ctx = egui::Context::default();
        th.apply(&ctx);

        let first_id = focus_cell(&mut app, &ctx, "uuid");
        let second_id = focus_cell(&mut app, &ctx, "timestamp");
        assert_ne!(first_id, second_id, "two rows, two fields");

        // Remove the first row — exactly what its ✕ does.
        app.session.collections[0].entries[0].generators.remove(0);
        for _ in 0..3 {
            let _ = ctx.run_ui(raw(vec![]), |u| super::ui(&mut app, u));
        }
        let moved_up_id = focus_cell(&mut app, &ctx, "timestamp");
        assert_eq!(
            moved_up_id, second_id,
            "the surviving row kept its own field identity (id {second_id:?} vs {moved_up_id:?}); \
             if this fails it has inherited the deleted row's ({first_id:?})"
        );
    }

    /// The same question asked of the state itself: whatever egui remembers for
    /// the slot the deleted row occupied must not now be driving the row that
    /// took its place.
    #[test]
    fn the_surviving_row_does_not_inherit_the_deleted_rows_caret() {
        let mut app = app_with_rows(&[("nonce", "uuid"), ("stamp", "timestamp")]);
        let th = GuiTheme::from_spec(&crate::theme::default_preset());
        let ctx = egui::Context::default();
        th.apply(&ctx);

        let first_id = focus_cell(&mut app, &ctx, "uuid");
        // Park a caret at char 4 (end of "uuid") in the first row's cell.
        let mut st = egui::TextEdit::load_state(&ctx, first_id).expect("state for a focused field");
        st.cursor.set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(4),
        )));
        egui::TextEdit::store_state(&ctx, first_id, st);

        app.session.collections[0].entries[0].generators.remove(0);
        for _ in 0..3 {
            let _ = ctx.run_ui(raw(vec![]), |u| super::ui(&mut app, u));
        }
        let now_id = focus_cell(&mut app, &ctx, "timestamp");
        assert_ne!(
            now_id, first_id,
            "the row that moved up is being drawn with the deleted row's field state"
        );
    }
}

/// The user-visible end of the id-inheritance problem: Ctrl+Z in a row that
/// survived a deletion — or in another request's row — must not pull in the
/// expression that used to live in that slot.
#[cfg(test)]
mod computed_cell_undo_tests {
    use super::*;

    fn app_with_rows(rows: &[(&str, &str)]) -> GuiApp {
        let mut session = crate::session::Session::default();
        let mut entry = HurlEntry::default();
        entry.method = "GET".into();
        entry.url = "https://h/a".into();
        entry.title = "Demo".into();
        entry.generators = rows
            .iter()
            .map(|(n, e)| (n.to_string(), e.to_string()))
            .collect();
        session.collections[0].entries = vec![entry];
        session.collections[0].selected_entry = 0;
        let mut app = GuiApp::for_test(session);
        app.editor_section = EditorSection::Computed;
        app
    }

    fn placed(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Rect)> {
        fn walk(shape: &egui::epaint::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::epaint::Shape::Text(t) => {
                    out.push((t.galley.text().to_string(), t.visual_bounding_rect()))
                }
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for c in shapes {
            walk(&c.shape, &mut out);
        }
        out
    }

    pub(super) struct Harness {
        ctx: egui::Context,
        t: f64,
        copied: Vec<String>,
    }

    impl Harness {
        pub(super) fn new() -> Self {
            let ctx = egui::Context::default();
            GuiTheme::from_spec(&crate::theme::default_preset()).apply(&ctx);
            Self {
                ctx,
                t: 0.0,
                copied: Vec::new(),
            }
        }

        pub(super) fn focused(&self) -> Option<egui::Id> {
            self.ctx.memory(|m| m.focused())
        }

        /// One frame, `dt` seconds after the last (egui's text undoer only
        /// records a state once the text has been still for a moment).
        pub(super) fn frame(
            &mut self,
            app: &mut GuiApp,
            events: Vec<egui::Event>,
            dt: f64,
        ) -> Vec<(String, egui::Rect)> {
            self.t += dt;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(900.0, 700.0),
                )),
                time: Some(self.t),
                events,
                ..Default::default()
            };
            let out = self.ctx.run_ui(input, |u| super::ui(app, u));
            for command in &out.platform_output.commands {
                if let egui::OutputCommand::CopyText(text) = command {
                    self.copied.push(text.clone());
                }
            }
            placed(&out.shapes)
        }

        fn settle(&mut self, app: &mut GuiApp) {
            for _ in 0..6 {
                self.frame(app, vec![], 0.4);
            }
        }

        /// Put the pointer over painted text and leave it there.
        pub(super) fn hover_text(&mut self, app: &mut GuiApp, needle: &str) {
            let at = self
                .frame(app, vec![], 0.05)
                .into_iter()
                .find(|(t, _)| t == needle)
                .map(|(_, r)| r.center())
                .unwrap_or_else(|| panic!("{needle} was never painted"));
            self.frame(app, vec![egui::Event::PointerMoved(at)], 0.05);
            self.frame(app, vec![], 0.05);
        }

        pub(super) fn click_text(&mut self, app: &mut GuiApp, needle: &str) {
            let mut at = None;
            for _ in 0..3 {
                at = self
                    .frame(app, vec![], 0.05)
                    .into_iter()
                    .find(|(t, _)| t == needle)
                    .map(|(_, r)| r.center());
            }
            let at = at.unwrap_or_else(|| panic!("{needle} was never painted"));
            let ev = vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
            ];
            self.frame(app, ev, 0.05);
            self.frame(app, vec![], 0.05);
        }
    }

    fn rows(app: &GuiApp) -> Vec<(String, String)> {
        app.session.collections[0].entries[0].generators.clone()
    }

    #[test]
    fn copy_as_curl_copies_selected_request_without_sending_or_mutating_it() {
        let mut app = app_with_rows(&[]);
        let mut selected = app.session.collections[0].entries[0].clone();
        selected.url = "https://example.com/{{token}}".into();
        app.session.collections[0].entries.push(selected);
        app.session.collections[0].selected_entry = 1;
        app.session.collections[0]
            .captures
            .insert("token".into(), "captured".into());
        let original = app.session.collections[0].entries[1].to_hurl();
        let mut h = Harness::new();
        let label = app.strings.gui_copy_as_curl;
        h.click_text(&mut app, label);
        assert_eq!(h.copied.len(), 1);
        assert!(h.copied[0].contains("--url 'https://example.com/captured'"));
        assert!(matches!(
            app.session.status,
            Some(crate::i18n::Status::Copied)
        ));
        assert_eq!(app.session.collections[0].entries[1].to_hurl(), original);
        assert!(
            app.session.collections[0].entries[1]
                .last_response
                .is_none()
        );
        assert!(app.session.pending_captures.is_empty());

        app.session.collections[0].entries[1].url = "{{missing}}".into();
        h.click_text(&mut app, label);
        assert_eq!(
            h.copied.len(),
            1,
            "failed exports must not replace the clipboard"
        );
        assert!(matches!(
            app.session.status,
            Some(crate::i18n::Status::Error(_))
        ));
    }

    #[test]
    fn ctrl_z_undoes_an_incomplete_file_template_without_leaving_the_code_editor() {
        let mut app = app_with_rows(&[]);
        app.session.collections[0].entries = crate::hurl::parse_hurl(
            "POST https://example.test/upload\n[Multipart]\nfront_side_file: file,DFA_FILE; image/jpeg\n",
        );
        app.editor_section = EditorSection::Code;
        app.show_hurl = true;
        let source = app.session.collections[0].entries[0].to_hurl();
        let mut h = Harness::new();
        h.click_text(&mut app, &source);
        let id = h.focused().expect("code editor focused");
        let mut state = egui::TextEdit::load_state(&h.ctx, id).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(source.find("DFA_FILE").unwrap() + "DFA_FILE".len()),
            )));
        egui::TextEdit::store_state(&h.ctx, id, state);
        h.settle(&mut app);
        h.frame(&mut app, vec![egui::Event::Text("}".into())], 0.05);
        h.settle(&mut app);
        assert!(app.code_edit.buf.contains("DFA_FILE}"));
        assert!(app.code_edit.error.is_some());
        assert!(!app.session.collections[0].entries[0].is_unreadable());
        assert_eq!(h.focused(), Some(id));

        h.frame(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers {
                    ctrl: true,
                    command: true,
                    ..Default::default()
                },
            }],
            0.05,
        );
        h.settle(&mut app);
        assert_eq!(app.code_edit.buf, source);
        assert!(app.code_edit.error.is_none());
        assert_eq!(h.focused(), Some(id));
        assert_eq!(
            app.session.collections[0].entries[0].form_fields[0].value,
            "DFA_FILE"
        );
    }

    #[test]
    fn ctrl_z_after_deleting_a_row_does_not_resurrect_it_into_the_row_below() {
        let mut app = app_with_rows(&[("nonce", "uuid"), ("stamp", "timestamp")]);
        let mut h = Harness::new();

        // Edit the first row a little, so egui has an undo history for its cell.
        h.click_text(&mut app, "uuid");
        h.frame(&mut app, vec![egui::Event::Text("X".into())], 0.05);
        h.settle(&mut app);
        let edited = rows(&app)[0].1.clone();
        assert_ne!(edited, "uuid", "the first row was edited");

        // Delete the first row (its ✕) and act straight away, the way a user
        // does: click the row below and press Ctrl+Z.
        app.session.collections[0].entries[0].generators.remove(0);
        h.frame(&mut app, vec![], 0.05);
        assert_eq!(
            rows(&app),
            vec![("stamp".to_string(), "timestamp".to_string())]
        );

        // Now undo inside the row that is left.
        h.click_text(&mut app, "timestamp");
        let ctrl = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        h.frame(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: ctrl,
            }],
            0.05,
        );
        h.settle(&mut app);
        assert_eq!(
            rows(&app)[0].1,
            "timestamp",
            "Ctrl+Z in the surviving row rewrote it with the deleted row's expression"
        );
    }

    /// The same positional identity, one level worse: the widget id of a
    /// `[Gen]` cell must be per *request*, not per slot, so switching to another
    /// request in the list doesn't hand its first row the previous request's
    /// caret and undo history — and let Ctrl+Z write one request's expression
    /// into the other.
    #[test]
    fn switching_requests_does_not_carry_a_cells_undo_history_across() {
        let mut session = crate::session::Session::default();
        let mk = |title: &str, row: (&str, &str)| {
            let mut e = HurlEntry::default();
            e.method = "GET".into();
            e.url = "https://h/a".into();
            e.title = title.into();
            e.generators = vec![(row.0.to_string(), row.1.to_string())];
            e
        };
        session.collections[0].entries = vec![
            mk("First", ("nonce", "uuid")),
            mk("Second", ("stamp", "timestamp")),
        ];
        session.collections[0].selected_entry = 0;
        let mut app = GuiApp::for_test(session);
        app.editor_section = EditorSection::Computed;
        let mut h = Harness::new();

        // Edit the first request's row, so its cell has an undo history.
        h.click_text(&mut app, "uuid");
        h.frame(&mut app, vec![egui::Event::Text("X".into())], 0.05);
        h.settle(&mut app);
        assert_ne!(
            app.session.collections[0].entries[0].generators[0].1, "uuid",
            "the first request's row was edited"
        );

        // Switch to the other request and undo in *its* expression cell.
        app.session.collections[0].selected_entry = 1;
        h.frame(&mut app, vec![], 0.05);
        h.click_text(&mut app, "timestamp");
        let ctrl = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        h.frame(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: ctrl,
            }],
            0.05,
        );
        h.frame(&mut app, vec![], 0.05);
        assert_eq!(
            app.session.collections[0].entries[1].generators[0].1, "timestamp",
            "Ctrl+Z in the second request rewrote its row with the first request's expression"
        );
    }

    /// Is the hazard peculiar to the new Computed table, or does the same
    /// gesture cross requests in an older one? Headers, same steps — kept as a
    /// control now that request identity is mixed into every row table's ids.
    #[test]
    fn switching_requests_does_not_carry_a_header_cells_undo_history_across() {
        let mut session = crate::session::Session::default();
        let mk = |title: &str, v: &str| {
            let mut e = HurlEntry::default();
            e.method = "GET".into();
            e.url = "https://h/a".into();
            e.title = title.into();
            e.headers = vec![crate::hurl::KvRow {
                key: "X-Thing".into(),
                value: v.into(),
                enabled: true,
                ..Default::default()
            }];
            e
        };
        session.collections[0].entries = vec![mk("First", "alpha"), mk("Second", "bravo")];
        session.collections[0].selected_entry = 0;
        let mut app = GuiApp::for_test(session);
        app.editor_section = EditorSection::Headers;
        let mut h = Harness::new();

        h.click_text(&mut app, "alpha");
        h.frame(&mut app, vec![egui::Event::Text("X".into())], 0.05);
        h.settle(&mut app);
        assert_ne!(
            app.session.collections[0].entries[0].headers[0].value,
            "alpha"
        );

        app.session.collections[0].selected_entry = 1;
        h.frame(&mut app, vec![], 0.05);
        h.click_text(&mut app, "bravo");
        let ctrl = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        h.frame(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: ctrl,
            }],
            0.05,
        );
        h.frame(&mut app, vec![], 0.05);
        assert_eq!(
            app.session.collections[0].entries[1].headers[0].value, "bravo",
            "Ctrl+Z in the second request rewrote its header with the first request's value"
        );
    }
}

/// The completion list on a `[Gen]` expression field.
///
/// The terminal wizard has always offered one; the GUI only had a menu of all
/// thirty-five functions, which is a poor way to find the one whose name you
/// half remember. These drive the field the way a user does -- click into it,
/// type, press a key -- because the whole point is that the list answers the
/// keyboard *before* the text field does.
#[cfg(test)]
mod computed_suggestion_tests {
    use super::*;

    fn app_with_row(name: &str, expr: &str) -> GuiApp {
        app_with_rows(&[(name, expr)])
    }

    fn app_with_rows(rows: &[(&str, &str)]) -> GuiApp {
        let mut session = crate::session::Session::default();
        let mut entry = HurlEntry::default();
        entry.method = "GET".into();
        entry.url = "https://h/a".into();
        entry.title = "Demo".into();
        entry.generators = rows
            .iter()
            .map(|(n, e)| (n.to_string(), e.to_string()))
            .collect();
        session.collections[0].entries = vec![entry];
        session.collections[0].selected_entry = 0;
        let mut app = GuiApp::for_test(session);
        app.editor_section = EditorSection::Computed;
        app
    }

    fn expr(app: &GuiApp) -> String {
        app.session.collections[0].entries[0].generators[0]
            .1
            .clone()
    }

    fn key(k: egui::Key) -> Vec<egui::Event> {
        vec![
            egui::Event::Key {
                key: k,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            },
            egui::Event::Key {
                key: k,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: Default::default(),
            },
        ]
    }

    /// Reuses the undo tests' harness: same context, same frame loop, same
    /// click-on-painted-text.
    use super::computed_cell_undo_tests::Harness;

    /// A caret put in front of what is already there means "build something
    /// around this", whether or not the function *has* to be given an
    /// argument. `timestamp([offset_seconds])` used to throw the word away
    /// because its argument is optional.
    ///
    /// Typed rather than picked out of the browse list by position: the list
    /// is in alphabetical order, so "the row that happens to be first" is not
    /// the function this test is about.
    #[test]
    fn a_function_with_an_optional_argument_still_wraps_what_is_there() {
        let mut app = app_with_row("id", "uuid");
        let mut h = Harness::new();
        h.click_text(&mut app, "uuid");
        h.frame(&mut app, key(egui::Key::Home), 0.05);
        h.frame(&mut app, vec![egui::Event::Text("timestamp".into())], 0.05);
        h.frame(&mut app, vec![], 0.05);
        h.frame(&mut app, key(egui::Key::Enter), 0.05);
        h.frame(&mut app, vec![], 0.05);
        assert_eq!(
            expr(&app),
            "timestamp(uuid)",
            "the word the caret was in front of should have been wrapped, not replaced"
        );
    }

    /// A function that can hold nothing has nowhere to put the word, so it
    /// replaces it.
    #[test]
    fn a_function_that_takes_nothing_replaces_the_word() {
        let mut app = app_with_row("id", "uuid");
        let mut h = Harness::new();
        h.click_text(&mut app, "uuid");
        h.frame(&mut app, key(egui::Key::Home), 0.05);
        h.frame(&mut app, vec![egui::Event::Text("timestamp".into())], 0.05);
        h.frame(&mut app, vec![], 0.05);
        // `timestamp_ms()` is the row under `timestamp([offset_seconds])`.
        h.frame(&mut app, key(egui::Key::ArrowDown), 0.05);
        h.frame(&mut app, key(egui::Key::Enter), 0.05);
        h.frame(&mut app, vec![], 0.05);
        assert_eq!(expr(&app), "timestamp_ms");
    }

    /// The note and the preview describe *the* highlighted row, so pointing at
    /// a row has to highlight it -- a mouse that moved the eye without moving
    /// the highlight left them describing whatever the arrow keys last landed
    /// on.
    #[test]
    fn pointing_at_a_row_describes_that_row() {
        let mut app = app_with_row("digest", "sha");
        let mut h = Harness::new();
        h.click_text(&mut app, "sha");
        h.frame(&mut app, vec![], 0.05);
        h.hover_text(&mut app, "sha512(text)");
        let texts: Vec<String> = h
            .frame(&mut app, vec![], 0.05)
            .into_iter()
            .map(|(t, _)| t)
            .collect();
        let s = crate::i18n::Strings::for_language(&crate::i18n::Language::English);
        assert!(
            texts.iter().any(|t| t == s.gen_description("sha512")),
            "the note still describes the row the keyboard was on: {texts:?}"
        );
        // And Enter takes the row being pointed at, not the one before it.
        h.frame(&mut app, key(egui::Key::Enter), 0.05);
        h.frame(&mut app, vec![], 0.05);
        assert!(expr(&app).starts_with("sha512("), "{:?}", expr(&app));
    }

    /// Whether a row replaces the word or wraps it cannot be guessed, so the
    /// list says which before it is accepted.
    #[test]
    fn the_list_shows_what_the_highlighted_row_would_produce() {
        let mut app = app_with_row("id", "uuid");
        let mut h = Harness::new();
        h.click_text(&mut app, "uuid");
        h.frame(&mut app, key(egui::Key::Home), 0.05);
        h.frame(&mut app, vec![egui::Event::Text("timestamp".into())], 0.05);
        h.frame(&mut app, vec![], 0.05);
        let painted = h.frame(&mut app, vec![], 0.05);
        let texts: Vec<&String> = painted.iter().map(|(t, _)| t).collect();
        assert!(
            texts.iter().any(|t| t.contains("timestamp(uuid)")),
            "no preview of the highlighted row under the list: {texts:?}"
        );
    }

    #[test]
    fn typing_a_prefix_offers_the_functions_that_match() {
        let mut app = app_with_row("digest", "sha");
        let mut h = Harness::new();
        h.click_text(&mut app, "sha");
        let painted = h.frame(&mut app, vec![], 0.05);
        let texts: Vec<&String> = painted.iter().map(|(t, _)| t).collect();
        assert!(
            texts.iter().any(|t| t.contains("sha256(")),
            "no suggestion list under the field: {texts:?}"
        );
        assert!(
            !texts.iter().any(|t| t.contains("uuid")),
            "the list should be filtered by what was typed: {texts:?}"
        );
    }

    #[test]
    fn enter_accepts_the_highlighted_suggestion() {
        let mut app = app_with_row("digest", "sha");
        let mut h = Harness::new();
        h.click_text(&mut app, "sha");
        h.frame(&mut app, key(egui::Key::Enter), 0.05);
        h.frame(&mut app, vec![], 0.05);
        assert!(
            expr(&app).starts_with("sha1("),
            "Enter should have written the first match in, but the field says {:?}",
            expr(&app)
        );
    }

    /// Down moves the highlight, so the second match is reachable without the
    /// mouse.
    #[test]
    fn down_then_enter_takes_the_next_suggestion() {
        let mut app = app_with_row("digest", "sha");
        let mut h = Harness::new();
        h.click_text(&mut app, "sha");
        h.frame(&mut app, key(egui::Key::ArrowDown), 0.05);
        h.frame(&mut app, key(egui::Key::Enter), 0.05);
        h.frame(&mut app, vec![], 0.05);
        assert_ne!(
            expr(&app),
            "sha",
            "the second suggestion was never accepted"
        );
        assert!(
            !expr(&app).starts_with("sha1("),
            "Down should have moved past the first match, got {:?}",
            expr(&app)
        );
    }

    /// Esc means "not for this word", not "never again": another keystroke
    /// brings the list back, or it would be a one-way door out of the feature.
    #[test]
    fn escape_dismisses_the_list_until_the_word_changes() {
        let mut app = app_with_row("digest", "sha");
        let mut h = Harness::new();
        h.click_text(&mut app, "sha");
        // The click lands mid-word; put the caret at the end so the character
        // typed further down extends the word instead of splitting it.
        h.frame(&mut app, key(egui::Key::End), 0.05);
        let before = h.frame(&mut app, vec![], 0.05);
        assert!(
            before.iter().any(|(t, _)| t.contains("sha256(")),
            "the list should have been up before Esc"
        );
        h.frame(&mut app, key(egui::Key::Escape), 0.05);
        let after = h.frame(&mut app, vec![], 0.05);
        assert!(
            !after.iter().any(|(t, _)| t.contains("sha256(")),
            "Esc should have closed the list: {:?}",
            after.iter().map(|(t, _)| t).collect::<Vec<_>>()
        );
        let back = h.frame(&mut app, vec![egui::Event::Text("2".into())], 0.05);
        let back = if back.iter().any(|(t, _)| t.contains("sha256(")) {
            back
        } else {
            h.frame(&mut app, vec![], 0.05)
        };
        assert!(
            back.iter().any(|(t, _)| t.contains("sha256(")),
            "typing another character should offer the list again: {:?}",
            back.iter().map(|(t, _)| t).collect::<Vec<_>>()
        );
    }

    /// An empty cell is a question, not a blank: with nothing typed there is
    /// nothing to filter by, and what the user wants is to be shown what there
    /// is. This is the job the function menu used to do, done by the field.
    #[test]
    fn an_empty_expression_offers_everything() {
        let mut app = app_with_row("nonce", "");
        let mut h = Harness::new();
        // The empty cell paints its hint, which is where it is on screen.
        let hint = app.strings.gui_generated_expr_hint;
        h.click_text(&mut app, hint);
        let painted = h.frame(&mut app, vec![], 0.05);
        let texts: Vec<&String> = painted.iter().map(|(t, _)| t).collect();
        // The popup scrolls, so only its first screenful is painted: what is
        // being asserted is that it is the unfiltered list, not which entries
        // happen to fit.
        let calls = texts
            .iter()
            .filter(|t| t.contains('(') && t.ends_with(')'))
            .count();
        assert!(
            calls >= 5,
            "an empty cell should offer the list to browse: {texts:?}"
        );
    }

    /// Ctrl+Space asks for the list back — after Esc, or over a word that has
    /// already been completed, where nothing else would reopen it.
    #[test]
    fn ctrl_space_asks_for_the_list_again() {
        let mut app = app_with_row("digest", "sha256");
        let mut h = Harness::new();
        h.click_text(&mut app, "sha256");
        h.frame(&mut app, key(egui::Key::Escape), 0.05);
        let quiet = h.frame(&mut app, vec![], 0.05);
        assert!(
            !quiet.iter().any(|(t, _)| t.contains("sha256(text)")),
            "Escape should have put the list away"
        );
        let ctrl = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        h.frame(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Space,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: ctrl,
            }],
            0.05,
        );
        let painted = h.frame(&mut app, vec![], 0.05);
        assert!(
            painted.iter().any(|(t, _)| t.contains("sha256(text)")),
            "Ctrl+Space should have opened the list: {:?}",
            painted.iter().map(|(t, _)| t).collect::<Vec<_>>()
        );
    }

    /// Accepting a call leaves its argument names in place and the first of
    /// them selected, so the next keystroke fills the argument in rather than
    /// landing in an empty pair of brackets that says nothing about what is
    /// wanted.
    #[test]
    fn accepting_a_call_selects_its_first_argument() {
        let mut app = app_with_row("sig", "hmac_sha256");
        let mut h = Harness::new();
        h.click_text(&mut app, "hmac_sha256");
        h.frame(&mut app, key(egui::Key::End), 0.05);
        h.frame(&mut app, key(egui::Key::Enter), 0.05);
        h.frame(&mut app, vec![], 0.05);
        assert_eq!(expr(&app), "hmac_sha256(key, message)");
        h.frame(&mut app, vec![egui::Event::Text("API_SECRET".into())], 0.05);
        h.frame(&mut app, vec![], 0.05);
        assert_eq!(
            expr(&app),
            "hmac_sha256(API_SECRET, message)",
            "typing should have replaced the selected argument name"
        );
    }

    /// Expressions read variables by bare name, so the names in scope belong in
    /// the same list as the functions -- and the rows *below* this one do not,
    /// since a block is evaluated top to bottom.
    #[test]
    fn the_list_offers_the_variables_the_expression_can_read() {
        let mut app = app_with_rows(&[
            ("scope_above", "uuid"),
            ("target", ""),
            ("scope_below", "uuid"),
        ]);
        let mut h = Harness::new();
        let hint = app.strings.gui_generated_expr_hint;
        h.click_text(&mut app, hint);
        h.frame(&mut app, vec![egui::Event::Text("scope".into())], 0.05);
        let painted = h.frame(&mut app, vec![], 0.05);
        // Both names are painted once by their own name cell, so what is being
        // counted is the second painting: the one in the list.
        let count = |name: &str| painted.iter().filter(|(t, _)| t.as_str() == name).count();
        assert_eq!(
            count("scope_above"),
            2,
            "the row above is a variable this one can read: {:?}",
            painted.iter().map(|(t, _)| t).collect::<Vec<_>>()
        );
        assert_eq!(
            count("scope_below"),
            1,
            "a row below cannot be read, so offering it offers a mistake: {:?}",
            painted.iter().map(|(t, _)| t).collect::<Vec<_>>()
        );
    }

    /// Two rows may compute the same thing under different names, which used to
    /// give their *name* cells the same widget id (each is keyed by its
    /// neighbour's text, and the neighbours matched): egui painted a
    /// duplicate-id warning over the table, and the two cells shared a caret.
    #[test]
    fn two_rows_with_the_same_expression_do_not_share_a_cell_id() {
        let mut app = app_with_rows(&[("first", "uuid"), ("second", "uuid")]);
        let mut h = Harness::new();
        let painted = h.frame(&mut app, vec![], 0.05);
        let clash: Vec<&String> = painted
            .iter()
            .map(|(t, _)| t)
            .filter(|t| t.contains("widget ID"))
            .collect();
        assert!(clash.is_empty(), "the two rows collided: {clash:?}");
    }

    /// Typing in front of what is already there is how a call gets built
    /// around it. The word straddling the caret is then `tuuid`, which matches
    /// nothing, so the list went blank exactly when it was wanted: it filters
    /// on what has been *typed*, and the rest is what the call wraps.
    #[test]
    fn typing_in_front_of_an_expression_offers_a_call_to_wrap_it() {
        let mut app = app_with_row("stamp", "uuid");
        let mut h = Harness::new();
        h.click_text(&mut app, "uuid");
        h.frame(&mut app, key(egui::Key::Home), 0.05);
        h.frame(&mut app, vec![egui::Event::Text("base".into())], 0.05);
        let painted = h.frame(&mut app, vec![], 0.05);
        assert!(
            painted.iter().any(|(t, _)| t.contains("base64(")),
            "the typed prefix should filter the list: {:?}",
            painted.iter().map(|(t, _)| t).collect::<Vec<_>>()
        );
        h.frame(&mut app, key(egui::Key::Enter), 0.05);
        h.frame(&mut app, vec![], 0.05);
        assert_eq!(
            expr(&app),
            "base64(uuid)",
            "the expression the caret was in front of is the call's argument"
        );
    }

    /// The same, around a whole call rather than a bare name: the caret in
    /// `b|sha256(x)` is in front of all of it.
    #[test]
    fn wrapping_takes_the_whole_call_the_caret_is_in_front_of() {
        let mut app = app_with_row("stamp", "sha256(body)");
        let mut h = Harness::new();
        h.click_text(&mut app, "sha256(body)");
        h.frame(&mut app, key(egui::Key::Home), 0.05);
        h.frame(&mut app, vec![egui::Event::Text("base64".into())], 0.05);
        h.frame(&mut app, key(egui::Key::Enter), 0.05);
        h.frame(&mut app, vec![], 0.05);
        assert_eq!(expr(&app), "base64(sha256(body))");
    }

    /// An edit undone is not an edit: the pencil marker has to go away again.
    ///
    /// It used to latch -- change an expression, change it back, and the
    /// request still offered to save a file it already matched.
    #[test]
    fn changing_an_expression_back_clears_the_edited_marker() {
        let mut app = app_with_row("nonce", "uuid");
        app.session.collections[0].reset_structure_baseline();
        assert!(
            !app.session.collections[0].entries[0].modified,
            "a request straight off disk is not edited"
        );
        let mut h = Harness::new();
        h.click_text(&mut app, "uuid");
        h.frame(&mut app, key(egui::Key::End), 0.05);
        h.frame(&mut app, vec![egui::Event::Text("4".into())], 0.05);
        h.frame(&mut app, vec![], 0.05);
        assert_eq!(expr(&app), "uuid4");
        assert!(
            app.session.collections[0].entries[0].modified,
            "the edit was never noticed"
        );
        h.frame(&mut app, key(egui::Key::Backspace), 0.05);
        h.frame(&mut app, vec![], 0.05);
        assert_eq!(expr(&app), "uuid");
        assert!(
            !app.session.collections[0].entries[0].modified,
            "the request matches the file again, so the pencil should be gone"
        );
    }

    /// The list follows the caret's word, not the whole cell: an expression is
    /// often a call inside a call, and completing the outer one would throw the
    /// inner one away.
    #[test]
    fn the_list_follows_the_word_the_caret_is_in() {
        let mut app = app_with_row("v", "base64(up");
        let mut h = Harness::new();
        h.click_text(&mut app, "base64(up");
        // The click lands mid-text; End puts the caret in the *inner* word,
        // which is the case the whole rule exists for.
        h.frame(&mut app, key(egui::Key::End), 0.05);
        let painted = h.frame(&mut app, vec![], 0.05);
        let texts: Vec<&String> = painted.iter().map(|(t, _)| t).collect();
        assert!(
            texts.iter().any(|t| t.contains("upper(")),
            "the word under the caret should drive the list: {texts:?}"
        );
    }
}

#[cfg(test)]
mod row_reorder_tests {
    use super::computed_cell_undo_tests::Harness;
    use super::*;

    fn app(section: EditorSection) -> GuiApp {
        let mut session = crate::session::Session::default();
        let mut entry = HurlEntry {
            method: "POST".into(),
            url: "https://example.com".into(),
            title: "Reordering".into(),
            ..Default::default()
        };
        let rows: Vec<KvRow> = (0..3)
            .map(|i| KvRow {
                key: format!("row{i}"),
                value: format!("value{i}"),
                desc: format!("note{i}"),
                enabled: i != 0,
            })
            .collect();
        entry.headers = rows.clone();
        entry.queries = rows.clone();
        entry.cookies = rows.clone();
        entry.options = rows;
        entry.form_fields = (0..3)
            .map(|i| FormField {
                key: format!("field{i}"),
                value: format!("file{i}.txt"),
                kind: FormFieldKind::Base64File,
                base64_prefix: Some(format!("prefix{i}")),
                desc: format!("note{i}"),
                enabled: i != 0,
                ..Default::default()
            })
            .collect();
        entry.asserts = (0..3)
            .map(|i| format!("body contains \"value{i}\""))
            .collect();
        entry.captures = (0..3)
            .map(|i| (format!("capture{i}"), "body".into()))
            .collect();
        entry.generators = (0..3)
            .map(|i| (format!("gen{i}"), format!("\"value{i}\"")))
            .collect();
        entry.set_baseline();
        session.collections[0].entries = vec![entry];
        let mut app = GuiApp::for_test(session);
        app.editor_section = section;
        app
    }

    fn drag(h: &mut Harness, app: &mut GuiApp, from: usize, to: usize, above: bool) {
        let mut placed = Vec::new();
        for _ in 0..3 {
            placed = h.frame(app, vec![], 0.05);
        }
        let handles: Vec<_> = placed
            .iter()
            .filter(|(text, _)| text == super::super::icons::DRAG)
            .map(|(_, rect)| *rect)
            .collect();
        assert_eq!(handles.len(), 3);
        let start = handles[from].center();
        let end = egui::pos2(
            handles[to].center().x,
            if above {
                handles[to].top()
            } else if app.editor_section == EditorSection::Body {
                placed
                    .iter()
                    .filter(|(text, _)| text == app.strings.gui_base64_prefix)
                    .nth(to)
                    .unwrap()
                    .1
                    .bottom()
            } else {
                handles[to].bottom()
            },
        );
        drag_pointer(h, app, start, end);
    }

    fn drag_pointer(h: &mut Harness, app: &mut GuiApp, start: egui::Pos2, end: egui::Pos2) {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        h.frame(app, vec![egui::Event::PointerMoved(start)], 0.05);
        h.frame(app, vec![button(start, true)], 0.05);
        h.frame(app, vec![egui::Event::PointerMoved(end)], 0.05);
        h.frame(app, vec![], 0.05);
        h.frame(app, vec![button(end, false)], 0.05);
    }

    #[test]
    fn dragging_request_rows_moves_whole_rows_and_marks_the_request_edited() {
        for section in [
            EditorSection::Headers,
            EditorSection::Params,
            EditorSection::Cookies,
            EditorSection::Options,
            EditorSection::Body,
            EditorSection::Asserts,
            EditorSection::Captures,
            EditorSection::Computed,
        ] {
            let mut app = app(section);
            let label = section_title(section, &app.strings);
            let original = app.session.collections[0].entries[0].clone();
            let mut h = Harness::new();
            let cell = match section {
                EditorSection::Body => "file2.txt",
                EditorSection::Asserts => "body contains \"value2\"",
                EditorSection::Captures => "capture2",
                EditorSection::Computed => "\"value2\"",
                _ => "value2",
            };
            h.click_text(&mut app, cell);
            let cell_id = h.focused().expect("the cell has focus");
            // Moving the bottom row above the first also exercises multiline
            // form rows: the prefix must travel with its field.
            drag(&mut h, &mut app, 2, 0, true);
            let entry = &app.session.collections[0].entries[0];
            assert!(entry.modified, "section {label} did not register a drop");
            let mut expected = original.clone();
            fn move_last<T>(rows: &mut Vec<T>) {
                let row = rows.pop().unwrap();
                rows.insert(0, row);
            }
            match section {
                EditorSection::Headers => move_last(&mut expected.headers),
                EditorSection::Params => move_last(&mut expected.queries),
                EditorSection::Cookies => move_last(&mut expected.cookies),
                EditorSection::Options => move_last(&mut expected.options),
                EditorSection::Body => move_last(&mut expected.form_fields),
                EditorSection::Asserts => move_last(&mut expected.asserts),
                EditorSection::Captures => move_last(&mut expected.captures),
                EditorSection::Computed => move_last(&mut expected.generators),
                _ => unreachable!(),
            }
            assert_eq!(entry.to_hurl(), expected.to_hurl(), "{label}");
            h.click_text(&mut app, cell);
            assert_eq!(
                h.focused(),
                Some(cell_id),
                "{label}: the cell identity moved"
            );
            // Session persistence and the Hurl serializer both retain the order.
            let saved = app.session.to_persisted();
            let mut restored = crate::session::Session::default();
            restored.apply_persisted(saved);
            assert_eq!(
                restored.collections[0].entries[0].to_hurl(),
                expected.to_hurl()
            );
            drag(&mut h, &mut app, 0, 2, false);
            let restored = &app.session.collections[0].entries[0];
            assert_eq!(restored.to_hurl(), original.to_hurl(), "{label}");
            assert!(!restored.modified);
        }
    }

    #[test]
    fn dropping_in_place_does_not_edit_headers() {
        let mut app = app(EditorSection::Headers);
        let original = app.session.collections[0].entries[0].to_hurl();
        let mut h = Harness::new();
        drag(&mut h, &mut app, 0, 0, true);
        assert_eq!(app.session.collections[0].entries[0].to_hurl(), original);
        assert!(!app.session.collections[0].entries[0].modified);
    }

    #[test]
    fn text_selection_and_dropping_outside_the_table_do_not_reorder() {
        let mut app = app(EditorSection::Headers);
        let original = app.session.collections[0].entries[0].to_hurl();
        let mut h = Harness::new();
        let mut placed = Vec::new();
        for _ in 0..3 {
            placed = h.frame(&mut app, vec![], 0.05);
        }
        let first = placed
            .iter()
            .find(|(t, _)| t == "value0")
            .unwrap()
            .1
            .center();
        let last = placed
            .iter()
            .find(|(t, _)| t == "value2")
            .unwrap()
            .1
            .center();
        drag_pointer(&mut h, &mut app, first, last);
        assert_eq!(app.session.collections[0].entries[0].to_hurl(), original);
        let handle = placed
            .iter()
            .find(|(t, _)| t == super::super::icons::DRAG)
            .unwrap()
            .1
            .center();
        drag_pointer(&mut h, &mut app, handle, egui::pos2(880.0, 650.0));
        assert_eq!(app.session.collections[0].entries[0].to_hurl(), original);
        assert!(!app.session.collections[0].entries[0].modified);
    }
}

/// The `[Asserts]` section is a plain list of rows, so it has to sit at the top
/// of the tab like every other table — and leave "+ Add assert" on screen.
#[cfg(test)]
mod assert_layout_tests {
    use super::computed_cell_undo_tests::Harness;
    use super::*;

    fn app_with_asserts(rows: &[&str]) -> GuiApp {
        let mut session = crate::session::Session::default();
        let mut entry = HurlEntry::default();
        entry.method = "GET".into();
        entry.url = "https://h/a".into();
        entry.title = "Demo".into();
        entry.asserts = rows.iter().map(|r| r.to_string()).collect();
        session.collections[0].entries = vec![entry];
        session.collections[0].selected_entry = 0;
        let mut app = GuiApp::for_test(session);
        app.editor_section = EditorSection::Asserts;
        app
    }

    #[test]
    fn one_assert_keeps_the_add_button_in_view() {
        let mut app = app_with_asserts(&["jsonpath \"$.a\" exists"]);
        let mut h = Harness::new();
        let placed = h.frame(&mut app, vec![], 0.1);
        let st = crate::i18n::Strings::for_language(&crate::i18n::Language::English);
        let row = placed
            .iter()
            .find(|(t, _)| t.starts_with("jsonpath"))
            .expect("the assert row should be painted")
            .1;
        let add = placed
            .iter()
            .find(|(t, _)| t == st.gui_add_assert)
            .expect("the add button should be painted")
            .1;
        let status = placed
            .iter()
            .find(|(t, _)| t == st.gui_expected_status)
            .expect("the status label should be painted")
            .1;
        // A single row used to be centred in the whole tab, which left the
        // button (and everything under it) below the bottom of the window.
        assert!(
            add.min.y - row.max.y < 40.0,
            "the add button should follow the row: row {row:?}, add {add:?}"
        );
        assert!(
            status.max.y < 700.0,
            "the rest of the section should stay on screen: {status:?}"
        );
    }

    #[test]
    fn an_assert_starts_just_after_its_drag_handle() {
        let mut app = app_with_asserts(&["jsonpath \"$.a\" exists"]);
        let mut h = Harness::new();
        let placed = h.frame(&mut app, vec![], 0.1);
        let st = crate::i18n::Strings::for_language(&crate::i18n::Language::English);
        let help = placed
            .iter()
            .find(|(t, _)| t == st.gui_response_assertions)
            .expect("the help line should be painted")
            .1;
        let row = placed
            .iter()
            .find(|(t, _)| t.starts_with("jsonpath"))
            .expect("the assert row should be painted")
            .1;
        // Only the drag handle and the text edit's margin separate them.
        assert!(
            (row.min.x - help.min.x - widgets::ROW_DRAG_SPACE).abs() < 6.0,
            "the assert field should line up with the section: help {help:?}, row {row:?}"
        );
    }
}
