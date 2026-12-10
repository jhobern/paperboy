//! Env-to-env comparison — the `Result` column (build-breakdown phase 11).
//!
//! When a flow loops over environments with a role clause
//! (`FOR TARGET IN ENVS BASELINE("prod"), COMPARISON("staging", …)`), the rows
//! for one logical case (same [row key](super::model::ReportRow::key), which
//! *excludes* the ENVS `TARGET` axis) align across environments. This module is
//! a pure post-processing pass over the produced [`ReportResult`]: it collapses
//! each candidate (comparison) row against its baseline sibling into a single
//! output row that carries a computed `Result` cell describing the diff.
//!
//! It runs entirely off the row model, so both the CSV writer and the TUI grid
//! pick up the `Result` column for free (they both render the same rows).
//!
//! Only *reported fields* are compared — the `[Reports]`/`WITH` fields a request
//! declares (`alias.<field>`). A request with no such fields falls back to its
//! whole `Response`; the noisy intrinsics (`Time`, `HttpStatus`, `Asserts`,
//! `Error`) are surfaced as their own columns and left out of the diff.
//!
//! The `Result` cell for differing rows is a compact single-line JSON object
//! keyed by environment name, showing only fields that differ: the baseline
//! entry has `(baseline)` suffix, the candidate entry carries just its environment
//! name. Field values that parse as JSON are embedded structurally; other values
//! are embedded as JSON strings.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::flow::{EnvClause, FlowNode, ReportFlow, RoleRef};
use super::model::{ReportResult, ReportRow, RowRole};

/// The reserved output column that carries the comparison outcome. Added to the
/// default column order (at the front) only when the flow configures a
/// comparison run; rename it in `columns:` like any column (`Result AS …`).
pub const RESULT_COLUMN: &str = "Result";

/// The reserved column holding a row's [`Trend`](crate::report::model::Trend):
/// how its ground-truth verdict moved relative to the baseline. Inserted by the
/// finalize phase only for a report that has *both* a truth and a comparison —
/// there is nothing to trend against otherwise.
pub const TREND_COLUMN: &str = "Trend";

/// The reserved column holding a row's ground-truth verdict (see
/// [`crate::report::model::Verdict`]), inserted by the run's finalize phase for
/// a report that declares any `TRUTH "…"` column.
///
/// Reserved and English for the same reason [`RESULT_COLUMN`] is: it is report
/// *data* — read by scripts, diffed between runs, sorted in a spreadsheet — and
/// not UI chrome that follows the interface language.
pub const CORRECT_COLUMN: &str = "Correct";

/// `Result` value when the candidate matches the baseline on every compared
/// field. A descriptive phrase (rather than a bare "OK") so a matching row is
/// self-explanatory in an exported CSV/JSON. Kept a plain data constant like
/// its `NO_BASELINE`/`NO_CANDIDATE` siblings — these are report *data* written
/// to shared files, not UI chrome, so they are not translated per UI language.
pub const MATCH: &str = "Comparison matched baseline";
/// Execution failures cannot establish equality, even if both sides produced
/// the same empty cells. The original errors stay on the comparison pair.
pub const FAILED: &str = "Comparison unavailable (execution failed)";
/// `Result` value for a candidate row whose row key has no baseline sibling.
pub const NO_BASELINE: &str = "no baseline";
/// `Result` value for a baseline row whose row key produced no candidate.
pub const NO_CANDIDATE: &str = "no candidate";
/// `Result` value, in a *live* run's projection only, for a candidate row
/// whose baseline hasn't come back yet. Not a difference — the other side is
/// on its way — so the Differences filter leaves it out; a finished report
/// never carries it.
pub const WAITING_BASELINE: &str = "waiting for baseline";
/// `Result` value in a **dry run**: both sides of the comparison are rows that
/// were never sent, so they are identical in the way two blank pages are. A
/// diff of them would report "matched baseline" for every row, which is the
/// one answer a preview must not give.
pub const NOT_RUN: &str = "not run (dry run)";

/// Per-request intrinsic column suffixes. These are excluded from the compared
/// "reported fields": `Time` (and its `TimeSetup`/`TimeWait`/`TimeDownload`
/// parts) always differs, and `HttpStatus`/`Asserts`/`Error`/`Response` already
/// have their own columns. A request with *no* reported fields falls back to
/// comparing its `Response` (see [`comparable_keys`]).
const INTRINSICS: [&str; 8] = [
    "HttpStatus",
    "Time",
    "TimeSetup",
    "TimeWait",
    "TimeDownload",
    "Asserts",
    "Error",
    "Response",
];

