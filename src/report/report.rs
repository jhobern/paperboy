//! The front-end-agnostic runtime [`Report`]: an in-memory `.trail` document
//! (a display name, its PaperTrail source text, and file provenance) plus
//! local load/save. It deliberately mirrors [`crate::collection::Collection`]
//! so the TUI (and a future GUI) can treat a report tab like a collection tab.
//!
//! The **source of truth is the raw text** (the raw-text editor edits it
//! directly); the parsed [`ReportFlow`] is derived on demand via [`Report::flow`].
//! This keeps editing cheap and matches how `.trail` files round-trip through
//! [`super::parser::parse_flow`] / [`ReportFlow::to_text`].

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::git_remote::GitOrigin;

use super::flow::ReportFlow;
use super::parser::{ParseError, parse_flow};

/// The default body inserted into a brand-new scratch report — a minimal,
/// self-documenting skeleton the user can edit. Kept intentionally tiny; the
/// `collection:` line is left blank so validation prompts the user to BIND one.
pub const SCRATCH_TEMPLATE: &str = "\
# collection:
# output: csv

";

static NEXT_REPORT_ID: AtomicU64 = AtomicU64::new(1);

/// A process-unique id for a report (tab identity; not persisted).
pub fn next_report_id() -> u64 {
    NEXT_REPORT_ID.fetch_add(1, Ordering::Relaxed)
}

/// An in-memory `.trail` document.
#[derive(Debug, Clone)]
pub struct Report {
    /// Process-unique identity (mirrors `Collection::id`).
    pub id: u64,
    /// Display name (tab title), derived from the header `name:` directive or
    /// the file stem/fallback and refreshed when source changes.
    pub name: String,
    /// Name to recover when an edited `name:` directive is removed and no
    /// local path supplies a file stem.
    pub(crate) fallback_name: String,
    /// The `.trail` source (comment header + flow body) — the editing source of
    /// truth. Parsed on demand via [`Self::flow`].
    pub text: String,
    /// Last loaded or explicitly saved source. `None` means a legacy session
    /// did not retain it; a new report starts against an empty document.
    pub baseline: Option<String>,
    /// Local file path this report was last loaded from / saved to, if any.
    /// `None` for an unsaved scratch report.
    pub path: Option<PathBuf>,
    /// Git provenance, if the report was loaded from / saved to a remote.
    pub git_origin: Option<GitOrigin>,
    /// Whether `text` differs from the last loaded or saved source.
    pub dirty: bool,
}

impl Report {
    /// The key this report's last-used parameter values are remembered under.
    ///
    /// Its file path when it has one, otherwise where it came from in git, and
    /// only failing both its name — a scratch report has no identity beyond
    /// what it is called, and remembering values under a name shared with a
    /// later scratch report is a far smaller surprise than losing them on
    /// every restart.
    ///
    /// Deliberately *not* the report's `id`, which is process-unique and so
    /// would forget everything the moment the app closed.
    pub fn param_key(&self) -> String {
        if let Some(p) = &self.path {
            return p.to_string_lossy().into_owned();
        }
        if let Some(g) = &self.git_origin {
            return format!("git:{}#{}@{}", g.repo_url, g.path, g.ref_name);
        }
        format!("name:{}", self.name)
    }

