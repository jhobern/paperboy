//! Framework-agnostic request logic shared by the GUI and the terminal UI:
//! app-level default variables (`AppVars`) and the Hurl-collection request
//! building / running, so both front-ends behave identically.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::collection::Collection;
use crate::environment::{EnvUpdate, Environment, ValueSource, substitute};
use crate::generators::GenError;
use crate::http::ApiResponse;
use crate::hurl::{
    EntryOutcome, FormField, HurlEntry, KvRow, RunOutput, RunStatus, collection_to_hurl,
    expand_base64_form_fields, run_hurl, stage_out_of_scope_form_files,
};

/// The top-bar Base URL. It seeds the URL field when composing a new request,
/// but is intentionally NOT injected as a `{{ BASE_URL }}` substitution
/// variable — `BASE_URL` must come from the environment (or a capture) so that
/// `{{ BASE_URL }}` stays unresolved when the environment doesn't define it.
#[derive(Clone)]
pub struct AppVars {
    pub base_url: String,
}

impl Default for AppVars {
    fn default() -> Self {
        Self {
            base_url: "http://127.0.0.1:8080".to_string(),
        }
    }
}

/// Build the variable map used to substitute `{{ VAR }}` placeholders: the
/// collection's environment file, then values captured from prior responses
/// (each layer overrides the previous, so a fresh capture wins). The top-bar
/// Base URL is deliberately excluded — `{{ BASE_URL }}` resolves only when the
/// environment (or a capture) supplies `BASE_URL`.
pub fn collection_vars(
    env: Option<&Environment>,
    captures: &HashMap<String, String>,
) -> HashMap<String, String> {
    let mut vars = HashMap::new();
    if let Some(env) = env {
        for v in &env.vars {
            vars.insert(v.key.clone(), v.value.clone());
        }
    }
    for (k, v) in captures {
        vars.insert(k.clone(), v.clone());
    }
    vars
}

/// How a `{{ VAR }}` substitution should be coloured, reflecting whether its
/// value is available yet. Drives both the request preview / list colouring and
/// the environment-panel status dot so they agree.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SubstKind {
    /// A plain literal environment value (shown substituted, cyan).
    Literal,
    /// Resolved from an external source — env var, 1Password, SSM — or an
    /// initialised capture (shown substituted, green).
    Loaded,
    /// A secret reference still being fetched in the background (kept as
    /// `{{ VAR }}`, orange).
    Pending,
    /// Failed to resolve, or a capture not yet initialised from a response
    /// (kept as `{{ VAR }}`, red).
    Failed,
    /// Produced by the request's `# [Gen]` block at send time.
    ///
    /// Kept as `{{ VAR }}` rather than substituted, because the value doesn't
    /// exist yet and inventing one for the preview would mean a new random
    /// number or timestamp on every frame — a flickering preview that also
    /// wouldn't be what gets sent. Coloured as loaded, since it *will* have a
    /// value; a row that can't evaluate is reported separately (see
    /// [`generator_problems`]).
    Computed,
    /// Referenced by the request but defined nowhere at all — no environment
    /// variable, no `[Captures]` name, no captured value (kept as `{{ VAR }}`,
    /// red).
    ///
    /// Kept apart from [`SubstKind::Failed`] because the two ask for different
    /// things: a failed variable exists and can be retried, while an undefined
    /// one is usually a typo or a missing environment and has to be *added*.
    /// Before this existed an undefined placeholder matched nothing in the
    /// substitution map and was drawn as ordinary body text, so the one kind of
    /// broken variable the user could do nothing about was also the only one
    /// that looked completely fine.
    Undefined,
}

/// How one referenced variable should be rendered when substituted.
pub struct SubstInfo {
    /// `Some(value)` to substitute the value; `None` to keep the `{{ VAR }}`
    /// placeholder (its value isn't available yet).
    pub shown: Option<String>,
    pub kind: SubstKind,
}

/// Classify every variable a collection's requests might reference, so
/// `{{ VAR }}` placeholders can be substituted and colour-coded by whether they
/// are loaded. Resolution order (later wins): collection `[Captures]` names
/// (not-yet-captured → red) → environment variables → captured values (green).
/// Resolved secrets are shown masked; their real value is never exposed.
pub fn subst_map(col: &Collection, env: Option<&Environment>) -> HashMap<String, SubstInfo> {
    let mut out: HashMap<String, SubstInfo> = HashMap::new();

    // Every `[Captures]` name defined in the collection that hasn't produced a
    // value yet is "not initialised" → red placeholder.
    for e in &col.entries {
        for (name, _) in &e.captures {
            out.insert(
                name.clone(),
                SubstInfo {
                    shown: None,
                    kind: SubstKind::Failed,
                },
            );
        }
    }

    if let Some(env) = env {
        for v in &env.vars {
            let info = if v.loading {
                SubstInfo {
                    shown: None,
                    kind: SubstKind::Pending,
                }
            } else if v.resolved {
                match v.source {
                    ValueSource::Literal => SubstInfo {
                        shown: Some(v.value.clone()),
                        kind: SubstKind::Literal,
                    },
                    _ => SubstInfo {
                        shown: Some(v.display_value()),
                        kind: SubstKind::Loaded,
                    },
                }
            } else {
                SubstInfo {
                    shown: None,
                    kind: SubstKind::Failed,
                }
            };
            out.insert(v.key.clone(), info);
        }
    }

    // A capture that has produced a value is loaded → green (overrides env).
    for (k, val) in &col.captures {
        out.insert(
            k.clone(),
            SubstInfo {
                shown: Some(val.clone()),
                kind: SubstKind::Loaded,
            },
        );
    }

    // Names an entry's own `# [Gen]` block computes, applied *last* so they win
    // over `col.captures`. This branch merges a completed send's generated
    // values into `CaptureUpdate::values`, so from the first send onwards a
    // generator name is also present in `col.captures` with its value — and a
    // computed value must never be shown: it may be an HMAC of a secret (unlike
    // an environment secret, a capture is rendered in the clear), and the
    // preview would in any case be a lie, showing the *previous* send's nonce
    // while the next send computes a fresh one. Rendered as `{{name}}` in the
    // computed colour instead, whatever `col.captures` holds.
    for e in &col.entries {
        for (name, _) in &e.generators {
            out.insert(
                name.clone(),
                SubstInfo {
                    shown: None,
                    kind: SubstKind::Computed,
                },
            );
        }
    }

    out
}

/// The request text with every *known* `{{ VAR }}` replaced by its substituted
/// value (placeholders whose value isn't available are kept). Used to measure
/// the displayed length for horizontal-scroll clamping in the list.
pub fn subst_display(text: &str, map: &HashMap<String, SubstInfo>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        let Some(close_rel) = rest[open + 2..].find("}}") else {
            break;
        };
        let close = open + 2 + close_rel;
        let end = close + 2;
        let inner = rest[open + 2..close].trim();
        out.push_str(&rest[..open]);
        match map.get(inner).and_then(|i| i.shown.as_ref()) {
            Some(val) => out.push_str(val),
            None => out.push_str(&rest[open..end]),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// A header/cookie/query-param value together with its enabled flag, as it
/// appears in the Raw JSON editor. An **enabled** entry serializes as a bare
/// scalar (`"X-Foo": "bar"`) so the common case stays clean and hand-editable;
/// a **disabled** entry serializes as a `[value, false]` pair so the flag
/// survives a round trip through the editor. On parse it tolerates either
/// shape: any bare scalar (string, number, bool, null) is treated as enabled,
/// while a `[value, enabled?, desc?]` array carries an explicit flag
/// (defaulting to enabled when omitted) and an optional description.
#[derive(Clone)]
struct KvValue {
    value: String,
    enabled: bool,
    /// The row's description. Carried through so the Code view round-trips a
    /// note rather than silently dropping it on the way back.
    desc: String,
}

impl serde::Serialize for KvValue {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        // The plain-string form is kept for the overwhelmingly common
        // "enabled, no note" row, so the Code view stays readable; the array
        // grows a third element only when there is actually a note to carry.
        if self.enabled && self.desc.is_empty() {
            s.serialize_str(&self.value)
        } else if self.desc.is_empty() {
            (&self.value, self.enabled).serialize(s)
        } else {
            (&self.value, self.enabled, &self.desc).serialize(s)
        }
    }
}

impl<'de> serde::Deserialize<'de> for KvValue {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match Value::deserialize(d)? {
            Value::Array(arr) => KvValue {
                value: arr.first().map(value_as_text).unwrap_or_default(),
                enabled: arr.get(1).and_then(Value::as_bool).unwrap_or(true),
                desc: arr.get(2).map(value_as_text).unwrap_or_default(),
            },
            other => KvValue {
                value: value_as_text(&other),
                enabled: true,
                desc: String::new(),
            },
        })
    }
}

/// A header/cookie/query-param/basic-auth value. Serializes as a JSON string;
/// on parse it tolerantly coerces any hand-edited scalar (number, bool, null)
/// to text.
#[derive(Clone, Default)]
struct TextValue(String);

impl serde::Serialize for TextValue {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> serde::Deserialize<'de> for TextValue {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(TextValue(value_as_text(&Value::deserialize(d)?)))
    }
}

/// A JSON scalar as plain text: strings as-is, `null` as empty, anything else
/// via its JSON text.
fn value_as_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Form field `type`, lower-cased. Unknown or missing values parse as `Text`.
#[derive(Serialize, Default, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum FormKind {
    #[default]
    Text,
    File,
    #[serde(rename = "base64file")]
    Base64File,
}

impl<'de> serde::Deserialize<'de> for FormKind {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        Ok(match v.as_str() {
            Some("file") => FormKind::File,
            Some("base64file") => FormKind::Base64File,
            _ => FormKind::Text,
        })
    }
}

/// One `form_fields` entry (fields alphabetical, matching [`RequestJson`]).
#[derive(Serialize, Deserialize)]
struct FormFieldJson {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base64_prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    content_type: Option<String>,
    #[serde(default)]
    key: TextValue,
    #[serde(rename = "type", default)]
    kind: FormKind,
    #[serde(default)]
    value: TextValue,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    enabled: bool,
    /// The field's note. Omitted from the JSON entirely when empty, which is
    /// almost always, so the Code view isn't cluttered by it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    desc: String,
}

fn default_true() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

impl From<&FormField> for FormFieldJson {
    fn from(f: &FormField) -> Self {
        Self {
            base64_prefix: f.base64_prefix.clone(),
            content_type: f.content_type.clone(),
            key: TextValue(f.key.clone()),
            kind: match f.kind {
                crate::hurl::FormFieldKind::File => FormKind::File,
                crate::hurl::FormFieldKind::Base64File => FormKind::Base64File,
                crate::hurl::FormFieldKind::Text => FormKind::Text,
            },
            value: TextValue(f.value.clone()),
            enabled: f.enabled,
            desc: f.desc.clone(),
        }
    }
}

impl From<FormFieldJson> for FormField {
    fn from(f: FormFieldJson) -> Self {
        Self {
            key: f.key.0,
            value: f.value.0,
            kind: match f.kind {
                FormKind::File => crate::hurl::FormFieldKind::File,
                FormKind::Base64File => crate::hurl::FormFieldKind::Base64File,
                FormKind::Text => crate::hurl::FormFieldKind::Text,
            },
            content_type: f.content_type,
            base64_prefix: f.base64_prefix,
            enabled: f.enabled,
            desc: f.desc,
        }
    }
}

/// `basic_auth` object; both fields default so a hand-edit dropping one still
/// parses.
#[derive(Serialize, Deserialize, Default)]
struct BasicAuthJson {
    #[serde(default)]
    pass: TextValue,
    #[serde(default)]
    user: TextValue,
}

/// Serde mirror of the Raw JSON editor's request shape. Fields are alphabetical
/// so the pretty output stays byte-identical to serde_json's default
/// `BTreeMap` ordering; header/cookie/param maps dedupe+sort keys; `body` is a
/// raw JSON value so JSON bodies inline while anything else stays a string.
#[derive(Serialize, Deserialize)]
struct RequestJson {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    basic_auth: Option<BasicAuthJson>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    body: Option<Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    cookies: BTreeMap<String, KvValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    form_fields: Vec<FormFieldJson>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    headers: BTreeMap<String, KvValue>,
    method: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    query_params: BTreeMap<String, KvValue>,
    url: String,
}

fn rows_to_map(rows: &[KvRow]) -> BTreeMap<String, KvValue> {
    rows.iter()
        .map(|r| {
            (
                r.key.clone(),
                KvValue {
                    value: r.value.clone(),
                    enabled: r.enabled,
                    desc: r.desc.clone(),
                },
            )
        })
        .collect()
}

fn map_to_rows(map: BTreeMap<String, KvValue>) -> Vec<KvRow> {
    map.into_iter()
        .map(|(key, kv)| KvRow {
            key,
            value: kv.value,
            enabled: kv.enabled,
            desc: kv.desc,
        })
        .collect()
}

/// Pretty-printed JSON of the request in its RAW, editable form: `{{ VAR }}`
/// placeholders are kept intact and basic auth is shown as a readable
/// `basic_auth` object (not an encoded header). The wire request is re-derived
/// (substituted + encoded) from the entry by [`resolve_entry`].
pub fn build_request_json(entry: &HurlEntry) -> String {
    let dto = RequestJson {
        basic_auth: entry.basic_auth.as_ref().map(|(user, pass)| BasicAuthJson {
            pass: TextValue(pass.clone()),
            user: TextValue(user.clone()),
        }),
        body: entry.body_src.as_deref().map(|raw| {
            serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_string()))
        }),
        cookies: rows_to_map(&entry.cookies),
        form_fields: entry.form_fields.iter().map(FormFieldJson::from).collect(),
        headers: rows_to_map(&entry.headers),
        method: entry.method.clone(),
        query_params: rows_to_map(&entry.queries),
        url: entry.url.clone(),
    };
    serde_json::to_string_pretty(&dto).unwrap_or_else(|_| "{}".into())
}

/// Parse the JSON from [`build_request_json`] back into a [`HurlEntry`],
/// carrying over the fields this view doesn't expose (`title`,
/// `expected_status`, `captures`, `asserts`, `user_added`) unchanged from
/// `base`. Errs on anything that isn't an object with a `method` and `url`.
pub fn apply_request_json(base: &HurlEntry, text: &str) -> Result<HurlEntry, String> {
    let dto: RequestJson = serde_json::from_str(text).map_err(|e| e.to_string())?;

    let body = match dto.body {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s),
        Some(v) => Some(serde_json::to_string_pretty(&v).unwrap_or_default()),
    };

    let mut entry = base.clone();
    entry.method = dto.method;
    entry.url = dto.url;
    entry.basic_auth = dto.basic_auth.map(|ba| (ba.user.0, ba.pass.0));
    entry.headers = map_to_rows(dto.headers);
    entry.cookies = map_to_rows(dto.cookies);
    entry.queries = map_to_rows(dto.query_params);
    entry.form_fields = dto.form_fields.into_iter().map(FormField::from).collect();
    entry.body_src = body;
    Ok(entry)
}

/// Which textual representation of a request the Main (Request) panel shows
/// by default, and copies whole when the panel has focus with nothing
/// selected: the pretty-printed JSON preview, or the actual Hurl text. An
/// app-wide preference (Settings → Preferences → Default Request View) that
/// applies to every request, not just the one currently selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum RequestView {
    Json,
    #[default]
    Hurl,
}

/// The wire request resolved for the selected entry: `{{ VAR }}` placeholders
/// substituted and basic auth encoded into an `Authorization` header.
pub struct ResolvedRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub cookies: Vec<(String, String)>,
    pub form_fields: Vec<FormField>,
    pub body: Option<String>,
}

/// Resolve one arbitrary `HurlEntry`'s `{{ VAR }}` placeholders against `vars`,
/// folding any `basic_auth` into an `Authorization` header. Callers pass the
/// entry they want (e.g. a collection's *selected* entry with the collection's
/// own vars); the report interpreter reuses it to resolve a request chosen by
/// name with its own scoped vars.
pub fn resolve_entry(entry: &HurlEntry, vars: &HashMap<String, String>) -> ResolvedRequest {
    let method = entry.method.clone();
    let url = substitute(&entry.url, vars);
    let mut headers: Vec<(String, String)> = entry
        .headers
        .iter()
        .filter(|r| r.enabled)
        .map(|r| (r.key.clone(), substitute(&r.value, vars)))
        .collect();
    if let Some((user, pass)) = &entry.basic_auth {
        let cred = STANDARD.encode(format!(
            "{}:{}",
            substitute(user, vars),
            substitute(pass, vars)
        ));
        headers.push(("Authorization".to_string(), format!("Basic {cred}")));
    }
    let cookies: Vec<(String, String)> = entry
        .cookies
        .iter()
        .filter(|r| r.enabled)
        .map(|r| (substitute(&r.key, vars), substitute(&r.value, vars)))
        .collect();
    let form_fields: Vec<FormField> = entry
        .form_fields
        .iter()
        .filter(|f| f.enabled)
        .map(|f| FormField {
            key: substitute(&f.key, vars),
            value: substitute(&f.value, vars),
            kind: f.kind,
            content_type: f.content_type.as_deref().map(|ct| substitute(ct, vars)),
            base64_prefix: f.base64_prefix.as_deref().map(|p| substitute(p, vars)),
            enabled: f.enabled,
            desc: String::new(),
        })
        .collect();

    // Resolving builds the request that actually goes out, so the comments
    // come off here and never reach the wire.
    let body = entry.body_wire().as_deref().map(|b| substitute(b, vars));
    ResolvedRequest {
        method,
        url,
        headers,
        cookies,
        form_fields,
        body,
    }
}

/// The result of running the collection's selected entry, routed back to its
/// collection: captured values (if any) plus a snapshot of the response
/// actually received, so it can be remembered per-entry (see
/// `HurlEntry::last_response`) rather than only in the shared "live" state.
pub struct CaptureUpdate {
    pub col_id: u64,
    pub entry_idx: usize,
    /// Whether the runner considered this entry a pass (status expectation,
    /// asserts and transport all satisfied) — mirrors `EntryOutcome::ok`, so
    /// the front-end can stamp the entry's pass/fail marker without re-deriving
    /// it from the response.
    pub ok: bool,
    pub values: HashMap<String, String>,
    pub response: ApiResponse,
}

