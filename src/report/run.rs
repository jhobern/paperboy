//! The PaperTrail interpreter: walk a [`ReportFlow`] and produce a
//! [`ReportResult`] (the wide row model in [`super::model`]).
//!
//! # Design
//!
//! The interpreter is **front-end agnostic** and, crucially, **runner
//! agnostic**: every actual HTTP send goes through the [`EntryRunner`] trait so
//! the whole engine is unit-testable without a network (tests inject a fake
//! runner that returns canned responses). The production implementation
//! ([`LiveRunner`]) wraps [`crate::request::run_resolved_entry`], the exact
//! single-request pipeline the TUI uses, so a report request is sent
//! identically to a hand-run one.
//!
//! # Rows
//!
//! The output is *wide*: a **row** is one innermost-loop iteration (or the one
//! row of a loop-free flow). Each `REPORT` statement contributes namespaced
//! cells to the current row(s); a `REPORT` at an outer level (e.g. before a
//! loop) is evaluated once and **broadcast** into every row the block produces.
//! [`Exec::exec_block`] implements this by accumulating this-level cells and
//! merging them into the rows returned by any nested loops (or emitting a single
//! row when the block has no loop).
//!
//! # Report fields are evaluated natively, not as captures
//!
//! `[Reports]`/`WITH` fields look like `[Captures]` (`name: <hurl query>`) but
//! are **not** run as captures. Hurl captures are all-or-nothing: a single
//! query that matches nothing aborts the entry and discards *every* capture
//! (verified against `hurl` 8.0.1), which would both break capture chaining and
//! violate the "always emit a row, show a no-match marker" contract. Hurl also
//! does not expose its query evaluator publicly. So report fields are evaluated
//! *tolerantly* against the response we already have (see [`eval_field`]): a
//! non-match yields `None` (rendered as `PRELUDE_NO_MATCH_MARKER`) and never
//! affects the request's real captures. The supported query subset covers the
//! practical report cases (`status`, `header`, `body`, `jsonpath`, `regex`),
//! including successive `jsonpath` operations on JSON-encoded strings;
//! other Hurl filters remain unsupported.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use crate::environment::substitute;
use crate::hurl::HurlEntry;
use crate::hurl::{EntryOutcome, RunOutput};

use super::compare::{CORRECT_COLUMN, RESULT_COLUMN, TREND_COLUMN};
use super::flow::{
    Binder, Element, EnvClause, FlowNode, OverrideTarget, ParallelSpec, Pattern, Producer,
    ReportFlow, ReportStmt, ResponseFmt, RoleBinding, RoleRef, ShowField, UsingItem, WithItem,
};
use super::model::{ReportResult, ReportRow, RowRole, Trend, Verdict};
use super::producers::{self, ProducerItem};

#[cfg(test)]
#[path = "cache_tests.rs"]
mod cache_tests;

/// Engine defaults for the `PRELUDE_*` settings (overridable per flow/scope by a
/// `PRELUDE_*=…` assignment).
const DEFAULT_NO_MATCH: &str = "";
/// Default `PARALLEL` worker cap when a bare `PARALLEL` loop doesn't set one and
/// `PRELUDE_MAX_PARALLEL` is unset.
const DEFAULT_MAX_PARALLEL: usize = 8;

/// Abstraction over "send one resolved request and get its outcome", so the
/// interpreter can run against a fake in tests and the real pipeline in
/// production. Must be `Sync` so parallel loop workers (Phase 7.5) can share one
/// runner across threads.
pub trait EntryRunner: Sync {
    /// Send `base` with `vars` substituted, returning the raw run output. The
    /// interpreter only ever passes single-entry `base`s, so `entries` holds one
    /// [`EntryOutcome`] on success.
    fn run(&self, base: &HurlEntry, vars: &HashMap<String, String>) -> RunOutput;

    /// Whether this runner sends nothing over the network. A dry run answers
    /// `true`, which also suppresses the convenience fetch an `IMAGE` column
    /// does for an `http(s)` value — a "no requests sent" run that quietly made
    /// a hundred GETs would be lying. Local paths and `data:` URIs still
    /// resolve, so a dry run of a file-driven image report still shows its
    /// pictures.
    fn offline(&self) -> bool {
        false
    }

    /// Offline dependency discovery visits both conditional arms, unlike a
    /// dry-run row preview. These names cannot be known without live execution.
    fn dependency_probe(&self) -> Option<&std::collections::HashSet<String>> {
        None
    }

    /// File references are fingerprinted by the durable headless planner using
    /// the same root that will be used when the request is actually sent.
    fn input_root(&self) -> Option<&std::path::Path> {
        None
    }

    fn cancelled(&self) -> bool {
        false
    }
}

/// Production [`EntryRunner`]: routes each send through
/// [`crate::request::run_resolved_entry`] (base64 expansion → form-file staging
/// → content-length → `to_hurl` → `run_hurl`), rooted at `file_root` (the bound
/// collection's directory) so relative form-file paths resolve as expected.
pub struct LiveRunner {
    pub file_root: Option<PathBuf>,
}

impl EntryRunner for LiveRunner {
    fn input_root(&self) -> Option<&std::path::Path> {
        self.file_root.as_deref()
    }
    fn run(&self, base: &HurlEntry, vars: &HashMap<String, String>) -> RunOutput {
        crate::request::run_resolved_entry(base, vars, self.file_root.as_deref(), &[])
    }
}

/// A no-op [`EntryRunner`] for **dry runs**: it sends nothing and returns a
/// benign empty response for every request. Feeding it to [`run_flow`] exercises
/// the whole interpreter — producer expansion, loop nesting/products, ZIP/tuple
/// pairing, scoping and request-name resolution — so the caller learns the
/// projected row count, the resolved per-iteration variable bindings and any
/// producer/resolution problems, all without firing a single HTTP request.
pub struct DryRunner;

impl EntryRunner for DryRunner {
    fn offline(&self) -> bool {
        true
    }

    fn run(&self, base: &HurlEntry, _vars: &HashMap<String, String>) -> RunOutput {
        RunOutput {
            generated: Default::default(),
            entries: vec![EntryOutcome {
                entry_index: 0,
                superseded: false,
                method: base.method.clone(),
                url: base.url.clone(),
                status: 0,
                status_text: String::new(),
                headers: Vec::new(),
                body: String::new(),
                raw_body: String::new(),
                asserts: Vec::new(),
                captures: Vec::new(),
                duration_ms: 0,
                setup_ms: 0,
                wait_ms: 0,
                download_ms: 0,
                ok: true,
                error: None,
            }],
            error: None,
        }
    }
}

/// A row-lifecycle event delivered to a [`RowSink`] as a run progresses, so a
/// front-end can reflect each row's state (scheduled → running → finished) in a
/// pre-built grid. Both variants identify the target row by its structural
/// [`ReportRow::path`], which is stable and unique even under out-of-order
/// `PARALLEL` execution.
pub enum RowEvent<'r> {
    /// A leaf block (one with no nested loop, so it emits exactly one row) has
    /// begun running its requests. Fired once, carrying the row's `path`,
    /// *before* any of that row's requests are sent — the signal a front-end
    /// uses to mark the slot "running" while its (possibly slow) requests are in
    /// flight. Under `PARALLEL`, several rows can be running at once.
    Started(&'r [(usize, usize)]),
    /// A row has finished and is fully built (before any outer-scope broadcast
    /// cells or the final comparison/baseline collapse are applied); carries the
    /// row so the front-end can fill and un-grey its slot.
    Completed {
        row: &'r ReportRow,
        /// The run errors raised while this row was being produced — the same
        /// strings that end up in [`ReportResult::errors`], narrowed to the ones
        /// this row is responsible for.
        ///
        /// Carried on the event because the result-level list is flat: it says
        /// *that* something failed but not *which slot* to paint red, and a
        /// streaming front-end has no other way to tell a finished row from a
        /// finished-and-broken one until the whole run is over. Empty is the
        /// row's verdict of "clean", not "unknown" — a row is only announced
        /// once everything that could fail for it has run.
        errors: &'r [String],
    },
}

/// A per-row streaming hook: called with a [`RowEvent`] as each row starts and
/// completes, so a front-end can fill a pre-built grid live as a long run
/// progresses (matched by [`ReportRow::path`], which is stable and unique)
/// instead of waiting for the whole run. Must be `Sync` — `PARALLEL` loop
/// workers call it from several threads at once (so a `mpsc::Sender` sink needs
/// a `Mutex`), and events may arrive out of iteration order under `PARALLEL`
/// (the `path` still identifies the target row).
pub type RowSink<'a> = dyn Fn(RowEvent) + Sync + 'a;

/// The lexical execution scope responsible for an inherited diagnostic.
pub type ScopedError = (Vec<(usize, usize)>, String);

/// A cooperative stop switch for a run in progress: flip it and the flow stops
/// *starting* work, without abandoning what is already under way.
///
/// The contract is deliberately narrow, because the two obvious alternatives
/// are both worse. Cancelling at the *runner* (the TUI's `CancellableRunner`,
/// which fails every later request outright) also cancels the `CLEANUP`
/// requests — the sessions and locks a report is obliged to release — and
/// leaves the rows that never ran present-but-failed, blaming the API for a
/// stop the user asked for. Cancelling mid-row would emit half-filled rows.
///
/// Ordinarily this flag is read where a *new* unit of work would be claimed (see
/// [`Exec::run_iterations`]): a loop iteration already running finishes its
/// requests and emits its row whole, every block still returns normally, and
/// `run_cleanups` therefore runs on its ordinary path. What a stopped run
/// leaves is a report with fewer rows, each of them complete and honest.
/// Conditional bodies may also stop between statements. Such a row is left
/// unfinished and emits no completion; saved resume must replay it.
#[derive(Debug, Default)]
pub struct Cancel(AtomicBool);

impl Cancel {
    pub fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    /// Ask the run to stop claiming new work. Idempotent, and safe to call from
    /// any thread (a signal handler, a stdin watcher).
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Whether a stop has been asked for.
    pub fn stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// The immutable context a flow runs against: the bound collection's entries,
/// the base variable layer (global + pinned env, resolved once), any named
/// environments an `ENVS` loop may select, the report file's directory (for
/// resolving relative producer paths), and the runner.
#[derive(Clone)]
pub struct RunContext<'a> {
    /// The *primary* collection's entries, resolved by title (see
    /// [`resolve_title`]).
    pub entries: &'a [HurlEntry],
    /// Aliased helper collections declared by extra `# collection: … AS x`
    /// directives. Their requests are addressed `alias/name` (see
    /// [`resolve_qualified`]) so a report can call a request that deliberately
    /// isn't part of the API collection under test.
    pub helpers: &'a [HelperCollection],
    /// Global + pinned environment variables, already merged (pinned wins). The
    /// lowest layer of the variable precedence stack.
    pub base_vars: HashMap<String, String>,
    /// Loaded values and unopened workspace environments selectable by name.
    /// Providers for unopened files resolve only when a live run selects them.
    pub named_envs: super::environments::Environments,
    /// Directory the report file lives in; relative producer paths (`FILES`,
    /// `FOLDERS`, `TUPLES FROM`) resolve against it (overridable via `# root:`).
    pub root: Option<PathBuf>,
    /// How each request is actually sent.
    pub runner: &'a dyn EntryRunner,
    /// The language run errors are phrased in. They are user-facing text shown
    /// in the report's error panel, so the ones this module raises come from
    /// the `i18n` table like any other string. Defaults to English via
    /// [`Strings::english`] for callers that have no language of their own
    /// (the tests, a dry run).
    pub strings: &'a crate::i18n::Strings,
    /// The values chosen for this run's `PARAM` declarations, keyed by the
    /// parameter's raw name. A name that isn't supplied falls back to the
    /// default written in the report; empty for a report with no parameters,
    /// and for a run that simply accepts every default.
    pub params: super::params::ParamValues,
    /// Optional per-row streaming hook (see [`RowSink`]). `None` for a plain,
    /// collect-at-the-end run (CSV export, dry run, tests); `Some` when a
    /// front-end wants each row as it completes to fill a live grid.
    pub sink: Option<&'a RowSink<'a>>,
    /// Seed for the `GRAPH` ready-set shuffle, or `None` for the default
    /// earliest-written tie-break. See [`schedule_graph`]: a region *claims*
    /// its edge set is complete, and shuffling is how that claim is falsified.
    pub shuffle: Option<u64>,
    /// Optional stop switch (see [`Cancel`]). `None` for a run nothing can
    /// interrupt (the tests, a dry run, an in-process front-end run); `Some`
    /// when a caller — the headless runner, on a signal or a `stop` line —
    /// needs the flow to stop starting new rows and wind down.
    pub cancel: Option<&'a Cancel>,
}

/// A helper collection loaded for a report, under the alias its requests are
/// addressed through.
#[derive(Debug, Clone, Default)]
pub struct HelperCollection {
    pub alias: String,
    pub entries: Vec<HurlEntry>,
}

/// Resolve a request name that may be alias-qualified.
///
/// A leading `alias/` segment is only treated as an alias when that alias is
/// actually declared — `/` is also the virtual-folder separator inside a title,
/// so an undeclared prefix must still fall through to a normal title lookup.
/// (A declared alias that collides with a top-level folder is rejected by
/// validation rather than resolved by precedence: PaperTrail never picks
/// silently between two readings of a name.)
pub fn resolve_qualified<'a>(
    entries: &'a [HurlEntry],
    helpers: &'a [HelperCollection],
    name: &str,
) -> Option<&'a HurlEntry> {
    if let Some((alias, rest)) = name.split_once('/')
        && let Some(h) = helpers.iter().find(|h| h.alias == alias)
    {
        return resolve_title(&h.entries, rest);
    }
    resolve_title(entries, name)
}

/// Resolve a request `name` against the bound collection's entries, mirroring
/// [`super::validate`]: exact full title → unique leaf (last `/`-segment) →
/// `None` (ambiguous or missing). Validation surfaces the ambiguous/missing
/// cases to the user before a run; at run time an unresolved name is recorded as
/// an error and the row still emitted.
pub fn resolve_title<'a>(entries: &'a [HurlEntry], name: &str) -> Option<&'a HurlEntry> {
    let exact: Vec<&HurlEntry> = entries.iter().filter(|e| e.title == name).collect();
    if exact.len() == 1 {
        return Some(exact[0]);
    }
    if exact.len() > 1 {
        return None;
    }
    let leaves: Vec<&HurlEntry> = entries
        .iter()
        .filter(|e| e.title.rsplit('/').next() == Some(name))
        .collect();
    if leaves.len() == 1 {
        Some(leaves[0])
    } else {
        None
    }
}

/// The value each declared parameter has for this run — what the run was given,
/// or the declaration's own default. The map an `ENVS` clause's names are
/// resolved through outside the run itself (see
/// [`compare::comparison_roles_with`](super::compare::comparison_roles_with)).
/// Record one `ENVS` role resolution, keeping first-seen order and never a
/// duplicate — see [`ReportResult::role_targets`].
fn note_role(out: &mut HashMap<String, Vec<String>>, written: String, got: String) {
    let seen = out.entry(written).or_default();
    if !seen.contains(&got) {
        seen.push(got);
    }
}

fn effective_params(flow: &ReportFlow, ctx: &RunContext) -> super::params::ParamValues {
    super::params::effective(&flow.params(), &ctx.params)
}

/// The produced columns whose values are settled before any request is sent —
/// see [`ReportResult::planned_columns`].
///
/// Worked out from the flow's text rather than observed: the skeleton a live
/// grid starts from comes from a dry pass, where no request returns anything,
/// so a column that *would* read a capture looks exactly like one that never
/// does. A `REPORT <var>`, `REPORT <var> AS …` or `REPORT "<template>" AS …`
/// column is planned when every name it reads is a loop variable, parameter,
/// assignment or environment value — and not a capture or `[Gen]` value of any
/// request the flow sends, a step-qualified (`step.var`) reference, a
/// generator call, or an assignment that itself reads one of those. A column
/// any statement fills from a response is never planned.
fn planned_columns(flow: &ReportFlow, ctx: &RunContext) -> std::collections::HashSet<String> {
    #[derive(Default)]
    struct Walk {
        produced: HashSet<String>,
        assigns: Vec<(String, String)>,
        reports: Vec<(String, Vec<String>)>,
    }
    use std::collections::HashSet;
    fn walk(nodes: &[FlowNode], ctx: &RunContext, w: &mut Walk) {
        let note_request = |name: &str, w: &mut Walk| {
            if let Some(e) = resolve_qualified(ctx.entries, ctx.helpers, name) {
                w.produced.extend(e.captures.iter().map(|(n, _)| n.clone()));
                w.produced
                    .extend(e.generators.iter().map(|(n, _)| n.clone()));
            }
        };
        for node in nodes {
            match node {
                FlowNode::Assign { key, value } => {
                    w.assigns.push((key.clone(), unquote(value)));
                }
                FlowNode::Request { name, .. } | FlowNode::Cleanup { name, .. } => {
                    note_request(name, w)
                }
                FlowNode::Report(stmt) => match stmt {
                    ReportStmt::Request { name, .. } => note_request(name, w),
                    ReportStmt::Vars(vars) => {
                        for v in vars {
                            w.reports.push((v.clone(), vec![v.clone()]));
                        }
                    }
                    ReportStmt::VarAs { var, name, .. } => {
                        w.reports.push((name.clone(), vec![var.clone()]));
                    }
                    ReportStmt::Computed { template, name, .. } => {
                        w.reports.push((name.clone(), template_refs(template)));
                    }
                },
                FlowNode::ForEach { body, .. }
                | FlowNode::ForEnvs { body, .. }
                | FlowNode::Graph { body, .. }
                | FlowNode::Cache { body, .. } => walk(body, ctx, w),
                FlowNode::Branch {
                    body, alternative, ..
                } => {
                    walk(body, ctx, w);
                    walk(alternative, ctx, w);
                }
                _ => {}
            }
        }
    }
    let mut w = Walk::default();
    walk(&flow.nodes, ctx, &mut w);
    let plain = |n: &str| {
        !n.is_empty()
            && n.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    // An assignment is unsettled if it reads anything unsettled — repeated
    // until nothing changes, since one assignment can read another.
    let mut unsettled = w.produced;
    loop {
        let before = unsettled.len();
        for (key, value) in &w.assigns {
            if template_refs(value)
                .iter()
                .any(|r| !plain(r) || unsettled.contains(r))
            {
                unsettled.insert(key.clone());
            }
        }
        if unsettled.len() == before {
            break;
        }
    }
    let mut planned = HashSet::new();
    let mut refused = HashSet::new();
    for (column, refs) in w.reports {
        if refs.iter().all(|r| plain(r) && !unsettled.contains(r)) {
            planned.insert(column);
        } else {
            refused.insert(column);
        }
    }
    planned.retain(|c| !refused.contains(c));
    planned
}

/// The names a `{{ … }}` template reads, as written between the braces.
fn template_refs(template: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find("{{") {
        let after = &rest[open + 2..];
        let Some(close) = after.find("}}") else {
            break;
        };
        out.push(after[..close].trim().to_string());
        rest = &after[close + 2..];
    }
    out
}

/// The rows a run is limited to: one pattern per selected row, one
/// `(loop node index, iteration)` step per enclosing loop — a
/// [`ReportRow::path`] with some iterations left open.
///
/// The open steps are the role-bearing `ENVS` loops. A finished comparison row
/// is a *collapse* of a baseline row and a candidate row that differ only in
/// that loop's iteration, so re-producing it means running every side of the
/// comparison again, not just the side whose path the collapsed row kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowSelection {
    patterns: Vec<Vec<(usize, Option<usize>)>>,
    /// Execution-only replacements, applied after tuple bindings and captures.
    bindings: HashMap<Vec<(usize, usize)>, HashMap<String, String>>,
    inspect: bool,
}

impl RowSelection {
    /// The selection that produces exactly the raw rows at `paths` — no side
    /// of a comparison opened up — which is what resuming a stopped run needs:
    /// the sides that already came back stay as they are.
    pub fn exact(paths: &[Vec<(usize, usize)>]) -> Self {
        RowSelection {
            patterns: paths
                .iter()
                .map(|p| p.iter().map(|&(n, i)| (n, Some(i))).collect())
                .collect(),
            ..Default::default()
        }
    }

    /// The selection that re-produces the rows at `paths` of a run of `flow`.
    pub fn for_paths(flow: &ReportFlow, paths: &[Vec<(usize, usize)>]) -> Self {
        let patterns = paths
            .iter()
            .map(|path| {
                let mut block: &[FlowNode] = &flow.nodes;
                path.iter()
                    .map(|&(n, i)| match block.get(n) {
                        Some(FlowNode::ForEnvs {
                            clause: EnvClause::Roles { .. },
                            body,
                            ..
                        }) => {
                            block = body;
                            (n, None)
                        }
                        Some(FlowNode::ForEach { body, .. } | FlowNode::ForEnvs { body, .. }) => {
                            block = body;
                            (n, Some(i))
                        }
                        // Not a loop the walk can follow (a saved snapshot's
                        // rows carry a path of their own making): pin the rest.
                        _ => {
                            block = &[];
                            (n, Some(i))
                        }
                    })
                    .collect()
            })
            .collect();
        RowSelection {
            patterns,
            ..Default::default()
        }
    }

    pub fn with_bindings(
        mut self,
        bindings: HashMap<Vec<(usize, usize)>, HashMap<String, String>>,
    ) -> Self {
        self.bindings = bindings;
        self
    }

    pub fn with_inspection(mut self) -> Self {
        self.inspect = true;
        self
    }
}

/// Run a whole flow and collect its rows, applying the final comparison/baseline
/// collapse. This is the batch entry point (CSV export, dry run, tests); for a
/// live streaming run a front-end sets [`RunContext::sink`] and calls
/// [`run_flow_raw`] then [`finalize`] itself, so it can act on the pre-collapse
/// rows as they stream and swap in the finalized result at the end.
pub fn run_flow(flow: &ReportFlow, ctx: &RunContext) -> ReportResult {
    let mut result = run_flow_raw(flow, ctx);
    finalize(&mut result, flow, ctx);
    result
}

/// The **emit phase**: walk the flow and collect its rows exactly as produced —
/// one per innermost-loop iteration, in canonical order — *without* the
/// comparison/baseline collapse. Fires [`RunContext::sink`] once per row as it's
/// emitted (see [`RowSink`]). Separated from [`finalize`] so a streaming
/// front-end can build its grid from these raw rows (which map 1:1 to the sink's
/// updates) and only collapse at the end.
pub fn run_flow_raw(flow: &ReportFlow, ctx: &RunContext) -> ReportResult {
    run_flow_raw_selected(flow, ctx, None)
}

/// [`run_flow_raw`] limited to the loop iterations that produce the rows
/// `selection` names — what re-running a few rows of a finished report needs.
///
/// Everything *outside* the loops still runs: a request written above a loop
/// (a login, a setup call) is what the rows inside it were produced with, and
/// skipping it would re-run them against nothing. Loops off the selected paths
/// run no iterations at all.
pub fn run_flow_raw_selected(
    flow: &ReportFlow,
    ctx: &RunContext,
    selection: Option<&RowSelection>,
) -> ReportResult {
    let resolved_context;
    let ctx = if let Some(name) = &ctx.named_envs.base_name {
        let name = crate::environment::substitute(name, &effective_params(flow, ctx));
        match ctx
            .named_envs
            .resolve(&name, ctx.runner.offline(), ctx.strings)
        {
            Ok(base_vars) => {
                resolved_context = RunContext {
                    base_vars,
                    ..ctx.clone()
                };
                &resolved_context
            }
            Err(error) => {
                return ReportResult {
                    errors: vec![error],
                    ..Default::default()
                };
            }
        }
    } else {
        ctx
    };
    let errors = super::validate::branch_truth_errors(flow, ctx.strings);
    if !errors.is_empty() {
        return ReportResult {
            errors,
            ..Default::default()
        };
    }
    let mut ex = Exec::new(ctx);
    ex.source_path = flow.source_path.clone();
    ex.recovery_refs = Arc::new(template_refs(&flow.to_text()));
    ex.selection = selection.cloned().map(std::sync::Arc::new);
    // Only `baseline_show` is wanted here, and it is a list of field names: no
    // role target is read, so there is nothing for the run's answers to correct
    // — and none exist yet, since this is the call that starts the run.
    ex.baseline_show =
        super::compare::comparison_roles_with(flow, &effective_params(flow, ctx), &HashMap::new())
            .map(|r| r.baseline_show)
            .unwrap_or_default();
    let rows = ex.exec_block(&flow.nodes);
    // The table-wide no-match marker is the effective top-level
    // `PRELUDE_NO_MATCH_MARKER` (scoped assigns are popped after the run, so the
    // base frame holds the top-level value), defaulting to empty.
    let no_match_marker = ex
        .scopes
        .first()
        .and_then(|f| f.get("PRELUDE_NO_MATCH_MARKER"))
        .cloned()
        .unwrap_or_else(|| DEFAULT_NO_MATCH.to_string());
    let mut image_setting = |key: &str| {
        let value = ex.lookup(key)?;
        if let Some(message) =
            super::validate::image_setting_warning(key, value.trim(), ctx.strings)
        {
            ex.warnings.push(message);
            None
        } else {
            Some(value.trim().to_string())
        }
    };
    let image_max_edge =
        image_setting("PRELUDE_IMAGE_MAX_EDGE").and_then(|v| v.parse::<u32>().ok());
    let image_quality = image_setting("PRELUDE_IMAGE_QUALITY").and_then(|v| v.parse::<u8>().ok());
    ReportResult {
        rows,
        unfinished_rows: ex.unfinished_rows,
        // A run that returned produced every row it was going to; only a
        // caller that stopped one part-way (see [`Cancel`]) can say otherwise,
        // and it sets this afterwards.
        partial: None,
        finalized: false,
        role_targets: ex.role_targets,
        planned_columns: planned_columns(flow, ctx),
        column_order: ex.column_order,
        no_match_marker,
        image_max_edge,
        image_quality,
        errors: ex.errors,
        skipped: ex.skipped,
        warnings: ex.warnings,
        timing_columns: ex.timing_columns.into_iter().collect(),
        duration_columns: ex.duration_columns.into_iter().collect(),
        column_sources: ex.column_sources.into_iter().collect(),
        column_stats: flow.column_stats(),
        column_images: flow.column_images(),
        column_truths: flow.column_truths(),
        column_details: flow.column_details(),
        images: HashMap::new(),
        verdicts: HashMap::new(),
        truths: HashMap::new(),
        // A completed run has nothing outstanding; only a streaming front-end
        // populates this, for the skeleton it is filling in.
        pending: std::collections::HashSet::new(),
        baseline_rows: HashMap::new(),
        baseline_errors: HashMap::new(),
        track_baseline: false,
        trends: HashMap::new(),
        // Decided by `finalize`, not here: the emit phase runs against an
        // offline runner for a *live* run too (the skeleton both front-ends
        // expand to pre-build their grid), and that skeleton goes on to hold
        // real rows. Finalize is where a result becomes an artefact, so that
        // is where it is asked what kind of one it is.
        dry_run: false,
    }
}

/// The **finalize phase**: collapse baseline/candidate rows into a `Result` diff
/// when the flow configures an ENVS comparison or names a saved `# baseline:`
/// snapshot (a no-op otherwise). Done off the row model so the CSV writer and
/// the TUI grid both pick it up unchanged. Applied once, after the emit phase.
pub fn finalize(result: &mut ReportResult, flow: &ReportFlow, ctx: &RunContext) {
    finalize_data(result, flow, ctx);
    resolve_images(result, flow, ctx);
}

/// Finalize authoritative saved rows without re-fetching images or HTTP.
pub fn finalize_data(result: &mut ReportResult, flow: &ReportFlow, ctx: &RunContext) {
    // What kind of result this is, decided before anything reads it: an
    // offline runner sent nothing, so every response-shaped cell below is
    // blank by construction, and the collapse and the scoring must say
    // "not run" rather than judge a run that never happened (see
    // `ReportResult::dry_run`).
    result.dry_run = ctx.runner.offline();
    // Decided *before* the collapse, because the collapse is the only moment at
    // which both sides of a comparison exist: a truth-bearing report needs the
    // baseline row kept so `Trend` can ask what the baseline itself answered.
    result.track_baseline = result
        .resolved_columns(&flow.header)
        .iter()
        .any(|c| c.truth.is_some());
    if let Some(roles) = super::compare::comparison_roles_with(
        flow,
        &effective_params(flow, ctx),
        &result.role_targets,
    ) {
        super::compare::apply(result, &roles);
    } else if let Some(rel) = flow
        .header
        .baseline()
        .map(str::trim)
        .filter(|b| !b.is_empty())
    {
        // No live ENVS comparison, but the report references a saved snapshot
        // (`# baseline:`): diff the run against it (PaperTrail "Source B"). The
        // path resolves like producer paths — relative to `# root:`/the report
        // dir. A missing/invalid snapshot is a non-fatal run error (rows still
        // produced, just without a `Result` verdict).
        let path = super::producers::resolve_path(ctx.root.as_deref(), rel);
        match super::baseline::Baseline::load(&path) {
            Ok(baseline) => super::baseline::apply(result, &baseline),
            Err(e) => result
                .errors
                .push(format!("baseline {}: {e}", path.display())),
        }
    }
    resolve_truths(result, flow);
    result.finalized = true;
}

/// What the finished report would say, so far, about the rows a live run has
/// produced — collapsed and scored exactly as [`finalize`] will, so a
/// front-end can show the run's metrics and confusion matrices filling in
/// rather than appearing only at the end.
///
/// Only the rows that have come back are used, and a baseline whose
/// comparison row is still on its way is left out rather than shown as `no
/// candidate`: counted then, its answers would stand in for the comparison's
/// in every figure until the real one landed. Pictures are not fetched — the
/// figures don't need them, and this is recomputed as the run goes.
pub fn project_live(
    live: &ReportResult,
    flow: &ReportFlow,
    params: &super::params::ParamValues,
    root: Option<&std::path::Path>,
) -> ReportResult {
    let pending_sides: std::collections::HashSet<(Vec<String>, Option<String>)> = live
        .pending
        .iter()
        .filter_map(|&r| live.rows.get(r))
        .map(|row| (row.key.clone(), row.comparison.clone()))
        .collect();
    let mut result = ReportResult {
        rows: live
            .rows
            .iter()
            .enumerate()
            .filter(|(i, _)| !live.pending.contains(i))
            .map(|(_, row)| row.clone())
            .collect(),
        pending: std::collections::HashSet::new(),
        images: HashMap::new(),
        ..live.clone()
    };
    result.track_baseline = result
        .resolved_columns(&flow.header)
        .iter()
        .any(|c| c.truth.is_some());
    let params = super::params::effective(&flow.params(), params);
    if let Some(roles) = super::compare::comparison_roles_with(flow, &params, &result.role_targets)
    {
        super::compare::apply(&mut result, &roles);
    } else if let Some(rel) = flow
        .header
        .baseline()
        .map(str::trim)
        .filter(|b| !b.is_empty())
    {
        let path = super::producers::resolve_path(root, rel);
        if let Ok(baseline) = super::baseline::Baseline::load(&path) {
            super::baseline::apply(&mut result, &baseline);
        }
    }
    // A candidate whose baseline is still on its way isn't "no baseline" yet.
    for row in &mut result.rows {
        if row.cells.get(RESULT_COLUMN).map(String::as_str) == Some(super::compare::NO_BASELINE)
            && pending_sides.contains(&(row.key.clone(), row.comparison.clone()))
        {
            row.cells.insert(
                RESULT_COLUMN.to_string(),
                super::compare::WAITING_BASELINE.to_string(),
            );
        }
    }
    // Drop the baselines still waiting on their other side. Done by index, so
    // the per-row maps the collapse keyed by it are re-keyed with the rows.
    let keep: Vec<bool> = result
        .rows
        .iter()
        .map(|row| {
            row.cells.get(RESULT_COLUMN).map(String::as_str) != Some(super::compare::NO_CANDIDATE)
                || !pending_sides.contains(&(row.key.clone(), row.comparison.clone()))
        })
        .collect();
    if keep.iter().any(|k| !k) {
        let mut renumber = HashMap::new();
        let mut rows = Vec::new();
        for (i, row) in std::mem::take(&mut result.rows).into_iter().enumerate() {
            if keep[i] {
                renumber.insert(i, rows.len());
                rows.push(row);
            }
        }
        result.rows = rows;
        result.baseline_rows = std::mem::take(&mut result.baseline_rows)
            .into_iter()
            .filter_map(|(i, row)| renumber.get(&i).map(|&j| (j, row)))
            .collect();
        result.baseline_errors = std::mem::take(&mut result.baseline_errors)
            .into_iter()
            .filter_map(|(i, e)| renumber.get(&i).map(|&j| (j, e)))
            .collect();
    }
    resolve_truths(&mut result, flow);
    // The verdict columns a finished report will carry are there from the
    // start, scored or not, so the filters that read them are offered before
    // the first row lands rather than appearing one by one as rows do.
    if !result.column_truths.is_empty() {
        let has = |r: &ReportResult, c: &str| r.column_order.iter().any(|k| k == c);
        if !has(&result, CORRECT_COLUMN) {
            result.column_order.push(CORRECT_COLUMN.to_string());
        }
        if has(&result, RESULT_COLUMN) && !has(&result, TREND_COLUMN) {
            result.column_order.push(TREND_COLUMN.to_string());
        }
    }
    result
}

/// The metrics a live view shows for `projected` (a [`project_live`] result):
/// what has been scored so far — and, before anything has, the same summary
/// at zero, so it is laid out from the first frame instead of appearing when
/// the first row lands. A comparison's movement likewise starts at zero rather
/// than appearing with the first pair.
pub fn live_metrics(
    projected: &ReportResult,
    flow: &ReportFlow,
) -> Option<super::metrics::Metrics> {
    let header = &flow.header;
    let columns = projected.resolved_columns(header);
    let labels = super::labels::LabelMap::parse(&header.labels());
    // The roll-up comes with the `Correct` column, which is only added once
    // something is scored; a `columns:` directive that leaves it out leaves
    // the roll-up out too.
    let with_overall = header.columns().is_none_or(|spec| {
        spec.split(',')
            .any(|c| c.trim().starts_with(CORRECT_COLUMN))
    });
    let mut metrics = projected
        .metrics(&columns, header)
        .or_else(|| super::metrics::Metrics::empty(&columns, &labels, with_overall))?;
    let comparing = super::compare::comparison_roles(flow).is_some()
        || header.baseline().is_some_and(|b| !b.trim().is_empty());
    if comparing && metrics.movement.is_none() {
        metrics.movement = Some(Default::default());
    }
    Some(metrics)
}

/// Score every `TRUTH` column against its ground truth, filling
/// [`ReportResult::verdicts`] and [`ReportResult::truths`].
///
/// Placed after the comparison collapse for the same reason
/// [`resolve_images`] is — that is where the row set is final — and *before*
/// it, so that a picture is fetched for the rows a reader will actually score.
///
/// The truth is a template, interpolated against the row's own variable
/// snapshot: the label almost always arrives as a loop binding (a `TUPLES FROM
/// "labels.csv"` field, a `FOLDERS` name), so it differs per row and there is
/// nothing to resolve until the row exists. A template that still holds an
/// unresolved `{{ … }}` after substitution names something that was not in
/// scope; that row is `Untested` rather than wrong, because the report has no
/// ground truth for it — not because the answer was bad.
fn resolve_truths(result: &mut ReportResult, flow: &ReportFlow) {
    let columns = result.resolved_columns(&flow.header);
    let truth_columns: Vec<&super::model::OutputColumn> =
        columns.iter().filter(|c| c.truth.is_some()).collect();
    if truth_columns.is_empty() {
        return;
    }
    let labels = super::labels::LabelMap::parse(&flow.header.labels());
    let mut verdicts = HashMap::new();
    let mut truths = HashMap::new();
    let mut trends = HashMap::new();
    for (r, row) in result.rows.iter().enumerate() {
        // Cells underneath, variables on top: a reported column is visible to a
        // truth template too, but a loop binding of the same name is the more
        // local thing and wins.
        let mut scope = row.cells.clone();
        scope.extend(row.vars.iter().map(|(k, v)| (k.clone(), v.clone())));
        for col in &truth_columns {
            let Some(template) = col.truth.as_deref() else {
                continue;
            };
            let expected = substitute(template, &scope);
            // A dry run has no answer to score: the cell a response would have
            // filled is blank, and blank matches almost no ground truth, so
            // scoring it would mark every planned row wrong for the crime of
            // not having been run. `Untested` is exactly the verdict for "this
            // report has no result for that row".
            let untested = result.dry_run || expected.trim().is_empty() || expected.contains("{{");
            let score = |answer: &str| {
                if untested {
                    Verdict::Untested
                } else if labels.same(&expected, answer) {
                    Verdict::Correct
                } else {
                    Verdict::Incorrect
                }
            };
            let verdict = score(&col.value(row, &result.no_match_marker));
            // The same ground truth scores the baseline's answer, because the
            // truth belongs to the *row* (the manifest line, the folder), not
            // to the target that answered it. Only the answer differs.
            if let Some(base) = result.baseline_rows.get(&r)
                && let Some(t) =
                    Trend::of(score(&col.value(base, &result.no_match_marker)), verdict)
            {
                trends.insert((r, col.header.clone()), t);
            }
            if verdict != Verdict::Untested {
                truths.insert((r, col.header.clone()), expected);
            }
            verdicts.insert((r, col.header.clone()), verdict);
        }
    }
    // The reserved `Correct` column: the row's verdict at a glance, so a
    // ground-truthed report is readable in CSV — which has no colour — and
    // sortable in a spreadsheet. Placed after the comparison's `Result` when
    // there is one, so the two verdict columns read together at the left.
    if !verdicts.is_empty() && !result.column_order.iter().any(|c| c == CORRECT_COLUMN) {
        let at = usize::from(
            result
                .column_order
                .first()
                .is_some_and(|c| c == RESULT_COLUMN),
        );
        result.column_order.insert(at, CORRECT_COLUMN.to_string());
    }
    // `Trend` sits immediately after `Correct`, so the verdict columns read
    // together at the left: what the answer was, and which way it moved.
    if !trends.is_empty() && !result.column_order.iter().any(|c| c == TREND_COLUMN) {
        let at = result
            .column_order
            .iter()
            .position(|c| c == CORRECT_COLUMN)
            .map_or(0, |i| i + 1);
        result.column_order.insert(at, TREND_COLUMN.to_string());
    }
    for (r, row) in result.rows.iter_mut().enumerate() {
        // A row can carry several ground-truthed columns. The roll-up favours
        // the bad news: one wrong answer makes the row wrong, however many
        // other columns were right.
        let mut roll: Option<Verdict> = None;
        for col in &truth_columns {
            match verdicts.get(&(r, col.header.clone())) {
                Some(Verdict::Incorrect) => {
                    roll = Some(Verdict::Incorrect);
                    break;
                }
                Some(Verdict::Correct) => roll = Some(Verdict::Correct),
                Some(Verdict::Untested) => roll = roll.or(Some(Verdict::Untested)),
                None => {}
            }
        }
        if let Some(v) = roll {
            row.cells
                .insert(CORRECT_COLUMN.to_string(), v.as_str().to_string());
        }
        // The row's trend, favouring the bad news for the same reason the
        // verdict roll-up does: one regressed column makes the row a
        // regression, however many others improved.
        if let Some(t) = Trend::rollup(
            truth_columns
                .iter()
                .filter_map(|col| trends.get(&(r, col.header.clone())).copied()),
        ) {
            row.cells
                .insert(TREND_COLUMN.to_string(), t.as_str().to_string());
        }
    }
    result.verdicts = verdicts;
    result.truths = truths;
    result.trends = trends;
}

/// Resolve every `IMAGE` column's cell value to picture bytes, filling
/// [`ReportResult::images`].
///
/// Done here, after the comparison collapse, because that is the point at which
/// the row set and the resolved columns are final — resolving earlier would
/// fetch pictures for baseline rows that are about to be folded away.
///
/// Failures are recorded as run *notes*, never errors: a report whose subject is
/// an API run must not fail because an illustration beside it was unreachable.
/// The cell simply stays as its text, which is what CSV and JSON would have
/// written anyway.
pub fn resolve_images(result: &mut ReportResult, flow: &ReportFlow, ctx: &RunContext) {
    let columns = result.resolved_columns(&flow.header);
    let image_columns: Vec<&super::model::OutputColumn> =
        columns.iter().filter(|c| c.image.is_some()).collect();
    if image_columns.is_empty() {
        return;
    }
    let mut resolver = super::image::ImageResolver::new();
    resolver.offline = ctx.runner.offline();
    if let Some(edge) = result.image_max_edge {
        resolver.max_edge = edge;
    }
    if let Some(quality) = result.image_quality {
        resolver.quality = quality;
    }
    let mut images = HashMap::new();
    for (r, row) in result.rows.iter().enumerate() {
        for col in &image_columns {
            let value = col.value(row, &result.no_match_marker);
            if value.is_empty() || value == result.no_match_marker {
                continue;
            }
            if let Some(img) = resolver.resolve(&value, ctx.root.as_deref()) {
                images.insert((r, col.header.clone()), img);
            }
        }
    }
    result.images = images;
    result.errors.extend(resolver.notes);
}

#[derive(Clone, Default)]
struct Failure {
    message: String,
    status: Option<u16>,
    headers: Vec<(String, String)>,
    body: Option<serde_json::Value>,
}

impl Failure {
    fn response(eo: &EntryOutcome) -> Self {
        Self {
            message: eo.error.clone().unwrap_or_default(),
            status: (eo.status != 0).then_some(eo.status),
            headers: eo.headers.clone(),
            body: serde_json::from_str(&eo.raw_body).ok(),
        }
    }

    fn field(&self, field: &str) -> Option<String> {
        match field {
            "message" => Some(self.message.clone()),
            "http_status" => Some(self.status.map(|s| s.to_string()).unwrap_or_default()),
            _ => {
                if let Some(header) = field.strip_prefix("headers.") {
                    return Some(
                        self.headers
                            .iter()
                            .filter(|(k, _)| k.eq_ignore_ascii_case(header))
                            .map(|(_, v)| v.as_str())
                            .collect::<Vec<_>>()
                            .join(", "),
                    );
                }
                let path = field.strip_prefix("body.")?;
                let mut value = self.body.as_ref();
                for part in path.split('.') {
                    value = value.and_then(|v| match v {
                        serde_json::Value::Array(items) => {
                            part.parse::<usize>().ok().and_then(|i| items.get(i))
                        }
                        _ => v.get(part),
                    });
                }
                Some(match value {
                    None | Some(serde_json::Value::Null) => String::new(),
                    Some(serde_json::Value::String(s)) => s.clone(),
                    Some(v) => v.to_string(),
                })
            }
        }
    }
}

type SharedCache = Arc<Mutex<Option<super::cache::Entry>>>;
type CachePool = Arc<Mutex<HashMap<PathBuf, SharedCache>>>;

#[derive(Clone)]
struct CacheBinding {
    definition: FlowNode,
    path: PathBuf,
    files: Vec<(PathBuf, String)>,
    scopes: Vec<HashMap<String, String>>,
    state: SharedCache,
    observed: Option<String>,
}

/// Mutable interpreter state threaded through the walk.
struct Exec<'a> {
    ctx: &'a RunContext<'a>,
    /// A branch stopped mid-row. It must not emit a durable completion.
    interrupted: bool,
    unfinished_rows: Vec<ReportRow>,
    /// The rows this run is limited to, when it is re-producing some rows of an
    /// earlier run rather than all of them (see [`RowSelection`]). `None` runs
    /// every iteration of every loop.
    selection: Option<std::sync::Arc<RowSelection>>,
    /// Lexical scope stack (outer → inner). Each frame holds this-block's
    /// `Assign`/loop-bind variables; inner frames shadow outer.
    scopes: Vec<HashMap<String, String>>,
    /// Declared `LIST`s in scope (flat; list names are unique in practice).
    lists: HashMap<String, Producer>,
    /// Forward capture chain (values captured by requests, threaded to later
    /// requests). Highest precedence in [`Exec::vars_for`].
    captures: HashMap<String, String>,
    /// The same captures, kept per *step* so a reference can say which step it
    /// meant. `captures` above is flat and last-writer-wins, which is exactly
    /// the ambiguity `{{step.var}}` exists to resolve: two steps that both
    /// capture `token` leave only one of them visible under the bare name.
    ///
    /// Qualified names never reach Hurl — `{{a.b}}` is not valid Hurl syntax —
    /// so this feeds [`Exec::vars_for_source`] only, which substitutes
    /// PaperTrail's own text.
    step_captures: HashMap<String, crate::report::produced::Produced>,
    /// Which step wrote the value currently standing in `captures` under each
    /// name. The flat chain is last-*writer*-wins, and a request that failed
    /// its status or an assertion can still have captured — Hurl reports both —
    /// so "who owns this value" cannot be re-derived afterwards from
    /// `step_ok`. A `CLEANUP` reading a flat name has to be ordered against,
    /// and gated on, the step whose value it will actually be handed; guessing
    /// the latest *successful* capturer instead let a teardown be authorised by
    /// one step and then sent with a different, failed step's identifier.
    capture_owner: HashMap<String, String>,
    /// In-scope `FILES`/list loop-variable *values* in binding order — the row
    /// key. A role-bearing `ENVS` axis is deliberately excluded: it is the
    /// comparison axis, and baseline and candidate have to agree on the key to
    /// be paired. A plain `ENVS "a","b"` list assigns no roles and is keyed
    /// like any other loop.
    key_parts: Vec<String>,
    /// The **structural path** to the current position: one `(node index in its
    /// block, iteration index)` pair per enclosing loop. Stable and unique per
    /// emitted row, and lexicographically ordered == canonical row order, so a
    /// streaming front-end can match a live row to its pre-built grid slot even
    /// when `PARALLEL` delivers rows out of order (see [`ReportRow::path`]).
    path: Vec<(usize, usize)>,
    /// The current `ENVS` target (environment name), if inside an `ENVS` loop.
    target: Option<String>,
    /// The role the current `ENVS` target was given, if its clause assigned
    /// one. A role belongs to a position in one comparison, not to the
    /// environment's name — see [`ReportRow::role`].
    role: RowRole,
    /// Which comparison that role is a position in — see
    /// [`ReportRow::comparison`].
    comparison: Option<String>,
    /// The current `ENVS` target's variables, layered above pinned/global.
    target_env: Option<HashMap<String, String>>,
    /// Cells produced by REPORT statements in *enclosing* blocks (before this
    /// loop) that broadcast into every row of this subtree. Threaded into each
    /// [`emit_row`](Self::emit_row) with `or_insert` semantics (a row's own
    /// inner cells win) so a streamed row already carries its outer-scope
    /// columns — without this the top-level `REPORT REQUEST` columns stay blank
    /// in the live grid until the run's final merge. Nearer scopes override
    /// farther ones.
    broadcast: HashMap<String, String>,
    /// Produced column keys in first-seen order (the default column order).
    column_order: Vec<String>,
    /// Produced column keys whose value came from a *timing* intrinsic, however
    /// the column is named — see [`ReportResult::timing_columns`].
    timing_columns: Vec<String>,
    /// The subset of [`Self::timing_columns`] that measures a request's *whole*
    /// duration, under whatever name a field aliased it to. `TimeSetup` and its
    /// siblings are timings too, but they are parts of the same elapsed time —
    /// a writer that reports "how long did this row take" has to add up the
    /// totals only, or it counts the same milliseconds several times over.
    duration_columns: Vec<String>,
    /// `(produced column key, the field query it was renamed from)` for every
    /// `[Reports]`/`WITH` field written under a name of its own — see
    /// [`ReportResult::column_sources`].
    column_sources: Vec<(String, String)>,
    /// Non-fatal problems (unresolved request, transport failure, …). Every
    /// issue still leaves a row.
    errors: Vec<String>,
    /// Steps not run because a dependency did not succeed — see
    /// [`ReportResult::skipped`].
    skipped: Vec<String>,
    /// Problems that must not change the verdict — see
    /// [`ReportResult::warnings`].
    warnings: Vec<String>,
    /// What each `ENVS` role's written target resolved to — see
    /// [`ReportResult::role_targets`]. An output accumulator, not state: it
    /// travels back out of a fork, never into one.
    role_targets: HashMap<String, Vec<String>>,
    /// Step names in the order they ran, so a teardown can be ordered against
    /// the setup it mirrors.
    step_order: Vec<String>,
    /// The request each step ran, so a dependency can be worked out from the
    /// captures that request *declares*.
    ///
    /// Declared, not observed: a request that failed captured nothing, which is
    /// precisely the moment a teardown needs to know it depended on it. Reading
    /// the runtime capture map instead would make the edge disappear exactly
    /// when it matters and run the cleanup against a resource that was never
    /// created.
    step_request: HashMap<String, String>,
    /// Whether each step that has run so far succeeded, by step name.
    ///
    /// Kept as execution state rather than output because it is read *during*
    /// the run: it is what tells a region whether a step's dependencies held,
    /// and what tells a `CLEANUP` whether the thing it exists to tear down was
    /// ever built.
    step_ok: HashMap<String, bool>,
    /// Field names from the flow's `ENVS BASELINE(…) SHOW(…)` clause. These
    /// count as explicitly-shown fields for *every* request in the run, because
    /// the finalize-phase copy that produces `baseline.<alias>.<field>` can only
    /// see fields the rows actually carry — and intrinsics like `Time` are
    /// suppressed by default on any request that declares its own fields. Without
    /// this the documented `BASELINE("prod") SHOW(Time)` example emits nothing at
    /// all. It is a flow-wide property, so it is seeded once and inherited by
    /// every forked iteration.
    baseline_show: Vec<String>,
    /// Errors raised by the scopes this execution was forked from, kept so
    /// a row can be attributed the failure that made it wrong even when the
    /// request that failed was written outside its loop. Never re-raised:
    /// the run's own flat error list keeps each error exactly once.
    inherited_errors: Vec<String>,
    inherited_error_origins: Vec<ScopedError>,
    /// The spans of [`errors`](Self::errors) that were merged *up* from a
    /// finished loop's iterations rather than raised in this scope. They belong
    /// to the rows that loop produced and are already attributed there, so they
    /// must not be inherited a second time by whatever the block does next —
    /// see [`to_state`](Self::to_state).
    borrowed_errors: Vec<(usize, usize)>,
    source_path: Option<PathBuf>,
    cache_root: Option<PathBuf>,
    cache_pool: CachePool,
    cache_bindings: HashMap<String, CacheBinding>,
    last_failure: Failure,
    recoveries: Vec<(String, Failure)>,
    recovery_refs: Arc<Vec<String>>,
}

/// A cloneable snapshot of an [`Exec`]'s scope/capture/target state (no output
/// accumulators) — the seed each loop iteration forks from, so iterations are
/// independent (a requirement for `PARALLEL`, and applied to sequential loops
/// too for consistent semantics: a loop is a self-contained per-item chain and
/// its captures don't leak to the continuation).
#[derive(Clone)]
struct ExecState {
    source_path: Option<PathBuf>,
    cache_root: Option<PathBuf>,
    cache_pool: CachePool,
    cache_bindings: HashMap<String, CacheBinding>,
    last_failure: Failure,
    recoveries: Vec<(String, Failure)>,
    recovery_refs: Arc<Vec<String>>,
    selection: Option<std::sync::Arc<RowSelection>>,
    scopes: Vec<HashMap<String, String>>,
    lists: HashMap<String, Producer>,
    captures: HashMap<String, String>,
    step_captures: HashMap<String, crate::report::produced::Produced>,
    capture_owner: HashMap<String, String>,
    step_ok: HashMap<String, bool>,
    step_order: Vec<String>,
    step_request: HashMap<String, String>,
    key_parts: Vec<String>,
    path: Vec<(usize, usize)>,
    target: Option<String>,
    role: RowRole,
    comparison: Option<String>,
    target_env: Option<HashMap<String, String>>,
    broadcast: HashMap<String, String>,
    baseline_show: Vec<String>,
    inherited_errors: Vec<String>,
    inherited_error_origins: Vec<ScopedError>,
}

/// The per-iteration output collected from a forked [`Exec`], reassembled in
/// iteration order after a (possibly parallel) loop.
#[derive(Default)]
struct IterOut {
    rows: Vec<ReportRow>,
    unfinished_rows: Vec<ReportRow>,
    /// See [`ReportResult::role_targets`]: an `ENVS` loop nested in another
    /// loop resolves its roles on the fork, so the answer has to travel back
    /// with the rows it tagged.
    role_targets: HashMap<String, Vec<String>>,
    columns: Vec<String>,
    timing_columns: Vec<String>,
    duration_columns: Vec<String>,
    column_sources: Vec<(String, String)>,
    errors: Vec<String>,
    skipped: Vec<String>,
    warnings: Vec<String>,
}

/// What one step of a `GRAPH` region produced, collected from the forked
/// [`Exec`] that ran it so the region can be merged back in plan order however
/// many workers were used.
struct StepOut {
    /// The step's own captures, kept out of the shared chain so the next step
    /// can be handed a chain assembled from its ancestors alone.
    /// A region step runs on a fork, so whatever does not travel back out
    /// here is thrown away with it — and a `CLEANUP` for a region step is
    /// written in the *enclosing* block, which is where it would be missed.
    /// Provenance rode in a second field for one release and was dropped on
    /// exactly this path; carried inside the values, it cannot be.
    produced: crate::report::produced::Produced,
    ok: bool,
    /// Set when the step was never sent because something it depends on didn't
    /// succeed, as opposed to sent and failed. Both are `ok: false`; only this
    /// one is a *skip*.
    was_skipped: bool,
    /// The request the step ran, so a later `CLEANUP` can work out what it
    /// depended on from the captures that request declares.
    request: String,
    cells: HashMap<String, String>,
    columns: Vec<String>,
    timing_columns: Vec<String>,
    duration_columns: Vec<String>,
    column_sources: Vec<(String, String)>,
    errors: Vec<String>,
    warnings: Vec<String>,
}

/// The mutable half of the region scheduler, behind one lock.
struct Sched {
    /// How many dependencies each step is still waiting on.
    waiting: Vec<usize>,
    /// Steps whose dependencies have all been decided, kept sorted by written
    /// position so the default tie-break is "earliest written".
    ready: Vec<usize>,
    /// `None` until the step has been decided; `false` for failed *or* skipped.
    ok: Vec<Option<bool>>,
    out: Vec<Option<StepOut>>,
    /// Steps dispatched but not yet finished. The region is done when the ready
    /// set is empty *and* nothing is in flight — an empty ready set on its own
    /// only means the remaining steps are still waiting on a worker.
    running: usize,
    rng: u64,
    /// Whether the tie-break is random at all. Kept beside the state rather
    /// than inferred from it: `0` is a legal seed to ask for and must not read
    /// as "off".
    rng_on: bool,
}

/// Run a region's steps, up to `degree` at once, taking each the moment its
/// dependencies are decided.
///
/// Not wave-at-a-time: waves are how the plan is *explained*, not how it runs.
/// Holding a ready step back because a sibling in its wave is slow would make
/// the region as slow as the sum of its slowest members per depth, which is the
/// cost the feature exists to avoid.
///
/// `seed` turns on the falsification mode from 07 §6.4. A `GRAPH` is a *claim*
/// that the declared and inferred edges are the complete set, and that claim
/// cannot be verified — but it can be falsified. With the earliest-written
/// tie-break a missing edge is masked forever, because written order silently
/// supplies the ordering the graph forgot. Picking randomly among the ready set
/// turns that latent hazard into a failure, and seeding it makes the failure
/// reproducible rather than intermittent.
/// Reorder cleanups so that one naming another runs after it, keeping the
/// given order as the tie-break.
///
/// `planned` arrives in reverse-dependency order, which is right for the
/// ordinary create-then-destroy shape but says nothing about cleanups that
/// depend on each other: none of them has run, so none has a position in
/// `step_order` to be deep against. This is a Kahn sort over just those edges,
/// always taking the ready cleanup that came earliest in the incoming order —
/// so a flow with no cleanup-to-cleanup dependency comes out exactly as it went
/// in.
///
/// Returns the cyclic remainder alongside the order. Validation refuses a cycle
/// written with `DEPENDS`, but an edge can also be *inferred* from one cleanup
/// reading another's capture, and those are not knowable before the run — so
/// the ring has to be caught here too. It is left in the order it arrived and
/// reported, because a ring that quietly skips itself leaks every resource it
/// covers while the run still reads as green.
/// Why a cleanup waits on a step, and therefore what counts as that step
/// having delivered.
///
/// The distinction exists because a step has two kinds of output and they are
/// worth different things to a teardown. It is not a refinement of the
/// ordering — the two gate the same edge — only of the question asked at
/// dispatch.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum DepGate {
    /// The value came off the wire, so it is only worth anything if the step
    /// succeeded. A request that failed its status or an assertion captured
    /// nothing, and the name then falls through to whatever older value was
    /// standing in the chain — which is somebody else's live resource.
    Succeeded,
    /// The named value was computed by the step's `# [Gen]` block, *before* the
    /// request left, so it is known whatever the server went on to say. The
    /// gate therefore asks the weaker and truer question: did this step
    /// actually produce this value?
    ///
    /// Weaker on purpose. A client-minted id is the id the teardown wants
    /// whether or not the create came back 500 — the server may well have made
    /// the resource before erroring — and deleting an id we minted ourselves
    /// is either a delete of our own resource or a harmless 404. Inheriting the
    /// capture rule here would skip the teardown over a value that was never in
    /// doubt, leaking exactly the resource it exists to reclaim.
    ///
    /// Still a gate, not a free pass. A step that never ran, or whose `[Gen]`
    /// block failed to evaluate (in which case the send is refused outright and
    /// nothing is generated), produced no value — and a teardown dispatched
    /// then would carry a stale environment value of the same name, which is
    /// the one outcome worth refusing.
    Produced(String),
}

/// One step a cleanup waits on, and the gate that step has to pass.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct CleanupDep {
    step: String,
    gate: DepGate,
}

type PlannedCleanup<'a> = (usize, Option<usize>, &'a FlowNode, String, Vec<String>);
fn order_cleanups(
    planned: Vec<PlannedCleanup<'_>>,
) -> (Vec<PlannedCleanup<'_>>, Vec<String>, Vec<String>) {
    let index: HashMap<&str, usize> = planned
        .iter()
        .enumerate()
        .map(|(i, (_, _, _, step, _))| (step.as_str(), i))
        .collect();
    let n = planned.len();
    let mut waiting = vec![0usize; n];
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, (_, _, _, _, deps)) in planned.iter().enumerate() {
        for d in deps {
            if let Some(&j) = index.get(d.as_str())
                && j != i
            {
                succ[j].push(i);
                waiting[i] += 1;
            }
        }
    }
    let mut done = vec![false; n];
    let mut out_idx: Vec<usize> = Vec::with_capacity(n);
    let mut cyclic: Vec<String> = Vec::new();
    let mut stalled: Vec<String> = Vec::new();
    while out_idx.len() < n {
        let Some(next) = (0..n).find(|&i| !done[i] && waiting[i] == 0) else {
            // A cycle: emit what is left in the order it arrived. The
            // leftovers are the ring *and* everything downstream of it, so
            // name only the members themselves — a cleanup that merely depends
            // on a ring member is well-formed, and telling its author to go
            // break a cycle it is not part of sends them to the wrong line.
            //
            // "In a ring" means the node can be reached from itself. Peeling
            // off the leftovers that have no successor is not the same test: it
            // keeps a node that sits *between* two rings, which has a successor
            // throughout and is in neither.
            let stuck: Vec<usize> = (0..n).filter(|&i| !done[i]).collect();
            let reaches_itself = |from: usize| {
                let mut seen = vec![false; n];
                let mut stack = succ[from].clone();
                while let Some(k) = stack.pop() {
                    if k == from {
                        return true;
                    }
                    if !done[k] && !seen[k] {
                        seen[k] = true;
                        stack.extend(succ[k].iter().copied());
                    }
                }
                false
            };
            cyclic.extend(
                stuck
                    .iter()
                    .filter(|&&i| reaches_itself(i))
                    .map(|&i| planned[i].3.clone()),
            );
            // Every leftover, not just the members. Kahn only stalls on a node
            // still waiting on another leftover, so following those edges
            // backwards through a finite set always reaches a ring: each one of
            // these depends, transitively, on a cleanup that has been refused,
            // and so cannot run either. Reporting only the members left the
            // rest to be dispatched in arrival order — before the very steps
            // they follow.
            stalled.extend(stuck.iter().map(|&i| planned[i].3.clone()));
            out_idx.extend((0..n).filter(|&i| !done[i]));
            break;
        };
        done[next] = true;
        out_idx.push(next);
        for &k in &succ[next] {
            waiting[k] -= 1;
        }
    }
    let mut slots: Vec<Option<PlannedCleanup<'_>>> = planned.into_iter().map(Some).collect();
    let ordered = out_idx
        .into_iter()
        .filter_map(|i| slots[i].take())
        .collect();
    (ordered, cyclic, stalled)
}

/// Decrements the in-flight count and wakes the sleepers if the worker holding
/// it unwinds. See the comment at its only construction site.
struct InFlight<'s> {
    sched: &'s Mutex<Sched>,
    idle: &'s Condvar,
    armed: bool,
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        // The panic happened in the step, which holds no lock, so this mutex is
        // unpoisoned in practice; `if let Ok` rather than `unwrap` only because
        // panicking inside a `Drop` during unwind aborts the process, and a
        // miscounted region is still better than that.
        if let Ok(mut s) = self.sched.lock() {
            s.running -= 1;
        }
        self.idle.notify_all();
    }
}

fn schedule_graph<'a>(
    ctx: &'a RunContext<'a>,
    plan: &super::graph::Plan,
    body: &[FlowNode],
    base: &ExecState,
    degree: usize,
    seed: Option<u64>,
) -> Vec<Option<StepOut>> {
    let n = plan.steps.len();
    // Deduplicated: a step may be named by `DEPENDS` *and* be reachable by an
    // inferred data edge, and counting that pair twice would leave the
    // dependent waiting on an arrival that can only happen once.
    let mut seen = std::collections::HashSet::new();
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut waiting = vec![0usize; n];
    for e in &plan.edges {
        if seen.insert((e.from, e.to)) {
            succ[e.from].push(e.to);
            waiting[e.to] += 1;
        }
    }
    let ready: Vec<usize> = (0..n).filter(|&i| waiting[i] == 0).collect();

    let sched = Mutex::new(Sched {
        waiting,
        ready,
        ok: vec![None; n],
        out: (0..n).map(|_| None).collect(),
        running: 0,
        // Zero is the one state a xorshift generator cannot leave, so a `0`
        // seed would silently mean "no shuffle at all" — the opposite of what
        // was asked for.
        rng: seed.unwrap_or(0) | 1,
        rng_on: seed.is_some(),
    });
    let idle = Condvar::new();

    let work = || {
        loop {
            // Claim a step, resolving any skips along the way, or find that the
            // region is finished. Both decisions need the lock, and building
            // the step's view of the world does too (it reads what its
            // ancestors produced), so it is all done here and the request
            // itself is sent with the lock released.
            let claimed = {
                let mut s = sched.lock().unwrap();
                loop {
                    if let Some(pos) = pick(&mut s) {
                        let idx = s.ready.remove(pos);
                        if let Some(dep) = blocker(&s, plan, idx) {
                            s.out[idx] = Some(skip_out(ctx, plan, body, idx, &dep));
                            // A skip is decided without ever dropping the lock,
                            // so this is the one path that can grow the ready
                            // set with no matching wake-up: the worker simply
                            // goes back round and claims one itself. Today that
                            // strands nothing, because a skip always propagates
                            // — every step it releases has this one as a
                            // predecessor, so each is skipped in turn by the
                            // same loop and none of them would have made a
                            // request. Waking here anyway keeps the scheduler's
                            // invariant local: work reaching the ready set
                            // always wakes the sleepers, whoever put it there.
                            if finish(&mut s, &succ, idx, false) {
                                idle.notify_all();
                            }
                            continue;
                        }
                        let state = view_for(plan, base, &s, idx);
                        s.running += 1;
                        break Some((idx, state));
                    }
                    if s.running == 0 {
                        break None;
                    }
                    s = idle.wait(s).unwrap();
                }
            };
            let Some((idx, state)) = claimed else {
                // Nothing left and nothing in flight: every worker can leave,
                // including the ones asleep waiting for work that will never
                // come.
                idle.notify_all();
                break;
            };

            // A step that panics must not leave the region counted as busy.
            // Every other worker would then sleep on the condvar waiting for an
            // arrival that can never come, and `thread::scope` would block
            // joining those sleepers instead of propagating the panic — turning
            // a crash into a hang, which is the one failure a CI job cannot
            // diagnose.
            let mut flight = InFlight {
                sched: &sched,
                idle: &idle,
                armed: true,
            };
            let out = run_step(ctx, plan, body, idx, state);

            let mut s = sched.lock().unwrap();
            let ok = out.ok;
            s.out[idx] = Some(out);
            s.running -= 1;
            flight.armed = false;
            finish(&mut s, &succ, idx, ok);
            drop(s);
            idle.notify_all();
        }
    };

    if degree <= 1 {
        work();
    } else {
        std::thread::scope(|sc| {
            for _ in 0..degree {
                sc.spawn(work);
            }
        });
    }

    let sched = sched.into_inner().unwrap();
    sched.out
}

/// Choose a position in the ready set, or `None` when it is empty.
fn pick(s: &mut Sched) -> Option<usize> {
    if s.ready.is_empty() {
        return None;
    }
    if !s.rng_on {
        return Some(0);
    }
    let mut x = s.rng;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    s.rng = x;
    Some((x % s.ready.len() as u64) as usize)
}

/// The dependency that stops `idx` running, if any.
///
/// Only the *direct* predecessors are checked, which is enough to skip
/// recursively: a step is claimed only once every predecessor has been decided,
/// and a skipped one is recorded as not-succeeded like a failed one.
fn blocker(s: &Sched, plan: &super::graph::Plan, idx: usize) -> Option<String> {
    plan.incoming(idx)
        .into_iter()
        .find(|e| !s.ok[e.from].unwrap_or(false))
        .map(|e| plan.steps[e.from].name.clone())
}

/// Record a decision and release whatever was waiting on it. Reports whether
/// anything reached the ready set, so a caller holding the lock knows if there
/// is now work a sleeping worker should be woken for.
fn finish(s: &mut Sched, succ: &[Vec<usize>], idx: usize, ok: bool) -> bool {
    s.ok[idx] = Some(ok);
    let mut released = false;
    for &to in &succ[idx] {
        s.waiting[to] -= 1;
        if s.waiting[to] == 0 {
            // Kept sorted so "earliest written" is `ready[0]` without a scan,
            // and so the ready set itself doesn't depend on completion order.
            let at = s.ready.partition_point(|&i| i < to);
            s.ready.insert(at, to);
            released = true;
        }
    }
    released
}

/// The execution state one step sees: the region's entry state plus exactly
/// what its ancestors produced, in execution order (the flat capture map is
/// last-writer-wins, so "last" has to mean the same thing here as it does
/// outside a region).
fn view_for(plan: &super::graph::Plan, base: &ExecState, s: &Sched, idx: usize) -> ExecState {
    let mut st = base.clone();
    for anc in plan.ancestors(idx) {
        let Some(out) = &s.out[anc] else { continue };
        st.step_captures
            .insert(plan.steps[anc].name.clone(), out.produced.clone());
        for (k, v) in out.produced.iter() {
            st.captures.insert(k.clone(), v.clone());
            st.capture_owner
                .insert(k.clone(), plan.steps[anc].name.clone());
        }
    }
    st
}

/// The verdict for a step that was never sent.
fn skip_out(
    ctx: &RunContext<'_>,
    plan: &super::graph::Plan,
    body: &[FlowNode],
    idx: usize,
    dep: &str,
) -> StepOut {
    let step = &plan.steps[idx];
    let mut out = StepOut {
        produced: crate::report::produced::Produced::default(),
        ok: false,
        was_skipped: true,
        request: step.request.clone(),
        cells: HashMap::new(),
        columns: Vec::new(),
        timing_columns: Vec::new(),
        duration_columns: Vec::new(),
        column_sources: Vec::new(),
        errors: Vec::new(),
        warnings: Vec::new(),
    };
    // The row still gets a cell, and it says *skipped* rather than being left
    // blank: an empty cell is indistinguishable from a request that returned
    // nothing, and the whole point of the verdict is that the reader must not
    // mistake this for a pass.
    if let FlowNode::Report(ReportStmt::Request { .. }) = &body[step.written] {
        let key = format!("{}.Error", step.name);
        out.cells.insert(
            key.clone(),
            crate::i18n::fill(ctx.strings.run_step_skipped, &[dep]),
        );
        out.columns.push(key);
    }
    out
}

/// Run one step on a forked [`Exec`], so that steps running at the same time
/// cannot see each other's captures — the visibility rule and the ordering rule
/// are the same rule.
fn run_step(
    ctx: &RunContext<'_>,
    plan: &super::graph::Plan,
    body: &[FlowNode],
    idx: usize,
    state: ExecState,
) -> StepOut {
    let step = &plan.steps[idx];
    let mut ex = Exec::from_state(ctx, state);
    let mut cells = HashMap::new();
    match &body[step.written] {
        FlowNode::Request {
            name, alias, using, ..
        } => {
            ex.run_request(name, alias.as_deref(), using);
        }
        FlowNode::Report(stmt) => {
            for (k, v) in ex.eval_report(stmt) {
                ex.note_column(&k);
                cells.insert(k, v);
            }
        }
        // Validation confines a region to requests; anything else here is a
        // node that check let through, so skipping it is the conservative
        // choice over guessing where it belongs in the order.
        _ => {}
    }
    StepOut {
        produced: ex
            .step_captures
            .get(&step.name)
            .cloned()
            .unwrap_or_default(),
        // A node that ran nothing (the arm above) never records a verdict. It
        // counts as succeeded: it cannot have failed, and treating it as a
        // failure would skip everything written after it.
        ok: ex.step_ok.get(&step.name).copied().unwrap_or(true),
        was_skipped: false,
        request: step.request.clone(),
        cells,
        columns: ex.column_order,
        timing_columns: ex.timing_columns,
        duration_columns: ex.duration_columns,
        column_sources: ex.column_sources,
        errors: ex.errors,
        warnings: ex.warnings,
    }
}

impl<'a> Exec<'a> {
    fn new(ctx: &'a RunContext<'a>) -> Self {
        Exec {
            ctx,
            interrupted: false,
            unfinished_rows: Vec::new(),
            selection: None,
            scopes: vec![HashMap::new()],
            lists: HashMap::new(),
            captures: HashMap::new(),
            step_captures: HashMap::new(),
            capture_owner: HashMap::new(),
            step_ok: HashMap::new(),
            step_order: Vec::new(),
            step_request: HashMap::new(),
            key_parts: Vec::new(),
            path: Vec::new(),
            target: None,
            role: RowRole::Unknown,
            comparison: None,
            target_env: None,
            broadcast: HashMap::new(),
            column_order: Vec::new(),
            timing_columns: Vec::new(),
            duration_columns: Vec::new(),
            column_sources: Vec::new(),
            errors: Vec::new(),
            skipped: Vec::new(),
            warnings: Vec::new(),
            role_targets: HashMap::new(),
            baseline_show: Vec::new(),
            inherited_errors: Vec::new(),
            inherited_error_origins: Vec::new(),
            borrowed_errors: Vec::new(),
            source_path: None,
            cache_root: None,
            cache_pool: Arc::new(Mutex::new(HashMap::new())),
            cache_bindings: HashMap::new(),
            last_failure: Failure::default(),
            recoveries: Vec::new(),
            recovery_refs: Arc::new(Vec::new()),
        }
    }

    /// Snapshot the cloneable execution state (everything except the run-output
    /// accumulators). Used to fork independent iterations for a `PARALLEL` loop
    /// and to isolate each iteration's variable/capture scope.
    fn to_state(&self) -> ExecState {
        ExecState {
            source_path: self.source_path.clone(),
            cache_root: self.cache_root.clone(),
            cache_pool: self.cache_pool.clone(),
            cache_bindings: self.cache_bindings.clone(),
            last_failure: self.last_failure.clone(),
            recoveries: self.recoveries.clone(),
            recovery_refs: self.recovery_refs.clone(),
            selection: self.selection.clone(),
            scopes: self.scopes.clone(),
            lists: self.lists.clone(),
            captures: self.captures.clone(),
            step_captures: self.step_captures.clone(),
            capture_owner: self.capture_owner.clone(),
            step_ok: self.step_ok.clone(),
            step_order: self.step_order.clone(),
            step_request: self.step_request.clone(),
            key_parts: self.key_parts.clone(),
            path: self.path.clone(),
            target: self.target.clone(),
            role: self.role,
            comparison: self.comparison.clone(),
            target_env: self.target_env.clone(),
            broadcast: self.broadcast.clone(),
            baseline_show: self.baseline_show.clone(),
            // Everything this scope has already raised travels *into* the fork
            // as context: an error raised before a loop is the reason every row
            // the loop produces is wrong, and a row that streamed clean while
            // the request feeding it had failed is the same lie the exit code
            // used to tell. It is context, not ownership — the errors stay
            // where they were raised in the run's own flat list, and only the
            // rows' attribution is widened.
            //
            // A *sibling* loop's errors are the exception, which is why this
            // reads `scope_errors` rather than the flat list. Two loops one
            // after the other are two independent sets of rows; the first
            // loop's failures were merged up into this scope's list only so the
            // run reports them once, and widening them to the second loop's
            // rows would blame every row of the second for what happened in the
            // first.
            inherited_errors: self
                .inherited_errors
                .iter()
                .chain(self.scope_errors())
                .cloned()
                .collect(),
            inherited_error_origins: if self.selection.as_ref().is_some_and(|s| s.inspect) {
                self.inherited_error_origins
                    .iter()
                    .cloned()
                    .chain(self.scope_errors().map(|e| (self.path.clone(), e.clone())))
                    .collect()
            } else {
                Vec::new()
            },
        }
    }

    /// The errors this scope raised itself: the flat list minus the spans a
    /// finished loop's iterations contributed (see
    /// [`borrowed_errors`](Self::borrowed_errors)). Order is preserved, because
    /// an error list a reader scans is in the order the run raised them.
    fn scope_errors(&self) -> impl Iterator<Item = &String> {
        self.errors.iter().enumerate().filter_map(|(i, e)| {
            (!self
                .borrowed_errors
                .iter()
                .any(|&(from, to)| i >= from && i < to))
            .then_some(e)
        })
    }

    /// Build a fresh [`Exec`] from a snapshot (with empty output accumulators) —
    /// the seed for one forked loop iteration.
    fn from_state(ctx: &'a RunContext<'a>, state: ExecState) -> Self {
        Exec {
            ctx,
            source_path: state.source_path,
            cache_root: state.cache_root,
            cache_pool: state.cache_pool,
            cache_bindings: state.cache_bindings,
            last_failure: state.last_failure,
            recoveries: state.recoveries,
            recovery_refs: state.recovery_refs,
            interrupted: false,
            unfinished_rows: Vec::new(),
            selection: state.selection,
            scopes: state.scopes,
            lists: state.lists,
            captures: state.captures,
            step_captures: state.step_captures,
            capture_owner: state.capture_owner,
            step_ok: state.step_ok,
            step_order: state.step_order,
            step_request: state.step_request,
            key_parts: state.key_parts,
            path: state.path,
            target: state.target,
            role: state.role,
            comparison: state.comparison,
            target_env: state.target_env,
            broadcast: state.broadcast,
            inherited_errors: state.inherited_errors,
            inherited_error_origins: state.inherited_error_origins,
            borrowed_errors: Vec::new(),
            column_order: Vec::new(),
            timing_columns: Vec::new(),
            duration_columns: Vec::new(),
            column_sources: Vec::new(),
            errors: Vec::new(),
            skipped: Vec::new(),
            warnings: Vec::new(),
            role_targets: HashMap::new(),
            baseline_show: state.baseline_show,
        }
    }

    /// Which iterations of the loop at `node_index` (in the current block) this
    /// run should execute, out of `count`: all of them for an unrestricted run,
    /// the ones a [`RowSelection`] pattern passes through otherwise, and `None`
    /// when no selected row lies inside this loop at all — so the loop is
    /// skipped whole, snapshot rows included.
    fn selected_iterations(&self, node_index: usize, count: usize) -> Option<Vec<usize>> {
        let Some(sel) = &self.selection else {
            return Some((0..count).collect());
        };
        let depth = self.path.len();
        let mut reached = false;
        let mut picked = std::collections::BTreeSet::new();
        for pattern in &sel.patterns {
            let Some(&(n, iteration)) = pattern.get(depth) else {
                continue;
            };
            let on_path = n == node_index
                && pattern
                    .iter()
                    .zip(&self.path)
                    .all(|(&(pn, pi), &(cn, ci))| pn == cn && pi.is_none_or(|pi| pi == ci));
            if !on_path {
                continue;
            }
            reached = true;
            match iteration {
                None => return Some((0..count).collect()),
                Some(i) if i < count => {
                    picked.insert(i);
                }
                Some(_) => {}
            }
        }
        reached.then(|| picked.into_iter().collect())
    }

    /// The effective `PARALLEL` worker count for a loop marked with `spec`:
    /// `PARALLEL(n)` → `n`; bare `PARALLEL` → `PRELUDE_MAX_PARALLEL` (default
    /// [`DEFAULT_MAX_PARALLEL`]). Clamped to `1..=count` (never more workers than
    /// iterations).
    fn parallel_degree(&self, spec: &ParallelSpec, count: usize) -> usize {
        let want = spec.degree.map(|d| d as usize).unwrap_or_else(|| {
            self.lookup("PRELUDE_MAX_PARALLEL")
                .and_then(|v| v.parse().ok())
                .unwrap_or(DEFAULT_MAX_PARALLEL)
        });
        want.clamp(1, count.max(1))
    }

    /// The variables visible for `columns:`/`REPORT (var)` — every layer except
    /// captures, low → high (base env, `ENVS` target env, then scope frames).
    fn visible_vars(&self) -> HashMap<String, String> {
        let mut m = self.ctx.base_vars.clone();
        if let Some(env) = &self.target_env {
            for (k, v) in env {
                m.insert(k.clone(), v.clone());
            }
        }
        for frame in &self.scopes {
            for (k, v) in frame {
                m.insert(k.clone(), v.clone());
            }
        }
        m
    }

    /// The full substitution map (precedence, low → high): global+pinned →
    /// `ENVS` env → flow assigns/loop binds → captures. Captures win, matching
    /// the resolved precedence in the design plan.
    fn vars_for(&self) -> HashMap<String, String> {
        let mut m = self.visible_vars();
        for (k, v) in &self.captures {
            m.insert(k.clone(), v.clone());
        }
        for (name, binding) in &self.cache_bindings {
            let FlowNode::Cache { persist, .. } = &binding.definition else {
                continue;
            };
            let state = binding.state.lock().expect("cache state poisoned");
            for key in persist {
                if self.capture_owner.get(key) == Some(name) {
                    if let Some(v) = state
                        .as_ref()
                        .and_then(|e| e.values.as_ref())
                        .and_then(|v| v.get(key))
                    {
                        m.insert(key.clone(), v.clone());
                    } else {
                        m.remove(key);
                    }
                }
            }
        }
        m
    }

    fn request_vars(&self, qualified: bool) -> HashMap<String, String> {
        let mut vars = if qualified {
            self.vars_for_source()
        } else {
            self.vars_for()
        };
        if let Some(bindings) = self
            .selection
            .as_ref()
            .and_then(|s| s.bindings.get(&self.path))
        {
            if qualified {
                for (key, value) in &mut vars {
                    if let Some((_, name)) = key.rsplit_once('.')
                        && let Some(replacement) = bindings.get(name)
                    {
                        *value = replacement.clone();
                    }
                }
            }
            vars.extend(bindings.clone());
        }
        if let Some(unknown) = self.ctx.runner.dependency_probe() {
            for name in unknown {
                vars.insert(name.clone(), format!("{{{{{name}}}}}"));
            }
        }
        vars
    }

    /// [`Exec::vars_for`] plus the `step.var` names.
    ///
    /// Only for substituting **PaperTrail's own text** — `USING(…)` values,
    /// computed columns, producer paths. Hurl never sees these: its expression
    /// grammar has no dotted path, so `{{oauth2.token}}` inside a `.hurl` would
    /// be a parse error rather than a lookup that misses. That asymmetry is the
    /// whole reason qualification lives at the call site: request text stays
    /// ordinary, standalone-runnable Hurl.
    fn vars_for_source(&self) -> HashMap<String, String> {
        let mut m = self.vars_for();
        // A dotted name means one thing in PaperTrail source: step, then
        // capture. `.vars` keys are not restricted to identifiers, so an
        // environment could carry a flat `login.token` — and left in the map it
        // would answer `{{login.token}}` whenever the step `login` had *not*
        // captured a token, which is exactly when the reference must fail.
        // Silently sending a stale credential is the worst available outcome,
        // so the qualified namespace is kept to itself.
        m.retain(|k, _| !k.contains('.'));
        for (step, caps) in &self.step_captures {
            for (k, v) in caps.iter() {
                m.insert(format!("{step}.{k}"), v.clone());
            }
        }
        for (name, binding) in &self.cache_bindings {
            let state = binding.state.lock().expect("cache state poisoned");
            if let FlowNode::Cache { persist, .. } = &binding.definition {
                for key in persist {
                    let qualified = format!("{name}.{key}");
                    if let Some(value) = state
                        .as_ref()
                        .and_then(|e| e.values.as_ref())
                        .and_then(|v| v.get(key))
                    {
                        m.insert(qualified, value.clone());
                    } else {
                        m.remove(&qualified);
                    }
                }
            }
        }
        for (name, failure) in &self.recoveries {
            m.retain(|k, _| !k.starts_with(&format!("{name}.")));
            m.insert(name.clone(), failure.message.clone());
            for key in self.recovery_refs.iter() {
                if let Some(field) = key.strip_prefix(&format!("{name}."))
                    && let Some(value) = failure.field(field)
                {
                    m.insert(key.clone(), value);
                }
            }
        }
        m
    }

    /// Thread one request's captures forward: into the flat chain, and under
    /// the step's own name so a later reference can disambiguate.
    fn record_captures(&mut self, step: &str, captures: &[(String, String)]) {
        self.record_values(
            step,
            captures,
            crate::report::produced::Provenance::Captured,
        );
    }

    fn record_values(
        &mut self,
        step: &str,
        captures: &[(String, String)],
        how: crate::report::produced::Provenance,
    ) {
        let own = self.step_captures.entry(step.to_string()).or_default();
        for (k, v) in captures {
            match how {
                crate::report::produced::Provenance::Captured => own.record_captured(k, v),
                crate::report::produced::Provenance::Generated => own.record_generated(k, v),
            }
        }
        for (k, v) in captures {
            self.captures.insert(k.clone(), v.clone());
            self.capture_owner.insert(k.clone(), step.to_string());
        }
    }

    /// Thread one request's `[Gen]` values forward, exactly where its captures
    /// go.
    ///
    /// Called *before* [`record_captures`](Self::record_captures) at every
    /// dispatch, so a request that generates a name and then captures the same
    /// name resolves downstream to what the response said. The generated value
    /// is the guess the request went out with; the captured one is what came
    /// back, and the later writer has to be the one that wins — the other order
    /// would clobber the server's canonical id with the client's placeholder.
    ///
    /// Recorded whether or not the send succeeded, because a `[Gen]` row is
    /// evaluated before the request leaves: the value is a fact about what was
    /// sent, and a teardown holding it is holding the right one even when the
    /// send came back 500. What the failure changes is whether the *resource*
    /// exists, which is a question about gating — see [`DepGate`].
    fn record_generated(&mut self, step: &str, generated: &HashMap<String, String>) {
        if generated.is_empty() {
            return;
        }
        let mut pairs: Vec<(String, String)> = generated
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        // A map has no order and two names never collide within one block, but
        // sorting keeps the recorded sequence reproducible for anything that
        // replays it.
        pairs.sort();
        self.record_values(step, &pairs, crate::report::produced::Provenance::Generated);
        // Which value answered, not which clause was written. A request may
        // declare a `[Gen]` row *and* a capture for the same name — mint an id
        // client-side, then read the server's canonical one back — and when the
        // send fails the capture never fires, leaving the generated value
        // standing as the live one. Reading the gate off the declared clauses
        // called that a capture, required the step to have succeeded, and
        // skipped the teardown for a resource the request may well have
        // created.
    }

    /// Record whether a step succeeded.
    ///
    /// "Succeeded" is the runner's own verdict for the entry — status, asserts
    /// and transport all satisfied — and a step that never got as far as being
    /// sent counts as failed, because the one thing that must not follow from a
    /// missing result is that everything downstream is safe to run.
    fn note_step(&mut self, step: &str, request: &str, ok: bool) {
        if self.step_ok.insert(step.to_string(), ok).is_none() {
            self.step_order.push(step.to_string());
        }
        self.step_request
            .insert(step.to_string(), request.to_string());
    }

    /// Look up a single variable across the full precedence stack.
    fn lookup(&self, key: &str) -> Option<String> {
        if self.cache_bindings.values().any(|b| {
            matches!(&b.definition, FlowNode::Cache { persist, .. } if persist.iter().any(|n| n == key))
        }) || key.contains('.') {
            return self.vars_for_source().get(key).cloned();
        }
        if let Some((step, var)) = key.split_once('.')
            && let Some(v) = self.step_captures.get(step).and_then(|c| c.get(var))
        {
            return Some(v.clone());
        }
        if let Some(v) = self.captures.get(key) {
            return Some(v.clone());
        }
        for frame in self.scopes.iter().rev() {
            if let Some(v) = frame.get(key) {
                return Some(v.clone());
            }
        }
        if let Some(env) = &self.target_env
            && let Some(v) = env.get(key)
        {
            return Some(v.clone());
        }
        self.ctx.base_vars.get(key).cloned()
    }

    /// Set a variable in the current (innermost) scope frame.
    fn set_var(&mut self, key: &str, value: String) {
        self.scopes
            .last_mut()
            .expect("scope stack is never empty")
            .insert(key.to_string(), value);
    }

    /// The current effective default response format.
    fn default_response_fmt(&self) -> ResponseFmt {
        match self.lookup("PRELUDE_RESPONSE_FORMAT") {
            Some(v) if v.eq_ignore_ascii_case("raw") => ResponseFmt::Raw,
            _ => ResponseFmt::Pretty,
        }
    }

    fn note_column(&mut self, key: &str) {
        if !self.column_order.iter().any(|c| c == key) {
            self.column_order.push(key.to_string());
        }
    }

    /// Record that `key` holds a timing measurement, so the comparison phase can
    /// leave it out of the diff no matter what the column is called.
    fn note_timing_column(&mut self, key: &str) {
        if !self.timing_columns.iter().any(|c| c == key) {
            self.timing_columns.push(key.to_string());
        }
    }

    /// Record that `key` holds a request's *total* elapsed time, so a writer
    /// asking how long a row took can add up the totals without also adding
    /// the setup/wait/download slices of the same request.
    fn note_duration_column(&mut self, key: &str) {
        if !self.duration_columns.iter().any(|c| c == key) {
            self.duration_columns.push(key.to_string());
        }
    }

    /// Record that the column `key` is a field written under a name of its own,
    /// renamed from the query `query`, so the comparison's copied baseline
    /// column — which is named after the query — can be paired back up with it.
    /// See [`ReportResult::column_sources`].
    fn note_column_source(&mut self, key: &str, query: &str) {
        if !self.column_sources.iter().any(|(c, _)| c == key) {
            self.column_sources
                .push((key.to_string(), query.to_string()));
        }
    }

    /// Walk a block, returning the rows it produces. This-level `REPORT` cells
    /// are accumulated and either broadcast into the rows produced by nested
    /// loops or, when the block has no loop, emitted as a single row.
    fn exec_block(&mut self, nodes: &[FlowNode]) -> Vec<ReportRow> {
        // Where this block's errors start, so the row it emits can be announced
        // with the errors *it* raised rather than with whatever the run has
        // accumulated so far (see `RowEvent::Completed`). A fork starts with an
        // empty list, so on a `PARALLEL` iteration the mark is simply 0.
        let err_mark = self.errors.len();
        // A block with no nested loop emits exactly one row (a "leaf" block).
        // Signal that row's slot as "running" up front — before any of its
        // requests are sent — so a streaming front-end shows it in flight.
        let is_leaf = !nodes
            .iter()
            .any(|n| matches!(n, FlowNode::ForEach { .. } | FlowNode::ForEnvs { .. }));
        if is_leaf && let Some(sink) = self.ctx.sink {
            sink(RowEvent::Started(&self.path));
        }
        let mut own: HashMap<String, String> = HashMap::new();
        let mut child_rows: Vec<ReportRow> = Vec::new();
        let mut has_loop = false;
        // Cleanups are collected as they are passed and run once the block is
        // finished, so a teardown is written beside the thing it tears down
        // rather than at the far end of the flow.
        let mut cleanups: Vec<&FlowNode> = Vec::new();

        for (node_index, node) in nodes.iter().enumerate() {
            if self.interrupted {
                break;
            }
            match node {
                // Comments are carried through the AST so edits don't delete
                // them; they do nothing at run time.
                FlowNode::Comment(_) => {}
                FlowNode::Assign { key, value } => {
                    let v = substitute(&unquote(value), &self.vars_for_source());
                    self.set_var(key, v);
                }
                FlowNode::ListDecl { name, producer } => {
                    self.lists.insert(name.clone(), producer.clone());
                }
                // A parameter binds exactly like an assignment of the value
                // this run chose for it, falling back to the declared default.
                // The value is already unquoted by the parser, so unlike an
                // `Assign` (whose value is the raw rest of the line) it only
                // needs interpolating.
                //
                // A value that can't be used (a required parameter nobody
                // supplied, a choice that isn't on the list) is recorded as a
                // run error and the name is left unset rather than bound to an
                // empty string: a report of plausible-looking rows built from
                // a URL with a hole in it is worse than one that says why it
                // couldn't run.
                FlowNode::Param(p) => {
                    match super::params::value_for(p, &self.ctx.params, self.ctx.strings) {
                        Ok(raw) => {
                            let v = substitute(&raw, &self.vars_for_source());
                            self.set_var(&p.name, v);
                        }
                        Err(e) => self.errors.push(e),
                    }
                }
                FlowNode::Request {
                    name, alias, using, ..
                } => {
                    self.run_request(name, alias.as_deref(), using);
                }
                FlowNode::Report(stmt) => {
                    let cells = self.eval_report(stmt);
                    for (k, v) in cells {
                        self.note_column(&k);
                        own.insert(k, v);
                    }
                }
                FlowNode::ForEach {
                    pattern,
                    producer,
                    body,
                    parallel,
                } => {
                    has_loop = true;
                    child_rows.extend(self.run_for_each(
                        node_index,
                        pattern,
                        producer,
                        body,
                        parallel.as_ref(),
                        &own,
                    ));
                }
                FlowNode::ForEnvs {
                    var,
                    clause,
                    body,
                    parallel,
                } => {
                    has_loop = true;
                    child_rows.extend(self.run_for_envs(
                        node_index,
                        var,
                        clause,
                        body,
                        parallel.as_ref(),
                        &own,
                    ));
                }
                // A region reorders its body and nothing else: its steps emit
                // their cells into this block's row exactly as they would have
                // written inline. Wrapping a sequential block in `GRAPH … END`
                // has to be observable only through ordering, or the migration
                // path onto the feature doesn't exist.
                FlowNode::Graph { body, parallel, .. } => {
                    self.run_graph(body, parallel.as_ref(), &mut own)
                }
                FlowNode::Cleanup { .. } => cleanups.push(node),
                FlowNode::Cache { .. } | FlowNode::CacheOp { .. } => {
                    let mark = self.errors.len();
                    self.exec_cache(node);
                    if self.errors.len() != mark {
                        break;
                    }
                }
                FlowNode::Branch { .. } => self.exec_branch(node, &mut own, None),
                FlowNode::Rethrow if self.ctx.runner.dependency_probe().is_some() => {}
                FlowNode::Rethrow => self
                    .errors
                    .push(self.ctx.strings.run_rethrow_outside.into()),
            }
        }

        self.run_cleanups(&cleanups);
        if has_loop {
            for row in &mut child_rows {
                for (k, v) in &own {
                    row.cells.entry(k.clone()).or_insert_with(|| v.clone());
                }
            }
            child_rows
        } else if self.interrupted {
            if is_leaf {
                self.unfinished_rows.push(self.make_row(own, err_mark));
            }
            Vec::new()
        } else {
            vec![self.emit_row(own, err_mark)]
        }
    }

    fn eval_condition(&self, condition: &super::flow::Condition) -> Result<bool, String> {
        use super::flow::Condition;
        match condition {
            Condition::Equal {
                left,
                right,
                negate,
            } => {
                let vars = self.request_vars(true);
                for value in [left, right] {
                    for key in crate::environment::referenced_keys(value) {
                        if !vars.contains_key(&key) {
                            return Err(crate::i18n::fill(
                                self.ctx.strings.run_conditional_undefined,
                                &[&key],
                            ));
                        }
                    }
                }
                Ok((substitute(left, &vars) == substitute(right, &vars)) != *negate)
            }
            Condition::And(a, b) => Ok(self.eval_condition(a)? && self.eval_condition(b)?),
            Condition::Or(a, b) => Ok(self.eval_condition(a)? || self.eval_condition(b)?),
        }
    }

    fn stopped(&self) -> bool {
        self.ctx.cancel.is_some_and(Cancel::stopped) || self.ctx.runner.cancelled()
    }

    fn cache_error(&mut self, name: &str, error: &str) {
        self.errors.push(crate::i18n::fill(
            self.ctx.strings.cache_error,
            &[name, error],
        ));
        if self.stopped() {
            self.interrupted = true;
        }
    }

    fn cache_text(&self, text: &str) -> Result<String, String> {
        let vars = self.request_vars(true);
        for key in template_refs(text) {
            if !vars.contains_key(&key) {
                return Err(format!("undefined cache input '{key}'"));
            }
        }
        let result = substitute(text, &vars);
        if result.contains("{{") {
            return Err("unresolved cache input".into());
        }
        Ok(result)
    }

    fn cache_binding(&self, node: &FlowNode) -> Result<CacheBinding, String> {
        let FlowNode::Cache {
            name,
            namespace,
            keys,
            files,
            persist,
            body,
        } = node
        else {
            return Err("expected cache declaration".into());
        };
        let scope = if let Some(namespace) = namespace {
            format!("namespace:{}", self.cache_text(namespace)?)
        } else {
            let path = self
                .source_path
                .as_ref()
                .ok_or("unsaved trails require a cache NAMESPACE")?;
            format!(
                "script:{}",
                path.canonicalize().map_err(|e| e.to_string())?.display()
            )
        };
        let mut environment: BTreeMap<_, _> = self.ctx.base_vars.clone().into_iter().collect();
        if let Some(target) = &self.target_env {
            environment.extend(target.clone());
        }
        let container = super::cache::digest(
            &serde_json::to_vec(&(scope, environment)).map_err(|e| e.to_string())?,
        );
        let keys = keys
            .iter()
            .map(|s| self.cache_text(s))
            .collect::<Result<Vec<_>, _>>()?;
        let files = files
            .iter()
            .map(|s| {
                let raw = PathBuf::from(self.cache_text(s)?);
                let path = if raw.is_absolute() {
                    raw
                } else {
                    self.ctx
                        .root
                        .clone()
                        .unwrap_or(std::env::current_dir().map_err(|e| e.to_string())?)
                        .join(raw)
                };
                let hash = super::cache::file_digest(&path)?;
                Ok((path, hash))
            })
            .collect::<Result<Vec<_>, String>>()?;
        fn request_sources(
            nodes: &[FlowNode],
            ctx: &RunContext,
            out: &mut Vec<String>,
        ) -> Result<(), String> {
            for node in nodes {
                match node {
                    FlowNode::Request { name, .. } => {
                        out.push(
                            resolve_qualified(ctx.entries, ctx.helpers, name)
                                .ok_or_else(|| format!("unresolved preparation request '{name}'"))?
                                .to_hurl(),
                        );
                    }
                    FlowNode::Branch {
                        body, alternative, ..
                    } => {
                        request_sources(body, ctx, out)?;
                        request_sources(alternative, ctx, out)?;
                    }
                    _ => {}
                }
            }
            Ok(())
        }
        let mut requests = Vec::new();
        request_sources(body, self.ctx, &mut requests)?;
        let preparation = ReportFlow {
            nodes: body.clone(),
            ..Default::default()
        }
        .to_text();
        let hashes: Vec<_> = files.iter().map(|(_, hash)| hash).collect();
        let entry = super::cache::digest(
            &serde_json::to_vec(&(name, preparation, requests, persist, keys, hashes))
                .map_err(|e| e.to_string())?,
        );
        let root = match &self.cache_root {
            Some(root) => root.clone(),
            None => super::cache::root()?,
        };
        let path = root.join(container).join(format!("{entry}.json"));
        let state = self
            .cache_pool
            .lock()
            .expect("cache pool poisoned")
            .entry(path.clone())
            .or_insert_with(|| Arc::new(Mutex::new(None)))
            .clone();
        Ok(CacheBinding {
            definition: node.clone(),
            path,
            files,
            scopes: self.scopes.clone(),
            state,
            observed: None,
        })
    }

    fn exec_cache(&mut self, node: &FlowNode) {
        if self.ctx.runner.offline() {
            // Dependency discovery visits preparation requests; ordinary
            // projection needs no outputs from a cache and must not read it.
            if self.ctx.runner.dependency_probe().is_some()
                && let FlowNode::Cache { body, .. } = node
            {
                let mut probe = Self::from_state(self.ctx, self.to_state());
                probe.exec_inline(body, &mut HashMap::new(), None);
                self.errors.extend(probe.errors);
            }
            return;
        }
        let (name, op) = match node {
            FlowNode::Cache { name, .. } => (name, None),
            FlowNode::CacheOp { name, refresh } => (name, Some(*refresh)),
            _ => return,
        };
        self.last_failure = Failure::default();
        let binding = if op.is_none() {
            self.cache_binding(node)
        } else {
            self.cache_bindings
                .get(name)
                .cloned()
                .ok_or_else(|| format!("cache '{name}' has not been evaluated in this scope"))
        };
        let mut binding = match binding {
            Ok(binding) => binding,
            Err(error) => {
                self.cache_error(name, &error);
                return;
            }
        };
        let result = self.update_cache(name, &mut binding, op);
        self.cache_bindings.insert(name.clone(), binding);
        if let Err(error) = result {
            self.cache_error(name, &error);
        }
    }

    fn update_cache(
        &mut self,
        name: &str,
        binding: &mut CacheBinding,
        op: Option<bool>,
    ) -> Result<(), String> {
        let FlowNode::Cache { persist, body, .. } = &binding.definition else {
            return Err("invalid cache binding".into());
        };
        for (file, expected) in &binding.files {
            if &super::cache::file_digest(file)? != expected {
                return Err(format!(
                    "cache input {} changed; restart the run",
                    file.display()
                ));
            }
        }
        let locked = super::cache::LockedEntry::acquire(&binding.path, || self.stopped())?;
        let existing = locked.read(persist)?;
        let hit = op.is_none() && existing.as_ref().is_some_and(|e| e.values.is_some());
        let replacement = existing.as_ref().is_some_and(|e| {
            e.values.is_some()
                && binding
                    .observed
                    .as_ref()
                    .is_some_and(|old| old != &e.generation)
        });
        if op == Some(false) {
            // A stale worker must not invalidate a newer published entry.
            let next = if replacement {
                existing.unwrap()
            } else {
                let next = super::cache::Entry::new(None);
                locked.write(&next)?;
                next
            };
            *binding.state.lock().expect("cache state poisoned") = Some(next);
            for key in persist {
                if self
                    .capture_owner
                    .get(key)
                    .is_none_or(|owner| owner == name)
                {
                    self.captures.remove(key);
                    self.capture_owner.insert(key.clone(), name.to_string());
                }
            }
            self.warnings.push(crate::i18n::fill(
                self.ctx.strings.cache_event,
                &[
                    name,
                    if replacement {
                        self.ctx.strings.cache_hit
                    } else {
                        self.ctx.strings.cache_invalidated
                    },
                ],
            ));
            return Ok(());
        }
        let entry = if (op.is_none() || replacement)
            && existing.as_ref().is_some_and(|e| e.values.is_some())
        {
            existing.unwrap()
        } else {
            let invalid = super::cache::Entry::new(None);
            locked.write(&invalid)?;
            *binding.state.lock().expect("cache state poisoned") = Some(invalid);
            for key in persist {
                if self
                    .capture_owner
                    .get(key)
                    .is_none_or(|owner| owner == name)
                {
                    self.captures.remove(key);
                    self.capture_owner.insert(key.clone(), name.to_string());
                }
            }
            let mut preparation = Self::from_state(self.ctx, self.to_state());
            preparation.scopes = binding.scopes.clone();
            preparation.cache_bindings.remove(name);
            preparation.inherited_errors.clear();
            preparation.inherited_error_origins.clear();
            for key in persist {
                preparation.captures.remove(key);
                preparation.capture_owner.remove(key);
            }
            let mut prepared = HashMap::new();
            preparation.exec_inline(body, &mut prepared, None);
            if preparation.stopped() || preparation.interrupted {
                self.interrupted = true;
                return Err(self.ctx.strings.cache_interrupted.into());
            }
            if !preparation.errors.is_empty() {
                self.last_failure = preparation.last_failure;
                return Err(preparation.errors.join("\n"));
            }
            let mut values = BTreeMap::new();
            for key in persist {
                let value = preparation
                    .captures
                    .get(key)
                    .filter(|v| !v.trim().is_empty() && !v.contains("{{"))
                    .ok_or_else(|| {
                        format!("preparation did not produce a valid '{key}' capture")
                    })?;
                if preparation
                    .capture_owner
                    .get(key)
                    .and_then(|owner| preparation.step_captures.get(owner))
                    .is_none_or(|values| values.is_generated(key))
                {
                    return Err(format!(
                        "preparation did not capture '{key}' from a response"
                    ));
                }
                values.insert(key.clone(), value.clone());
            }
            for (file, expected) in &binding.files {
                if &super::cache::file_digest(file)? != expected {
                    return Err(format!(
                        "cache input {} changed during preparation",
                        file.display()
                    ));
                }
            }
            let entry = super::cache::Entry::new(Some(values));
            locked.write(&entry)?;
            self.warnings.extend(preparation.warnings);
            entry
        };
        let values: Vec<_> = entry
            .values
            .as_ref()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        binding.observed = Some(entry.generation.clone());
        *binding.state.lock().expect("cache state poisoned") = Some(entry);
        self.record_captures(name, &values);
        self.warnings.push(crate::i18n::fill(
            self.ctx.strings.cache_event,
            &[
                name,
                if op == Some(true) {
                    self.ctx.strings.cache_refreshed
                } else if hit {
                    self.ctx.strings.cache_hit
                } else {
                    self.ctx.strings.cache_prepared
                },
            ],
        ));
        Ok(())
    }

    fn send_vars(&mut self, request: &HurlEntry) -> Result<HashMap<String, String>, String> {
        let vars = self.request_vars(false);
        let required = template_refs(&request.to_hurl());
        for (name, binding) in &mut self.cache_bindings {
            let state = binding.state.lock().expect("cache state poisoned");
            let FlowNode::Cache { persist, .. } = &binding.definition else {
                continue;
            };
            if persist
                .iter()
                .any(|k| self.capture_owner.get(k) == Some(name))
            {
                let Some(entry) = state.as_ref().filter(|e| e.values.is_some()) else {
                    if persist
                        .iter()
                        .any(|k| self.capture_owner.get(k) == Some(name) && required.contains(k))
                    {
                        return Err(format!(
                            "cache '{name}' is invalid; refresh it before sending requests"
                        ));
                    }
                    continue;
                };
                if entry
                    .values
                    .as_ref()
                    .unwrap()
                    .iter()
                    .all(|(k, v)| vars.get(k) == Some(v))
                {
                    binding.observed = Some(entry.generation.clone());
                }
            }
        }
        Ok(vars)
    }

    fn exec_branch(
        &mut self,
        node: &FlowNode,
        own: &mut HashMap<String, String>,
        recovering: Option<&[String]>,
    ) {
        use super::flow::BranchKind;
        let FlowNode::Branch {
            kind,
            body,
            alternative,
        } = node
        else {
            return;
        };
        // Offline expansion must not guess a branch from absent HTTP results.
        // Branches are row-local, so the enclosing loop still defines every slot.
        if self.ctx.runner.offline() {
            if self.ctx.runner.dependency_probe().is_some() {
                for arm in [body, alternative] {
                    let mut probe = Self::from_state(self.ctx, self.to_state());
                    probe.exec_block(arm);
                    self.errors.extend(probe.errors);
                }
            } else if matches!(kind, BranchKind::Try { retries, .. } if *retries > 0) {
                self.exec_inline(body, own, recovering);
                self.plan_branch_columns(alternative);
            } else {
                self.plan_branch_columns(body);
                self.plan_branch_columns(alternative);
            }
            return;
        }
        match kind {
            BranchKind::If(condition) => match self.eval_condition(condition) {
                Ok(test) => {
                    self.exec_inline(if test { body } else { alternative }, own, recovering)
                }
                Err(error) => self.errors.push(error),
            },
            BranchKind::Try { error_var, retries } => {
                let initial = self.to_state();
                let mut remaining = *retries;
                let mark = self.errors.len();
                let skip_mark = self.skipped.len();
                let previous_cells = own.clone();
                let columns = (
                    self.column_order.clone(),
                    self.timing_columns.clone(),
                    self.duration_columns.clone(),
                    self.column_sources.clone(),
                );
                loop {
                    self.last_failure = Failure::default();
                    self.exec_inline(body, own, recovering);
                    if self.errors.len() == mark || self.stopped() {
                        return;
                    }
                    if *retries > 0 && remaining == 0 {
                        return;
                    }
                    let caught = self.errors.split_off(mark);
                    let caught_skips = self.skipped.split_off(skip_mark);
                    let failed_state = self.to_state();
                    *own = previous_cells.clone();
                    let previous = self
                        .scopes
                        .last_mut()
                        .unwrap()
                        .insert(error_var.clone(), caught.join("\n"));
                    let previous_capture =
                        self.captures.insert(error_var.clone(), caught.join("\n"));
                    let mut failure = self.last_failure.clone();
                    failure.message = caught.join("\n");
                    self.recoveries.push((error_var.clone(), failure));
                    self.exec_inline(alternative, own, Some(&caught));
                    self.recoveries.pop();
                    if let Some(value) = previous_capture {
                        self.captures.insert(error_var.clone(), value);
                    } else {
                        self.captures.remove(error_var);
                    }
                    let frame = self.scopes.last_mut().unwrap();
                    if let Some(value) = previous {
                        frame.insert(error_var.clone(), value);
                    } else {
                        frame.remove(error_var);
                    }
                    if self.errors.len() == mark && !self.stopped() {
                        self.warnings.extend(
                            caught
                                .iter()
                                .map(|e| crate::i18n::fill(self.ctx.strings.run_recovered, &[e])),
                        );
                        if *retries == 0 {
                            return;
                        }
                        remaining -= 1;
                        self.restore_retry_state(&initial, &failed_state);
                        *own = previous_cells.clone();
                        self.column_order = columns.0.clone();
                        self.timing_columns = columns.1.clone();
                        self.duration_columns = columns.2.clone();
                        self.column_sources = columns.3.clone();
                    } else {
                        for error in caught {
                            if !self.errors[mark..].contains(&error) {
                                self.errors.push(error);
                            }
                        }
                        self.skipped.extend(caught_skips);
                        return;
                    }
                }
            }
        }
    }

    /// Discover both arms' output without evaluating conditions, assignments,
    /// requests or caches. The live grid needs this schema before HTTP starts.
    fn plan_branch_columns(&mut self, nodes: &[FlowNode]) {
        for node in nodes {
            match node {
                FlowNode::Report(stmt) => {
                    let cells = match stmt {
                        ReportStmt::Vars(vars) => vars
                            .iter()
                            .map(|name| (name.clone(), String::new()))
                            .collect(),
                        ReportStmt::VarAs { name, .. } | ReportStmt::Computed { name, .. } => {
                            vec![(name.clone(), String::new())]
                        }
                        ReportStmt::Request {
                            name,
                            alias,
                            show,
                            hide,
                            with,
                            ..
                        } => {
                            let alias = alias.as_deref().unwrap_or_else(|| leaf(name));
                            let Some(base) =
                                resolve_qualified(self.ctx.entries, self.ctx.helpers, name)
                            else {
                                self.errors
                                    .push(format!("request '{name}' could not be resolved"));
                                self.note_column(&format!("{alias}.Error"));
                                continue;
                            };
                            let fields = report_field_queries(base, with);
                            let has_declared = !fields.is_empty();
                            let mut cells: Vec<_> = INTRINSIC_FIELDS
                                .iter()
                                .map(|field| (format!("{alias}.{field}"), String::new()))
                                .collect();
                            for (field, query) in fields {
                                let key = format!("{alias}.{field}");
                                self.note_report_query(&key, &field, query.trim());
                                cells.push((key, String::new()));
                            }
                            self.select_report_cells(cells, alias, has_declared, show, hide)
                        }
                    };
                    for (key, _) in cells {
                        self.note_column(&key);
                    }
                }
                FlowNode::Branch {
                    body, alternative, ..
                } => {
                    self.plan_branch_columns(body);
                    self.plan_branch_columns(alternative);
                }
                _ => {}
            }
        }
    }

    fn exec_inline(
        &mut self,
        nodes: &[FlowNode],
        own: &mut HashMap<String, String>,
        recovering: Option<&[String]>,
    ) {
        let mark = self.errors.len();
        let mut cleanups = Vec::new();
        for node in nodes {
            if self.errors.len() > mark || self.stopped() {
                break;
            }
            match node {
                FlowNode::Comment(_) => {}
                FlowNode::Assign { key, value } => {
                    self.set_var(key, substitute(&unquote(value), &self.vars_for_source()));
                }
                FlowNode::Request {
                    name, alias, using, ..
                } => {
                    self.run_request(name, alias.as_deref(), using);
                }
                FlowNode::Report(stmt) => {
                    for (key, value) in self.eval_report(stmt) {
                        self.note_column(&key);
                        own.insert(key, value);
                    }
                }
                FlowNode::Cleanup { .. } => cleanups.push(node),
                FlowNode::Cache { .. } | FlowNode::CacheOp { .. } => self.exec_cache(node),
                FlowNode::Branch { .. } => self.exec_branch(node, own, recovering),
                FlowNode::Rethrow => match recovering {
                    Some(errors) => self.errors.extend_from_slice(errors),
                    None => self
                        .errors
                        .push(self.ctx.strings.run_rethrow_outside.into()),
                },
                _ => self.errors.push(self.ctx.strings.run_branch_shape.into()),
            }
        }
        let failure = (self.errors.len() > mark).then(|| self.last_failure.clone());
        self.run_cleanups(&cleanups);
        if let Some(failure) = failure {
            self.last_failure = failure;
        }
        if self.stopped() {
            self.interrupted = true;
        }
    }

    fn restore_retry_state(&mut self, initial: &ExecState, failed: &ExecState) {
        fn restore<T: Clone + PartialEq>(
            current: &mut HashMap<String, T>,
            initial: &HashMap<String, T>,
            failed: &HashMap<String, T>,
        ) {
            let mut result = initial.clone();
            for (key, value) in current.iter() {
                if failed.get(key) != Some(value) {
                    result.insert(key.clone(), value.clone());
                }
            }
            for key in failed.keys() {
                if !current.contains_key(key) {
                    result.remove(key);
                }
            }
            *current = result;
        }
        restore(&mut self.captures, &initial.captures, &failed.captures);
        restore(
            &mut self.capture_owner,
            &initial.capture_owner,
            &failed.capture_owner,
        );
        restore(
            &mut self.step_captures,
            &initial.step_captures,
            &failed.step_captures,
        );
        restore(&mut self.step_ok, &initial.step_ok, &failed.step_ok);
        restore(
            &mut self.step_request,
            &initial.step_request,
            &failed.step_request,
        );
        for ((current, initial), failed) in self
            .scopes
            .iter_mut()
            .zip(&initial.scopes)
            .zip(&failed.scopes)
        {
            restore(current, initial, failed);
        }
        self.step_order
            .retain(|s| initial.step_order.contains(s) || !failed.step_order.contains(s));
    }

    /// Run a block's `CLEANUP` statements, once the block has finished.
    ///
    /// Order is the reverse of the order the things being torn down were built:
    /// a cleanup runs before any cleanup whose dependencies finished earlier,
    /// which for the ordinary create-then-destroy shape unwinds the flow the
    /// way it was wound. A cleanup that depends on nothing sorts last, because
    /// nothing constrains it and the thing set up first is torn down last.
    ///
    /// A cleanup is skipped only when one of *its own* dependencies did not
    /// succeed — never because some unrelated step failed. That is the whole
    /// reason it is a construct rather than a trailing `REQUEST`: teardown has
    /// to survive exactly the failures it exists to clean up after, and a
    /// blanket "something went wrong, skip the cleanup" leaks the resource
    /// every time.
    fn run_cleanups(&mut self, cleanups: &[&FlowNode]) {
        if cleanups.is_empty() {
            return;
        }
        if self.ctx.runner.dependency_probe().is_some() {
            for node in cleanups {
                if let FlowNode::Cleanup {
                    name, alias, using, ..
                } = node
                {
                    self.run_request(name, alias.as_deref(), using);
                }
            }
            return;
        }
        // Work out every cleanup's dependencies and position *before* running
        // any of them. A cleanup sends a request, which records a step of its
        // own, and a dependency set computed as we go would start seeing those
        // — so two cleanups could end up ordered against each other by nothing
        // more than which was resolved first.
        //
        // The cleanups' own step names have to be known before any dependency
        // is worked out, too: a cleanup may read `{{other_cleanup.token}}`, and
        // since none of them has run there is nothing in `step_ok` to recognise
        // that prefix by. Without this the edge was silently dropped and the
        // dependent could run first and fail substitution.
        let siblings: Vec<(String, String)> = cleanups
            .iter()
            .filter_map(|node| match node {
                FlowNode::Cleanup { name, alias, .. } => Some((
                    alias.clone().unwrap_or_else(|| leaf(name).to_string()),
                    name.clone(),
                )),
                _ => None,
            })
            .collect();
        let mut planned: Vec<(usize, Option<usize>, &FlowNode, String, Vec<String>)> = Vec::new();
        for (written, node) in cleanups.iter().enumerate() {
            let FlowNode::Cleanup {
                name,
                alias,
                depends,
                using,
            } = node
            else {
                continue;
            };
            let step = alias.clone().unwrap_or_else(|| leaf(name).to_string());
            // Ordering cares only about *which* steps a cleanup waits on. Which
            // gate each one has to pass is a dispatch-time question about the
            // value that actually arrived, and asking it here — before anything
            // has run — could only guess.
            let deps: Vec<String> = self
                .cleanup_deps(name, depends, using, &step, &siblings)
                .into_iter()
                .map(|d| d.step)
                .collect();
            // How late the cleanup's latest dependency ran. `None` — it depends
            // on nothing — sorts first here, and therefore last once reversed.
            let depth = deps
                .iter()
                .filter_map(|d| self.step_order.iter().position(|s| s == d))
                .max();
            planned.push((written, depth, node, step, deps));
        }
        // Reverse-dependency order: the last thing built is the first thing
        // torn down, which for the ordinary create-then-destroy shape unwinds
        // the flow exactly the way it was wound.
        planned.sort_by_key(|(written, depth, ..)| {
            (std::cmp::Reverse(*depth), std::cmp::Reverse(*written))
        });
        // A cleanup may depend on another cleanup, and none of them has run
        // yet, so `step_order` has nothing to say about their relative depth.
        // Reverse-written order alone can then run the dependent first, which
        // sees its prerequisite as unsuccessful and skips itself. Honour those
        // edges explicitly, keeping the reverse order above as the tie-break so
        // the ordinary unwinding is unchanged.
        let cyclic;
        let stalled;
        (planned, cyclic, stalled) = order_cleanups(planned);
        if !cyclic.is_empty() {
            self.errors.push(crate::i18n::fill(
                self.ctx.strings.run_cleanup_cycle,
                &[&cyclic.join(", ")],
            ));
        }
        // Record the verdict for everything the sort could not order before
        // anything is dispatched, not as the loop reaches each one. When Kahn
        // stalls the leftovers come out in arrival order, which throws away the
        // well-formed edges *between* them — so one can be dispatched before
        // the very cleanup it follows. Asking at that moment found no verdict
        // written for the other yet: the reference was silently dropped,
        // nothing gated it, and the teardown went out with `{{a.tok}}` still
        // literal in its URL while the run called it a success. A verdict
        // written up front is true whatever order the leftovers arrive in.
        //
        // All of them, not only the ring's members. A leftover is by
        // construction downstream of a ring, so its prerequisite has been
        // refused and it could never have run — but it is not itself part of a
        // cycle, so it is warned about rather than named in the cycle error,
        // which would send its author to a line that is perfectly well formed.
        for (_, _, node, step, deps) in &planned {
            if !stalled.contains(step) {
                continue;
            }
            let FlowNode::Cleanup { name, .. } = node else {
                continue;
            };
            self.skipped.push(step.clone());
            self.note_step(step, name, false);
            if cyclic.contains(step) {
                continue;
            }
            if let Some(dep) = deps.iter().find(|d| stalled.contains(d)) {
                self.warnings.push(crate::i18n::fill(
                    self.ctx.strings.run_cleanup_skipped,
                    &[step, dep],
                ));
            }
        }

        for (_, _, node, step, _) in planned {
            let FlowNode::Cleanup {
                name,
                alias,
                depends,
                using,
            } = node
            else {
                continue;
            };
            // Gate on what wrote each value *now*, not on what was expected to
            // write it when the order was worked out. The two are different
            // questions: ordering has to be decided before anything has run, so
            // it can only ask which steps *declare* a name, while the gate is
            // about the value this teardown is actually being handed — and by
            // the time it is dispatched that is a fact, not a forecast.
            //
            // Deciding both statically was wrong in both directions. A sibling
            // that was skipped writes nothing, so gating on it abandoned a
            // resource an earlier step had really made; a sibling that ran but
            // captured nothing vouched for a value that belonged to a step that
            // had failed.
            //
            // A ring is the one shape the dispatch-time question cannot answer.
            // Its members read one another, so whichever goes first is looking
            // for a value nothing has written yet — and a flat name in that
            // state falls through to whatever older step last stood in the
            // chain, which is a live resource belonging to somebody else. The
            // same is true of everything downstream of the ring, which is why
            // the verdict above covers every cleanup the sort had to leave
            // unordered, not just the members.
            if stalled.contains(&step) {
                continue;
            }
            let deps = self.cleanup_deps(name, depends, using, &step, &[]);
            if let Some(dep) = deps.into_iter().find(|d| match &d.gate {
                DepGate::Succeeded => !self.step_ok.get(&d.step).copied().unwrap_or(false),
                // "Produced" is asked of the recorded value rather than of the
                // verdict, so a failed send whose `[Gen]` block ran still
                // satisfies it — and a step that never ran, or that generated
                // nothing, still does not.
                DepGate::Produced(var) => !self
                    .step_captures
                    .get(&d.step)
                    .is_some_and(|c| c.contains(var)),
            }) {
                // Not an error. A cleanup whose subject was never created has
                // nothing to do, and saying "failed" about it would bury the
                // real failure under a second one caused entirely by the first.
                self.skipped.push(step.clone());
                self.note_step(&step, name, false);
                self.warnings.push(crate::i18n::fill(
                    self.ctx.strings.run_cleanup_skipped,
                    &[&step, &dep.step],
                ));
                continue;
            }
            let before = self.errors.len();
            self.run_request(name, alias.as_deref(), using);
            // A failing cleanup is a warning, not an error: the requests under
            // test already passed or failed on their own terms, and letting a
            // leaked test resource turn a green run red would train everyone to
            // ignore the exit code. The error it raised is moved, not copied,
            // so it can't count twice.
            let failed = !self.step_ok.get(&step).copied().unwrap_or(false);
            let raised: Vec<String> = self.errors.drain(before..).collect();
            if failed {
                let detail = raised.into_iter().next().unwrap_or_else(|| step.clone());
                self.warnings.push(crate::i18n::fill(
                    self.ctx.strings.run_cleanup_failed,
                    &[&step, &detail],
                ));
            }
        }
    }

    /// The steps one `CLEANUP` depends on: whatever it names explicitly, plus
    /// whatever its own request and `USING(…)` values read.
    ///
    /// Only names that are actually steps count. A reference to an ordinary
    /// variable says nothing about ordering, and treating one as a dependency
    /// would skip the teardown over a name that was never going to "succeed".
    ///
    /// A step's outputs are its response captures *and* its `# [Gen]` values —
    /// the language lets a reference name either, so the ordering has to see
    /// both or the two spellings of the same dependency disagree. Each returned
    /// dependency carries the [`DepGate`] its kind earns.
    ///
    /// `siblings` is every cleanup in this block as `(step name, request)`,
    /// including this one: cleanups are ordered against each other too, and
    /// none of them has run yet, so they cannot be recognised from `step_ok`.
    fn cleanup_deps(
        &self,
        name: &str,
        depends: &[String],
        using: &[UsingItem],
        self_step: &str,
        siblings: &[(String, String)],
    ) -> Vec<CleanupDep> {
        // An explicit `DEPENDS` is the author asking for the strong gate by
        // hand: they named a step, not a value, and what they meant by naming
        // it is "only if that worked".
        let mut out: Vec<CleanupDep> = depends
            .iter()
            .map(|d| CleanupDep {
                step: d.clone(),
                gate: DepGate::Succeeded,
            })
            .collect();
        // What a request declaring `var` promises about it, or `None` if it
        // does not declare it at all. A response capture and a `[Gen]` row are
        // both outputs of the step — validation says so, and a reference to
        // either is legal — but they are worth different things to a teardown,
        // so the kind travels with the dependency rather than being flattened
        // away here.
        let gate_for = |step: &str, request: &str, var: &str| -> Option<DepGate> {
            let e = resolve_qualified(self.ctx.entries, self.ctx.helpers, request)?;
            // What the run observed outranks what the source declares, because
            // only the run knows which clause answered. A step that has not run
            // has nothing recorded and falls through to the declarations, which
            // is the conservative reading: the strong gate, and a teardown that
            // is skipped rather than pointed at a resource nobody made.
            if self
                .step_captures
                .get(step)
                .is_some_and(|p| p.is_generated(var))
            {
                return Some(DepGate::Produced(var.to_string()));
            }
            if e.captures.iter().any(|(c, _)| c == var) {
                // A request that generates a name and then captures it too is
                // answered by the response *when the capture fires* — it is
                // written second and wins everywhere. When it does not fire the
                // generated value is still standing, and the check above has
                // already said so.
                return Some(DepGate::Succeeded);
            }
            if e.generators.iter().any(|(g, _)| g == var) {
                return Some(DepGate::Produced(var.to_string()));
            }
            None
        };
        // The request a step runs, whether it has already run or is a cleanup
        // still waiting its turn.
        let request_of = |step: &str| -> Option<String> {
            self.step_request.get(step).cloned().or_else(|| {
                siblings
                    .iter()
                    .find(|(s, _)| s == step)
                    .map(|(_, r)| r.clone())
            })
        };
        let mut refs: Vec<String> = Vec::new();
        if let Some(entry) = resolve_qualified(self.ctx.entries, self.ctx.helpers, name) {
            refs.extend(crate::request::entry_referenced_keys(entry));
        }
        for item in using {
            if let UsingItem::Override { value, .. } = item {
                refs.extend(crate::environment::referenced_keys(value));
            }
        }
        for r in refs {
            // A qualified reference names its step outright; a flat one is
            // matched against the steps that captured it.
            match r.split_once('.') {
                Some((step, var))
                    if self.step_ok.contains_key(step)
                        || siblings.iter().any(|(s, _)| s == step && s != self_step) =>
                {
                    // The reference names the step outright, so the only
                    // question left is what that step promised about the
                    // value. A step whose request cannot be resolved promised
                    // nothing legible, and the strong gate is the safe reading.
                    let gate = request_of(step)
                        .and_then(|req| gate_for(step, &req, var))
                        .unwrap_or(DepGate::Succeeded);
                    out.push(CleanupDep {
                        step: step.to_string(),
                        gate,
                    })
                }
                Some(_) => {}
                None => {
                    // A sibling cleanup that captures this name writes it
                    // *after* every ordinary step in the block has run, so by
                    // the time this teardown is dispatched the sibling is the
                    // last writer and its value is the one on the wire. The
                    // dependency has to be the step whose value actually
                    // arrives; gating on the earlier owner instead would
                    // authorise the teardown by one step and then point it at
                    // another one's resource.
                    //
                    // That is true whether or not anything else can answer the
                    // name. An environment value looks like a second source,
                    // but a capture shadows the environment everywhere else in
                    // the language and does so here too — declining the edge
                    // to protect it only meant the ordering disagreed with the
                    // value while the wrong resource was torn down anyway.
                    let sibs: Vec<CleanupDep> = siblings
                        .iter()
                        .filter(|(s, _)| s != self_step)
                        .filter_map(|(s, req)| {
                            gate_for(s, req, &r).map(|gate| CleanupDep {
                                step: s.clone(),
                                gate,
                            })
                        })
                        .collect();
                    if !sibs.is_empty() {
                        out.extend(sibs);
                        continue;
                    }
                    // A flat reference is otherwise answered by whatever is
                    // standing in the flat chain, so the step it depends on is
                    // the step that *wrote* that value — recorded at the time,
                    // because a request that failed a status or an assertion
                    // can still have captured, and the winner is therefore not
                    // always the latest successful one.
                    if let Some(owner) = self.capture_owner.get(&r) {
                        // `capture_owner` records generated values alongside
                        // captured ones — both are things a step wrote — so
                        // ask the owner's request which kind this was.
                        let gate = request_of(owner)
                            .and_then(|req| gate_for(owner, &req, &r))
                            .unwrap_or(DepGate::Succeeded);
                        out.push(CleanupDep {
                            step: owner.clone(),
                            gate,
                        });
                        continue;
                    }
                    // Nothing has written the name yet. Every step that
                    // declares it is a candidate producer — which is what makes
                    // a single producer that failed before capturing still skip
                    // the cleanup: it ran, and the value it was supposed to
                    // leave is missing.
                    out.extend(self.step_order.iter().filter_map(|step| {
                        let req = self.step_request.get(step)?;
                        gate_for(step, req, &r).map(|gate| CleanupDep {
                            step: step.clone(),
                            gate,
                        })
                    }));
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// Build the single row for a loop-free (innermost) block: this-block's
    /// cells plus a snapshot of the visible variables, the current row key, and
    /// the current `ENVS` target. Any enclosing-scope [`broadcast`](Self::broadcast)
    /// cells are folded in (a row's own inner cells win) so a *streamed* row
    /// already carries its outer-scope columns — the block's post-loop merge
    /// keeps the returned rows correct even for reports that follow the loop.
    /// Fires the streaming [`RowSink`] (if any) with the finished row before
    /// returning it, so a live front-end sees each row as it completes.
    fn emit_row(&self, cells: HashMap<String, String>, err_mark: usize) -> ReportRow {
        let row = self.make_row(cells, err_mark);
        if let Some(sink) = self.ctx.sink {
            sink(RowEvent::Completed {
                row: &row,
                errors: &row.errors,
            });
        }
        row
    }

    fn make_row(&self, mut cells: HashMap<String, String>, err_mark: usize) -> ReportRow {
        for (k, v) in &self.broadcast {
            cells.entry(k.clone()).or_insert_with(|| v.clone());
        }
        if self.selection.as_ref().is_some_and(|s| s.inspect) {
            cells.insert(
                "\0skipped".into(),
                serde_json::to_string(&self.skipped).unwrap(),
            );
            cells.insert(
                "\0warnings".into(),
                serde_json::to_string(&self.warnings).unwrap(),
            );
            cells.insert(
                "\0shared_errors".into(),
                serde_json::to_string(&self.inherited_error_origins).unwrap(),
            );
        }
        // `run_cleanups` *drains* the errors a teardown raised (they become
        // warnings), so the list can be shorter than the mark taken when the
        // block started — clamp rather than slice past the end.
        let errors: Vec<String> = self
            .inherited_errors
            .iter()
            .chain(self.errors[err_mark.min(self.errors.len())..].iter())
            .cloned()
            .collect();
        ReportRow {
            cells,
            vars: self.visible_vars(),
            key: self.key_parts.clone(),
            path: self.path.clone(),
            target: self.target.clone(),
            role: self.role,
            comparison: self.comparison.clone(),
            errors,
        }
    }

    // --- requests & reports ------------------------------------------------

    /// Send a request by name (no column emitted), threading its captures
    /// forward. Records an error (but does not abort) if the name is unresolved
    /// or the send fails.
    fn run_request(
        &mut self,
        name: &str,
        alias: Option<&str>,
        using: &[UsingItem],
    ) -> Option<EntryOutcome> {
        self.last_failure = Failure::default();
        let step = alias.unwrap_or_else(|| leaf(name)).to_string();
        let base = match resolve_qualified(self.ctx.entries, self.ctx.helpers, name) {
            Some(e) => e.clone(),
            None => {
                self.errors
                    .push(format!("request '{name}' could not be resolved"));
                self.note_step(&step, name, false);
                return None;
            }
        };
        let base = match self.apply_using(name, base, using, &self.request_vars(true)) {
            Ok(base) => base,
            Err(e) => {
                self.errors.push(e);
                self.note_step(&step, name, false);
                return None;
            }
        };
        let vars = match self.send_vars(&base) {
            Ok(vars) => vars,
            Err(error) => {
                self.errors.push(error);
                self.note_step(&step, name, false);
                return None;
            }
        };
        let out = self.ctx.runner.run(&base, &vars);
        self.record_generated(&step, &out.generated);
        if let Some(err) = &out.error {
            self.errors.push(format!("{name}: {err}"));
        }
        let successful = out.error.is_none();
        let surviving: Vec<_> = out.entries.into_iter().filter(|e| !e.superseded).collect();
        let representative = surviving.iter().position(|e| !e.ok).unwrap_or(0);
        let eo = surviving.into_iter().nth(representative);
        match &eo {
            Some(eo) => {
                if !eo.ok || !successful {
                    self.last_failure = Failure::response(eo);
                    if successful {
                        self.errors.push(format!(
                            "{name}: {}",
                            eo.error.as_deref().unwrap_or("request failed")
                        ));
                    }
                }
                self.record_captures(&step, &eo.captures);
                self.note_step(&step, name, eo.ok && successful);
            }
            None => {
                if successful {
                    self.errors
                        .push(format!("{name}: request produced no response"));
                }
                self.note_step(&step, name, false);
            }
        }
        eo
    }

    /// Apply a statement's `USING(…)` clause to the resolved request.
    ///
    /// Both halves of the clause are enforced *before the send*, which is the
    /// point of having it: a flow copied onto a collection whose request was
    /// never parameterised must fail loudly rather than quietly send the
    /// request's own hardcoded value and report a perfectly healthy `200`.
    /// Validation catches the same mistakes when the report is opened; this is
    /// the backstop for a run started against a collection that has changed
    /// since, or from a front-end path that skipped validation.
    ///
    /// `Err` means "do not send" — the caller turns it into a row error (and,
    /// for a reported request, an `Error` cell).
    fn apply_using(
        &self,
        name: &str,
        mut base: HurlEntry,
        using: &[UsingItem],
        vars: &HashMap<String, String>,
    ) -> Result<HurlEntry, String> {
        for item in using {
            match item {
                UsingItem::Require(param) => {
                    if !base.declares_variable(param) {
                        let declared = base.variable_defaults();
                        let declared = if declared.is_empty() {
                            "none".to_string()
                        } else {
                            declared
                                .iter()
                                .map(|(n, _)| n.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        };
                        return Err(format!(
                            "request '{name}' does not declare a parameter '{param}' \
                             (declares: {declared}) — add `variable: {param}=…` to its \
                             [Options] section"
                        ));
                    }
                }
                UsingItem::Override { target, value } => {
                    let value = substitute(value, vars);
                    apply_override(&mut base, target, value)
                        .map_err(|e| format!("request '{name}': {e}"))?;
                }
            }
        }
        Ok(base)
    }

    /// Evaluate a `REPORT` statement into cells for the current row. Cells are
    /// returned in a **stable order** (so the default column order is
    /// deterministic run-to-run — a `HashMap` here would randomise it).
    fn eval_report(&mut self, stmt: &ReportStmt) -> Vec<(String, String)> {
        match stmt {
            ReportStmt::Vars(vars) => vars
                .iter()
                .map(|v| (v.clone(), self.lookup(v).unwrap_or_default()))
                .collect(),
            ReportStmt::VarAs { var, name, .. } => {
                vec![(name.clone(), self.lookup(var).unwrap_or_default())]
            }
            ReportStmt::Computed { template, name, .. } => {
                let value = substitute(template, &self.vars_for_source());
                vec![(name.clone(), value)]
            }
            ReportStmt::Request {
                name,
                alias,
                using,
                response_fmt,
                show,
                hide,
                with,
                ..
            } => self.eval_report_request(
                name,
                alias.as_deref(),
                using,
                *response_fmt,
                show,
                hide,
                with,
            ),
        }
    }

    /// Run a `REPORT REQUEST`: send the request, thread its captures, and emit
    /// its intrinsic columns (`HttpStatus`/`Time`/`Asserts`/`Error`/`Response`)
    /// plus one column per `[Reports]`/`WITH` field, all namespaced by `alias`
    /// (default: the request's leaf name). Columns are emitted in a fixed order
    /// (intrinsics first, then `[Reports]` fields, then `WITH` fields) so report
    /// output is deterministic.
    ///
    /// The emitted column set is the UNION of:
    ///   (a) the request's `[Reports]` fields,
    ///   (b) `WITH`-declared fields, and
    ///   (c) any fields explicitly named in `SHOW(...)`.
    ///
    /// Intrinsic suppression rule: intrinsics are included **by default** only
    /// for a "bare" request that has NO `[Reports]` fields AND NO `WITH` fields.
    /// Once any declared field exists (`has_declared`), intrinsics are suppressed
    /// unless the caller explicitly names one in `SHOW(...)`.  This removes the
    /// previous asymmetry where a `[Reports]`-only request kept its intrinsics
    /// while a `WITH`-only request suppressed them.
    ///
    /// `SHOW(...)` is **additive**, not a whitelist: it force-includes the named
    /// fields on top of whatever would otherwise be emitted.  Its primary use
    /// case is re-adding a specific intrinsic (e.g. `SHOW(HttpStatus)`) on a
    /// request that has declared fields.  Naming a `[Reports]`/`WITH` field that
    /// is already included is harmless; naming a non-existent field is silently
    /// ignored.
    ///
    /// `[Reports]` and `WITH` fields are always emitted (they are the declared
    /// output of this statement) unless removed by `HIDE`.
    ///
    /// `HIDE(...)` is applied **last** and removes any field — intrinsic,
    /// `[Reports]`, or `WITH` — whose suffix matches a listed name.
    fn eval_report_request(
        &mut self,
        name: &str,
        alias: Option<&str>,
        using: &[UsingItem],
        response_fmt: Option<ResponseFmt>,
        show: &[ShowField],
        hide: &[String],
        with: &[WithItem],
    ) -> Vec<(String, String)> {
        self.last_failure = Failure::default();
        let alias = alias
            .map(str::to_string)
            .unwrap_or_else(|| leaf(name).to_string());
        let mut cells: Vec<(String, String)> = Vec::new();

        let base = match resolve_qualified(self.ctx.entries, self.ctx.helpers, name) {
            Some(e) => e.clone(),
            None => {
                self.errors
                    .push(format!("request '{name}' could not be resolved"));
                cells.push((
                    format!("{alias}.Error"),
                    format!("unresolved request '{name}'"),
                ));
                self.note_step(&alias, name, false);
                return cells;
            }
        };

        // An unmet `USING` requirement means the request would send something
        // other than what the flow asked for, so it is not sent at all: the row
        // gets an `Error` cell instead of a plausible-looking success.
        let base = match self.apply_using(name, base, using, &self.request_vars(true)) {
            Ok(base) => base,
            Err(e) => {
                self.errors.push(e.clone());
                cells.push((format!("{alias}.Error"), e));
                self.note_step(&alias, name, false);
                return cells;
            }
        };
        let vars = match self.send_vars(&base) {
            Ok(vars) => vars,
            Err(error) => {
                self.errors.push(error.clone());
                self.note_step(&alias, name, false);
                return vec![(format!("{alias}.Error"), error)];
            }
        };
        let out = self.ctx.runner.run(&base, &vars);
        self.record_generated(&alias, &out.generated);
        // The run's verdict, decided over the *surviving* attempts only: with
        // `[Options] retry`, a poll that answered twice and then succeeded is
        // one request that passed, and `RunOutput::error` already applies that
        // rule (a `repeat`'s several outcomes all survive, and all count).
        // Taken before the entries are consumed below.
        let surviving_error = out.error.clone();
        // The outcome the row is built from is likewise one that was not
        // thrown away. Taking the first attempt outright would report the first
        // failed attempt of a request that was retried until it worked — the
        // response, the status, the timing and (before this) the run's exit
        // code would all describe an attempt Hurl had already superseded.
        //
        // Where a `repeat` left several attempts standing, it is the first that
        // *failed*: `surviving_error` above is already the first surviving
        // failure, so building the row from the repetition that happened to
        // pass would print `HttpStatus: 200` in the cells beside an error
        // saying the request returned 500.
        let surviving: Vec<_> = out.entries.into_iter().filter(|e| !e.superseded).collect();
        let representative = surviving.iter().position(|e| !e.ok).unwrap_or(0);
        let eo = match surviving.into_iter().nth(representative) {
            Some(eo) => eo,
            None => {
                let err = out
                    .error
                    .unwrap_or_else(|| "request produced no response".into());
                // By alias, exactly as the sent-and-failed branch below: a
                // request invoked twice under two aliases is two steps of the
                // flow, and an error that names only the request leaves the
                // reader to guess which of them it came from. Pre-send
                // failures (an unreadable request, a `[Gen]` block that threw,
                // a form file that would not expand) reach *this* branch
                // rather than that one, so wording them differently would mean
                // the two halves of the same flow disagreed.
                self.errors.push(format!("{alias}: {err}"));
                cells.push((format!("{alias}.Error"), err));
                self.note_step(&alias, name, false);
                return cells;
            }
        };

        // Thread real captures forward (report fields are evaluated separately
        // and never touch the capture chain). The alias doubles as the step
        // name, so `{{alias.var}}` reaches exactly this statement's captures.
        self.record_captures(&alias, &eo.captures);
        // `eo.ok` is this outcome's; `surviving_error` catches a *later*
        // surviving attempt that failed, which only a `repeat` can produce (its
        // runs are N real requests, every one of which counts).
        let ok = eo.ok && surviving_error.is_none();
        self.note_step(&alias, name, ok);
        // A request that was *sent* and came back failed — a transport error, a
        // status the request didn't expect, a failed assertion — is a run
        // error, not just a cell.
        //
        // It used to be only the cell: the `{alias}.Error` column below carried
        // the reason, and nothing else knew. That made the row look clean to
        // everything downstream (`RowEvent::Completed` reported no errors, so a
        // streaming grid never painted the slot red) and, worse, made the
        // failure invisible to the exit code — a headless smoke test against a
        // service that was refusing connections exited 0. The same request
        // sent by a plain `REQUEST` statement has always raised an error here,
        // so which spelling was used decided whether a broken API failed the
        // run, which is indefensible either way round.
        if !ok {
            self.last_failure = Failure::response(&eo);
            let err = surviving_error
                .clone()
                .or_else(|| eo.error.clone())
                .unwrap_or_else(|| "request failed".to_string());
            self.errors.push(format!("{alias}: {err}"));
        }

        // Resolve the response format: per-statement / WITH override, else the
        // prelude default.
        let with_fmt = with.iter().find_map(|w| match w {
            WithItem::ResponseFmt(f) => Some(*f),
            _ => None,
        });
        let fmt = response_fmt
            .or(with_fmt)
            .unwrap_or_else(|| self.default_response_fmt());
        let response = match fmt {
            ResponseFmt::Raw => eo.raw_body.clone(),
            ResponseFmt::Pretty => eo.body.clone(),
        };

        // Intrinsics (fixed order).
        cells.push((format!("{alias}.HttpStatus"), eo.status.to_string()));
        cells.push((format!("{alias}.Time"), eo.duration_ms.to_string()));
        cells.push((format!("{alias}.TimeSetup"), eo.setup_ms.to_string()));
        cells.push((format!("{alias}.TimeWait"), eo.wait_ms.to_string()));
        cells.push((format!("{alias}.TimeDownload"), eo.download_ms.to_string()));
        cells.push((format!("{alias}.Asserts"), asserts_summary(&eo)));
        // The cell carries the same failure the run error does, surviving
        // attempts included: a `repeat` whose second run failed leaves this
        // outcome's own `error` empty while the request as a whole did not
        // hold, and a blank `Error` cell beside a failed run reads as a bug.
        cells.push((
            format!("{alias}.Error"),
            eo.error
                .clone()
                .or_else(|| surviving_error.clone())
                .unwrap_or_default(),
        ));
        cells.push((format!("{alias}.Response"), response.clone()));

        // Report fields: the request's own `[Reports]` block, then `WITH` fields
        // (report-level overrides on name clash). Fields are stored raw (empty
        // for a non-match); the no-match marker is applied once, at render time.
        let fields = report_field_queries(&base, with);
        for (fname, query) in fields {
            // A field query may name an intrinsic (`HttpStatus`/`Time`/…), which
            // aliases that intrinsic value under the field's column — the inline
            // counterpart to renaming an intrinsic in the `columns:` directive.
            // `Response` uses the format-resolved body so it honours RESPONSE
            // RAW/PRETTY. Anything else is a Hurl query evaluated by `eval_field`.
            let query = query.trim();
            let value = match query {
                "HttpStatus" => eo.status.to_string(),
                "Time" => eo.duration_ms.to_string(),
                "TimeSetup" => eo.setup_ms.to_string(),
                "TimeWait" => eo.wait_ms.to_string(),
                "TimeDownload" => eo.download_ms.to_string(),
                "Asserts" => asserts_summary(&eo),
                "Error" => eo.error.clone().unwrap_or_default(),
                "Response" => response.clone(),
                q => eval_field(q, &eo).unwrap_or_default(),
            };
            let key = format!("{alias}.{fname}");
            self.note_report_query(&key, &fname, query);
            cells.push((key, value));
        }

        // Private native-state inspection is explicit and does not widen the
        // rendered table or record unreported authentication/setup responses.
        let inspection = self.selection.as_ref().is_some_and(|s| s.inspect).then(|| {
            cells
                .iter()
                .map(|(key, value)| (format!("\0inspect:{key}"), value.clone()))
                .collect::<Vec<_>>()
        });
        let has_declared =
            !base.reports.is_empty() || with.iter().any(|w| matches!(w, WithItem::Field { .. }));
        let mut cells = self.select_report_cells(cells, &alias, has_declared, show, hide);
        if let Some(inspection) = inspection {
            cells.extend(inspection);
        }
        cells
    }

    fn note_report_query(&mut self, key: &str, field: &str, query: &str) {
        // A renamed timing field is still a measurement, not a response diff.
        if TIMING_INTRINSIC_FIELDS.contains(&query) {
            self.note_timing_column(key);
            if query == "Time" {
                self.note_duration_column(key);
            }
        }
        // Preserve the source so a renamed field pairs with its baseline copy.
        if field != query {
            self.note_column_source(key, query);
        }
    }

    fn select_report_cells(
        &self,
        mut cells: Vec<(String, String)>,
        alias: &str,
        has_declared: bool,
        show: &[ShowField],
        hide: &[String],
    ) -> Vec<(String, String)> {
        // Column selection is applied to the fully-built `cells` list.
        //
        // `has_declared`: true when this request has at least one declared field
        // — either from its own `[Reports]` block or from a `WITH` field
        // declaration (not just a RESPONSE format override).  When true,
        // intrinsics are suppressed by default; SHOW can bring individual ones
        // back.  A bare request (no declared fields of any kind) keeps all its
        // intrinsics unchanged.
        if has_declared {
            // Suppress intrinsics that are not explicitly named in SHOW.  This
            // `retain` preserves the original cell order (intrinsics first) for
            // any that survive — deterministic even when SHOW mixes intrinsics
            // and [Reports]/WITH fields.
            cells.retain(|(k, _)| {
                let suffix = k.strip_prefix(&format!("{alias}.")).unwrap_or(k.as_str());
                // [Reports] and WITH fields are always kept; intrinsics survive
                // only when SHOW explicitly lists them — either the statement's
                // own SHOW, or the loop-level `ENVS BASELINE(…) SHOW(…)`, whose
                // whole purpose is to put that field beside its baseline copy.
                !INTRINSIC_FIELDS.contains(&suffix)
                    || show.iter().any(|s| s.name() == suffix)
                    || self.baseline_show.iter().any(|s| s == suffix)
            });
        } else {
            // Bare request: intrinsics are kept, except the opt-in ones.  The
            // timing breakdown is diagnostic detail, so adding it must not
            // silently widen every existing report's output — it appears only
            // when SHOW asks for it.  Everything else on a bare request is
            // already present, so SHOW is otherwise a no-op for inclusion; only
            // HIDE can narrow the output further.
            //
            // A loop-level `ENVS BASELINE(…) SHOW(…)` counts as asking, exactly
            // as it does in the declared-fields branch above: its whole purpose
            // is to put that field beside its baseline copy, and the copy is
            // made in the finalize phase from the cell that has to still be
            // here for it to find.
            cells.retain(|(k, _)| {
                let suffix = k.strip_prefix(&format!("{alias}.")).unwrap_or(k.as_str());
                !OPT_IN_INTRINSIC_FIELDS.contains(&suffix)
                    || show.iter().any(|s| s.name() == suffix)
                    || self.baseline_show.iter().any(|s| s == suffix)
            });
        }

        // Apply HIDE in all branches: remove any field whose suffix is in `hide`.
        if !hide.is_empty() {
            cells.retain(|(k, _)| {
                let suffix = k.strip_prefix(&format!("{alias}.")).unwrap_or(k.as_str());
                !hide.iter().any(|h| h == suffix)
            });
        }

        cells
    }

    // --- loops -------------------------------------------------------------

    /// Run a `FOR <pattern> IN <producer>` loop, returning all rows its
    /// iterations produce (always in producer order, even when parallel). Each
    /// item binds its positional values to the pattern (feeding the row key) and
    /// its named fields directly into scope; an arity mismatch is recorded but
    /// does not abort the run. Iterations are independent (captures do not leak
    /// between them or to the continuation).
    fn run_for_each(
        &mut self,
        node_index: usize,
        pattern: &Pattern,
        producer: &Producer,
        body: &[FlowNode],
        parallel: Option<&ParallelSpec>,
        inherited: &HashMap<String, String>,
    ) -> Vec<ReportRow> {
        let items = match self.expand_producer(producer) {
            Ok(t) => t,
            Err(e) => {
                self.errors.push(e);
                return Vec::new();
            }
        };
        // How one iteration seeds a fresh forked `Exec` and runs the body.
        let mut seed = self.to_state();
        // Fold this block's pre-loop REPORT cells into the broadcast set so each
        // streamed row carries them (nearer scope overrides farther).
        for (k, v) in inherited {
            seed.broadcast.insert(k.clone(), v.clone());
        }
        let Some(picked) = self.selected_iterations(node_index, items.len()) else {
            return Vec::new();
        };
        let ctx = self.ctx;
        let run_one = |i: usize| -> IterOut {
            let item = &items[i];
            let mut sub = Exec::from_state(ctx, seed.clone());
            sub.path.push((node_index, i));
            sub.check_arity(pattern, item);
            sub.scopes.push(HashMap::new());
            sub.bind_pattern(pattern, &item.values);
            for (k, v) in &item.named {
                sub.set_var(k, v.clone());
            }
            let rows = sub.exec_block(body);
            IterOut {
                rows,
                unfinished_rows: sub.unfinished_rows,
                role_targets: sub.role_targets,
                columns: sub.column_order,
                timing_columns: sub.timing_columns,
                duration_columns: sub.duration_columns,
                column_sources: sub.column_sources,
                errors: sub.errors,
                skipped: sub.skipped,
                warnings: sub.warnings,
            }
        };
        self.run_iterations(&picked, parallel, run_one)
    }

    /// Run a `GRAPH` region: order its steps by the graph, then execute them.
    ///
    /// Two things distinguish this from running the body inline.
    ///
    /// The order is computed (see [`super::graph`]) rather than written, with
    /// written order as the tie-break — so a region with no edges is
    /// indistinguishable from the block it wraps.
    ///
    /// And each step sees only its **transitive ancestors'** captures, instead
    /// of everything that happens to have run already. That is what converts
    /// the data half of the author's completeness promise from a promise into a
    /// checked property: a step that reads a value without depending on the
    /// step that produces it now fails with an undefined variable, where
    /// outside a region it would quietly succeed and break the first time
    /// anything reordered.
    fn run_graph(
        &mut self,
        body: &[FlowNode],
        parallel: Option<&ParallelSpec>,
        own: &mut HashMap<String, String>,
    ) {
        let plan =
            match super::graph::build(body, self.ctx.entries, self.ctx.helpers, self.ctx.strings) {
                Ok(p) => p,
                Err(errs) => {
                    // An unorderable region runs nothing. Falling back to written
                    // order would be the one behaviour guaranteed to be wrong: the
                    // author declared that written order is not the specification.
                    self.errors.extend(errs);
                    return;
                }
            };

        let base = self.to_state();
        // A degree is a *cap*, not an instruction: one at a time is a legal
        // schedule for any `PARALLEL(n)`, and is what a region without one gets.
        let degree = match parallel {
            Some(spec) => self.parallel_degree(spec, plan.steps.len()),
            None => 1,
        };
        let outs = schedule_graph(self.ctx, &plan, body, &base, degree, self.ctx.shuffle);

        // Merged in `plan.order` rather than in the order the steps finished,
        // so the report a region produces does not depend on how many workers
        // ran it — column order, error order and last-writer-wins cells are the
        // same at any degree, and under `--shuffle`. What varies is *execution*
        // order, which is the only thing shuffling is meant to vary.
        for &idx in &plan.order {
            let step = &plan.steps[idx];
            let Some(out) = &outs[idx] else { continue };
            self.note_step(&step.name, &out.request, out.ok);
            if out.was_skipped {
                self.skipped.push(step.name.clone());
            }
            for c in &out.columns {
                self.note_column(c);
            }
            for c in &out.timing_columns {
                self.note_timing_column(c);
            }
            for c in &out.duration_columns {
                self.note_duration_column(c);
            }
            for (k, q) in &out.column_sources {
                self.note_column_source(k, q);
            }
            self.errors.extend(out.errors.iter().cloned());
            self.warnings.extend(out.warnings.iter().cloned());
            for (k, v) in &out.cells {
                own.insert(k.clone(), v.clone());
            }
        }

        // The closing barrier: everything in the region has run, so everything
        // it captured is visible to what follows, exactly as if the block had
        // been sequential.
        for &idx in &plan.order {
            let Some(out) = &outs[idx] else { continue };
            self.step_captures
                .insert(plan.steps[idx].name.clone(), out.produced.clone());
            for (k, v) in out.produced.iter() {
                self.captures.insert(k.clone(), v.clone());
                self.capture_owner
                    .insert(k.clone(), plan.steps[idx].name.clone());
            }
        }
    }

    /// Run a `FOR <var> IN ENVS <clause>` loop: swap the target-env layer per
    /// environment and run the body once each. Baseline envs run first.
    /// Iterations are independent and may run in parallel.
    ///
    /// A *role* clause's axis is not part of the row key: baseline and
    /// candidate are the same logical row seen in two places, and they can only
    /// be paired if they agree on the key. A plain `ENVS "a","b"` list compares
    /// nothing, so that reasoning does not reach it — it is an iteration axis
    /// like `FILES` or a list, and leaving it out collapsed every iteration
    /// onto one key, where a nested comparison found a single baseline standing
    /// for the lot.
    fn run_for_envs(
        &mut self,
        node_index: usize,
        var: &str,
        clause: &EnvClause,
        body: &[FlowNode],
        parallel: Option<&ParallelSpec>,
        inherited: &HashMap<String, String>,
    ) -> Vec<ReportRow> {
        // Split the clause's roles into environments to run live and snapshot
        // files to load in place of a live run. `FILE(…)` only appears in a role
        // clause (never in a plain `ENVS "a","b"` list), so a plain clause is
        // all-live.
        let mut live: Vec<String> = Vec::new();
        let mut files: Vec<String> = Vec::new();
        // The side each one is being run as. A role is a position in this
        // comparison, not a property of the name: rolling pairs make the same
        // environment the candidate here and the baseline next time round, so
        // the collapse cannot recover it by looking the name up in a set.
        let mut live_roles: Vec<RowRole> = Vec::new();
        let mut file_roles: Vec<RowRole> = Vec::new();
        // An environment (or a snapshot path) may be named through a parameter
        // — `BASELINE("{{TARGET}}")` — so the same report can be pointed at
        // another pair of stacks without being edited. Resolved against the
        // run's whole scope, and the answer is recorded in `role_targets` so
        // the collapse looks for the same string the rows are tagged with
        // rather than deriving a second, poorer one of its own.
        let vars = self.vars_for_source();
        let resolve = |s: &String| crate::environment::substitute(s, &vars);
        let mut resolved_roles: Vec<(String, String)> = Vec::new();
        match clause {
            EnvClause::Plain(names) => {
                live = names.iter().map(resolve).collect();
                live_roles = vec![RowRole::Unassigned; live.len()];
            }
            EnvClause::Roles {
                baseline,
                comparisons,
                ..
            } => {
                for (r, role) in baseline
                    .iter()
                    .map(|r| (r, RowRole::Baseline))
                    .chain(comparisons.iter().map(|r| (r, RowRole::Candidate)))
                {
                    let target = r.target().to_string();
                    let got = resolve(&target);
                    resolved_roles.push((target, got.clone()));
                    match r {
                        RoleRef::Env(_) => {
                            live.push(got);
                            live_roles.push(role);
                        }
                        RoleRef::File(_) => {
                            files.push(got);
                            file_roles.push(role);
                        }
                    }
                }
            }
        }
        // Hand the answers to the collapse, which cannot reach them: it derives
        // a role's identity from the declared parameters alone, and a role
        // named through anything else — a capture, a prelude assignment —
        // resolves here and nowhere else. Accumulated rather than replaced,
        // since this clause is resolved again on every visit and each answer is
        // a real environment some rows are tagged with.
        for (written, got) in resolved_roles {
            note_role(&mut self.role_targets, written, got);
        }
        let mut seed = self.to_state();
        for (k, v) in inherited {
            seed.broadcast.insert(k.clone(), v.clone());
        }
        let ctx = self.ctx;
        // A plain list assigns no roles, so nothing pairs across it and its
        // value belongs in the key like any other loop's.
        let keyed = matches!(clause, EnvClause::Plain(_));
        // ...and, for the same reason, it must not displace a comparison it is
        // written *inside*. A plain `ENVS` nested in a role-bearing one still
        // produces rows belonging to the enclosing baseline or candidate side;
        // overwriting the side and the target with the inner environment's name
        // left every row `Unassigned`, and the whole comparison the report was
        // written for simply vanished from the output.
        let inherit = keyed && matches!(self.role, RowRole::Baseline | RowRole::Candidate);
        // Which comparison a side belongs to. The clause's position in the
        // tree: constant across its visits, so rolling pairs stay one
        // comparison, and distinct from any sibling clause, whose rows would
        // otherwise land on the same key with nothing to tell them apart.
        let comparison = (!keyed).then(|| {
            let mut id: Vec<String> = self.path.iter().map(|(n, _)| n.to_string()).collect();
            id.push(node_index.to_string());
            id.join("/")
        });
        let run_one = |i: usize| -> IterOut {
            let name = &live[i];
            let mut sub = Exec::from_state(ctx, seed.clone());
            sub.path.push((node_index, i));
            match ctx
                .named_envs
                .resolve(name, ctx.runner.offline(), ctx.strings)
            {
                Ok(values) => sub.target_env = Some(values),
                Err(error) => {
                    sub.errors.push(error);
                    return IterOut {
                        errors: sub.errors,
                        ..Default::default()
                    };
                }
            }
            if !inherit {
                sub.target = Some(name.clone());
                sub.role = live_roles[i];
                sub.comparison = comparison.clone();
            }
            sub.scopes.push(HashMap::new());
            sub.set_var(var, name.clone());
            if keyed {
                sub.key_parts.push(name.clone());
            }
            let rows = sub.exec_block(body);
            IterOut {
                rows,
                unfinished_rows: sub.unfinished_rows,
                role_targets: sub.role_targets,
                columns: sub.column_order,
                timing_columns: sub.timing_columns,
                duration_columns: sub.duration_columns,
                column_sources: sub.column_sources,
                errors: sub.errors,
                skipped: sub.skipped,
                warnings: sub.warnings,
            }
        };
        let Some(picked) = self.selected_iterations(node_index, live.len()) else {
            return Vec::new();
        };
        let mut rows = self.run_iterations(&picked, parallel, run_one);

        // Inject each `FILE(…)` role's saved snapshot: it is loaded once (no
        // environment is run) and its rows stand in for a live run of that role.
        // They carry the snapshot's (relative) path as their `target` — the same
        // identity `compare::comparison_roles` records for the role — and their
        // own stored row keys, so they align with the live candidates by key.
        for (fi, rel) in files.iter().enumerate() {
            let path = super::producers::resolve_path(self.ctx.root.as_deref(), rel);
            match super::baseline::Baseline::load(&path) {
                Ok(snapshot) => {
                    for (ri, br) in snapshot.rows.iter().enumerate() {
                        let mut row = br.to_row();
                        row.target = Some(rel.clone());
                        row.role = file_roles[fi];
                        // It stands in for a live run of this role, so it
                        // belongs to this comparison like any other side.
                        row.comparison = comparison.clone();
                        // A deterministic structural path (identical between the
                        // dry skeleton pass and the live run) so a streaming
                        // front-end slots the row; file roles come after the live
                        // ones, and each snapshot row gets its own ordinal.
                        let mut p = self.path.clone();
                        p.push((node_index, live.len() + fi));
                        p.push((node_index, ri));
                        row.path = p;
                        for k in row.cells.keys().cloned().collect::<Vec<_>>() {
                            self.note_column(&k);
                        }
                        if let Some(sink) = self.ctx.sink {
                            // A snapshot row is read from disk, not run: nothing
                            // could have failed while producing it.
                            sink(RowEvent::Completed {
                                row: &row,
                                errors: &[],
                            });
                        }
                        rows.push(row);
                    }
                }
                Err(e) => self
                    .errors
                    .push(format!("baseline {}: {e}", path.display())),
            }
        }
        rows
    }

    /// Execute `count` independent loop iterations — sequentially, or across a
    /// bounded thread pool when the loop is marked `PARALLEL` — and reassemble
    /// their output in iteration order (so a `PARALLEL` run is byte-identical to
    /// the sequential one, only faster). Merges each iteration's column-order
    /// notes and errors back into this `Exec`.
    fn run_iterations<F>(
        &mut self,
        indices: &[usize],
        parallel: Option<&ParallelSpec>,
        run_one: F,
    ) -> Vec<ReportRow>
    where
        F: Fn(usize) -> IterOut + Sync,
    {
        let count = indices.len();
        let outs: Vec<IterOut> = match parallel {
            Some(spec) if count > 1 => {
                let degree = self.parallel_degree(spec, count);
                let next = AtomicUsize::new(0);
                let slots: Vec<Mutex<Option<IterOut>>> =
                    (0..count).map(|_| Mutex::new(None)).collect();
                let cancel = self.ctx.cancel;
                std::thread::scope(|s| {
                    for _ in 0..degree {
                        s.spawn(|| {
                            loop {
                                let i = next.fetch_add(1, Ordering::Relaxed);
                                if i >= count {
                                    break;
                                }
                                // The stop switch is read *after* claiming an
                                // index and before running it: a worker stops
                                // taking new iterations, while the up-to-`degree`
                                // iterations already in flight run to completion
                                // and emit their rows whole.
                                if cancel.is_some_and(Cancel::stopped) {
                                    break;
                                }
                                let out = run_one(indices[i]);
                                *slots[i].lock().unwrap() = Some(out);
                            }
                        });
                    }
                });
                slots
                    .into_iter()
                    // A stopped run leaves the iterations it never claimed
                    // empty; they are absent from the report rather than
                    // present and failed.
                    .flat_map(|m| m.into_inner().unwrap())
                    .collect()
            }
            _ => indices
                .iter()
                .take_while(|_| !self.ctx.cancel.is_some_and(Cancel::stopped))
                .map(|&i| run_one(i))
                .collect(),
        };

        let mut rows = Vec::new();
        // An iteration's errors are merged into the run's flat list so the run
        // reports them (and fails) exactly once, but they are the *rows'*
        // errors and are already attributed to them. Marking the span keeps a
        // later sibling loop from inheriting them as though they were this
        // scope's own.
        let borrowed_from = self.errors.len();
        for out in outs {
            for c in &out.columns {
                self.note_column(c);
            }
            for c in &out.timing_columns {
                self.note_timing_column(c);
            }
            for c in &out.duration_columns {
                self.note_duration_column(c);
            }
            for (k, q) in &out.column_sources {
                self.note_column_source(k, q);
            }
            self.errors.extend(out.errors);
            self.skipped.extend(out.skipped);
            self.warnings.extend(out.warnings);
            for (written, got) in out.role_targets {
                for one in got {
                    note_role(&mut self.role_targets, written.clone(), one);
                }
            }
            rows.extend(out.rows);
            self.unfinished_rows.extend(out.unfinished_rows);
        }
        if self.errors.len() > borrowed_from {
            self.borrowed_errors
                .push((borrowed_from, self.errors.len()));
        }
        rows
    }

    /// Record (but don't abort on) a destructuring arity mismatch: without a
    /// `...` rest, the pattern's positions must equal the item's values; with a
    /// rest, the pattern may bind fewer.
    fn check_arity(&mut self, pattern: &Pattern, item: &ProducerItem) {
        let want = pattern.binders.len();
        let got = item.values.len();
        // A single binder over an item that also carries *named* fields is the
        // documented `TUPLES FROM "manifest.csv"` idiom (`FOR ROW IN TUPLES …`,
        // reading the columns as `{{ front }}`, `{{ expected }}`, …): the row
        // is deliberately taken whole rather than destructured, and the header
        // names are the interface. Counting that as a mismatch put one error on
        // the run for every row of the manifest — the loudest possible
        // complaint about the usage the cookbook recommends.
        if want == 1 && !item.named.is_empty() {
            return;
        }
        let ok = if pattern.rest {
            want <= got
        } else {
            want == got
        };
        if !ok {
            self.errors.push(format!(
                "pattern binds {want} value(s) but the item has {got}"
            ));
        }
    }

    /// Bind one producer tuple to a destructuring pattern (introducing the named
    /// binders into the current scope and their values into the row key).
    fn bind_pattern(&mut self, pattern: &Pattern, tuple: &[String]) {
        for (i, binder) in pattern.binders.iter().enumerate() {
            let value = tuple.get(i).cloned().unwrap_or_default();
            if let Binder::Named(n) = binder {
                self.set_var(n, value.clone());
                self.key_parts.push(value);
            }
        }
    }

    /// Expand a producer into its items (positional values + named fields).
    /// `LIST` literals and named lists are pure; `FILES`/`FOLDERS`/`TUPLES`/`ZIP`
    /// touch the filesystem via [`super::producers`], resolving relative paths
    /// against the run root and substituting `{{var}}`s in paths/globs first.
    fn expand_producer(&self, producer: &Producer) -> Result<Vec<ProducerItem>, String> {
        let root = self.ctx.root.as_deref();
        match producer {
            Producer::List(elements) => Ok(elements
                .iter()
                .map(|el| match el {
                    Element::Scalar(s) => ProducerItem::scalar(self.subst_unquoted(s)),
                    Element::Tuple(parts) => ProducerItem {
                        values: parts.iter().map(|p| self.subst_unquoted(p)).collect(),
                        named: Vec::new(),
                    },
                })
                .collect()),
            Producer::Named(name) => {
                let inner = self
                    .lists
                    .get(name)
                    .ok_or_else(|| format!("list '{name}' is not declared"))?
                    .clone();
                self.expand_producer(&inner)
            }
            Producer::Files { dir, glob } => {
                let dir = producers::resolve_path(root, &self.subst_unquoted(dir));
                let glob = glob.as_ref().map(|g| self.subst_unquoted(g));
                Ok(producers::list_files(&dir, glob.as_deref())?
                    .into_iter()
                    .map(|p| ProducerItem::scalar(p.to_string_lossy().into_owned()))
                    .collect())
            }
            Producer::Folders { dir, glob, roles } => {
                let dir = producers::resolve_path(root, &self.subst_unquoted(dir));
                let glob = glob.as_ref().map(|g| self.subst_unquoted(g));
                let roles: Vec<RoleBinding> = roles
                    .iter()
                    .map(|r| RoleBinding {
                        name: r.name.clone(),
                        glob: self.subst_unquoted(&r.glob),
                        optional: r.optional,
                    })
                    .collect();
                // A recursive walk searches a tree, so the intermediate folders
                // it must visit simply aren't results; a flat walk enumerates a
                // known set, so a mis-shaped member stays a loud failure.
                let on_missing = if glob.as_deref().is_some_and(|g| g.contains("**")) {
                    producers::Missing::Skip
                } else {
                    producers::Missing::Error
                };
                let mut items = Vec::new();
                for folder in producers::list_folders(&dir, glob.as_deref())? {
                    let Some(named) = producers::folder_roles(&folder, &roles, on_missing)? else {
                        continue;
                    };
                    items.push(ProducerItem {
                        values: vec![folder.to_string_lossy().into_owned()],
                        named,
                    });
                }
                Ok(items)
            }
            Producer::Tuples { path } => {
                let path = producers::resolve_path(root, &self.subst_unquoted(path));
                producers::read_tuples(&path)
            }
            Producer::Zip(parts) => {
                let lists: Result<Vec<Vec<ProducerItem>>, String> =
                    parts.iter().map(|p| self.expand_producer(p)).collect();
                producers::zip_items(lists?)
            }
            Producer::Concat(parts) => {
                let lists: Result<Vec<Vec<ProducerItem>>, String> =
                    parts.iter().map(|p| self.expand_producer(p)).collect();
                producers::concat_items(lists?)
            }
        }
    }

    /// Substitute `{{var}}`s in `s` (after stripping a whole-string quote).
    fn subst_unquoted(&self, s: &str) -> String {
        substitute(&unquote(s), &self.vars_for_source())
    }
}

// --- helpers ---------------------------------------------------------------

/// Patch one field of a request for a single call (`USING(target = "value")`).
///
/// Two different rules, because two different risks:
///
/// * `header`/`query`/`cookie`/`option` are **upserted**. Adding a header the
///   request never had (`header.X-Run-Id`) is a normal thing to want, and a
///   mistyped header name costs nothing worse than an ignored header.
/// * `form`/`multipart` fields must **already exist**. These describe the shape
///   of a payload the request's author designed; inventing a field because
///   `multipart.fil` was mistyped would send a subtly wrong body and report a
///   healthy `200`, which is the exact failure this whole feature exists to
///   prevent. A typo is an error instead.
///
/// A disabled row that is targeted is re-enabled: an override says "send this
/// value", and honouring the value while leaving the row switched off would be
/// a null-op nobody could explain.
pub(super) fn apply_override(
    entry: &mut HurlEntry,
    target: &OverrideTarget,
    value: String,
) -> Result<(), String> {
    fn upsert(rows: &mut Vec<crate::hurl::KvRow>, key: &str, value: String) {
        match rows.iter_mut().find(|r| r.key == key) {
            Some(row) => {
                row.value = value;
                row.enabled = true;
            }
            None => rows.push(crate::hurl::KvRow::new(key, value)),
        }
    }

    match target {
        OverrideTarget::Url => entry.url = value,
        OverrideTarget::Body => entry.body_src = Some(value),
        OverrideTarget::Header(k) => upsert(&mut entry.headers, k, value),
        OverrideTarget::Query(k) => upsert(&mut entry.queries, k, value),
        OverrideTarget::Cookie(k) => upsert(&mut entry.cookies, k, value),
        OverrideTarget::Option(k) => upsert(&mut entry.options, k, value),
        OverrideTarget::Form(k) | OverrideTarget::Multipart(k) => {
            match entry.form_fields.iter_mut().find(|f| &f.key == k) {
                Some(field) => {
                    // A file row *stores* the path alone: `file,PATH; TYPE` is
                    // the Hurl spelling of it, added back when the request is
                    // serialized. Someone who copies that spelling out of the
                    // collection into an override — the obvious thing to do,
                    // since it is what the row looks like on screen — means the
                    // same thing by it, so read it rather than nesting it. Left
                    // alone it produced `file,file,/a/b\;video/webm; video/webm`
                    // and a file-not-found naming a path nobody wrote.
                    if field.kind.is_multipart()
                        && let Some(spec) = value.strip_prefix("file,")
                    {
                        let parsed = crate::hurl::parse_file_form_value(k, spec);
                        field.value = parsed.value;
                        // A spelling that names no content type keeps the row's
                        // own, which is the collection's considered answer.
                        if parsed.content_type.is_some() {
                            field.content_type = parsed.content_type;
                        }
                    } else {
                        field.value = value;
                    }
                    field.enabled = true;
                }
                None => {
                    let known: Vec<&str> =
                        entry.form_fields.iter().map(|f| f.key.as_str()).collect();
                    let known = if known.is_empty() {
                        "it has no form fields".to_string()
                    } else {
                        format!("it has: {}", known.join(", "))
                    };
                    let section = match target {
                        OverrideTarget::Form(_) => "form",
                        _ => "multipart",
                    };
                    return Err(format!("has no {section} field '{k}' ({known})"));
                }
            }
        }
        OverrideTarget::BasicAuthUser => {
            let (_, pass) = entry.basic_auth.clone().unwrap_or_default();
            entry.basic_auth = Some((value, pass));
        }
        OverrideTarget::BasicAuthPass => {
            let (user, _) = entry.basic_auth.clone().unwrap_or_default();
            entry.basic_auth = Some((user, value));
        }
    }
    Ok(())
}

/// The leaf (last `/`-segment) of a request title — the default alias.
pub(super) fn leaf(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// Strip one layer of surrounding double quotes if the whole string is quoted.
fn unquote(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t[1..t.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

/// A compact `passed/total` summary of an entry's asserts (empty when there are
/// none), surfaced as the `alias.Asserts` intrinsic column.
fn asserts_summary(eo: &EntryOutcome) -> String {
    let total = eo.asserts.len();
    if total == 0 {
        return String::new();
    }
    let passed = eo.asserts.iter().filter(|a| a.passed).count();
    format!("{passed}/{total}")
}

/// The intrinsic column suffixes every `REPORT REQUEST` emits (before any
/// `[Reports]`/`WITH` fields), in their fixed emission order. Shared so
/// validation of a `SHOW(...)` selector knows the always-present field names.
///
/// `Time` is the whole transfer; `TimeSetup`/`TimeWait`/`TimeDownload` are its
/// parts (see [`crate::hurl::EntryOutcome::setup_ms`]) and always sum to it.
/// They exist because `Time` alone can't answer "was the server slow, or was my
/// own machine?" — under a wide `PARALLEL` run, connection setup and a
/// saturated uplink inflate `Time` while the server is untouched, and only the
/// breakdown shows that.
/// The subset of [`INTRINSIC_FIELDS`] that a request emits *only* when SHOW
/// names it. Unlike the rest, these are diagnostic detail rather than part of
/// the default shape of a report, so they stay out of the way until asked for.
pub(crate) const OPT_IN_INTRINSIC_FIELDS: [&str; 3] = ["TimeSetup", "TimeWait", "TimeDownload"];

/// The intrinsics that measure *elapsed time*. They are the ones no two runs
/// ever agree on, so they are excluded from comparison diffs — both under their
/// own names (by [`crate::report::compare`]) and under any name a `[Reports]`
/// or `WITH` field aliases them to (recorded per run in
/// [`crate::report::model::ReportResult::timing_columns`]).
pub(crate) const TIMING_INTRINSIC_FIELDS: [&str; 4] =
    ["Time", "TimeSetup", "TimeWait", "TimeDownload"];

pub(crate) const INTRINSIC_FIELDS: [&str; 8] = [
    "HttpStatus",
    "Time",
    "TimeSetup",
    "TimeWait",
    "TimeDownload",
    "Asserts",
    "Error",
    "Response",
];

/// Evaluate one `[Reports]`/`WITH` field query against an already-received
/// response, *tolerantly*: a non-match (or an unsupported query type) returns
/// `None` (so the caller renders the no-match marker) rather than failing.
///
/// Supported query types (a practical subset of Hurl's grammar):
/// - `status` — the numeric HTTP status.
/// - `header "Name"` — the first matching response header (case-insensitive).
/// - `body` — the whole response body (as received).
/// - `jsonpath "$.a.b[0]"` — a dotted/indexed path into a JSON body; additional
///   `jsonpath "…"` stages parse the preceding string as JSON.
/// - `regex "pat"` — first capture group (or whole match) against the body.
fn eval_field(query: &str, eo: &EntryOutcome) -> Option<String> {
    let query = query.trim();
    let (kind, rest) = match query.split_once(char::is_whitespace) {
        Some((k, r)) => (k, r.trim()),
        None => (query, ""),
    };
    match kind {
        "status" => Some(eo.status.to_string()),
        "body" => Some(eo.raw_body.clone()),
        "header" => {
            let name = string_arg(rest)?;
            eo.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(&name))
                .map(|(_, v)| v.clone())
        }
        "jsonpath" => {
            let paths = jsonpath_args(rest)?;
            let root: serde_json::Value = serde_json::from_str(&eo.raw_body).ok()?;
            let mut value = json_path_get(&root, &paths[0])?;
            for path in &paths[1..] {
                // Hurl's JSONPath filter accepts strings only. Rendering a
                // node first would silently turn objects/scalars into valid
                // filter inputs, unlike Hurl and unlike the response's type.
                let root = serde_json::from_str(value.as_str()?).ok()?;
                value = json_path_get(&root, path)?;
            }
            Some(json_value_to_string(value))
        }
        "regex" => {
            let pat = string_arg(rest)?;
            let re = regex::Regex::new(&pat).ok()?;
            let caps = re.captures(&eo.raw_body)?;
            caps.get(1)
                .or_else(|| caps.get(0))
                .map(|m| m.as_str().to_string())
        }
        _ => None,
    }
}

fn report_field_queries(base: &HurlEntry, with: &[WithItem]) -> Vec<(String, String)> {
    let mut fields = base.reports.clone();
    for item in with {
        if let WithItem::Field { name, query, .. } = item {
            fields.retain(|(field, _)| field != name);
            fields.push((name.clone(), query.clone()));
        }
    }
    fields
}

/// Parse the entire JSONPath chain before evaluating any stage. Reuse the
/// PaperTrail string parser so escaped quotes/backslashes are consumed once;
/// an unknown filter or malformed suffix must not return a partial result.
fn jsonpath_args(mut input: &str) -> Option<Vec<String>> {
    let mut paths = Vec::new();
    loop {
        let (rest, path) = super::parser::string_lit(input).ok()?;
        paths.push(path);
        if rest.trim().is_empty() {
            return Some(paths);
        }
        if !rest.starts_with(char::is_whitespace) {
            return None;
        }
        let (kind, args) = rest.trim_start().split_once(char::is_whitespace)?;
        if kind != "jsonpath" {
            return None;
        }
        input = args;
    }
}

/// The double-quoted string argument of a query (`header "X"` → `X`). Returns
/// `None` if the argument isn't a simple quoted string.
fn string_arg(s: &str) -> Option<String> {
    let s = s.trim();
    let inner = s.strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.replace("\\\"", "\"").replace("\\\\", "\\"))
}

/// Evaluate a minimal JSONPath (`$`, `.key`, `["key"]`/`['key']`, `[index]`)
/// against a JSON value, plus the one filter shape that real payloads force on
/// a report: `[?(@.key == 'x')]`.
///
/// The filter is not generality for its own sake. An API that returns its
/// fields as a *list of key/value objects* — `CardInfo`, `files`, `breakdown`
/// — has no addressable path to a named field at all without one, so every
/// column reading such a payload would otherwise have to be captured in the
/// collection and read back through a computed column. Supported comparisons
/// are `==` and `!=` against a quoted string or a number; `@.key` may be any
/// dotted path within the element.
///
/// Wildcards and recursive descent remain unimplemented.
///
/// Shared with the `jsonpath()` generator function (see `generators::json_path`,
/// which wraps this to say *why* a path found nothing). One implementation
/// rather than two on purpose: the same path written in a report column and in
/// a `[Gen]` row has to mean the same thing, and two hand-rolled walkers that
/// agree on the easy paths and differ on the hard ones is the worst outcome
/// available.
pub(crate) fn json_path_get(root: &serde_json::Value, path: &str) -> Option<serde_json::Value> {
    let rest = path.strip_prefix('$')?;
    // A filter turns one node into *many*, so the walk carries a set rather
    // than a single node. Before any filter the set is the single root, which
    // is why the ordinary path shapes behave exactly as they did.
    let mut cur: Vec<&serde_json::Value> = vec![root];
    // Whether a filter has widened the walk. It decides how the result is
    // returned: an un-filtered path yields the node it landed on, while a
    // filtered one yields a list — collapsed to the bare value when it holds
    // exactly one, which is what makes `[?(@.key=='full_name')].value` read as
    // the string it matched rather than a one-element array.
    let mut filtered = false;
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'.' => {
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i] != b'.' && bytes[i] != b'[' {
                    i += 1;
                }
                let key = &rest[start..i];
                if key.is_empty() {
                    return None;
                }
                cur = cur.iter().filter_map(|v| v.get(key)).collect();
            }
            b'[' => {
                let end = rest[i..].find(']')? + i;
                let inner = rest[i + 1..end].trim();
                if let Some(pred) = inner.strip_prefix("?(").and_then(|s| s.strip_suffix(')')) {
                    let pred = parse_filter(pred)?;
                    cur = cur
                        .iter()
                        .flat_map(|v| v.as_array().map(|a| a.iter()).into_iter().flatten())
                        .filter(|el| pred.matches(el))
                        .collect();
                    filtered = true;
                } else if let Some(k) = inner
                    .strip_prefix('"')
                    .and_then(|k| k.strip_suffix('"'))
                    .or_else(|| inner.strip_prefix('\'').and_then(|k| k.strip_suffix('\'')))
                {
                    cur = cur.iter().filter_map(|v| v.get(k)).collect();
                } else {
                    let idx: usize = inner.parse().ok()?;
                    cur = cur.iter().filter_map(|v| v.get(idx)).collect();
                }
                i = end + 1;
            }
            _ => return None,
        }
        // An un-filtered path that has run out of nodes is a miss, exactly as
        // the `?` on `cur.get(...)` used to be.
        if !filtered && cur.is_empty() {
            return None;
        }
    }
    if filtered {
        return match cur.len() {
            0 => None,
            1 => Some(cur[0].clone()),
            _ => Some(serde_json::Value::Array(cur.into_iter().cloned().collect())),
        };
    }
    cur.first().map(|v| (*v).clone())
}

/// A `[?(@.path == 'literal')]` predicate: the path within an element, whether
/// the comparison is negated, and the value to compare against.
struct JsonFilter {
    path: String,
    negated: bool,
    value: serde_json::Value,
}

impl JsonFilter {
    fn matches(&self, el: &serde_json::Value) -> bool {
        // A path that doesn't exist in this element is not equal to anything —
        // and *is* unequal to everything, so `!=` matches it. That mirrors the
        // way an absent key behaves in every other JSONPath implementation.
        let found = json_path_get(el, &self.path);
        let eq = found.as_ref() == Some(&self.value);
        eq != self.negated
    }
}

/// Parse the inside of a `?(…)` predicate. Only `@.path == literal` and
/// `@.path != literal` are recognised; anything else yields `None`, which
/// leaves the whole query a miss rather than a silently wrong match.
fn parse_filter(pred: &str) -> Option<JsonFilter> {
    let (lhs, rhs, negated) = match pred.split_once("==") {
        Some((l, r)) => (l, r, false),
        None => {
            let (l, r) = pred.split_once("!=")?;
            (l, r, true)
        }
    };
    let path = lhs.trim().strip_prefix('@')?.trim();
    if path.is_empty() {
        return None;
    }
    let rhs = rhs.trim();
    let value = if let Some(s) = rhs
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        .or_else(|| rhs.strip_prefix('"').and_then(|s| s.strip_suffix('"')))
    {
        serde_json::Value::String(s.to_string())
    } else {
        serde_json::from_str(rhs).ok()?
    };
    Some(JsonFilter {
        // `json_path_get` wants a `$`-rooted path, and `@` is "this element".
        path: format!("${path}"),
        negated,
        value,
    })
}

/// Render a JSON value as a report cell: a string node yields its inner text
/// (no quotes); anything else its compact JSON form — never lossy.
fn json_value_to_string(v: serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s,
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hurl::AssertOutcome;
    use crate::report::model::StatKind;
    use crate::report::parse_flow;
    use std::sync::Mutex;

    /// A canned response for a request title, built fresh into an
    /// [`EntryOutcome`] on each call (which isn't `Clone`).
    #[derive(Clone, Default)]
    struct Canned {
        status: u16,
        raw_body: String,
        pretty_body: String,
        captures: Vec<(String, String)>,
        /// What the request's `[Gen]` block computed for this send. Separate
        /// from `captures` because the two are produced at different moments —
        /// before the request leaves and after the answer arrives — and a
        /// teardown is allowed to trust them differently.
        generated: Vec<(String, String)>,
        headers: Vec<(String, String)>,
        asserts: Vec<(bool,)>,
        duration_ms: u64,
        setup_ms: u64,
        wait_ms: u64,
        download_ms: u64,
        error: Option<String>,
    }

    /// A fake [`EntryRunner`] that records every `(title, vars)` it is asked to
    /// run and returns a per-title canned response, so the interpreter can be
    /// exercised with zero network. It also tracks peak concurrency (via
    /// `active`/`max_active`) so parallel execution can be observed, with an
    /// optional per-call `delay_ms` to widen the concurrency window.
    struct Fake {
        canned: HashMap<String, Canned>,
        calls: Mutex<Vec<(String, HashMap<String, String>)>>,
        /// Every entry as it was actually handed to the runner — the only way
        /// to observe a `USING(target = …)` override, which patches the entry
        /// rather than the variables.
        sent: Mutex<Vec<HurlEntry>>,
        active: AtomicUsize,
        max_active: AtomicUsize,
        delay_ms: u64,
        /// A title whose request panics, standing in for anything that can
        /// unwind inside a worker thread.
        panic_on: Option<String>,
    }

    impl Fake {
        fn new(canned: &[(&str, Canned)]) -> Self {
            Fake {
                canned: canned
                    .iter()
                    .map(|(k, c)| (k.to_string(), c.clone()))
                    .collect(),
                calls: Mutex::new(Vec::new()),
                sent: Mutex::new(Vec::new()),
                active: AtomicUsize::new(0),
                max_active: AtomicUsize::new(0),
                delay_ms: 0,
                panic_on: None,
            }
        }
        /// Add a per-call delay so overlapping (parallel) calls are observable.
        fn with_delay(mut self, ms: u64) -> Self {
            self.delay_ms = ms;
            self
        }
        /// Make one request panic, to exercise unwinding out of a worker.
        fn panicking_on(mut self, title: &str) -> Self {
            self.panic_on = Some(title.to_string());
            self
        }
        /// The titles sent, in the order they were sent.
        fn call_order(&self) -> Vec<String> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .map(|(t, _)| t.clone())
                .collect()
        }
        fn call_vars(&self, title: &str) -> HashMap<String, String> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .find(|(t, _)| t == title)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        }
        /// The entry sent for `title`, as the runner received it.
        fn sent_entry(&self, title: &str) -> Option<HurlEntry> {
            self.sent
                .lock()
                .unwrap()
                .iter()
                .find(|e| e.title == title)
                .cloned()
        }
        fn call_count(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
        /// The highest number of concurrent `run` calls observed.
        fn peak_concurrency(&self) -> usize {
            self.max_active.load(Ordering::Relaxed)
        }
    }

    impl EntryRunner for Fake {
        fn run(&self, base: &HurlEntry, vars: &HashMap<String, String>) -> RunOutput {
            let now = self.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_active.fetch_max(now, Ordering::SeqCst);
            if self.panic_on.as_deref() == Some(base.title.as_str()) {
                panic!("deliberate test panic in {}", base.title);
            }
            if self.delay_ms > 0 {
                std::thread::sleep(std::time::Duration::from_millis(self.delay_ms));
            }
            self.calls
                .lock()
                .unwrap()
                .push((base.title.clone(), vars.clone()));
            self.sent.lock().unwrap().push(base.clone());
            let c = self.canned.get(&base.title).cloned().unwrap_or_default();
            let eo = EntryOutcome {
                entry_index: 0,
                superseded: false,
                method: base.method.clone(),
                url: base.url.clone(),
                status: c.status,
                status_text: String::new(),
                headers: c.headers,
                body: if c.pretty_body.is_empty() {
                    c.raw_body.clone()
                } else {
                    c.pretty_body
                },
                raw_body: c.raw_body,
                asserts: c
                    .asserts
                    .iter()
                    .map(|(p,)| AssertOutcome {
                        expr: String::new(),
                        passed: *p,
                        detail: String::new(),
                    })
                    .collect(),
                captures: c.captures,
                duration_ms: c.duration_ms,
                setup_ms: c.setup_ms,
                wait_ms: c.wait_ms,
                download_ms: c.download_ms,
                ok: c.error.is_none(),
                error: c.error.clone(),
            };
            self.active.fetch_sub(1, Ordering::SeqCst);
            RunOutput {
                generated: c.generated.into_iter().collect(),
                entries: vec![eo],
                error: c.error,
            }
        }
    }

    /// Build an entry with the given title and optional `[Reports]` fields.
    fn entry(title: &str, reports: &[(&str, &str)]) -> HurlEntry {
        HurlEntry {
            title: title.to_string(),
            method: "GET".into(),
            url: "http://x".into(),
            reports: reports
                .iter()
                .map(|(n, q)| (n.to_string(), q.to_string()))
                .collect(),
            ..Default::default()
        }
    }

    fn run(
        src: &str,
        entries: &[HurlEntry],
        base_vars: &[(&str, &str)],
        named_envs: &[(&str, &[(&str, &str)])],
        fake: &dyn EntryRunner,
    ) -> ReportResult {
        let flow = parse_flow(src).expect("flow parses");
        let ctx = RunContext {
            entries,
            helpers: &[],
            base_vars: base_vars
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            named_envs: named_envs
                .iter()
                .map(|(name, kvs)| {
                    (
                        name.to_string(),
                        kvs.iter()
                            .map(|(k, v)| (k.to_string(), v.to_string()))
                            .collect(),
                    )
                })
                .collect(),
            root: None,
            runner: fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        run_flow(&flow, &ctx)
    }

    /// Run `src` with both named environments and explicit parameter values —
    /// what a comparison whose stacks are chosen at run time needs.
    fn run_envs_with_params(
        src: &str,
        entries: &[HurlEntry],
        named_envs: &[(&str, &[(&str, &str)])],
        params: &[(&str, &str)],
        fake: &Fake,
    ) -> ReportResult {
        let flow = parse_flow(src).expect("flow parses");
        let ctx = RunContext {
            entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: named_envs
                .iter()
                .map(|(name, kvs)| {
                    (
                        name.to_string(),
                        kvs.iter()
                            .map(|(k, v)| (k.to_string(), v.to_string()))
                            .collect(),
                    )
                })
                .collect(),
            root: None,
            runner: fake,
            strings: crate::i18n::Strings::english(),
            params: params
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        run_flow(&flow, &ctx)
    }

    /// Two loops one after the other are two independent sets of rows. The
    /// first loop's failures are merged into the run's flat error list so the
    /// run reports them once and fails, and for a while that list was also what
    /// a later loop's rows inherited as "the reason this row is wrong" — so a
    /// broken request in the first loop wrote itself onto every row of the
    /// second, which had run perfectly. An error travels *down* into a loop
    /// from the scope around it, never *sideways* from the loop before it.
    #[test]
    fn a_broken_loop_does_not_blame_the_loop_that_follows_it() {
        let fake = Fake::new(&[
            (
                "boom",
                Canned {
                    error: Some("connection refused".into()),
                    ..Default::default()
                },
            ),
            (
                "fine",
                Canned {
                    status: 200,
                    ..Default::default()
                },
            ),
        ]);
        let entries = [entry("boom", &[]), entry("fine", &[])];
        let src = "FOR A IN [\"x\"]\n    REPORT REQUEST boom AS b\nEND\n\
                   FOR C IN [\"y\"]\n    REPORT REQUEST fine AS f\nEND\n";

        let res = run(src, &entries, &[], &[], &fake);
        assert_eq!(res.rows.len(), 2, "one row per loop");
        assert_eq!(
            res.errors.len(),
            1,
            "the run still reports the failure exactly once: {:?}",
            res.errors
        );

        let first = &res.rows[0];
        let second = &res.rows[1];
        assert!(
            first
                .errors
                .iter()
                .any(|e| e.contains("connection refused")),
            "the row whose request failed owns the error: {:?}",
            first.errors
        );
        assert!(
            second.errors.is_empty(),
            "the second loop ran clean and must not inherit the first's failure: {:?}",
            second.errors
        );
    }

    /// The other half of the same rule: an error raised in the scope *around* a
    /// loop is inherited by every row the loop produces, because it really is
    /// the reason they are wrong.
    #[test]
    fn a_failure_before_a_loop_is_still_the_reason_its_rows_are_wrong() {
        let fake = Fake::new(&[
            (
                "boom",
                Canned {
                    error: Some("connection refused".into()),
                    ..Default::default()
                },
            ),
            (
                "fine",
                Canned {
                    status: 200,
                    ..Default::default()
                },
            ),
        ]);
        let entries = [entry("boom", &[]), entry("fine", &[])];
        let src = "REQUEST boom AS b\n\
                   FOR C IN [\"y\", \"z\"]\n    REPORT REQUEST fine AS f\nEND\n";

        let res = run(src, &entries, &[], &[], &fake);
        assert_eq!(res.rows.len(), 2);
        for row in &res.rows {
            assert!(
                row.errors.iter().any(|e| e.contains("connection refused")),
                "an enclosing-scope failure reaches the rows below it: {:?}",
                row.errors
            );
        }
    }

    /// Which two stacks a comparison runs against is the thing most worth
    /// parameterising, so an `ENVS` clause may name them through parameters.
    /// Both halves have to agree: the loop visits the resolved environments and
    /// the finalize-phase collapse looks for those same targets — resolve one
    /// and not the other and every comparison comes back unmatched.
    #[test]
    fn a_comparison_can_be_pointed_at_its_stacks_by_parameter() {
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                raw_body: "{\"a\":1}".into(),
                duration_ms: 7,
                ..Default::default()
            },
        )]);
        let entries = [entry("r", &[])];
        let src = "PARAM BASELINE_ENV = \"prod\"\nPARAM COMPARE_ENV = \"staging\"\n\
                   FOR T IN ENVS BASELINE(\"{{BASELINE_ENV}}\"), COMPARISON(\"{{COMPARE_ENV}}\")\n\
                       REPORT REQUEST r AS proc\nEND\n";
        let envs = [
            ("prod", &[][..]),
            ("staging", &[][..]),
            ("prod-eu", &[][..]),
            ("staging-eu", &[][..]),
        ];

        // On its declared defaults: one collapsed row, no run errors.
        let res = run_envs_with_params(src, &entries, &envs, &[], &fake);
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert_eq!(res.rows.len(), 1);
        assert_eq!(res.rows[0].target.as_deref(), Some("staging"));

        // Pointed at another pair without the file being edited.
        let res = run_envs_with_params(
            src,
            &entries,
            &envs,
            &[("BASELINE_ENV", "prod-eu"), ("COMPARE_ENV", "staging-eu")],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert_eq!(res.rows.len(), 1);
        assert_eq!(
            res.rows[0].target.as_deref(),
            Some("staging-eu"),
            "the collapse kept the candidate row for the chosen comparison env"
        );
    }

    // --- USING(…) ----------------------------------------------------------

    /// A request that declares the parameter the statement requires runs
    /// normally: `USING` asserts, it does not bind.
    #[test]
    fn a_satisfied_requirement_sends_the_request() {
        let mut entries = vec![entry("upload", &[])];
        entries[0].options = vec![crate::hurl::KvRow::new("variable", "FILE=./sample.pdf")];
        let fake = Fake::new(&[("upload", Canned::default())]);

        let res = run(
            "# collection: c\n\nFILE=./real.pdf\nREQUEST upload USING(FILE)\n",
            &entries,
            &[],
            &[],
            &fake,
        );

        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert_eq!(fake.call_count(), 1);
        assert_eq!(
            fake.call_vars("upload").get("FILE").map(String::as_str),
            Some("./real.pdf")
        );
    }

    /// The case the clause exists for: a flow copied onto a collection whose
    /// request was never parameterised. Nothing is sent, and the error names
    /// the fix — as opposed to a healthy `200` for the wrong file.
    #[test]
    fn an_unmet_requirement_stops_the_send() {
        let entries = vec![entry("upload", &[])];
        let fake = Fake::new(&[("upload", Canned::default())]);

        let res = run(
            "# collection: c\n\nFILE=./real.pdf\nREQUEST upload USING(FILE)\n",
            &entries,
            &[],
            &[],
            &fake,
        );

        assert_eq!(fake.call_count(), 0, "the request must not be sent");
        assert_eq!(res.errors.len(), 1);
        assert!(
            res.errors[0].contains("does not declare a parameter 'FILE'"),
            "{:?}",
            res.errors
        );
    }

    /// A reported request that can't meet its requirement still produces a row,
    /// with the reason in its `Error` cell — the report's standing contract.
    #[test]
    fn an_unmet_requirement_reports_an_error_cell() {
        let entries = vec![entry("upload", &[])];
        let fake = Fake::new(&[("upload", Canned::default())]);

        let res = run(
            "# collection: c\n\nREPORT REQUEST upload USING(FILE)\n",
            &entries,
            &[],
            &[],
            &fake,
        );

        assert_eq!(res.rows.len(), 1);
        assert!(
            res.rows[0].cells["upload.Error"].contains("does not declare a parameter 'FILE'"),
            "{:?}",
            res.rows[0].cells
        );
    }

    /// The override form patches the entry itself, for a request that can't be
    /// parameterised (a read-only helper collection). The value is interpolated
    /// against the row's scope like any other template.
    #[test]
    fn an_override_patches_the_entry_before_it_is_sent() {
        let mut entries = vec![entry("upload", &[])];
        entries[0].form_fields = vec![crate::hurl::FormField {
            key: "file".into(),
            value: "./sample.pdf".into(),
            kind: crate::hurl::FormFieldKind::File,
            enabled: true,
            ..Default::default()
        }];
        let fake = Fake::new(&[("upload", Canned::default())]);

        let res = run(
            "# collection: c\n\nDOC=./real.pdf\nREQUEST upload USING(multipart.file = \"{{DOC}}\", header.X-Run = \"7\")\n",
            &entries,
            &[],
            &[],
            &fake,
        );

        assert!(res.errors.is_empty(), "{:?}", res.errors);
        let sent = fake.sent_entry("upload").expect("sent");
        assert_eq!(sent.form_fields[0].value, "./real.pdf");
        assert_eq!(
            sent.headers
                .iter()
                .find(|h| h.key == "X-Run")
                .map(|h| h.value.as_str()),
            Some("7"),
            "a header the request never had is added",
        );
    }

    /// A file row's stored value is the path alone; `file,PATH; TYPE` is only
    /// how a `.hurl` file spells it. Copying that spelling into an override is
    /// the natural mistake — it is what the row looks like on screen — so it is
    /// read rather than nested, which is what produced `file,file,…\;video/webm`
    /// and a file-not-found naming a path nobody had written.
    #[test]
    fn a_file_override_may_be_written_the_way_the_collection_spells_it() {
        let mut entries = vec![entry("upload", &[])];
        entries[0].form_fields = vec![crate::hurl::FormField {
            key: "clip".into(),
            value: String::new(),
            kind: crate::hurl::FormFieldKind::File,
            content_type: Some("video/webm".into()),
            // Off until a flow asks for it: the disabled row is the whole
            // reason someone reaches for this override in the first place.
            enabled: false,
            ..Default::default()
        }];
        let fake = Fake::new(&[("upload", Canned::default())]);

        let res = run(
            "# collection: c\n\nV=/tmp/a b.webm\nREQUEST upload USING(multipart.clip = \"file,{{V}};video/mp4\")\n",
            &entries,
            &[],
            &[],
            &fake,
        );

        assert!(res.errors.is_empty(), "{:?}", res.errors);
        let sent = fake.sent_entry("upload").expect("sent");
        assert_eq!(
            sent.form_fields[0].value, "/tmp/a b.webm",
            "the path is the path, escaping and all"
        );
        assert_eq!(
            sent.form_fields[0].content_type.as_deref(),
            Some("video/mp4"),
            "and a content type the spelling names replaces the row's"
        );
        assert!(
            sent.form_fields[0].enabled,
            "overriding a row switches it on"
        );
    }

    /// Without that spelling the value is the path verbatim, and the row keeps
    /// the content type the collection chose for it.
    #[test]
    fn a_bare_path_override_keeps_the_rows_own_content_type() {
        let mut entries = vec![entry("upload", &[])];
        entries[0].form_fields = vec![crate::hurl::FormField {
            key: "clip".into(),
            value: String::new(),
            kind: crate::hurl::FormFieldKind::File,
            content_type: Some("video/webm".into()),
            enabled: false,
            ..Default::default()
        }];
        let fake = Fake::new(&[("upload", Canned::default())]);

        run(
            "# collection: c\n\nREQUEST upload USING(multipart.clip = \"/tmp/a.webm\")\n",
            &entries,
            &[],
            &[],
            &fake,
        );

        let sent = fake.sent_entry("upload").expect("sent");
        assert_eq!(sent.form_fields[0].value, "/tmp/a.webm");
        assert_eq!(
            sent.form_fields[0].content_type.as_deref(),
            Some("video/webm")
        );
    }

    /// The collection's own entry is untouched: an override is per call, so the
    /// next iteration (and every other statement) starts from the original.
    #[test]
    fn an_override_does_not_leak_into_the_collection() {
        let mut entries = vec![entry("upload", &[])];
        entries[0].url = "http://x/original".into();
        let fake = Fake::new(&[("upload", Canned::default())]);

        run(
            "# collection: c\n\nREQUEST upload USING(url = \"http://x/patched\")\n",
            &entries,
            &[],
            &[],
            &fake,
        );

        assert_eq!(entries[0].url, "http://x/original");
        assert_eq!(fake.sent_entry("upload").unwrap().url, "http://x/patched");
    }

    /// A `multipart`/`form` override must name a field the request has: a typo
    /// would otherwise invent a field and send a subtly wrong body.
    #[test]
    fn an_override_of_a_missing_form_field_stops_the_send() {
        let entries = vec![entry("upload", &[])];
        let fake = Fake::new(&[("upload", Canned::default())]);

        let res = run(
            "# collection: c\n\nREQUEST upload USING(multipart.fil = \"x\")\n",
            &entries,
            &[],
            &[],
            &fake,
        );

        assert_eq!(fake.call_count(), 0);
        assert!(
            res.errors[0].contains("has no multipart field 'fil'"),
            "{:?}",
            res.errors
        );
    }

    /// Run `src` with explicit parameter values, as a run settings form or a
    /// `--param` flag would supply them.
    fn run_with_params(
        src: &str,
        entries: &[HurlEntry],
        params: &[(&str, &str)],
        fake: &Fake,
    ) -> ReportResult {
        let flow = parse_flow(src).expect("flow parses");
        let ctx = RunContext {
            entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: fake,
            strings: crate::i18n::Strings::english(),
            params: params
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        run_flow(&flow, &ctx)
    }

    fn param_entries() -> Vec<HurlEntry> {
        vec![HurlEntry {
            title: "get".into(),
            method: "GET".into(),
            url: "http://x/{{TARGET}}".into(),
            reports: vec![("Url".into(), "url".into())],
            ..Default::default()
        }]
    }

    /// The whole point of a parameter: the same file runs against a different
    /// value without being edited.
    #[test]
    fn a_chosen_parameter_value_reaches_the_request() {
        let entries = param_entries();
        let fake = Fake::new(&[(
            "get",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let src = "PARAM ENV TARGET = \"staging\"\nREPORT TARGET AS Target\nREPORT REQUEST get\n";

        let on_defaults = run_with_params(src, &entries, &[], &fake);
        assert!(on_defaults.errors.is_empty(), "{:?}", on_defaults.errors);
        assert_eq!(on_defaults.rows[0].cells.get("Target").unwrap(), "staging");

        let overridden = run_with_params(src, &entries, &[("TARGET", "prod")], &fake);
        assert_eq!(overridden.rows[0].cells.get("Target").unwrap(), "prod");
    }

    /// A required parameter nobody supplied must stop with a reason, not run
    /// with a hole in every URL. The name is left unset so the requests that
    /// depend on it are visibly wrong rather than plausibly wrong.
    #[test]
    fn a_missing_required_parameter_is_a_run_error() {
        let entries = param_entries();
        let fake = Fake::new(&[(
            "get",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let src = "PARAM TEXT TARGET\nREPORT REQUEST get\n";
        let result = run_with_params(src, &entries, &[], &fake);
        assert_eq!(result.errors.len(), 1, "{:?}", result.errors);
        assert!(result.errors[0].contains("TARGET"), "{:?}", result.errors);

        let supplied = run_with_params(src, &entries, &[("TARGET", "au")], &fake);
        assert!(supplied.errors.is_empty(), "{:?}", supplied.errors);
    }

    /// A value from outside the file is held to the declaration's own rules —
    /// otherwise the type is only advice to the form that collected it.
    #[test]
    fn a_supplied_value_that_breaks_its_own_rules_stops_the_run() {
        let entries = param_entries();
        let fake = Fake::new(&[(
            "get",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let src = "PARAM CHOICE(\"au\", \"eu\") TARGET = \"au\"\nREPORT REQUEST get\n";
        let bad = run_with_params(src, &entries, &[("TARGET", "us")], &fake);
        assert_eq!(bad.errors.len(), 1, "{:?}", bad.errors);
        assert!(bad.errors[0].contains("us"), "{:?}", bad.errors);
    }

    #[test]
    fn linear_flow_emits_one_row_and_threads_captures() {
        let fake = Fake::new(&[
            (
                "Oauth",
                Canned {
                    status: 200,
                    captures: vec![("token".into(), "abc".into())],
                    ..Default::default()
                },
            ),
            (
                "me",
                Canned {
                    status: 200,
                    raw_body: "{\"name\":\"jo\"}".into(),
                    ..Default::default()
                },
            ),
        ]);
        let entries = [
            entry("Oauth", &[]),
            entry("me", &[("name", "jsonpath \"$.name\"")]),
        ];
        let res = run(
            "REQUEST Oauth\nREPORT REQUEST me\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert_eq!(res.rows.len(), 1, "loop-free flow = one row");
        // The captured `token` from Oauth must be visible to the `me` request.
        assert_eq!(fake.call_vars("me").get("token"), Some(&"abc".to_string()));
        assert_eq!(res.rows[0].cells.get("me.name"), Some(&"jo".to_string()));
        // `me` has a [Reports] field (`name`), so has_declared=true and intrinsics
        // are suppressed by default — HttpStatus is not in the output.
        assert_eq!(res.rows[0].cells.get("me.HttpStatus"), None);
    }

    #[test]
    fn a_qualified_reference_reaches_past_the_last_writer() {
        // Two steps capture `token`; the flat chain keeps only the second, so
        // the bare name is the *later* value. `{{first.token}}` is the way to
        // ask for the earlier one, and it must actually reach the request.
        let fake = Fake::new(&[
            (
                "login_a",
                Canned {
                    status: 200,
                    captures: vec![("token".into(), "A".into())],
                    ..Default::default()
                },
            ),
            (
                "login_b",
                Canned {
                    status: 200,
                    captures: vec![("token".into(), "B".into())],
                    ..Default::default()
                },
            ),
            (
                "api",
                Canned {
                    status: 200,
                    ..Default::default()
                },
            ),
        ]);
        let entries = [
            entry("login_a", &[]),
            entry("login_b", &[]),
            entry("api", &[]),
        ];
        let res = run(
            concat!(
                "REQUEST login_a AS first\n",
                "REQUEST login_b AS second\n",
                "REPORT REQUEST api USING(header.X-First = \"{{first.token}}\", ",
                "header.X-Last = \"{{token}}\")\n",
            ),
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        let sent = fake.sent_entry("api").expect("api was sent");
        let header = |k: &str| {
            sent.headers
                .iter()
                .find(|h| h.key == k)
                .map(|h| h.value.clone())
        };
        assert_eq!(header("X-First"), Some("A".into()));
        assert_eq!(header("X-Last"), Some("B".into()));
    }

    #[test]
    fn a_qualified_name_is_never_handed_to_hurl() {
        // Hurl's expression grammar has no dotted path, so a variable *named*
        // `first.token` in the map it receives is at best ignored and at worst
        // a parse error. Qualification is resolved before the request is built.
        let fake = Fake::new(&[
            (
                "login_a",
                Canned {
                    status: 200,
                    captures: vec![("token".into(), "A".into())],
                    ..Default::default()
                },
            ),
            (
                "api",
                Canned {
                    status: 200,
                    ..Default::default()
                },
            ),
        ]);
        let entries = [entry("login_a", &[]), entry("api", &[])];
        run(
            "REQUEST login_a AS first\nREPORT REQUEST api\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let vars = fake.call_vars("api");
        assert_eq!(vars.get("token"), Some(&"A".to_string()));
        assert!(
            vars.keys().all(|k| !k.contains('.')),
            "dotted names leaked to the runner: {:?}",
            vars.keys().collect::<Vec<_>>()
        );
    }

    // ---- GRAPH regions -----------------------------------------------------

    /// An entry that captures `captures` and reads `url_vars` from its URL.
    fn graph_entry(title: &str, captures: &[&str], url_vars: &[&str]) -> HurlEntry {
        HurlEntry {
            title: title.into(),
            method: "GET".into(),
            url: format!(
                "http://x/{}",
                url_vars
                    .iter()
                    .map(|v| format!("{{{{{v}}}}}"))
                    .collect::<Vec<_>>()
                    .join("/")
            ),
            captures: captures
                .iter()
                .map(|c| ((*c).to_string(), "jsonpath \"$.t\"".to_string()))
                .collect(),
            ..Default::default()
        }
    }

    fn ok(title: &str) -> (&str, Canned) {
        (
            title,
            Canned {
                status: 200,
                captures: Vec::new(),
                ..Default::default()
            },
        )
    }

    fn ok_capturing<'a>(title: &'a str, caps: &[(&str, &str)]) -> (&'a str, Canned) {
        (
            title,
            Canned {
                status: 200,
                captures: caps
                    .iter()
                    .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                    .collect(),
                ..Default::default()
            },
        )
    }

    #[test]
    fn a_cleanup_follows_the_capture_that_actually_won() {
        // An earlier producer that failed was overwritten by a later one that
        // captured. Treating every declared producer as required skipped the
        // teardown on the failed one's account and leaked what the successful
        // one created.
        let entries = [
            graph_entry("first", &["sid"], &[]),
            graph_entry("second", &["sid"], &[]),
            graph_entry("purge", &[], &["sid"]),
        ];
        let fake = Fake::new(&[failing("first"), ok_capturing("second", &[("sid", "B")])]);
        run(
            "REQUEST first AS first\nREQUEST second AS second\nCLEANUP purge\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(
            fake.call_order().contains(&"purge".to_string()),
            "the teardown must still run: {:?}",
            fake.call_order()
        );
        assert_eq!(
            fake.call_vars("purge").get("sid").map(String::as_str),
            Some("B"),
            "and with the value it was ordered against"
        );
    }

    #[test]
    fn a_cleanup_is_gated_on_whichever_step_wrote_the_value_it_gets() {
        // Captures are recorded whether or not the request passed — Hurl
        // reports both — so the flat chain is last-*writer*-wins, not
        // last-successful-writer-wins. Reading it as the latter let a teardown
        // be authorised by the step that succeeded and then sent with the
        // identifier captured by the one that failed: the wrong resource
        // deleted, and the right one leaked.
        let entries = [
            graph_entry("first", &["sid"], &[]),
            graph_entry("second", &["sid"], &[]),
            graph_entry("purge", &[], &["sid"]),
        ];
        let fake = Fake::new(&[
            ok_capturing("first", &[("sid", "A")]),
            (
                "second",
                Canned {
                    status: 500,
                    error: Some("boom".into()),
                    captures: vec![("sid".into(), "B".into())],
                    ..Default::default()
                },
            ),
        ]);
        let res = run(
            "REQUEST first AS first\nREQUEST second AS second\nCLEANUP purge\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(
            !fake.call_order().contains(&"purge".to_string()),
            "the teardown must not run against a failed step's value: {:?}",
            fake.call_order()
        );
        assert!(res.skipped.iter().any(|s| s.contains("purge")));
    }

    #[test]
    fn a_teardown_is_gated_on_the_sibling_that_writes_the_name_last() {
        // `open` owned `sid` when the order was worked out, so the teardown was
        // authorised by a step that succeeded — and then `rotate` ran first and
        // overwrote `sid` with the session it had failed to make. The value on
        // the wire was the dead one, the gate had vouched for a different
        // resource entirely, and the run still read as green.
        let entries = [
            graph_entry("open", &["sid"], &[]),
            graph_entry("purge", &[], &["sid"]),
            graph_entry("rotate", &["sid"], &[]),
        ];
        let fake = Fake::new(&[
            ok_capturing("open", &[("sid", "S1")]),
            (
                "rotate",
                Canned {
                    status: 500,
                    error: Some("boom".into()),
                    captures: vec![("sid".into(), "S2".into())],
                    ..Default::default()
                },
            ),
        ]);
        let res = run(
            "REQUEST open AS open\nCLEANUP purge\nCLEANUP rotate DEPENDS open\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(
            !fake.call_order().contains(&"purge".to_string()),
            "it would have been sent the failed session: {:?}",
            fake.call_vars("purge")
        );
        assert!(res.skipped.contains(&"purge".to_string()));
    }

    #[test]
    fn a_skipped_sibling_does_not_strand_a_resource_that_was_really_made() {
        // `rotate` declares `sid`, so it is ordered ahead of `purge` — but it is
        // skipped and writes nothing, leaving `open`'s session standing in the
        // chain. Gating on the sibling anyway abandoned a resource that
        // demonstrably existed, and the run still read as green.
        let entries = [
            graph_entry("open", &["sid"], &[]),
            graph_entry("flake", &[], &[]),
            graph_entry("purge", &[], &["sid"]),
            graph_entry("rotate", &["sid"], &[]),
        ];
        let fake = Fake::new(&[ok_capturing("open", &[("sid", "S1")]), failing("flake")]);
        run(
            "REQUEST open AS open\nREQUEST flake AS flake\n\
             CLEANUP purge\nCLEANUP rotate DEPENDS flake\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(
            fake.call_order().contains(&"purge".to_string()),
            "the session it tears down was really made: {:?}",
            fake.call_order()
        );
        assert_eq!(
            fake.call_vars("purge").get("sid").map(String::as_str),
            Some("S1")
        );
    }

    #[test]
    fn a_sibling_that_declares_a_name_but_writes_nothing_does_not_vouch_for_it() {
        // The other direction. `rotate` runs and succeeds but captures nothing,
        // so the value `purge` is handed still belongs to `open` — which
        // failed. Letting the sibling's success stand in for the writer's
        // authorised the teardown against a dead session.
        let entries = [
            graph_entry("open", &["sid"], &[]),
            graph_entry("purge", &[], &["sid"]),
            graph_entry("rotate", &["sid"], &[]),
        ];
        let fake = Fake::new(&[
            (
                "open",
                Canned {
                    status: 500,
                    error: Some("boom".into()),
                    captures: vec![("sid".into(), "S1".into())],
                    ..Default::default()
                },
            ),
            ("rotate", Canned::default()),
        ]);
        let res = run(
            "REQUEST open AS open\nCLEANUP purge\nCLEANUP rotate\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(
            !fake.call_order().contains(&"purge".to_string()),
            "it would have been sent the failed step's session: {:?}",
            fake.call_vars("purge")
        );
        assert!(res.skipped.contains(&"purge".to_string()));
    }

    #[test]
    fn a_role_named_through_a_loop_variable_collapses_every_iteration() {
        // One written text is not one target. The clause is resolved again on
        // each visit, so `BASELINE("prod-{{R}}")` names a different environment
        // every time — and keeping only the last left the earlier iterations'
        // rows measured against a stranger's baseline, or against none at all.
        let entries = [graph_entry("r", &[], &[])];
        let fake = Fake::new(&[]);
        let res = run(
            "LIST REGIONS=[\"eu\",\"us\"]\n\
             FOR R IN REGIONS\n\
             \x20 FOR T IN ENVS BASELINE(\"prod-{{R}}\"), COMPARISON(\"staging-{{R}}\")\n\
             \x20   REPORT REQUEST r SHOW(HttpStatus)\n\
             \x20 END\n\
             END\n",
            &entries,
            &[],
            &[
                ("prod-eu", &[][..]),
                ("staging-eu", &[][..]),
                ("prod-us", &[][..]),
                ("staging-us", &[][..]),
            ],
            &fake,
        );
        assert!(
            res.errors.is_empty(),
            "every environment was loaded: {:?}",
            res.errors
        );
        assert_eq!(
            res.rows.len(),
            2,
            "one collapsed row per region: {:?}",
            res.rows
                .iter()
                .map(|r| r.target.clone())
                .collect::<Vec<_>>()
        );
        for row in &res.rows {
            let verdict = &row.cells[crate::report::compare::RESULT_COLUMN];
            assert!(
                verdict.contains("matched"),
                "{:?} was not collapsed: {verdict}",
                row.target
            );
        }
    }

    #[test]
    fn a_plain_envs_row_is_not_dragged_into_someone_elses_comparison() {
        // A plain list assigns no roles, so its rows compare against nothing —
        // even when the environment they name is a baseline or candidate for
        // some *other* clause in the same flow. Treating "no role recorded" and
        // "no role assigned" as one fact meant these rows were looked up by
        // name in the other comparison's sets, pulled into its collapse, and
        // written out with a confident verdict about a comparison they were
        // never part of.
        let entries = [graph_entry("r", &[], &[])];
        let fake = Fake::new(&[]);
        let res = run(
            "FOR E IN ENVS \"prod\", \"staging\"\n\
             \x20 REPORT REQUEST r AS proc SHOW(HttpStatus)\n\
             \x20 REPORT \"{{who}}\" AS \"proc.v\"\n\
             END\n\
             FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n\
             \x20 REPORT REQUEST r AS proc2 SHOW(HttpStatus)\n\
             \x20 REPORT \"{{who}}\" AS \"proc2.v\"\n\
             END\n",
            &entries,
            &[],
            &[
                ("prod", &[("who", "P")][..]),
                ("staging", &[("who", "S")][..]),
            ],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        let plain: Vec<&ReportRow> = res
            .rows
            .iter()
            .filter(|r| r.cells.contains_key("proc.v"))
            .collect();
        assert_eq!(plain.len(), 2, "both plain rows survive: {:?}", res.rows);
        for row in plain {
            assert!(
                !row.cells
                    .contains_key(crate::report::compare::RESULT_COLUMN),
                "{:?} compares against nothing: {:?}",
                row.target,
                row.cells
            );
        }
    }

    #[test]
    fn an_environment_that_is_a_baseline_once_is_still_a_candidate_elsewhere() {
        // A role is a position in one comparison, not a property of the name.
        // Rolling pairs make the same environment the candidate in one
        // iteration and the baseline in the next; classifying rows by global
        // name membership tested "is a baseline" first, so the candidate row
        // was filed as a baseline, its own pair lost its candidate, and the
        // diff that was asked for came back as "no baseline".
        let entries = [graph_entry("r", &[], &[])];
        let fake = Fake::new(&[]);
        let res = run(
            "FOR (A, B) IN [(\"v1\", \"v2\"), (\"v2\", \"v3\")]\n\
             \x20 FOR T IN ENVS BASELINE(\"{{A}}\"), COMPARISON(\"{{B}}\")\n\
             \x20   REPORT REQUEST r AS proc SHOW(HttpStatus)\n\
             \x20   REPORT \"{{who}}\" AS \"proc.v\"\n\
             \x20 END\n\
             END\n",
            &entries,
            &[],
            &[
                ("v1", &[("who", "V1")][..]),
                ("v2", &[("who", "V2")][..]),
                ("v3", &[("who", "V3")][..]),
            ],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        let verdicts: Vec<(Option<String>, String)> = res
            .rows
            .iter()
            .map(|r| {
                (
                    r.target.clone(),
                    r.cells
                        .get(crate::report::compare::RESULT_COLUMN)
                        .cloned()
                        .unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(verdicts.len(), 2, "one row per pair: {verdicts:?}");
        for (target, verdict) in &verdicts {
            assert!(
                verdict.contains("(baseline)"),
                "{target:?} must be diffed against its own pair's baseline: {verdict}"
            );
        }
    }

    #[test]
    fn a_plain_envs_loop_around_a_comparison_keeps_each_pair_apart() {
        // The `ENVS` axis is left out of the row key because it is the
        // comparison axis — baseline and candidate have to share a key to be
        // paired. That is a statement about the loop assigning the *roles*. A
        // plain `ENVS "a","b"` list compares nothing; it is an ordinary
        // iteration axis, and excluding it too collapsed every iteration onto
        // key `[]`, so one baseline won the lot and each candidate was diffed
        // against a stranger's — reported confidently, under the foreign
        // baseline's name, with the other baseline's row gone from the report.
        let entries = [graph_entry("r", &[], &[])];
        let fake = Fake::new(&[]);
        let res = run(
            "FOR E IN ENVS \"a\", \"b\"\n\
             \x20 FOR T IN ENVS BASELINE(\"{{E}}-prod\"), COMPARISON(\"{{E}}-stg\")\n\
             \x20   REPORT REQUEST r AS proc SHOW(HttpStatus)\n\
             \x20   REPORT \"{{who}}\" AS \"proc.v\"\n\
             \x20 END\n\
             END\n",
            &entries,
            &[],
            &[
                ("a", &[("who", "A")][..]),
                ("b", &[("who", "B")][..]),
                ("a-prod", &[("who", "A-PROD")][..]),
                ("a-stg", &[("who", "A-STG")][..]),
                ("b-prod", &[("who", "B-PROD")][..]),
                ("b-stg", &[("who", "B-STG")][..]),
            ],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        let verdicts: Vec<(Option<String>, String)> = res
            .rows
            .iter()
            .map(|r| {
                (
                    r.target.clone(),
                    r.cells[crate::report::compare::RESULT_COLUMN].clone(),
                )
            })
            .collect();
        assert_eq!(
            verdicts.len(),
            2,
            "one collapsed row per pair: {verdicts:?}"
        );
        for (target, verdict) in &verdicts {
            let env = target.as_deref().unwrap_or_default();
            let own = format!("{}-prod (baseline)", &env[..1]);
            assert!(
                verdict.contains(&own),
                "{env} must be measured against {own}: {verdict}"
            );
        }
    }

    #[test]
    fn a_plain_envs_loop_inside_a_comparison_does_not_erase_it() {
        // A plain list compares nothing, so it cannot be a *side* of anything —
        // but it was overwriting the side and the target it had inherited with
        // its own environment's name, leaving every row `Unassigned`. The
        // collapse then passed the lot through and the comparison the report
        // was written for vanished: no `Result` cell anywhere.
        let entries = [graph_entry("r", &[], &[])];
        let fake = Fake::new(&[]);
        let res = run(
            "FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"stg\")\n\
             \x20 FOR E IN ENVS \"au\", \"eu\"\n\
             \x20   REPORT REQUEST r AS proc SHOW(HttpStatus)\n\
             \x20   REPORT \"{{T}}-{{E}}\" AS \"proc.v\"\n\
             \x20 END\n\
             END\n",
            &entries,
            &[],
            &[
                // The sides have to differ for the verdict to name the
                // baseline it measured against, so the cell carries the outer
                // loop variable — which is the side.
                ("prod", &[][..]),
                ("stg", &[][..]),
                ("au", &[][..]),
                ("eu", &[][..]),
            ],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        let verdicts: Vec<String> = res
            .rows
            .iter()
            .filter_map(|r| r.cells.get(crate::report::compare::RESULT_COLUMN).cloned())
            .collect();
        assert_eq!(
            verdicts.len(),
            2,
            "one collapsed row per inner environment: {:?}",
            res.rows
        );
        for v in &verdicts {
            assert!(
                v.contains("prod (baseline)"),
                "the enclosing comparison still happened: {v}"
            );
        }
    }

    #[test]
    fn two_comparisons_in_one_flow_do_not_share_a_baseline() {
        // Both clauses leave their own `ENVS` axis out of the row key — that is
        // what lets a baseline and its candidate meet — so all four rows land
        // on key `[]`. Indexed by key alone, the first baseline to arrive won
        // and the *other* comparison's candidate was measured against it: a
        // confident verdict about a pair that was never written down, and the
        // real baseline gone from the report.
        let entries = [graph_entry("r", &[], &[])];
        let fake = Fake::new(&[]);
        let res = run(
            "FOR T IN ENVS BASELINE(\"prod-a\"), COMPARISON(\"stg-a\")\n\
             \x20 REPORT REQUEST r AS proc SHOW(HttpStatus)\n\
             \x20 REPORT \"{{who}}\" AS \"proc.v\"\n\
             END\n\
             FOR T IN ENVS BASELINE(\"prod-b\"), COMPARISON(\"stg-b\")\n\
             \x20 REPORT REQUEST r AS proc SHOW(HttpStatus)\n\
             \x20 REPORT \"{{who}}\" AS \"proc.v\"\n\
             END\n",
            &entries,
            &[],
            &[
                // Each side differs from its own baseline, so the verdict has
                // to name the baseline it was actually measured against.
                ("prod-a", &[("who", "A1")][..]),
                ("stg-a", &[("who", "A2")][..]),
                ("prod-b", &[("who", "B1")][..]),
                ("stg-b", &[("who", "B2")][..]),
            ],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        let verdicts: Vec<(String, String)> = res
            .rows
            .iter()
            .filter_map(|r| {
                Some((
                    r.target.clone()?,
                    r.cells.get(crate::report::compare::RESULT_COLUMN)?.clone(),
                ))
            })
            .collect();
        assert_eq!(verdicts.len(), 2, "one per comparison: {verdicts:?}");
        for (target, verdict) in &verdicts {
            let own = format!("prod-{} (baseline)", &target[target.len() - 1..]);
            assert!(
                verdict.contains(&own),
                "{target} must be measured against {own}: {verdict}"
            );
        }
    }

    #[test]
    fn a_role_named_through_a_capture_is_the_one_the_collapse_looks_for() {
        // The run resolves a role target against everything in scope; the
        // collapse used to re-derive it from the declared parameters alone. A
        // role named through a capture therefore came back as the literal
        // `{{setup.stack}}`, matched no row, and every comparison was unmatched
        // — while a comment above the resolution claimed the two agreed.
        let entries = [
            graph_entry("setup", &["stack"], &[]),
            graph_entry("r", &[], &[]),
        ];
        let fake = Fake::new(&[ok_capturing("setup", &[("stack", "prod")])]);
        let res = run(
            "REQUEST setup AS setup\n\
             FOR T IN ENVS BASELINE(\"{{setup.stack}}\"), COMPARISON(\"staging\")\n\
             \x20 REPORT REQUEST r SHOW(HttpStatus)\n\
             END\n",
            &entries,
            &[],
            &[("prod", &[][..]), ("staging", &[][..])],
            &fake,
        );
        assert_eq!(
            res.role_targets.get("{{setup.stack}}"),
            Some(&vec!["prod".to_string()]),
            "the run must record what it resolved: {:?}",
            res.role_targets
        );
        assert!(
            res.errors.is_empty(),
            "both environments were loaded: {:?}",
            res.errors
        );
        assert_eq!(res.rows.len(), 1, "the baseline row was not collapsed in");
        assert_eq!(res.rows[0].target.as_deref(), Some("staging"));
        let verdict = &res.rows[0].cells[crate::report::compare::RESULT_COLUMN];
        assert!(
            verdict.contains("matched"),
            "the collapse looked for the literal role name: {verdict}"
        );
    }

    #[test]
    fn a_cleanup_downstream_of_a_ring_is_not_sent_with_an_unresolved_reference() {
        // Kahn's leftovers come out in arrival order, so a well-formed cleanup
        // that depends on a ring member can be dispatched before it. Writing
        // the ring's verdict as the loop reached each member left this one
        // asking about a step nothing had recorded yet, so the reference was
        // dropped, nothing gated it, and it was sent with `{{a.tok}}` literal.
        let mut a = graph_entry("a", &["tok"], &["sid"]);
        a.title = "a".into();
        let mut b = graph_entry("b", &["sid"], &["tok"]);
        b.title = "b".into();
        let c = graph_entry("c", &[], &["a.tok"]);
        let entries = [a, b, c];
        let fake = Fake::new(&[]);
        let res = run(
            "CLEANUP a\nCLEANUP b\nCLEANUP c\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(
            !fake.call_order().contains(&"c".to_string()),
            "c depends on ring member 'a' and must be skipped, not sent",
        );
        assert!(
            res.skipped.contains(&"c".to_string()),
            "c must be reported as skipped: {:?}",
            res.skipped
        );
    }

    #[test]
    fn a_cleanup_two_hops_from_a_ring_is_not_sent_with_an_unresolved_reference() {
        // Marking only the ring's *members* left the rest of Kahn's leftovers
        // unaccounted for. They come out in arrival order, so a teardown could
        // be dispatched before the leftover it depends on — which had no
        // verdict yet, so `{{d.dkey}}` matched nothing, was silently dropped,
        // and went out literal in the URL while the run called it a success.
        let mut a = graph_entry("a", &["tok"], &["sid"]);
        a.title = "a".into();
        let mut b = graph_entry("b", &["sid"], &["tok"]);
        b.title = "b".into();
        let mut d = graph_entry("d", &["dkey"], &["a.tok"]);
        d.title = "d".into();
        let e = graph_entry("e", &[], &["d.dkey"]);
        let entries = [a, b, d, e];
        let fake = Fake::new(&[]);
        let res = run(
            "CLEANUP a\nCLEANUP b\nCLEANUP d\nCLEANUP e\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(
            !fake.call_order().contains(&"e".to_string()),
            "e follows d, which the ring refused: {:?}",
            fake.call_order()
        );
        assert!(
            res.skipped.contains(&"e".to_string()),
            "e must be reported as skipped: {:?}",
            res.skipped
        );
    }

    #[test]
    fn a_flat_reference_to_a_ring_members_capture_does_not_fire_at_an_older_value() {
        // Planning resolves a flat `{{tok}}` to the sibling cleanup declaring
        // it — a capture shadows the environment. Dispatch re-derived the deps
        // with no siblings, so that rule vanished and the name fell through to
        // an earlier ordinary step's value: a destructive request aimed at a
        // live resource belonging to somebody else, and reported green. The
        // same flow written `{{a.tok}}` was correctly skipped, so the two
        // spellings of one dependency disagreed and the silent one was the
        // dangerous one.
        let old = graph_entry("old", &["sid", "tok"], &[]);
        let mut a = graph_entry("a", &["tok"], &["sid"]);
        a.title = "a".into();
        let mut b = graph_entry("b", &["sid"], &["tok"]);
        b.title = "b".into();
        let c = graph_entry("c", &[], &["tok"]);
        let entries = [old, a, b, c];
        let fake = Fake::new(&[ok_capturing(
            "old",
            &[("sid", "OLD_SID"), ("tok", "OLD_TOK")],
        )]);
        let res = run(
            "REQUEST old AS old\nCLEANUP a\nCLEANUP b\nCLEANUP c\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(
            !fake.call_order().contains(&"c".to_string()),
            "c reads a value only the refused ring could write: {:?}",
            fake.call_order()
        );
        assert!(
            res.skipped.contains(&"c".to_string()),
            "c must be reported as skipped: {:?}",
            res.skipped
        );
    }

    #[test]
    fn a_ring_of_cleanups_is_skipped_not_fired_at_stale_values() {
        // The cycle error says none of them ran. Resolving the gate purely from
        // what had already happened made that false: neither member could see
        // the other, so nothing gated either of them and both were sent —
        // against whatever value an unrelated earlier step had left in the
        // chain, which is a destructive request aimed at a live resource.
        let old = graph_entry("old", &["sid", "tok"], &[]);
        let mut a = graph_entry("a", &["tok"], &["sid"]);
        a.title = "a".into();
        let mut b = graph_entry("b", &["sid"], &["tok"]);
        b.title = "b".into();
        let entries = [old, a, b];
        let fake = Fake::new(&[ok_capturing(
            "old",
            &[("sid", "OLD_SID"), ("tok", "OLD_TOK")],
        )]);
        let res = run(
            "REQUEST old AS old\nCLEANUP a\nCLEANUP b\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        for m in ["a", "b"] {
            assert!(
                !fake.call_order().contains(&m.to_string()),
                "{m} was fired at a stale value: {:?}",
                fake.call_vars(m)
            );
            assert!(res.skipped.contains(&m.to_string()), "{m} must be skipped");
        }
    }

    #[test]
    fn a_cleanup_between_two_rings_is_named_in_neither() {
        // Peeling off leftovers with no successor is not the same question as
        // "is it in a ring": a cleanup downstream of one ring and upstream of
        // another has a successor throughout, and was named as a member of a
        // cycle it had nothing to do with.
        let mut a = graph_entry("a", &["token"], &["sid"]);
        a.title = "a".into();
        let mut b = graph_entry("b", &["sid"], &["token"]);
        b.title = "b".into();
        let d = graph_entry("d", &["dkey"], &[]);
        let mut e = graph_entry("e", &["tok2"], &["sid2", "dkey"]);
        e.title = "e".into();
        let mut f = graph_entry("f", &["sid2"], &["tok2"]);
        f.title = "f".into();
        let entries = [a, b, d, e, f];
        let fake = Fake::new(&[]);
        let res = run(
            "CLEANUP a\nCLEANUP b\nCLEANUP d DEPENDS a\nCLEANUP e\nCLEANUP f\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let ring = res
            .errors
            .iter()
            .find(|e| e.contains("cycle"))
            .expect("the rings are reported");
        for m in ["a", "b", "e", "f"] {
            assert!(ring.contains(m), "{m} is in a ring: {ring}");
        }
        assert!(
            !ring.contains(", d") && !ring.contains("d,"),
            "'d' sits between the two rings and is in neither: {ring}"
        );
    }

    #[test]
    fn a_cycle_among_cleanups_names_only_the_ones_in_it() {
        // Kahn leaves the ring *and* everything downstream of it. Naming the
        // lot told the author of a perfectly well-formed teardown to go break a
        // cycle it was not part of.
        let mut a = graph_entry("a", &["token"], &["sid"]);
        a.title = "a".into();
        let mut b = graph_entry("b", &["sid"], &["token"]);
        b.title = "b".into();
        let c = graph_entry("c", &[], &[]);
        let entries = [a, b, c];
        let fake = Fake::new(&[]);
        let res = run(
            "CLEANUP a\nCLEANUP b\nCLEANUP c DEPENDS a\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let ring = res
            .errors
            .iter()
            .find(|e| e.contains("cycle"))
            .expect("the ring is reported");
        assert!(ring.contains('a') && ring.contains('b'), "{ring}");
        assert!(
            !ring.contains(", c") && !ring.contains("c,"),
            "'c' only depends on the ring, it is not in it: {ring}"
        );
    }

    #[test]
    fn a_sibling_cleanup_that_writes_the_name_is_what_the_teardown_waits_for() {
        // The environment answers `sid` too, which once looked like reason
        // enough not to order the two — but a capture shadows the environment
        // here as it does everywhere else, so the sibling's value is the one on
        // the wire regardless. Declining the edge only made the ordering
        // disagree with the value: the teardown was authorised against the
        // environment and then sent against the sibling's resource.
        let entries = [
            graph_entry("purge", &[], &["sid"]),
            graph_entry("rotate", &["sid"], &[]),
        ];
        let fake = Fake::new(&[ok_capturing("rotate", &[("sid", "FRESH")])]);
        // Written rotate-first, so reverse-written order alone would send the
        // teardown before the sibling that mints what it tears down.
        run(
            "CLEANUP rotate\nCLEANUP purge\n",
            &entries,
            &[("sid", "from-env")],
            &[],
            &fake,
        );
        let order = fake.call_order();
        assert_eq!(order, vec!["rotate".to_string(), "purge".to_string()]);
        assert_eq!(
            fake.call_vars("purge").get("sid").map(String::as_str),
            Some("FRESH"),
            "the teardown is sent the value it was ordered against"
        );
    }

    #[test]
    fn a_teardown_is_not_sent_against_a_sibling_that_failed_to_write() {
        // The other half of the same rule. `sid` is in the environment, so
        // before the edge existed `purge` ran happily — against the *old*
        // session, while the one `rotate` was meant to mint was never made.
        let entries = [
            graph_entry("purge", &[], &["sid"]),
            graph_entry("rotate", &["sid"], &[]),
        ];
        let fake = Fake::new(&[failing("rotate")]);
        let res = run(
            "CLEANUP purge\nCLEANUP rotate\n",
            &entries,
            &[("sid", "from-env")],
            &[],
            &fake,
        );
        assert!(
            !fake.call_order().contains(&"purge".to_string()),
            "it would have torn down whatever the environment happened to name: {:?}",
            fake.call_order()
        );
        assert!(res.skipped.contains(&"purge".to_string()));
    }

    #[test]
    fn a_ring_of_cleanups_is_an_error_not_a_silent_skip() {
        // This edge is inferred, so validation cannot see it before the run:
        // each reads the other's capture. Left alone, every member reads its
        // prerequisite as unsuccessful and skips, and the whole ring is torn
        // down by nobody while the run still exits clean.
        let mut a = graph_entry("a", &["token"], &["sid"]);
        a.title = "a".into();
        let mut b = graph_entry("b", &["sid"], &["token"]);
        b.title = "b".into();
        let entries = [a, b];
        let fake = Fake::new(&[]);
        let res = run("CLEANUP a\nCLEANUP b\n", &entries, &[], &[], &fake);
        assert!(
            res.errors
                .iter()
                .any(|e| e.contains("a") && e.contains("b")),
            "the ring has to be said out loud: {:?}",
            res.errors
        );
    }

    #[test]
    fn a_cleanup_that_reads_another_cleanups_capture_runs_after_it() {
        // The inferred counterpart of the explicit `DEPENDS` edge. Nothing has
        // run when the order is worked out, so the prefix of `{{parent.token}}`
        // can't be recognised from the steps that have — and without the edge
        // reverse-written order runs `child` first, where the reference
        // resolves to nothing.
        let entries = [
            graph_entry("setup", &[], &[]),
            graph_entry("parent", &["token"], &[]),
            graph_entry("child", &[], &[]),
        ];
        let fake = Fake::new(&[ok_capturing("parent", &[("token", "T")])]);
        run(
            "REQUEST setup\n\
             CLEANUP parent DEPENDS setup\n\
             CLEANUP child DEPENDS setup USING(query.token = \"{{parent.token}}\")\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let order = fake.call_order();
        let at = |n: &str| order.iter().position(|s| s == n);
        assert!(
            at("parent") < at("child"),
            "the cleanup holding the value must run first: {order:?}"
        );
    }

    #[test]
    fn a_failed_sole_producer_still_skips_the_cleanup() {
        // The other half of the same rule: with no successful writer there is
        // no value to attribute, so the teardown has nothing to tear down.
        let entries = [
            graph_entry("create", &["sid"], &[]),
            graph_entry("purge", &[], &["sid"]),
        ];
        let fake = Fake::new(&[failing("create")]);
        let res = run("REQUEST create\nCLEANUP purge\n", &entries, &[], &[], &fake);
        assert!(!fake.call_order().contains(&"purge".to_string()));
        assert!(res.skipped.iter().any(|s| s.contains("purge")));
    }

    #[test]
    fn a_cleanup_that_depends_on_another_cleanup_runs_after_it() {
        // Neither has run when the order is worked out, so `step_order` has no
        // depth to sort them by; without an explicit edge, reverse-written
        // order ran the dependent first and it skipped itself.
        let entries = [
            graph_entry("setup", &[], &[]),
            graph_entry("c1", &[], &[]),
            graph_entry("c2", &[], &[]),
        ];
        let fake = Fake::new(&[]);
        let res = run(
            "REQUEST setup\nCLEANUP c1 DEPENDS setup\nCLEANUP c2 DEPENDS setup, c1\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(res.skipped.is_empty(), "{:?}", res.skipped);
        let order = fake.call_order();
        let c1 = order.iter().position(|t| t == "c1").expect("c1 ran");
        let c2 = order.iter().position(|t| t == "c2").expect("c2 ran");
        assert!(c1 < c2, "{order:?}");
    }

    #[test]
    fn a_dotted_environment_variable_cannot_answer_a_step_reference() {
        // `.vars` keys are not restricted to identifiers, so an environment can
        // carry a flat `login.token`. Left in the map it would answer
        // `{{login.token}}` precisely when the step `login` had *not* captured
        // one — which is exactly when the reference must fail. Silently sending
        // a stale credential is the worst outcome available here.
        let entries = [
            graph_entry("producer", &["token"], &[]),
            graph_entry("consumer", &[], &[]),
        ];
        let fake = Fake::new(&[failing("producer")]);
        run(
            "REQUEST producer AS login\nREQUEST consumer USING(url = \"http://x/{{login.token}}\")\n",
            &entries,
            &[("login.token", "STALE")],
            &[],
            &fake,
        );
        let sent = fake.sent_entry("consumer").expect("consumer was sent");
        assert!(
            !sent.url.contains("STALE"),
            "the environment must not stand in for a capture: {}",
            sent.url
        );
    }

    #[test]
    fn wrapping_changes_what_happens_after_a_failure_and_that_is_the_point() {
        // The companion to the no-op test above, pinning the boundary of the
        // guarantee: while everything succeeds, wrapping changes nothing. Once
        // something fails, it deliberately does. Flat, every later request goes
        // out regardless; in a region the steps downstream of the failure are
        // skipped, because a request that cannot work without a token nobody
        // captured has nothing to tell you and costs a real call to ask.
        let entries = [
            graph_entry("producer", &["token"], &[]),
            graph_entry("consumer", &[], &["token"]),
        ];
        let canned = [failing("producer")];

        let flat_fake = Fake::new(&canned);
        run(
            "REPORT REQUEST producer\nREPORT REQUEST consumer\n",
            &entries,
            &[],
            &[],
            &flat_fake,
        );
        assert_eq!(flat_fake.call_order(), ["producer", "consumer"]);

        let wrapped_fake = Fake::new(&canned);
        let wrapped = run(
            "GRAPH\n    REPORT REQUEST producer\n    REPORT REQUEST consumer\nEND\n",
            &entries,
            &[],
            &[],
            &wrapped_fake,
        );
        assert_eq!(
            wrapped_fake.call_order(),
            ["producer"],
            "the consumer must not be sent"
        );
        assert!(
            wrapped.skipped.iter().any(|s| s.contains("consumer")),
            "and it must be reported as skipped: {:?}",
            wrapped.skipped
        );
    }

    #[test]
    fn wrapping_a_sequential_block_in_a_region_changes_nothing() {
        // The guarantee the whole migration path rests on. Same flow, same
        // collection, one wrapped and one not — the rows have to match, or
        // nobody can adopt the feature by wrapping what they already have.
        let entries = [
            graph_entry("a", &[], &[]),
            graph_entry("b", &[], &[]),
            graph_entry("c", &[], &[]),
        ];
        let canned = [ok("a"), ok("b"), ok("c")];
        let plain = Fake::new(&canned);
        let flat = run(
            "REQUEST a\nREPORT REQUEST b\nREQUEST c\n",
            &entries,
            &[],
            &[],
            &plain,
        );
        let wrapped_fake = Fake::new(&canned);
        let wrapped = run(
            "GRAPH\n    REQUEST a\n    REPORT REQUEST b\n    REQUEST c\nEND\n",
            &entries,
            &[],
            &[],
            &wrapped_fake,
        );
        assert_eq!(flat.rows.len(), wrapped.rows.len());
        assert_eq!(flat.rows[0].cells, wrapped.rows[0].cells);
        assert_eq!(plain.call_order(), wrapped_fake.call_order());
    }

    /// Run `src` with a shuffle seed, so the ready-set tie-break is random.
    fn run_shuffled(src: &str, entries: &[HurlEntry], fake: &Fake, seed: u64) -> ReportResult {
        let flow = parse_flow(src).expect("flow parses");
        let ctx = RunContext {
            entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: Some(seed),
            cancel: None,
        };
        run_flow(&flow, &ctx)
    }

    #[test]
    fn a_step_that_panics_ends_the_run_instead_of_hanging_it() {
        // The failure mode this guards: the panicking worker never decrements
        // the in-flight count, so every other worker sleeps on the condvar
        // waiting for an arrival that cannot come, and `thread::scope` blocks
        // joining those sleepers rather than propagating the panic. A crash
        // becomes a hang, which is the one failure a CI job cannot diagnose.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let entries = [
                graph_entry("a", &[], &[]),
                graph_entry("b", &[], &[]),
                graph_entry("c", &[], &[]),
                graph_entry("d", &[], &[]),
            ];
            let fake = Fake::new(&[]).with_delay(20).panicking_on("a");
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run(
                    "PARALLEL(2) GRAPH\n    REPORT REQUEST a\n    REPORT REQUEST b\n    REPORT REQUEST c\n    REPORT REQUEST d\nEND\n",
                    &entries,
                    &[],
                    &[],
                    &fake,
                )
            }));
            let _ = tx.send(outcome.is_err());
        });
        match rx.recv_timeout(std::time::Duration::from_secs(20)) {
            Ok(panicked) => assert!(
                panicked,
                "the panic must reach the caller, not be swallowed"
            ),
            Err(_) => panic!("the region hung instead of failing"),
        }
    }

    #[test]
    fn a_parallel_region_overlaps_steps_that_do_not_depend_on_each_other() {
        // The point of the degree: four independent steps should not cost four
        // round trips one after another.
        let entries = [
            graph_entry("a", &[], &[]),
            graph_entry("b", &[], &[]),
            graph_entry("c", &[], &[]),
            graph_entry("d", &[], &[]),
        ];
        let fake = Fake::new(&[ok("a"), ok("b"), ok("c"), ok("d")]).with_delay(40);
        let res = run(
            "PARALLEL(4) GRAPH\n    REQUEST a\n    REQUEST b\n    REQUEST c\n    REQUEST d\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert_eq!(fake.call_count(), 4);
        assert!(
            fake.peak_concurrency() > 1,
            "a degree of 4 over four independent steps ran them one at a time"
        );
    }

    #[test]
    fn a_degree_never_overlaps_a_step_with_the_one_it_depends_on() {
        // A cap is permission to overlap what *may* overlap, and nothing else.
        // The chain here is total, so the correct peak is 1 however high the
        // degree is set.
        let entries = [
            graph_entry("login", &["token"], &[]),
            graph_entry("order", &["id"], &["token"]),
            graph_entry("fetch", &[], &["id"]),
        ];
        let fake = Fake::new(&[
            ok_capturing("login", &[("token", "T")]),
            ok_capturing("order", &[("id", "7")]),
            ok("fetch"),
        ])
        .with_delay(20);
        let res = run(
            "PARALLEL(4) GRAPH\n    REQUEST fetch\n    REQUEST order\n    REQUEST login\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert_eq!(fake.peak_concurrency(), 1, "a chain cannot be overlapped");
        assert_eq!(
            fake.call_order(),
            vec!["login".to_string(), "order".into(), "fetch".into()],
            "and it still runs in dependency order, not written order"
        );
    }

    #[test]
    fn a_degree_does_not_change_what_a_region_reports() {
        // Concurrency is an execution detail. If it showed in the output,
        // nobody could turn it on for a report anyone reads.
        let entries = [
            graph_entry("login", &["token"], &[]),
            graph_entry("a", &[], &["token"]),
            graph_entry("b", &[], &["token"]),
        ];
        let canned = [ok_capturing("login", &[("token", "T")]), ok("a"), ok("b")];
        let body = "    REQUEST login\n    REPORT REQUEST a\n    REPORT REQUEST b\nEND\n";
        let one = Fake::new(&canned);
        let seq = run(&format!("GRAPH\n{body}"), &entries, &[], &[], &one);
        let many = Fake::new(&canned);
        let par = run(
            &format!("PARALLEL(4) GRAPH\n{body}"),
            &entries,
            &[],
            &[],
            &many,
        );
        assert_eq!(seq.rows.len(), par.rows.len());
        assert_eq!(seq.rows[0].cells, par.rows[0].cells);
        assert_eq!(
            seq.column_order, par.column_order,
            "column order must not depend on which worker finished first"
        );
    }

    #[test]
    fn a_parallel_region_still_skips_a_step_whose_dependency_failed() {
        // The verdict rule has to survive the scheduler: a dependent must never
        // be dispatched on the strength of a worker being free.
        let entries = [
            graph_entry("login", &["token"], &[]),
            graph_entry("order", &[], &["token"]),
            graph_entry("other", &[], &[]),
        ];
        let fake = Fake::new(&[failing("login"), ok("order"), ok("other")]);
        let res = run(
            "PARALLEL(4) GRAPH\n    REQUEST login\n    REPORT REQUEST order\n    REQUEST other\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert_eq!(res.skipped, vec!["order".to_string()]);
        assert!(
            !fake.call_order().contains(&"order".to_string()),
            "a skipped step must not be sent: {:?}",
            fake.call_order()
        );
        assert!(
            fake.call_order().contains(&"other".to_string()),
            "an unrelated step is not collateral damage"
        );
    }

    #[test]
    fn the_same_shuffle_seed_reproduces_the_same_order() {
        // A shuffled failure is only useful if it can be replayed, which is why
        // the seed is printed.
        let entries = [
            graph_entry("a", &[], &[]),
            graph_entry("b", &[], &[]),
            graph_entry("c", &[], &[]),
            graph_entry("d", &[], &[]),
        ];
        let canned = [ok("a"), ok("b"), ok("c"), ok("d")];
        let src = "GRAPH\n    REQUEST a\n    REQUEST b\n    REQUEST c\n    REQUEST d\nEND\n";
        let one = Fake::new(&canned);
        run_shuffled(src, &entries, &one, 12345);
        let two = Fake::new(&canned);
        run_shuffled(src, &entries, &two, 12345);
        assert_eq!(one.call_order(), two.call_order());
    }

    #[test]
    fn shuffling_varies_the_order_among_steps_that_may_run_in_any_order() {
        // The falsification mode from 07 §6.4. Four independent steps have 24
        // legal orders; the default tie-break always picks the written one,
        // which is exactly what hides a missing edge.
        let entries = [
            graph_entry("a", &[], &[]),
            graph_entry("b", &[], &[]),
            graph_entry("c", &[], &[]),
            graph_entry("d", &[], &[]),
        ];
        let canned = [ok("a"), ok("b"), ok("c"), ok("d")];
        let src = "GRAPH\n    REQUEST a\n    REQUEST b\n    REQUEST c\n    REQUEST d\nEND\n";
        let written = vec!["a".to_string(), "b".into(), "c".into(), "d".into()];
        let plain = Fake::new(&canned);
        run(src, &entries, &[], &[], &plain);
        assert_eq!(plain.call_order(), written, "the default is written order");

        let varied = (1..40u64).any(|seed| {
            let f = Fake::new(&canned);
            run_shuffled(src, &entries, &f, seed);
            f.call_order() != written
        });
        assert!(varied, "no seed in 39 varied the order of four free steps");
    }

    #[test]
    fn shuffling_never_breaks_a_dependency() {
        // Shuffling picks among the steps that are *ready*. It is not licence
        // to run a step before the thing it needs — that would make the mode
        // report failures that say nothing about the graph.
        let entries = [
            graph_entry("login", &["token"], &[]),
            graph_entry("free", &[], &[]),
            graph_entry("order", &[], &["token"]),
        ];
        let canned = [
            ok_capturing("login", &[("token", "T")]),
            ok("free"),
            ok("order"),
        ];
        let src = "GRAPH\n    REQUEST login\n    REQUEST free\n    REQUEST order\nEND\n";
        for seed in 1..30u64 {
            let f = Fake::new(&canned);
            let res = run_shuffled(src, &entries, &f, seed);
            assert!(res.errors.is_empty(), "seed {seed}: {:?}", res.errors);
            let order = f.call_order();
            let li = order.iter().position(|t| t == "login").unwrap();
            let oi = order.iter().position(|t| t == "order").unwrap();
            assert!(li < oi, "seed {seed} ran order before login: {order:?}");
        }
    }

    #[test]
    fn a_region_runs_a_producer_written_below_its_consumer_first() {
        // Written order is only the tie-break inside a region, so a flow may be
        // written in the order that reads best rather than the order that runs.
        let entries = [
            graph_entry("api", &[], &["token"]),
            graph_entry("login", &["token"], &[]),
        ];
        let fake = Fake::new(&[ok("api"), ok_capturing("login", &[("token", "T")])]);
        let res = run(
            "GRAPH\n    REQUEST api\n    REQUEST login\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert_eq!(fake.call_order(), ["login", "api"]);
        assert_eq!(fake.call_vars("api").get("token"), Some(&"T".to_string()));
    }

    #[test]
    fn a_step_in_a_region_is_not_handed_a_non_ancestors_captures() {
        // The payoff: inside a region a step sees only what it depends on, so a
        // data edge nobody declared fails loudly instead of working by accident
        // and breaking the first time anything reorders.
        let entries = [
            graph_entry("side", &["secret"], &[]),
            graph_entry("api", &[], &[]),
        ];
        let fake = Fake::new(&[ok_capturing("side", &[("secret", "S")]), ok("api")]);
        let res = run(
            "GRAPH\n    REQUEST side\n    REQUEST api\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert_eq!(fake.call_vars("api").get("secret"), None);
        // Outside a region the same pair leaks, which is the behaviour the
        // region exists to tighten — and which stays untouched for every flow
        // that hasn't opted in.
        let loose = Fake::new(&[ok_capturing("side", &[("secret", "S")]), ok("api")]);
        run("REQUEST side\nREQUEST api\n", &entries, &[], &[], &loose);
        assert_eq!(loose.call_vars("api").get("secret"), Some(&"S".to_string()));
    }

    #[test]
    fn a_regions_captures_are_all_visible_after_it() {
        // The closing barrier: everything in the region has run by the time
        // anything after it does, so the ancestor scoping stops at the `END`.
        let entries = [
            graph_entry("side", &["secret"], &[]),
            graph_entry("api", &[], &[]),
            graph_entry("after", &[], &["secret"]),
        ];
        let fake = Fake::new(&[
            ok_capturing("side", &[("secret", "S")]),
            ok("api"),
            ok("after"),
        ]);
        run(
            "GRAPH\n    REQUEST side\n    REQUEST api\nEND\nREQUEST after\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert_eq!(
            fake.call_vars("after").get("secret"),
            Some(&"S".to_string())
        );
    }

    #[test]
    fn an_unorderable_region_sends_nothing() {
        // Falling back to written order would be the one behaviour guaranteed
        // to be wrong: the author declared that written order is not the
        // specification.
        let entries = [
            graph_entry("a", &["x"], &["y"]),
            graph_entry("b", &["y"], &["x"]),
        ];
        let fake = Fake::new(&[ok("a"), ok("b")]);
        let res = run(
            "GRAPH\n    REQUEST a\n    REQUEST b\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert_eq!(fake.call_count(), 0);
        assert!(!res.errors.is_empty());
    }

    /// A canned response that fails, so a step can be made to not succeed.
    fn failing(title: &str) -> (&str, Canned) {
        (
            title,
            Canned {
                status: 500,
                error: Some("boom".into()),
                ..Default::default()
            },
        )
    }

    /// An entry whose `# [Gen]` block declares `generators`, reading `url_vars`
    /// out of its URL — the shape of a request that mints an id client-side and
    /// then creates it.
    fn gen_entry(title: &str, generators: &[&str], url_vars: &[&str]) -> HurlEntry {
        HurlEntry {
            generators: generators
                .iter()
                .map(|g| ((*g).to_string(), "uuid()".to_string()))
                .collect(),
            ..graph_entry(title, &[], url_vars)
        }
    }

    /// A send that computed its `[Gen]` values and then succeeded.
    fn ok_generating<'a>(title: &'a str, gens: &[(&str, &str)]) -> (&'a str, Canned) {
        (
            title,
            Canned {
                status: 200,
                generated: gens
                    .iter()
                    .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                    .collect(),
                ..Default::default()
            },
        )
    }

    /// A send that computed its `[Gen]` values and *then* failed — the case the
    /// whole `Produced` gate exists for. The value is a fact about what went
    /// out; only the resource's existence is in doubt.
    fn failing_generating<'a>(title: &'a str, gens: &[(&str, &str)]) -> (&'a str, Canned) {
        (
            title,
            Canned {
                status: 500,
                error: Some("boom".into()),
                generated: gens
                    .iter()
                    .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                    .collect(),
                ..Default::default()
            },
        )
    }

    #[test]
    fn a_generated_value_orders_a_region_and_reaches_the_step_that_reads_it() {
        // The region's no-op promise, end to end: this same flow written as a
        // plain block already worked, because written order supplied what the
        // graph had forgotten. The graph did not treat a `# [Gen]` value as an
        // output, so `fetch` got no edge to `create`, was ordered first by its
        // written position, and — since a step inside a region is handed only
        // its ancestors' values — could not have seen `sid` even if it had run
        // second. Written the "wrong" way round on purpose: that is exactly
        // what a region is for.
        let entries = [
            graph_entry("fetch", &[], &["sid"]),
            gen_entry("create", &["sid"], &[]),
        ];
        let fake = Fake::new(&[ok("fetch"), ok_generating("create", &[("sid", "NEW")])]);
        let res = run(
            "GRAPH\n    REQUEST fetch\n    REQUEST create\nEND\n",
            &entries,
            &[("sid", "OLD")],
            &[],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert_eq!(
            fake.call_vars("fetch").get("sid").map(String::as_str),
            Some("NEW"),
            "the generated value has to reach the step that reads it, not the \
             environment's stale one"
        );
    }

    #[test]
    fn a_generated_value_reaches_the_steps_that_read_it() {
        // The bug this replaces: generated values were dropped on the floor at
        // the end of the send, so `{{sid}}` downstream kept resolving to the
        // environment's stale value and `{{setup.sid}}` — which validation
        // explicitly permits — resolved to nothing at all and went out as
        // literal text.
        let entries = [
            gen_entry("create", &["sid"], &[]),
            graph_entry("fetch", &[], &["sid"]),
            graph_entry("show", &[], &[]),
        ];
        let fake = Fake::new(&[
            ok_generating("create", &[("sid", "NEW")]),
            ok("fetch"),
            ok("show"),
        ]);
        let res = run(
            "REQUEST create AS setup\n\
             REQUEST fetch\n\
             REQUEST show USING(query.sid = \"{{setup.sid}}\")\n",
            &entries,
            &[("sid", "OLD")],
            &[],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        // The flat name is answered by the step that generated it, exactly as
        // it would be by a step that captured it.
        assert_eq!(
            fake.call_vars("fetch").get("sid").map(String::as_str),
            Some("NEW")
        );
        // And the qualified spelling names the same value. It is asked for in
        // PaperTrail's own text, which is the only place a dotted name is
        // legible — Hurl's grammar has no such path, so request text never
        // carries one.
        let sent = fake.sent_entry("show").expect("show was sent");
        assert_eq!(
            sent.queries
                .iter()
                .find(|q| q.key == "sid")
                .map(|q| q.value.as_str()),
            Some("NEW"),
            "qualified generated value did not reach the send: {:?}",
            sent.queries
        );
    }

    #[test]
    fn a_cleanup_reading_a_generated_value_waits_for_the_step_that_generated_it() {
        // Ordering has to see `[Gen]` values as outputs, or the teardown is
        // free to run before the thing it tears down exists.
        let entries = [
            gen_entry("create", &["sid"], &[]),
            graph_entry("delete", &[], &["sid"]),
        ];
        let fake = Fake::new(&[ok_generating("create", &[("sid", "NEW")]), ok("delete")]);
        let res = run(
            "REQUEST create AS setup\nCLEANUP delete\n",
            &entries,
            &[("sid", "OLD")],
            &[],
            &fake,
        );
        assert_eq!(fake.call_order(), ["create", "delete"]);
        assert!(res.skipped.is_empty(), "{:?}", res.skipped);
        // The point of the edge: the teardown carries the id that was minted,
        // not the one the environment was carrying around beforehand.
        assert_eq!(
            fake.call_vars("delete").get("sid").map(String::as_str),
            Some("NEW")
        );
    }

    #[test]
    fn a_cleanup_still_runs_when_the_step_that_generated_its_value_failed() {
        // A `[Gen]` value is computed before the request leaves, so a 500 says
        // nothing about whether the id is right — only about whether the
        // server managed to store it, which is exactly what a teardown is for.
        // Skipping here would leak the resource a half-completed create left
        // behind. Deleting an id we minted ourselves is either our own
        // resource or a harmless 404.
        let entries = [
            gen_entry("create", &["sid"], &[]),
            graph_entry("delete", &[], &["sid"]),
        ];
        let fake = Fake::new(&[
            failing_generating("create", &[("sid", "NEW")]),
            ok("delete"),
        ]);
        let res = run(
            "REQUEST create AS setup\nCLEANUP delete\n",
            &entries,
            &[("sid", "OLD")],
            &[],
            &fake,
        );
        assert_eq!(fake.call_order(), ["create", "delete"]);
        assert!(res.skipped.is_empty(), "{:?}", res.skipped);
        assert_eq!(
            fake.call_vars("delete").get("sid").map(String::as_str),
            Some("NEW")
        );
    }

    /// An entry that mints a name client-side *and* declares a capture for the
    /// same name: the id is guessed before the send and confirmed from the
    /// response, which is the ordinary shape of a create.
    fn gen_and_capture_entry(title: &str, name: &str, url_vars: &[&str]) -> HurlEntry {
        HurlEntry {
            generators: vec![(name.to_string(), "uuid()".to_string())],
            ..graph_entry(title, &[name], url_vars)
        }
    }

    #[test]
    fn a_minted_value_gates_its_cleanup_even_where_a_capture_was_also_declared() {
        // The gate asks which value answered, not which clause was written. A
        // create that mints an id and also reads the server's canonical one
        // back declares both, and when the send fails the capture never fires:
        // the minted value is the live one, so the teardown is owed. Reading
        // the gate off the declarations called it a capture, demanded the step
        // have succeeded, and left the resource standing.
        let entries = [
            gen_and_capture_entry("create", "sid", &[]),
            graph_entry("delete", &[], &["sid"]),
        ];
        let fake = Fake::new(&[
            failing_generating("create", &[("sid", "NEW")]),
            ok("delete"),
        ]);
        let res = run(
            "REQUEST create AS setup\nCLEANUP delete\n",
            &entries,
            &[("sid", "OLD")],
            &[],
            &fake,
        );
        assert!(res.skipped.is_empty(), "{:?}", res.skipped);
        assert_eq!(fake.call_order(), ["create", "delete"]);
        assert_eq!(
            fake.call_vars("delete").get("sid").map(String::as_str),
            Some("NEW"),
            "and with the id it actually minted"
        );
    }

    #[test]
    fn a_capture_that_fired_still_gates_its_cleanup_on_the_step_succeeding() {
        // The other side of the same question, and why provenance has to be
        // recorded rather than the declaration simply ignored. Here the capture
        // *did* fire, so the live value came back from the server — and a
        // teardown on a captured value waits for the step to have succeeded.
        // Treating every declared `[Gen]` row as a free pass would have run it.
        let entries = [
            gen_and_capture_entry("create", "sid", &[]),
            graph_entry("delete", &[], &["sid"]),
        ];
        let fake = Fake::new(&[
            (
                "create",
                Canned {
                    status: 500,
                    error: Some("boom".into()),
                    generated: [("sid".to_string(), "NEW".to_string())]
                        .into_iter()
                        .collect(),
                    captures: vec![("sid".into(), "SERVER".into())],
                    ..Default::default()
                },
            ),
            ok("delete"),
        ]);
        let res = run(
            "REQUEST create AS setup\nCLEANUP delete\n",
            &entries,
            &[("sid", "OLD")],
            &[],
            &fake,
        );
        assert_eq!(
            res.skipped,
            ["delete"],
            "the capture answered, and it failed"
        );
        assert_eq!(fake.call_order(), ["create"]);
    }

    #[test]
    fn a_minted_value_from_inside_a_region_still_gates_the_cleanup_outside_it() {
        // A region step runs on a fork, and a `CLEANUP` for it is written in
        // the enclosing block. The values came back through the closing
        // barrier; without their provenance coming with them the enclosing
        // block saw a live minted id it believed to be a capture, and skipped
        // the teardown for exactly the resource the region may have created.
        let entries = [
            gen_and_capture_entry("create", "sid", &[]),
            graph_entry("delete", &[], &["sid"]),
        ];
        let fake = Fake::new(&[
            failing_generating("create", &[("sid", "NEW")]),
            ok("delete"),
        ]);
        let res = run(
            "GRAPH\n    REQUEST create AS setup\nEND\nCLEANUP delete\n",
            &entries,
            &[("sid", "OLD")],
            &[],
            &fake,
        );
        assert!(res.skipped.is_empty(), "{:?}", res.skipped);
        assert_eq!(
            fake.call_vars("delete").get("sid").map(String::as_str),
            Some("NEW")
        );
    }

    #[test]
    fn a_cleanup_is_skipped_when_the_generated_value_it_reads_was_never_produced() {
        // The other half of the rule, and the reason `Produced` is a gate at
        // all rather than a free pass. A step whose `[Gen]` block failed is
        // refused before the send and generates nothing, so the name falls
        // through to the environment — and a teardown dispatched on a stale
        // id destroys somebody else's live resource and reports success.
        let entries = [
            gen_entry("create", &["sid"], &[]),
            graph_entry("delete", &[], &["sid"]),
        ];
        let fake = Fake::new(&[failing("create"), ok("delete")]);
        let res = run(
            "REQUEST create AS setup\nCLEANUP delete\n",
            &entries,
            &[("sid", "OLD")],
            &[],
            &fake,
        );
        assert_eq!(fake.call_order(), ["create"]);
        assert_eq!(res.skipped, ["delete"]);
    }

    #[test]
    fn a_reporting_request_threads_its_generated_values_forward_too() {
        // `REPORT REQUEST` dispatches down its own path, and a fix applied to
        // only one of the two sends is the kind of half-fix that reads as
        // working until the one flow nobody tested runs a teardown.
        let entries = [
            HurlEntry {
                generators: vec![("sid".to_string(), "uuid()".to_string())],
                ..graph_entry("create", &["sid"], &[])
            },
            graph_entry("delete", &[], &["sid"]),
        ];
        let fake = Fake::new(&[
            (
                "create",
                Canned {
                    status: 200,
                    captures: vec![("sid".to_string(), "SERVER".to_string())],
                    generated: vec![("sid".to_string(), "MINTED".to_string())],
                    ..Default::default()
                },
            ),
            ok("delete"),
        ]);
        run(
            "REPORT REQUEST create AS setup SHOW(HttpStatus)\nCLEANUP delete\n",
            &entries,
            &[("sid", "OLD")],
            &[],
            &fake,
        );
        // Same precedence as the ordinary send: the response is written last
        // and wins over the value the request went out with.
        assert_eq!(
            fake.call_vars("delete").get("sid").map(String::as_str),
            Some("SERVER")
        );
    }

    #[test]
    fn a_captured_name_outranks_the_generated_one_of_the_same_name() {
        // A request may mint a placeholder id and then read the server's
        // canonical one out of the answer. The response is written second and
        // has to win — and the gate that comes with it is the capture's, since
        // the value downstream is now the one that came off the wire.
        let entries = [
            HurlEntry {
                generators: vec![("sid".to_string(), "uuid()".to_string())],
                ..graph_entry("create", &["sid"], &[])
            },
            graph_entry("delete", &[], &["sid"]),
        ];
        let fake = Fake::new(&[
            (
                "create",
                Canned {
                    status: 200,
                    captures: vec![("sid".to_string(), "SERVER".to_string())],
                    generated: vec![("sid".to_string(), "MINTED".to_string())],
                    ..Default::default()
                },
            ),
            ok("delete"),
        ]);
        let res = run(
            "REQUEST create AS setup\nCLEANUP delete\n",
            &entries,
            &[("sid", "OLD")],
            &[],
            &fake,
        );
        assert!(res.skipped.is_empty(), "{:?}", res.skipped);
        assert_eq!(
            fake.call_vars("delete").get("sid").map(String::as_str),
            Some("SERVER")
        );
    }

    #[test]
    fn depends_orders_two_steps_that_share_no_data() {
        // The case inference cannot reach: an upload whose result is fetched
        // later by an id that was a parameter all along captures nothing, so
        // nothing in the text ties the two together. `DEPENDS` is how the
        // author supplies the edge that is genuinely invisible.
        let entries = [graph_entry("fetch", &[], &[]), graph_entry("put", &[], &[])];
        let fake = Fake::new(&[ok("fetch"), ok("put")]);
        let res = run(
            "GRAPH\n    REQUEST fetch DEPENDS put\n    REQUEST put\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert_eq!(fake.call_order(), ["put", "fetch"]);
    }

    #[test]
    fn a_skip_propagates_through_a_step_whose_other_dependency_succeeded() {
        // The join is the shape that decides whether a skip can ever release a
        // step that is ready to *run*: `join` waits on both `mid` and `good`,
        // and `good` succeeds, so it is `mid` being skipped that finally frees
        // it. It must still be skipped rather than sent — a half-satisfied step
        // has no value for the dependency it never got. The scheduler leans on
        // this: because a skip only ever frees more skips, resolving a cascade
        // holds no request back.
        let entries = [
            graph_entry("boom", &["b"], &[]),
            graph_entry("good", &["g"], &[]),
            graph_entry("mid", &["m"], &["b"]),
            graph_entry("join", &[], &["m", "g"]),
        ];
        let fake = Fake::new(&[
            failing("boom"),
            ok_capturing("good", &[("g", "G")]),
            ok_capturing("mid", &[("m", "M")]),
            ok("join"),
        ]);
        let res = run(
            "PARALLEL(4) GRAPH\n    REQUEST boom\n    REQUEST good\n    REQUEST mid\n    REQUEST join\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let mut sent = fake.call_order();
        sent.sort();
        assert_eq!(sent, ["boom", "good"], "the join was sent anyway");
        assert_eq!(res.skipped, ["mid", "join"]);
    }

    #[test]
    fn a_failed_step_skips_everything_downstream_of_it() {
        // Recursively, and only downstream: `c` depends on `b` depends on `a`,
        // and `d` on nothing. `a` failing must take `b` and `c` with it and
        // leave `d` alone — an unrelated branch has no reason to stop.
        let entries = [
            graph_entry("a", &["t"], &[]),
            graph_entry("b", &["u"], &["t"]),
            graph_entry("c", &[], &["u"]),
            graph_entry("d", &[], &[]),
        ];
        let fake = Fake::new(&[failing("a"), ok("b"), ok("c"), ok("d")]);
        let res = run(
            "GRAPH\n    REQUEST a\n    REQUEST b\n    REQUEST c\n    REQUEST d\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert_eq!(fake.call_order(), ["a", "d"]);
        assert_eq!(res.skipped, ["b", "c"]);
    }

    #[test]
    fn a_skipped_reported_step_says_so_in_its_row() {
        // The one thing a reader must not be able to conclude is that it
        // passed, so the cell is filled rather than left blank: an empty cell
        // is indistinguishable from a request that returned nothing.
        let entries = [graph_entry("a", &["t"], &[]), graph_entry("b", &[], &["t"])];
        let fake = Fake::new(&[failing("a"), ok("b")]);
        let res = run(
            "GRAPH\n    REQUEST a\n    REPORT REQUEST b\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert_eq!(res.skipped, ["b"]);
        let cell = res.rows[0]
            .cells
            .get("b.Error")
            .cloned()
            .unwrap_or_default();
        assert!(cell.contains("skipped"), "{cell}");
        assert!(cell.contains('a'), "{cell}");
    }

    #[test]
    fn a_cleanup_runs_after_the_block_not_where_it_is_written() {
        // Written beside the thing it tears down, run when the work is done.
        let entries = [
            graph_entry("purge", &[], &[]),
            graph_entry("a", &[], &[]),
            graph_entry("b", &[], &[]),
        ];
        let fake = Fake::new(&[ok("purge"), ok("a"), ok("b")]);
        let res = run(
            "CLEANUP purge\nREQUEST a\nREQUEST b\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert_eq!(fake.call_order(), ["a", "b", "purge"]);
    }

    #[test]
    fn cleanups_unwind_in_reverse_order_of_what_they_tear_down() {
        // `close_session` needs the session, `revoke` needs the token, and the
        // token was obtained first — so the session is closed before the token
        // is revoked, which is the only order that works.
        let entries = [
            graph_entry("login", &["token"], &[]),
            graph_entry("open", &["sid"], &["token"]),
            graph_entry("revoke", &[], &["token"]),
            graph_entry("close", &[], &["sid"]),
        ];
        let fake = Fake::new(&[
            ok_capturing("login", &[("token", "T")]),
            ok_capturing("open", &[("sid", "S")]),
            ok("revoke"),
            ok("close"),
        ]);
        let res = run(
            "REQUEST login\nREQUEST open\nCLEANUP revoke\nCLEANUP close\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert_eq!(fake.call_order(), ["login", "open", "close", "revoke"]);
    }

    #[test]
    fn a_cleanup_survives_a_failure_it_does_not_depend_on() {
        // The whole reason `CLEANUP` is a construct rather than a trailing
        // `REQUEST`: teardown has to stay alive through exactly the failures it
        // exists to clean up after. `work` failing must not leak the session.
        let entries = [
            graph_entry("login", &["token"], &[]),
            graph_entry("work", &[], &["token"]),
            graph_entry("revoke", &[], &["token"]),
        ];
        let fake = Fake::new(&[
            ok_capturing("login", &[("token", "T")]),
            failing("work"),
            ok("revoke"),
        ]);
        let res = run(
            "REQUEST login\nREQUEST work\nCLEANUP revoke\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(fake.call_order().contains(&"revoke".to_string()));
        assert!(res.skipped.is_empty(), "{:?}", res.skipped);
    }

    #[test]
    fn a_cleanup_is_skipped_when_the_thing_it_tears_down_was_never_built() {
        // Nothing to tear down, and saying "failed" about it would bury the
        // real failure under a second one caused entirely by the first.
        let entries = [
            graph_entry("login", &["token"], &[]),
            graph_entry("revoke", &[], &["token"]),
        ];
        let fake = Fake::new(&[failing("login"), ok("revoke")]);
        let res = run("REQUEST login\nCLEANUP revoke\n", &entries, &[], &[], &fake);
        assert_eq!(fake.call_order(), ["login"]);
        assert_eq!(res.skipped, ["revoke"]);
        assert!(
            res.warnings.iter().any(|w| w.contains("revoke")),
            "{:?}",
            res.warnings
        );
    }

    #[test]
    fn a_cleanup_that_needs_nothing_always_runs() {
        // The intended degenerate case, not an omission.
        let entries = [graph_entry("a", &[], &[]), graph_entry("purge", &[], &[])];
        let fake = Fake::new(&[failing("a"), ok("purge")]);
        let res = run("REQUEST a\nCLEANUP purge\n", &entries, &[], &[], &fake);
        assert_eq!(fake.call_order(), ["a", "purge"]);
        assert!(res.skipped.is_empty(), "{:?}", res.skipped);
    }

    #[test]
    fn a_failing_cleanup_warns_rather_than_erroring() {
        // Letting a leaked test resource turn a green run red would train
        // everyone to ignore the exit code.
        let entries = [graph_entry("a", &[], &[]), graph_entry("purge", &[], &[])];
        let fake = Fake::new(&[ok("a"), failing("purge")]);
        let res = run("REQUEST a\nCLEANUP purge\n", &entries, &[], &[], &fake);
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert_eq!(res.warnings.len(), 1, "{:?}", res.warnings);
        assert!(res.warnings[0].contains("purge"), "{:?}", res.warnings);
    }

    #[test]
    fn show_selector_prunes_columns_to_listed_fields() {
        // SHOW is additive: it force-includes named fields on top of what the
        // union model already emits.  The request has a [Reports] field `name`
        // (has_declared=true), so intrinsics are suppressed by default.
        // SHOW(name, HttpStatus) re-adds HttpStatus; `name` is a [Reports] field
        // so it is always emitted regardless.
        let fake = Fake::new(&[(
            "me",
            Canned {
                status: 200,
                raw_body: "{\"name\":\"jo\",\"blob\":\"AAAAAAAA\"}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("me", &[("name", "jsonpath \"$.name\"")])];
        let res = run(
            "REPORT REQUEST me SHOW(name, HttpStatus)\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("me.name"), Some(&"jo".to_string()));
        assert_eq!(cells.get("me.HttpStatus"), Some(&"200".to_string()));
        // The other intrinsics are suppressed (not listed in SHOW and
        // has_declared=true).
        assert_eq!(cells.get("me.Response"), None);
        assert_eq!(cells.get("me.Time"), None);
        assert_eq!(cells.get("me.Asserts"), None);
        // Column order: intrinsics first, then [Reports] fields (cells order
        // is preserved by retain; HttpStatus is an intrinsic so it precedes
        // the [Reports] field `name` even though SHOW listed them the other
        // way around).
        assert_eq!(res.column_order, vec!["me.HttpStatus", "me.name"]);
    }

    #[test]
    fn show_on_bare_request_is_a_noop_for_inclusion() {
        // A bare request (no [Reports], no WITH) keeps ALL intrinsics regardless
        // of what SHOW names.  SHOW is additive, not a whitelist; on a bare
        // request every intrinsic is already in the set, so SHOW(HttpStatus,
        // bogus) adds nothing new (`bogus` doesn't exist → silently ignored).
        let fake = Fake::new(&[(
            "me",
            Canned {
                status: 200,
                raw_body: "{}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("me", &[])];
        let res = run(
            "REPORT REQUEST me SHOW(HttpStatus, bogus)\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        // All 5 intrinsics are present; `bogus` is silently absent.
        assert_eq!(
            res.rows[0].cells.get("me.HttpStatus"),
            Some(&"200".to_string())
        );
        assert!(res.rows[0].cells.contains_key("me.Time"));
        assert!(res.rows[0].cells.contains_key("me.Asserts"));
        assert!(res.rows[0].cells.contains_key("me.Error"));
        assert!(res.rows[0].cells.contains_key("me.Response"));
        assert_eq!(res.rows[0].cells.get("me.bogus"), None);
    }

    #[test]
    fn assign_overrides_env_and_capture_overrides_assign() {
        // base env URL=base; flow assigns URL=flow -> the request sees flow.
        let fake = Fake::new(&[(
            "send",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("send", &[])];
        run(
            "URL=flow\nREQUEST send\n",
            &entries,
            &[("URL", "base")],
            &[],
            &fake,
        );
        assert_eq!(fake.call_vars("send").get("URL"), Some(&"flow".to_string()));

        // Now a capture named URL should win over the assign.
        let fake2 = Fake::new(&[
            (
                "cap",
                Canned {
                    status: 200,
                    captures: vec![("URL".into(), "captured".into())],
                    ..Default::default()
                },
            ),
            (
                "send",
                Canned {
                    status: 200,
                    ..Default::default()
                },
            ),
        ]);
        let entries2 = [entry("cap", &[]), entry("send", &[])];
        run(
            "URL=flow\nREQUEST cap\nREQUEST send\n",
            &entries2,
            &[("URL", "base")],
            &[],
            &fake2,
        );
        assert_eq!(
            fake2.call_vars("send").get("URL"),
            Some(&"captured".to_string())
        );
    }

    #[test]
    fn report_request_emits_fields_and_suppresses_intrinsics() {
        // A request with [Reports] fields (has_declared=true) suppresses the
        // 5 intrinsics by default.  Only the declared [Reports] field is emitted.
        let fake = Fake::new(&[(
            "process",
            Canned {
                status: 201,
                raw_body: "{\"status\":\"ok\",\"n\":3}".into(),
                pretty_body: "{\n  \"status\": \"ok\"\n}".into(),
                asserts: vec![(true,), (true,), (false,)],
                duration_ms: 42,
                ..Default::default()
            },
        )]);
        let entries = [entry("process", &[("status", "jsonpath \"$.status\"")])];
        let res = run("REPORT REQUEST process\n", &entries, &[], &[], &fake);
        let cells = &res.rows[0].cells;
        // [Reports] field is present.
        assert_eq!(cells.get("process.status"), Some(&"ok".to_string()));
        // Intrinsics are suppressed because has_declared=true.
        assert_eq!(cells.get("process.HttpStatus"), None);
        assert_eq!(cells.get("process.Time"), None);
        assert_eq!(cells.get("process.Asserts"), None);
        assert_eq!(cells.get("process.Response"), None);
    }

    #[test]
    fn missing_field_uses_no_match_marker() {
        let fake = Fake::new(&[(
            "process",
            Canned {
                status: 200,
                raw_body: "{\"a\":1}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("process", &[("missing", "jsonpath \"$.nope\"")])];
        let res = run(
            "PRELUDE_NO_MATCH_MARKER=\u{2205}\nREPORT REQUEST process\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        // The raw cell is empty; the marker is applied once, at render time.
        assert_eq!(res.no_match_marker, "\u{2205}");
        let col = crate::report::model::OutputColumn {
            header: "m".into(),
            sources: vec!["process.missing".into()],
            stats: Vec::new(),
            image: None,
            truth: None,
            detail: false,
        };
        assert_eq!(col.value(&res.rows[0], &res.no_match_marker), "\u{2205}");
    }

    #[test]
    fn report_vars_and_computed_columns() {
        let fake = Fake::new(&[]);
        let res = run(
            "FILE=a.jpg\nREPORT (FILE)\nREPORT FILE AS \"Pretty name\"\nREPORT \"doc-{{FILE}}\" AS label\n",
            &[],
            &[],
            &[],
            &fake,
        );
        assert_eq!(res.rows[0].cells.get("FILE"), Some(&"a.jpg".to_string()));
        // `REPORT FILE AS "Pretty name"` puts the variable's value under the
        // renamed column.
        assert_eq!(
            res.rows[0].cells.get("Pretty name"),
            Some(&"a.jpg".to_string())
        );
        assert_eq!(
            res.rows[0].cells.get("label"),
            Some(&"doc-a.jpg".to_string())
        );
    }

    #[test]
    fn list_loop_emits_row_per_element_with_key() {
        let fake = Fake::new(&[]);
        let res = run(
            "LIST DOCS=[\"a\",\"b\",\"c\"]\nFOR X IN DOCS\n    REPORT (X)\nEND\n",
            &[],
            &[],
            &[],
            &fake,
        );
        assert_eq!(res.rows.len(), 3);
        let names: Vec<_> = res
            .rows
            .iter()
            .filter_map(|r| r.cells.get("X").cloned())
            .collect();
        assert_eq!(names, vec!["a", "b", "c"]);
        // Row key carries the loop var value.
        assert_eq!(res.rows[0].key, vec!["a".to_string()]);
    }

    #[test]
    fn tuple_list_loop_destructures_and_binds_both() {
        let fake = Fake::new(&[(
            "up",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("up", &[])];
        let res = run(
            "LIST DOCS=[(\"f1\",\"b1\"),(\"f2\",\"b2\")]\nFOR (FRONT, BACK) IN DOCS\n    REPORT REQUEST up\n    REPORT (FRONT, BACK)\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert_eq!(res.rows.len(), 2);
        assert_eq!(res.rows[0].cells.get("FRONT"), Some(&"f1".to_string()));
        assert_eq!(res.rows[0].cells.get("BACK"), Some(&"b1".to_string()));
        assert_eq!(res.rows[0].key, vec!["f1".to_string(), "b1".to_string()]);
        // The request `up` ran once per iteration.
        assert_eq!(fake.call_count(), 2);
    }

    #[test]
    fn outer_report_broadcasts_into_every_loop_row() {
        let fake = Fake::new(&[
            (
                "oauth",
                Canned {
                    status: 200,
                    raw_body: "{}".into(),
                    ..Default::default()
                },
            ),
            (
                "up",
                Canned {
                    status: 200,
                    ..Default::default()
                },
            ),
        ]);
        let entries = [entry("oauth", &[]), entry("up", &[])];
        let res = run(
            "REPORT REQUEST oauth\nLIST DOCS=[\"a\",\"b\"]\nFOR X IN DOCS\n    REPORT REQUEST up\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert_eq!(res.rows.len(), 2);
        // oauth ran once, but its intrinsic column is on both rows.
        assert_eq!(
            fake.calls
                .lock()
                .unwrap()
                .iter()
                .filter(|(t, _)| t == "oauth")
                .count(),
            1
        );
        for row in &res.rows {
            assert!(row.cells.contains_key("oauth.HttpStatus"));
        }
    }

    /// Regression: an outer-scope `REPORT REQUEST` (before a loop) must appear on
    /// each row *as it streams*, not only in the run's final merged result — so a
    /// live grid shows the broadcast columns during a long run instead of leaving
    /// them blank until the very end.
    #[test]
    fn outer_report_columns_are_present_on_streamed_rows() {
        let fake = Fake::new(&[
            (
                "oauth",
                Canned {
                    status: 201,
                    ..Default::default()
                },
            ),
            (
                "up",
                Canned {
                    status: 200,
                    ..Default::default()
                },
            ),
        ]);
        let entries = [entry("oauth", &[]), entry("up", &[])];
        let flow = parse_flow(
            "REPORT REQUEST oauth\nFOR X IN [\"a\", \"b\"]\n    REPORT REQUEST up\nEND\n",
        )
        .unwrap();
        let streamed: Mutex<Vec<ReportRow>> = Mutex::new(Vec::new());
        let sink = |ev: RowEvent| {
            if let RowEvent::Completed { row, .. } = ev {
                streamed.lock().unwrap().push(row.clone());
            }
        };
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: Some(&sink),
            shuffle: None,
            cancel: None,
        };
        let result = run_flow_raw(&flow, &ctx);
        let streamed = streamed.into_inner().unwrap();

        assert_eq!(result.rows.len(), 2);
        assert_eq!(streamed.len(), 2, "one streamed row per loop iteration");
        // Every *streamed* row already carries the outer oauth column with its
        // real value — the fix for the broadcast-during-streaming bug.
        for row in &streamed {
            assert_eq!(
                row.cells.get("oauth.HttpStatus"),
                Some(&"201".to_string()),
                "streamed row is missing the broadcast outer-report column"
            );
        }
    }

    /// A streaming front-end paints one slot per row, so "what went wrong" has
    /// to arrive per row: the result-level error list is flat and says nothing
    /// about *which* row to mark. Each event therefore carries the errors that
    /// row raised — and only those, so the second row of a failing loop isn't
    /// blamed for the first one's failure as well.
    #[test]
    fn a_completed_row_carries_its_own_errors_only() {
        let fake = Fake::new(&[(
            "up",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("up", &[])];
        // `ghost` is in no collection, so every iteration raises exactly one
        // error of its own while the row is still produced.
        let flow = parse_flow(
            "FOR X IN [\"a\", \"b\"]\n    REPORT REQUEST up\n    REPORT REQUEST ghost\nEND\n",
        )
        .unwrap();
        type Announced = Vec<(Vec<(usize, usize)>, Vec<String>)>;
        let seen: Mutex<Announced> = Mutex::new(Vec::new());
        let sink = |ev: RowEvent| {
            if let RowEvent::Completed { row, errors } = ev {
                seen.lock()
                    .unwrap()
                    .push((row.path.clone(), errors.to_vec()));
            }
        };
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: Some(&sink),
            shuffle: None,
            cancel: None,
        };
        let result = run_flow_raw(&flow, &ctx);
        let seen = seen.into_inner().unwrap();

        assert_eq!(seen.len(), 2, "one event per row");
        assert_eq!(result.errors.len(), 2, "both iterations failed");
        for (path, errors) in &seen {
            assert_eq!(
                errors.len(),
                1,
                "row {path:?} should carry only its own error, got {errors:?}"
            );
            assert!(errors[0].contains("ghost"), "{errors:?}");
        }
    }

    /// The same, under `PARALLEL` — which is the condition the whole per-row
    /// error story rests on: an iteration runs on a *fork* whose error list
    /// starts empty, so the watermark taken when its block begins is 0 and the
    /// errors it drains are its own. Four iterations are in flight at once and
    /// each raises exactly one error; were the list shared, whichever rows
    /// completed later would be blamed for their predecessors' failures too.
    #[test]
    fn a_parallel_iterations_errors_stay_with_its_own_row() {
        let fake = Fake::new(&[(
            "up",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("up", &[])];
        let flow = parse_flow(
            "PARALLEL(4) FOR X IN [\"a\", \"b\", \"c\", \"d\"]\n    REPORT REQUEST up\n    REPORT REQUEST ghost\nEND\n",
        )
        .unwrap();
        type Announced = Vec<(Vec<(usize, usize)>, Vec<String>)>;
        let seen: Mutex<Announced> = Mutex::new(Vec::new());
        let sink = |ev: RowEvent| {
            if let RowEvent::Completed { row, errors } = ev {
                seen.lock()
                    .unwrap()
                    .push((row.path.clone(), errors.to_vec()));
            }
        };
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: Some(&sink),
            shuffle: None,
            cancel: None,
        };
        let result = run_flow_raw(&flow, &ctx);
        let mut seen = seen.into_inner().unwrap();
        seen.sort_by(|a, b| a.0.cmp(&b.0));

        assert_eq!(seen.len(), 4, "one event per row");
        assert_eq!(
            result.errors.len(),
            4,
            "every iteration failed once: {:?}",
            result.errors
        );
        for (path, errors) in &seen {
            assert_eq!(
                errors.len(),
                1,
                "row {path:?} was blamed for another iteration's failures: {errors:?}"
            );
            assert!(errors[0].contains("ghost"), "{errors:?}");
        }
    }

    /// A runner that flips a stop switch once it has answered `after`
    /// requests — a stop arriving at a known point in the run, with no timing
    /// to get wrong.
    struct StopsAfter<'a> {
        inner: &'a Fake,
        cancel: &'a Cancel,
        after: usize,
        seen: AtomicUsize,
    }

    impl EntryRunner for StopsAfter<'_> {
        fn run(&self, base: &HurlEntry, vars: &HashMap<String, String>) -> RunOutput {
            let out = self.inner.run(base, vars);
            if self.seen.fetch_add(1, Ordering::SeqCst) + 1 >= self.after {
                self.cancel.stop();
            }
            out
        }
    }

    fn stop_run(src: &str, entries: &[HurlEntry], fake: &Fake, after: usize) -> ReportResult {
        let flow = parse_flow(src).expect("flow parses");
        let cancel = Cancel::new();
        let runner = StopsAfter {
            inner: fake,
            cancel: &cancel,
            after,
            seen: AtomicUsize::new(0),
        };
        let ctx = RunContext {
            entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &runner,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: Some(&cancel),
        };
        run_flow(&flow, &ctx)
    }

    #[test]
    fn a_stopped_loop_starts_no_further_iterations() {
        let fake = Fake::new(&[(
            "up",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("up", &[])];
        // Six iterations, stopped once the second has answered: the row in
        // flight finishes, and the loop claims nothing after it.
        let res = stop_run(
            "FOR X IN [\"a\", \"b\", \"c\", \"d\", \"e\", \"f\"]\n    REPORT REQUEST up\nEND\n",
            &entries,
            &fake,
            2,
        );
        assert_eq!(
            res.rows.len(),
            2,
            "the row in flight finishes and no more start"
        );
        assert_eq!(fake.call_count(), 2, "nothing was sent after the stop");
        assert!(
            res.errors.is_empty(),
            "a stop is not a failure: {:?}",
            res.errors
        );
    }

    #[test]
    fn a_stopped_parallel_loop_stops_claiming_iterations() {
        let fake = Fake::new(&[(
            "up",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("up", &[])];
        // Two workers over eight iterations. However the two interleave, the
        // stop has to end the loop well short of all eight — the point being
        // that a worker reads the switch before claiming, not that any exact
        // number of rows comes back.
        let res = stop_run(
            "PARALLEL(2) FOR X IN [\"a\", \"b\", \"c\", \"d\", \"e\", \"f\", \"g\", \"h\"]\n    \
             REPORT REQUEST up\nEND\n",
            &entries,
            &fake,
            2,
        );
        assert!(
            (2..=4).contains(&res.rows.len()),
            "expected the two in flight (and at most one more claimed in the race) \
             to finish, got {} rows",
            res.rows.len()
        );
        assert_eq!(
            res.rows.len(),
            fake.call_count(),
            "every row that came back was really run"
        );
    }

    #[test]
    fn a_stopped_run_still_runs_its_cleanups() {
        // The one that would actually bite: CLEANUP exists to delete sessions
        // and release locks, so a stop that skipped it would leak them against
        // a real service — worse than not being able to stop at all.
        let entries = [
            graph_entry("open", &["sid"], &[]),
            graph_entry("purge", &[], &["sid"]),
        ];
        let fake = Fake::new(&[ok_capturing("open", &[("sid", "S1")])]);
        let res = stop_run(
            "FOR X IN [\"a\", \"b\", \"c\"]\n    REQUEST open AS open\n    REPORT REQUEST open\n\
             END\nCLEANUP purge\n",
            &entries,
            &fake,
            1,
        );
        assert!(
            fake.call_order().contains(&"purge".to_string()),
            "the teardown must still run after a stop: {:?}",
            fake.call_order()
        );
        assert!(
            res.rows.len() < 3,
            "the loop really was cut short: {} rows",
            res.rows.len()
        );
    }

    #[test]
    fn envs_loop_sets_target_and_layers_env_vars() {
        let fake = Fake::new(&[(
            "send",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("send", &[])];
        let res = run(
            "FOR T IN ENVS \"au\", \"eu\"\n    REPORT REQUEST send\nEND\n",
            &entries,
            &[],
            &[("au", &[("REGION", "au-1")]), ("eu", &[("REGION", "eu-1")])],
            &fake,
        );
        assert_eq!(res.rows.len(), 2);
        assert_eq!(res.rows[0].target, Some("au".to_string()));
        assert_eq!(res.rows[1].target, Some("eu".to_string()));
        // A plain list assigns no roles, so nothing pairs across it: its value
        // is part of the row key like any other loop's.
        assert_eq!(res.rows[0].key, vec!["au".to_string()]);
        // The env's vars are visible in the row snapshot.
        assert_eq!(res.rows[0].vars.get("REGION"), Some(&"au-1".to_string()));
    }

    /// The streaming `RowSink` fires exactly once per emitted row, each row
    /// carries a unique structural `path`, and the sink's rows sorted by path
    /// reproduce the canonical (returned) row order — the contract the TUI relies
    /// on to fill a pre-built skeleton grid slot-by-slot as a run streams.
    #[test]
    fn streaming_sink_fires_once_per_row_with_unique_ordered_paths() {
        let fake = Fake::new(&[(
            "send",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("send", &[])];
        let flow =
            parse_flow("FOR X IN [\"a\", \"b\", \"c\"]\n    REPORT REQUEST send\nEND\n").unwrap();
        let streamed: Mutex<Vec<ReportRow>> = Mutex::new(Vec::new());
        let sink = |ev: RowEvent| {
            if let RowEvent::Completed { row, .. } = ev {
                streamed.lock().unwrap().push(row.clone());
            }
        };
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: Some(&sink),
            shuffle: None,
            cancel: None,
        };
        let result = run_flow_raw(&flow, &ctx);
        let streamed = streamed.into_inner().unwrap();

        // One sink call per produced row.
        assert_eq!(result.rows.len(), 3);
        assert_eq!(streamed.len(), result.rows.len());

        // Paths are unique across the streamed rows.
        let mut paths: Vec<Vec<(usize, usize)>> = streamed.iter().map(|r| r.path.clone()).collect();
        let mut unique = paths.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), paths.len(), "streamed paths are unique");

        // Sorted paths reproduce the canonical returned-row order, and every
        // streamed path indexes into the returned rows (the skeleton match).
        paths.sort();
        let canonical: Vec<Vec<(usize, usize)>> =
            result.rows.iter().map(|r| r.path.clone()).collect();
        assert_eq!(paths, canonical);
        let index: HashMap<Vec<(usize, usize)>, usize> = result
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| (r.path.clone(), i))
            .collect();
        for row in &streamed {
            assert!(
                index.contains_key(&row.path),
                "every streamed row maps to a skeleton slot"
            );
        }
    }

    /// Every row is announced with a `Started` event carrying its structural
    /// path *before* it is `Completed`, so a front-end can mark a slot "running"
    /// while its requests are in flight, then "finished" when the row lands.
    #[test]
    fn streaming_sink_signals_started_before_completed_per_row() {
        let fake = Fake::new(&[(
            "send",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("send", &[])];
        let flow =
            parse_flow("FOR X IN [\"a\", \"b\", \"c\"]\n    REPORT REQUEST send\nEND\n").unwrap();
        // Record the ordered (kind, path) event stream.
        #[derive(PartialEq, Debug)]
        enum Kind {
            Started,
            Completed,
        }
        type EventLog = Vec<(Kind, Vec<(usize, usize)>)>;
        let events: Mutex<EventLog> = Mutex::new(Vec::new());
        let sink = |ev: RowEvent| {
            let mut log = events.lock().unwrap();
            match ev {
                RowEvent::Started(path) => log.push((Kind::Started, path.to_vec())),
                RowEvent::Completed { row, .. } => log.push((Kind::Completed, row.path.clone())),
            }
        };
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: Some(&sink),
            shuffle: None,
            cancel: None,
        };
        let result = run_flow_raw(&flow, &ctx);
        let events = events.into_inner().unwrap();

        // One Started and one Completed per row.
        assert_eq!(
            events.iter().filter(|(k, _)| *k == Kind::Started).count(),
            result.rows.len()
        );
        assert_eq!(
            events.iter().filter(|(k, _)| *k == Kind::Completed).count(),
            result.rows.len()
        );
        // For every row path, its Started appears before its Completed.
        for row in &result.rows {
            let started = events
                .iter()
                .position(|(k, p)| *k == Kind::Started && *p == row.path);
            let completed = events
                .iter()
                .position(|(k, p)| *k == Kind::Completed && *p == row.path);
            assert!(
                matches!((started, completed), (Some(s), Some(c)) if s < c),
                "row {:?} must be Started before Completed",
                row.path
            );
        }
    }

    #[test]
    fn with_field_overrides_reports_block() {
        let fake = Fake::new(&[(
            "p",
            Canned {
                status: 200,
                raw_body: "{\"a\":\"fromwith\",\"b\":\"orig\"}".into(),
                ..Default::default()
            },
        )]);
        // [Reports] declares a -> $.b (would be "orig"); WITH overrides a -> $.a.
        let entries = [entry("p", &[("a", "jsonpath \"$.b\"")])];
        let res = run(
            "REPORT REQUEST p WITH\n    a: jsonpath \"$.a\"\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert_eq!(res.rows[0].cells.get("p.a"), Some(&"fromwith".to_string()));
    }

    #[test]
    fn response_raw_keeps_original_bytes() {
        let fake = Fake::new(&[(
            "p",
            Canned {
                status: 200,
                raw_body: "{\"z\":1,\"a\":2}".into(),
                pretty_body: "{\n  \"z\": 1,\n  \"a\": 2\n}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("p", &[])];
        let res = run("REPORT REQUEST p RESPONSE RAW\n", &entries, &[], &[], &fake);
        assert_eq!(
            res.rows[0].cells.get("p.Response"),
            Some(&"{\"z\":1,\"a\":2}".to_string())
        );
    }

    #[test]
    fn alias_renames_namespace() {
        let fake = Fake::new(&[(
            "process_file",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("process_file", &[])];
        let res = run(
            "REPORT REQUEST process_file AS proc\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(res.rows[0].cells.contains_key("proc.HttpStatus"));
        assert!(
            !res.rows[0]
                .cells
                .keys()
                .any(|k| k.starts_with("process_file."))
        );
    }

    #[test]
    fn spaced_request_name_alias_flows_into_columns() {
        // A request title with spaces must be quoted in the flow. Giving it a
        // space-free `AS` alias keeps the produced column keys — and the
        // `# columns:` references to them — clean identifiers.
        let fake = Fake::new(&[(
            "My Request",
            Canned {
                status: 201,
                raw_body: "hello".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("My Request", &[])];
        let src = "# columns: up.HttpStatus AS Status, up.Response AS Body\n\
                   REPORT REQUEST \"My Request\" AS up\n";
        let flow = parse_flow(src).expect("flow parses");
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);

        // The alias namespaces the cells; the spaced title never leaks into a key.
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("up.HttpStatus"), Some(&"201".to_string()));
        assert_eq!(cells.get("up.Response"), Some(&"hello".to_string()));
        assert!(!cells.keys().any(|k| k.starts_with("My Request.")));

        // `# columns:` resolves those alias keys into exactly two output columns.
        let cols = res.resolved_columns(&flow.header);
        let headers: Vec<&str> = cols.iter().map(|c| c.header.as_str()).collect();
        assert_eq!(headers, vec!["Status", "Body"]);
        assert_eq!(cols[0].value(&res.rows[0], "-"), "201");
        assert_eq!(cols[1].value(&res.rows[0], "-"), "hello");
    }

    #[test]
    fn jsonpath_supports_nested_and_index() {
        let fake = Fake::new(&[(
            "p",
            Canned {
                status: 200,
                raw_body: "{\"items\":[{\"name\":\"first\"},{\"name\":\"second\"}]}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("p", &[("n", "jsonpath \"$.items[1].name\"")])];
        let res = run("REPORT REQUEST p\n", &entries, &[], &[], &fake);
        assert_eq!(res.rows[0].cells.get("p.n"), Some(&"second".to_string()));
    }

    fn jsonpath_field(query: &str, body: &str) -> Option<String> {
        let mut outcome = DryRunner
            .run(&entry("p", &[]), &HashMap::new())
            .entries
            .remove(0);
        outcome.raw_body = body.to_string();
        eval_field(query, &outcome)
    }

    #[test]
    fn jsonpath_chain_decodes_each_string_stage() {
        let inner = serde_json::json!({"overall": "Fail"}).to_string();
        let middle = serde_json::json!({"result": inner}).to_string();
        let body = serde_json::json!({"dfa_results": [{"result": middle}]}).to_string();
        assert_eq!(
            jsonpath_field(
                r#"jsonpath "$.dfa_results[0].result" jsonpath "$.result" jsonpath "$.overall""#,
                &body,
            ),
            Some("Fail".into()),
        );
    }

    #[test]
    fn jsonpath_chain_requires_strings_not_rendered_nodes() {
        for node in [
            serde_json::json!({"overall": "Fail"}),
            serde_json::json!(["Fail"]),
            serde_json::json!(42),
            serde_json::json!(true),
            serde_json::Value::Null,
        ] {
            let body = serde_json::json!({"result": node}).to_string();
            assert_eq!(
                jsonpath_field(r#"jsonpath "$.result" jsonpath "$""#, &body),
                None,
                "{body}",
            );
            let encoded = serde_json::json!({"result": node.to_string()}).to_string();
            assert_eq!(
                jsonpath_field(r#"jsonpath "$.result" jsonpath "$""#, &encoded),
                Some(node.to_string()),
                "{encoded}",
            );
        }
    }

    #[test]
    fn jsonpath_chain_missing_or_invalid_input_is_a_miss() {
        for (query, body) in [
            (r#"jsonpath "$" jsonpath "$""#, "not JSON"),
            (
                r#"jsonpath "$.result" jsonpath "$""#,
                r#"{"result":"not JSON"}"#,
            ),
            (r#"jsonpath "$.missing" jsonpath "$""#, r#"{"result":"{}"}"#),
            (
                r#"jsonpath "$.result" jsonpath "$.missing""#,
                r#"{"result":"{}"}"#,
            ),
            (r#"jsonpath "$.result" jsonpath "$.""#, r#"{"result":"{}"}"#),
            (r#"jsonpath "$[oops]" jsonpath "$""#, "{}"),
            (
                r#"jsonpath "$.result" jsonpath "$.next" jsonpath "$""#,
                r#"{"result":"{\"next\":\"broken\"}"}"#,
            ),
        ] {
            assert_eq!(jsonpath_field(query, body), None, "{query}: {body}");
        }
    }

    #[test]
    fn jsonpath_chain_rejects_malformed_or_unsupported_suffixes() {
        let body = r#"{"result":"{\"overall\":\"Fail\"}"}"#;
        for query in [
            r#"jsonpath "$.result" jsonpath"#,
            r#"jsonpath "$.result" jsonpath "$.overall"#,
            r#"jsonpath "$.result" jsonpath $.overall"#,
            r#"jsonpath "$.result"jsonpath "$.overall""#,
            r#"jsonpath "$.result" jsonpath"$.overall""#,
            r#"jsonpath "$.result" jsonpathx "$.overall""#,
            r#"jsonpath "$.result" regex ".*""#,
            r#"jsonpath "$.result" jsonpath "$.overall" count"#,
            r#"jsonpath "$.result" jsonpath "$.overall" "extra""#,
            r#"jsonpath "$.result\""#,
        ] {
            assert_eq!(jsonpath_field(query, body), None, "{query}");
        }
    }

    #[test]
    fn jsonpath_chain_preserves_quoted_paths_and_escapes() {
        let inner = serde_json::json!({"overall value": "Fail"}).to_string();
        let body = serde_json::json!({"a\"b\\c": inner}).to_string();
        assert_eq!(
            jsonpath_field(
                r#" jsonpath "$['a\"b\\c']"   jsonpath "$[\"overall value\"]" "#,
                &body,
            ),
            Some("Fail".into()),
        );
        // A backslash immediately followed by a quote needs both escapes;
        // replacing escape sequences in separate passes would lose the slash.
        let body = serde_json::json!({"a\\\"b": "{\"overall\":\"Fail\"}"}).to_string();
        assert_eq!(
            jsonpath_field(r#"jsonpath "$['a\\\"b']" jsonpath "$.overall""#, &body,),
            Some("Fail".into()),
        );
    }

    #[test]
    fn jsonpath_single_stage_keeps_value_rendering() {
        let body = r#"{"text":"Fail","object":{"overall":"Fail"},"array":[1,2],"number":42,"bool":false,"null":null}"#;
        for (path, expected) in [
            ("$", body),
            ("$.text", "Fail"),
            ("$.object", r#"{"overall":"Fail"}"#),
            ("$.array", "[1,2]"),
            ("$.number", "42"),
            ("$.bool", "false"),
            ("$.null", "null"),
        ] {
            assert_eq!(
                jsonpath_field(&format!("jsonpath \"{path}\""), body).as_deref(),
                Some(expected),
                "{path}",
            );
        }
    }

    #[test]
    fn jsonpath_chain_with_truth_detail_and_reports_uses_shared_evaluator() {
        let query = r#"jsonpath "$.dfa_results[0].result" jsonpath "$.overall""#;
        let entries = [entry("p", &[("FromCollection", query)])];
        let fake = Fake::new(&[(
            "p",
            Canned {
                status: 200,
                raw_body: r#"{"dfa_results":[{"result":"{\"overall\":\"Fail\"}"}]}"#.into(),
                captures: vec![("token".into(), "kept".into())],
                ..Default::default()
            },
        )]);
        let src = r#"
PRELUDE_NO_MATCH_MARKER = no-match
REPORT REQUEST p WITH
    Overall: jsonpath "$.dfa_results[0].result" jsonpath "$.overall" TRUTH "{{ CATEGORY }}" DETAIL
    Missing: jsonpath "$.dfa_results[0].result" jsonpath "$.absent"
    Invalid: jsonpath "$.dfa_results[0].result" jsonpath "$.overall" regex ".*"
END
REPORT "{{ token }}" AS Token
"#;
        for (category, verdict) in [("Fail", Verdict::Correct), ("Pass", Verdict::Incorrect)] {
            let res = run(src, &entries, &[("CATEGORY", category)], &[], &fake);
            assert!(res.errors.is_empty(), "{:?}", res.errors);
            assert_eq!(res.rows.len(), 1);
            let cells = &res.rows[0].cells;
            assert_eq!(cells["p.Overall"], "Fail");
            assert_eq!(cells["p.FromCollection"], "Fail");
            assert_eq!(cells["Token"], "kept");
            assert_eq!(cells["p.Missing"], "");
            assert_eq!(cells["p.Invalid"], "");
            assert_eq!(res.no_match_marker, "no-match");
            assert!(res.column_details.contains("p.Overall"));
            assert_eq!(res.truths[&(0, "p.Overall".into())], category);
            assert_eq!(res.verdicts[&(0, "p.Overall".into())], verdict);
        }
    }

    /// The shape every key/value-list payload forces: address a field by the
    /// value of a *sibling* key rather than by position.
    #[test]
    fn jsonpath_supports_filter_predicates() {
        let body = "{\"CardInfo\":[\
            {\"key\":\"full_name\",\"value\":\"Jane Citizen\"},\
            {\"key\":\"birth_date\",\"value\":\"1990-01-01\"},\
            {\"key\":\"tag\",\"value\":\"a\"},\
            {\"key\":\"tag\",\"value\":\"b\"}],\
            \"nums\":[{\"n\":1,\"v\":\"one\"},{\"n\":2,\"v\":\"two\"}]}";
        let fake = Fake::new(&[(
            "p",
            Canned {
                status: 200,
                raw_body: body.into(),
                ..Default::default()
            },
        )]);
        let entries = [entry(
            "p",
            &[
                (
                    "name",
                    "jsonpath \"$.CardInfo[?(@.key=='full_name')].value\"",
                ),
                (
                    "dob",
                    "jsonpath \"$.CardInfo[?(@.key == \\\"birth_date\\\")].value\"",
                ),
                // Several matches stay a list rather than silently picking one.
                ("tags", "jsonpath \"$.CardInfo[?(@.key=='tag')].value\""),
                // A numeric literal, and the negated form.
                ("two", "jsonpath \"$.nums[?(@.n==2)].v\""),
                ("not_two", "jsonpath \"$.nums[?(@.n!=2)].v\""),
                // No match is a miss, not an empty array.
                ("gone", "jsonpath \"$.CardInfo[?(@.key=='nope')].value\""),
            ],
        )];
        let res = run("REPORT REQUEST p\n", &entries, &[], &[], &fake);
        let c = &res.rows[0].cells;
        assert_eq!(c.get("p.name"), Some(&"Jane Citizen".to_string()));
        assert_eq!(c.get("p.dob"), Some(&"1990-01-01".to_string()));
        assert_eq!(c.get("p.tags"), Some(&"[\"a\",\"b\"]".to_string()));
        assert_eq!(c.get("p.two"), Some(&"two".to_string()));
        assert_eq!(c.get("p.not_two"), Some(&"one".to_string()));
        assert_eq!(c.get("p.gone"), Some(&DEFAULT_NO_MATCH.to_string()));
    }

    #[test]
    fn unresolved_request_records_error_but_still_emits_row() {
        let fake = Fake::new(&[]);
        let res = run("REPORT REQUEST ghost\n", &[], &[], &[], &fake);
        assert_eq!(res.rows.len(), 1);
        assert!(res.errors.iter().any(|e| e.contains("ghost")));
        assert!(res.rows[0].cells.contains_key("ghost.Error"));
    }

    /// A request that never left records its failure through a different
    /// branch from one that was sent and came back wrong: there is no outcome
    /// to build a row from, only an error. Both are steps of the same flow, so
    /// both have to name the step the way the flow does -- by alias. Wording
    /// one of them by the *request* leaves a reader who invoked the same
    /// request twice unable to tell which of the two failed, which is exactly
    /// the confusion aliases exist to remove.
    #[test]
    fn a_request_that_never_sent_is_still_named_by_its_alias() {
        struct NoEntries;
        impl EntryRunner for NoEntries {
            fn run(&self, _base: &HurlEntry, _vars: &HashMap<String, String>) -> RunOutput {
                RunOutput {
                    entries: Vec::new(),
                    error: Some("the request could not be read".into()),
                    generated: HashMap::new(),
                }
            }
        }
        let entries = [entry("r", &[])];
        let runner = NoEntries;
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &runner,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let flow = parse_flow("REPORT REQUEST r AS first\nREPORT REQUEST r AS second\n")
            .expect("flow parses");
        let res = run_flow(&flow, &ctx);
        assert_eq!(
            res.errors,
            vec![
                "first: the request could not be read".to_string(),
                "second: the request could not be read".to_string(),
            ]
        );
    }

    #[test]
    fn resolve_title_prefers_exact_then_unique_leaf() {
        let entries = [entry("auth/Oauth", &[]), entry("upload/process_file", &[])];
        assert!(resolve_title(&entries, "auth/Oauth").is_some());
        assert!(resolve_title(&entries, "process_file").is_some());
        assert!(resolve_title(&entries, "missing").is_none());
    }

    fn tmpdir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "paperboy_run_{tag}_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// End-to-end: a `FILES` loop resolves paths against the run root, binds
    /// `{{FILE}}` and the row key, and runs the body once per matched file.
    #[test]
    fn files_loop_runs_body_per_file() {
        let d = tmpdir("files");
        std::fs::write(d.join("a.jpg"), "x").unwrap();
        std::fs::write(d.join("b.jpg"), "x").unwrap();
        std::fs::write(d.join("skip.png"), "x").unwrap();

        let fake = Fake::new(&[(
            "up",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("up", &[])];
        let flow = parse_flow(
            "FOR FILE IN FILES \".\" MATCH \"*.jpg\"\n    REPORT REQUEST up\n    REPORT (FILE)\nEND\n",
        )
        .unwrap();
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: Some(d.clone()),
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);
        assert_eq!(res.rows.len(), 2, "one row per matched jpg");
        assert!(res.rows[0].cells.get("FILE").unwrap().ends_with("a.jpg"));
        assert_eq!(fake.call_count(), 2);
        std::fs::remove_dir_all(&d).ok();
    }

    /// End-to-end: a recursive `FOLDERS … MATCH "**"` walk with roles yields one
    /// row per *case* folder, wherever it sits in the tree, and silently passes
    /// over the intermediate container folders that carry no role files. Without
    /// the skip, every `<type>`/`<batch>` folder on the way down would fail the
    /// run for a role that was never meant to match there.
    #[test]
    fn recursive_folders_loop_skips_containers_and_binds_roles() {
        let d = tmpdir("folders_rec");
        for case in ["batch_a/june/case_1", "batch_b/case_2"] {
            let c = d.join(case);
            std::fs::create_dir_all(&c).unwrap();
            std::fs::write(c.join("scan_front.jpg"), "x").unwrap();
        }
        // One case also has a back image; the other doesn't, which is exactly
        // what the optional role is for.
        std::fs::write(d.join("batch_a/june/case_1/scan_back.jpg"), "x").unwrap();

        let fake = Fake::new(&[(
            "up",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("up", &[])];
        let flow = parse_flow(
            "FOR CASE IN FOLDERS \".\" MATCH \"**\" WITH front=\"*_front.jpg\", back=\"*_back.jpg\"?\n    REPORT REQUEST up\n    REPORT (CASE)\n    REPORT \"{{front}}\" AS Front\n    REPORT \"{{back}}\" AS Back\nEND\n",
        )
        .unwrap();
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: Some(d.clone()),
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);
        assert_eq!(res.rows.len(), 2, "one row per case folder: {:?}", res.rows);
        // Sorted by full path, so `batch_a/june/case_1` comes first.
        assert!(
            res.rows[0]
                .cells
                .get("Front")
                .unwrap()
                .ends_with("scan_front.jpg")
        );
        assert!(
            res.rows[0]
                .cells
                .get("Back")
                .unwrap()
                .ends_with("scan_back.jpg")
        );
        // The case with no back image still produced a row, with an empty cell.
        assert_eq!(res.rows[1].cells.get("Back").unwrap(), "");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A *flat* `FOLDERS` walk enumerates a known set, so a member missing a
    /// required role is still a loud failure rather than a quiet omission.
    #[test]
    fn flat_folders_loop_still_fails_on_a_missing_required_role() {
        let d = tmpdir("folders_flat");
        std::fs::create_dir_all(d.join("case_1")).unwrap();
        let fake = Fake::new(&[]);
        let entries: [HurlEntry; 0] = [];
        let flow = parse_flow(
            "FOR CASE IN FOLDERS \".\" WITH front=\"*_front.jpg\"\n    REPORT (CASE)\nEND\n",
        )
        .unwrap();
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: Some(d.clone()),
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);
        assert!(res.rows.is_empty());
        assert!(
            res.errors.iter().any(|e| e.contains("front")),
            "{:?}",
            res.errors
        );
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn nested_loops_produce_cartesian_product() {
        let fake = Fake::new(&[]);
        let res = run(
            "LIST A=[\"a1\",\"a2\"]\nLIST B=[\"b1\",\"b2\",\"b3\"]\nFOR X IN A\n    FOR Y IN B\n        REPORT (X, Y)\n    END\nEND\n",
            &[],
            &[],
            &[],
            &fake,
        );
        assert_eq!(res.rows.len(), 6, "2 x 3 = 6 rows");
        assert_eq!(res.rows[0].key, vec!["a1".to_string(), "b1".to_string()]);
        assert_eq!(res.rows[5].key, vec!["a2".to_string(), "b3".to_string()]);
    }

    #[test]
    fn arity_mismatch_is_recorded() {
        let fake = Fake::new(&[]);
        let res = run(
            "LIST DOCS=[(\"f1\",\"b1\")]\nFOR (A, B, C) IN DOCS\n    REPORT (A)\nEND\n",
            &[],
            &[],
            &[],
            &fake,
        );
        assert!(res.errors.iter().any(|e| e.contains("binds 3")));
    }

    #[test]
    fn envs_roles_merge_baseline_into_candidate_rows() {
        // A BASELINE/COMPARISON ENVS run collapses to one row per comparison
        // env: the baseline (`prod`) is consumed as the reference and each
        // candidate carries a `Result` (here `OK` — the empty responses match).
        let fake = Fake::new(&[(
            "send",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("send", &[])];
        let res = run(
            "FOR TARGET IN ENVS BASELINE(\"prod\"), COMPARISON(\"stg1\", \"stg2\")\n    REPORT REQUEST send\n    REPORT (TARGET)\nEND\n",
            &entries,
            &[],
            &[("prod", &[]), ("stg1", &[]), ("stg2", &[])],
            &fake,
        );
        let targets: Vec<_> = res.rows.iter().filter_map(|r| r.target.clone()).collect();
        assert_eq!(
            targets,
            vec!["stg1", "stg2"],
            "baseline consumed; candidates remain"
        );
        assert!(
            res.rows
                .iter()
                .all(|r| r.cells.get(crate::report::compare::RESULT_COLUMN)
                    == Some(&crate::report::compare::MATCH.to_string()))
        );
        // All three envs still executed (baseline runs first, as the reference).
        assert_eq!(fake.call_count(), 3);
    }

    #[test]
    fn comparison_diffs_reported_field_across_envs() {
        // A per-env runner whose response echoes an env variable, so the reported
        // `overall` field genuinely differs between baseline and candidate.
        struct EchoEnv;
        impl EntryRunner for EchoEnv {
            fn run(&self, base: &HurlEntry, vars: &HashMap<String, String>) -> RunOutput {
                let v = vars.get("VERDICT").cloned().unwrap_or_default();
                let body = format!("{{\"overall\":\"{v}\"}}");
                RunOutput {
                    generated: Default::default(),
                    entries: vec![EntryOutcome {
                        entry_index: 0,
                        superseded: false,
                        method: base.method.clone(),
                        url: base.url.clone(),
                        status: 200,
                        status_text: String::new(),
                        headers: Vec::new(),
                        body: body.clone(),
                        raw_body: body,
                        asserts: Vec::new(),
                        captures: Vec::new(),
                        duration_ms: 0,
                        setup_ms: 0,
                        wait_ms: 0,
                        download_ms: 0,
                        ok: true,
                        error: None,
                    }],
                    error: None,
                }
            }
        }
        let entries = [entry("proc", &[])];
        let flow = parse_flow(
            "FOR TARGET IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n    FOR FILE IN [\"a\", \"b\"]\n        REPORT REQUEST proc WITH\n            overall: jsonpath \"$.overall\"\n        END\n    END\nEND\n",
        )
        .unwrap();
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: [
                (
                    "prod".to_string(),
                    [("VERDICT".to_string(), "CLEAR".to_string())]
                        .into_iter()
                        .collect(),
                ),
                (
                    "staging".to_string(),
                    [("VERDICT".to_string(), "REVIEW".to_string())]
                        .into_iter()
                        .collect(),
                ),
            ]
            .into_iter()
            .collect(),
            root: None,
            runner: &EchoEnv,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);

        // One candidate row per file (baseline consumed), showing candidate
        // values and the field-level diff.
        assert_eq!(res.rows.len(), 2);
        for r in &res.rows {
            assert_eq!(r.target.as_deref(), Some("staging"));
            assert_eq!(r.cells.get("proc.overall"), Some(&"REVIEW".to_string()));
            let result_cell = r
                .cells
                .get(crate::report::compare::RESULT_COLUMN)
                .expect("Result column");
            // Parse the JSON to verify structure.
            let parsed: serde_json::Value = serde_json::from_str(result_cell).expect("valid JSON");
            let obj = parsed.as_object().expect("object");
            assert!(obj.contains_key("prod (baseline)"));
            assert!(obj.contains_key("staging"));
            assert_eq!(obj["prod (baseline)"]["overall"], "CLEAR");
            assert_eq!(obj["staging"]["overall"], "REVIEW");
        }
        assert_eq!(
            res.column_order.first(),
            Some(&crate::report::compare::RESULT_COLUMN.to_string())
        );
    }

    #[test]
    fn baseline_directive_diffs_run_against_saved_snapshot() {
        use crate::report::baseline::Baseline;
        use crate::report::compare::RESULT_COLUMN;

        // A per-run runner whose reported `overall` field comes from a variable,
        // so we can save a first run as a snapshot then re-run with a different
        // value and see the `# baseline:` directive produce a `Result` diff.
        struct Echo;
        impl EntryRunner for Echo {
            fn run(&self, base: &HurlEntry, vars: &HashMap<String, String>) -> RunOutput {
                let v = vars.get("VERDICT").cloned().unwrap_or_default();
                let body = format!("{{\"overall\":\"{v}\"}}");
                RunOutput {
                    generated: Default::default(),
                    entries: vec![EntryOutcome {
                        entry_index: 0,
                        superseded: false,
                        method: base.method.clone(),
                        url: base.url.clone(),
                        status: 200,
                        status_text: String::new(),
                        headers: Vec::new(),
                        body: body.clone(),
                        raw_body: body,
                        asserts: Vec::new(),
                        captures: Vec::new(),
                        duration_ms: 0,
                        setup_ms: 0,
                        wait_ms: 0,
                        download_ms: 0,
                        ok: true,
                        error: None,
                    }],
                    error: None,
                }
            }
        }

        let dir = tmpdir("baseline");
        let entries = [entry("proc", &[])];
        let flow_src = "FOR FILE IN [\"a\", \"b\"]\n    REPORT REQUEST proc WITH\n        overall: jsonpath \"$.overall\"\n    END\nEND\n";
        let flow = parse_flow(flow_src).unwrap();

        // First run (VERDICT=CLEAR) → save as a `.baseline` snapshot.
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: [("VERDICT".to_string(), "CLEAR".to_string())]
                .into_iter()
                .collect(),
            named_envs: Default::default(),
            root: Some(dir.clone()),
            runner: &Echo,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let first = run_flow(&flow, &ctx);
        let snap_path = dir.join("proc.baseline");
        Baseline::from_result(&first).save(&snap_path).unwrap();

        // Second run (VERDICT=REVIEW) with a `# baseline:` directive pointing at
        // the snapshot — file "a" matches the key, "b" diffs the field.
        let flow2 = parse_flow(&format!("# baseline: proc.baseline\n{flow_src}")).unwrap();
        let ctx2 = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: [("VERDICT".to_string(), "REVIEW".to_string())]
                .into_iter()
                .collect(),
            named_envs: Default::default(),
            root: Some(dir.clone()),
            runner: &Echo,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let second = run_flow(&flow2, &ctx2);

        assert_eq!(
            second.column_order.first(),
            Some(&RESULT_COLUMN.to_string()),
            "Result column surfaced"
        );
        assert_eq!(second.rows.len(), 2);
        for r in &second.rows {
            let result_cell = r.cells.get(RESULT_COLUMN).expect("Result column");
            // Parse the JSON to verify structure.
            let parsed: serde_json::Value = serde_json::from_str(result_cell).expect("valid JSON");
            let obj = parsed.as_object().expect("object");
            assert!(obj.contains_key("baseline (baseline)"));
            assert!(obj.contains_key("comparison"));
            assert_eq!(
                obj["baseline (baseline)"]["overall"], "CLEAR",
                "every row differs from its snapshot sibling"
            );
            assert_eq!(
                obj["comparison"]["overall"], "REVIEW",
                "every row differs from its snapshot sibling"
            );
        }
        assert!(second.errors.is_empty(), "no baseline load error");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn envs_baseline_file_diffs_live_comparison_against_a_snapshot() {
        use crate::report::baseline::Baseline;
        use crate::report::compare::RESULT_COLUMN;

        // A per-run runner whose reported `overall` field comes from a variable,
        // so a snapshot saved with one value diffs against a live env carrying
        // another.
        struct Echo;
        impl EntryRunner for Echo {
            fn run(&self, base: &HurlEntry, vars: &HashMap<String, String>) -> RunOutput {
                let v = vars.get("VERDICT").cloned().unwrap_or_default();
                let body = format!("{{\"overall\":\"{v}\"}}");
                RunOutput {
                    generated: Default::default(),
                    entries: vec![EntryOutcome {
                        entry_index: 0,
                        superseded: false,
                        method: base.method.clone(),
                        url: base.url.clone(),
                        status: 200,
                        status_text: String::new(),
                        headers: Vec::new(),
                        body: body.clone(),
                        raw_body: body,
                        asserts: Vec::new(),
                        captures: Vec::new(),
                        duration_ms: 0,
                        setup_ms: 0,
                        wait_ms: 0,
                        download_ms: 0,
                        ok: true,
                        error: None,
                    }],
                    error: None,
                }
            }
        }

        let dir = tmpdir("envs_baseline_file");
        let entries = [entry("proc", &[])];
        let body_src = "FOR FILE IN [\"a\", \"b\"]\n    REPORT REQUEST proc WITH\n        overall: jsonpath \"$.overall\"\n    END\nEND\n";

        // Produce the baseline snapshot from a plain (no-ENVS) run with
        // VERDICT=CLEAR — its row keys (["a"], ["b"]) match the comparison run.
        let base_flow = parse_flow(body_src).unwrap();
        let base_ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: [("VERDICT".to_string(), "CLEAR".to_string())]
                .into_iter()
                .collect(),
            named_envs: Default::default(),
            root: Some(dir.clone()),
            runner: &Echo,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let first = run_flow(&base_flow, &base_ctx);
        let snap_path = dir.join("prod.baseline");
        Baseline::from_result(&first).save(&snap_path).unwrap();

        // Now compare a live `staging` env (VERDICT=REVIEW) against the snapshot
        // reused as the baseline role — no baseline env is run.
        let cmp_src = format!(
            "FOR TARGET IN ENVS BASELINE(FILE(\"prod.baseline\")), COMPARISON(\"staging\")\n{body_src}END\n"
        );
        let cmp_flow = parse_flow(&cmp_src).unwrap();
        let cmp_ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: [(
                "staging".to_string(),
                [("VERDICT".to_string(), "REVIEW".to_string())]
                    .into_iter()
                    .collect(),
            )]
            .into_iter()
            .collect(),
            root: Some(dir.clone()),
            runner: &Echo,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let cmp = run_flow(&cmp_flow, &cmp_ctx);

        assert!(
            cmp.errors.is_empty(),
            "snapshot loaded cleanly: {:?}",
            cmp.errors
        );
        assert_eq!(
            cmp.column_order.first(),
            Some(&RESULT_COLUMN.to_string()),
            "Result column surfaced"
        );
        // One candidate row per key (a, b); each diffs staging against the file.
        assert_eq!(cmp.rows.len(), 2);
        for r in &cmp.rows {
            let cell = r.cells.get(RESULT_COLUMN).expect("Result column");
            let parsed: serde_json::Value = serde_json::from_str(cell).expect("valid JSON");
            let obj = parsed.as_object().expect("object");
            // The baseline entry is keyed by the snapshot path, not an env name.
            assert!(obj.contains_key("prod.baseline (baseline)"));
            assert!(obj.contains_key("staging"));
            assert_eq!(obj["prod.baseline (baseline)"]["overall"], "CLEAR");
            assert_eq!(obj["staging"]["overall"], "REVIEW");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn envs_baseline_file_reports_a_missing_snapshot() {
        // A `FILE(…)` role pointing at a missing snapshot is a non-fatal run
        // error (the live comparison rows are still produced).
        let fake = Fake::new(&[(
            "proc",
            Canned {
                status: 200,
                raw_body: "{\"overall\":\"REVIEW\"}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("proc", &[])];
        let res = run(
            "FOR TARGET IN ENVS BASELINE(FILE(\"nope.baseline\")), COMPARISON(\"staging\")\n    REPORT REQUEST proc WITH\n        overall: jsonpath \"$.overall\"\n    END\nEND\n",
            &entries,
            &[],
            &[("staging", &[])],
            &fake,
        );
        assert!(
            res.errors.iter().any(|e| e.contains("nope.baseline")),
            "missing snapshot surfaced as an error: {:?}",
            res.errors
        );
    }

    #[test]
    fn baseline_directive_matches_when_unchanged() {
        use crate::report::baseline::Baseline;
        use crate::report::compare::{MATCH, RESULT_COLUMN};

        let dir = tmpdir("baseline_match");
        let fake = Fake::new(&[(
            "proc",
            Canned {
                status: 200,
                raw_body: "{\"overall\":\"CLEAR\"}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("proc", &[])];
        let flow_src = "FOR FILE IN [\"a\"]\n    REPORT REQUEST proc WITH\n        overall: jsonpath \"$.overall\"\n    END\nEND\n";

        let flow = parse_flow(flow_src).unwrap();
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: Some(dir.clone()),
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let first = run_flow(&flow, &ctx);
        let snap_path = dir.join("proc.baseline");
        Baseline::from_result(&first).save(&snap_path).unwrap();

        let flow2 = parse_flow(&format!("# baseline: proc.baseline\n{flow_src}")).unwrap();
        let second = run_flow(&flow2, &ctx);
        assert_eq!(second.rows.len(), 1);
        assert_eq!(
            second.rows[0].cells.get(RESULT_COLUMN),
            Some(&MATCH.to_string())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn baseline_directive_missing_file_is_a_run_error() {
        let fake = Fake::new(&[(
            "proc",
            Canned {
                status: 200,
                raw_body: "{}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("proc", &[])];
        let flow = parse_flow("# baseline: nope.baseline\nREPORT REQUEST proc\n").unwrap();
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: Some(std::env::temp_dir()),
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);
        assert_eq!(res.rows.len(), 1, "rows still produced");
        assert!(
            res.errors.iter().any(|e| e.starts_with("baseline ")),
            "missing snapshot recorded as a run error: {:?}",
            res.errors
        );
    }

    #[test]
    fn parallel_loop_matches_sequential_output() {
        // The same flow with and without `PARALLEL` must produce byte-identical
        // ordered rows — parallelism only changes *when* work happens.
        let canned = [(
            "up",
            Canned {
                status: 200,
                raw_body: "{}".into(),
                ..Default::default()
            },
        )];
        let entries = [entry("up", &[])];
        let body = "FOR X IN [\"a\",\"b\",\"c\",\"d\",\"e\"]\n    REPORT REQUEST up\n    REPORT (X)\nEND\n";

        let seq = Fake::new(&canned);
        let seq_res = run(body, &entries, &[], &[], &seq);
        let par = Fake::new(&canned);
        let par_res = run(&format!("PARALLEL {body}"), &entries, &[], &[], &par);

        let seq_x: Vec<_> = seq_res
            .rows
            .iter()
            .map(|r| r.cells.get("X").cloned())
            .collect();
        let par_x: Vec<_> = par_res
            .rows
            .iter()
            .map(|r| r.cells.get("X").cloned())
            .collect();
        assert_eq!(seq_x, par_x, "parallel output order matches sequential");
        assert_eq!(
            par_x,
            vec![
                Some("a".into()),
                Some("b".into()),
                Some("c".into()),
                Some("d".into()),
                Some("e".into())
            ]
        );
        assert_eq!(par_res.column_order, seq_res.column_order);
    }

    #[test]
    fn parallel_loop_actually_runs_concurrently() {
        // With a per-call delay, a `PARALLEL(4)` loop over 4 items must overlap;
        // the same flow run sequentially must never overlap.
        let canned = [(
            "up",
            Canned {
                status: 200,
                ..Default::default()
            },
        )];
        let entries = [entry("up", &[])];
        let body = "FOR X IN [\"a\",\"b\",\"c\",\"d\"]\n    REPORT REQUEST up\nEND\n";

        let par = Fake::new(&canned).with_delay(40);
        run(&format!("PARALLEL(4) {body}"), &entries, &[], &[], &par);
        assert!(par.peak_concurrency() >= 2, "parallel loop overlaps calls");

        let seq = Fake::new(&canned).with_delay(40);
        run(body, &entries, &[], &[], &seq);
        assert_eq!(seq.peak_concurrency(), 1, "sequential loop never overlaps");
    }

    #[test]
    fn parallel_degree_caps_concurrency() {
        // `PARALLEL(2)` over 6 slow items must never exceed two concurrent runs.
        let canned = [(
            "up",
            Canned {
                status: 200,
                ..Default::default()
            },
        )];
        let entries = [entry("up", &[])];
        let fake = Fake::new(&canned).with_delay(20);
        let res = run(
            "PARALLEL(2) FOR X IN [\"a\",\"b\",\"c\",\"d\",\"e\",\"f\"]\n    REPORT REQUEST up\n    REPORT (X)\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert_eq!(res.rows.len(), 6);
        assert!(
            fake.peak_concurrency() <= 2,
            "degree caps concurrency at 2, saw {}",
            fake.peak_concurrency()
        );
    }

    #[test]
    fn loop_captures_do_not_leak_to_continuation() {
        // A capture made inside a loop iteration must not be visible to a request
        // that runs after the loop (iterations are isolated snapshots).
        let fake = Fake::new(&[
            (
                "inside",
                Canned {
                    status: 200,
                    captures: vec![("secret".into(), "leaked".into())],
                    ..Default::default()
                },
            ),
            (
                "after",
                Canned {
                    status: 200,
                    ..Default::default()
                },
            ),
        ]);
        let entries = [entry("inside", &[]), entry("after", &[])];
        run(
            "FOR X IN [\"a\"]\n    REQUEST inside\nEND\nREQUEST after\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(
            !fake.call_vars("after").contains_key("secret"),
            "loop captures must not leak past END"
        );
    }

    #[test]
    fn parallel_envs_loop_preserves_role_order() {
        // `PARALLEL` on an ENVS comparison still merges deterministically:
        // the baseline is consumed and the candidates stay in clause order.
        let fake = Fake::new(&[(
            "send",
            Canned {
                status: 200,
                ..Default::default()
            },
        )])
        .with_delay(20);
        let entries = [entry("send", &[])];
        let res = run(
            "PARALLEL FOR TARGET IN ENVS BASELINE(\"prod\"), COMPARISON(\"stg1\", \"stg2\")\n    REPORT REQUEST send\n    REPORT (TARGET)\nEND\n",
            &entries,
            &[],
            &[("prod", &[]), ("stg1", &[]), ("stg2", &[])],
            &fake,
        );
        let targets: Vec<_> = res.rows.iter().filter_map(|r| r.target.clone()).collect();
        assert_eq!(targets, vec!["stg1", "stg2"]);
        assert!(
            fake.peak_concurrency() >= 2,
            "ENVS loop runs envs concurrently"
        );
    }

    #[test]
    fn with_fields_suppress_intrinsics_by_default() {
        // has_declared=true (has both a [Reports] field and a WITH field), so
        // intrinsics are suppressed.  Both declared fields are emitted.
        let fake = Fake::new(&[(
            "svc",
            Canned {
                status: 200,
                raw_body: "{\"score\":42}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("svc", &[("score", "jsonpath \"$.score\"")])];
        let res = run(
            "REPORT REQUEST svc WITH\n    extra: jsonpath \"$.score\"\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        // The WITH field and the [Reports] field are both present.
        assert_eq!(cells.get("svc.extra"), Some(&"42".to_string()));
        assert_eq!(cells.get("svc.score"), Some(&"42".to_string()));
        // Intrinsics are suppressed because has_declared=true.
        assert_eq!(
            cells.get("svc.HttpStatus"),
            None,
            "intrinsics suppressed by WITH"
        );
        assert_eq!(cells.get("svc.Time"), None);
        assert_eq!(cells.get("svc.Response"), None);
    }

    #[test]
    fn reports_only_request_suppresses_intrinsics() {
        // Under the new union model, a request with [Reports] fields (but no
        // WITH) is no longer asymmetric: has_declared=true because base.reports
        // is non-empty, so intrinsics are suppressed just like a WITH request.
        // Use SHOW(HttpStatus) to bring a specific intrinsic back.
        let fake = Fake::new(&[(
            "svc",
            Canned {
                status: 200,
                raw_body: "{\"score\":42}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("svc", &[("score", "jsonpath \"$.score\"")])];
        let res = run("REPORT REQUEST svc\n", &entries, &[], &[], &fake);
        let cells = &res.rows[0].cells;
        // Intrinsics are suppressed — no more asymmetry between [Reports]-only
        // and WITH requests.
        assert_eq!(
            cells.get("svc.HttpStatus"),
            None,
            "intrinsics suppressed by [Reports] fields"
        );
        // The [Reports] field is still present.
        assert_eq!(cells.get("svc.score"), Some(&"42".to_string()));
    }

    #[test]
    fn show_readds_intrinsic_on_reports_only_request() {
        // SHOW is additive: naming an intrinsic on a [Reports]-only request
        // (has_declared=true) force-includes it back.  Other intrinsics stay
        // suppressed.
        let fake = Fake::new(&[(
            "svc",
            Canned {
                status: 200,
                raw_body: "{\"score\":42}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("svc", &[("score", "jsonpath \"$.score\"")])];
        let res = run(
            "REPORT REQUEST svc SHOW(HttpStatus)\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        // HttpStatus is in SHOW → kept; score is a [Reports] field → always kept.
        assert_eq!(cells.get("svc.HttpStatus"), Some(&"200".to_string()));
        assert_eq!(cells.get("svc.score"), Some(&"42".to_string()));
        // Other intrinsics not in SHOW are absent.
        assert_eq!(cells.get("svc.Time"), None);
        assert_eq!(cells.get("svc.Response"), None);
        // Intrinsics (in SHOW) precede [Reports] fields in the column order.
        assert_eq!(res.column_order, vec!["svc.HttpStatus", "svc.score"]);
    }

    #[test]
    fn show_readds_intrinsic_alongside_with_field() {
        // SHOW is additive alongside WITH: naming an intrinsic re-adds it while
        // the WITH field is always present.  Other intrinsics stay suppressed.
        let fake = Fake::new(&[(
            "svc",
            Canned {
                status: 200,
                raw_body: "{\"score\":42}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("svc", &[])];
        let res = run(
            "REPORT REQUEST svc SHOW(HttpStatus, extra) WITH\n    extra: jsonpath \"$.score\"\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        // HttpStatus is in SHOW → kept; extra is a WITH field → always kept.
        assert_eq!(
            cells.get("svc.HttpStatus"),
            Some(&"200".to_string()),
            "SHOW re-added intrinsic"
        );
        assert_eq!(cells.get("svc.extra"), Some(&"42".to_string()));
        // Other intrinsics not in SHOW are absent.
        assert_eq!(cells.get("svc.Response"), None);
        // Intrinsics (in SHOW) precede WITH fields in the column order.
        assert_eq!(res.column_order, vec!["svc.HttpStatus", "svc.extra"]);
    }

    #[test]
    fn with_field_query_can_alias_an_intrinsic() {
        // An intrinsic name used as a WITH-field query aliases that intrinsic
        // under the field's (possibly multi-word) column name; the original
        // intrinsic column stays suppressed.
        let fake = Fake::new(&[(
            "svc",
            Canned {
                status: 201,
                duration_ms: 137,
                ..Default::default()
            },
        )]);
        let entries = [entry("svc", &[])];
        let res = run(
            "REPORT REQUEST svc WITH\n    Status: HttpStatus\n    \"Response Time\": Time\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("svc.Status"), Some(&"201".to_string()));
        assert_eq!(cells.get("svc.Response Time"), Some(&"137".to_string()));
        // The raw intrinsics were aliased away, not duplicated.
        assert_eq!(cells.get("svc.HttpStatus"), None);
        assert_eq!(cells.get("svc.Time"), None);
    }

    #[test]
    fn with_field_statistics_flow_into_summary_rows() {
        // STATISTICS on a WITH field attaches to that field's column and yields
        // a summary footer, exactly as a `columns:` STATISTICS clause would.
        let fake = Fake::new(&[(
            "svc",
            Canned {
                status: 200,
                duration_ms: 100,
                ..Default::default()
            },
        )]);
        let entries = [entry("svc", &[])];
        let res = run(
            "FOR X IN [1, 2, 3]\n    REPORT REQUEST svc WITH\n        Elapsed: Time STATISTICS(MEAN)\n    END\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        // The stat is registered against the field's output column.
        assert_eq!(
            res.column_stats.get("svc.Elapsed"),
            Some(&vec![StatKind::Mean])
        );
        let cols = res.resolved_columns(&crate::report::flow::Header::default());
        let summary = res.summary_rows(&cols);
        // One Mean row; the mean of three identical 100ms values is 100.
        assert_eq!(summary.len(), 1);
        let idx = cols
            .iter()
            .position(|c| c.header == "svc.Elapsed")
            .expect("Elapsed column present");
        assert_eq!(summary[0].text_cell(idx), "100");
    }

    /// A live comparison run streams the *uncollapsed* rows — one per side —
    /// into its grid. The footer drawn under that grid must measure what the
    /// finished report will, not the baseline and the candidate averaged
    /// together.
    #[test]
    fn live_comparison_statistics_match_the_finished_report() {
        let entries = [graph_entry("r", &[], &[])];
        let fake = Fake::new(&[]);
        let flow = parse_flow(
            "FOR X IN [1, 2]\n\
             \x20 FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n\
             \x20   REPORT \"{{n}}{{X}}\" AS \"proc.n\" STATISTICS(MEAN, COUNT)\n\
             \x20 END\n\
             END\n",
        )
        .unwrap();
        let named_envs: crate::report::environments::Environments =
            [("prod", "1"), ("staging", "3")]
                .into_iter()
                .map(|(e, n)| {
                    (
                        e.to_string(),
                        [("n".to_string(), n.to_string())].into_iter().collect(),
                    )
                })
                .collect();
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs,
            root: None,
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let stats = |res: &ReportResult| {
            let cols = res.resolved_columns(&crate::report::flow::Header::default());
            let ci = cols.iter().position(|c| c.header == "proc.n").unwrap();
            res.summary_rows(&cols)
                .iter()
                .map(|r| (r.label.clone(), r.text_cell(ci)))
                .collect::<Vec<_>>()
        };

        let mut live = run_flow_raw(&flow, &ctx);
        assert!(live.errors.is_empty(), "{:?}", live.errors);
        assert_eq!(live.rows.len(), 4, "both sides stream: {:?}", live.rows);
        let streamed = stats(&live);
        let mut finished = live.clone();
        finalize(&mut finished, &flow, &ctx);
        assert_eq!(finished.rows.len(), 2);

        // Staging's 31 and 32, not prod's 11 and 12 averaged in.
        assert_eq!(
            streamed,
            vec![
                ("Count".to_string(), "2".to_string()),
                ("Mean".to_string(), "31.5".to_string())
            ]
        );
        assert_eq!(streamed, stats(&finished));

        // Mid-run: a baseline that has landed stays out of the figure while
        // its candidate is still on the way.
        let staging_second = live
            .rows
            .iter()
            .position(|r| r.cells.get("proc.n").map(String::as_str) == Some("32"))
            .unwrap();
        live.pending.insert(staging_second);
        assert_eq!(
            stats(&live),
            vec![
                ("Count".to_string(), "1".to_string()),
                ("Mean".to_string(), "31".to_string())
            ]
        );
    }

    /// The other half of the same footer: a finished comparison carries the
    /// baseline's values in a `baseline.proc.n` column and states their
    /// statistics under it, but the live grid is uncollapsed and has no such
    /// column — so without re-keying them the reader sees only the candidate's
    /// mean until the very last row lands.
    #[test]
    fn the_baseline_half_of_the_statistics_is_readable_mid_run() {
        let entries = [graph_entry("r", &[], &[])];
        let fake = Fake::new(&[]);
        let flow = parse_flow(
            "FOR X IN [1, 2]\n\
             \x20 FOR T IN ENVS BASELINE(\"prod\") SHOW(n STATISTICS(MEAN)), COMPARISON(\"staging\")\n\
             \x20   REPORT \"{{n}}{{X}}\" AS \"proc.n\" STATISTICS(MEAN)\n\
             \x20 END\n\
             END\n",
        )
        .unwrap();
        let ctx = ctx_over(
            &entries,
            &[("prod", &[("n", "1")][..]), ("staging", &[("n", "3")][..])],
            &fake,
        );
        let live = run_flow_raw(&flow, &ctx);
        assert!(live.errors.is_empty(), "{:?}", live.errors);

        let live_columns = live.resolved_columns(&flow.header);
        let ci = live_columns
            .iter()
            .position(|c| c.header == "proc.n")
            .unwrap();
        // The live grid's own footer: the candidates' 31 and 32.
        assert_eq!(
            live.summary_rows(&live_columns)
                .iter()
                .map(|r| (r.label.clone(), r.text_cell(ci)))
                .collect::<Vec<_>>(),
            vec![("Mean".to_string(), "31.5".to_string())]
        );

        let projected = project_live(&live, &flow, &Default::default(), None);
        let projected_columns = projected.resolved_columns(&flow.header);
        let extra = projected.baseline_summary_rows(&projected_columns, &live_columns);
        // Prod's 11 and 12, under the column they are being compared against.
        assert_eq!(
            extra
                .iter()
                .map(|r| (r.label.clone(), r.text_cell(ci)))
                .collect::<Vec<_>>(),
            vec![("Mean (baseline)".to_string(), "11.5".to_string())]
        );
    }

    /// A `RunContext` over `fake` with the given named environments — for the
    /// tests that need two runs of one flow against different runners.
    fn ctx_over<'a>(
        entries: &'a [HurlEntry],
        envs: &[(&str, &[(&str, &str)])],
        fake: &'a Fake,
    ) -> RunContext<'a> {
        RunContext {
            entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: envs
                .iter()
                .map(|(name, kvs)| {
                    (
                        name.to_string(),
                        kvs.iter()
                            .map(|(k, v)| (k.to_string(), v.to_string()))
                            .collect(),
                    )
                })
                .collect(),
            root: None,
            runner: fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        }
    }

    /// Re-running one row of a plain loop sends that iteration's requests and
    /// no others, and its fresh answer replaces the old one in place.
    #[test]
    fn rerunning_a_row_runs_only_its_iteration_and_replaces_it() {
        let entries = [entry("svc", &[])];
        let flow =
            parse_flow("FOR X IN [\"a\", \"b\", \"c\"]\n    REPORT REQUEST svc AS proc\nEND\n")
                .unwrap();
        let flaky = Fake::new(&[(
            "svc",
            Canned {
                status: 503,
                ..Default::default()
            },
        )]);
        let mut result = run_flow(&flow, &ctx_over(&entries, &[], &flaky));
        let status = |res: &ReportResult, r: usize| res.rows[r].cells["proc.HttpStatus"].clone();
        assert_eq!(status(&result, 1), "503");

        let healthy = Fake::new(&[(
            "svc",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let path = result.rows[1].path.clone();
        let fresh =
            crate::report::rerun::rerun_rows(&flow, &ctx_over(&entries, &[], &healthy), &[path]);
        assert_eq!(healthy.call_order(), vec!["svc".to_string()]);
        assert_eq!(
            healthy.call_vars("svc").get("X").map(String::as_str),
            Some("b")
        );

        let replaced = crate::report::rerun::splice(&mut result, &fresh, &[1]);
        assert_eq!(replaced, vec![1]);
        assert_eq!(status(&result, 0), "503");
        assert_eq!(status(&result, 1), "200");
        assert_eq!(status(&result, 2), "503");
    }

    /// A comparison row is a collapse of both sides, so re-running it runs the
    /// baseline and the candidate again — and the errors either side raised
    /// the first time leave the run's list, while the other row's stay.
    #[test]
    fn rerunning_a_comparison_row_reruns_both_sides_and_clears_their_errors() {
        let entries = [graph_entry("r", &[], &[])];
        let src = "FOR X IN [1, 2]\n\
                   \x20 FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n\
                   \x20   REPORT REQUEST r AS proc SHOW(HttpStatus)\n\
                   \x20 END\n\
                   END\n";
        let flow = parse_flow(src).unwrap();
        let envs: [(&str, &[(&str, &str)]); 2] = [("prod", &[]), ("staging", &[])];
        let flaky = Fake::new(&[(
            "r",
            Canned {
                error: Some("connection reset".into()),
                ..Default::default()
            },
        )]);
        let mut result = run_flow(&flow, &ctx_over(&entries, &envs, &flaky));
        assert_eq!(result.rows.len(), 2);
        assert_eq!(result.errors.len(), 4, "{:?}", result.errors);
        assert!(result.baseline_errors.contains_key(&1));

        let healthy = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let path = result.rows[1].path.clone();
        let fresh =
            crate::report::rerun::rerun_rows(&flow, &ctx_over(&entries, &envs, &healthy), &[path]);
        assert_eq!(healthy.call_order().len(), 2, "baseline and candidate");
        for (_, vars) in healthy.calls.lock().unwrap().iter() {
            assert_eq!(vars.get("X").map(String::as_str), Some("2"));
        }

        crate::report::rerun::splice(&mut result, &fresh, &[1]);
        assert!(
            result.rows[1].errors.is_empty(),
            "{:?}",
            result.rows[1].errors
        );
        assert!(!result.baseline_errors.contains_key(&1));
        assert_eq!(
            result.rows[1]
                .cells
                .get(crate::report::compare::RESULT_COLUMN)
                .map(String::as_str),
            Some(crate::report::compare::MATCH)
        );
        assert_eq!(
            result.errors.len(),
            2,
            "row 0's two remain: {:?}",
            result.errors
        );
        assert!(!result.rows[0].errors.is_empty());
    }

    /// A pending row shows what is settled before its requests are sent — a
    /// column built from loop variables and assignments — and a placeholder
    /// for anything a response feeds, however indirectly.
    #[test]
    fn a_pending_row_shows_the_columns_the_flow_settles_before_sending() {
        let svc = HurlEntry {
            captures: vec![("token".into(), "jsonpath \"$.t\"".into())],
            ..entry("svc", &[])
        };
        let entries = [svc];
        let flow = parse_flow(
            "FOR FILE IN [\"a.jpg\", \"b.jpg\"]\n\
             \x20   DIR = \"docs\"\n\
             \x20   TOK = \"{{token}}\"\n\
             \x20   REPORT FILE AS Document\n\
             \x20   REPORT \"{{DIR}}/{{FILE}}\" AS Path\n\
             \x20   REPORT REQUEST svc\n\
             \x20   REPORT TOK AS Copied\n\
             \x20   REPORT \"{{token}}\" AS Token\n\
             \x20   REPORT \"{{$uuid}}\" AS Id\n\
             END\n",
        )
        .unwrap();
        let fake = Fake::new(&[]);
        let ctx = ctx_over(&entries, &[], &fake);
        let mut skeleton = {
            let dry = RunContext {
                runner: &DryRunner,
                ..ctx
            };
            run_flow_raw(&flow, &dry)
        };
        let planned: std::collections::BTreeSet<&str> = skeleton
            .planned_columns
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(planned, ["Document", "Path"].into_iter().collect());

        skeleton.pending = (0..skeleton.rows.len()).collect();
        let cols = skeleton.resolved_columns(&crate::report::flow::Header::default());
        let shown = |header: &str| {
            let col = cols.iter().find(|c| c.header == header).unwrap();
            skeleton.display_cell(1, col, false)
        };
        assert_eq!(shown("Document"), "b.jpg");
        assert_eq!(shown("Path"), "docs/b.jpg");
        let placeholder = crate::report::model::PENDING_CELL_MARKER;
        assert_eq!(shown("Copied"), placeholder);
        assert_eq!(shown("Token"), placeholder);
        assert_eq!(shown("Id"), placeholder);
        assert_eq!(shown("svc.HttpStatus"), placeholder);
    }

    /// A re-run queued from the live grid lands on the finished report's row:
    /// a comparison row by its own path, a baseline row on the comparison row
    /// it was folded into.
    #[test]
    fn queued_live_rows_map_onto_the_finished_report() {
        use crate::report::rerun::{RowRef, rows_after_finalize};
        let entries = [graph_entry("r", &[], &[])];
        let flow = parse_flow(
            "FOR X IN [1, 2]\n\
             \x20 FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n\
             \x20   REPORT REQUEST r AS proc SHOW(HttpStatus)\n\
             \x20 END\n\
             END\n",
        )
        .unwrap();
        let envs: [(&str, &[(&str, &str)]); 2] = [("prod", &[]), ("staging", &[])];
        let fake = Fake::new(&[]);
        let ctx = ctx_over(&entries, &envs, &fake);
        let live = run_flow_raw(&flow, &ctx);
        let side = |x: &str, role: RowRole| {
            live.rows
                .iter()
                .find(|r| r.role == role && r.vars.get("X").map(String::as_str) == Some(x))
                .map(RowRef::of)
                .unwrap()
        };
        let queued = [side("2", RowRole::Baseline), side("1", RowRole::Candidate)];
        let mut finished = live.clone();
        finalize(&mut finished, &flow, &ctx);
        let x_of = |r: usize| finished.rows[r].vars["X"].clone();
        let rows = rows_after_finalize(&queued, &finished);
        assert_eq!(
            rows.iter().map(|&r| x_of(r)).collect::<Vec<_>>(),
            ["2", "1"]
        );
    }

    /// The live projection scores the rows that have come back as the finished
    /// report will — and leaves out a baseline whose comparison row hasn't, so
    /// its answers can't stand in for the comparison's.
    #[test]
    fn a_live_projection_scores_only_what_the_finished_report_will() {
        let entries = [graph_entry("r", &[], &[])];
        let flow = parse_flow(
            "FOR X IN [1, 2]\n\
             \x20 FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n\
             \x20   REPORT \"{{a}}\" AS Verdict TRUTH \"yes\"\n\
             \x20 END\n\
             END\n",
        )
        .unwrap();
        let envs: [(&str, &[(&str, &str)]); 2] =
            [("prod", &[("a", "no")]), ("staging", &[("a", "yes")])];
        let fake = Fake::new(&[]);
        let ctx = ctx_over(&entries, &envs, &fake);
        let mut live = run_flow_raw(&flow, &ctx);
        let pending = live
            .rows
            .iter()
            .position(|r| {
                r.role == RowRole::Candidate && r.vars.get("X").map(String::as_str) == Some("2")
            })
            .unwrap();
        live.pending.insert(pending);

        let seen = project_live(&live, &flow, &Default::default(), None);
        assert_eq!(seen.rows.len(), 1, "{:?}", seen.rows);
        assert_eq!(seen.rows[0].vars["X"], "1");
        assert_eq!(seen.rows[0].cells[CORRECT_COLUMN], "correct");
        let cols = seen.resolved_columns(&flow.header);
        let metrics = seen.metrics(&cols, &flow.header).expect("scored");
        assert_eq!(metrics.movement.map(|m| m.fixed), Some(1));

        // Once everything has come back, the projection is the report.
        live.pending.clear();
        let all = project_live(&live, &flow, &Default::default(), None);
        let mut finished = live.clone();
        finalize(&mut finished, &flow, &ctx);
        assert_eq!(all.rows, finished.rows);
    }

    /// Before a single row has come back, a scored comparison already offers
    /// every filter it will have, rather than gaining them one by one.
    #[test]
    fn a_live_run_offers_its_filters_before_the_first_row() {
        use crate::report::filter::RowFilter;
        let entries = [graph_entry("r", &[], &[])];
        let flow = parse_flow(
            "FOR X IN [1, 2]\n\
             \x20 FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n\
             \x20   REPORT \"{{a}}\" AS Verdict TRUTH \"yes\"\n\
             \x20 END\n\
             END\n",
        )
        .unwrap();
        let envs: [(&str, &[(&str, &str)]); 2] =
            [("prod", &[("a", "no")]), ("staging", &[("a", "yes")])];
        let fake = Fake::new(&[]);
        let mut live = run_flow_raw(&flow, &ctx_over(&entries, &envs, &fake));
        live.pending = (0..live.rows.len()).collect();
        let seen = project_live(&live, &flow, &Default::default(), None);
        assert_eq!(
            RowFilter::available(&seen),
            [
                RowFilter::All,
                RowFilter::Differ,
                RowFilter::Correct,
                RowFilter::Incorrect,
                RowFilter::Regressed,
                RowFilter::Fixed
            ]
        );
        // The raw grid a stopped run leaves has nothing to filter by but All.
        assert_eq!(RowFilter::available(&live), [RowFilter::All]);
    }

    /// Mid-run, a case with one side in and the other on its way is waiting,
    /// not different: Differences leaves it out, and Waiting shows the side
    /// that has landed — whichever side that is.
    #[test]
    fn a_half_landed_case_is_waiting_not_different() {
        use crate::report::filter::{RowFilter, live_visible_rows, waiting_rows};
        let entries = [graph_entry("r", &[], &[])];
        let flow = parse_flow(
            "FOR X IN [1, 2, 3]\n\
             \x20 FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n\
             \x20   REPORT \"{{a}}\" AS \"proc.v\"\n\
             \x20 END\n\
             END\n",
        )
        .unwrap();
        let envs: [(&str, &[(&str, &str)]); 2] =
            [("prod", &[("a", "P")]), ("staging", &[("a", "S")])];
        let fake = Fake::new(&[]);
        let mut live = run_flow_raw(&flow, &ctx_over(&entries, &envs, &fake));
        let at = |x: &str, role: RowRole| {
            live.rows
                .iter()
                .position(|r| r.role == role && r.vars["X"] == x)
                .unwrap()
        };
        // X=2: the comparison is in, its baseline isn't. X=3: the other way round.
        live.pending.insert(at("2", RowRole::Baseline));
        live.pending.insert(at("3", RowRole::Candidate));

        let seen = project_live(&live, &flow, &Default::default(), None);
        let labels = crate::report::labels::LabelMap::parse(&[]);
        let (lc, pc) = (
            live.resolved_columns(&flow.header),
            seen.resolved_columns(&flow.header),
        );
        let xs = |rows: Vec<usize>| -> Vec<String> {
            rows.iter()
                .map(|&r| live.rows[r].vars["X"].clone())
                .collect()
        };
        assert_eq!(
            xs(live_visible_rows(
                &live,
                &lc,
                &seen,
                &pc,
                &labels,
                &RowFilter::Differ,
                ""
            )),
            ["1", "1"],
            "only the case with both sides in is a difference"
        );
        assert_eq!(xs(waiting_rows(&live)), ["2", "3"]);
        assert_eq!(
            xs(live_visible_rows(
                &live,
                &lc,
                &seen,
                &pc,
                &labels,
                &RowFilter::Waiting,
                ""
            )),
            ["2", "3"]
        );
    }

    /// Before a single row has come back, the live summary is already laid
    /// out: every count at zero, the confusion matrix on its declared axis, and
    /// a comparison's movement at zero rather than absent.
    #[test]
    fn conditional_report_columns_keep_live_confusion_matrix() {
        struct SchemaOnly;
        impl EntryRunner for SchemaOnly {
            fn run(&self, _: &HurlEntry, _: &HashMap<String, String>) -> RunOutput {
                panic!("discovering branch columns must not invoke requests");
            }
            fn offline(&self) -> bool {
                true
            }
        }
        let flow = parse_flow(
            r#"# labels: Low Risk = low risk, real, pass
# labels: High Risk = high risk, fake, fail
PARAM ENV COMPARE_ENV = "orchestrator"
PARAM ENV BASELINE_ENV = "old"
PARALLEL(2) FOR TARGET IN ENVS BASELINE("{{BASELINE_ENV}}") SHOW(TimeWait STATISTICS(MEAN)), COMPARISON("{{COMPARE_ENV}}")
    PARALLEL(2) FOR CATEGORY IN ["Real", "Fake"]
        REPORT CATEGORY AS File
        REPORT TARGET AS Environment
        TRY
            IF "{{TARGET}}" == "{{COMPARE_ENV}}"
                REPORT REQUEST proc WITH
                    Status: HttpStatus
                    Overall: jsonpath "$.result" jsonpath "$.overall" TRUTH "{{CATEGORY}}" DETAIL
                    "Response Time": TimeWait STATISTICS(MEAN)
                    Raw: Response DETAIL
                END
            ELSE
                REPORT REQUEST proc WITH
                    Status: HttpStatus
                    Overall: jsonpath "$.dfa_overall_result" TRUTH "{{CATEGORY}}" DETAIL
                    Breakdown: jsonpath "$.dfa_breakdown"
                    "Response Time": TimeWait STATISTICS(MEAN)
                    Raw: Response DETAIL
                END
            END
        RECOVER RETRY(1) failure
            RETHROW
        END
    END
END
"#,
        )
        .unwrap();
        let entries = [entry("proc", &[])];
        let fake = Fake::new(&[(
            "proc",
            Canned {
                raw_body: r#"{"result":"{\"overall\":\"Fail\"}","dfa_overall_result":"Low Risk"}"#
                    .into(),
                ..Default::default()
            },
        )]);
        let envs: [(&str, &[(&str, &str)]); 2] = [("old", &[]), ("orchestrator", &[])];
        let ctx = ctx_over(&entries, &envs, &fake);
        let dry = RunContext {
            runner: &SchemaOnly,
            ..ctx.clone()
        };
        let mut live = run_flow_raw(&flow, &dry);
        assert!(live.errors.is_empty(), "{:?}", live.errors);
        assert_eq!(live.rows.len(), 4);
        assert_eq!(
            live.column_order,
            [
                "File",
                "Environment",
                "proc.TimeWait",
                "proc.Status",
                "proc.Overall",
                "proc.Response Time",
                "proc.Raw",
                "proc.Breakdown"
            ]
        );
        assert!(live.timing_columns.contains("proc.Response Time"));
        assert_eq!(live.column_sources["proc.Response Time"], "TimeWait");
        assert!(live.rows.iter().all(|row| row.cells.len() == 2));
        live.pending = (0..live.rows.len()).collect();
        let projected = project_live(&live, &flow, &Default::default(), None);
        let metrics = live_metrics(&projected, &flow).expect("conditional truth is visible");
        let matrix = metrics.columns[0].matrix.as_ref().unwrap();
        assert_eq!(matrix.axis, ["Low Risk", "High Risk"]);
        assert_eq!(matrix.total(), 0);

        let actual = run_flow_raw(&flow, &ctx);
        assert!(actual.errors.is_empty(), "{:?}", actual.errors);
        assert_eq!(
            fake.call_count(),
            4,
            "only the chosen branch sends a request"
        );
        for row in &mut live.rows {
            *row = actual
                .rows
                .iter()
                .find(|done| done.path == row.path)
                .unwrap()
                .clone();
        }
        live.pending.clear();
        let projected = project_live(&live, &flow, &Default::default(), None);
        let metrics = live_metrics(&projected, &flow).unwrap();
        let column = &metrics.columns[0];
        assert_eq!((column.correct, column.incorrect), (1, 1));
        assert_eq!(
            column.matrix.as_ref().unwrap().counts,
            [vec![0, 1], vec![0, 1]]
        );
        let mut finished = actual;
        finalize(&mut finished, &flow, &ctx);
        assert_eq!(projected.verdicts, finished.verdicts);
        assert_eq!(projected.trends, finished.trends);
    }

    #[test]
    fn conditional_report_columns_honor_selection_without_evaluating_branches() {
        let flow = parse_flow(
            r#"value=original
IF "{{missing.status}}" == "200"
    value=changed
    REQUEST unavailable
    REPORT REQUEST proc AS chosen SHOW(HttpStatus) HIDE(Secret) WITH
        Verdict: body
    END
    REPORT "{{missing.capture}}" AS Conditional
ELSE
    REPORT REQUEST proc AS other HIDE(Secret)
END
REPORT value AS Unchanged
"#,
        )
        .unwrap();
        let entries = [entry("proc", &[("Secret", "body"), ("Verdict", "status")])];
        let fake = Fake::new(&[]);
        let ctx = RunContext {
            runner: &DryRunner,
            ..ctx_over(&entries, &[], &fake)
        };
        let preview = run_flow_raw(&flow, &ctx);
        assert!(preview.errors.is_empty(), "{:?}", preview.errors);
        assert_eq!(
            preview.column_order,
            [
                "chosen.HttpStatus",
                "chosen.Verdict",
                "Conditional",
                "other.Verdict",
                "Unchanged"
            ]
        );
        assert_eq!(preview.rows.len(), 1);
        assert_eq!(preview.rows[0].cells["Unchanged"], "original");
        assert_eq!(
            preview.rows[0].cells.len(),
            1,
            "neither branch contributes guessed values"
        );
    }

    #[test]
    fn live_metrics_are_laid_out_at_zero_before_the_first_row() {
        let entries = [graph_entry("r", &[], &[])];
        let flow = parse_flow(
            "# labels: yes = yes\n\
             # labels: no = no\n\
             FOR X IN [1, 2]\n\
             \x20 FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n\
             \x20   REPORT \"{{a}}\" AS Verdict TRUTH \"yes\"\n\
             \x20 END\n\
             END\n",
        )
        .unwrap();
        let envs: [(&str, &[(&str, &str)]); 2] =
            [("prod", &[("a", "no")]), ("staging", &[("a", "yes")])];
        let fake = Fake::new(&[]);
        let mut live = run_flow_raw(&flow, &ctx_over(&entries, &envs, &fake));
        live.pending = (0..live.rows.len()).collect();
        let seen = project_live(&live, &flow, &Default::default(), None);
        let m = live_metrics(&seen, &flow).expect("laid out before anything is scored");
        let col = &m.columns[0];
        assert_eq!((col.compared, col.correct, col.incorrect), (0, 0, 0));
        let matrix = col.matrix.as_ref().expect("the matrix is there");
        assert_eq!(matrix.axis, ["yes", "no"]);
        assert!(matrix.counts.iter().flatten().all(|&n| n == 0));
        assert!(m.overall.is_some(), "the roll-up card is there too");
        let mv = m.movement.expect("a comparison's movement starts at zero");
        assert!(
            !mv.is_still(),
            "nothing compared yet is not 'nothing moved'"
        );
    }

    /// While a comparison runs, a filter picks the cases the finished report
    /// will — and shows each as both of its raw rows.
    #[test]
    fn a_live_filter_shows_both_sides_of_the_cases_it_picks() {
        use crate::report::filter::{RowFilter, live_visible_rows};
        let entries = [graph_entry("r", &[], &[])];
        let flow = parse_flow(
            "FOR X IN [1, 2]\n\
             \x20 FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n\
             \x20   REPORT \"{{a}}{{X}}\" AS Verdict TRUTH \"yes1\"\n\
             \x20 END\n\
             END\n",
        )
        .unwrap();
        let envs: [(&str, &[(&str, &str)]); 2] =
            [("prod", &[("a", "no")]), ("staging", &[("a", "yes")])];
        let fake = Fake::new(&[]);
        let ctx = ctx_over(&entries, &envs, &fake);
        let live = run_flow_raw(&flow, &ctx);
        let seen = project_live(&live, &flow, &Default::default(), None);
        let labels = crate::report::labels::LabelMap::parse(&flow.header.labels());
        let (lc, pc) = (
            live.resolved_columns(&flow.header),
            seen.resolved_columns(&flow.header),
        );
        let xs = |rows: Vec<usize>| -> Vec<String> {
            rows.iter()
                .map(|&r| live.rows[r].vars["X"].clone())
                .collect()
        };
        let pick = |f: RowFilter| live_visible_rows(&live, &lc, &seen, &pc, &labels, &f, "");
        assert_eq!(xs(pick(RowFilter::Fixed)), ["1", "1"]);
        assert_eq!(xs(pick(RowFilter::Incorrect)), ["2", "2"]);
        assert_eq!(pick(RowFilter::All).len(), 4);
    }

    /// Re-running a row while its report is still going replaces both raw
    /// sides in the live grid, and hands back the finished row to splice in
    /// once the run is done.
    #[test]
    fn a_live_rerun_replaces_both_raw_sides_and_has_the_finished_row_ready() {
        let entries = [graph_entry("r", &[], &[])];
        let flow = parse_flow(
            "FOR X IN [1, 2]\n\
             \x20 FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n\
             \x20   REPORT REQUEST r AS proc SHOW(HttpStatus)\n\
             \x20 END\n\
             END\n",
        )
        .unwrap();
        let envs: [(&str, &[(&str, &str)]); 2] = [("prod", &[]), ("staging", &[])];
        let flaky = Fake::new(&[(
            "r",
            Canned {
                error: Some("connection reset".into()),
                ..Default::default()
            },
        )]);
        let mut live = run_flow_raw(&flow, &ctx_over(&entries, &envs, &flaky));
        let x2 = live
            .rows
            .iter()
            .find(|r| r.role == RowRole::Candidate && r.vars["X"] == "2")
            .unwrap()
            .path
            .clone();

        let healthy = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let fresh =
            crate::report::rerun::rerun_live(&flow, &ctx_over(&entries, &envs, &healthy), &[x2]);
        let replaced = crate::report::rerun::splice_live(&mut live, &fresh.raw);
        assert_eq!(replaced.len(), 2, "baseline and candidate");
        for &r in &replaced {
            assert_eq!(live.rows[r].vars["X"], "2");
            assert!(live.rows[r].errors.is_empty(), "{:?}", live.rows[r].errors);
        }
        assert_eq!(fresh.finished.rows.len(), 1);
        assert_eq!(
            fresh.finished.rows[0].cells[crate::report::compare::RESULT_COLUMN],
            crate::report::compare::MATCH
        );
    }

    /// Resuming a stopped run sends exactly the rows that hadn't come back —
    /// not the sides that had — and ends on the report a whole run makes.
    #[test]
    fn resuming_a_stopped_run_runs_only_what_was_missing() {
        let entries = [graph_entry("r", &[], &[])];
        let flow = parse_flow(
            "FOR X IN [1, 2]\n\
             \x20 FOR T IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n\
             \x20   REPORT REQUEST r AS proc SHOW(HttpStatus)\n\
             \x20 END\n\
             END\n",
        )
        .unwrap();
        let envs: [(&str, &[(&str, &str)]); 2] = [("prod", &[]), ("staging", &[])];
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let ctx = ctx_over(&entries, &envs, &fake);
        let mut stopped = run_flow_raw(&flow, &ctx);
        let whole = {
            let mut w = stopped.clone();
            finalize(&mut w, &flow, &ctx);
            w
        };
        // Stopped with X=2's comparison and X=1's baseline never back.
        for (x, role) in [("2", RowRole::Candidate), ("1", RowRole::Baseline)] {
            let i = stopped
                .rows
                .iter()
                .position(|r| r.role == role && r.vars["X"] == x)
                .unwrap();
            stopped.pending.insert(i);
        }

        let resumer = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let resumed =
            crate::report::rerun::resume(&flow, &ctx_over(&entries, &envs, &resumer), stopped);
        assert_eq!(
            resumer.call_order().len(),
            2,
            "the two missing rows, no more"
        );
        assert!(resumed.finalized && resumed.pending.is_empty());
        assert_eq!(resumed.rows, whole.rows);
    }

    #[test]
    fn hide_removes_named_field_from_reports_only_request() {
        // HIDE removes any field whose suffix matches, applied last.  For a
        // [Reports]-only request (has_declared=true), intrinsics are already
        // suppressed, so HIDE on an intrinsic is a no-op; HIDE on a [Reports]
        // field does remove it.
        let fake = Fake::new(&[(
            "svc",
            Canned {
                status: 200,
                raw_body: "{\"score\":42}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("svc", &[("score", "jsonpath \"$.score\"")])];
        let res = run(
            "REPORT REQUEST svc HIDE(score)\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        // [Reports] field removed by HIDE.
        assert_eq!(cells.get("svc.score"), None, "score hidden by HIDE");
        // Intrinsics are already suppressed (has_declared=true).
        assert_eq!(cells.get("svc.HttpStatus"), None);
    }

    #[test]
    fn hide_removes_named_field_from_bare_request() {
        // For a bare request (no [Reports], no WITH), all 5 intrinsics are
        // emitted; HIDE removes the named ones.
        let fake = Fake::new(&[(
            "svc",
            Canned {
                status: 200,
                raw_body: "{\"score\":42}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("svc", &[])];
        let res = run(
            "REPORT REQUEST svc HIDE(Response, Error)\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("svc.Response"), None, "Response hidden");
        assert_eq!(cells.get("svc.Error"), None, "Error hidden");
        // Remaining intrinsics are present.
        assert_eq!(cells.get("svc.HttpStatus"), Some(&"200".to_string()));
        assert!(cells.contains_key("svc.Time"));
        assert!(cells.contains_key("svc.Asserts"));
    }

    #[test]
    fn hide_applied_after_show_on_bare_request() {
        // HIDE acts after everything else.  On a bare request (no declared
        // fields), all intrinsics are kept; SHOW(HttpStatus, Time) is a no-op
        // for inclusion; HIDE(Time) then removes Time.
        let fake = Fake::new(&[(
            "svc",
            Canned {
                status: 200,
                raw_body: "{}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("svc", &[])];
        let res = run(
            "REPORT REQUEST svc SHOW(HttpStatus, Time) HIDE(Time)\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("svc.HttpStatus"), Some(&"200".to_string()));
        assert_eq!(cells.get("svc.Time"), None, "HIDE removed Time");
        // Other intrinsics survive (bare request keeps all except those HIDEn).
        assert!(cells.contains_key("svc.Asserts"));
        assert!(cells.contains_key("svc.Error"));
        assert!(cells.contains_key("svc.Response"));
    }

    // -----------------------------------------------------------------------
    // Worked examples from the union-model specification
    // -----------------------------------------------------------------------

    #[test]
    fn worked_ex1_bare_request_emits_all_intrinsics() {
        // Bare request, no clauses → all 5 intrinsics.
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                ..Default::default()
            },
        )]);
        let entries = [entry("r", &[])];
        let res = run("REPORT REQUEST r\n", &entries, &[], &[], &fake);
        let cells = &res.rows[0].cells;
        assert!(cells.contains_key("r.HttpStatus"));
        assert!(cells.contains_key("r.Time"));
        assert!(cells.contains_key("r.Asserts"));
        assert!(cells.contains_key("r.Error"));
        assert!(cells.contains_key("r.Response"));
        assert_eq!(
            res.column_order,
            vec![
                "r.HttpStatus",
                "r.Time",
                "r.Asserts",
                "r.Error",
                "r.Response"
            ]
        );
    }

    #[test]
    fn worked_ex2_reports_field_suppresses_intrinsics() {
        // [Reports] has `Status`; no WITH; no SHOW → only r.Status.
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                raw_body: "{\"status\":\"ok\"}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("r", &[("Status", "jsonpath \"$.status\"")])];
        let res = run("REPORT REQUEST r\n", &entries, &[], &[], &fake);
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("r.Status"), Some(&"ok".to_string()));
        assert_eq!(cells.get("r.HttpStatus"), None, "intrinsics suppressed");
        assert_eq!(cells.get("r.Time"), None);
        assert_eq!(cells.get("r.Response"), None);
        assert_eq!(res.column_order, vec!["r.Status"]);
    }

    #[test]
    fn worked_ex3_reports_field_show_adds_intrinsic() {
        // [Reports] has `Status`; SHOW(HttpStatus) → r.HttpStatus, r.Status.
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                raw_body: "{\"status\":\"ok\"}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("r", &[("Status", "jsonpath \"$.status\"")])];
        let res = run(
            "REPORT REQUEST r SHOW(HttpStatus)\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("r.HttpStatus"), Some(&"200".to_string()));
        assert_eq!(cells.get("r.Status"), Some(&"ok".to_string()));
        // Intrinsic precedes [Reports] field.
        assert_eq!(res.column_order, vec!["r.HttpStatus", "r.Status"]);
    }

    #[test]
    fn worked_ex4a_with_only_emits_with_field() {
        // WITH { Foo: ... } only → r.Foo (intrinsics suppressed).
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                raw_body: "{\"x\":7}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("r", &[])];
        let res = run(
            "REPORT REQUEST r WITH\n    Foo: jsonpath \"$.x\"\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("r.Foo"), Some(&"7".to_string()));
        assert_eq!(cells.get("r.HttpStatus"), None, "intrinsics suppressed");
        assert_eq!(res.column_order, vec!["r.Foo"]);
    }

    #[test]
    fn worked_ex4b_with_show_adds_intrinsic() {
        // WITH { Foo } SHOW(Time) → r.Time, r.Foo.
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                raw_body: "{\"x\":7}".into(),
                duration_ms: 55,
                ..Default::default()
            },
        )]);
        let entries = [entry("r", &[])];
        let res = run(
            "REPORT REQUEST r SHOW(Time) WITH\n    Foo: jsonpath \"$.x\"\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("r.Time"), Some(&"55".to_string()));
        assert_eq!(cells.get("r.Foo"), Some(&"7".to_string()));
        // Intrinsic precedes WITH field in the column order.
        assert_eq!(res.column_order, vec!["r.Time", "r.Foo"]);
    }

    #[test]
    fn time_breakdown_is_opt_in_on_a_bare_request() {
        // A bare request keeps its default intrinsics but not the timing parts:
        // adding them must not silently widen every existing report.
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                duration_ms: 90,
                setup_ms: 60,
                wait_ms: 25,
                download_ms: 5,
                ..Default::default()
            },
        )]);
        let entries = [entry("r", &[])];
        let res = run("REPORT REQUEST r\n", &entries, &[], &[], &fake);
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("r.Time"), Some(&"90".to_string()));
        assert_eq!(cells.get("r.TimeSetup"), None);
        assert_eq!(cells.get("r.TimeWait"), None);
        assert_eq!(cells.get("r.TimeDownload"), None);
    }

    #[test]
    fn show_selects_individual_time_breakdown_columns() {
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                duration_ms: 90,
                setup_ms: 60,
                wait_ms: 25,
                download_ms: 5,
                ..Default::default()
            },
        )]);
        let entries = [entry("r", &[])];
        let res = run(
            "REPORT REQUEST r SHOW(Time, TimeWait)\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("r.TimeWait"), Some(&"25".to_string()));
        // SHOW on a bare request only opts the breakdown in; the other
        // intrinsics it does not name stay as they were.
        assert_eq!(cells.get("r.Time"), Some(&"90".to_string()));
        assert_eq!(cells.get("r.HttpStatus"), Some(&"200".to_string()));
        assert_eq!(cells.get("r.TimeSetup"), None);
        assert_eq!(cells.get("r.TimeDownload"), None);
    }

    #[test]
    fn time_breakdown_is_available_to_with_fields_and_declared_show() {
        // With declared fields, intrinsics are suppressed unless SHOWn, and the
        // breakdown can also be aliased by a WITH field query like any other
        // intrinsic.
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                raw_body: "{\"x\":7}".into(),
                duration_ms: 90,
                setup_ms: 60,
                wait_ms: 25,
                download_ms: 5,
                ..Default::default()
            },
        )]);
        let entries = [entry("r", &[])];
        let res = run(
            "REPORT REQUEST r SHOW(TimeSetup) WITH\n    Server: TimeWait\n    Body: TimeDownload\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("r.TimeSetup"), Some(&"60".to_string()));
        assert_eq!(cells.get("r.Server"), Some(&"25".to_string()));
        assert_eq!(cells.get("r.Body"), Some(&"5".to_string()));
        assert_eq!(cells.get("r.Time"), None, "intrinsics suppressed");
        assert_eq!(res.column_order, vec!["r.TimeSetup", "r.Server", "r.Body"]);
    }

    #[test]
    fn worked_ex5_reports_with_show_additive_union() {
        // [Reports] has `A`; WITH { B: ... }; SHOW(Response) → r.Response, r.A, r.B.
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                raw_body: "{\"a\":1,\"b\":2}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("r", &[("A", "jsonpath \"$.a\"")])];
        let res = run(
            "REPORT REQUEST r SHOW(Response) WITH\n    B: jsonpath \"$.b\"\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        assert_eq!(
            cells.get("r.Response"),
            Some(&"{\"a\":1,\"b\":2}".to_string())
        );
        assert_eq!(cells.get("r.A"), Some(&"1".to_string()));
        assert_eq!(cells.get("r.B"), Some(&"2".to_string()));
        // Intrinsic first, then [Reports], then WITH.
        assert_eq!(res.column_order, vec!["r.Response", "r.A", "r.B"]);
    }

    #[test]
    fn image_settings_resolve_templates_and_warn_on_invalid_runtime_values() {
        let fake = Fake::new(&[]);
        let src = "PRELUDE_IMAGE_MAX_EDGE=\"{{EDGE}}\"\nREPORT \"case\" AS Case\n";
        let good = run(
            src,
            &[],
            &[("EDGE", "160"), ("PRELUDE_IMAGE_QUALITY", "40")],
            &[],
            &fake,
        );
        assert_eq!(good.image_max_edge, Some(160));
        assert_eq!(good.image_quality, Some(40));
        let bad = run(src, &[], &[("EDGE", "bad")], &[], &fake);
        assert_eq!(bad.image_max_edge, None);
        assert!(
            bad.warnings
                .iter()
                .any(|w| w.contains("PRELUDE_IMAGE_MAX_EDGE"))
        );
    }

    #[test]
    fn conditional_truth_conflicts_fail_before_requests_or_scoring() {
        let fake = Fake::new(&[]);
        for alternative in [
            "REPORT \"Fake\" AS Verdict TRUTH \"Fake\"",
            "REPORT \"Real\" AS Verdict",
        ] {
            let source = format!(
                "REQUEST send\nFOR item IN [\"Real\",\"Fake\"]\nIF \"{{{{item}}}}\" == \"Real\"\nREPORT \"Real\" AS Verdict TRUTH \"Real\"\nELSE\n{alternative}\nEND\nEND\n"
            );
            let result = run(&source, &[entry("send", &[])], &[], &[], &fake);
            assert!(
                result
                    .errors
                    .iter()
                    .any(|e| e.contains("conflicting conditional TRUTH"))
            );
            assert!(result.rows.is_empty());
            assert!(result.verdicts.is_empty());
            assert_eq!(fake.call_count(), 0);
        }
        for show in ["", " SHOW(HttpStatus)"] {
            let source = format!(
                "IF \"a\" == \"b\"\nREPORT REQUEST send WITH\nVerdict: body TRUTH \"Real\"\nEND\nELSE\nREPORT REQUEST send{show}\nEND\n"
            );
            let result = run(
                &source,
                &[entry("send", &[("Verdict", "body")])],
                &[],
                &[],
                &fake,
            );
            assert!(
                result
                    .errors
                    .iter()
                    .any(|e| e.contains("conflicting conditional TRUTH"))
            );
            assert_eq!(fake.call_count(), 0);
        }
        let result = run(
            "FOR item IN [\"Real\",\"Fake\"]\nIF \"{{item}}\" == \"Real\"\nREPORT item AS Verdict TRUTH \"{{item}}\"\nELSE\nREPORT item AS Verdict TRUTH \"{{item}}\"\nEND\nEND\n",
            &[],
            &[],
            &[],
            &fake,
        );
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(result.rows.len(), 2);
        assert!(result.verdicts.values().all(|v| *v == Verdict::Correct));
    }

    #[test]
    fn conditional_probe_uses_the_surviving_retry_captures() {
        struct Retrying(Fake);
        impl EntryRunner for Retrying {
            fn run(&self, base: &HurlEntry, vars: &HashMap<String, String>) -> RunOutput {
                let mut out = self.0.run(base, vars);
                let mut replaced = DryRunner.run(base, vars).entries.pop().unwrap();
                replaced.status = 400;
                replaced.superseded = true;
                replaced.ok = false;
                replaced.error = Some("temporary failure".into());
                replaced.captures = vec![("probe_status".into(), "400".into())];
                out.entries.insert(0, replaced);
                out
            }
        }
        let runner = Retrying(Fake::new(&[(
            "probe",
            Canned {
                status: 200,
                captures: vec![("probe_status".into(), "200".into())],
                ..Default::default()
            },
        )]));
        let result = run(
            "TRY\nREQUEST probe\nRECOVER failure\nRETHROW\nEND\nIF \"{{probe_status}}\" == \"200\"\nREPORT \"ok\" AS Status\nELSE\nREPORT \"wrong\" AS Status\nEND\n",
            &[entry("probe", &[])],
            &[],
            &[],
            &runner,
        );
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(result.rows[0].cells["Status"], "ok");
    }

    #[test]
    fn conditional_recovery_is_fail_fast_and_keeps_one_row_per_case() {
        let fake = Fake::new(&[(
            "probe",
            Canned {
                error: Some("missing document".into()),
                captures: vec![("status".into(), "400".into())],
                ..Default::default()
            },
        )]);
        let entries = [
            entry("probe", &[]),
            entry("unreachable", &[]),
            entry("repair", &[]),
            entry("final", &[]),
        ];
        let result = run(
            "PARALLEL(2) FOR case IN [\"a\", \"b\"]\nTRY\nREQUEST probe\nREQUEST unreachable\nRECOVER failure\nIF \"{{status}}\" == \"400\"\nREQUEST repair\nELSE\nRETHROW\nEND\nEND\nREPORT REQUEST final\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert_eq!(result.rows.len(), 2);
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert!(result.rows.iter().all(|r| r.errors.is_empty()));
        assert_eq!(fake.call_count(), 6);
        assert!(!fake.call_order().contains(&"unreachable".into()));
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.contains("missing document"))
        );
    }

    #[test]
    fn conditional_recovery_does_not_hide_failed_recovery_or_prior_errors() {
        let fake = Fake::new(&[
            (
                "probe",
                Canned {
                    error: Some("probe failed".into()),
                    ..Default::default()
                },
            ),
            (
                "repair",
                Canned {
                    error: Some("repair failed".into()),
                    ..Default::default()
                },
            ),
        ]);
        let entries = [entry("probe", &[]), entry("repair", &[])];
        for recovery in ["REQUEST repair", "RETHROW"] {
            let result = run(
                &format!(
                    "TRY\nREQUEST probe\nRECOVER failure\n{recovery}\nEND\nREPORT \"case\" AS Case\n"
                ),
                &entries,
                &[],
                &[],
                &fake,
            );
            assert!(result.errors.iter().any(|e| e.contains("probe failed")));
            if recovery == "REQUEST repair" {
                assert!(result.errors.iter().any(|e| e.contains("repair failed")));
            }
        }
        let result = run(
            "REQUEST probe AS earlier\nTRY\nREQUEST probe AS later\nRECOVER failure\nREPORT failure\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert_eq!(result.errors.len(), 1, "the earlier failure must survive");
    }

    #[test]
    fn conditionals_short_circuit_and_do_not_guess_undefined_values() {
        let fake = Fake::new(&[]);
        let entries = [entry("yes", &[]), entry("no", &[])];
        let result = run(
            "IF \"a\" == \"a\" OR \"{{undefined}}\" == \"b\"\nREQUEST yes\nELSE\nREQUEST no\nEND\nREPORT \"case\" AS Case\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(result.errors.is_empty());
        assert_eq!(fake.call_order(), vec!["yes"]);
        let result = run(
            "IF \"{{undefined}}\" == \"b\"\nREQUEST yes\nEND\nREPORT \"case\" AS Case\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        assert!(result.errors.iter().any(|e| e.contains("undefined")));
    }

    /// End-to-end: a file-driven report whose column carries `IMAGE` resolves
    /// each row's value into [`ReportResult::images`], keyed by `(row, header)`,
    /// while the cell text is left exactly as produced.
    #[test]
    fn an_image_column_resolves_local_files_during_the_run() {
        let dir = tmpdir("images");
        let png = crate::report::image::tests::png_1x1();
        std::fs::write(dir.join("a.png"), &png).unwrap();
        std::fs::write(dir.join("b.png"), &png).unwrap();
        // A third value that is not a picture at all: it must leave the cell as
        // text and note the problem, never fail the report.
        std::fs::write(dir.join("c.png"), b"not an image").unwrap();

        let flow = parse_flow(
            "FOR SHOT IN FILES \".\" MATCH \"*.png\"\n    REPORT SHOT AS Frame IMAGE(HEIGHT 60)\nEND\n",
        )
        .expect("flow parses");
        let fake = Fake::new(&[]);
        let ctx = RunContext {
            entries: &[],
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: Some(dir.clone()),
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);

        assert_eq!(res.rows.len(), 3);
        let row_of = |name: &str| {
            res.rows
                .iter()
                .position(|r| r.cells.get("Frame").is_some_and(|v| v.ends_with(name)))
                .unwrap_or_else(|| panic!("row for {name}"))
        };
        for name in ["a.png", "b.png"] {
            let img = res
                .images
                .get(&(row_of(name), "Frame".to_string()))
                .unwrap_or_else(|| panic!("resolved {name}"));
            assert_eq!(img.mime, "image/png");
            assert_eq!(img.bytes, png);
        }

        assert!(
            !res.images
                .contains_key(&(row_of("c.png"), "Frame".to_string())),
            "a non-picture value resolves to nothing"
        );
        assert!(
            !res.rows[row_of("c.png")].cells["Frame"].is_empty(),
            "and its cell keeps its text"
        );
        assert!(
            res.errors.iter().any(|e| e.contains("c.png")),
            "with a note saying why: {:?}",
            res.errors
        );
        // The clause reaches the resolved columns, so a writer can size the box.
        let cols = res.resolved_columns(&flow.header);
        assert_eq!(
            cols[0].image.and_then(|i| i.height),
            Some(60),
            "the IMAGE clause reaches the output column"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// End-to-end ground truth: each row's `TRUTH` template is interpolated
    /// against that row's own variables, compared through the declared label
    /// classes, and scored into [`ReportResult::verdicts`] — while the cell
    /// text of both the answer and the truth is left exactly as written.
    #[test]
    fn a_truth_column_scores_each_row_through_the_label_classes() {
        let dir = tmpdir("truth");
        std::fs::write(
            dir.join("labels.csv"),
            "answer,expected\nLow Risk,real\nLow Risk,fake\nHigh Risk,\n",
        )
        .unwrap();
        let flow = parse_flow(
            "# labels: Pass = pass, real, low risk\n             # labels: Fail = fail, fake, high risk\n             FOR ROW IN TUPLES FROM \"labels.csv\"\n             \x20   REPORT \"{{ answer }}\" AS Verdict TRUTH \"{{ expected }}\"\n             END\n",
        )
        .expect("flow parses");
        let fake = Fake::new(&[]);
        let ctx = RunContext {
            entries: &[],
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: Some(dir.clone()),
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);

        assert_eq!(res.rows.len(), 3);
        let verdict = |r: usize| res.verdicts.get(&(r, "Verdict".to_string())).copied();
        assert_eq!(
            verdict(0),
            Some(Verdict::Correct),
            "`Low Risk` and `real` are the same class"
        );
        assert_eq!(verdict(1), Some(Verdict::Incorrect));
        assert_eq!(
            verdict(2),
            Some(Verdict::Untested),
            "a blank ground truth is never scored as a pass"
        );
        assert_eq!(
            res.truths
                .get(&(0, "Verdict".to_string()))
                .map(String::as_str),
            Some("real"),
            "the resolved truth is kept beside the verdict"
        );
        assert!(
            !res.truths.contains_key(&(2, "Verdict".to_string())),
            "an untested row has no truth to record"
        );
        assert_eq!(
            res.rows[0].cells.get("Verdict").map(String::as_str),
            Some("Low Risk"),
            "scoring never rewrites the reported value"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The point of the whole ground-truth feature: in a comparison, a change
    /// *towards* the truth is good and a change *away* from it is bad. Both
    /// rows below read `changed` in `Result` — structurally they are the same
    /// event — and only `Trend` tells them apart.
    #[test]
    fn a_comparison_trends_each_row_towards_or_away_from_its_truth() {
        struct EchoEnv;
        impl EntryRunner for EchoEnv {
            fn run(&self, base: &HurlEntry, vars: &HashMap<String, String>) -> RunOutput {
                let v = vars.get("VERDICT").cloned().unwrap_or_default();
                let body = format!("{{\"overall\":\"{v}\"}}");
                RunOutput {
                    generated: Default::default(),
                    entries: vec![EntryOutcome {
                        entry_index: 0,
                        superseded: false,
                        method: base.method.clone(),
                        url: base.url.clone(),
                        status: 200,
                        status_text: String::new(),
                        headers: Vec::new(),
                        body: body.clone(),
                        raw_body: body,
                        asserts: Vec::new(),
                        captures: Vec::new(),
                        duration_ms: 0,
                        setup_ms: 0,
                        wait_ms: 0,
                        download_ms: 0,
                        ok: true,
                        error: None,
                    }],
                    error: None,
                }
            }
        }

        let dir = tmpdir("trend");
        // Row `a` is what staging got right and prod got wrong; row `b` is the
        // opposite. Same run, same diff, opposite meanings.
        std::fs::write(dir.join("truth.csv"), "name,expected\na,REVIEW\nb,CLEAR\n").unwrap();
        let entries = [entry("proc", &[])];
        let flow = parse_flow(
            "FOR TARGET IN ENVS BASELINE(\"prod\"), COMPARISON(\"staging\")\n    FOR ROW IN TUPLES FROM \"truth.csv\"\n        REPORT REQUEST proc WITH\n            overall: jsonpath \"$.overall\" TRUTH \"{{ expected }}\"\n        END\n    END\nEND\n",
        )
        .expect("flow parses");
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: [
                (
                    "prod".to_string(),
                    [("VERDICT".to_string(), "CLEAR".to_string())]
                        .into_iter()
                        .collect(),
                ),
                (
                    "staging".to_string(),
                    [("VERDICT".to_string(), "REVIEW".to_string())]
                        .into_iter()
                        .collect(),
                ),
            ]
            .into_iter()
            .collect(),
            root: Some(dir.clone()),
            runner: &EchoEnv,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);
        std::fs::remove_dir_all(&dir).ok();

        assert_eq!(res.rows.len(), 2, "one candidate row per manifest line");
        let trend = |r: usize| res.rows[r].cells.get(TREND_COLUMN).map(String::as_str);
        assert_eq!(
            trend(0),
            Some(Trend::Fixed.as_str()),
            "prod answered CLEAR where the truth is REVIEW; staging got it right"
        );
        assert_eq!(
            trend(1),
            Some(Trend::Regressed.as_str()),
            "and the other way round on the second row"
        );
        assert_eq!(
            res.trends.get(&(0, "proc.overall".to_string())).copied(),
            Some(Trend::Fixed),
            "the per-cell trend is recorded too, for tinting the cell itself"
        );
        // Structurally the two rows are the same event, which is exactly why
        // `Trend` has to be a column of its own rather than a reading of
        // `Result`.
        for r in &res.rows {
            assert!(
                r.cells
                    .get(crate::report::compare::RESULT_COLUMN)
                    .is_some_and(|v| v.contains("overall")),
                "both rows report the same structural change"
            );
        }
        let at = |c: &str| res.column_order.iter().position(|x| x == c);
        assert_eq!(
            at(TREND_COLUMN)
                .zip(at(CORRECT_COLUMN))
                .map(|(t, c)| t == c + 1),
            Some(true),
            "Trend sits right after Correct: {:?}",
            res.column_order
        );
    }

    /// The `# baseline:` snapshot path has to trend too: "is it better than last
    /// week's run?" is the same question as "is it better than prod?", and a
    /// reader must not have to know which mechanism produced the comparison.
    #[test]
    fn a_snapshot_comparison_trends_against_what_the_snapshot_answered() {
        let dir = tmpdir("trend_snap");
        std::fs::write(dir.join("truth.csv"), "name,expected\na,yes\nb,no\n").unwrap();
        let body = "FOR ROW IN TUPLES FROM \"truth.csv\"\n    REPORT \"{{ ANSWER }}\" AS Verdict TRUTH \"{{ expected }}\"\nEND\n";
        let fake = Fake::new(&[]);
        let mut ctx = RunContext {
            entries: &[],
            helpers: &[],
            base_vars: [("ANSWER".to_string(), "yes".to_string())]
                .into_iter()
                .collect(),
            named_envs: Default::default(),
            root: Some(dir.clone()),
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        // The snapshot answers `yes` everywhere: right on row a, wrong on row b.
        let first = run_flow(&parse_flow(body).expect("flow parses"), &ctx);
        let snap = dir.join("prev.baseline");
        super::super::baseline::Baseline::from_result(&first)
            .save(&snap)
            .unwrap();

        // This run answers `no` everywhere, so each row moves the opposite way.
        ctx.base_vars = [("ANSWER".to_string(), "no".to_string())]
            .into_iter()
            .collect();
        let src = format!("# baseline: prev.baseline\n{body}");
        let res = run_flow(&parse_flow(&src).expect("flow parses"), &ctx);
        std::fs::remove_dir_all(&dir).ok();

        assert!(res.errors.is_empty(), "snapshot loaded: {:?}", res.errors);
        let trend = |r: usize| res.rows[r].cells.get(TREND_COLUMN).map(String::as_str);
        assert_eq!(trend(0), Some(Trend::Regressed.as_str()));
        assert_eq!(trend(1), Some(Trend::Fixed.as_str()));
    }

    /// A report with a truth but no comparison has nothing to trend against, so
    /// the column must not appear at all -- an empty `Trend` column on every row
    /// of an ordinary run would be pure noise.
    #[test]
    fn a_truth_without_a_comparison_produces_no_trend_column() {
        let flow = parse_flow("REPORT \"yes\" AS A TRUTH \"yes\"\n").expect("flow parses");
        let fake = Fake::new(&[]);
        let ctx = RunContext {
            entries: &[],
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);
        assert!(
            !res.column_order.iter().any(|c| c == TREND_COLUMN),
            "no comparison, no Trend: {:?}",
            res.column_order
        );
        assert!(res.trends.is_empty());
    }

    /// A dry run sent nothing, so it has no answers to be right or wrong
    /// about: every ground-truth verdict is `untested`, whatever the cell
    /// happens to hold. Blanket, and deliberately so — scoring the handful of
    /// columns that don't need a response would produce an accuracy figure
    /// computed over an arbitrary subset of the report, which reads like a
    /// verdict on the whole of it.
    #[test]
    fn a_dry_run_scores_nothing_and_says_it_is_a_dry_run() {
        let flow =
            parse_flow("REPORT \"yes\" AS A TRUTH \"yes\"\nREPORT \"no\" AS B TRUTH \"yes\"\n")
                .expect("flow parses");
        let dry = DryRunner;
        let ctx = RunContext {
            entries: &[],
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &dry,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);
        assert!(res.dry_run, "the result carries what kind of run made it");
        assert!(
            res.verdicts.values().all(|v| *v == Verdict::Untested),
            "nothing was run, so nothing was wrong: {:?}",
            res.verdicts
        );
        assert_eq!(
            res.rows[0].cells.get(CORRECT_COLUMN).map(String::as_str),
            Some("untested"),
            "and the roll-up says so rather than 'incorrect'"
        );
        let columns = res.resolved_columns(&flow.header);
        assert!(
            res.metrics(&columns, &flow.header).is_none(),
            "a preview has no accuracy, not an accuracy of zero"
        );
    }

    /// The bug this guards: a `REPORT REQUEST` whose send came back failed used
    /// to put the reason in its `.Error` *cell* and nowhere else, so the row
    /// looked clean to the streaming sink and the failure never reached the
    /// exit code. A headless smoke test against a service refusing connections
    /// exited 0. The identical request under a plain `REQUEST` statement has
    /// always raised a run error, so the spelling decided whether a broken API
    /// failed the run.
    #[test]
    fn a_reported_request_that_came_back_failed_raises_a_run_error() {
        let entries = [entry("Ping", &[])];
        let fake = Fake::new(&[(
            "Ping",
            Canned {
                status: 500,
                error: Some("Expected status 200 but got 500".into()),
                ..Default::default()
            },
        )]);
        let res = run("REPORT REQUEST Ping\n", &entries, &[], &[], &fake);
        assert_eq!(res.errors.len(), 1, "{:?}", res.errors);
        assert!(
            res.errors[0].contains("Ping") && res.errors[0].contains("500"),
            "the error names the request and the reason: {:?}",
            res.errors
        );
        assert_eq!(
            res.rows[0].cells.get("Ping.Error").map(String::as_str),
            Some("Expected status 200 but got 500"),
            "and the cell it always had is unchanged"
        );

        // A request that answered normally still raises nothing: the error is
        // the runner's verdict on the entry, not a reaction to any status.
        let fine = Fake::new(&[ok("Ping")]);
        let res = run("REPORT REQUEST Ping\n", &entries, &[], &[], &fine);
        assert!(res.errors.is_empty(), "{:?}", res.errors);
    }

    /// And the row carries it, so a streaming front-end can paint that slot red
    /// while the run is still going — the result-level list says *that*
    /// something failed, never *which row*.
    #[test]
    fn a_failed_reported_request_blames_its_own_row() {
        let entries = [entry("Ping", &[])];
        let fake = Fake::new(&[(
            "Ping",
            Canned {
                status: 0,
                error: Some("HTTP connection".into()),
                ..Default::default()
            },
        )]);
        let flow = parse_flow("FOR X IN [\"a\"]\n    REPORT REQUEST Ping\nEND\n").expect("flow");
        let seen = std::sync::Mutex::new(Vec::new());
        let sink = |ev: RowEvent| {
            if let RowEvent::Completed { row, errors } = ev {
                seen.lock()
                    .unwrap()
                    .push((row.path.clone(), errors.to_vec()));
            }
        };
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: Some(&sink),
            shuffle: None,
            cancel: None,
        };
        run_flow(&flow, &ctx);
        let seen = seen.into_inner().unwrap();
        assert_eq!(seen.len(), 1);
        assert!(
            seen[0].1.iter().any(|e| e.contains("HTTP connection")),
            "the row that failed says so: {seen:?}"
        );
    }

    /// The reserved `Correct` column summarises the row, so a ground-truthed
    /// report is readable in CSV (which has no colour) and sortable in a
    /// spreadsheet. The roll-up favours the bad news.
    #[test]
    fn the_correct_column_rolls_up_a_row_and_favours_the_bad_news() {
        let flow =
            parse_flow("REPORT \"yes\" AS A TRUTH \"yes\"\nREPORT \"yes\" AS B TRUTH \"no\"\n")
                .expect("flow parses");
        let fake = Fake::new(&[]);
        let ctx = RunContext {
            entries: &[],
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);
        assert_eq!(
            res.rows[0].cells.get(CORRECT_COLUMN).map(String::as_str),
            Some("incorrect"),
            "one wrong column makes the row wrong"
        );
        assert_eq!(
            res.column_order.first().map(String::as_str),
            Some(CORRECT_COLUMN),
            "and the column leads the table"
        );
    }

    /// `FOR ROW IN TUPLES FROM "manifest.csv"` is the documented way to read a
    /// manifest's columns by name, so it must not be reported as a
    /// destructuring mismatch — that put one error on the run per manifest row.
    #[test]
    fn a_single_binder_over_a_named_manifest_row_is_not_an_arity_mismatch() {
        let dir = tmpdir("tuplearity");
        std::fs::write(dir.join("m.csv"), "answer,expected\nyes,yes\n").unwrap();
        let flow =
            parse_flow("FOR ROW IN TUPLES FROM \"m.csv\"\n    REPORT \"{{ answer }}\" AS A\nEND\n")
                .expect("flow parses");
        let fake = Fake::new(&[]);
        let ctx = RunContext {
            entries: &[],
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: Some(dir.clone()),
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        assert_eq!(res.rows[0].cells.get("A").map(String::as_str), Some("yes"));

        // A pattern that really does destructure is still checked.
        let flow = parse_flow("FOR (a, b, c) IN TUPLES FROM \"m.csv\"\n    REPORT a\nEND\n")
            .expect("flow parses");
        let res = run_flow(&flow, &ctx);
        assert!(
            res.errors.iter().any(|e| e.contains("binds 3")),
            "{:?}",
            res.errors
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A truth naming something that was never in scope leaves the row
    /// `Untested`: the report has no ground truth for it, which is not the same
    /// as the answer being wrong.
    #[test]
    fn a_truth_referencing_an_unknown_variable_is_untested() {
        let flow =
            parse_flow("REPORT \"yes\" AS Verdict TRUTH \"{{ nowhere }}\"\n").expect("flow parses");
        let fake = Fake::new(&[]);
        let ctx = RunContext {
            entries: &[],
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);
        assert_eq!(
            res.verdicts.get(&(0, "Verdict".to_string())).copied(),
            Some(Verdict::Untested)
        );
    }

    /// Without `# labels:` the comparison still works, folding case and
    /// surrounding space only — so the directive is optional rather than
    /// boilerplate.
    #[test]
    fn a_truth_without_declared_labels_compares_literally() {
        let flow = parse_flow(
            "APPROVED = approved\nREPORT \" Approved \" AS Verdict TRUTH \"{{ APPROVED }}\"\n",
        )
        .expect("flow parses");
        let fake = Fake::new(&[]);
        let ctx = RunContext {
            entries: &[],
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);
        assert_eq!(
            res.verdicts.get(&(0, "Verdict".to_string())).copied(),
            Some(Verdict::Correct)
        );
    }

    /// A report with no `TRUTH` clause anywhere scores nothing at all, so every
    /// existing report is byte-identical.
    #[test]
    fn a_report_without_a_truth_clause_records_no_verdicts() {
        let flow = parse_flow("REPORT \"yes\" AS Verdict\n").expect("flow parses");
        let fake = Fake::new(&[]);
        let ctx = RunContext {
            entries: &[],
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);
        assert!(res.verdicts.is_empty() && res.truths.is_empty());
    }

    /// A column *without* `IMAGE` is never resolved, however picture-like its
    /// values look — the clause is the only thing that turns text into a
    /// picture, so a report never pays for IO it didn't ask for.
    #[test]
    fn a_column_without_the_clause_resolves_no_images() {
        let dir = tmpdir("noimages");
        std::fs::write(dir.join("a.png"), crate::report::image::tests::png_1x1()).unwrap();
        let flow =
            parse_flow("FOR SHOT IN FILES \".\" MATCH \"*.png\"\n    REPORT SHOT AS Frame\nEND\n")
                .expect("flow parses");
        let fake = Fake::new(&[]);
        let ctx = RunContext {
            entries: &[],
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: Some(dir.clone()),
            runner: &fake,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let res = run_flow(&flow, &ctx);
        assert!(res.images.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The same, for a **bare** request and one of the opt-in timing
    /// intrinsics. A bare request suppresses `TimeSetup` unless SHOW asks for
    /// it, and a loop-level `BASELINE(…) SHOW(…)` is just as much an ask: it
    /// exists precisely to put that field beside its baseline copy. Without
    /// this the documented clause silently produces no baseline column, which
    /// is the bug `baseline_show` was added to fix — reintroduced for the
    /// opt-in fields.
    #[test]
    fn baseline_show_surfaces_an_opt_in_intrinsic_on_a_bare_request() {
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                raw_body: "{\"a\":1}".into(),
                duration_ms: 7,
                ..Default::default()
            },
        )]);
        let entries = [entry("r", &[])];
        let src = "FOR T IN ENVS BASELINE(\"prod\") SHOW(TimeSetup), COMPARISON(\"staging\")\n    REPORT REQUEST r AS proc\nEND\n";
        let res = run(
            src,
            &entries,
            &[],
            &[("prod", &[][..]), ("staging", &[][..])],
            &fake,
        );
        let cells = &res.rows[0].cells;
        assert!(
            cells.contains_key("proc.TimeSetup"),
            "the SHOWn field has to survive the opt-in filter: {:?}",
            cells.keys().collect::<Vec<_>>()
        );
        assert!(
            cells.contains_key("baseline.proc.TimeSetup"),
            "and the baseline copy has something to copy from: {:?}",
            cells.keys().collect::<Vec<_>>()
        );
        // The other opt-in intrinsics stay out of the way.
        assert!(!cells.contains_key("proc.TimeWait"));
    }

    /// `BASELINE(…) SHOW(Time)` on the loop must surface the intrinsic even
    /// though the request declares its own `[Reports]` field (which normally
    /// suppresses intrinsics): otherwise the finalize-phase copy has no
    /// `<alias>.Time` cell to work from and the clause silently does nothing.
    /// This is the documented tutorial example (§10.2).
    #[test]
    fn baseline_show_surfaces_the_intrinsic_on_a_request_with_declared_fields() {
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                raw_body: "{\"a\":1}".into(),
                duration_ms: 7,
                ..Default::default()
            },
        )]);
        let entries = [entry("r", &[("A", "jsonpath \"$.a\"")])];
        let src = "FOR T IN ENVS BASELINE(\"prod\") SHOW(Time), COMPARISON(\"staging\")\n    REPORT REQUEST r AS proc\nEND\n";
        let res = run(
            src,
            &entries,
            &[],
            &[("prod", &[][..]), ("staging", &[][..])],
            &fake,
        );
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("proc.Time"), Some(&"7".to_string()));
        assert_eq!(cells.get("baseline.proc.Time"), Some(&"7".to_string()));
        // The other intrinsics stay suppressed - only the SHOWn one comes back.
        assert_eq!(cells.get("proc.HttpStatus"), None);
        assert_eq!(cells.get("proc.Response"), None);
        // And it must reach the rendered columns, not just the row model.
        let flow = parse_flow(src).unwrap();
        let cols = res.resolved_columns(&flow.header);
        let headers: Vec<&str> = cols.iter().map(|c| c.header.as_str()).collect();
        assert!(
            headers.contains(&"baseline.proc.Time"),
            "columns were {headers:?}"
        );
    }

    #[test]
    fn worked_ex6_hide_removes_any_field() {
        // Based on worked_ex5 with HIDE(A) → A is removed regardless of source.
        let fake = Fake::new(&[(
            "r",
            Canned {
                status: 200,
                raw_body: "{\"a\":1,\"b\":2}".into(),
                ..Default::default()
            },
        )]);
        let entries = [entry("r", &[("A", "jsonpath \"$.a\"")])];
        let res = run(
            "REPORT REQUEST r SHOW(Response) HIDE(A) WITH\n    B: jsonpath \"$.b\"\nEND\n",
            &entries,
            &[],
            &[],
            &fake,
        );
        let cells = &res.rows[0].cells;
        assert_eq!(cells.get("r.A"), None, "A removed by HIDE");
        // Response (SHOW-added intrinsic) and B (WITH) survive.
        assert!(cells.contains_key("r.Response"));
        assert_eq!(cells.get("r.B"), Some(&"2".to_string()));
        assert_eq!(res.column_order, vec!["r.Response", "r.B"]);
    }
}

#[cfg(test)]
mod helper_collection_tests {
    use super::*;
    use crate::report::flow::split_collection_ref;

    fn e(title: &str) -> HurlEntry {
        HurlEntry {
            title: title.to_string(),
            method: "GET".into(),
            url: "http://x".into(),
            ..Default::default()
        }
    }

    #[test]
    fn an_alias_is_split_off_the_reference() {
        assert_eq!(
            split_collection_ref("./helpers.hurl AS helpers"),
            ("./helpers.hurl", Some("helpers"))
        );
        assert_eq!(
            split_collection_ref("git:origin/qa/shared.hurl as shared"),
            ("git:origin/qa/shared.hurl", Some("shared"))
        );
    }

    /// A path that merely *contains* "as" is not an alias declaration — the
    /// keyword has to stand alone as its own word.
    #[test]
    fn a_path_containing_as_is_left_alone() {
        assert_eq!(
            split_collection_ref("./as-built/api.hurl"),
            ("./as-built/api.hurl", None)
        );
        assert_eq!(
            split_collection_ref("./my report.hurl"),
            ("./my report.hurl", None)
        );
    }

    #[test]
    fn collections_lists_the_primary_first_then_helpers() {
        let flow = crate::report::parser::parse_flow(
            "# collection: ./api.hurl\n# collection: ./helpers.hurl AS h\n\nREQUEST a\n",
        )
        .expect("parses");
        let cols = flow.header.collections();
        assert_eq!(cols.len(), 2);
        assert_eq!(
            cols[0],
            crate::report::flow::CollectionRef {
                reference: "./api.hurl",
                alias: None
            }
        );
        assert_eq!(cols[1].alias, Some("h"));
        // `collection()` still answers with the primary, alias stripped.
        assert_eq!(flow.header.collection(), Some("./api.hurl"));
    }

    #[test]
    fn a_qualified_name_resolves_within_its_helper() {
        let primary = [e("upload")];
        let helpers = [HelperCollection {
            alias: "h".into(),
            entries: vec![e("fetch_frame")],
        }];
        assert_eq!(
            resolve_qualified(&primary, &helpers, "h/fetch_frame").map(|e| &e.title),
            Some(&"fetch_frame".to_string())
        );
        // Without the alias it isn't reachable — helpers are opt-in by name.
        assert!(resolve_qualified(&primary, &helpers, "fetch_frame").is_none());
        assert!(resolve_qualified(&primary, &helpers, "upload").is_some());
    }

    /// End to end: a report that calls a helper request produces its row, with
    /// the helper's entry actually sent.
    #[test]
    fn a_flow_runs_a_request_from_a_helper_collection() {
        use std::sync::Mutex;
        struct Recorder(Mutex<Vec<String>>);
        impl EntryRunner for Recorder {
            fn run(&self, base: &HurlEntry, _vars: &HashMap<String, String>) -> RunOutput {
                self.0.lock().unwrap().push(base.title.clone());
                RunOutput {
                    generated: Default::default(),
                    entries: vec![EntryOutcome {
                        entry_index: 0,
                        superseded: false,
                        method: base.method.clone(),
                        url: base.url.clone(),
                        status: 200,
                        status_text: String::new(),
                        headers: Vec::new(),
                        body: String::new(),
                        raw_body: String::new(),
                        asserts: Vec::new(),
                        captures: Vec::new(),
                        duration_ms: 0,
                        setup_ms: 0,
                        wait_ms: 0,
                        download_ms: 0,
                        ok: true,
                        error: None,
                    }],
                    error: None,
                }
            }
        }
        let flow = crate::report::parser::parse_flow(
            "# collection: ./api.hurl\n# collection: ./h.hurl AS h\n\nREPORT REQUEST h/fetch_frame\n",
        )
        .expect("parses");
        let primary = [e("upload")];
        let helpers = [HelperCollection {
            alias: "h".into(),
            entries: vec![e("fetch_frame")],
        }];
        let runner = Recorder(Mutex::new(Vec::new()));
        let ctx = RunContext {
            entries: &primary,
            helpers: &helpers,
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &runner,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let result = run_flow(&flow, &ctx);
        assert_eq!(
            *runner.0.lock().unwrap(),
            vec!["fetch_frame".to_string()],
            "the helper's own entry was sent"
        );
        assert_eq!(result.rows.len(), 1);
    }

    /// `/` is also the virtual-folder separator, so a prefix that isn't a
    /// declared alias must still be read as part of a title.
    #[test]
    fn an_undeclared_prefix_is_still_a_folder_path() {
        let primary = [e("auth/login")];
        let helpers = [HelperCollection {
            alias: "h".into(),
            entries: vec![e("login")],
        }];
        assert!(resolve_qualified(&primary, &helpers, "auth/login").is_some());
    }
}

/// A `WITH` field (or a `[Reports]` field) may alias a timing intrinsic under a
/// name of its own. The run records those columns so the comparison phase can
/// leave them out of the diff — see
/// [`crate::report::model::ReportResult::timing_columns`].
#[cfg(test)]
mod timing_column_tests {
    use super::*;
    use std::sync::Mutex;

    struct Timed(Mutex<Vec<u64>>);
    impl EntryRunner for Timed {
        fn run(&self, base: &HurlEntry, _vars: &HashMap<String, String>) -> RunOutput {
            // A different duration on each call, which is what makes an
            // unexcluded time column differ on every comparison.
            let mut n = self.0.lock().unwrap();
            let ms = 100 + n.len() as u64;
            n.push(ms);
            RunOutput {
                generated: Default::default(),
                entries: vec![EntryOutcome {
                    entry_index: 0,
                    superseded: false,
                    method: base.method.clone(),
                    url: base.url.clone(),
                    status: 200,
                    status_text: String::new(),
                    headers: Vec::new(),
                    body: "{\"verdict\":\"CLEAR\"}".into(),
                    raw_body: "{\"verdict\":\"CLEAR\"}".into(),
                    asserts: Vec::new(),
                    captures: Vec::new(),
                    duration_ms: ms,
                    setup_ms: 1,
                    wait_ms: 2,
                    download_ms: 3,
                    ok: true,
                    error: None,
                }],
                error: None,
            }
        }
    }

    fn run(src: &str) -> ReportResult {
        let flow = crate::report::parser::parse_flow(src).expect("parses");
        let entries = [HurlEntry {
            title: "face".into(),
            method: "GET".into(),
            url: "http://x".into(),
            ..Default::default()
        }];
        let runner = Timed(Mutex::new(Vec::new()));
        let ctx = RunContext {
            entries: &entries,
            helpers: &[],
            base_vars: HashMap::new(),
            named_envs: Default::default(),
            root: None,
            runner: &runner,
            strings: crate::i18n::Strings::english(),
            params: Default::default(),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        run_flow(&flow, &ctx)
    }

    #[test]
    fn a_with_field_aliasing_a_time_is_recorded_as_a_timing_column() {
        let result = run(concat!(
            "# collection: ./api.hurl\n\n",
            "REPORT REQUEST face AS f WITH\n",
            "    \"Response Time\": Time STATISTICS(MEAN, MEDIAN)\n",
            "    Setup: TimeSetup\n",
            "    Verdict: jsonpath \"$.verdict\"\n",
            "END\n",
        ));
        let mut cols: Vec<&str> = result.timing_columns.iter().map(String::as_str).collect();
        cols.sort();
        assert_eq!(
            cols,
            vec!["f.Response Time", "f.Setup"],
            "both aliased times are recorded, and nothing else is"
        );
        // The values really are the timings, not something that merely looks
        // like one.
        assert_eq!(result.rows[0].cells["f.Response Time"], "100");
        assert_eq!(result.rows[0].cells["f.Setup"], "1");
    }

    /// Only the *timing* intrinsics. A renamed status is a genuine difference
    /// when it differs, so it stays in the diff.
    #[test]
    fn a_renamed_status_is_not_a_timing_column() {
        let result = run(concat!(
            "# collection: ./api.hurl\n\n",
            "REPORT REQUEST face AS f WITH\n",
            "    Status: HttpStatus\n",
            "    Body: Response\n",
            "END\n",
        ));
        assert!(
            result.timing_columns.is_empty(),
            "{:?}",
            result.timing_columns
        );
    }

    /// A field written under a name of its own records what it was renamed
    /// from. Without that, a comparison's copied baseline column — which is
    /// named after the *query* — has nothing to pair it back up with, and the
    /// two halves of one measurement are stated columns apart.
    #[test]
    fn a_renamed_field_records_the_query_it_came_from() {
        let result = run(concat!(
            "# collection: ./api.hurl\n\n",
            "REPORT REQUEST face AS f WITH\n",
            "    \"Response Time\": TimeWait STATISTICS(MEAN)\n",
            "    Status: HttpStatus\n",
            "    Verdict: jsonpath \"$.verdict\"\n",
            "END\n",
        ));
        assert_eq!(
            result.column_sources.get("f.Response Time"),
            Some(&"TimeWait".to_string())
        );
        // Not only timings: any field renamed from its query is recorded, so a
        // `SHOW(HttpStatus)` copy pairs with a renamed status just as well.
        assert_eq!(
            result.column_sources.get("f.Status"),
            Some(&"HttpStatus".to_string())
        );
        // And a query that is not an intrinsic at all is still a rename.
        assert_eq!(
            result.column_sources.get("f.Verdict"),
            Some(&"jsonpath \"$.verdict\"".to_string())
        );
    }
}