/// The baseline/comparison environment roles that drive a comparison run.
pub struct Roles {
    /// Environment names that act as the reference (usually one).
    pub(crate) baseline: HashSet<String>,
    /// Candidate environment names, in clause order (each compared to the
    /// baseline; duplicates removed).
    pub(crate) comparisons: Vec<String>,
    /// Field suffixes from the `BASELINE(…) SHOW(…)` clause.  For each such
    /// field, matching baseline cells (`<alias>.<field>`) are copied into the
    /// candidate row as `baseline.<alias>.<field>` — but only for aliases where
    /// the candidate itself emits that field.  The emit phase reads this too, so
    /// that naming an intrinsic here also keeps it on the rows (see
    /// [`Exec::baseline_show`](super::run)).
    pub(crate) baseline_show: Vec<String>,
}

/// Extract the comparison roles a flow configures, or `None` when it has no
/// `ENVS` role clause with a baseline (a plain `ENVS` list, or no `ENVS` loop at
/// all, produces per-env rows with no diff — unchanged behaviour).
pub fn comparison_roles(flow: &ReportFlow) -> Option<Roles> {
    comparison_roles_with(flow, &HashMap::new(), &HashMap::new())
}

/// As [`comparison_roles`], with the run's parameter values in hand so a role
/// written as `BASELINE("{{TARGET}}")` names the same environment the run
/// actually visited. Without this the collapse would look for a row whose
/// target is the literal `{{TARGET}}` and find nothing — every comparison
/// would come back unmatched.
pub fn comparison_roles_with(
    flow: &ReportFlow,
    params: &HashMap<String, String>,
    resolved: &HashMap<String, Vec<String>>,
) -> Option<Roles> {
    let mut baseline = HashSet::new();
    let mut comparisons = Vec::new();
    let mut baseline_show = Vec::new();
    collect_roles(
        &flow.nodes,
        params,
        resolved,
        &mut baseline,
        &mut comparisons,
        &mut baseline_show,
    );
    if baseline.is_empty() {
        return None;
    }
    Some(Roles {
        baseline,
        comparisons,
        baseline_show,
    })
}

/// Walk the flow tree, unioning every `ENVS BASELINE/COMPARISON` clause's names.
fn collect_roles(
    nodes: &[FlowNode],
    params: &HashMap<String, String>,
    resolved: &HashMap<String, Vec<String>>,
    baseline: &mut HashSet<String>,
    comparisons: &mut Vec<String>,
    baseline_show: &mut Vec<String>,
) {
    // What the run made of the target wins outright. Substituting again here
    // can only see the declared parameters, so a role named through a capture
    // or a prelude assignment would come back as the literal `{{…}}` and match
    // no row at all — and the rows are tagged with the run's answer, not this
    // one. The fallback is for callers with no run behind them (the pre-run
    // skeleton, validation, the TUI's static look at a flow).
    for node in nodes {
        match node {
            FlowNode::ForEnvs { clause, body, .. } => {
                if let EnvClause::Roles {
                    baseline: b,
                    comparisons: c,
                    baseline_show: s,
                } = clause
                {
                    // A role's comparison *target* is its name (a live env) or
                    // its snapshot path (a `FILE(…)`); either way the produced /
                    // injected rows carry that string as their target.
                    // Every answer the run reached, not one: a clause inside a
                    // loop is resolved per iteration and each value names a real
                    // environment whose rows are waiting to be collapsed.
                    let effective = |r: &RoleRef| -> Vec<String> {
                        resolved.get(r.target()).cloned().unwrap_or_else(|| {
                            vec![crate::environment::substitute(r.target(), params)]
                        })
                    };
                    for r in b {
                        baseline.extend(effective(r));
                    }
                    for r in c {
                        for name in effective(r) {
                            if !comparisons.contains(&name) {
                                comparisons.push(name);
                            }
                        }
                    }
                    // Only the names travel here: any `STATISTICS(…)` a field
                    // carries is a *render* hint, collected with the rest of
                    // the flow's column statistics, not part of the copy rule.
                    for field in s {
                        if !baseline_show.contains(&field.field) {
                            baseline_show.push(field.field.clone());
                        }
                    }
                }
                collect_roles(body, params, resolved, baseline, comparisons, baseline_show);
            }
            FlowNode::ForEach { body, .. } | FlowNode::Graph { body, .. } => {
                collect_roles(body, params, resolved, baseline, comparisons, baseline_show)
            }
            _ => {}
        }
    }
}