/// The result of a "Run All" (Alt+F5) pass over an entire collection, routed
/// back to its collection on the main thread.
#[derive(Clone)]
pub struct BatchRunUpdate {
    pub col_id: u64,
    /// Per-entry pass/fail, in the same order as `Collection::entries`.
    /// `None` for an entry the runner never reached (e.g. the whole file
    /// failed to parse before any entry ran).
    pub results: Vec<Option<bool>>,
    /// Every value captured across the whole run, merged in entry order (a
    /// later entry's capture of the same name wins) — the exact multi-entry
    /// equivalent of the single-entry `CaptureUpdate::values`.
    pub captures: HashMap<String, String>,
    /// Per-entry response snapshot, in the same order as `Collection::entries`
    /// and `results`. `None` for an entry the runner never reached — its
    /// previous `HurlEntry::last_response` (if any) is left untouched rather
    /// than cleared, since that's still the last response actually received
    /// for it.
    pub responses: Vec<Option<ApiResponse>>,
    /// The entry Hurl is currently retrying, if any: its position in `results`,
    /// the attempt being made, and how many attempts the request allows. `None` once that entry produces an outcome.
    pub retrying: Option<(usize, usize, crate::hurl::RetryLimit)>,
}

/// Build the Hurl entry to run for the selected entry, honoring an edited
/// request-JSON buffer for the request line/headers/body while keeping the
/// entry's `[Captures]`/`[Asserts]` (which the JSON model doesn't carry).
/// Returned unserialized (rather than as Hurl text directly) so the caller
/// can stage any out-of-scope `[Form]`/`[Multipart]` file fields first (see
/// [`stage_out_of_scope_form_files`]).
/// Build the concrete `HurlEntry` to run from a `base` entry and its already
/// resolved request line/headers/body/form fields, keeping the base's
/// `[Query]`/`[Captures]`/`[Asserts]`/`[Reports]`/expected-status metadata.
/// Shared by [`run_content`] and the report interpreter so both assemble the
/// run entry identically.
pub(crate) fn to_run_entry(base: &HurlEntry, resolved: ResolvedRequest) -> HurlEntry {
    let is_multipart = resolved
        .form_fields
        .iter()
        .any(|form| form.kind.is_multipart());
    HurlEntry {
        // Stamped when the collection adopts these entries as its baseline.
        uid: 0,
        unparsed: None,
        title: String::new(),
        method: resolved.method,
        url: resolved.url,
        headers: resolved
            .headers
            .iter()
            .map(|(k, v)| KvRow::new(k.clone(), v.clone()))
            .collect(),
        basic_auth: None, // already encoded into `headers` by resolve_entry
        form_fields: resolved.form_fields,
        is_multipart,
        queries: base.queries.clone(),
        cookies: resolved
            .cookies
            .iter()
            .map(|(k, v)| KvRow::new(k.clone(), v.clone()))
            .collect(),
        // Per-request `[Options]` (retry, insecure, delay, …) genuinely affect
        // the run, so carry them through to the executed entry.
        options: base.options.clone(),
        body_src: resolved.body,
        expected_status: base.expected_status,
        // Expected response version/headers/body are real (implicit) asserts in
        // the source `.hurl`, so preserve them on the run entry too — dropping
        // them would silently skip assertions the request author wrote.
        response_version: base.response_version.clone(),
        response_headers: base.response_headers.clone(),
        response_body: base.response_body.clone(),
        captures: base.captures.clone(),
        asserts: base.asserts.clone(),
        reports: base.reports.clone(),
        // Generators have already been evaluated into the variable set by
        // `effective_vars_reporting`, and their placeholders are ordinary `{{name}}`
        // references that Hurl resolves from it. Carrying the definitions onto
        // the run entry would re-emit the block as a comment in text nobody
        // reads back, and risk them being evaluated twice.
        generators: Vec::new(),
        // A transient copy that's only executed, never serialized — comments
        // don't affect the run.
        comments: Vec::new(),
        user_added: base.user_added,
        modified: base.modified,
        baseline: None,
        last_run: base.last_run,
        last_response: None,
        retry_attempt: None,
    }
}

/// The variables a request actually runs with: those it is given, plus its own
/// declared parameter defaults, plus its `# [Gen]` rows evaluated over both.
/// Also returns whatever went wrong in the block, so the caller can say so
/// (see [`generator_problems`]) rather than sending a request whose signature
/// is still `{{sig}}`.
///
/// A computed value needs no separate secret handling even when it is derived
/// from one: it is only ever put into this map, which goes to `run_hurl` as
/// variables and is dropped afterwards. It reaches no preview (a generator name
/// renders as [`SubstKind::Computed`], keeping its braces rather than showing a
/// value) and no `state.json`. That is the same transient path a resolved
/// `op://` secret already takes, so an HMAC of a secret is no more exposed than
/// the secret was.
pub fn effective_vars_reporting<'a>(
    base: &HurlEntry,
    vars: &'a HashMap<String, String>,
    file_root: Option<&std::path::Path>,
) -> (Cow<'a, HashMap<String, String>>, Vec<GenError>) {
    // The source is told which request it is working for, so a block can sign
    // or record what is about to be sent (`body()`, `url()`, `header(..)`).
    effective_vars_with(
        base,
        vars,
        &crate::generators::SystemSource::for_request(crate::generators::RequestFacts::of(base))
            .with_file_root(file_root),
    )
}

/// [`effective_vars_reporting`] against a chosen world, so a caller that is
/// only asking whether the block *would* work can use
/// [`crate::generators::DryRunSource`] and leave the counters where it found
/// them.
pub fn effective_vars_with<'a>(
    base: &HurlEntry,
    vars: &'a HashMap<String, String>,
    src: &dyn crate::generators::GenSource,
) -> (Cow<'a, HashMap<String, String>>, Vec<GenError>) {
    let defaults = base.variable_defaults();
    if defaults.is_empty() && base.generators.is_empty() {
        return (Cow::Borrowed(vars), Vec::new());
    }
    let mut merged = vars.clone();
    for (name, value) in defaults {
        if merged.contains_key(&name) {
            continue;
        }
        let value = substitute(&value, &merged);
        merged.insert(name, value);
    }
    // Evaluated last so a generator may read a declared parameter, and bound
    // over anything of the same name: a row that computes `nonce` is a
    // statement that *this* is where `nonce` comes from.
    let errors = crate::generators::expand(&base.generators, &mut merged, src);
    (Cow::Owned(merged), errors)
}

/// Remove the `variable:` rows from a run entry's `[Options]`, having already
/// folded them into the variable set via [`effective_vars_reporting`].
///
/// Left in, they would undo the default semantics for everything
/// [`resolve_entry`] does not substitute in Rust — `[Captures]` and `[Asserts]`
/// templates are resolved by Hurl itself, and Hurl treats the option as an
/// assignment that beats the passed-in variables. A report binding `FILE` would
/// then see its value in the URL and the request's sample value in an assert,
/// which is the sort of half-applied override that takes a day to find.
///
/// Dropping them also closes the documented oddity that a `variable:` option
/// leaks into *subsequent* entries of the same file, unlike every other option.
pub(crate) fn strip_variable_options(entry: &mut HurlEntry) {
    entry
        .options
        .retain(|r| !(r.enabled && r.key.trim().eq_ignore_ascii_case("variable")));
}

/// The whole-file counterpart of [`strip_variable_options`]: drop only the
/// `variable:` rows whose name the caller has **already bound**, and report
/// whether anything was removed.
///
/// A whole-collection run (the TUI's "Run All" in batch mode, `paperboy -c …`)
/// hands the serialized file to Hurl without resolving it in Rust first, so
/// Hurl applies the remaining defaults itself — which is exactly what is wanted
/// for a name nobody bound. Removing just the bound ones therefore produces the
/// same "default unless overridden" reading as the single-request path, with no
/// second implementation of the precedence rule.
///
/// One residual difference is Hurl's, not ours: a surviving default still leaks
/// into the entries *after* it in the same file (the documented exception to
/// per-entry options). That is what a hand-written `.hurl` does today, so it is
/// left alone rather than silently changed.
pub fn strip_bound_variable_options(
    entries: &mut [HurlEntry],
    vars: &HashMap<String, String>,
) -> bool {
    let mut stripped = false;
    for entry in entries {
        let bound: Vec<String> = entry
            .variable_defaults()
            .into_iter()
            .filter(|(name, _)| vars.contains_key(name))
            .map(|(name, _)| name)
            .collect();
        if bound.is_empty() {
            continue;
        }
        entry.options.retain(|r| {
            let is_bound_default = r.enabled
                && r.key.trim().eq_ignore_ascii_case("variable")
                && r.value
                    .split_once('=')
                    .is_some_and(|(name, _)| bound.iter().any(|b| b == name.trim()));
            !is_bound_default
        });
        stripped = true;
    }
    stripped
}

/// Run one already-chosen `base` entry with `vars` through the full per-request
/// pipeline used for a normal single-request send — base64-form expansion →
/// out-of-scope form-file staging → content-length defaulting → `to_hurl` →
/// [`run_hurl`] — and return the raw [`RunOutput`]. Front-end agnostic (no
/// `ApiResponse`/threads), so both [`run_collection`] and the report interpreter
/// execute a request through exactly the same code path.
///
/// `extra_captures` are appended to the entry's `[Captures]` before running
/// (used by the report interpreter to evaluate `[Reports]`/`WITH` fields as
/// transient captures); pass an empty slice for a plain send. A base64/staging
/// failure is surfaced as `RunOutput { entries: [], error: Some(..) }`.
pub fn run_resolved_entry(
    base: &HurlEntry,
    vars: &HashMap<String, String>,
    file_root: Option<&std::path::Path>,
    extra_captures: &[(String, String)],
) -> RunOutput {
    run_resolved_entry_reporting(base, vars, file_root, extra_captures).0
}

/// [`run_resolved_entry`], also handing back what the request's `# [Gen]` block
/// computed for *this* send, and the rows that failed to compute.
///
/// A generator is the pre-request script's job: a request that signs itself
/// computes a `nonce` the request after it is expected to echo. Re-evaluating
/// the block to find that value would produce a different `uuid` and a later
/// `timestamp` than the one actually sent, so the values have to travel out of
/// the send that made them. The caller merges them where captures go
/// ([`CaptureUpdate::values`]), which is memory only — a computed value still
/// reaches no `state.json`, since it may be an HMAC of a secret and is in any
/// case usually good for one request.
pub fn run_resolved_entry_reporting(
    base: &HurlEntry,
    vars: &HashMap<String, String>,
    file_root: Option<&std::path::Path>,
    extra_captures: &[(String, String)],
) -> (RunOutput, HashMap<String, String>, Vec<GenError>) {
    run_resolved_entry_watching(base, vars, file_root, extra_captures, |_, _, _| {})
}

/// [`run_resolved_entry_reporting`], plus a hook called as each attempt at the
/// request starts — see [`crate::hurl::run::run_hurl_watching`]. A send that is
/// retried says nothing at all until the poll settles, so a front-end that
/// wants to show what the wait is for has to be told as it happens.
pub fn run_resolved_entry_watching(
    base: &HurlEntry,
    vars: &HashMap<String, String>,
    file_root: Option<&std::path::Path>,
    extra_captures: &[(String, String)],
    on_attempt: impl FnMut(usize, usize, crate::hurl::RetryLimit),
) -> (RunOutput, HashMap<String, String>, Vec<GenError>) {
    // Declared parameters are resolved *here*, not left to Hurl's own late
    // binding, because everything downstream works on resolved text: an
    // unresolved `{{FILE}}` in a `[Multipart]` file path would reach
    // `stage_out_of_scope_form_files` as a literal filename, fail to stage, and
    // then be rejected by Hurl's file sandbox when it finally did resolve.
    // Text the file could not be read at has no method, URL or body to send.
    // Handing it to the runner would produce a parse error naming a line
    // number in a document the user never sees, so say what is actually wrong.
    if base.is_unreadable() {
        return (
            RunOutput {
                entries: vec![],
                error: Some(UNREADABLE_REQUEST_ERROR.to_string()),
                generated: HashMap::new(),
            },
            HashMap::new(),
            Vec::new(),
        );
    }
    let (vars, gen_errors) = effective_vars_reporting(base, vars, file_root);
    // A failed `[Gen]` row is left unbound, so going on would send the request
    // with `{{sig}}` where the signature should be — a 401 whose cause is three
    // screens away. The interactive send refuses for this reason; a report run
    // has to refuse too, or the one path nobody is watching becomes the one
    // that lies. Reported in English like `UNREADABLE_REQUEST_ERROR`: this is
    // the front-end-agnostic layer and has no `Strings`, and the alternative —
    // a `RunOutput` that carries the errors structurally — is a wider change
    // than the message is worth.
    if !gen_errors.is_empty() {
        let english = crate::i18n::Strings::for_language(&crate::i18n::Language::English);
        return (
            RunOutput {
                entries: vec![],
                error: Some(crate::i18n::summarise_gen_errors(&english, &gen_errors).join("; ")),
                generated: HashMap::new(),
            },
            HashMap::new(),
            gen_errors,
        );
    }
    // Read off the block's results *before* the borrow of `vars` ends: these
    // are the values this send actually used, not what a second evaluation
    // would produce.
    let generated: HashMap<String, String> = base
        .generators
        .iter()
        .filter_map(|(name, _)| vars.get(name).map(|v| (name.clone(), v.clone())))
        .collect();
    let resolved = resolve_entry(base, &vars);
    let mut run_entry = to_run_entry(base, resolved);
    run_entry.captures.extend(extra_captures.iter().cloned());
    strip_variable_options(&mut run_entry);

    let mut entries = [run_entry];
    if let Err(e) = expand_base64_form_fields(&mut entries, file_root) {
        return (
            RunOutput {
                entries: vec![],
                error: Some(format!("Base64 file error: {e}")),
                generated: generated.clone(),
            },
            generated,
            Vec::new(),
        );
    }
    let staged_dir = stage_out_of_scope_form_files(&mut entries, file_root).unwrap_or_default();
    let mut run_entry = entries.into_iter().next().unwrap();
    run_entry.ensure_run_content_length();
    let run_root = staged_dir.as_deref().or(file_root);

    let content = run_entry.to_hurl();
    let mut out = crate::hurl::run::run_hurl_watching(&content, &vars, run_root, on_attempt);
    if let Some(dir) = &staged_dir {
        let _ = std::fs::remove_dir_all(dir);
    }
    // The block's results travel with the result as well as beside it. The
    // tuple is read by the front-ends, which want the generated values to show
    // the user; the field is read by anything holding only a `RunOutput` —
    // notably the report interpreter, which threads them forward exactly as it
    // threads captures, so `{{step.sid}}` names the value this send used.
    out.generated = generated.clone();
    (out, generated, Vec::new())
}

/// Why a request that could not be read cannot be sent. Front-end agnostic, so
/// the terminal, the GUI and the report interpreter all say the same thing.
pub const UNREADABLE_REQUEST_ERROR: &str = "This request could not be read from the file, so there is nothing to send. \
     Open it in Raw Mode (Shift+H) to repair the Hurl text.";

/// Human-readable error for the one request shape that must never be sent: a
/// `[Form]`/`[Multipart]` section together with a raw body.
///
/// Hurl builds both onto the same libcurl handle, so the body overwrites the
/// form and the fields never leave the machine — while the `Content-Type` is
/// still chosen from the form, so the body goes out mislabelled. Nothing
/// errors: the request returns a perfectly good response to something the user
/// never asked for. Both front-ends refuse such a request before it gets here
/// (see [`body_form_conflicts`]); this is the backstop for every other caller,
/// and for a `.hurl` edited by hand.
const BODY_FORM_CONFLICT_ERROR: &str = "Can't send: a request can't have both a Body and Form/Multipart fields (Hurl sends the body and silently drops the fields) — remove one.";