    /// A brand-new, unsaved scratch report with the starter [`SCRATCH_TEMPLATE`].
    pub fn scratch(name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            id: next_report_id(),
            fallback_name: name.clone(),
            name,
            text: SCRATCH_TEMPLATE.to_string(),
            baseline: Some(String::new()),
            path: None,
            git_origin: None,
            dirty: true,
        }
    }

    /// Build a report from already-loaded source text, deriving its display name
    /// from the header `name:` directive, else `fallback_name`.
    pub fn from_text(fallback_name: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let fallback_name = fallback_name.into();
        let name = header_name(&text).unwrap_or_else(|| fallback_name.clone());
        Self {
            id: next_report_id(),
            name,
            fallback_name,
            baseline: Some(text.clone()),
            text,
            path: None,
            git_origin: None,
            dirty: false,
        }
    }

    /// Parse the current source into a [`ReportFlow`] (used for validation,
    /// dry-run expansion, and running). Errors are surfaced to the user.
    pub fn flow(&self) -> Result<ReportFlow, ParseError> {
        let mut flow = parse_flow(&self.text)?;
        flow.source_path = self.path.clone();
        Ok(flow)
    }

    /// The bound collection reference from the header `collection:` directive, if
    /// any. Empty/absent → `None` (validation reports it as unbound). Parsing is
    /// tolerant: a malformed body still yields whatever header directives parsed.
    pub fn collection_ref(&self) -> Option<String> {
        header_directive(&self.text, "collection").filter(|v| !v.is_empty())
    }

    /// The `environment:` header directive value (trimmed, non-empty), if
    /// present — the single environment a plain run uses as its base variable
    /// layer. Read without a full parse so it's available even when the body has
    /// syntax errors (mirrors [`Self::collection_ref`]).
    pub fn environment_ref(&self) -> Option<String> {
        header_directive(&self.text, "environment").filter(|v| !v.is_empty())
    }

    /// Replace the source text, recomputing dirty state and refreshing the
    /// display name from the (possibly changed) header `name:` directive.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.name = header_name(&self.text).unwrap_or_else(|| {
            self.path
                .as_deref()
                .and_then(Path::file_stem)
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| self.fallback_name.clone())
        });
        self.dirty = self.baseline.as_deref() != Some(self.text.as_str());
    }

    /// Record a successful save of the current source.
    pub fn mark_saved(&mut self) {
        self.mark_saved_text(self.text.clone());
    }

    /// Record the source actually sent by an asynchronous save. Edits made
    /// while it was in flight remain dirty rather than becoming the baseline.
    pub fn mark_saved_text(&mut self, text: impl Into<String>) {
        self.baseline = Some(text.into());
        self.dirty = self.baseline.as_deref() != Some(self.text.as_str());
    }

    /// Load a `.trail` from a local file. The display name comes from the header
    /// `name:` directive, else the file stem.
    pub fn load_local(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let fallback = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "report".into());
        let name = header_name(&text).unwrap_or_else(|| fallback.clone());
        Ok(Self {
            id: next_report_id(),
            name,
            fallback_name: fallback,
            baseline: Some(text.clone()),
            text,
            path: Some(path.to_path_buf()),
            git_origin: None,
            dirty: false,
        })
    }

    /// Save the source to a local file, recording it as the report's path and
    /// clearing the dirty flag.
    pub fn save_local(&mut self, path: impl AsRef<Path>) -> Result<(), String> {
        let path = path.as_ref();
        std::fs::write(path, &self.text).map_err(|e| format!("{}: {e}", path.display()))?;
        self.path = Some(path.to_path_buf());
        self.mark_saved();
        Ok(())
    }
}

/// The `name:` header directive value (trimmed, non-empty), if present.
fn header_name(text: &str) -> Option<String> {
    header_directive(text, "name").filter(|v| !v.is_empty())
}

/// The placeholder a report name may carry to stamp each written output file
/// with the moment it was produced (so repeated runs don't overwrite one
/// another): `report_{time}` → `report_2026-07-26-204500`.
pub const OUTPUT_TIME_TOKEN: &str = "{time}";

/// Whether `name` carries an output placeholder (currently just
/// [`OUTPUT_TIME_TOKEN`]). When it does, the *expanded* name drives the export
/// filename even for a saved report whose own file name would otherwise be used
/// — that's the whole point of the token (a distinct file per run).
pub fn name_has_output_token(name: &str) -> bool {
    name.contains(OUTPUT_TIME_TOKEN)
}