/// Collapse baseline/candidate rows into one candidate-per-comparison row
/// carrying a `Result` cell, in place. Rows whose target is neither a baseline
/// nor a comparison env (e.g. a top-level `REPORT` outside the ENVS loop) pass
/// through unchanged, ahead of the compared rows.
pub fn apply(result: &mut ReportResult, roles: &Roles) {
    // Surface the reserved column (prominently, at the front) so a directive-free
    // run still shows the diff.
    if !result.column_order.iter().any(|c| c == RESULT_COLUMN) {
        result.column_order.insert(0, RESULT_COLUMN.to_string());
    }

    let excluded = excluded_keys(result);
    let rows = std::mem::take(&mut result.rows);

    // Keyed by comparison as well as by row key. Two independent clauses both
    // drop their own environment axis from the key — that is what lets a
    // baseline and its candidate meet — so their rows collide, and indexing
    // baselines by key alone kept whichever arrived first and measured the
    // other comparison's candidates against a stranger.
    type CmpKey = (Vec<String>, Option<String>);
    let mut baseline_by_key: HashMap<CmpKey, ReportRow> = HashMap::new();
    let mut candidate_by_key_target: HashMap<(CmpKey, String), ReportRow> = HashMap::new();
    let mut key_order: Vec<CmpKey> = Vec::new();
    let mut seen_key: HashSet<CmpKey> = HashSet::new();
    let mut passthrough: Vec<ReportRow> = Vec::new();

    for row in rows {
        let target = row.target.clone();
        // The row's own role wins. A name can hold both roles across a run —
        // rolling pairs make one environment the candidate here and the
        // baseline next time round — so asking a set whether a *name* is "a
        // baseline" has no single answer, and asking it first filed the
        // candidate as a baseline, losing its pair's diff to "no baseline".
        // The set is the fallback for rows with no role recorded: those loaded
        // from a stored snapshot, and any produced before roles were tracked.
        let (is_baseline, is_candidate) = match row.role {
            RowRole::Baseline => (true, false),
            RowRole::Candidate => (false, true),
            // A plain `ENVS` list assigns no roles, so its rows compare against
            // nothing and pass straight through — even when the environment
            // they name is used as a role by some *other* clause in the flow.
            RowRole::Unassigned => (false, false),
            RowRole::Unknown => (
                target
                    .as_deref()
                    .is_some_and(|t| roles.baseline.contains(t)),
                target
                    .as_deref()
                    .is_some_and(|t| roles.comparisons.iter().any(|c| c == t)),
            ),
        };

        let ck = (row.key.clone(), row.comparison.clone());
        if (is_baseline || is_candidate) && seen_key.insert(ck.clone()) {
            key_order.push(ck.clone());
        }

        if is_baseline {
            baseline_by_key.entry(ck).or_insert(row);
        } else if is_candidate {
            let t = target.unwrap_or_default();
            candidate_by_key_target.entry((ck, t)).or_insert(row);
        } else {
            passthrough.push(row);
        }
    }

    let mut out: Vec<ReportRow> = Vec::new();
    out.append(&mut passthrough);

    for key in &key_order {
        // A row restored from a snapshot carries no comparison — it was saved
        // long before this flow was written — so a comparison with no baseline
        // of its own falls back to one that belongs to no comparison. That is
        // the whole point of `BASELINE(FILE(…))`.
        let baseline = baseline_by_key
            .get(key)
            .or_else(|| baseline_by_key.get(&(key.0.clone(), None)));
        let mut emitted = false;
        for comp in &roles.comparisons {
            if let Some(mut cand) = candidate_by_key_target.remove(&(key.clone(), comp.clone())) {
                let verdict = if result.dry_run {
                    NOT_RUN.to_string()
                } else {
                    compute_result(baseline, &cand, &excluded)
                };
                cand.cells.insert(RESULT_COLUMN.to_string(), verdict);
                // Keep the baseline row alive past this collapse when the
                // report scores a ground truth: the `Trend` needs to know
                // whether the baseline's own answer was right, and this is the
                // last point at which that row exists.
                if result.track_baseline
                    && let Some(base) = baseline
                {
                    result.baseline_rows.insert(out.len(), (*base).clone());
                }
                if let Some(base) = baseline
                    && !base.errors.is_empty()
                {
                    result
                        .baseline_errors
                        .insert(out.len(), base.errors.clone());
                }
                // Copy baseline cells for each SHOW field, but only for aliases
                // where the candidate row already emits that field.  This avoids
                // inventing columns for requests that don't report the field at all.
                if let Some(base) = baseline {
                    for field in &roles.baseline_show {
                        for cand_key in cand.cells.keys().cloned().collect::<Vec<_>>() {
                            if let Some((alias, f)) = cand_key.split_once('.')
                                && f == field
                            {
                                let base_col = format!("baseline.{alias}.{field}");
                                if let Some(val) = base.cells.get(&cand_key) {
                                    cand.cells
                                        .entry(base_col.clone())
                                        .or_insert_with(|| val.clone());
                                    result.note_column(&base_col);
                                }
                            }
                        }
                    }
                }
                out.push(cand);
                emitted = true;
            }
        }
        // A baseline with no candidate still emits a row (its own values), flagged.
        if !emitted && let Some(base) = baseline {
            let mut base = base.clone();
            base.cells
                .insert(RESULT_COLUMN.to_string(), NO_CANDIDATE.to_string());
            out.push(base);
        }
    }

    result.rows = out;
}