/// Run the collection's selected entry on a background thread via the Hurl
/// runner, mapping the result (status, body, headers, `[Asserts]`, error) into
/// the shared `ApiResponse` (used for the "in flight" spinner while sending)
/// **and** returning a `Receiver` that carries the same finished response
/// (plus any captured values) tagged with the collection id and the entry's
/// index, so [`drain_capture_updates`] can remember it as that specific
/// entry's [`HurlEntry::last_response`]. Returns `None` when the request
/// can't be built at all (e.g. the Body/Form conflict) — nothing ran, so
/// there's nothing to route back.
pub fn run_collection(
    col: &Collection,
    env: Option<&Environment>,
    state: Arc<Mutex<ApiResponse>>,
) -> Option<Receiver<CaptureUpdate>> {
    let base = col.entries.get(col.selected_entry)?;
    if base.body_form_conflict() {
        let mut r = state.lock().unwrap();
        r.loading = false;
        r.error = BODY_FORM_CONFLICT_ERROR.to_string();
        return None;
    }
    let base = base.clone();
    let vars = collection_vars(env, &col.captures);
    let col_id = col.id;
    let entry_idx = col.selected_entry;
    let file_root = col
        .path
        .as_ref()
        .and_then(|p| p.parent().map(std::path::PathBuf::from));

    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        // The whole per-request pipeline (base64-form expansion, out-of-scope
        // form-file staging, content-length defaulting, serialize + run) lives
        // in the shared, front-end-agnostic `run_resolved_entry` so this send
        // and the report interpreter stay in exact lockstep. A base64/staging
        // failure comes back as `RunOutput { entries: [], error }` and surfaces
        // via the `None` arm below.
        let watch = Arc::clone(&state);
        let (out, generated, gen_errors) = run_resolved_entry_watching(
            &base,
            &vars,
            file_root.as_deref(),
            &[],
            |_, attempt, limit| {
                if attempt == 0 {
                    return;
                }
                if let Ok(mut r) = watch.lock() {
                    r.retry_attempt = Some((attempt, limit));
                }
            },
        );
        let mut r = state.lock().unwrap();
        r.loading = false;
        // The wait is over however it ended, so the hint goes with it.
        r.retry_attempt = None;
        // Kept structurally as well as in `error`: only the front-end knows
        // the language, and "Request error:" is the wrong heading for a
        // request that was never made (see `ApiResponse::error_text`).
        r.gen_errors = gen_errors;
        match out.entries.into_iter().next() {
            Some(eo) => {
                r.status = eo.status;
                r.status_text = eo.status_text;
                r.body = Arc::from(eo.body);
                r.headers = eo.headers;
                r.assert_results = eo.asserts;
                r.duration_ms = Some(eo.duration_ms);
                // Surface a transport failure / failed assert on the status bar.
                r.error = eo.error.or(out.error).unwrap_or_default();
                // The `[Captures]` rows alone, kept on the response so the
                // Captures tab can say what *this* request took. Cloned before
                // the merge below, which folds the computed values in and so
                // produces a set that must never be shown.
                r.captures = eo.captures.clone();
                // The block's values go back with the captures, so the next
                // request sees a `nonce` this one computed exactly the way it
                // sees a token this one captured. A `[Captures]` row of the
                // same name is the later, more specific statement and wins.
                let mut values: HashMap<String, String> = generated;
                values.extend(eo.captures);
                let _ = tx.send(CaptureUpdate {
                    col_id,
                    entry_idx,
                    ok: eo.ok,
                    values,
                    response: r.clone(),
                });
            }
            None => {
                // Parse error, or nothing ran (a failed `# [Gen]` row, an
                // unreadable body file, a staging failure).
                r.error = out.error.unwrap_or_else(|| "no response".to_string());
                // This is still the end of the send, so it has to be announced
                // like one. Saying nothing left the entry stamped `Running`
                // for the rest of the session — the spinner and "Sending…"
                // never cleared, so a request refused *because* it could not
                // be built looked exactly like one waiting on a dead server,
                // which is the opposite of the message. `ok: false` with no
                // values: nothing was captured or computed, and a request
                // that never left is a failure.
                let _ = tx.send(CaptureUpdate {
                    col_id,
                    entry_idx,
                    ok: false,
                    values: HashMap::new(),
                    response: r.clone(),
                });
            }
        }
    });
    Some(rx)
}

/// Build the standalone `ApiResponse` the Response pane shows for one entry of
/// a "Run All" pass (used by both the batch and streaming paths).
fn entry_response(eo: &EntryOutcome) -> ApiResponse {
    ApiResponse {
        status: eo.status,
        status_text: eo.status_text.clone(),
        body: Arc::from(eo.body.as_str()),
        loading: false,
        retry_attempt: None,
        error: eo.error.clone().unwrap_or_default(),
        headers: eo.headers.clone(),
        assert_results: eo.asserts.clone(),
        captures: eo.captures.clone(),
        duration_ms: Some(eo.duration_ms),
        // A "Run All" entry that ran has no generator failure to carry: the
        // whole-file block is expanded once, up front, and its failures are
        // reported for the run rather than against one response.
        gen_errors: Vec::new(),
    }
}

/// Run every entry in the collection, in order.
///
/// Two modes, mirroring the CLI:
/// - **Streaming** (`batch == false`, the default): each entry runs on its
///   own and results are pushed out as they finish, so the Requests list
///   stamps each pass/fail marker live. Hurl's automatic cookie jar does
///   *not* carry from one request to the next in this mode (an explicit
///   `[Cookies]` section is unaffected) — the caller raises a status-bar
///   warning about that when a streaming Run All starts.
/// - **Batch** (`batch == true`): the whole collection runs in one Hurl
///   execution, so the cookie jar and `[Captures]` chaining apply across the
///   entire run exactly as they would from the command line; a single update
///   is sent when it finishes.
///
/// Always returns a `Receiver` (except when the collection is empty or a
/// Body/Form conflict blocks it outright) since the caller needs it to learn
/// per-entry pass/fail and each entry's own response, regardless of whether
/// anything was captured.
pub fn run_all_entries(
    col: &Collection,
    env: Option<&Environment>,
    state: Arc<Mutex<ApiResponse>>,
    batch: bool,
) -> Option<Receiver<BatchRunUpdate>> {
    if col.entries.is_empty() {
        return None;
    }
    if let Some(bad) = col.entries.iter().find(|e| e.body_form_conflict()) {
        let mut r = state.lock().unwrap();
        r.loading = false;
        r.error = format!("{} ({})", BODY_FORM_CONFLICT_ERROR, bad.title);
        return None;
    }
    let vars = collection_vars(env, &col.captures);
    let col_id = col.id;
    let file_root = col
        .path
        .as_ref()
        .and_then(|p| p.parent().map(std::path::PathBuf::from));
    let total = col.entries.len();
    // Requests the file could not be read at are skipped rather than sent.
    // They are text, not requests, so there is nothing to send — and putting
    // them in the run document would fail the *whole* run to parse, which is
    // the all-or-nothing failure recovery exists to end. Their positions are
    // kept so every result still lands on the request it came from.
    let run_positions: Vec<usize> = col
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.is_unreadable())
        .map(|(i, _)| i)
        .collect();
    if run_positions.is_empty() {
        return None;
    }
    let mut run_entries: Vec<HurlEntry> = run_positions
        .iter()
        .map(|&i| col.entries[i].clone())
        .collect();

    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        // See the matching comment in `run_collection`: bring any
        // out-of-scope `[Form]`/`[Multipart]` files into a temp directory
        // alongside file_root first. `collection_to_hurl` is (re)computed
        // after expansion + staging so it reflects both.
        // See `run_collection`: expand Base64File fields to their sent Text
        // form before staging, surfacing a read failure as an error.
        if let Err(e) = expand_base64_form_fields(&mut run_entries, file_root.as_deref()) {
            let mut r = state.lock().unwrap();
            r.loading = false;
            r.error = format!("Base64 file error: {e}");
            return;
        }
        let staged_dir = stage_out_of_scope_form_files(&mut run_entries, file_root.as_deref())
            .unwrap_or_default();
        let run_root = staged_dir.as_deref().or(file_root.as_deref());
        for e in &mut run_entries {
            e.ensure_run_content_length();
        }
        // A request's own `[Options] variable:` rows are defaults, so any name
        // the environment/captures already bind must not be re-assigned by the
        // request itself (Hurl's own reading). The rest stay in and Hurl
        // applies them, which is what a default should do.
        strip_bound_variable_options(&mut run_entries, &vars);
        // Batch evaluates every `# [Gen]` block once into one shared variable
        // set, so two requests computing the same name would be sent the same
        // value — one request's nonce signing another's body. Give the later
        // claimants their own names (and rewrite their own references to
        // match) before the file is serialised, so batch computes a fresh
        // value per request exactly as streaming does. Nothing is renamed
        // unless it collides.
        // What was renamed is not announced from here: the preflight warning
        // has already named the requests that compute the same thing, before
        // the run started, and the value itself appears in the captures panel
        // under the name it was computed as.
        if batch {
            uniquify_batch_generators(&mut run_entries, &vars);
        }
        let content = collection_to_hurl(&run_entries);

        let mut results: Vec<Option<bool>> = vec![None; total];
        let mut captures: HashMap<String, String> = HashMap::new();
        let mut responses: Vec<Option<ApiResponse>> = vec![None; total];

        // `# [Gen]` blocks. Same split as the headless runner: batch has no
        // per-request moment to evaluate anything in, so everything is bound
        // once up front (and a name two requests compute collapses to one
        // value — the caller warns before starting such a run); streaming
        // evaluates each block in its own window, which is also what lets a
        // generator read a value an earlier request captured.
        let mut vars = vars;
        if batch {
            let blocks = expand_batch_generators(
                &run_entries,
                &vars,
                &crate::generators::SystemSource::new().with_file_root(file_root.as_deref()),
            );
            // A failed block stops the whole batch, because batch cannot stop
            // less than that: it is one Hurl call over the whole file, so
            // there is no way to run the other requests and skip this one (a
            // streaming run skips just the one — see `EntrySetup::Skip`). And
            // going on is the worst of the three options: the failed row's
            // name is left to whatever else binds it — an environment value, a
            // carried-over capture — so the request goes out well-formed,
            // signed with the wrong thing, and is answered. Nothing is sent.
            if !blocks.errors.is_empty() {
                let flat: Vec<crate::generators::GenError> = blocks
                    .errors
                    .iter()
                    .flat_map(|(_, errs)| errs.iter().cloned())
                    .collect();
                let english = crate::i18n::Strings::for_language(&crate::i18n::Language::English);
                let mut r = state.lock().unwrap();
                r.loading = false;
                r.error = crate::i18n::summarise_gen_errors(&english, &flat).join("; ");
                r.gen_errors = flat;
                // No update is sent: dropping `tx` disconnects the receiver,
                // and the drain takes that as "the run is over", clearing the
                // in-flight marks the caller set on every entry.
                if let Some(dir) = &staged_dir {
                    let _ = std::fs::remove_dir_all(dir);
                }
                return;
            }
            // Bound *and* reported back as captures: a computed value is as
            // much a result of the run as a `[Captures]` row, and the request
            // after it — run on its own afterwards — needs to see it.
            // A renamed block reports under its *renamed* name. Reporting both
            // under the original was the alternative and is worse: the two
            // requests genuinely computed two values, and one name can only
            // show one of them, so the panel would quietly drop a value it had.
            // `nonce_2` appears only where there really are two.
            captures.extend(blocks.bound.iter().map(|(k, v)| (k.clone(), v.clone())));
            vars.extend(blocks.bound);
        }
        let out = if batch {
            run_hurl(&content, &vars, run_root)
        } else {
            // Streaming: run each entry on its own and push a cumulative
            // snapshot after every one, so the Requests list stamps each
            // pass/fail marker the instant that entry finishes rather than
            // only once the whole run is done. The poll side drains every
            // queued message per frame, so the intermediate snapshots simply
            // supersede one another. (Cookies set by one request don't carry
            // to the next in this mode — the caller warns about that.)
            // Hurl reports which request each outcome belongs to, and that is
            // not the outcome's ordinal: `[Options] repeat`/`retry` make one
            // request produce several. Trusting the ordinal slid every later
            // result up and dropped the last one off the end.
            let gen_entries = run_entries.clone();
            // Written by the before-each-entry hook and read by the
            // after-each-entry one; both run on this thread, one at a time, so
            // a `RefCell` is enough to let the two closures share it.
            let generated: Rc<RefCell<HashMap<String, String>>> = Rc::default();
            let record_gen = Rc::clone(&generated);
            // A block that fails to evaluate leaves its `{{name}}` unbound, so
            // the request goes out with a literal placeholder and Hurl aborts it
            // on `Undefined variable` — three screens from the real cause. The
            // actual generator error was previously discarded here; collect it
            // so it can be surfaced as the run's error below.
            let gen_errors: Rc<RefCell<Vec<crate::generators::GenError>>> = Rc::default();
            let record_errs = Rc::clone(&gen_errors);
            // The cumulative snapshot, shared rather than owned by the
            // after-each-entry hook: the retry hook pushes an update of its own
            // between entries, and it has to carry everything already known
            // (the drain applies a snapshot wholesale) rather than blank the
            // markers the run has earned so far.
            let snapshot = Rc::new(RefCell::new(BatchRunUpdate {
                col_id,
                results: results.clone(),
                captures: captures.clone(),
                responses: responses.clone(),
                retrying: None,
            }));
            let record_entry = Rc::clone(&snapshot);
            let record_attempt = Rc::clone(&snapshot);
            let tx_attempt = tx.clone();
            let mut streamed = crate::hurl::run::run_hurl_streaming_with(
                &content,
                &vars,
                run_root,
                |i, known| {
                    let Some(entry) = gen_entries.get(i) else {
                        return crate::hurl::EntrySetup::Bind(Vec::new());
                    };
                    if entry.generators.is_empty() {
                        return crate::hurl::EntrySetup::Bind(Vec::new());
                    }
                    let mut merged = known.clone();
                    let errs = crate::generators::expand(
                        &entry.generators,
                        &mut merged,
                        &crate::generators::SystemSource::for_request(
                            crate::generators::RequestFacts::of(entry),
                        )
                        .with_file_root(file_root.as_deref()),
                    );
                    // A block that failed leaves its name unbound, and the
                    // environment (or an earlier capture) may well bind the
                    // same name -- so the request would go out signed with the
                    // wrong thing and be answered. Not sent: see
                    // `EntrySetup::Skip`.
                    if !errs.is_empty() {
                        let english =
                            crate::i18n::Strings::for_language(&crate::i18n::Language::English);
                        let reason = crate::i18n::summarise_gen_errors(&english, &errs).join("; ");
                        record_errs.borrow_mut().extend(errs);
                        return crate::hurl::EntrySetup::Skip { reason };
                    }
                    let bound: Vec<(String, String)> = entry
                        .generators
                        .iter()
                        .filter_map(|(name, _)| merged.get(name).map(|v| (name.clone(), v.clone())))
                        .collect();
                    record_gen.borrow_mut().extend(bound.iter().cloned());
                    crate::hurl::EntrySetup::Bind(bound)
                },
                |eo| {
                    // A superseded retry attempt is not an outcome: it would
                    // paint the request red for as long as the poll runs, and
                    // in batch (where results arrive at the end) it would be
                    // the reading that stuck.
                    if eo.superseded {
                        return;
                    }
                    let mut snap = record_entry.borrow_mut();
                    // An outcome — of any kind — ends whatever wait was being
                    // reported, including the failing one that ends a poll.
                    snap.retrying = None;
                    if let Some(&at) = run_positions.get(eo.entry_index) {
                        snap.results[at] = Some(eo.ok);
                        // Computed values first so a `[Captures]` row of the same
                        // name — the later, more specific statement — still wins.
                        let computed: Vec<(String, String)> = generated
                            .borrow()
                            .iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect();
                        snap.captures.extend(computed);
                        snap.captures.extend(eo.captures.iter().cloned());
                        snap.responses[at] = Some(entry_response(eo));
                    }
                    let _ = tx.send(snap.clone());
                },
                |i, attempt, limit| {
                    // Sent as the attempt starts (Hurl reports it before it
                    // sleeps for the interval), because every attempt's result
                    // arrives only when the poll finally settles: without this
                    // a long poll is a still, silent list.
                    if attempt == 0 {
                        return;
                    }
                    let Some(&at) = run_positions.get(i) else {
                        return;
                    };
                    let mut snap = record_attempt.borrow_mut();
                    snap.retrying = Some((at, attempt, limit));
                    let _ = tx_attempt.send(snap.clone());
                },
            );
            // Prefer the generator error over Hurl's downstream `Undefined
            // variable`: the unbound placeholder is a symptom, the failed block
            // is the cause. Only when the run itself reported nothing else.
            if streamed.error.is_none() {
                let errs = gen_errors.borrow();
                if !errs.is_empty() {
                    let english =
                        crate::i18n::Strings::for_language(&crate::i18n::Language::English);
                    streamed.error =
                        Some(crate::i18n::summarise_gen_errors(&english, &errs).join("; "));
                }
            }
            streamed
        };
        if let Some(dir) = &staged_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
        let mut r = state.lock().unwrap();
        r.loading = false;
        // The run is over however it ended, so any retry hint goes with it.
        r.retry_attempt = None;
        match out.entries.last() {
            Some(last) => {
                r.status = last.status;
                r.status_text = last.status_text.clone();
                r.body = Arc::from(last.body.as_str());
                r.headers = last.headers.clone();
                r.assert_results = last.asserts.clone();
                r.error = last
                    .error
                    .clone()
                    .or_else(|| out.error.clone())
                    .unwrap_or_default();
            }
            None => {
                r.error = out
                    .error
                    .clone()
                    .unwrap_or_else(|| "no response".to_string());
            }
        }
        // Batch ran the whole collection in one call, so fill the per-entry
        // vectors from the final result set and send a single update.
        // (Streaming already emitted its final cumulative snapshot above.)
        if batch {
            for eo in out.entries.iter().filter(|eo| !eo.superseded) {
                // Keyed by the request Hurl says produced this outcome, not by
                // the outcome's position: see the streaming path above.
                let Some(&at) = run_positions.get(eo.entry_index) else {
                    continue;
                };
                results[at] = Some(eo.ok);
                captures.extend(eo.captures.iter().cloned());
                responses[at] = Some(entry_response(eo));
            }
            let _ = tx.send(BatchRunUpdate {
                col_id,
                results,
                captures,
                responses,
                retrying: None,
            });
        }
    });
    Some(rx)
}