/// Expand output-name placeholders in a report name for a file about to be
/// written. Currently the single `{time}` token, replaced with the **local**
/// timestamp `YYYY-MM-DD-HHMMSS` captured at the moment of the call, so a name
/// like `report_{time}` yields a distinct file each run. All other text is left
/// untouched. Only ever applied when deriving an output path — the report's
/// source and display name keep the literal template.
pub fn expand_output_tokens(name: &str) -> String {
    if !name.contains(OUTPUT_TIME_TOKEN) {
        return name.to_string();
    }
    let stamp = chrono::Local::now().format("%Y-%m-%d-%H%M%S").to_string();
    name.replace(OUTPUT_TIME_TOKEN, &stamp)
}

/// Scan the comment header for a `# key: value` directive, without a full parse
/// (so a body with syntax errors still yields its header). Only scans the
/// leading run of comment/blank lines — the header ends at the first statement,
/// matching [`super::parser`].
fn header_directive(text: &str, key: &str) -> Option<String> {
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let Some(rest) = line.strip_prefix('#') else {
            // First non-comment, non-blank line — the header is over.
            break;
        };
        if let Some((k, v)) = rest.split_once(':')
            && k.trim().eq_ignore_ascii_case(key)
        {
            return Some(v.trim().to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_is_unsaved_and_uses_the_template() {
        let r = Report::scratch("Untitled");
        assert_eq!(r.name, "Untitled");
        assert!(r.path.is_none());
        assert!(r.dirty);
        assert_eq!(r.baseline.as_deref(), Some(""));
        assert!(r.text.contains("# collection:"));
        // An empty `collection:` is treated as unbound.
        assert_eq!(r.collection_ref(), None);
    }

    #[test]
    fn name_and_collection_come_from_the_header() {
        let text = "# name: Nightly Smoke\n# collection: ./smoke.hurl\n\nREQUEST Oauth\n";
        let r = Report::from_text("fallback", text);
        assert_eq!(r.name, "Nightly Smoke");
        assert_eq!(r.collection_ref(), Some("./smoke.hurl".to_string()));
    }

    #[test]
    fn from_text_falls_back_when_no_name_directive() {
        let r = Report::from_text("fallback", "# collection: c.hurl\nREQUEST x\n");
        assert_eq!(r.name, "fallback");
    }

    #[test]
    fn flow_provenance_does_not_change_text_or_ast_equality() {
        let mut report = Report::from_text("cache", "CACHE c\nPERSIST(id)\nid=ok\nEND\n");
        let unsaved = report.flow().unwrap();
        assert!(unsaved.source_path.is_none());
        report.path = Some(std::path::PathBuf::from("saved.trail"));
        let saved = report.flow().unwrap();
        assert_eq!(saved.source_path, report.path);
        assert_eq!(saved, unsaved);
        assert_eq!(saved.to_text(), unsaved.to_text());
    }

    #[test]
    fn header_is_readable_even_with_a_malformed_body() {
        // A body that won't parse must still yield the header directives.
        let text = "# collection: c.hurl\nFOR X IN\n";
        let r = Report::from_text("fallback", text);
        assert!(r.flow().is_err(), "body is intentionally malformed");
        assert_eq!(r.collection_ref(), Some("c.hurl".to_string()));
    }

    #[test]
    fn set_text_marks_dirty_and_refreshes_name() {
        let mut r = Report::scratch("Untitled");
        r.set_text("# name: Renamed\n# collection: c.hurl\nREQUEST x\n");
        assert!(r.dirty);
        assert_eq!(r.name, "Renamed");
    }

    #[test]
    fn editing_back_to_report_baseline_is_clean() {
        let mut r = Report::from_text("report", "REQUEST original\n");
        r.set_text("REQUEST changed\n");
        assert!(r.dirty);
        r.set_text("REQUEST original\n");
        assert!(!r.dirty);
    }

    #[test]
    fn reverting_report_name_directive_restores_original_fallback_or_file_stem() {
        for path in [None, Some(PathBuf::from("reports/on-disk.trail"))] {
            let mut report = Report::from_text("original", "REQUEST original\n");
            report.path = path;
            report.set_text("# name: Renamed\nREQUEST original\n");
            assert_eq!(report.name, "Renamed");
            report.set_text(report.baseline.clone().unwrap());
            assert_eq!(
                report.name,
                if report.path.is_some() {
                    "on-disk"
                } else {
                    "original"
                }
            );
            assert!(!report.dirty);
        }
        let mut scratch = Report::scratch("Untitled");
        scratch.set_text("# name: Renamed\n");
        scratch.set_text("");
        assert_eq!(scratch.name, "Untitled");
    }

    #[test]
    fn report_save_snapshot_preserves_later_edits() {
        let mut r = Report::from_text("report", "REQUEST original\n");
        r.set_text("REQUEST saved\n");
        let sent = r.text.clone();
        r.set_text("REQUEST newer\n");
        r.mark_saved_text(sent);
        assert_eq!(r.baseline.as_deref(), Some("REQUEST saved\n"));
        assert!(r.dirty);
        r.set_text("REQUEST saved\n");
        assert!(!r.dirty);
    }

    #[test]
    fn failed_report_save_preserves_baseline_and_provenance() {
        let mut r = Report::from_text("report", "REQUEST original\n");
        r.path = Some(PathBuf::from("original.trail"));
        r.set_text("REQUEST changed\n");
        let missing = PathBuf::from(format!("missing-report-{}", uuid::Uuid::new_v4()));
        assert!(r.save_local(missing.join("report.trail")).is_err());
        assert_eq!(r.baseline.as_deref(), Some("REQUEST original\n"));
        assert_eq!(r.path, Some(PathBuf::from("original.trail")));
        assert!(r.dirty);
    }

    #[test]
    fn local_save_then_load_round_trips() {
        let dir = PathBuf::from(format!("target/pb-report-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("nightly.trail");

        let mut r = Report::from_text("nightly", "# name: N\n# collection: c.hurl\nREQUEST x\n");
        r.set_text("# name: N\n# collection: c.hurl\nREQUEST changed\n");
        r.save_local(&path).unwrap();
        assert!(!r.dirty, "save clears the dirty flag");
        assert_eq!(r.baseline.as_ref(), Some(&r.text));
        assert_eq!(r.path.as_deref(), Some(path.as_path()));

        let loaded = Report::load_local(&path).unwrap();
        assert_eq!(loaded.name, "N");
        assert_eq!(loaded.text, r.text);
        assert_eq!(loaded.path.as_deref(), Some(path.as_path()));
        assert!(!loaded.dirty);
        assert_eq!(loaded.baseline.as_ref(), Some(&r.text));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_local_derives_name_from_file_stem_without_name_directive() {
        let dir = PathBuf::from(format!("target/pb-report-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("my-report.trail");
        std::fs::write(&path, "# collection: c.hurl\nREQUEST x\n").unwrap();

        let loaded = Report::load_local(&path).unwrap();
        assert_eq!(loaded.name, "my-report");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn output_token_detection_and_expansion() {
        assert!(name_has_output_token("report_{time}"));
        assert!(!name_has_output_token("report"));

        // A name without the token is returned verbatim.
        assert_eq!(expand_output_tokens("nightly"), "nightly");

        // `{time}` expands to a local YYYY-MM-DD-HHMMSS stamp.
        let out = expand_output_tokens("report_{time}");
        assert!(!out.contains("{time}"), "the token must be replaced: {out}");
        let stamp = out.strip_prefix("report_").expect("prefix preserved");
        // Shape check: 4-2-2-6 digits joined by dashes (date-date-time).
        let parts: Vec<&str> = stamp.split('-').collect();
        assert_eq!(parts.len(), 4, "expected YYYY-MM-DD-HHMMSS, got {stamp}");
        assert_eq!(parts[0].len(), 4);
        assert_eq!(parts[1].len(), 2);
        assert_eq!(parts[2].len(), 2);
        assert_eq!(parts[3].len(), 6);
        assert!(
            parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit())),
            "all stamp segments must be digits: {stamp}"
        );
    }
}