/// The cell keys a diff must ignore, whatever their names: `IMAGE` columns
/// (whose values are picture sources — typically signed, timestamped URLs that
/// differ on every run) and timing columns (see
/// [`ReportResult::timing_columns`]).
///
/// Both are exclusions of *provenance*, not of name, which is why they are read
/// off the result rather than matched against a list here the way the intrinsics
/// under their own names are in [`comparable_keys`].
pub(super) fn excluded_keys(result: &ReportResult) -> HashSet<String> {
    result
        .column_images
        .keys()
        .chain(&result.timing_columns)
        .cloned()
        .collect()
}

/// Compare `cand` against its `baseline`, returning the `Result` cell: a
/// compact single-line JSON object keyed by environment name (baseline with
/// `(baseline)` suffix, candidate as-is) showing only differing fields. Field
/// values that parse as JSON are embedded structurally; others as JSON strings.
/// Returns [`MATCH`] when all agree, or [`NO_BASELINE`] when there is no baseline.
///
/// `exclude` names cell keys the diff must ignore. `IMAGE` columns go in it:
/// the picture sources such a column holds are typically timestamped or signed
/// URLs that differ on every run, so comparing them would fill the `Result`
/// column with changes that mean nothing while burying the ones that do.
pub(super) fn compute_result(
    baseline: Option<&ReportRow>,
    cand: &ReportRow,
    exclude: &HashSet<String>,
) -> String {
    if !cand.errors.is_empty() || baseline.is_some_and(|base| !base.errors.is_empty()) {
        return FAILED.to_string();
    }
    let Some(base) = baseline else {
        return NO_BASELINE.to_string();
    };

    let mut base_diffs = serde_json::Map::new();
    let mut cand_diffs = serde_json::Map::new();

    for key in comparable_keys(cand, base) {
        if exclude.contains(&key) {
            continue;
        }
        let b = base.cells.get(&key).map(String::as_str).unwrap_or("");
        let c = cand.cells.get(&key).map(String::as_str).unwrap_or("");
        if b != c {
            let label = key.rsplit('.').next().unwrap_or(&key);
            // Try to parse as JSON; if successful, embed structurally, else as string.
            let b_value = serde_json::from_str::<serde_json::Value>(b)
                .unwrap_or_else(|_| serde_json::Value::String(b.to_string()));
            let c_value = serde_json::from_str::<serde_json::Value>(c)
                .unwrap_or_else(|_| serde_json::Value::String(c.to_string()));
            base_diffs.insert(label.to_string(), b_value);
            cand_diffs.insert(label.to_string(), c_value);
        }
    }

    if base_diffs.is_empty() {
        MATCH.to_string()
    } else {
        // Build the outer object with baseline and candidate entries.
        let base_env = base.target.as_deref().unwrap_or("baseline");
        let cand_env = cand.target.as_deref().unwrap_or("comparison");
        let mut result = serde_json::Map::new();
        result.insert(
            format!("{} (baseline)", base_env),
            serde_json::Value::Object(base_diffs),
        );
        result.insert(cand_env.to_string(), serde_json::Value::Object(cand_diffs));
        // Render as compact single-line JSON.
        serde_json::to_string(&serde_json::Value::Object(result))
            .unwrap_or_else(|_| MATCH.to_string())
    }
}