/// Drain completed single-entry run results: merge captured values into the
/// collection's capture map, invalidate its cached preview so newly captured
/// values flow into subsequent requests, and remember the response on the
/// entry itself (`HurlEntry::last_response`) so the Response pane keeps
/// showing that entry's own last response even after the user selects a
/// different one. Returns `true` while any run is still in flight (so the UI
/// keeps repainting).
pub fn drain_capture_updates(
    pending: &mut Vec<Receiver<CaptureUpdate>>,
    collections: &mut [Collection],
) -> bool {
    if pending.is_empty() {
        return false;
    }
    let mut still = Vec::new();
    for rx in std::mem::take(pending) {
        let mut disconnected = false;
        loop {
            match rx.try_recv() {
                Ok(update) => {
                    for col in collections.iter_mut() {
                        if col.id == update.col_id {
                            for (k, v) in &update.values {
                                col.captures.insert(k.clone(), v.clone());
                            }
                            col.invalidate_request_json();
                            if let Some(entry) = col.entries.get_mut(update.entry_idx) {
                                entry.last_response = Some(update.response.clone());
                                // The send finished — stamp the pass/fail marker
                                // and clear the "sending" (Running) state so the
                                // Response pane stops showing the spinner for
                                // this entry (only the still-in-flight entry does).
                                entry.last_run = if update.ok {
                                    RunStatus::Passed
                                } else {
                                    RunStatus::Failed
                                };
                            }
                        }
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if !disconnected {
            still.push(rx);
        }
    }
    *pending = still;
    !pending.is_empty()
}

/// Every piece of an entry's text that reaches the wire *as a Hurl template* —
/// so anything scanning for `{{…}}` sees exactly the places a placeholder is
/// substituted, and no more.
///
/// Shared by [`entry_referenced_keys`] and [`entry_placeholder_problems`]
/// deliberately: the set of fields "a variable can appear in" and the set it is
/// "checked in" drifting apart would mean a placeholder that resolves but is
/// never validated, which is the exact bug the validation exists to catch.
fn for_each_wire_text(entry: &HurlEntry, mut visit: impl FnMut(&str)) {
    visit(&entry.url);
    // Disabled rows are not sent, so a placeholder in one is not a use: it
    // must not make a variable "needed", and — since this same set feeds the
    // dependency planner — must not invent an edge from text nothing evaluates.
    for r in entry
        .headers
        .iter()
        .chain(&entry.queries)
        .chain(&entry.cookies)
        .chain(&entry.options)
        .chain(&entry.response_headers)
        .filter(|r| r.enabled)
    {
        visit(&r.key);
        visit(&r.value);
    }
    for f in entry.form_fields.iter().filter(|f| f.enabled) {
        visit(&f.key);
        visit(&f.value);
        if let Some(ct) = &f.content_type {
            visit(ct);
        }
        if let Some(b64) = &f.base64_prefix {
            visit(b64);
        }
    }
    if let Some((u, p)) = &entry.basic_auth {
        visit(u);
        visit(p);
    }
    // A `{{ var }}` written inside a comment is never sent, so it doesn't
    // count as a use of that variable. A row's `desc` is a comment, which is
    // why no `desc` is visited above.
    if let Some(body) = entry.body_wire() {
        visit(&body);
    }
    if let Some(rb) = &entry.response_body {
        visit(rb);
    }
    // Response-side expressions are templates too — Hurl substitutes into a
    // `[Captures]` query, an `[Asserts]` predicate and a `[Options]` value just
    // as it does into a URL. Leaving them out meant a step whose only use of a
    // capture was in an assert had no edge to the step that produced it, and so
    // could be ordered before it.
    for (_, q) in &entry.captures {
        visit(q);
    }
    // `[Reports]` is deliberately *not* scanned, though it looks just like
    // `[Captures]`: report queries are PaperBoy's own metadata, carried in
    // comments, and `eval_report_request` hands each one to `eval_field`
    // verbatim. Nothing substitutes into them, so a `{{…}}` written there is
    // not a use of that variable — counting it invented a dependency edge that
    // could reorder a region, and made `--targets` drag in a producer, while
    // the field itself still failed to match.
    for a in &entry.asserts {
        visit(a);
    }
    // Only the `{{…}}` a generator expression may contain. Its *bare*
    // identifiers are variable references too, but they are not placeholders
    // and so belong to `entry_referenced_keys` alone — see
    // [`entry_generator_refs`].
    for (_, expr) in &entry.generators {
        visit(expr);
    }
}

/// Environment variable names referenced (via `{{ KEY }}`) anywhere in `entry`.
pub fn entry_referenced_keys(entry: &HurlEntry) -> std::collections::HashSet<String> {
    let mut keys = std::collections::HashSet::new();
    for_each_wire_text(entry, |text| {
        keys.extend(crate::environment::referenced_keys(text))
    });
    keys.extend(entry_generator_refs(entry));
    keys
}

/// Variables a request's `# [Gen]` rows read as **bare identifiers**.
///
/// A generator expression is not a template: `sig = hmac_sha256(SECRET, body)`
/// reads `SECRET` and `body` from the same map a `{{…}}` would, without any
/// braces (see [`crate::generators`]). They are therefore real references —
/// leaving them out meant a step whose only use of a capture was inside a
/// generator got no dependency edge, and could be ordered before the step that
/// produced it.
///
/// A name that is a generator function (`uuid`, `timestamp`, …) is a call, not
/// a reference, and a name this same request declares is resolved from the
/// block itself; neither reaches the variable map, so neither counts. Nor does
/// a bare number, which is an argument.
pub fn entry_generator_refs(entry: &HurlEntry) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    for (_, expr) in &entry.generators {
        for (a, b) in expression_identifier_spans(expr) {
            let word = &expr[a..b];
            if word.starts_with(|c: char| c.is_ascii_digit())
                || crate::generators::is_function(word)
                || entry.generators.iter().any(|(n, _)| n == word)
            {
                continue;
            }
            out.insert(word.to_string());
        }
    }
    out
}

/// Placeholders in `entry` that Hurl would read differently from PaperBoy — see
/// [`placeholder_problems`](crate::hurl::placeholder_problems). Deduplicated,
/// keeping the order written, since the same `{{ api.key }}` typed into three
/// headers is one mistake and should be said once.
pub fn entry_placeholder_problems(entry: &HurlEntry) -> Vec<crate::hurl::PlaceholderProblem> {
    let mut out: Vec<crate::hurl::PlaceholderProblem> = Vec::new();
    for_each_wire_text(entry, |text| {
        for p in crate::hurl::placeholder_problems(text) {
            if !out.contains(&p) {
                out.push(p);
            }
        }
    });
    out
}

/// Secret variables the selected entry needs but that haven't resolved yet.
/// While this is non-empty the request must not be sent. Returns the blocking
/// variable names, sorted for stable display.
pub fn pending_request_keys(col: &Collection, env: Option<&Environment>) -> Vec<String> {
    let Some(env) = env else { return Vec::new() };
    let Some(entry) = col.entries.get(col.selected_entry) else {
        return Vec::new();
    };
    let referenced = entry_referenced_keys(entry);
    let mut blocking: Vec<String> = env
        .vars
        .iter()
        .filter(|v| v.is_pending() && referenced.contains(&v.key))
        .map(|v| v.key.clone())
        .collect();
    blocking.sort();
    blocking.dedup();
    blocking
}

/// Same as [`pending_request_keys`], but across every entry in the collection
/// — used to gate "Run All", which sends every request, not just the selected
/// one.
pub fn pending_request_keys_all(col: &Collection, env: Option<&Environment>) -> Vec<String> {
    let Some(env) = env else { return Vec::new() };
    let mut referenced = std::collections::HashSet::new();
    for entry in &col.entries {
        referenced.extend(entry_referenced_keys(entry));
    }
    let mut blocking: Vec<String> = env
        .vars
        .iter()
        .filter(|v| v.is_pending() && referenced.contains(&v.key))
        .map(|v| v.key.clone())
        .collect();
    blocking.sort();
    blocking.dedup();
    blocking
}

/// Every variable name the collection can supply a value for, whether or not it
/// has one yet: the environment's variables, every `[Captures]` name any request
/// defines, and anything already captured this session.
///
/// A `[Captures]` name counts as defined even before it holds a value, because
/// a collection that logs in and then uses `{{ token }}` is correct — the value
/// arrives mid-run. Treating those as undefined would put a warning on every
/// well-formed collection, which is the fastest way to teach someone to ignore
/// warnings.
fn defined_keys(col: &Collection, env: Option<&Environment>) -> std::collections::HashSet<String> {
    let mut defined: std::collections::HashSet<String> = std::collections::HashSet::new();
    if let Some(env) = env {
        defined.extend(env.vars.iter().map(|v| v.key.clone()));
    }
    for entry in &col.entries {
        defined.extend(entry.captures.iter().map(|(name, _)| name.clone()));
        // A `# [Gen]` row defines its name just as surely as a capture does —
        // it is computed rather than fetched, but `{{sig}}` is not a typo.
        defined.extend(entry.generators.iter().map(|(name, _)| name.clone()));
    }
    defined.extend(col.captures.keys().cloned());
    defined
}

/// Variables the selected request references that nothing defines — the typo'd
/// `{{ tokn }}`, or the whole environment nobody remembered to activate.
///
/// Unlike [`pending_request_keys`] this does **not** block the run: sending a
/// literal `{{ tokn }}` is legal (Hurl will do it), and a front-end may have
/// good reason to. It is reported instead, loudly, because the failure it
/// causes otherwise surfaces as an unexplained 401 several steps later.
/// Sorted for stable display.
pub fn undefined_request_keys(col: &Collection, env: Option<&Environment>) -> Vec<String> {
    let Some(entry) = col.entries.get(col.selected_entry) else {
        return Vec::new();
    };
    let defined = defined_keys(col, env);
    let mut out: Vec<String> = entry_referenced_keys(entry)
        .into_iter()
        .filter(|k| !defined.contains(k))
        .collect();
    out.sort();
    out
}

/// [`undefined_request_keys`] across every entry in the collection — used by
/// "Run All", which sends all of them.
pub fn undefined_request_keys_all(col: &Collection, env: Option<&Environment>) -> Vec<String> {
    let defined = defined_keys(col, env);
    let mut out: Vec<String> = col
        .entries
        .iter()
        .flat_map(entry_referenced_keys)
        .filter(|k| !defined.contains(k))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The name of the selected request if it carries both a raw body and enabled
/// form fields, which Hurl cannot send together — see
/// [`HurlEntry::body_form_conflict`](crate::hurl::HurlEntry::body_form_conflict).
///
/// Unlike [`undefined_request_keys`] this *does* block the run. An undefined
/// variable is sent literally and fails visibly; this one succeeds while
/// quietly dropping every form field, so the only way for a user to find out is
/// to notice that the server behaved as though the fields were never there.
pub fn body_form_conflicts(col: &Collection) -> Vec<String> {
    col.entries
        .get(col.selected_entry)
        .filter(|e| e.body_form_conflict())
        .map(|e| vec![request_label(e)])
        .unwrap_or_default()
}

/// [`body_form_conflicts`] across every entry — used by "Run All".
pub fn body_form_conflicts_all(col: &Collection) -> Vec<String> {
    col.entries
        .iter()
        .filter(|e| e.body_form_conflict())
        .map(request_label)
        .collect()
}

/// Placeholders in the selected request that Hurl reads differently from
/// PaperBoy, rendered for display as `written → read`.
///
/// Blocking, for the same reason as [`body_form_conflicts`] and not the same
/// reason as [`undefined_request_keys`]: an undefined variable goes on the wire
/// literally and fails loudly, but `{{ api.key }}` goes on the wire as the
/// value of `api` and the server answers as though it were asked a sensible
/// question. There is no version of that a user finds by reading the response.
pub fn truncated_placeholders(col: &Collection) -> Vec<String> {
    col.entries
        .get(col.selected_entry)
        .map(|e| describe_placeholder_problems(&entry_placeholder_problems(e)))
        .unwrap_or_default()
}

/// [`truncated_placeholders`] across every entry — used by "Run All".
pub fn truncated_placeholders_all(col: &Collection) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in &col.entries {
        for d in describe_placeholder_problems(&entry_placeholder_problems(e)) {
            if !out.contains(&d) {
                out.push(d);
            }
        }
    }
    out
}

/// Anything wrong with the selected request's `# [Gen]` block, described for a
/// status message.
///
/// Reported rather than blocking, unlike [`truncated_placeholders`]. A row that
/// fails binds nothing, so its `{{sig}}` goes on the wire literally and comes
/// back a loud 401 — the [`undefined_request_keys`] situation, not the
/// [`body_form_conflicts`] one. The reason is still worth saying at the moment
/// it happens, because "401" is a poor way to learn you misspelled `hmac_sha256`.
pub fn generator_problems(col: &Collection, env: Option<&Environment>) -> Vec<GenError> {
    let Some(entry) = col.entries.get(col.selected_entry) else {
        return Vec::new();
    };
    describe_generator_errors(entry, env, &col.captures)
}

/// [`generator_problems`] across every entry — used by "Run All".
pub fn generator_problems_all(col: &Collection, env: Option<&Environment>) -> Vec<GenError> {
    let mut out: Vec<GenError> = Vec::new();
    for entry in &col.entries {
        for d in describe_generator_errors(entry, env, &col.captures) {
            if !out.contains(&d) {
                out.push(d);
            }
        }
    }
    out
}

/// Everything a whole-file run needs to know about the `# [Gen]` blocks it is
/// about to carry.
///
/// A block belongs to one request and is evaluated per send, which a streaming
/// run can honour (each entry gets its own window) but a batch run cannot: batch
/// is a single Hurl call over the whole file, so there is no "before this
/// request" moment to evaluate anything in. Everything is therefore evaluated
/// once, up front, against the environment alone. A name two requests each
/// compute would collapse to one value for both, which is what
/// [`uniquify_batch_generators`] exists to prevent: it runs first and gives the
/// later claimants their own names.
pub struct BatchGenerators {
    /// The names bound for the run. Where two requests compute the same name
    /// the first request's value is kept, matching the order Hurl would have
    /// run them in.
    pub bound: HashMap<String, String>,
    /// What failed, per request, paired with that request's title so the
    /// caller can say which one it was.
    pub errors: Vec<(String, Vec<GenError>)>,
    /// Names a `# [Gen]` block computes that an environment variable (or a
    /// carried-over capture) *already* binds. A streaming run shadows the
    /// environment value only from the computing request onwards; a batch run
    /// shares one value set across the whole file, so binding the computed value
    /// up front would rewrite it for the requests *above* the generator too —
    /// requests that may have no block at all. Batch therefore leaves the
    /// environment value in place (see [`expand_batch_generators`]) and lists
    /// the name here so the user is told their generator did nothing in batch.
    pub shadowed: Vec<String>,
}

/// One generator name a batch run had to rename, so the reason can be shown.
#[derive(Debug, Clone, PartialEq)]
pub struct GenRename {
    /// Index into the entries slice of the request whose block was renamed.
    pub entry: usize,
    /// That request's title, for a message that names it.
    pub title: String,
    /// The name as the user wrote it — what results are still reported under.
    pub original: String,
    /// The name used for the run instead.
    pub renamed: String,
}

/// Every identifier the collection already spoken for, so a minted name cannot
/// tread on one.
///
/// Deliberately over-broad. A name is "taken" if it appears anywhere as a
/// variable — an environment key, a generator name, a capture, an
/// `[Options] variable:` — *or* merely as a `{{reference}}` or a bare word in a
/// generator expression, even where that reference resolves to nothing today.
/// A reference to a name nothing binds yet is a name someone means to bind
/// later, and quietly stealing it would break the file the moment they did.
fn taken_names(
    entries: &[crate::hurl::HurlEntry],
    vars: &HashMap<String, String>,
) -> std::collections::HashSet<String> {
    let mut taken: std::collections::HashSet<String> = vars.keys().cloned().collect();
    for e in entries {
        for (name, expr) in &e.generators {
            taken.insert(name.clone());
            // Both halves of an expression: `{{x}}` references and the bare
            // words a generator call uses, e.g. `hmac_sha256(key, nonce)`.
            taken.extend(crate::environment::referenced_keys(expr));
            taken.extend(expression_identifiers(expr));
        }
        for (name, _) in &e.captures {
            taken.insert(name.clone());
        }
        for row in &e.options {
            if row.key.trim() == "variable"
                && let Some((name, _)) = row.value.split_once('=')
            {
                taken.insert(name.trim().to_string());
            }
        }
    }
    // Anything referenced anywhere in the file, read off the serialised form so
    // no field can be forgotten as `HurlEntry` grows.
    taken.extend(crate::environment::referenced_keys(
        &crate::hurl::collection_to_hurl(entries),
    ));
    taken
}

/// The bare identifiers in a generator expression, ignoring string literals.
///
/// A generator expression reads other variables by bare name
/// (`hmac_sha256(secret, concat(nonce, ts))`), so those words have to be found
/// and, when their generator is renamed, rewritten. Text inside `"…"` is
/// skipped: `concat("nonce", x)` names a literal, not a variable, and renaming
/// it would change the value the request sends.
fn expression_identifiers(expr: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    let mut escaped = false;
    for ch in expr.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if ch == '"' {
            in_str = true;
            continue;
        }
        if ch.is_alphanumeric() || ch == '_' {
            cur.push(ch);
            continue;
        }
        if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The byte ranges of the bare words in a generator expression — everything
/// outside a string literal that could be an identifier.
///
/// One definition, shared by the renamer and by [`entry_generator_refs`]: if
/// "what counts as an identifier here" were written twice, a rename could move
/// a name the dependency planner still looked for under the old one.
fn expression_identifier_spans(expr: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut in_str = false;
    let mut escaped = false;
    for (i, ch) in expr.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if ch.is_alphanumeric() || ch == '_' {
            start.get_or_insert(i);
            continue;
        }
        if let Some(a) = start.take() {
            out.push((a, i));
        }
        if ch == '"' {
            in_str = true;
        }
    }
    if let Some(a) = start {
        out.push((a, expr.len()));
    }
    out
}

/// Rewrite the bare identifiers of a generator expression, leaving string
/// literals (and everything that is not a whole word) alone.
fn rename_expression_identifiers(expr: &str, renames: &HashMap<String, String>) -> String {
    if renames.is_empty() {
        return expr.to_string();
    }
    let mut out = String::with_capacity(expr.len());
    let mut at = 0usize;
    for (a, b) in expression_identifier_spans(expr) {
        out.push_str(&expr[at..a]);
        match renames.get(&expr[a..b]) {
            Some(new) => out.push_str(new),
            None => out.push_str(&expr[a..b]),
        }
        at = b;
    }
    out.push_str(&expr[at..]);
    out
}

/// Apply `renames` to every place one request can refer to a variable.
///
/// Only this request's own text: a rename exists precisely because the name
/// means something different one request over, so reaching outside would undo
/// the separation it was minted for.
fn rename_within_entry(e: &mut crate::hurl::HurlEntry, renames: &HashMap<String, String>) {
    let sub = |s: &mut String| *s = crate::environment::rename_placeholders(s, renames);
    let sub_opt = |s: &mut Option<String>| {
        if let Some(v) = s {
            *v = crate::environment::rename_placeholders(v, renames);
        }
    };
    sub(&mut e.url);
    for row in e
        .headers
        .iter_mut()
        .chain(e.queries.iter_mut())
        .chain(e.cookies.iter_mut())
        .chain(e.options.iter_mut())
        .chain(e.response_headers.iter_mut())
    {
        sub(&mut row.key);
        sub(&mut row.value);
        // The note travels too, so prose that says which value a row carries
        // does not end up naming a variable that no longer exists.
        sub(&mut row.desc);
    }
    if let Some((u, p)) = &mut e.basic_auth {
        sub(u);
        sub(p);
    }
    for f in &mut e.form_fields {
        sub(&mut f.key);
        sub(&mut f.value);
        sub(&mut f.desc);
        sub_opt(&mut f.content_type);
        sub_opt(&mut f.base64_prefix);
    }
    sub_opt(&mut e.body_src);
    sub_opt(&mut e.response_body);
    for (_, q) in e.captures.iter_mut().chain(e.reports.iter_mut()) {
        sub(q);
    }
    for a in &mut e.asserts {
        sub(a);
    }
    for (name, expr) in &mut e.generators {
        if let Some(new) = renames.get(name.as_str()) {
            *name = new.clone();
        }
        sub(expr);
        *expr = rename_expression_identifiers(expr, renames);
    }
}

/// Give a batch run's colliding `# [Gen]` names one owner each.
///
/// A batch run is a single Hurl call over the whole file, so every generator is
/// evaluated once, up front, into one shared set of variables — which means two
/// requests that both compute `nonce` get the *same* nonce, and the second
/// request is sent with the first one's. Streaming has no such problem: each
/// entry is run in its own window, so each block is evaluated afresh.
///
/// Rather than warn and send the wrong thing, the second and later claimants
/// are renamed — `nonce`, `nonce_2`, `nonce_3` — and their own request rewritten
/// to ask for the new name. Every request then gets a value computed for it
/// alone, and batch behaves as streaming does.
///
/// Renaming is done only where there is a collision. A run where nothing
/// collides is left untouched, so the names in the captures panel stay the ones
/// the user wrote; and the first claimant keeps its name for the same reason.
/// Results are reported back under the original name (see [`GenRename`]), so a
/// rename is never something the user has to know about to read the run.
///
/// Returns what was renamed, in the order the renames were made.
pub fn uniquify_batch_generators(
    entries: &mut [crate::hurl::HurlEntry],
    vars: &HashMap<String, String>,
) -> Vec<GenRename> {
    // Nothing to separate unless at least two requests compute something.
    if entries.iter().filter(|e| !e.generators.is_empty()).count() < 2 {
        return Vec::new();
    }
    let mut taken = taken_names(entries, vars);
    let mut claimed: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::new();

    for i in 0..entries.len() {
        if entries[i].generators.is_empty() {
            continue;
        }
        let mut renames: HashMap<String, String> = HashMap::new();
        let names: Vec<String> = entries[i]
            .generators
            .iter()
            .map(|(n, _)| n.clone())
            .collect();
        for name in names {
            // A name repeated inside one block is that block's own business,
            // and both rows must keep whichever name this request ends up with.
            if renames.contains_key(&name) {
                continue;
            }
            match claimed.get(&name) {
                Some(&first) if first != i => {
                    let new = mint_name(&name, &taken);
                    taken.insert(new.clone());
                    out.push(GenRename {
                        entry: i,
                        title: entries[i].title.clone(),
                        original: name.clone(),
                        renamed: new.clone(),
                    });
                    renames.insert(name, new);
                }
                Some(_) => {}
                None => {
                    claimed.insert(name, i);
                }
            }
        }
        if !renames.is_empty() {
            rename_within_entry(&mut entries[i], &renames);
        }
    }
    out
}

/// `name_2`, `name_3`, … — the first suffix that belongs to nobody.
fn mint_name(name: &str, taken: &std::collections::HashSet<String>) -> String {
    for n in 2u32.. {
        let candidate = format!("{name}_{n}");
        if !taken.contains(&candidate) {
            return candidate;
        }
    }
    unreachable!("u32 exhausted")
}

/// Evaluate every entry's `# [Gen]` block once, for a batch (whole-file) run.
///
/// Shared by the headless runner and "Run All" in batch mode so the two cannot
/// drift on which value a name ends up with.
pub fn expand_batch_generators(
    entries: &[crate::hurl::HurlEntry],
    vars: &HashMap<String, String>,
    src: &dyn crate::generators::GenSource,
) -> BatchGenerators {
    let mut bound = HashMap::new();
    let mut errors = Vec::new();
    let mut shadowed: Vec<String> = Vec::new();
    // Which request first claimed each name, so a second claim is recognised
    // as a collision rather than as the same request being listed twice (a
    // repeated name *within* one block is that block's own business).
    let mut claimed: HashMap<String, usize> = HashMap::new();

    for (i, e) in entries.iter().enumerate() {
        if e.generators.is_empty() {
            continue;
        }
        // Each block is evaluated against the environment plus what earlier
        // blocks bound — not against the run's own captures, which do not
        // exist yet in a batch run.
        let mut merged = vars.clone();
        merged.extend(
            bound
                .iter()
                .map(|(k, v): (&String, &String)| (k.clone(), v.clone())),
        );
        let errs = crate::generators::expand(&e.generators, &mut merged, src);
        if !errs.is_empty() {
            errors.push((e.title.clone(), errs));
        }
        for (name, _) in &e.generators {
            // A name an earlier request already claimed keeps that request's
            // value. `uniquify_batch_generators` runs first and renames such
            // claimants, so in a real run this arm is not reached; it stands
            // for the callers that expand without uniquifying.
            if claimed.get(name).is_some_and(|&first| first != i) {
                continue;
            }
            claimed.entry(name.clone()).or_insert(i);
            // A name the *environment* already binds is left alone: overriding
            // it here would rewrite it for every request in the file, including
            // the ones above this generator that never asked. Streaming would
            // shadow it only from here on, which one shared value set can't
            // reproduce — so keep the environment value and warn instead.
            if vars.contains_key(name) {
                if !shadowed.contains(name) {
                    shadowed.push(name.clone());
                }
                continue;
            }
            if let Some(v) = merged.get(name) {
                bound.entry(name.clone()).or_insert_with(|| v.clone());
            }
        }
    }

    BatchGenerators {
        bound,
        errors,
        shadowed,
    }
}

/// The `# [Gen]` names more than one request in the collection computes.
///
/// Only a batch run has to care; the front-ends call this to tell the user,
/// before starting one, that a name is computed twice and so will be run under
/// a numbered name (see [`uniquify_batch_generators`]).
pub fn generator_collisions(col: &Collection) -> Vec<String> {
    let mut claimed: Vec<&str> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for e in &col.entries {
        let mut seen_here: Vec<&str> = Vec::new();
        for (name, _) in &e.generators {
            if seen_here.contains(&name.as_str()) {
                continue;
            }
            seen_here.push(name);
            if claimed.contains(&name.as_str()) {
                if !out.contains(name) {
                    out.push(name.clone());
                }
            } else {
                claimed.push(name);
            }
        }
    }
    out
}

/// The `# [Gen]` names a batch run would compute over a value the environment
/// (or a carried-over capture) already binds.
///
/// Only a batch run has to care (see [`BatchGenerators::shadowed`]): it shares
/// one value set, so it leaves the environment value in place for the whole
/// file rather than rewriting it for the requests above the generator. The
/// front-ends call this to warn before starting such a run — the computed value
/// won't be used, and dropping `--batch` is usually the fix.
pub fn generator_env_shadows(col: &Collection, env: Option<&Environment>) -> Vec<String> {
    let vars = collection_vars(env, &col.captures);
    let mut out: Vec<String> = Vec::new();
    for e in &col.entries {
        for (name, _) in &e.generators {
            if vars.contains_key(name) && !out.contains(name) {
                out.push(name.clone());
            }
        }
    }
    out
}

fn describe_generator_errors(
    entry: &crate::hurl::HurlEntry,
    env: Option<&Environment>,
    captures: &HashMap<String, String>,
) -> Vec<GenError> {
    if entry.generators.is_empty() {
        return Vec::new();
    }
    let vars = collection_vars(env, captures);
    // Every failure this reports is deterministic — a syntax error, an unknown
    // function, a bad reference — so evaluating here and again at send time
    // cannot disagree, even though the random and time values will differ.
    //
    // Deterministic is not the same as free, though: this runs on the way to
    // every send, and a `counter` advanced by being asked about would count
    // each send twice (1, 3, 5). `DryRunSource` reads the counter instead.
    // File contents are only available at send time. Suppress the deferred
    // read and its dependent rows, without hiding independent expression errors.
    let mut deferred = std::collections::HashSet::new();
    effective_vars_with(entry, &vars, &crate::generators::DryRunSource)
        .1
        .into_iter()
        .filter(|error| {
            let skip = match error {
                GenError::NoRequest { function, .. } => function == "base64_file",
                GenError::FailedDependency { reference, .. } => deferred.contains(reference),
                _ => false,
            };
            if skip {
                deferred.insert(error.row().to_string());
            }
            !skip
        })
        .collect()
}

/// Render placeholder problems for a status message. A truncation says what it
/// becomes (`{{api.key}} → api`), because the whole difficulty of the bug is
/// that the text looks right; an unparsable one has no "becomes" to show.
fn describe_placeholder_problems(problems: &[crate::hurl::PlaceholderProblem]) -> Vec<String> {
    use crate::hurl::PlaceholderProblem as P;
    problems
        .iter()
        .map(|p| match p {
            P::Truncated { written, read } => format!("{written} → {read}"),
            P::Unparsable { written } => written.clone(),
        })
        .collect()
}

/// How a request is named in a message about it: its title, or its method and
/// URL when it hasn't been given one (an untitled request is still worth
/// pointing at).
fn request_label(e: &crate::hurl::HurlEntry) -> String {
    if e.title.trim().is_empty() {
        format!("{} {}", e.method, e.url)
    } else {
        e.title.clone()
    }
}

/// Drain background secret-resolution results, applying each to the matching
/// Global Environment and invalidating every collection's cached preview (any
/// of them might reference it). Disconnected
/// channels are dropped. Returns `true` while any resolution is still in
/// flight. Shared by both front-ends' per-frame/per-tick update loop.
pub fn drain_env_updates(
    pending: &mut Vec<Receiver<EnvUpdate>>,
    global_envs: &mut [Environment],
    collections: &mut [Collection],
) -> bool {
    if pending.is_empty() {
        return false;
    }
    let mut still = Vec::new();
    for rx in std::mem::take(pending) {
        let mut disconnected = false;
        loop {
            match rx.try_recv() {
                Ok(update) => {
                    for env in global_envs.iter_mut() {
                        if env.id == update.env_id {
                            env.apply_update(&update);
                            for col in collections.iter_mut() {
                                col.invalidate_request_json();
                            }
                        }
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if !disconnected {
            still.push(rx);
        }
    }
    *pending = still;
    !pending.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::Collection;
    use crate::environment::{EnvVar, Environment, ValueSource};
    use crate::hurl::{FormField, FormFieldKind, HurlEntry};

    #[test]
    fn request_json_is_alphabetically_ordered_and_round_trips() {
        let entry = HurlEntry {
            method: "POST".into(),
            url: "http://example.com/api".into(),
            // Deliberately out of order to prove keys come out sorted.
            headers: vec![
                KvRow::toggled("X-Zed", "z", true),
                KvRow::toggled("Authorization", "Bearer t", true),
            ],
            cookies: vec![KvRow::toggled("session", "abc", true)],
            queries: vec![KvRow::toggled("page", "2", true)],
            basic_auth: Some(("alice".into(), "secret".into())),
            form_fields: vec![
                FormField {
                    key: "name".into(),
                    value: "widget".into(),
                    kind: FormFieldKind::Text,
                    content_type: None,
                    base64_prefix: None,
                    enabled: true,
                    desc: String::new(),
                },
                FormField {
                    key: "file".into(),
                    value: "./a.bin".into(),
                    kind: FormFieldKind::File,
                    content_type: Some("application/octet-stream".into()),
                    base64_prefix: None,
                    enabled: true,
                    desc: String::new(),
                },
            ],
            body_src: Some(r#"{"a":1}"#.into()),
            ..Default::default()
        };

        let json = build_request_json(&entry);
        let expected = r#"{
  "basic_auth": {
    "pass": "secret",
    "user": "alice"
  },
  "body": {
    "a": 1
  },
  "cookies": {
    "session": "abc"
  },
  "form_fields": [
    {
      "key": "name",
      "type": "text",
      "value": "widget"
    },
    {
      "content_type": "application/octet-stream",
      "key": "file",
      "type": "file",
      "value": "./a.bin"
    }
  ],
  "headers": {
    "Authorization": "Bearer t",
    "X-Zed": "z"
  },
  "method": "POST",
  "query_params": {
    "page": "2"
  },
  "url": "http://example.com/api"
}"#;
        assert_eq!(json, expected);

        // Re-parsing yields the same request fields (headers/cookies/params are
        // sorted by key on the round trip, matching the serialized object).
        let back = apply_request_json(&HurlEntry::default(), &json).unwrap();
        assert_eq!(back.method, "POST");
        assert_eq!(back.url, "http://example.com/api");
        assert_eq!(back.basic_auth, Some(("alice".into(), "secret".into())));
        assert_eq!(
            back.headers,
            vec![
                ("Authorization".to_string(), "Bearer t".to_string(), true),
                ("X-Zed".to_string(), "z".to_string(), true),
            ]
        );
        assert_eq!(back.form_fields.len(), 2);
        assert_eq!(back.form_fields[1].kind, FormFieldKind::File);
        assert_eq!(back.body_src.as_deref(), Some("{\n  \"a\": 1\n}"));
    }

    #[test]
    fn apply_request_json_tolerates_non_string_scalars_and_unknown_form_type() {
        let base = HurlEntry::default();
        let text = r#"{
            "method": "GET",
            "url": "http://x",
            "headers": { "X-Count": 5 },
            "form_fields": [ { "key": "k", "value": "v", "type": "weird" } ]
        }"#;
        let entry = apply_request_json(&base, text).unwrap();
        assert_eq!(
            entry.headers,
            vec![("X-Count".to_string(), "5".to_string(), true)]
        );
        assert_eq!(entry.form_fields[0].kind, FormFieldKind::Text);
    }

    #[test]
    fn apply_request_json_rejects_input_without_method_or_url() {
        let base = HurlEntry::default();
        assert!(apply_request_json(&base, "[]").is_err());
        assert!(apply_request_json(&base, r#"{"url":"http://x"}"#).is_err());
    }

    fn me_entry() -> HurlEntry {
        HurlEntry {
            method: "GET".into(),
            url: "{{ BASE_URL }}/me".into(),
            headers: vec![KvRow::new("Authorization", "Bearer {{ API_TOKEN }}")],
            ..Default::default()
        }
    }

    fn env_token(value: &str, resolved: bool) -> Environment {
        Environment {
            source_baseline: None,
            id: 0,
            name: "e".into(),
            vars: vec![EnvVar {
                resolution_id: crate::environment::next_env_id(),
                runtime_override: false,
                key: "API_TOKEN".into(),
                value: value.into(),
                source: ValueSource::OnePassword,
                resolved,
                loading: false,
                original_value: value.into(),
                modified: false,
                user_added: false,
                raw: String::new(),
            }],
            path: None,
            git_origin: None,
        }
    }

    fn auth_header(col: &Collection, env: Option<&Environment>) -> String {
        let vars = collection_vars(env, &col.captures);
        let headers = resolve_entry(&col.entries[col.selected_entry], &vars).headers;
        headers
            .into_iter()
            .find(|(k, _)| k == "Authorization")
            .unwrap()
            .1
    }

    /// The send path is always rebuilt from the entry + current environment, so
    /// reloading an environment (e.g. once an `op://` secret exists) is reflected
    /// in the request without any cache to invalidate.
    #[test]
    fn reloading_environment_refreshes_the_sent_request() {
        let col = Collection::new("c".into(), vec![me_entry()]);

        // 1st load: the op:// reference doesn't resolve yet → sent unresolved.
        let env = env_token("{{ op://Eng/demo-api/token }}", false);
        assert!(
            auth_header(&col, Some(&env)).contains("op://"),
            "unresolved ref is sent while missing"
        );

        // Secret now exists; reload the environment (resolved).
        let env = env_token("real-secret", true);

        assert_eq!(auth_header(&col, Some(&env)), "Bearer real-secret");
    }

    fn secret_var(key: &str, resolved: bool, loading: bool) -> EnvVar {
        EnvVar {
            resolution_id: crate::environment::next_env_id(),
            runtime_override: false,
            key: key.into(),
            value: "{{ op://x }}".into(),
            source: ValueSource::OnePassword,
            resolved,
            loading,
            original_value: "{{ op://x }}".into(),
            modified: false,
            user_added: false,
            raw: String::new(),
        }
    }

    fn env_with(vars: Vec<EnvVar>) -> Environment {
        Environment {
            source_baseline: None,
            id: 1,
            name: "e".into(),
            vars,
            path: None,
            git_origin: None,
        }
    }

    #[test]
    fn pending_secret_blocks_the_referencing_request() {
        let entry = HurlEntry {
            method: "GET".into(),
            url: "{{ BASE_URL }}/{{ API_TOKEN }}".into(),
            ..Default::default()
        };
        let col = Collection::new("c".into(), vec![entry]);
        let env = env_with(vec![secret_var("API_TOKEN", false, true)]);

        assert_eq!(
            pending_request_keys(&col, Some(&env)),
            vec!["API_TOKEN".to_string()]
        );
    }

    #[test]
    fn resolved_secret_does_not_block() {
        let entry = HurlEntry {
            method: "GET".into(),
            url: "{{ BASE_URL }}/{{ API_TOKEN }}".into(),
            ..Default::default()
        };
        let col = Collection::new("c".into(), vec![entry]);
        let env = env_with(vec![secret_var("API_TOKEN", true, false)]);

        assert!(pending_request_keys(&col, Some(&env)).is_empty());
    }

    #[test]
    fn unreferenced_pending_secret_does_not_block() {
        let entry = HurlEntry {
            method: "GET".into(),
            url: "{{ BASE_URL }}/plain".into(),
            ..Default::default()
        };
        let col = Collection::new("c".into(), vec![entry]);
        let env = env_with(vec![secret_var("OTHER", false, true)]);

        assert!(
            pending_request_keys(&col, Some(&env)).is_empty(),
            "request doesn't use the loading secret"
        );
    }

    #[test]
    fn pending_request_keys_all_checks_every_entry_not_just_the_selected_one() {
        let first = HurlEntry {
            method: "GET".into(),
            url: "{{ BASE_URL }}/plain".into(),
            ..Default::default()
        };
        let second = HurlEntry {
            method: "GET".into(),
            url: "{{ BASE_URL }}/{{ API_TOKEN }}".into(),
            ..Default::default()
        };
        let mut col = Collection::new("c".into(), vec![first, second]);
        col.selected_entry = 0; // the pending secret is only used by entry 1
        let env = env_with(vec![secret_var("API_TOKEN", false, true)]);

        assert!(
            pending_request_keys(&col, Some(&env)).is_empty(),
            "the selected entry alone doesn't reference it"
        );
        assert_eq!(
            pending_request_keys_all(&col, Some(&env)),
            vec!["API_TOKEN".to_string()],
            "Run All must check every entry, not just the selected one"
        );
    }

    // ── Undefined variables ───────────────────────────────────────────────

    fn plain_var(key: &str, value: &str) -> EnvVar {
        EnvVar {
            resolution_id: crate::environment::next_env_id(),
            runtime_override: false,
            key: key.into(),
            value: value.into(),
            source: ValueSource::Literal,
            resolved: true,
            loading: false,
            original_value: value.into(),
            modified: false,
            user_added: false,
            raw: String::new(),
        }
    }

    #[test]
    fn a_variable_no_one_defines_is_reported() {
        let entry = HurlEntry {
            method: "GET".into(),
            url: "{{ BASE_URL }}/{{ tokn }}".into(),
            ..Default::default()
        };
        let col = Collection::new("c".into(), vec![entry]);
        let env = env_with(vec![plain_var("BASE_URL", "http://x")]);

        assert_eq!(
            undefined_request_keys(&col, Some(&env)),
            vec!["tokn".to_string()],
            "the typo is named; the variable that exists is not"
        );
    }

    #[test]
    fn a_capture_name_counts_as_defined_before_it_has_a_value() {
        // The "log in, then use {{ token }}" shape: the value only exists
        // mid-run, but the collection is correct and must not be flagged.
        let login = HurlEntry {
            method: "POST".into(),
            url: "http://x/login".into(),
            captures: vec![("token".into(), "jsonpath \"$.token\"".into())],
            ..Default::default()
        };
        let use_it = HurlEntry {
            method: "GET".into(),
            url: "http://x/me?t={{ token }}".into(),
            ..Default::default()
        };
        let mut col = Collection::new("c".into(), vec![login, use_it]);
        col.selected_entry = 1;

        assert!(
            undefined_request_keys(&col, None).is_empty(),
            "a captured name is defined even before the capture has run"
        );
    }

    #[test]
    fn a_pending_secret_is_defined_not_undefined() {
        // It has a source and is on its way — that's WaitingSecrets' job to
        // report, and double-reporting it would be noise.
        let entry = HurlEntry {
            method: "GET".into(),
            url: "{{ API_TOKEN }}".into(),
            ..Default::default()
        };
        let col = Collection::new("c".into(), vec![entry]);
        let env = env_with(vec![secret_var("API_TOKEN", false, true)]);

        assert!(undefined_request_keys(&col, Some(&env)).is_empty());
    }

    #[test]
    fn with_no_environment_active_every_referenced_variable_is_undefined() {
        let entry = HurlEntry {
            method: "GET".into(),
            url: "{{ BASE_URL }}/x".into(),
            headers: vec![KvRow::toggled(
                "Authorization",
                "Bearer {{ API_KEY }}",
                true,
            )],
            ..Default::default()
        };
        let col = Collection::new("c".into(), vec![entry]);

        assert_eq!(
            undefined_request_keys(&col, None),
            vec!["API_KEY".to_string(), "BASE_URL".to_string()],
            "sorted, and headers are scanned as well as the URL"
        );
    }

    #[test]
    fn undefined_request_keys_all_checks_every_entry_and_dedupes() {
        let first = HurlEntry {
            method: "GET".into(),
            url: "{{ nope }}/a".into(),
            ..Default::default()
        };
        let second = HurlEntry {
            method: "GET".into(),
            url: "{{ nope }}/b".into(),
            ..Default::default()
        };
        let mut col = Collection::new("c".into(), vec![first, second]);
        col.selected_entry = 0;

        assert_eq!(
            undefined_request_keys_all(&col, None),
            vec!["nope".to_string()],
            "reported once, not once per entry that uses it"
        );
    }

    // ── Captures ──────────────────────────────────────────────────────────

    fn entry_with_generators(url: &str, rows: &[(&str, &str)]) -> HurlEntry {
        let mut e = HurlEntry {
            method: "GET".into(),
            url: url.into(),
            ..Default::default()
        };
        e.generators = rows
            .iter()
            .map(|(n, x)| (n.to_string(), x.to_string()))
            .collect();
        e
    }

    // ── Whole-file `# [Gen]` handling ──────────────────────────────────

    /// A minted name must belong to nobody. `nonce_2` is the obvious first
    /// choice for a second `nonce`, and taking it blind would hand the renamed
    /// request a value some other part of the collection is already using —
    /// trading a shared value for a stolen one.
    #[test]
    fn a_minted_name_steps_over_one_something_else_already_uses() {
        let mut third = entry_with_generators("https://z/{{nonce_2}}", &[("t", "\"x\"")]);
        third
            .captures
            .push(("nonce_3".into(), "jsonpath \"$.n\"".into()));
        let mut entries = vec![
            entry_with_generators("https://x/{{nonce}}", &[("nonce", "\"first\"")]),
            entry_with_generators("https://y/{{nonce}}", &[("nonce", "\"second\"")]),
            third,
        ];
        let renames = uniquify_batch_generators(&mut entries, &HashMap::new());
        assert_eq!(renames.len(), 1);
        // `nonce_2` is referenced by the third request and `nonce_3` is a
        // capture there, so the first free name is `nonce_4`.
        assert_eq!(renames[0].renamed, "nonce_4");
        assert_eq!(entries[1].url, "https://y/{{nonce_4}}");
    }

    /// An environment key is a name in use even though no request computes it.
    #[test]
    fn a_minted_name_never_takes_an_environment_key() {
        let vars: HashMap<String, String> =
            [("nonce_2".to_string(), "from-env".to_string())].into();
        let mut entries = vec![
            entry_with_generators("https://x/{{nonce}}", &[("nonce", "\"first\"")]),
            entry_with_generators("https://y/{{nonce}}", &[("nonce", "\"second\"")]),
        ];
        let renames = uniquify_batch_generators(&mut entries, &vars);
        assert_eq!(renames[0].renamed, "nonce_3");
    }

    /// A generator expression reads other variables by bare name, so a rename
    /// has to follow into the expression — but not into a string literal,
    /// where the same word is a value the request sends, not a variable.
    #[test]
    fn a_rename_follows_bare_names_in_expressions_but_not_string_literals() {
        let mut entries = vec![
            entry_with_generators("https://x/{{nonce}}", &[("nonce", "uuid()")]),
            entry_with_generators(
                "https://y/",
                &[
                    ("nonce", "uuid()"),
                    ("sig", "hmac_sha256(secret, concat(nonce, \"nonce\"))"),
                ],
            ),
        ];
        let renames = uniquify_batch_generators(&mut entries, &HashMap::new());
        assert_eq!(renames.len(), 1, "only `nonce` collides, not `sig`");
        assert_eq!(entries[1].generators[0].0, "nonce_2");
        assert_eq!(
            entries[1].generators[1].1, "hmac_sha256(secret, concat(nonce_2, \"nonce\"))",
            "the bare name moves, the literal stays"
        );
    }

    /// The rename reaches every part of the request that can ask for a value,
    /// not just the URL — a body signed with the wrong nonce is the whole
    /// point of doing this.
    #[test]
    fn a_rename_reaches_headers_body_and_asserts() {
        let mut second = entry_with_generators("https://y/", &[("nonce", "\"second\"")]);
        second
            .headers
            .push(crate::hurl::KvRow::new("X-N", "{{nonce}}"));
        second.body_src = Some("{\"n\": \"{{nonce}}\"}".into());
        second
            .asserts
            .push("jsonpath \"$.n\" == \"{{nonce}}\"".into());
        second
            .captures
            .push(("echo".into(), "jsonpath \"$.{{nonce}}\"".into()));
        let mut entries = vec![
            entry_with_generators("https://x/{{nonce}}", &[("nonce", "\"first\"")]),
            second,
        ];
        uniquify_batch_generators(&mut entries, &HashMap::new());
        let e = &entries[1];
        assert_eq!(e.headers[0].value, "{{nonce_2}}");
        assert_eq!(e.body_src.as_deref(), Some("{\"n\": \"{{nonce_2}}\"}"));
        assert_eq!(e.asserts[0], "jsonpath \"$.n\" == \"{{nonce_2}}\"");
        assert_eq!(e.captures[0].1, "jsonpath \"$.{{nonce_2}}\"");
        // …and no further than this request: the first is untouched.
        assert_eq!(entries[0].url, "https://x/{{nonce}}");
    }

    /// Three requests computing the same name are numbered in file order, and
    /// a request that repeats a name inside its own block keeps one name for
    /// both rows.
    #[test]
    fn a_third_claimant_is_numbered_on_and_a_repeat_within_a_block_stays_one_name() {
        let mut entries = vec![
            entry_with_generators("https://a/", &[("n", "\"1\"")]),
            entry_with_generators("https://b/", &[("n", "\"2\"")]),
            entry_with_generators("https://c/{{n}}", &[("n", "\"3\""), ("n", "\"3b\"")]),
        ];
        let renames = uniquify_batch_generators(&mut entries, &HashMap::new());
        assert_eq!(renames.len(), 2);
        assert_eq!(entries[1].generators[0].0, "n_2");
        assert_eq!(entries[2].generators[0].0, "n_3");
        assert_eq!(entries[2].generators[1].0, "n_3");
        assert_eq!(entries[2].url, "https://c/{{n_3}}");
    }

    /// Nothing is renamed where nothing collides: the names in the captures
    /// panel stay the ones the user wrote.
    #[test]
    fn a_file_without_collisions_is_left_exactly_as_it_was() {
        let before = vec![
            entry_with_generators("https://x/{{a}}", &[("a", "uuid()")]),
            entry_with_generators("https://y/{{b}}", &[("b", "uuid()")]),
        ];
        let mut entries = before.clone();
        assert!(uniquify_batch_generators(&mut entries, &HashMap::new()).is_empty());
        assert_eq!(
            crate::hurl::collection_to_hurl(&entries),
            crate::hurl::collection_to_hurl(&before)
        );
    }

    /// A batch run has one variable set for the whole file, so two requests
    /// that each compute `nonce` cannot each have their own — one would be sent
    /// the other's, which is how a signature ends up computed over the wrong
    /// nonce. The second claimant is therefore renamed, and both values are
    /// bound.
    #[test]
    fn two_requests_computing_one_name_each_get_their_own_in_a_batch_run() {
        let mut entries = vec![
            entry_with_generators("https://x/{{nonce}}", &[("nonce", "\"first\"")]),
            entry_with_generators("https://y/{{nonce}}", &[("nonce", "\"second\"")]),
        ];
        let renames = uniquify_batch_generators(&mut entries, &HashMap::new());
        assert_eq!(renames.len(), 1);
        assert_eq!(renames[0].original, "nonce");
        assert_eq!(renames[0].renamed, "nonce_2");
        assert_eq!(renames[0].entry, 1);
        // The first request in the file keeps the name it was written with.
        assert_eq!(entries[0].generators[0].0, "nonce");
        assert_eq!(entries[0].url, "https://x/{{nonce}}");
        // The second asks for its own value, everywhere it asked for the old.
        assert_eq!(entries[1].generators[0].0, "nonce_2");
        assert_eq!(entries[1].url, "https://y/{{nonce_2}}");

        let blocks = expand_batch_generators(
            &entries,
            &HashMap::new(),
            &crate::generators::SystemSource::new(),
        );
        assert_eq!(blocks.bound.get("nonce").map(String::as_str), Some("first"));
        assert_eq!(
            blocks.bound.get("nonce_2").map(String::as_str),
            Some("second")
        );
        assert!(blocks.errors.is_empty(), "{:?}", blocks.errors);
    }

    /// Only a *second request* claiming the name is a collision. One request
    /// listing a name twice is that block's own business, and renaming half of
    /// it would break the request to fix a problem it doesn't have.
    #[test]
    fn one_request_is_never_in_collision_with_itself() {
        let col = Collection::new(
            "c".into(),
            vec![entry_with_generators(
                "https://x/",
                &[("n", "\"a\""), ("n", "\"b\"")],
            )],
        );
        assert!(generator_collisions(&col).is_empty());

        let mut entries = vec![
            entry_with_generators("https://x/", &[("n", "\"a\""), ("n", "\"b\"")]),
            entry_with_generators("https://y/", &[("other", "\"c\"")]),
        ];
        assert!(uniquify_batch_generators(&mut entries, &HashMap::new()).is_empty());
        assert_eq!(entries[0].generators[1].0, "n");
    }

    /// A later block may read what an earlier one computed — the same reading
    /// streaming gives, so moving between the two modes doesn't change which
    /// names resolve.
    #[test]
    fn a_later_gen_block_can_read_an_earlier_one_in_batch() {
        let entries = vec![
            entry_with_generators("https://x/", &[("base", "\"abc\"")]),
            entry_with_generators("https://y/", &[("derived", "base")]),
        ];
        let blocks = expand_batch_generators(
            &entries,
            &HashMap::new(),
            &crate::generators::SystemSource::new(),
        );
        assert_eq!(blocks.bound.get("derived").map(String::as_str), Some("abc"));
    }

    /// Failures are reported per request: "one of them is wrong" is not a
    /// report when the file has thirty requests in it.
    #[test]
    fn a_failing_block_is_reported_against_its_own_request() {
        let mut bad = entry_with_generators("https://y/", &[("sig", "nope()")]);
        bad.title = "Sign".into();
        let entries = vec![entry_with_generators("https://x/", &[("n", "uuid")]), bad];
        let blocks = expand_batch_generators(
            &entries,
            &HashMap::new(),
            &crate::generators::SystemSource::new(),
        );
        assert_eq!(blocks.errors.len(), 1);
        assert_eq!(blocks.errors[0].0, "Sign");
    }

    /// The pre-flight warning the front-ends show, which reads the collection
    /// rather than evaluating anything.
    #[test]
    fn generator_collisions_names_only_what_two_requests_share() {
        let col = Collection::new(
            "c".into(),
            vec![
                entry_with_generators("https://x/", &[("nonce", "uuid"), ("ts", "timestamp")]),
                entry_with_generators("https://y/", &[("nonce", "uuid")]),
            ],
        );
        assert_eq!(generator_collisions(&col), vec!["nonce".to_string()]);
    }

    /// A computed value is a result of the send, not a detail of it: the
    /// request after the one that signed itself has to be able to echo the
    /// nonce, so the value has to travel out of the send that made it rather
    /// than be recomputed (which would produce a different `uuid`).
    #[test]
    fn a_send_hands_back_what_its_gen_block_computed() {
        let entry = entry_with_generators("https://127.0.0.1:1/", &[("nonce", "\"fixed\"")]);
        let (_out, generated, _errs) =
            run_resolved_entry_reporting(&entry, &HashMap::new(), None, &[]);
        assert_eq!(
            generated.get("nonce").map(String::as_str),
            Some("fixed"),
            "the connection failing doesn't unmake the value it was sent with"
        );
    }

    /// A name the `# [Gen]` block computes is defined by that block. Before
    /// `defined_keys` knew about generators, a request that signed itself
    /// correctly was still reported as referring to an undefined variable.
    #[test]
    fn a_generated_name_is_not_reported_as_undefined() {
        let col = Collection::new(
            "c".into(),
            vec![entry_with_generators(
                "https://x/?n={{nonce}}",
                &[("nonce", "uuid")],
            )],
        );
        assert!(
            undefined_request_keys(&col, None).is_empty(),
            "the block defines nonce"
        );
        assert!(
            generator_problems(&col, None).is_empty(),
            "and the row evaluates"
        );
    }

    /// A row that cannot evaluate is *reported*, not blocked: nothing binds
    /// `sig`, so `{{sig}}` goes out literally and the server rejects it loudly.
    /// The report exists to name the actual mistake instead of leaving the user
    /// to infer it from a 401.
    #[test]
    fn a_generator_row_that_cannot_evaluate_is_reported() {
        let col = Collection::new(
            "c".into(),
            vec![entry_with_generators(
                "https://x/?s={{sig}}",
                &[("sig", "hmac_sha526(k, m)")],
            )],
        );
        let problems = generator_problems(&col, None);
        assert_eq!(problems.len(), 1, "one bad row, one report");
        assert!(
            matches!(
                &problems[0],
                crate::generators::GenError::UnknownFunction { name, function }
                    if name == "sig" && function == "hmac_sha526"
            ),
            "the report names the row and the misspelling: {:?}",
            problems[0]
        );
    }

    /// A request that never leaves has still *finished*, and has to say so.
    /// A failed `# [Gen]` row means nothing is built and no entry runs, and
    /// the arm that handles "nothing ran" used to set the error and stop —
    /// leaving the entry stamped `Running`, so the spinner and "Sending…" sat
    /// there for the rest of the session. The one case where the client knows
    /// immediately that the send is hopeless looked exactly like a request
    /// waiting on a dead server.
    #[test]
    fn a_request_that_could_not_be_built_still_reports_that_it_is_over() {
        let col = Collection::new(
            "c".into(),
            vec![entry_with_generators(
                "https://x/?s={{sig}}",
                &[("sig", "hmac_sha526(k, m)")],
            )],
        );
        let state = Arc::new(Mutex::new(ApiResponse::default()));
        let rx = run_collection(&col, None, state).expect("the run starts");
        let update = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("a refusal is still an ending, and must be announced");
        assert!(!update.ok, "a request that never left did not pass");
        assert!(
            update.response.error.contains("hmac_sha526"),
            "and the response says which row stopped it: {:?}",
            update.response.error
        );
        assert!(!update.response.loading, "nothing is in flight any more");

        // A second run, drained the way a front-end drains it (the first
        // update was consumed by `recv_timeout` above).
        let state = Arc::new(Mutex::new(ApiResponse::default()));
        let rx = run_collection(&col, None, state).expect("the run starts");
        let mut cols = [col];
        cols[0].entries[0].last_run = RunStatus::Running;
        let mut pending = vec![rx];
        for _ in 0..5 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            drain_capture_updates(&mut pending, &mut cols);
        }
        assert_eq!(
            cols[0].entries[0].last_run,
            RunStatus::Failed,
            "so the front-end stops spinning"
        );
    }

    /// Every failing row is reported, not just the first, so a block with two
    /// mistakes takes one round of fixing rather than two.
    #[test]
    fn every_failing_generator_row_is_reported() {
        let col = Collection::new(
            "c".into(),
            vec![entry_with_generators(
                "https://x/",
                &[("a", "nope()"), ("b", "uuid"), ("c", "{{")],
            )],
        );
        let problems = generator_problems(&col, None);
        let rows: Vec<&str> = problems.iter().map(|e| e.row()).collect();
        assert_eq!(rows, vec!["a", "c"], "b is fine and says nothing");
    }

    /// `generator_problems` only looks at the selected request; `_all` looks at
    /// every one, matching the two run commands they back.
    #[test]
    fn generator_problems_follow_the_selection() {
        let mut col = Collection::new(
            "c".into(),
            vec![
                entry_with_generators("https://x/", &[("a", "uuid")]),
                entry_with_generators("https://y/", &[("b", "nope()")]),
            ],
        );
        col.selected_entry = 0;
        assert!(
            generator_problems(&col, None).is_empty(),
            "entry 0 is sound"
        );
        assert_eq!(
            generator_problems_all(&col, None).len(),
            1,
            "Run All still sees entry 1's mistake"
        );
    }

    /// A generated name keeps its braces in the preview rather than showing a
    /// value: the value doesn't exist until the request is sent, and inventing
    /// one per frame would flicker and still not be what goes on the wire.
    #[test]
    fn a_generated_name_previews_as_computed() {
        let col = Collection::new(
            "c".into(),
            vec![entry_with_generators("https://x/", &[("nonce", "uuid")])],
        );
        let map = subst_map(&col, None);
        let info = map.get("nonce").expect("the generator name is known");
        assert_eq!(info.kind, SubstKind::Computed);
        assert!(info.shown.is_none(), "no value is invented for the preview");
    }

    #[test]
    fn collection_vars_includes_captures_overriding_env() {
        let env = env_with(vec![EnvVar {
            resolution_id: crate::environment::next_env_id(),
            runtime_override: false,
            key: "access_token".into(),
            value: "from-env".into(),
            source: ValueSource::Literal,
            resolved: true,
            loading: false,
            original_value: "from-env".into(),
            modified: false,
            user_added: false,
            raw: String::new(),
        }]);
        let mut captures = HashMap::new();
        captures.insert("access_token".to_string(), "from-capture".to_string());

        let vars = collection_vars(Some(&env), &captures);
        assert_eq!(
            vars.get("access_token").unwrap(),
            "from-capture",
            "a fresh capture wins over env"
        );
    }

    /// The top-bar Base URL must not act as a `{{ BASE_URL }}` source: when the
    /// environment doesn't define `BASE_URL`, the placeholder stays unresolved.
    #[test]
    fn base_url_is_not_substituted_from_app_vars() {
        let env = env_with(vec![EnvVar {
            resolution_id: crate::environment::next_env_id(),
            runtime_override: false,
            key: "API_TOKEN".into(),
            value: "t".into(),
            source: ValueSource::Literal,
            resolved: true,
            loading: false,
            original_value: "t".into(),
            modified: false,
            user_added: false,
            raw: String::new(),
        }]);
        let vars = collection_vars(Some(&env), &HashMap::new());
        assert!(
            !vars.contains_key("BASE_URL"),
            "BASE_URL is not injected from the app"
        );
        assert_eq!(
            substitute("{{ BASE_URL }}/me", &vars),
            "{{ BASE_URL }}/me",
            "an unresolved {{ BASE_URL }} is left intact so the user notices"
        );
    }

    #[test]
    fn drain_capture_updates_routes_to_the_matching_collection() {
        let c1 = Collection::new("c1".into(), vec![]);
        let mut c2 = Collection::new("c2".into(), vec![HurlEntry::default()]);
        // c2 has a cached preview that must be invalidated when captures arrive.
        c2.request_json_for = Some(0);
        let target = c2.id;

        let (tx, rx) = mpsc::channel();
        let mut values = HashMap::new();
        values.insert("access_token".to_string(), "tok".to_string());
        let response = ApiResponse {
            status: 200,
            body: "ok".into(),
            ..Default::default()
        };
        tx.send(CaptureUpdate {
            col_id: target,
            entry_idx: 0,
            ok: true,
            values,
            response,
        })
        .unwrap();
        drop(tx); // sender gone -> receiver disconnects after the one message

        let mut pending = vec![rx];
        let mut cols = [c1, c2];
        // Drain a few passes so the queued message is consumed.
        for _ in 0..3 {
            drain_capture_updates(&mut pending, &mut cols);
        }

        assert_eq!(
            cols[1].captures.get("access_token").unwrap(),
            "tok",
            "matching collection updated"
        );
        assert!(cols[0].captures.is_empty(), "other collection untouched");
        assert_eq!(cols[1].request_json_for, None, "target preview invalidated");
        assert_eq!(
            cols[1].entries[0].last_response.as_ref().map(|r| r.status),
            Some(200),
            "the entry remembers its own last response"
        );
    }

    /// `run_all_entries` always returns a receiver for a non-empty collection
    /// (unlike `run_collection`, which only returns one when there are
    /// captures) — the caller needs it purely to learn per-entry pass/fail.
    /// Doesn't wait for the background run to finish (this environment's test
    /// network hangs rather than fails fast on unroutable hosts — see
    /// `tui::tests::app_in_main_pane`'s doc comment) — only that the run was
    /// actually kicked off.
    #[test]
    fn run_all_entries_returns_a_receiver_for_a_non_empty_collection() {
        let e1 = HurlEntry {
            method: "GET".into(),
            url: "http://192.0.2.1/one".into(),
            ..Default::default()
        };
        let e2 = HurlEntry {
            method: "GET".into(),
            url: "http://192.0.2.1/two".into(),
            ..Default::default()
        };
        let col = Collection::new("c".into(), vec![e1, e2]);
        let state = Arc::new(Mutex::new(ApiResponse::default()));

        assert!(
            run_all_entries(&col, None, state, false).is_some(),
            "a non-empty collection must start a streaming run"
        );
    }

    #[test]
    fn run_all_entries_rejects_a_body_form_conflict_naming_the_offending_entry() {
        let ok_entry = HurlEntry {
            method: "GET".into(),
            url: "http://192.0.2.1/ok".into(),
            ..Default::default()
        };
        let bad_entry = HurlEntry {
            title: "Bad One".into(),
            method: "POST".into(),
            url: "http://192.0.2.1/bad".into(),
            body_src: Some("{}".into()),
            form_fields: vec![FormField {
                key: "f".into(),
                value: "v".into(),
                enabled: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let col = Collection::new("c".into(), vec![ok_entry, bad_entry]);
        let state = Arc::new(Mutex::new(ApiResponse::default()));

        let rx = run_all_entries(&col, None, state.clone(), false);

        assert!(rx.is_none(), "must not start a run that can never be built");
        let r = state.lock().unwrap();
        assert!(!r.loading);
        assert!(
            r.error.contains("Body") && r.error.contains("Form") && r.error.contains("Bad One")
        );
    }

    // ── Substitution status classification (colour coding) ────────────────

    #[test]
    fn subst_map_classifies_variables_by_status() {
        use crate::environment::SECRET_MASK;
        let env = env_with(vec![
            EnvVar {
                resolution_id: crate::environment::next_env_id(),
                runtime_override: false,
                key: "HOST".into(),
                value: "h".into(),
                source: ValueSource::Literal,
                resolved: true,
                loading: false,
                original_value: "h".into(),
                modified: false,
                user_added: false,
                raw: String::new(),
            },
            EnvVar {
                resolution_id: crate::environment::next_env_id(),
                runtime_override: false,
                key: "PORT".into(),
                value: "8080".into(),
                source: ValueSource::ProcessEnv,
                resolved: true,
                loading: false,
                original_value: "8080".into(),
                modified: false,
                user_added: false,
                raw: String::new(),
            },
            secret_var("TOK", false, true),  // loading (pending)
            secret_var("BAD", false, false), // failed
            EnvVar {
                resolution_id: crate::environment::next_env_id(),
                runtime_override: false,
                key: "SECRET".into(),
                value: "real".into(),
                source: ValueSource::OnePassword,
                resolved: true,
                loading: false,
                original_value: "real".into(),
                modified: false,
                user_added: false,
                raw: String::new(),
            },
        ]);
        let mut col = Collection::new(
            "c".into(),
            vec![HurlEntry {
                captures: vec![("token".into(), "jsonpath \"$.t\"".into())],
                ..Default::default()
            }],
        );
        col.captures.insert("post_id".into(), "42".into());

        let m = subst_map(&col, Some(&env));
        assert!(matches!(m["HOST"].kind, SubstKind::Literal));
        assert_eq!(
            m["HOST"].shown.as_deref(),
            Some("h"),
            "literal is substituted"
        );
        assert!(matches!(m["PORT"].kind, SubstKind::Loaded));
        assert_eq!(
            m["PORT"].shown.as_deref(),
            Some("8080"),
            "env-var value is substituted"
        );
        assert!(
            matches!(m["TOK"].kind, SubstKind::Pending) && m["TOK"].shown.is_none(),
            "loading secret is pending, kept"
        );
        assert!(
            matches!(m["BAD"].kind, SubstKind::Failed) && m["BAD"].shown.is_none(),
            "failed secret is red, kept"
        );
        assert!(matches!(m["SECRET"].kind, SubstKind::Loaded));
        assert_eq!(
            m["SECRET"].shown.as_deref(),
            Some(SECRET_MASK),
            "a resolved secret is masked, not revealed"
        );
        assert!(
            matches!(m["token"].kind, SubstKind::Failed) && m["token"].shown.is_none(),
            "uninitialised capture is red, kept"
        );
        assert!(matches!(m["post_id"].kind, SubstKind::Loaded));
        assert_eq!(
            m["post_id"].shown.as_deref(),
            Some("42"),
            "an initialised capture is substituted"
        );
    }

    #[test]
    fn subst_display_substitutes_known_and_keeps_unavailable() {
        let env = env_with(vec![
            EnvVar {
                resolution_id: crate::environment::next_env_id(),
                runtime_override: false,
                key: "HOST".into(),
                value: "example.test".into(),
                source: ValueSource::Literal,
                resolved: true,
                loading: false,
                original_value: "example.test".into(),
                modified: false,
                user_added: false,
                raw: String::new(),
            },
            secret_var("TOK", false, true), // loading -> kept
        ]);
        let col = Collection::new("c".into(), vec![]);
        let m = subst_map(&col, Some(&env));
        assert_eq!(
            subst_display("{{ HOST }}/{{ TOK }}/{{ NOPE }}", &m),
            "example.test/{{ TOK }}/{{ NOPE }}",
            "known values are substituted; pending and unknown placeholders are kept",
        );
    }

    // --- request-level parameter defaults ---------------------------------

    /// A request that declares a parameter and is opened on its own runs with
    /// the author's sample value — the whole point of the feature: the request
    /// stays usable outside the report that drives it.
    #[test]
    fn a_declared_parameter_supplies_its_default_when_nobody_binds_it() {
        let entry = param_entry("FILE", "./samples/invoice.pdf");
        let vars = HashMap::new();

        let effective = effective_vars_reporting(&entry, &vars, None).0;

        assert_eq!(
            effective.get("FILE"),
            Some(&"./samples/invoice.pdf".to_string()),
        );
        assert_eq!(
            resolve_entry(&entry, &effective).form_fields[0].value,
            "./samples/invoice.pdf",
            "the default reaches the multipart file field as a real path",
        );
    }

    /// The same request driven from a PaperTrail loop takes the loop's value.
    /// Hurl's own reading of an `[Options] variable:` row is the opposite (it
    /// overwrites the caller), so this is the flip that makes one request serve
    /// both a person and a report.
    #[test]
    fn a_caller_binding_beats_the_declared_default() {
        let entry = param_entry("FILE", "./samples/invoice.pdf");
        let vars = HashMap::from([("FILE".to_string(), "./inbox/real.pdf".to_string())]);

        let effective = effective_vars_reporting(&entry, &vars, None).0;

        assert_eq!(effective.get("FILE"), Some(&"./inbox/real.pdf".to_string()));
    }

    /// The bound row is removed from the entry that is handed to Hurl, so the
    /// request cannot re-assert its own value in the parts PaperBoy does not
    /// substitute itself (`[Captures]`/`[Asserts]`).
    #[test]
    fn the_run_entry_never_carries_a_variable_option_to_hurl() {
        let entry = param_entry("FILE", "./samples/invoice.pdf");
        let vars = HashMap::from([("FILE".to_string(), "./inbox/real.pdf".to_string())]);

        let mut run_entry = to_run_entry(&entry, resolve_entry(&entry, &vars));
        strip_variable_options(&mut run_entry);

        assert!(
            run_entry.options.iter().all(|r| r.key != "variable"),
            "a variable: row would override the caller inside Hurl",
        );
        assert!(
            run_entry.options.iter().any(|r| r.key == "retry"),
            "behavioural options are untouched",
        );
    }

    /// A whole-collection run hands the file to Hurl unresolved, so only the
    /// *bound* defaults are removed — the rest stay in for Hurl to apply, which
    /// is what a default should do.
    #[test]
    fn a_whole_file_run_strips_only_the_defaults_the_caller_bound() {
        let mut entries = vec![param_entry("FILE", "./samples/invoice.pdf")];
        entries[0]
            .options
            .push(KvRow::new("variable", "MODE=draft"));
        let vars = HashMap::from([("FILE".to_string(), "./inbox/real.pdf".to_string())]);

        assert!(strip_bound_variable_options(&mut entries, &vars));

        let rows: Vec<&str> = entries[0]
            .options
            .iter()
            .map(|r| r.value.as_str())
            .collect();
        assert_eq!(
            rows,
            vec!["3", "MODE=draft"],
            "the bound FILE default is gone; the unbound MODE default survives",
        );
    }

    /// Nothing to strip means nothing to re-serialize: the CLI runs a plain
    /// `.hurl` file verbatim, and round-tripping one nobody parameterised would
    /// be churn for its own sake.
    #[test]
    fn a_whole_file_run_reports_when_it_changed_nothing() {
        let mut entries = vec![param_entry("FILE", "./samples/invoice.pdf")];

        assert!(!strip_bound_variable_options(&mut entries, &HashMap::new()));
        assert_eq!(entries[0].options.len(), 2);
    }

    /// One parameter may be written in terms of another, and in terms of a
    /// caller-supplied variable — defaults are applied in written order so the
    /// composition is predictable rather than hash-order luck.
    #[test]
    fn a_default_may_reference_another_variable() {
        let mut entry = param_entry("SAMPLES", "{{ROOT}}/samples");
        entry
            .options
            .push(KvRow::new("variable", "DOC={{SAMPLES}}/invoice.pdf"));
        let vars = HashMap::from([("ROOT".to_string(), "/srv".to_string())]);

        let effective = effective_vars_reporting(&entry, &vars, None).0;

        assert_eq!(effective.get("SAMPLES"), Some(&"/srv/samples".to_string()));
        assert_eq!(
            effective.get("DOC"),
            Some(&"/srv/samples/invoice.pdf".to_string()),
        );
    }

    /// `[Options]` is a free-text grid the user may be mid-way through typing.
    /// A half-written row is ignored, never an error that refuses the send.
    #[test]
    fn malformed_and_disabled_parameter_rows_are_ignored() {
        let mut entry = param_entry("FILE", "./samples/invoice.pdf");
        entry.options = vec![
            KvRow::new("variable", "no-equals-sign"),
            KvRow::new("variable", "=novalue"),
            KvRow::new("variable", "SPACED NAME=x"),
            KvRow::toggled("variable", "OFF=x", false),
            KvRow::new("VARIABLE", "SHOUTED=y"),
        ];

        assert_eq!(
            entry.variable_defaults(),
            vec![("SHOUTED".to_string(), "y".to_string())],
            "only the well-formed enabled row counts, and the option name is \
             matched case-insensitively",
        );
    }

    /// A request that declares nothing is handed the caller's own map, not a
    /// clone of it — a send is hot enough that the common case should allocate
    /// nothing.
    #[test]
    fn a_request_without_parameters_borrows_the_callers_variables() {
        let entry = me_entry();
        let vars = HashMap::from([("TOKEN".to_string(), "abc".to_string())]);

        assert!(matches!(
            effective_vars_reporting(&entry, &vars, None).0,
            std::borrow::Cow::Borrowed(_)
        ));
    }

    /// A request declaring `FILE` for a `[Multipart]` file field — the case the
    /// feature exists for.
    fn param_entry(name: &str, default: &str) -> HurlEntry {
        HurlEntry {
            title: "upload_document".into(),
            method: "POST".into(),
            url: "https://example.test/documents".into(),
            options: vec![
                KvRow::new("retry", "3"),
                KvRow::new("variable", format!("{name}={default}")),
            ],
            is_multipart: true,
            form_fields: vec![FormField {
                key: "file".into(),
                value: format!("{{{{{name}}}}}"),
                kind: FormFieldKind::File,
                enabled: true,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    /// A failed `[Gen]` row leaves its name unbound, so running on would send
    /// `{{sig}}` where a signature belongs. The interactive send refuses; the
    /// report runner used to throw the errors away and send it anyway, which
    /// is the one path with nobody watching.
    #[test]
    fn a_request_whose_computed_value_failed_is_not_sent() {
        let entry = HurlEntry {
            method: "GET".to_string(),
            url: "http://127.0.0.1:9/{{sig}}".to_string(),
            generators: vec![("sig".to_string(), "hmac_sha526(k, m)".to_string())],
            ..Default::default()
        };
        let out = run_resolved_entry(&entry, &HashMap::new(), None, &[]);
        assert!(out.entries.is_empty(), "nothing was sent");
        let error = out.error.unwrap_or_default();
        assert!(
            error.contains("hmac_sha526"),
            "and the reason names the row's fault: {error}"
        );
    }

    #[test]
    fn base64_file_generators_read_binary_paths_relative_to_the_collection() {
        let root = std::env::temp_dir().join(format!(
            "paperboy-base64-file-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("image data.bin");
        std::fs::write(&path, [0, 255, 65, 128]).unwrap();
        let (port, seen) = recording_server(1);
        let entry = HurlEntry {
            method: "GET".into(),
            url: format!("http://127.0.0.1:{port}/"),
            headers: vec![KvRow::new("X-Image", "{{image}}")],
            generators: vec![("image".into(), "base64_file(image_path)".into())],
            ..Default::default()
        };
        let mut vars = HashMap::from([("image_path".into(), "image data.bin".into())]);
        let out = run_resolved_entry(&entry, &vars, Some(&root), &[]);
        assert!(out.error.is_none(), "{:?}", out.error);
        assert!(seen.lock().unwrap()[0].contains("X-Image: AP9BgA=="));

        vars.insert("image_path".into(), path.to_str().unwrap().into());
        let (bound, errors) = effective_vars_reporting(&entry, &vars, Some(&root.join("other")));
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(bound["image"], "AP9BgA==");

        std::fs::write(&path, []).unwrap();
        let (bound, errors) = effective_vars_reporting(&entry, &vars, Some(&root));
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(bound["image"], "");
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn base64_file_errors_refuse_the_request_instead_of_sending_a_stale_value() {
        let entry = HurlEntry {
            method: "GET".into(),
            url: "http://127.0.0.1:9/".into(),
            generators: vec![("image".into(), "base64_file(image_path)".into())],
            ..Default::default()
        };
        for path in ["", "missing/paperboy-image-file.bin"] {
            let vars = HashMap::from([
                ("image_path".into(), path.into()),
                ("image".into(), "stale value".into()),
            ]);
            let out = run_resolved_entry(&entry, &vars, Some(&std::env::temp_dir()), &[]);
            assert!(out.entries.is_empty());
            let error = out.error.expect("file failure must be reported");
            assert!(error.contains("base64_file"), "{error}");
            assert!(
                error.contains(if path.is_empty() { "empty" } else { path }),
                "{error}"
            );
        }
    }

    #[test]
    fn base64_file_preflight_defers_io_but_keeps_independent_errors() {
        let mut entry = HurlEntry {
            generators: vec![
                ("image".into(), r#"base64_file("missing/image.bin")"#.into()),
                ("quoted".into(), "json_string(image)".into()),
                ("encoded".into(), "base64(quoted)".into()),
            ],
            ..Default::default()
        };
        assert!(describe_generator_errors(&entry, None, &HashMap::new()).is_empty());
        entry
            .generators
            .push(("invalid".into(), "base64_file()".into()));
        assert!(matches!(
            describe_generator_errors(&entry, None, &HashMap::new()).as_slice(),
            [GenError::Arity { .. }]
        ));
    }

    /// A pinned clock and "random" source, so a computed value can be asserted.
    struct Fixed;
    impl crate::generators::GenSource for Fixed {
        fn now(&self) -> (i64, u32) {
            (1_700_000_000, 0)
        }
        fn fill_random(&self, buf: &mut [u8]) {
            for (i, b) in buf.iter_mut().enumerate() {
                *b = i as u8;
            }
        }
        fn counter(&self, _name: &str) -> u64 {
            1
        }
    }

    /// A tiny loopback HTTP server that records the request bytes it was sent,
    /// so a test can assert on what actually reached the wire. Returns the bound
    /// port and a handle to the recorded requests.
    fn recording_server(responses: usize) -> (u16, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = listener.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let record = std::sync::Arc::clone(&seen);
        std::thread::spawn(move || {
            for _ in 0..responses {
                let Ok((mut sock, _)) = listener.accept() else {
                    return;
                };
                let mut buf = [0u8; 8192];
                let n = sock.read(&mut buf).unwrap_or(0);
                record
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buf[..n]).to_string());
                let _ = sock.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                );
                let _ = sock.flush();
            }
        });
        (port, seen)
    }

    /// A request whose `# [Gen]` block failed is not sent by a streaming run.
    ///
    /// The failed row leaves its name unbound -- and something else of that
    /// name is then used in its place: an environment value, a capture from an
    /// earlier request. The request goes out looking perfectly well-formed,
    /// signed with the wrong thing, and is answered 200. That is the worst
    /// shape a fault can take in an API client: the run *passes*. A single
    /// send has always refused; the whole-collection run reported the error
    /// and sent it anyway.
    #[test]
    fn a_streaming_run_does_not_send_a_request_whose_block_failed() {
        let (port, seen) = recording_server(1);
        let mut e = HurlEntry::from_fields(
            "Signed",
            "GET",
            &format!("http://127.0.0.1:{port}/orders"),
            vec![KvRow::new("X-Sig", "{{sig}}")],
            "",
        );
        e.generators = vec![("sig".to_string(), "no_such_function()".to_string())];
        let entries = vec![e];
        let content = collection_to_hurl(&entries);
        // The environment binds the very name the block failed to compute,
        // which is what used to go out.
        let vars = HashMap::from([("sig".to_string(), "from-the-environment".to_string())]);
        let out = crate::hurl::run::run_hurl_streaming_with(
            &content,
            &vars,
            None,
            move |i, known| {
                let entry = &entries[i];
                let mut merged = known.clone();
                let errs = crate::generators::expand(
                    &entry.generators,
                    &mut merged,
                    &crate::generators::SystemSource::new(),
                );
                if !errs.is_empty() {
                    return crate::hurl::EntrySetup::Skip {
                        reason: "block failed".to_string(),
                    };
                }
                crate::hurl::EntrySetup::Bind(
                    entry
                        .generators
                        .iter()
                        .filter_map(|(n, _)| merged.get(n).map(|v| (n.clone(), v.clone())))
                        .collect(),
                )
            },
            |_| {},
            |_, _, _| {},
        );

        assert!(
            seen.lock().unwrap().is_empty(),
            "nothing may reach the wire: {:?}",
            seen.lock().unwrap()
        );
        assert_eq!(out.entries.len(), 1, "the entry is still accounted for");
        assert!(!out.entries[0].ok, "and it is a failure, not a pass");
        assert_eq!(out.entries[0].entry_index, 0, "credited to its own request");
        assert!(
            out.entries[0].url.contains("/orders"),
            "and says which request it was: {:?}",
            out.entries[0].url
        );
    }

    /// The same, for a batch run. Batch is one Hurl call over the whole file,
    /// so it cannot skip the one request -- it refuses the run instead, which
    /// is still better than sending a signature computed from nothing.
    #[test]
    fn a_batch_run_is_refused_when_a_block_failed() {
        let mut e = HurlEntry::from_fields(
            "Signed",
            "GET",
            "http://127.0.0.1:1/orders",
            vec![KvRow::new("X-Sig", "{{sig}}")],
            "",
        );
        e.generators = vec![("sig".to_string(), "no_such_function()".to_string())];
        let vars = HashMap::from([("sig".to_string(), "from-the-environment".to_string())]);
        let blocks = expand_batch_generators(&[e], &vars, &Fixed);
        assert_eq!(blocks.errors.len(), 1, "the failure is reported");
        assert!(
            !blocks.bound.contains_key("sig"),
            "and nothing is bound for the row that failed"
        );
    }

    /// A computed value must never reach the request preview: a generator name
    /// keeps its `{{braces}}` in the *computed* colour, even after the block's
    /// last result has been merged into `Collection::captures`. Otherwise an
    /// HMAC-of-a-secret would be shown in plaintext, and the preview would show
    /// the previous send's value while the next send computes a fresh one.
    #[test]
    fn a_computed_value_never_reaches_the_preview() {
        let mut col = Collection::new("c".to_string(), vec![]);
        let mut e = HurlEntry::from_fields(
            "Signed",
            "GET",
            "http://h/a",
            vec![KvRow::new("Authorization", "{{sig}}")],
            "",
        );
        e.generators = vec![(
            "sig".to_string(),
            r#"hmac_sha256(API_SECRET, "canonical")"#.to_string(),
        )];
        col.entries.push(e);

        // What a completed send leaves behind: the block's result folded into
        // the captures.
        col.captures.insert(
            "sig".to_string(),
            "9f8e7d6c5b4a-hmac-of-a-secret".to_string(),
        );

        let map = subst_map(&col, None);
        assert_eq!(
            map["sig"].kind,
            SubstKind::Computed,
            "a name the block defines stays Computed even when captured"
        );
        let shown = subst_display("Authorization: {{sig}}", &map);
        assert_eq!(
            shown, "Authorization: {{sig}}",
            "the preview keeps the braces rather than showing the value"
        );
    }

    /// A whole-collection run must let a generator read its own request's
    /// `[Options] variable:` rows, exactly as a single send does — otherwise a
    /// signature over a declared key binds nothing and `{{sig}}` goes out
    /// literally. The streaming path now layers the entry's own defaults before
    /// evaluating the block.
    #[test]
    fn a_generator_sees_its_own_requests_parameters_in_a_run_all() {
        let (port, seen) = recording_server(1);
        let mut e = HurlEntry::from_fields(
            "Signed",
            "GET",
            &format!("http://127.0.0.1:{port}/orders"),
            vec![KvRow::new("X-Sig", "{{sig}}")],
            "",
        );
        e.options = vec![KvRow::new("variable", "SAMPLE_KEY=s3cret")];
        e.generators = vec![(
            "sig".to_string(),
            r#"hmac_sha256(SAMPLE_KEY, "m")"#.to_string(),
        )];

        // What a single send computes, for reference — this one always worked.
        let empty = HashMap::new();
        let (vars, errs) = effective_vars_reporting(&e, &empty, None);
        assert!(errs.is_empty(), "a single send resolves it: {errs:?}");
        let expected = vars["sig"].clone();

        // What "Run All" / `paperboy -c` do: the block is evaluated in
        // `before_entry`, over what the run has bound at that moment — which now
        // includes the entry's own `[Options] variable:` rows.
        let entries = vec![e];
        let content = collection_to_hurl(&entries);
        let gen_errors: std::rc::Rc<std::cell::RefCell<Vec<crate::generators::GenError>>> =
            std::rc::Rc::default();
        let record_errs = std::rc::Rc::clone(&gen_errors);
        let out = crate::hurl::run::run_hurl_streaming_with(
            &content,
            &HashMap::new(),
            None,
            move |i, known| {
                let entry = &entries[i];
                let mut merged = known.clone();
                record_errs.borrow_mut().extend(crate::generators::expand(
                    &entry.generators,
                    &mut merged,
                    &crate::generators::SystemSource::new(),
                ));
                crate::hurl::EntrySetup::Bind(
                    entry
                        .generators
                        .iter()
                        .filter_map(|(n, _)| merged.get(n).map(|v| (n.clone(), v.clone())))
                        .collect(),
                )
            },
            |_| {},
            |_, _, _| {},
        );

        let sent = seen.lock().unwrap().join("\n");
        assert!(
            sent.contains(&format!("X-Sig: {expected}")),
            "the run must send the signature a single send would (`{expected}`).\n\
             errors: {:?}\nrun error: {:?}\nwire:\n{sent}",
            gen_errors.borrow(),
            out.error
        );
    }

    /// The pre-flight panel and the run it precedes must agree about a block:
    /// both now apply the request's own `[Options] variable:` rows before
    /// evaluating, so a signature over a declared key is clean in both.
    #[test]
    fn the_run_all_preflight_agrees_with_the_run() {
        let mut e = HurlEntry::from_fields("Signed", "GET", "http://127.0.0.1:1/x", vec![], "");
        e.options = vec![KvRow::new("variable", "SAMPLE_KEY=s3cret")];
        e.generators = vec![(
            "sig".to_string(),
            r#"hmac_sha256(SAMPLE_KEY, "m")"#.to_string(),
        )];
        let col = Collection::new("c".to_string(), vec![e.clone()]);

        // What the panel says before the run.
        let preflight = generator_problems_all(&col, None);
        // What the run's `before_entry` hook now sees: the entry's own defaults
        // layered in first (mirroring the fixed streaming path), then the block.
        let mut merged: HashMap<String, String> = HashMap::new();
        for (name, value) in e.variable_defaults() {
            merged.entry(name).or_insert(value);
        }
        let at_run_time = crate::generators::expand(&e.generators, &mut merged, &Fixed);

        assert_eq!(
            preflight.len(),
            at_run_time.len(),
            "pre-flight: {preflight:?}\nat run time: {at_run_time:?}"
        );
        assert!(preflight.is_empty() && at_run_time.is_empty());
    }

    /// A batch run must not rewrite an environment variable behind the back of a
    /// request that has no `# [Gen]` block. Batch shares one value set, so a
    /// name a *later* request computes would otherwise replace the environment
    /// value for the requests above it too. Batch leaves the environment value
    /// in place and records the name in `shadowed` so the user is told.
    #[test]
    fn batch_does_not_rewrite_an_earlier_requests_variable() {
        let (port, seen) = recording_server(2);
        let first = HurlEntry::from_fields(
            "Reads TOKEN",
            "GET",
            &format!("http://127.0.0.1:{port}/first"),
            vec![KvRow::new("X-Token", "{{TOKEN}}")],
            "",
        );
        let mut second = HurlEntry::from_fields(
            "Computes TOKEN",
            "GET",
            &format!("http://127.0.0.1:{port}/second"),
            vec![KvRow::new("X-Token", "{{TOKEN}}")],
            "",
        );
        second.generators = vec![(
            "TOKEN".to_string(),
            r#""computed-by-request-two""#.to_string(),
        )];

        let entries = vec![first, second];
        let mut vars = HashMap::new();
        vars.insert("TOKEN".to_string(), "from-the-environment".to_string());

        let blocks = expand_batch_generators(&entries, &vars, &Fixed);
        assert_eq!(
            blocks.shadowed,
            vec!["TOKEN".to_string()],
            "the environment binding of TOKEN is reported as shadowed, not rewritten"
        );
        assert!(
            !blocks.bound.contains_key("TOKEN"),
            "the computed value is not bound over the environment for the whole file"
        );
        vars.extend(blocks.bound.clone());
        let content = collection_to_hurl(&entries);
        let _ = crate::hurl::run_hurl(&content, &vars, None);

        let sent = seen.lock().unwrap().join("\n");
        let first_req = sent.split("GET /second").next().unwrap_or("").to_string();
        assert!(
            first_req.contains("X-Token: from-the-environment"),
            "the first request keeps the environment's TOKEN.\nwire:\n{sent}"
        );
    }

    /// A wholly blank generator row is a row still being typed, not a mistake:
    /// [`effective_vars_reporting`] (the send) must ignore it just as the
    /// editor's `check` does, so a half-typed row never blocks the send with a
    /// message that names no row.
    #[test]
    fn a_blank_row_does_not_block_the_send() {
        let mut e = HurlEntry::from_fields("T", "GET", "http://h/a", vec![], "");
        e.generators = vec![
            ("nonce".to_string(), "uuid".to_string()),
            (String::new(), String::new()),
        ];
        let vars = HashMap::new();
        let (_, errors) = effective_vars_reporting(&e, &vars, None);
        assert!(
            errors.is_empty(),
            "a row the editor is still waiting on must not refuse the send: {errors:?}"
        );
    }

    /// `counter(name)` must count *across* sends, per the README: the counter
    /// state lives in a process-global table, not on the per-send
    /// `SystemSource`, so two sends of the same request draw different values.
    #[test]
    fn a_counter_counts_across_sends() {
        let mut e = HurlEntry::from_fields("T", "GET", "http://h/a", vec![], "");
        e.generators = vec![(
            "page".to_string(),
            r#"counter("request-test-counter")"#.to_string(),
        )];
        let empty = HashMap::new();
        let first = effective_vars_reporting(&e, &empty, None).0["page"].clone();
        let second = effective_vars_reporting(&e, &empty, None).0["page"].clone();
        assert_ne!(
            first, second,
            "two sends of the same request drew the same counter value ({first})"
        );
    }

    /// ...and counts each send *once*. The block is evaluated twice per send —
    /// once to find out whether it works, once for real — and the first of
    /// those used to advance the counter too, so a request numbering its pages
    /// went 1, 3, 5.
    #[test]
    fn asking_whether_a_block_works_leaves_its_counter_alone() {
        let mut col = Collection::new(
            "c".into(),
            vec![entry_with_generators(
                "http://h/a",
                &[("page", r#"counter("request-test-precheck")"#)],
            )],
        );
        col.selected_entry = 0;
        let empty = HashMap::new();
        // The pre-flight check every send makes, twice over.
        assert!(generator_problems(&col, None).is_empty());
        assert!(generator_problems(&col, None).is_empty());
        let sent = effective_vars_reporting(&col.entries[0], &empty, None).0["page"].clone();
        assert_eq!(
            sent, "1",
            "the checks took the send's numbers: it drew {sent} rather than 1"
        );
    }
}