/// The set of cell keys to compare across two rows: every reported field
/// (`alias.<field>` where `<field>` is not an intrinsic), plus the `Response` of
/// any reported request that declared *no* fields (so a field-less `REPORT
/// REQUEST` still contributes its body to the diff). Returned in a stable order
/// so the `Result` summary is deterministic.
pub(super) fn comparable_keys(a: &ReportRow, b: &ReportRow) -> Vec<String> {
    let mut fields: BTreeSet<String> = BTreeSet::new();
    let mut aliases_with_fields: HashSet<String> = HashSet::new();
    let mut responses: BTreeSet<String> = BTreeSet::new();

    for key in a.cells.keys().chain(b.cells.keys()) {
        let Some((alias, field)) = key.split_once('.') else {
            continue; // bare vars (FILE, TARGET, Result) are not compared
        };
        if INTRINSICS.contains(&field) {
            if field == "Response" {
                responses.insert(key.clone());
            }
        } else {
            fields.insert(key.clone());
            aliases_with_fields.insert(alias.to_string());
        }
    }

    let mut out: Vec<String> = fields.into_iter().collect();
    for resp in responses {
        let alias = resp.split_once('.').map(|(a, _)| a).unwrap_or("");
        if !aliases_with_fields.contains(alias) {
            out.push(resp);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::parse_flow;

    fn row(key: &[&str], target: &str, cells: &[(&str, &str)]) -> ReportRow {
        ReportRow {
            errors: Vec::new(),
            role: RowRole::default(),
            cells: cells
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            vars: HashMap::new(),
            key: key.iter().map(|k| k.to_string()).collect(),
            path: Vec::new(),
            comparison: None,
            target: Some(target.to_string()),
        }
    }

    fn roles(baseline: &[&str], comparisons: &[&str]) -> Roles {
        Roles {
            baseline: baseline.iter().map(|s| s.to_string()).collect(),
            comparisons: comparisons.iter().map(|s| s.to_string()).collect(),
            baseline_show: Vec::new(),
        }
    }

    fn roles_show(baseline: &[&str], comparisons: &[&str], show: &[&str]) -> Roles {
        Roles {
            baseline: baseline.iter().map(|s| s.to_string()).collect(),
            comparisons: comparisons.iter().map(|s| s.to_string()).collect(),
            baseline_show: show.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn execution_failures_never_count_as_matching_comparisons() {
        for (base_failed, candidate_failed) in [(true, true), (true, false), (false, true)] {
            let mut base = row(&["image.jpg"], "prod", &[("dfa.result", "")]);
            let mut candidate = row(&["image.jpg"], "staging", &[("dfa.result", "")]);
            let error = "Cache document_session: upload_document: file not found";
            if base_failed {
                base.errors.push(error.into());
            }
            if candidate_failed {
                candidate.errors.push(error.into());
            }
            let mut result = ReportResult {
                rows: vec![base, candidate],
                ..Default::default()
            };
            apply(&mut result, &roles(&["prod"], &["staging"]));
            assert_eq!(result.rows[0].cells[RESULT_COLUMN], FAILED);
            assert_eq!(!result.rows[0].errors.is_empty(), candidate_failed);
            assert_eq!(result.baseline_errors.contains_key(&0), base_failed);
            assert!(crate::report::filter::row_failed(&result, 0));
            assert!(!crate::report::filter::RowFacts::of(&result, 0).differs);
        }
    }

    /// The reported bug: a `WITH` field that aliases the `Time` intrinsic under
    /// a friendlier name (`"Response Time": Time STATISTICS(MEAN, MEDIAN)`)
    /// produced a column whose *name* is not an intrinsic, so it was diffed —
    /// and a time never repeats, so every row of the report read as changed.
    /// The exclusion has to follow where the value came from, not what it is
    /// called.
    #[test]
    fn a_renamed_time_column_is_not_a_difference() {
        let mut result = ReportResult {
            rows: vec![
                row(
                    &["c1"],
                    "prod",
                    &[("f.Response Time", "118"), ("f.overall", "CLEAR")],
                ),
                row(
                    &["c1"],
                    "staging",
                    &[("f.Response Time", "204"), ("f.overall", "CLEAR")],
                ),
            ],
            ..Default::default()
        };
        // Without the provenance record the two times are simply two differing
        // cells, so this is the control: the row reads as changed.
        apply(&mut result, &roles(&["prod"], &["staging"]));
        assert!(
            result.rows[0].cells[RESULT_COLUMN].contains("Response Time"),
            "control: an unrecorded column is compared"
        );

        let mut result = ReportResult {
            rows: vec![
                row(
                    &["c1"],
                    "prod",
                    &[("f.Response Time", "118"), ("f.overall", "CLEAR")],
                ),
                row(
                    &["c1"],
                    "staging",
                    &[("f.Response Time", "204"), ("f.overall", "CLEAR")],
                ),
            ],
            timing_columns: ["f.Response Time".to_string()].into_iter().collect(),
            ..Default::default()
        };
        apply(&mut result, &roles(&["prod"], &["staging"]));
        assert_eq!(
            result.rows[0].cells[RESULT_COLUMN], MATCH,
            "a renamed time is excluded like the intrinsic it came from"
        );

        // …but only that column: a real difference beside it still reports.
        let mut result = ReportResult {
            rows: vec![
                row(
                    &["c1"],
                    "prod",
                    &[("f.Response Time", "118"), ("f.overall", "CLEAR")],
                ),
                row(
                    &["c1"],
                    "staging",
                    &[("f.Response Time", "204"), ("f.overall", "NOT_CLEAR")],
                ),
            ],
            timing_columns: ["f.Response Time".to_string()].into_iter().collect(),
            ..Default::default()
        };
        apply(&mut result, &roles(&["prod"], &["staging"]));
        let verdict = &result.rows[0].cells[RESULT_COLUMN];
        assert!(verdict.contains("overall"), "{verdict}");
        assert!(!verdict.contains("Response Time"), "{verdict}");
    }

    #[test]
    fn roles_extracted_only_when_baseline_present() {
        let plain = parse_flow("FOR T IN ENVS \"au\", \"eu\"\n  REQUEST r\nEND\n").unwrap();
        assert!(comparison_roles(&plain).is_none());

        let cmp = parse_flow(
            "FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\", \"staging2\")\n  REQUEST r\nEND\n",
        )
        .unwrap();
        let r = comparison_roles(&cmp).expect("roles");
        assert!(r.baseline.contains("prod"));
        assert_eq!(r.comparisons, vec!["staging", "staging2"]);
    }

    #[test]
    fn roles_extracted_from_nested_loops() {
        let flow = parse_flow(
            "FOR FILE IN [\"a\"]\n  FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n    REQUEST r\n  END\nEND\n",
        )
        .unwrap();
        let r = comparison_roles(&flow).expect("roles");
        assert!(r.baseline.contains("prod"));
        assert_eq!(r.comparisons, vec!["staging"]);
    }

    /// An `IMAGE` column holds a *picture source* — usually a signed, expiring
    /// URL that differs on every run. Diffing it would report a change on every
    /// row and bury the ones that matter, so it is excluded.
    #[test]
    fn image_columns_are_left_out_of_the_diff() {
        use crate::report::flow::ImageSpec;
        let rows = || {
            vec![
                row(
                    &["a"],
                    "prod",
                    &[
                        ("face.Frame", "https://x/1?sig=aaa"),
                        ("face.overall", "CLEAR"),
                    ],
                ),
                row(
                    &["a"],
                    "staging",
                    &[
                        ("face.Frame", "https://x/2?sig=bbb"),
                        ("face.overall", "CLEAR"),
                    ],
                ),
            ]
        };
        let mut result = ReportResult {
            rows: rows(),
            ..Default::default()
        };
        result
            .column_images
            .insert("face.Frame".to_string(), ImageSpec::default());
        apply(&mut result, &roles(&["prod"], &["staging"]));
        assert_eq!(
            result.rows[0].cells.get(RESULT_COLUMN),
            Some(&MATCH.to_string()),
            "the differing picture source must not count as a change"
        );

        // Without the IMAGE clause the very same values do count — the
        // exclusion is the clause's doing, not a special case for URLs.
        let mut plain = ReportResult {
            rows: rows(),
            ..Default::default()
        };
        apply(&mut plain, &roles(&["prod"], &["staging"]));
        assert_ne!(
            plain.rows[0].cells.get(RESULT_COLUMN),
            Some(&MATCH.to_string())
        );
    }

    #[test]
    fn candidate_merges_with_baseline_and_diffs_fields() {
        let mut result = ReportResult {
            rows: vec![
                row(
                    &["a"],
                    "prod",
                    &[("proc.overall", "CLEAR"), ("proc.HttpStatus", "200")],
                ),
                row(
                    &["a"],
                    "staging",
                    &[("proc.overall", "REVIEW"), ("proc.HttpStatus", "200")],
                ),
            ],
            ..Default::default()
        };
        apply(&mut result, &roles(&["prod"], &["staging"]));

        assert_eq!(result.rows.len(), 1, "baseline consumed, one candidate row");
        let r = &result.rows[0];
        assert_eq!(r.target.as_deref(), Some("staging"));
        assert_eq!(r.cells.get("proc.overall"), Some(&"REVIEW".to_string()));
        // HttpStatus is an intrinsic — not part of the diff, and it matched anyway.
        let result_cell = r.cells.get(RESULT_COLUMN).expect("Result column");
        // Parse the JSON to verify structure.
        let parsed: serde_json::Value = serde_json::from_str(result_cell).expect("valid JSON");
        let obj = parsed.as_object().expect("object");
        assert!(obj.contains_key("prod (baseline)"), "has baseline key");
        assert!(obj.contains_key("staging"), "has candidate key");
        assert_eq!(
            obj["prod (baseline)"]["overall"],
            serde_json::Value::String("CLEAR".to_string())
        );
        assert_eq!(
            obj["staging"]["overall"],
            serde_json::Value::String("REVIEW".to_string())
        );
        assert_eq!(
            result.column_order.first(),
            Some(&RESULT_COLUMN.to_string())
        );
    }

    #[test]
    fn matching_fields_report_ok() {
        let mut result = ReportResult {
            rows: vec![
                row(&["a"], "prod", &[("proc.overall", "CLEAR")]),
                row(&["a"], "staging", &[("proc.overall", "CLEAR")]),
            ],
            ..Default::default()
        };
        apply(&mut result, &roles(&["prod"], &["staging"]));
        assert_eq!(
            result.rows[0].cells.get(RESULT_COLUMN),
            Some(&MATCH.to_string())
        );
    }

    #[test]
    fn candidate_without_baseline_is_flagged() {
        let mut result = ReportResult {
            rows: vec![row(&["a"], "staging", &[("proc.overall", "CLEAR")])],
            ..Default::default()
        };
        apply(&mut result, &roles(&["prod"], &["staging"]));
        assert_eq!(result.rows.len(), 1);
        assert_eq!(
            result.rows[0].cells.get(RESULT_COLUMN),
            Some(&NO_BASELINE.to_string())
        );
    }

    #[test]
    fn baseline_without_candidate_still_emits() {
        let mut result = ReportResult {
            rows: vec![row(&["a"], "prod", &[("proc.overall", "CLEAR")])],
            ..Default::default()
        };
        apply(&mut result, &roles(&["prod"], &["staging"]));
        assert_eq!(result.rows.len(), 1);
        assert_eq!(
            result.rows[0].cells.get(RESULT_COLUMN),
            Some(&NO_CANDIDATE.to_string())
        );
    }

    #[test]
    fn fieldless_request_falls_back_to_response() {
        let mut result = ReportResult {
            rows: vec![
                row(
                    &["a"],
                    "prod",
                    &[("proc.HttpStatus", "200"), ("proc.Response", "{\"x\":1}")],
                ),
                row(
                    &["a"],
                    "staging",
                    &[("proc.HttpStatus", "200"), ("proc.Response", "{\"x\":2}")],
                ),
            ],
            ..Default::default()
        };
        apply(&mut result, &roles(&["prod"], &["staging"]));
        let result_cell = result.rows[0].cells.get(RESULT_COLUMN).expect("Result");
        // Parse the JSON to verify structure: Response values should be embedded as
        // parsed objects (not escaped strings).
        let parsed: serde_json::Value = serde_json::from_str(result_cell).expect("valid JSON");
        let obj = parsed.as_object().expect("object");
        assert_eq!(obj["prod (baseline)"]["Response"]["x"], 1);
        assert_eq!(obj["staging"]["Response"]["x"], 2);
    }

    #[test]
    fn multiple_comparisons_group_by_key() {
        let mut result = ReportResult {
            rows: vec![
                row(&["a"], "prod", &[("proc.v", "1")]),
                row(&["b"], "prod", &[("proc.v", "1")]),
                row(&["a"], "au", &[("proc.v", "1")]),
                row(&["b"], "au", &[("proc.v", "9")]),
                row(&["a"], "eu", &[("proc.v", "2")]),
                row(&["b"], "eu", &[("proc.v", "1")]),
            ],
            ..Default::default()
        };
        apply(&mut result, &roles(&["prod"], &["au", "eu"]));
        // Grouped by key (a then b), comparisons in clause order (au then eu).
        assert_eq!(result.rows.len(), 4);

        // Row 0: key "a", target "au" - should match (both "1").
        assert_eq!(result.rows[0].target.as_deref(), Some("au"));
        assert_eq!(
            result.rows[0].cells.get(RESULT_COLUMN),
            Some(&MATCH.to_string())
        );

        // Row 1: key "a", target "eu" - should differ ("1" → "2").
        assert_eq!(result.rows[1].target.as_deref(), Some("eu"));
        let r1_cell = result.rows[1].cells.get(RESULT_COLUMN).expect("Result");
        let parsed: serde_json::Value = serde_json::from_str(r1_cell).expect("valid JSON");
        assert_eq!(parsed["prod (baseline)"]["v"], serde_json::json!(1));
        assert_eq!(parsed["eu"]["v"], serde_json::json!(2));

        // Row 2: key "b", target "au" - should differ ("1" → "9").
        assert_eq!(result.rows[2].target.as_deref(), Some("au"));
        let r2_cell = result.rows[2].cells.get(RESULT_COLUMN).expect("Result");
        let parsed: serde_json::Value = serde_json::from_str(r2_cell).expect("valid JSON");
        assert_eq!(parsed["prod (baseline)"]["v"], serde_json::json!(1));
        assert_eq!(parsed["au"]["v"], serde_json::json!(9));

        // Row 3: key "b", target "eu" - should match (both "1").
        assert_eq!(result.rows[3].target.as_deref(), Some("eu"));
        assert_eq!(
            result.rows[3].cells.get(RESULT_COLUMN),
            Some(&MATCH.to_string())
        );
    }

    #[test]
    fn result_embeds_json_values_structurally_and_is_single_line() {
        // Baseline and candidate have JSON array values that differ; the Result
        // should embed them as arrays (not escaped strings), and the whole result
        // must be a single line (no newlines).
        let mut result = ReportResult {
            rows: vec![
                row(
                    &["a"],
                    "staging",
                    &[(
                        "proc.Breakdown",
                        "[{\"key\":\"detail_check\",\"value\":\"Pass\"},{\"key\":\"photo_check\",\"value\":\"Fail\"}]",
                    )],
                ),
                row(
                    &["a"],
                    "dev",
                    &[(
                        "proc.Breakdown",
                        "[{\"key\":\"detail_check\",\"value\":\"Pass\"},{\"key\":\"photo_check\",\"value\":\"Pass\"}]",
                    )],
                ),
            ],
            ..Default::default()
        };
        apply(&mut result, &roles(&["staging"], &["dev"]));

        let result_cell = result.rows[0].cells.get(RESULT_COLUMN).expect("Result");

        // 1. Must be a single line (no newlines).
        assert!(!result_cell.contains('\n'), "Result must be single line");

        // 2. Must round-trip via serde_json.
        let parsed: serde_json::Value =
            serde_json::from_str(result_cell).expect("Result must be valid JSON");

        // 3. Values must be embedded structurally (arrays, not escaped strings).
        let obj = parsed.as_object().expect("Result is an object");
        let baseline_obj = obj["staging (baseline)"]
            .as_object()
            .expect("baseline is object");
        let dev_obj = obj["dev"].as_object().expect("dev is object");

        let baseline_breakdown = baseline_obj["Breakdown"]
            .as_array()
            .expect("baseline Breakdown is array");
        let dev_breakdown = dev_obj["Breakdown"]
            .as_array()
            .expect("dev Breakdown is array");

        assert_eq!(baseline_breakdown.len(), 2);
        assert_eq!(dev_breakdown.len(), 2);

        // Verify the nested structure of the arrays.
        assert_eq!(baseline_breakdown[0]["key"], "detail_check");
        assert_eq!(baseline_breakdown[0]["value"], "Pass");
        assert_eq!(baseline_breakdown[1]["key"], "photo_check");
        assert_eq!(baseline_breakdown[1]["value"], "Fail");

        assert_eq!(dev_breakdown[0]["key"], "detail_check");
        assert_eq!(dev_breakdown[0]["value"], "Pass");
        assert_eq!(dev_breakdown[1]["key"], "photo_check");
        assert_eq!(dev_breakdown[1]["value"], "Pass");

        // 4. Exact single-line string for this small case (verifies ordering).
        let expected = "{\"staging (baseline)\":{\"Breakdown\":[{\"key\":\"detail_check\",\"value\":\"Pass\"},{\"key\":\"photo_check\",\"value\":\"Fail\"}]},\"dev\":{\"Breakdown\":[{\"key\":\"detail_check\",\"value\":\"Pass\"},{\"key\":\"photo_check\",\"value\":\"Pass\"}]}}";
        assert_eq!(result_cell, expected);
    }

    #[test]
    fn baseline_show_copies_matching_alias_cells() {
        // proc.Time exists on both baseline and candidate → baseline.proc.Time added.
        // aux has no Time on the candidate → no baseline.aux.Time added.
        let mut result = ReportResult {
            rows: vec![
                row(
                    &["a"],
                    "prod",
                    &[
                        ("proc.Time", "100ms"),
                        ("aux.Time", "50ms"),
                        ("proc.overall", "CLEAR"),
                    ],
                ),
                row(
                    &["a"],
                    "staging",
                    // candidate has proc.Time but no aux.Time
                    &[("proc.Time", "120ms"), ("proc.overall", "CLEAR")],
                ),
            ],
            ..Default::default()
        };
        apply(&mut result, &roles_show(&["prod"], &["staging"], &["Time"]));

        assert_eq!(result.rows.len(), 1);
        let r = &result.rows[0];
        // baseline.proc.Time copied because candidate emits proc.Time
        assert_eq!(
            r.cells.get("baseline.proc.Time"),
            Some(&"100ms".to_string())
        );
        // baseline.aux.Time NOT added because candidate has no aux.Time
        assert!(!r.cells.contains_key("baseline.aux.Time"));
        // The new column is registered in column_order
        assert!(
            result
                .column_order
                .contains(&"baseline.proc.Time".to_string())
        );
    }

    #[test]
    fn baseline_show_extracted_from_flow() {
        let flow = parse_flow(
            "FOR T IN ENVS BASELINE(\"prod\") SHOW(Time), COMPARISON(\"staging\")\n  REQUEST r\nEND\n",
        )
        .unwrap();
        let r = comparison_roles(&flow).expect("roles");
        assert!(r.baseline.contains("prod"));
        assert_eq!(r.comparisons, vec!["staging"]);
        assert_eq!(r.baseline_show, vec!["Time"]);
    }
}
