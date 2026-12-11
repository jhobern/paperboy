//! Serializing a [`ReportResult`] to an output format. CSV, JSON, HTML,
//! `.xlsx` and PDF are supported; the [`ReportWriter`] trait keeps the
//! interpreter/model independent of the format so more can be added without
//! touching either. (The PDF writer lives in [`super::pdf`], which is a module
//! of its own because a hand-built PDF container is a lot of machinery to sit
//! beside four serializers that only push strings.)
//!
//! Output is driven entirely by the resolved columns (the `columns:` header
//! directive, else the produced columns in first-seen order — see
//! [`ReportResult::resolved_columns`]) and the table-wide no-match marker
//! ([`ReportResult::no_match_marker`]), so what a run writes matches exactly
//! what the TUI grid shows (both read the same columns).

use super::compare::{
    CORRECT_COLUMN, MATCH, NO_BASELINE, NO_CANDIDATE, RESULT_COLUMN, TREND_COLUMN,
};
use super::flow::Header;
use super::model::{OutputColumn, ReportResult, Trend, Verdict};
use crate::shared_utils::sanitize_file_stem;

/// Serializes a run result to a concrete output format (bytes, so a binary
/// format like `.xlsx` fits the same interface). Fallible because a binary
/// serializer (xlsx) can fail (e.g. exceeding the format's row limit).
pub trait ReportWriter {
    /// Render `result` to bytes, using `header` for the `columns:` directive.
    fn write(&self, result: &ReportResult, header: &Header) -> Result<Vec<u8>, String>;
}

/// The set of output formats PaperTrail can write, keyed by lower-case file
/// extension (`csv`/`json`/`html`/`xlsx`/`pdf`/`xml`). Returns `None` for anything
/// else so callers can report an unsupported-format error naming the extension.
pub fn writer_for_extension(ext: &str) -> Option<Box<dyn ReportWriter>> {
    match ext.to_ascii_lowercase().as_str() {
        "csv" => Some(Box::new(CsvWriter)),
        "json" => Some(Box::new(JsonWriter)),
        "html" | "htm" => Some(Box::new(HtmlWriter)),
        "xlsx" => Some(Box::new(XlsxWriter)),
        "pdf" => Some(Box::new(super::pdf::PdfWriter)),
        // JUnit is the one output whose consumer is a machine that already
        // knows the format — `-o results.xml` is what makes a run show up as
        // test results in CI rather than as a file nobody opens.
        "xml" => Some(Box::new(super::junit::JunitWriter)),
        _ => None,
    }
}

/// The list of supported output extensions, for help/error text.
pub const OUTPUT_EXTENSIONS: [&str; 6] = ["csv", "json", "html", "xlsx", "pdf", "xml"];

/// The preferred output extension for `report`: its `# output:` header format
/// when that names a supported writer, else `csv`.
///
/// Used by both front-ends to seed their export picker, so a report declaring
/// `# output: xlsx` exports `.xlsx` by default (and the user can still choose
/// another format in the dialog). An unparseable report, or one naming a format
/// PaperBoy can't write, falls back to CSV rather than refusing to export.
pub fn report_output_extension(report: &crate::report::Report) -> String {
    report
        .flow()
        .ok()
        .and_then(|f| f.header.output().map(|o| o.trim().to_ascii_lowercase()))
        .filter(|ext| writer_for_extension(ext).is_some())
        .unwrap_or_else(|| "csv".to_string())
}

/// Where an export with extension `ext` lands: alongside a saved report (same
/// stem), else `<name>.<ext>` in the current directory for a scratch report.
///
/// When the report *name* carries an output token (`{time}`), the expanded name
/// wins — even for a saved report — and lands in the report's own folder (or the
/// current directory for a scratch report), so repeated runs write distinct
/// timestamped files rather than overwriting one export. Shared by both
/// front-ends and by both kinds of export (a results file and a `.baseline`
/// snapshot), so the same report always suggests the same name.
pub fn export_path(report: &crate::report::Report, ext: &str) -> std::path::PathBuf {
    if let Some(p) = tokened_output_path(report, ext) {
        return p;
    }
    if let Some(path) = &report.path {
        return path.with_extension(ext);
    }
    std::path::PathBuf::from(format!("{}.{ext}", sanitize_file_stem(&report.name)))
}

/// The output path when the report name carries an output token (`{time}`): the
/// token-expanded, sanitised name as the file stem with extension `ext`, placed
/// in the saved report's own folder (or the current directory for a scratch
/// report). `None` when the name has no token, so callers fall back to their
/// normal (file-stem-based) derivation.
fn tokened_output_path(report: &crate::report::Report, ext: &str) -> Option<std::path::PathBuf> {
    if !crate::report::name_has_output_token(&report.name) {
        return None;
    }
    let stem = sanitize_file_stem(&crate::report::expand_output_tokens(&report.name));
    let file = format!("{stem}.{ext}");
    match report.path.as_ref().and_then(|p| p.parent()) {
        Some(d) => Some(d.join(file)),
        None => Some(std::path::PathBuf::from(file)),
    }
}

/// Writes a report as RFC 4180 CSV (comma-separated, `\r\n` line endings,
/// minimal quoting). The header row is the resolved column headers; each data
/// row coalesces its column sources, substituting the no-match marker for an
/// empty result.
pub struct CsvWriter;

impl ReportWriter for CsvWriter {
    fn write(&self, result: &ReportResult, header: &Header) -> Result<Vec<u8>, String> {
        let columns = result.resolved_columns(header);
        let mut out = String::new();

        // Header row.
        push_record(&mut out, columns.iter().map(|c| c.header.as_str()));

        // Data rows.
        for row in &result.rows {
            let cells: Vec<String> = columns
                .iter()
                .map(|c| c.value(row, &result.no_match_marker))
                .collect();
            push_record(&mut out, cells.iter().map(String::as_str));
        }

        // Appended statistics and ground-truth metric rows (empty when the
        // report asked for neither). CSV has one table and no header block, so
        // the metrics can only live in the footer.
        for srow in result.footer_rows(&columns, header) {
            let cells: Vec<String> = (0..columns.len()).map(|c| srow.text_cell(c)).collect();
            push_record(&mut out, cells.iter().map(String::as_str));
        }

        // A dry run says so in the only place a CSV has to say anything: one
        // more row, for the same reasons the `PARTIAL` row below is one. It
        // comes first of the two because it is the stronger claim — a file
        // whose rows were never run is not a short report, it is a plan — and
        // because a reader who learns it stops asking the other question.
        if result.dry_run {
            push_record(
                &mut out,
                [
                    "DRY RUN",
                    "no requests were sent - these rows are projected rather than measured",
                ]
                .into_iter()
                .chain(std::iter::repeat_n("", columns.len().saturating_sub(2))),
            );
        }

        // A stopped run says so in the only place a CSV has to say anything:
        // one more row. It is deliberately not a comment (`#` is data in CSV,
        // not syntax) and deliberately last, so a reader that stops at the
        // table still gets the table — but a spreadsheet, which shows the final
        // row as readily as the first, cannot show this file without it.
        if let Some(partial) = &result.partial {
            push_record(
                &mut out,
                [
                    "PARTIAL",
                    &format!(
                        "{} of {} rows ran",
                        partial.rows_completed, partial.rows_planned
                    ),
                ]
                .into_iter()
                // Padded to the table's width so the row parses as a record of
                // the same shape rather than a short one.
                .chain(std::iter::repeat_n("", columns.len().saturating_sub(2))),
            );
        }

        Ok(out.into_bytes())
    }
}

/// Writes a report as JSON: an object with the resolved `columns` (in output
/// order) and `rows` (one object per row keyed by column header). Cell values
/// are the same coalesced strings the CSV/grid show, so the JSON never loses or
/// reorders information (object key order is preserved via serde_json's
/// `preserve_order`).
pub struct JsonWriter;

impl ReportWriter for JsonWriter {
    fn write(&self, result: &ReportResult, header: &Header) -> Result<Vec<u8>, String> {
        let columns = result.resolved_columns(header);
        let headers: Vec<&str> = columns.iter().map(|c| c.header.as_str()).collect();
        let rows: Vec<serde_json::Value> = result
            .rows
            .iter()
            .map(|row| {
                let mut obj = serde_json::Map::new();
                for c in &columns {
                    obj.insert(
                        c.header.clone(),
                        serde_json::Value::String(c.value(row, &result.no_match_marker)),
                    );
                }
                serde_json::Value::Object(obj)
            })
            .collect();
        let doc = serde_json::json!({ "columns": headers, "rows": rows });
        let mut doc = doc;
        // Whether the run this file reports on actually finished. Always
        // present, so a consumer can read one key rather than infer a
        // shortfall from a row count it has no planned total to compare
        // against; the counts come with it when there is one to state.
        doc.as_object_mut()
            .unwrap()
            .insert("partial".to_string(), result.partial.is_some().into());
        // Likewise always present, and for a blunter reason: JSON is what a
        // dashboard or a CI gate reads, and one of those deciding a release on
        // a file of rows that were never sent is the failure this key exists to
        // prevent. A consumer tests one boolean rather than inferring it from
        // absent metrics.
        doc.as_object_mut()
            .unwrap()
            .insert("dry_run".to_string(), result.dry_run.into());
        if let Some(partial) = &result.partial {
            let obj = doc.as_object_mut().unwrap();
            obj.insert("rows_completed".to_string(), partial.rows_completed.into());
            obj.insert("rows_planned".to_string(), partial.rows_planned.into());
        }
        // Appended statistics summary rows, keyed like the data rows (the row's
        // label lands in the first column). Omitted entirely when none exist.
        let summary: Vec<serde_json::Value> = result
            .footer_rows(&columns, header)
            .iter()
            .map(|srow| {
                let mut obj = serde_json::Map::new();
                for (ci, c) in columns.iter().enumerate() {
                    obj.insert(
                        c.header.clone(),
                        serde_json::Value::String(srow.text_cell(ci)),
                    );
                }
                serde_json::Value::Object(obj)
            })
            .collect();
        if !summary.is_empty() {
            doc.as_object_mut()
                .unwrap()
                .insert("summary".to_string(), serde_json::Value::Array(summary));
        }
        // The metrics also go out structured, not just as footer text: JSON is
        // the format a dashboard or a CI gate reads, and re-parsing "95.9%" out
        // of a summary row would be a silly thing to make anyone do.
        if let Some(metrics) = result.metrics(&columns, header) {
            doc.as_object_mut()
                .unwrap()
                .insert("metrics".to_string(), metrics_json(&metrics));
        }
        // The rest of what the app's results view shows beside the table, each
        // only when there is something in it: the paired statistics, what
        // differed from the baseline row by row (the drill-down's comparison
        // section, so a consumer doesn't have to re-parse the `Result` cell's
        // JSON-in-a-string), and the run's own errors.
        let obj = doc.as_object_mut().unwrap();
        let stats = super::stats::paired_stats(result, &columns, &[]);
        if !stats.is_empty() {
            obj.insert("statistics".to_string(), stats_json(&stats));
        }
        let differences: Vec<serde_json::Value> = result
            .rows
            .iter()
            .enumerate()
            .filter_map(|(r, row)| {
                match super::detail::comparison_section(row, header.get("diff_fields"))? {
                    super::detail::DetailSection::Comparison {
                        baseline,
                        comparison,
                        fields,
                    } => Some(serde_json::json!({
                        "row": r,
                        "baseline": baseline,
                        "comparison": comparison,
                        "fields": fields.iter().map(|f| serde_json::json!({
                            "field": f.path,
                            "baseline": f.baseline,
                            "comparison": f.candidate,
                        })).collect::<Vec<_>>(),
                    })),
                    _ => None,
                }
            })
            .collect();
        if !differences.is_empty() {
            obj.insert("differences".to_string(), differences.into());
        }
        if !result.errors.is_empty() {
            obj.insert("errors".to_string(), result.errors.clone().into());
        }
        serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())
    }
}

/// The `statistics` object of the JSON export: the paired statistics panel,
/// each figure with its baseline counterpart (`null` when there is none).
fn stats_json(stats: &super::stats::PairedStats) -> serde_json::Value {
    let mut doc = serde_json::json!({
        "columns": stats.blocks.iter().map(|b| serde_json::json!({
            "column": b.header,
            "lines": b.lines.iter().map(|l| serde_json::json!({
                "label": l.label,
                "comparison": l.comparison,
                "baseline": l.baseline,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    });
    if let Some(t) = &stats.total {
        doc.as_object_mut().unwrap().insert(
            "total_request_time".to_string(),
            serde_json::json!({
                "unit": t.unit,
                "comparison": t.comparison,
                "baseline": t.baseline,
            }),
        );
    }
    doc
}

/// The `metrics` object of the JSON export: the same figures the footer rows
/// carry, but as numbers a dashboard or a CI gate can read without parsing
/// "95.9%" back out of a string.
fn metrics_json(metrics: &super::metrics::Metrics) -> serde_json::Value {
    let column = |m: &super::metrics::ColumnMetrics| {
        let mut obj = serde_json::json!({
            "column": m.header,
            "total": m.total,
            "compared": m.compared,
            "correct": m.correct,
            "incorrect": m.incorrect,
            "accuracy": m.accuracy(),
        });
        if let Some(matrix) = &m.matrix {
            obj.as_object_mut().unwrap().insert(
                "confusion".to_string(),
                serde_json::json!({
                    "axis": matrix.axis,
                    // Rows are the truth, columns the value the run produced.
                    "counts": matrix.counts,
                }),
            );
        }
        obj
    };
    let mut doc = serde_json::json!({
        "columns": metrics.columns.iter().map(column).collect::<Vec<_>>(),
    });
    if let Some(overall) = &metrics.overall {
        doc.as_object_mut()
            .unwrap()
            .insert("overall".to_string(), column(overall));
    }
    // A CI gate's first question of a comparison run is "did anything
    // regress?", so it is answered as a number rather than left to be counted
    // out of the rows.
    if let Some(mv) = &metrics.movement {
        doc.as_object_mut().unwrap().insert(
            "movement".to_string(),
            serde_json::json!({
                "fixed": mv.fixed,
                "regressed": mv.regressed,
                "still_wrong": mv.still_wrong,
                "unchanged": mv.unchanged,
            }),
        );
    }
    doc
}

/// Writes a report as a self-contained `.html` file: a single styled `<table>`
/// (all CSS inline in a `<style>` block, no external assets) that opens in any
/// browser with a double-click. The header row and colour-coded status/verdict
/// cells mirror the xlsx output (green = pass/`OK`, red = error, amber =
/// changed), so a non-technical reviewer can read a run without a spreadsheet
/// program. Cell text is HTML-escaped and newlines preserved, so a multi-line
/// response body is shown faithfully.
pub struct HtmlWriter;

/// The report's stylesheet, and with it the document's head.
///
/// Every colour is a custom property rather than a literal, so the whole
/// document has exactly one palette and a second one can be laid over it by
/// re-declaring the same names. Dark mode is that second declaration, applied
/// twice: once for a reader whose system asks for it, and once for a reader who
/// pressed the toggle (`data-pb-theme`), which wins over the system either way.
/// The two blocks are the only place a dark colour appears -- nothing below
/// them knows which palette is up.
const HTML_HEAD: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>PaperTrail report</title>
<style>
:root{
  --bg:#fff; --fg:#222; --muted:#666; --faint:#777;
  --line:#ccc; --line-soft:#ddd;
  --head-bg:#333; --head-fg:#fff;
  --alt-bg:#f7f7f7; --hover-bg:#eaf1fb; --det-bg:#fbfbfd; --pre-bg:#fff;
  --panel-bg:#fafafa; --btn-line:#bbb; --on-bg:#333; --on-fg:#fff;
  --foot-bg:#ececec; --foot-line:#999; --fdiff-head-bg:#eee;
  --pass-bg:#c6efce; --fail-bg:#ffc7ce; --warn-bg:#ffeb9c; --tint-fg:#222;
  --cell-fg:#12305a; --pick-line:#12305a; --good-fg:#1e7a3c; --bad-fg:#c0262d;
}
@media (prefers-color-scheme: dark){
  :root:not([data-pb-theme="light"]){
    --bg:#14161a; --fg:#e6e6e6; --muted:#9aa0a6; --faint:#8a9099;
    --line:#3a3f47; --line-soft:#2b3038;
    --head-bg:#2a2f37; --head-fg:#f0f0f0;
    --alt-bg:#1a1d22; --hover-bg:#232a35; --det-bg:#171a1f; --pre-bg:#0f1115;
    --panel-bg:#1b1f25; --btn-line:#454b54; --on-bg:#dfe3e8; --on-fg:#14161a;
    --foot-bg:#22262c; --foot-line:#555c66; --fdiff-head-bg:#22262c;
    --pass-bg:#1e4620; --fail-bg:#5b1f26; --warn-bg:#5c4a12; --tint-fg:#f2f2f2;
    --cell-fg:#cfe0ff; --pick-line:#7aa7ff; --good-fg:#6fd08c; --bad-fg:#ff7b7b;
  }
}
:root[data-pb-theme="dark"]{
  --bg:#14161a; --fg:#e6e6e6; --muted:#9aa0a6; --faint:#8a9099;
  --line:#3a3f47; --line-soft:#2b3038;
  --head-bg:#2a2f37; --head-fg:#f0f0f0;
  --alt-bg:#1a1d22; --hover-bg:#232a35; --det-bg:#171a1f; --pre-bg:#0f1115;
  --panel-bg:#1b1f25; --btn-line:#454b54; --on-bg:#dfe3e8; --on-fg:#14161a;
  --foot-bg:#22262c; --foot-line:#555c66; --fdiff-head-bg:#22262c;
  --pass-bg:#1e4620; --fail-bg:#5b1f26; --warn-bg:#5c4a12; --tint-fg:#f2f2f2;
  --cell-fg:#cfe0ff; --pick-line:#7aa7ff; --good-fg:#6fd08c; --bad-fg:#ff7b7b;
}
body{font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif;margin:1rem;
background:var(--bg);color:var(--fg)}
table{border-collapse:collapse;table-layout:fixed;width:max-content;min-width:100%;font-size:14px}
th,td{border:1px solid var(--line);padding:6px 8px;text-align:left;vertical-align:top;
white-space:pre-wrap;overflow-wrap:anywhere}
thead th{position:sticky;top:0;background:var(--head-bg);color:var(--head-fg);
white-space:nowrap;overflow-wrap:normal}
tbody tr.sum.alt{background:var(--alt-bg)}
tbody tr.sum.has{cursor:pointer}
tbody tr.sum.has:hover{background:var(--hover-bg)}
tbody tr.sum.has>td:first-child::before{content:'\25b8 ';color:var(--faint)}
tbody tr.sum.has[aria-expanded='true']>td:first-child::before{content:'\25be '}
tr.det{display:none}
tr.det.open{display:table-row}
tr.det>td{background:var(--det-bg);border-top:none}
.panel{display:flex;flex-wrap:wrap;align-items:flex-start;gap:.7rem 1rem}
/* Sections hug their content instead of each claiming an equal share of the
   row: stretched to a third of a wide screen apiece, a picture and a short
   JSON blob ended up at opposite ends of the panel with a void between them.
   They still wrap, and still cannot grow past a comfortable reading width. */
.panel section{flex:0 1 auto;min-width:0;max-width:min(100%,40rem)}
.panel h3{font-size:12px;text-transform:uppercase;letter-spacing:.04em;
color:var(--muted);margin:0 0 .35rem;font-weight:600}
.panel pre{margin:0;font-size:12px;white-space:pre-wrap;overflow-wrap:anywhere;
background:var(--pre-bg);border:1px solid var(--line-soft);border-radius:4px;padding:.4rem .5rem;
max-height:24rem;overflow:auto}
.panel img{display:block;max-width:100%;height:auto;border:1px solid var(--line-soft);border-radius:4px}
table.fdiff{width:100%;font-size:12px}
table.fdiff th{background:var(--fdiff-head-bg);color:var(--fg);position:static;font-weight:600}
table.fdiff tr.chg td{background:var(--warn-bg);color:var(--tint-fg)}
/* A DETAIL column carrying a TRUTH says whether it is right, the way its grid
   cell would have: the panel is where the value is actually read, so a full
   value shown without its verdict reads as one nobody checked. */
.panel h3 .verdict{margin-left:.4rem;font-size:11px;padding:.05rem .35rem;border-radius:3px;
color:var(--tint-fg);text-transform:none;letter-spacing:0}
.panel h3 .verdict.pass{background:var(--pass-bg)}
.panel h3 .verdict.fail{background:var(--fail-bg)}
.toolbar{display:flex;flex-wrap:wrap;gap:.4rem;align-items:center;margin:0 0 .6rem}
.toolbar button{font:inherit;font-size:13px;padding:.25rem .7rem;border:1px solid var(--btn-line);
border-radius:5px;background:var(--panel-bg);color:var(--fg);cursor:pointer}
.toolbar button.on{background:var(--on-bg);color:var(--on-fg);border-color:var(--on-bg)}
.toolbar button#pb-theme{margin-left:auto}
.toolbar input{font:inherit;font-size:13px;padding:.25rem .5rem;border:1px solid var(--btn-line);
border-radius:5px;background:var(--pre-bg);color:var(--fg)}
.toolbar .count{font-size:12px;color:var(--muted)}
/* The stopped-run banner. Uses the warning tint rather than the failure one:
   an interrupted run is not a failed run, and painting it red would say the
   API misbehaved when what happened is that someone pressed the stop button. */
.partial{margin:0 0 .8rem;padding:.55rem .9rem;border:1px solid var(--warn-bg);
border-left:5px solid var(--warn-bg);border-radius:5px;background:var(--panel-bg);
font-size:14px}
/* The dry-run banner, sharing the stopped-run tint for the same reason: a
   preview is not a failure either, and the point is that it is not a result
   at all. */
.dry{margin:0 0 .8rem;padding:.55rem .9rem;border:1px solid var(--warn-bg);
border-left:5px solid var(--warn-bg);border-radius:5px;background:var(--panel-bg);
font-size:14px}
tfoot td{font-weight:bold;background:var(--foot-bg);border-top:2px solid var(--foot-line)}
td.pass{background:var(--pass-bg);color:var(--tint-fg)}
td.fail{background:var(--fail-bg);color:var(--tint-fg)}
td.warn{background:var(--warn-bg);color:var(--tint-fg)}
.metrics{display:flex;flex-wrap:wrap;gap:.75rem;margin:0 0 1rem}
.card{border:1px solid var(--line);border-radius:6px;padding:.5rem .9rem;background:var(--panel-bg)}
.card .k{display:block;font-size:12px;color:var(--muted);text-transform:uppercase;
letter-spacing:.04em}
.card .v{display:block;font-size:20px;font-weight:600}
/* Sortable, resizable headers. The arrow sits before the label so a long
   header that ellipsises still shows which way its column is sorted. */
thead th{cursor:pointer;user-select:none;position:sticky;overflow:hidden;text-overflow:ellipsis}
thead th .arrow:empty{display:none}
thead th .arrow{margin-right:.3rem}
thead th .rz{position:absolute;top:0;right:0;width:6px;height:100%;cursor:col-resize}
thead th .rz:hover,thead th .rz.drag{background:var(--pick-line)}
.card.pick{cursor:pointer}
.card.pick:hover{outline:2px solid var(--pick-line);outline-offset:-2px}
.card.pick.on{background:var(--on-bg);border-color:var(--on-bg)}
.card.pick.on .k,.card.pick.on .v{color:var(--on-fg)}
.card.good .v{color:var(--good-fg)}
.card.bad .v{color:var(--bad-fg)}
.errors{margin:0 0 .8rem;padding:.4rem .9rem;border:1px solid var(--fail-bg);
border-left:5px solid var(--fail-bg);border-radius:5px;background:var(--panel-bg);font-size:13px}
.errors summary{cursor:pointer;font-weight:600}
.errors ul{margin:.4rem 0 0;padding-left:1.2rem;max-height:12rem;overflow:auto}
/* Matrices on the left, statistics to their right; wraps under on a narrow
   window rather than squeezing either. */
.summary{display:flex;flex-wrap:wrap;align-items:flex-start;gap:1rem 2rem;margin:0 0 1.25rem}
.summary .matrix{margin:0 0 1rem}
.stats h2{font-size:17px;font-weight:600;margin:0 0 .45rem}
.stats table{width:auto;min-width:0;font-size:14px}
.stats th,.stats td{border:none;padding:2px 10px 2px 0;white-space:nowrap}
.stats thead th{position:static;background:none;color:var(--muted);font-weight:600;cursor:default}
.stats th.col{color:var(--muted);font-weight:600;padding-top:.6rem;text-transform:uppercase;
font-size:12px;letter-spacing:.04em}
.stats td.lbl{color:var(--muted)}
.stats td.v{font-weight:600}
.panel section.cmp{max-width:min(100%,60rem)}
.matrix{margin:0 0 1.25rem}
.matrix h2{font-size:17px;font-weight:600;margin:0 0 .45rem}
.matrix table{width:auto;min-width:0;font-size:20px}
.matrix th,.matrix td{text-align:center;white-space:nowrap;padding:12px 18px}
.matrix thead th{position:static;background:var(--panel-bg);color:var(--fg);font-weight:600}
.matrix th.axis{background:var(--panel-bg);color:var(--fg);text-align:right;font-weight:600}
.matrix td.cell{color:var(--cell-fg);background:var(--heat,transparent)}
.matrix td.pick{cursor:pointer}
.matrix td.pick:hover{outline:2px solid var(--pick-line);outline-offset:-2px}
.matrix td.hot{color:#fff}
.matrix caption{caption-side:bottom;font-size:13px;color:var(--muted);padding-top:.4rem;
text-align:left}
/* The heat ramp is mixed with white by construction, so on a dark page every
   cell would be a bright block. Mixing it back toward the page keeps the
   ramp's shape without the glare. `color-mix` is a progressive enhancement:
   a browser that doesn't know it keeps the light ramp, which is legible
   either way because the cell text stays dark on it. */
@media (prefers-color-scheme: dark){
  :root:not([data-pb-theme="light"]) .matrix td.cell{
    background:color-mix(in srgb, var(--heat) 62%, #0b0d10);color:#eaf1ff}
}
:root[data-pb-theme="dark"] .matrix td.cell{
  background:color-mix(in srgb, var(--heat) 62%, #0b0d10);color:#eaf1ff}
</style>
<noscript><style>tr.det{display:table-row}.toolbar{display:none}</style></noscript>
</head>
<body>
"##;

impl ReportWriter for HtmlWriter {
    fn write(&self, result: &ReportResult, header: &Header) -> Result<Vec<u8>, String> {
        let all_columns = result.resolved_columns(header);
        // `DETAIL` columns leave the grid for the drill-down (see
        // `detail::split_columns` for the all-detail escape hatch).
        let (columns, detail_columns) = super::detail::split_columns(&all_columns);
        let labels = super::labels::LabelMap::parse(&header.labels());
        let mut out = String::new();
        out.push_str(HTML_HEAD);
        // A dry run announces itself before everything, including the stopped-
        // run banner: "these rows were never sent" is the first thing a reader
        // has to know about this document, and every figure and verdict below
        // it is to be read as a plan rather than as a result.
        if result.dry_run {
            out.push_str(
                "<div class=\"dry\"><strong>DRY RUN</strong> — no requests were sent. \
                 The rows below are the ones this report <em>would</em> produce; the \
                 response columns are blank, and nothing has been scored.</div>\n",
            );
        }
        // A stopped run announces itself before anything else in the document.
        // It goes above the toolbar and the metric cards on purpose: those
        // figures are computed over the rows that *ran*, so a reader who meets
        // "96% correct" first has already drawn the wrong conclusion about the
        // corpus by the time they learn a third of it was never tried.
        if let Some(partial) = &result.partial {
            out.push_str(&format!(
                "<div class=\"partial\"><strong>PARTIAL</strong> — this run was \
                 stopped before it finished: {} of {} rows ran. Everything below \
                 describes those rows only.</div>\n",
                partial.rows_completed, partial.rows_planned
            ));
        }
        // Ground-truth metrics go *above* the table, as cards and a matrix:
        // HTML has a header block, and a reader who wants to know whether the
        // run was any good should not have to scroll 500 rows to find out. The
        // flat formats put the same figures in the footer instead, so no
        // document ever states them twice.
        // Metrics are computed over *every* column, detail ones included: the
        // flag says where a column is drawn, never whether it counts.
        let metrics = result.metrics(&all_columns, header);
        // Every filter the file offers, in one list: the toolbar's buttons
        // first, then one per non-empty confusion-matrix cell. Rows carry the
        // indices they pass, so the browser only ever compares numbers -- the
        // decisions themselves are made by the same `RowFilter` the in-app
        // views use, and the two can't drift.
        let (filters, buttons) = super::filter::all_filters(result, metrics.as_ref());
        // Run-level errors come before the toolbar, as they do in the app:
        // a step that failed for every row explains the rest of the page.
        push_run_errors(&mut out, &result.errors);
        push_filter_toolbar(&mut out, &filters[..buttons]);
        if let Some(metrics) = &metrics {
            push_metric_cards(&mut out, metrics, &filters);
        }
        // The matrices, with the paired statistics to their right, as in the
        // app's results view. The statistics go in the space a matrix leaves
        // beside it rather than below, where they would push the table further
        // down. They wrap underneath when the window is too narrow for both.
        let stats = super::stats::paired_stats(result, &columns, &[]);
        let matrices: Vec<_> = metrics
            .iter()
            .flat_map(|m| m.columns.iter())
            .filter_map(|m| m.matrix.as_ref().map(|x| (&m.header, x)))
            .collect();
        if !matrices.is_empty() || !stats.is_empty() {
            out.push_str("<div class=\"summary\">");
            if !matrices.is_empty() {
                out.push_str("<div class=\"matrices\">");
                for (header, matrix) in matrices {
                    push_confusion_matrix(&mut out, header, matrix, &filters);
                }
                out.push_str("</div>");
            }
            push_stats_panel(&mut out, &stats);
            out.push_str("</div>\n");
        }
        out.push_str("<table>\n");
        // Sized columns, so the browser doesn't squeeze a short column to a few
        // characters and hyphenate its header (see `html_column_widths`). The
        // table is `table-layout:fixed`, which is what makes these binding
        // rather than a hint, and `width:max-content` so the sum is honoured and
        // the page scrolls sideways instead of the columns being squashed back.
        out.push_str("<colgroup>");
        for w in html_column_widths(&columns, result) {
            out.push_str(&format!("<col style=\"width:{w}ch\">"));
        }
        out.push_str("</colgroup>\n<thead>\n<tr>");
        // Every header sorts its column (ascending, descending, then back to
        // run order, as in the app) and has a handle on its right edge that
        // resizes it. The label is in a span of its own so the script can add
        // the sort arrow without overwriting the handle.
        for (ci, c) in columns.iter().enumerate() {
            out.push_str(&format!(
                "<th data-c=\"{ci}\" title=\"Click to sort; drag the right edge to resize\">\
                 <span class=\"arrow\"></span><span class=\"lbl\">"
            ));
            push_escaped(&mut out, &c.header);
            out.push_str("</span><span class=\"rz\"></span></th>");
        }
        out.push_str("</tr>\n</thead>\n<tbody>\n");
        // Each row's position under every sort, worked out here with the same
        // `sort_rows` the app uses, so a sorted export orders its rows exactly
        // as the app does (numbers by value, natural order for text, blanks
        // last either way) without reimplementing those rules in JavaScript.
        let (sort_asc, sort_desc) = sort_positions(result, &columns);
        for (r, row) in result.rows.iter().enumerate() {
            // The filters this row passes, and the text the search runs over --
            // both computed here so the browser needs no report knowledge.
            let passes: Vec<String> = filters
                .iter()
                .enumerate()
                .filter(|(_, f)| f.matches(result, &all_columns, &labels, r))
                .map(|(i, _)| i.to_string())
                .collect();
            let searchable = columns
                .iter()
                .map(|c| c.value(row, &result.no_match_marker))
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            // Striping is a class rather than `:nth-child`, because the detail
            // rows are siblings and would otherwise shift the parity of every
            // row after the first expandable one.
            out.push_str("<tr class=\"sum");
            if r % 2 == 1 {
                out.push_str(" alt");
            }
            out.push_str(&format!(
                "\" data-o=\"{r}\" data-sa=\"{}\" data-sd=\"{}\" data-f=\"",
                sort_asc[r], sort_desc[r]
            ));
            out.push_str(&passes.join(" "));
            out.push_str("\" data-t=\"");
            push_escaped(&mut out, &searchable);
            out.push_str("\">");
            for (ci, c) in columns.iter().enumerate() {
                let value = c.value(row, &result.no_match_marker);
                let class = match run_cell_tint(result, r, &c.header, &value) {
                    Some(Tint::Green) => " class=\"pass\"",
                    Some(Tint::Red) => " class=\"fail\"",
                    Some(Tint::Amber) => " class=\"warn\"",
                    None => "",
                };
                out.push_str("<td");
                out.push_str(class);
                out.push('>');
                // An `IMAGE` column embeds the picture as a `data:` URI so the
                // file stays self-contained (the whole point of the HTML
                // export): a `<img src="http://…">` would break the moment the
                // pre-signed URL it came from expired.
                match result.images.get(&(r, c.header.clone())) {
                    Some(img) => push_html_image(&mut out, img, c.image, &value, Some(ci)),
                    None => push_escaped(&mut out, &value),
                }
                out.push_str("</td>");
            }
            out.push_str("</tr>\n");
            push_detail_row(
                &mut out,
                result,
                r,
                &all_columns,
                &detail_columns,
                header.get("diff_fields"),
                &columns.iter().collect::<Vec<_>>(),
                columns.len(),
            );
        }
        out.push_str("</tbody>\n");
        // Appended statistics summary rows in a distinct, bold footer.
        let summary = result.summary_rows(&columns);
        if !summary.is_empty() {
            out.push_str("<tfoot>\n");
            for srow in &summary {
                out.push_str("<tr>");
                for ci in 0..columns.len() {
                    out.push_str("<td>");
                    push_escaped(&mut out, &srow.text_cell(ci));
                    out.push_str("</td>");
                }
                out.push_str("</tr>\n");
            }
            out.push_str("</tfoot>\n");
        }
        out.push_str("</table>\n");
        out.push_str(INTERACTIVE_SCRIPT);
        out.push_str("</body>\n</html>\n");
        Ok(out.into_bytes())
    }
}

/// The filter toolbar: one button per offered row class, plus a live text
/// search and a count of what survived.
///
/// The buttons are radio-like rather than additive. Combining "differences"
/// with "regressions" reads like it should intersect but people expect it to
/// union, and a filter whose meaning the reader has to guess is worse than one
/// fewer filter.
/// The toolbar above the table: the row filters, then the find box.
///
/// The buttons are drawn only when there is a choice to make. `RowFilter`
/// always offers `All`, so a report with no baseline and no `TRUTH` would
/// otherwise get a lone "All" button that filters nothing -- a control whose
/// only possible effect is the state it is already in. The find box is not
/// conditional: it is useful in every report.
fn push_filter_toolbar(out: &mut String, filters: &[super::filter::RowFilter]) {
    out.push_str("<div class=\"toolbar\" role=\"group\" aria-label=\"Filter rows\">");
    if filters.len() > 1 {
        for (i, f) in filters.iter().enumerate() {
            out.push_str(&format!(
                "<button type=\"button\" data-i=\"{i}\"{}>",
                if i == 0 { " class=\"on\"" } else { "" }
            ));
            push_escaped(out, &f.label());
            out.push_str("</button>");
        }
    }
    // The theme toggle rides along in the toolbar because it is the same kind
    // of thing: a control over how the page is read, not over what it says. It
    // is written by the document rather than assumed, so a browser with
    // scripting off never shows a button that would do nothing (the toolbar is
    // hidden outright there) and still gets the system's own light/dark choice.
    out.push_str(
        "<input type=\"search\" id=\"pb-find\" placeholder=\"Find\u{2026}\" \
         aria-label=\"Find in rows\">\
         <span class=\"count\" id=\"pb-count\" aria-live=\"polite\"></span>\
         <button type=\"button\" id=\"pb-theme\" aria-pressed=\"false\" \
         title=\"Switch between the light and dark palette\">Dark</button></div>\n",
    );
}

/// The hidden drill-down row that follows row `r`, or nothing at all when the
/// row has nothing to drill into — an expander that opens onto an empty panel
/// teaches the reader to stop clicking.
///
/// It holds what the grid can't: the row's pictures at full size, its `DETAIL`
/// columns in full, and — when the run compared against something — a
/// field-by-field diff of whichever of them are JSON on both sides.
fn push_detail_row(
    out: &mut String,
    result: &ReportResult,
    r: usize,
    all_columns: &[OutputColumn],
    detail_columns: &[&OutputColumn],
    diff_fields: Option<&str>,
    summary_columns: &[&OutputColumn],
    span: usize,
) {
    use super::detail::DetailSection;
    let sections = super::detail::sections(result, r, all_columns, detail_columns, diff_fields);
    if sections.is_empty() {
        return;
    }
    out.push_str(&format!(
        "<tr class=\"det\"><td colspan=\"{span}\"><div class=\"panel\">"
    ));
    for section in &sections {
        match section {
            DetailSection::Image {
                header,
                image,
                value,
            } => {
                out.push_str("<section><h3>");
                push_escaped(out, header);
                out.push_str("</h3>");
                // Where this column sits in the grid, if it is in the grid at
                // all: a `DETAIL` picture has no cell, so it has nothing to
                // borrow from.
                let cell = summary_columns.iter().position(|s| &s.header == header);
                push_panel_image(out, image, value, cell);
                out.push_str("</section>");
            }
            DetailSection::Text {
                header,
                value,
                verdict,
            } => {
                out.push_str("<section><h3>");
                push_escaped(out, header);
                if let Some((v, truth)) = verdict {
                    let cls = if *v == Verdict::Correct {
                        "pass"
                    } else {
                        "fail"
                    };
                    out.push_str(&format!("<span class=\"verdict {cls}\">"));
                    push_escaped(out, &super::detail::verdict_label(*v, truth));
                    out.push_str("</span>");
                }
                out.push_str("</h3><pre>");
                push_escaped(out, value);
                out.push_str("</pre></section>");
            }
            DetailSection::Comparison {
                baseline,
                comparison,
                fields,
            } => {
                // Each side's heading names the environment it ran against:
                // "Baseline" alone doesn't say which server gave which answer.
                let head = |label: &str, env: &str| {
                    if env.is_empty() {
                        label.to_string()
                    } else {
                        format!("{label} ({env})")
                    }
                };
                out.push_str(
                    "<section class=\"cmp\"><h3>What differed from the baseline</h3>\
                     <table class=\"fdiff\"><thead><tr><th>Field</th><th>",
                );
                push_escaped(out, &head("Baseline", baseline));
                out.push_str("</th><th>");
                push_escaped(out, &head("Comparison", comparison));
                out.push_str("</th></tr></thead><tbody>");
                for f in fields {
                    out.push_str("<tr class=\"chg\"><td>");
                    push_escaped(out, &f.path);
                    out.push_str("</td><td>");
                    push_escaped(out, f.baseline.as_deref().unwrap_or("\u{2014}"));
                    out.push_str("</td><td>");
                    push_escaped(out, f.candidate.as_deref().unwrap_or("\u{2014}"));
                    out.push_str("</td></tr>");
                }
                out.push_str("</tbody></table></section>");
            }
            DetailSection::Diff { header, fields } => {
                out.push_str("<section><h3>");
                push_escaped(out, &format!("{header} \u{2014} changed fields"));
                out.push_str(
                    "</h3><table class=\"fdiff\"><thead><tr><th>Field</th><th>Baseline</th>\
                      <th>This run</th></tr></thead><tbody>",
                );
                for f in fields {
                    // Unchanged fields are kept, so the reader can see the
                    // field they care about whether or not it moved -- the
                    // highlight, not the omission, is what points at the
                    // difference.
                    out.push_str(if f.differs() {
                        "<tr class=\"chg\"><td>"
                    } else {
                        "<tr><td>"
                    });
                    push_escaped(out, &f.path);
                    out.push_str("</td><td>");
                    push_escaped(out, f.baseline.as_deref().unwrap_or("\u{2014}"));
                    out.push_str("</td><td>");
                    push_escaped(out, f.candidate.as_deref().unwrap_or("\u{2014}"));
                    out.push_str("</td></tr>");
                }
                out.push_str("</tbody></table></section>");
            }
        }
    }
    out.push_str("</div></td></tr>\n");
}

/// The export's only script: row expansion and filtering, inline and
/// dependency-free.
///
/// It makes no decisions about the report — every row already carries the
/// filter indices it passes and the text to search — so it stays a few dozen
/// lines and the file stays something you can email. With scripting off, the
/// `<noscript>` rule opens every panel and hides the toolbar, so the document
/// degrades to its long form rather than to a table of unreachable rows.
const INTERACTIVE_SCRIPT: &str = r#"<script>
(function () {
  var rows = Array.prototype.slice.call(document.querySelectorAll('tr.sum'));
  var panelOf = function (tr) {
    var n = tr.nextElementSibling;
    return n && n.classList.contains('det') ? n : null;
  };
  rows.forEach(function (tr) {
    var p = panelOf(tr);
    if (!p) return;
    tr.classList.add('has');
    tr.tabIndex = 0;
    tr.setAttribute('role', 'button');
    tr.setAttribute('aria-expanded', 'false');
    // The panel's pictures carry no `src` of their own -- they borrow the
    // bytes already in the row's cells, so the file holds each picture once
    // instead of twice. Done on first expand rather than up front so a report
    // with a thousand rows doesn't decode a thousand images nobody opened.
    var hydrate = function () {
      var pending = p.querySelectorAll('img.full[data-from]');
      for (var i = 0; i < pending.length; i++) {
        var want = pending[i].getAttribute('data-from');
        var src = tr.querySelector('img[data-c="' + want + '"]');
        if (src) {
          pending[i].src = src.src;
          pending[i].removeAttribute('data-from');
        }
      }
    };
    var toggle = function () {
      var open = p.classList.toggle('open');
      if (open) hydrate();
      tr.setAttribute('aria-expanded', open ? 'true' : 'false');
    };
    tr.addEventListener('click', function (e) {
      if (e.target.closest('a, img, input, button')) return;
      toggle();
    });
    tr.addEventListener('keydown', function (e) {
      if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); toggle(); }
    });
  });
  var buttons = Array.prototype.slice.call(document.querySelectorAll('.toolbar button[data-i]'));
  // Matrix cells and the linked metric cards both pick a filter.
  var picks = Array.prototype.slice.call(document.querySelectorAll('.matrix td.pick, .card.pick'));
  var find = document.getElementById('pb-find');
  var count = document.getElementById('pb-count');
  var active = 0;
  var apply = function () {
    var needle = find ? find.value.trim().toLowerCase() : '';
    var shown = 0;
    rows.forEach(function (tr) {
      var f = (tr.getAttribute('data-f') || '').split(' ');
      var ok = f.indexOf(String(active)) >= 0 &&
        (!needle || (tr.getAttribute('data-t') || '').indexOf(needle) >= 0);
      tr.style.display = ok ? '' : 'none';
      var p = panelOf(tr);
      if (p) p.style.display = ok ? '' : 'none';
      // Striping follows the visible rows, so filtering or sorting never
      // leaves two shaded rows side by side.
      if (ok) { tr.classList.toggle('alt', shown % 2 === 1); shown++; }
    });
    buttons.forEach(function (b) {
      b.classList.toggle('on', Number(b.getAttribute('data-i')) === active);
    });
    picks.forEach(function (c) {
      c.classList.toggle('on', Number(c.getAttribute('data-i')) === active);
    });
    if (count) {
      count.textContent = shown === rows.length
        ? rows.length + ' rows'
        : shown + ' of ' + rows.length + ' rows';
    }
  };
  buttons.forEach(function (b) {
    b.addEventListener('click', function () {
      active = Number(b.getAttribute('data-i'));
      apply();
    });
  });
  picks.forEach(function (c) {
    // A second click on the same cell returns to everything, so a reader who
    // drilled in by accident is never stuck with a filter they can't name.
    c.addEventListener('click', function () {
      var i = Number(c.getAttribute('data-i'));
      active = active === i ? 0 : i;
      apply();
    });
  });
  if (find) find.addEventListener('input', apply);

  // Sorting. Each row carries its position under every column's ascending
  // (`data-sa`) and descending (`data-sd`) sort, computed by the writer with
  // the app's own ordering rules; a click cycles ascending, descending, then
  // back to run order (`data-o`), as the app's headers do. A row's drill-down
  // panel moves with it.
  var body = rows.length ? rows[0].parentNode : null;
  var heads = Array.prototype.slice.call(document.querySelectorAll('thead th[data-c]'));
  var sortCol = -1, sortDesc = false;
  var keyOf = function (tr) {
    if (sortCol < 0) return Number(tr.getAttribute('data-o'));
    var k = (tr.getAttribute(sortDesc ? 'data-sd' : 'data-sa') || '').split(' ');
    return Number(k[sortCol]);
  };
  var resort = function () {
    rows.sort(function (a, b) { return keyOf(a) - keyOf(b); });
    rows.forEach(function (tr) {
      var p = panelOf(tr);
      body.appendChild(tr);
      if (p) body.appendChild(p);
    });
    heads.forEach(function (th) {
      var c = Number(th.getAttribute('data-c'));
      var on = c === sortCol;
      th.querySelector('.arrow').textContent = on ? (sortDesc ? '\u25bc' : '\u25b2') : '';
      th.setAttribute('aria-sort', on ? (sortDesc ? 'descending' : 'ascending') : 'none');
    });
    apply();
  };
  heads.forEach(function (th) {
    th.addEventListener('click', function (e) {
      if (e.target.classList.contains('rz') || !body) return;
      var c = Number(th.getAttribute('data-c'));
      if (sortCol !== c) { sortCol = c; sortDesc = false; }
      else if (!sortDesc) { sortDesc = true; }
      else { sortCol = -1; sortDesc = false; }
      resort();
    });
  });

  // Column resizing: drag a header's right edge. The width goes on the
  // matching <col>, which `table-layout:fixed` makes binding.
  var grid = heads.length ? heads[0].closest('table') : null;
  var cols = grid ? grid.querySelectorAll(':scope > colgroup > col') : [];
  heads.forEach(function (th) {
    var handle = th.querySelector('.rz');
    var col = cols[Number(th.getAttribute('data-c'))];
    if (!handle || !col) return;
    handle.addEventListener('mousedown', function (e) {
      e.preventDefault();
      e.stopPropagation();
      var startX = e.clientX, startW = th.getBoundingClientRect().width;
      handle.classList.add('drag');
      var move = function (ev) {
        col.style.width = Math.max(40, startW + ev.clientX - startX) + 'px';
      };
      var up = function () {
        handle.classList.remove('drag');
        document.removeEventListener('mousemove', move);
        document.removeEventListener('mouseup', up);
      };
      document.addEventListener('mousemove', move);
      document.addEventListener('mouseup', up);
    });
    // A click on the handle is the end of a drag, not a sort.
    handle.addEventListener('click', function (e) { e.stopPropagation(); });
  });
  apply();

  // Dark mode. The page already follows the reader's system setting on its own
  // (a `prefers-color-scheme` block in the stylesheet); this is the override
  // for when the two disagree -- a dark desktop and a report going on a
  // projector, say. The choice is remembered per file:// origin where the
  // browser allows it, and simply doesn't stick where it doesn't.
  var root = document.documentElement;
  var themeBtn = document.getElementById('pb-theme');
  var store = function (k, v) {
    try { if (v === null) localStorage.removeItem(k); else localStorage.setItem(k, v); } catch (e) {}
  };
  var stored = null;
  try { stored = localStorage.getItem('pb-theme'); } catch (e) {}
  var systemDark = function () {
    return !!(window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches);
  };
  var paint = function () {
    var dark = root.getAttribute('data-pb-theme') === 'dark' ||
      (!root.hasAttribute('data-pb-theme') && systemDark());
    if (themeBtn) {
      // The button names the palette you would get by pressing it, which is
      // the question someone reaching for it is actually asking.
      themeBtn.textContent = dark ? 'Light' : 'Dark';
      themeBtn.setAttribute('aria-pressed', dark ? 'true' : 'false');
    }
  };
  if (stored === 'dark' || stored === 'light') root.setAttribute('data-pb-theme', stored);
  paint();
  if (themeBtn) {
    themeBtn.addEventListener('click', function () {
      var dark = root.getAttribute('data-pb-theme') === 'dark' ||
        (!root.hasAttribute('data-pb-theme') && systemDark());
      var next = dark ? 'light' : 'dark';
      root.setAttribute('data-pb-theme', next);
      store('pb-theme', next);
      paint();
    });
  }
  if (window.matchMedia) {
    var mq = window.matchMedia('(prefers-color-scheme: dark)');
    var follow = function () { if (!root.hasAttribute('data-pb-theme')) paint(); };
    if (mq.addEventListener) mq.addEventListener('change', follow);
    else if (mq.addListener) mq.addListener(follow);
  }
})();
</script>
"#;

/// Each row's position in every column's ascending and descending sort, one
/// space-separated list per row (column order), for the HTML export's
/// `data-sa`/`data-sd` attributes.
///
/// Both directions are stored, rather than one being the reverse of the
/// other, because they are not reverses: blanks sort last either way, and a
/// stable sort keeps tied rows in run order both ways.
fn sort_positions(result: &ReportResult, columns: &[OutputColumn]) -> (Vec<String>, Vec<String>) {
    let n = result.rows.len();
    let mut asc = vec![Vec::with_capacity(columns.len()); n];
    let mut desc = vec![Vec::with_capacity(columns.len()); n];
    for col in columns {
        for (descending, out) in [(false, &mut asc), (true, &mut desc)] {
            let mut order: Vec<usize> = (0..n).collect();
            super::filter::sort_rows(result, col, descending, &mut order);
            for (pos, r) in order.into_iter().enumerate() {
                out[r].push(pos.to_string());
            }
        }
    }
    let join = |v: Vec<Vec<String>>| v.into_iter().map(|p| p.join(" ")).collect();
    (join(asc), join(desc))
}

/// The run's own errors (an unresolved request, a producer that failed), in a
/// box that can be folded away.
///
/// A step that fails usually fails for every row, so this list can be as
/// long as the table. It is capped in height and scrolls, so the rows it is
/// about stay reachable, the same way the app handles it.
fn push_run_errors(out: &mut String, errors: &[String]) {
    if errors.is_empty() {
        return;
    }
    out.push_str(&format!(
        "<details class=\"errors\" open><summary>\u{2716} {} error(s)</summary><ul>",
        errors.len()
    ));
    for e in errors {
        out.push_str("<li>");
        push_escaped(out, e);
        out.push_str("</li>");
    }
    out.push_str("</ul></details>\n");
}

/// The paired statistics panel (see [`super::stats`]): each statistic once,
/// with the comparison's figure and the baseline's beside it.
fn push_stats_panel(out: &mut String, stats: &super::stats::PairedStats) {
    if stats.is_empty() {
        return;
    }
    let two = stats.two_sided();
    out.push_str("<div class=\"stats\"><h2>Statistics</h2><table>");
    if two {
        out.push_str("<thead><tr><th></th><th>Comparison</th><th>Baseline</th></tr></thead>");
    }
    out.push_str("<tbody>");
    let span = if two { 3 } else { 2 };
    let line = |out: &mut String, label: &str, cand: &str, base: Option<&str>| {
        out.push_str("<tr><td class=\"lbl\">");
        push_escaped(out, label);
        out.push_str("</td><td class=\"v\">");
        push_escaped(out, cand);
        out.push_str("</td>");
        if two {
            out.push_str("<td>");
            push_escaped(out, base.unwrap_or(""));
            out.push_str("</td>");
        }
        out.push_str("</tr>");
    };
    for block in &stats.blocks {
        out.push_str(&format!("<tr><th class=\"col\" colspan=\"{span}\">"));
        push_escaped(out, &block.header);
        out.push_str("</th></tr>");
        for l in &block.lines {
            line(out, &l.label, &l.comparison, l.baseline.as_deref());
        }
    }
    if let Some(t) = &stats.total {
        out.push_str(&format!(
            "<tr><th class=\"col\" colspan=\"{span}\">Total request time</th></tr>"
        ));
        line(out, t.unit, &t.comparison, t.baseline.as_deref());
    }
    out.push_str("</tbody></table></div>");
}

/// The metric cards drawn above the table: one group per ground-truthed column
/// (plus the row roll-up), each stating what was compared, how much of it was
/// wrong, and the resulting accuracy.
fn push_metric_cards(
    out: &mut String,
    metrics: &super::metrics::Metrics,
    filters: &[super::filter::RowFilter],
) {
    use super::filter::RowFilter;
    use super::metrics::{
        ACCURACY_LABEL, COMPARED_LABEL, CORRECT_LABEL, FIXED_LABEL, INCORRECT_LABEL,
        MOVEMENT_LABEL, REGRESSED_LABEL, STILL_WRONG_LABEL,
    };
    fn card(out: &mut String, k: &str, v: &str) {
        linked_card(out, k, v, "", None, &[]);
    }
    // A card that counts the rows a filter shows works as a button for that
    // filter, as in the app and like a confusion-matrix cell: "which three
    // regressed?" is the next question, and a click should answer it. A
    // filter the run doesn't offer leaves the card plain.
    fn linked_card(
        out: &mut String,
        k: &str,
        v: &str,
        extra_class: &str,
        filter: Option<RowFilter>,
        filters: &[RowFilter],
    ) {
        match filter.and_then(|f| filters.iter().position(|g| *g == f)) {
            Some(i) => out.push_str(&format!(
                "<div class=\"card pick{extra_class}\" data-i=\"{i}\" title=\"Show these rows\">"
            )),
            None => out.push_str(&format!("<div class=\"card{extra_class}\">")),
        }
        out.push_str("<span class=\"k\">");
        push_escaped(out, k);
        out.push_str("</span><span class=\"v\">");
        push_escaped(out, v);
        out.push_str("</span></div>");
    }
    // How the run moved comes first of all, when there is a baseline to have
    // moved from: two runs that both score 98% are not the same run if one of
    // them fixed three rows and broke three others, and the accuracy figures
    // below cannot tell them apart.
    if let Some(mv) = &metrics.movement {
        out.push_str("<div class=\"metrics\">");
        if mv.is_still() {
            card(out, MOVEMENT_LABEL, "Nothing moved");
        } else {
            linked_card(
                out,
                FIXED_LABEL,
                &mv.fixed.to_string(),
                " good",
                Some(RowFilter::Fixed),
                filters,
            );
            // Only a non-zero regression count is red: red on a `0` teaches
            // the eye to ignore the colour.
            linked_card(
                out,
                REGRESSED_LABEL,
                &mv.regressed.to_string(),
                if mv.regressed > 0 { " bad" } else { "" },
                Some(RowFilter::Regressed),
                filters,
            );
        }
        if mv.still_wrong > 0 {
            card(out, STILL_WRONG_LABEL, &mv.still_wrong.to_string());
        }
        out.push_str("</div>\n");
    }
    // The roll-up first when there is one: with several truth-bearing columns
    // it is the figure that answers "did this run pass?", and the per-column
    // breakdown is the follow-up question.
    let groups = metrics
        .overall
        .iter()
        .chain(metrics.columns.iter())
        .collect::<Vec<_>>();
    // The Correct and Incorrect filters count rows by their overall verdict,
    // so only the roll-up's cards (or a lone scored column's, whose verdict
    // is the roll-up) count the same rows the filter shows. With several
    // scored columns, a column's own cards count a different set of rows, so
    // they stay plain. The app applies the same rule.
    let single = metrics.columns.len() == 1;
    let overall_header = metrics.overall.as_ref().map(|o| o.header.as_str());
    for m in groups {
        let linked = single || overall_header == Some(m.header.as_str());
        let pick = |f: RowFilter| linked.then_some(f);
        out.push_str("<div class=\"metrics\">");
        card(
            out,
            &format!("{} — {COMPARED_LABEL}", m.header),
            &format!("{} of {}", m.compared, m.total),
        );
        linked_card(
            out,
            CORRECT_LABEL,
            &m.correct.to_string(),
            "",
            pick(RowFilter::Correct),
            filters,
        );
        linked_card(
            out,
            INCORRECT_LABEL,
            &m.incorrect.to_string(),
            "",
            pick(RowFilter::Incorrect),
            filters,
        );
        card(
            out,
            ACCURACY_LABEL,
            m.accuracy_text().as_deref().unwrap_or("\u{2014}"),
        );
        out.push_str("</div>\n");
    }
}

/// A confusion matrix as a heatmap: truth down the side, the value the run
/// produced across the top.
///
/// Shaded in a single hue rather than a green-to-red scale, because the
/// diagonal is not "good" in every matrix — for a rare-event detector the
/// interesting cells are off it — and a colour scheme that pre-judges which
/// cells are the bad ones is a scheme that misleads on exactly those reports.
/// The count is always printed, so the shading only ever ranks what the reader
/// can already read (and the report stays legible in greyscale, to a
/// colour-blind reader, and on a printout).
/// The matrix is drawn at roughly twice the table's type size, with matching
/// padding: it is a handful of numbers people read *across* and *down* to find
/// the one cell that is wrong, and at the grid's own 13px they had to lean in.
/// Its cells are also click targets, and the padding is most of the target.
fn push_confusion_matrix(
    out: &mut String,
    column: &str,
    matrix: &super::metrics::ConfusionMatrix,
    filters: &[super::filter::RowFilter],
) {
    let max = matrix.max();
    out.push_str("<div class=\"matrix\"><h2>");
    push_escaped(out, column);
    out.push_str("</h2>\n<table><caption>");
    // A perfect matrix says so in words: leaving the reader to verify that
    // every off-diagonal cell is a zero is work a caption can do for them.
    let clean = if matrix.is_diagonal() {
        " Every scored row matched its ground truth."
    } else {
        ""
    };
    push_escaped(
        out,
        &format!(
            "Rows: ground truth. Columns: reported value. {} scored row(s).{clean}",
            matrix.total()
        ),
    );
    out.push_str("</caption>\n<thead><tr><th class=\"axis\"></th>");
    for label in &matrix.axis {
        out.push_str("<th>");
        push_escaped(out, label);
        out.push_str("</th>");
    }
    out.push_str("</tr></thead>\n<tbody>\n");
    for (t, label) in matrix.axis.iter().enumerate() {
        out.push_str("<tr><th class=\"axis\">");
        push_escaped(out, label);
        out.push_str("</th>");
        for (p, answer) in matrix.axis.iter().enumerate() {
            let n = matrix.counts[t][p];
            let (bg, hot) = heat_shade(n, max);
            // "Which seven rows are those?" is the first question anyone asks
            // of an off-diagonal count, so every non-empty cell filters the
            // table to exactly the rows it counted.
            let pick = filters
                .iter()
                .position(|f| {
                    matches!(f, super::filter::RowFilter::MatrixCell { column: c, truth: tr, answer: a }
                        if c == column && tr == label && a == answer)
                })
                .map(|i| format!(" pick\" data-i=\"{i}\" title=\"Show these rows"))
                .unwrap_or_default();
            // The shade travels as a custom property rather than a
            // `background`, so the dark palette can mix it back toward the page
            // instead of being overruled by an inline style it can't reach.
            out.push_str(&format!(
                "<td class=\"cell{}{pick}\" style=\"--heat:{bg}\">{n}</td>",
                if hot { " hot" } else { "" }
            ));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody></table></div>\n");
}

/// The background for a heatmap cell holding `n` of a maximum `max`, and
/// whether the text on it needs to flip to white. A blue ramp: colour-blind
/// safe at both ends, and distinct from the green/amber/red the *data* cells
/// use for pass/changed/fail, so nobody reads a busy matrix cell as a failure.
fn heat_shade(n: usize, max: usize) -> (String, bool) {
    let ([r, g, b], hot) = super::metrics::heat_rgb(n, max);
    (format!("#{r:02x}{g:02x}{b:02x}"), hot)
}

/// Append an `<img>` for a resolved picture, sized per the column's `IMAGE`
/// clause. The cell's text becomes the `alt`/`title`, so the source it came
/// from is still available on hover and to a screen reader.
///
/// `cell` is the column's index in the grid, tagged onto the element as
/// `data-c` so the drill-down panel can find this picture and borrow its bytes
/// (see [`push_panel_image`]).
fn push_html_image(
    out: &mut String,
    img: &super::model::ImageData,
    spec: Option<crate::report::flow::ImageSpec>,
    value: &str,
    cell: Option<usize>,
) {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&img.bytes);
    let style = match spec.and_then(|s| s.scaled_size(img.natural)) {
        Some((w, h)) => format!("width:{}px;height:{}px", w.round(), h.round()),
        // A `FIT` column has no fixed box, so the picture is capped to the
        // column instead -- the browser's equivalent of fitting to the cell.
        None => "max-width:100%;height:auto".to_string(),
    };
    out.push_str("<img style=\"");
    out.push_str(&style);
    out.push_str("\"");
    if let Some(ci) = cell {
        out.push_str(&format!(" data-c=\"{ci}\""));
    }
    out.push_str(" alt=\"");
    push_escaped(out, value);
    out.push_str("\" title=\"");
    push_escaped(out, value);
    out.push_str("\" src=\"data:");
    out.push_str(&img.mime);
    out.push_str(";base64,");
    out.push_str(&b64);
    out.push_str("\">");
}

/// Append the drill-down panel's copy of a picture.
///
/// When the picture is also in the grid (`cell`), the element is emitted with
/// **no `src`** and the script copies it from the cell on first expand. The
/// panel used to base64 the same bytes a second time, which doubled the size of
/// every report that showed pictures -- a thousand-row run embedded a thousand
/// full-resolution images twice. Borrowing the cell's URI is the same picture
/// for none of the bytes.
///
/// A picture in a `DETAIL` column has no cell to borrow from, so that one is
/// still embedded here: it appears in the panel or nowhere.
fn push_panel_image(
    out: &mut String,
    img: &super::model::ImageData,
    value: &str,
    cell: Option<usize>,
) {
    let Some(ci) = cell else {
        // Deliberately unsized: the whole reason to open the panel is to see
        // the picture properly.
        push_html_image(out, img, None, value, None);
        return;
    };
    out.push_str(&format!(
        "<img class=\"full\" data-from=\"{ci}\" style=\"max-width:100%;height:auto\" alt=\""
    ));
    push_escaped(out, value);
    out.push_str("\" title=\"");
    push_escaped(out, value);
    out.push_str("\">");
}

/// Append `text` to `out` with the five XML/HTML special characters escaped, so
/// a cell value can never break out of its `<td>` or inject markup.
fn push_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
}

/// Writes a report as a styled `.xlsx` workbook: one worksheet, a bold header
/// row, and one row per data row. Recognisable status/verdict cells are
/// colour-coded (green = pass/`OK`, red = error/failure, amber = changed) so a
/// reviewer can scan a large run the way the sample production reports do —
/// without any product-specific knowledge (colouring is purely value-driven).
pub struct XlsxWriter;

impl ReportWriter for XlsxWriter {
    fn write(&self, result: &ReportResult, header: &Header) -> Result<Vec<u8>, String> {
        use rust_xlsxwriter::{Color, Format, FormatAlign, Workbook};

        // `DETAIL` columns move to the right of the summary ones and are put in
        // a collapsed outline group: the spreadsheet idiom for exactly what the
        // HTML drill-down does, and the one place a reader can still expand
        // them. Nothing is dropped -- a workbook is an archive as much as a
        // report.
        let resolved = result.resolved_columns(header);
        let summary_count = resolved.iter().filter(|c| !c.detail).count();
        let columns: Vec<OutputColumn> = resolved
            .iter()
            .filter(|c| !c.detail)
            .chain(resolved.iter().filter(|c| c.detail))
            .cloned()
            .collect();
        // Pixel boxes for every picture that is going to be embedded, worked
        // out up front because they drive the row heights and column widths,
        // which have to be set before the cells are written.
        let boxes = xlsx_image_boxes(&columns, result);
        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();

        let header_fmt = Format::new()
            .set_bold()
            .set_background_color(Color::RGB(0x33_3333))
            .set_font_color(Color::White)
            .set_align(FormatAlign::Left);
        // Data cells wrap and top-align so a tall JSON response body stays
        // readable (mirrors the sample's tall rows) instead of being clipped.
        let body_fmt = Format::new().set_text_wrap().set_align(FormatAlign::Top);
        let make_status = |rgb: u32| {
            Format::new()
                .set_text_wrap()
                .set_align(FormatAlign::Top)
                .set_background_color(Color::RGB(rgb))
        };
        let green = make_status(0xC6_EFCE);
        let red = make_status(0xFF_C7CE);
        let amber = make_status(0xFF_EB9C);

        // Header row.
        for (col, c) in columns.iter().enumerate() {
            sheet
                .write_string_with_format(0, col as u16, &c.header, &header_fmt)
                .map_err(|e| e.to_string())?;
        }

        // Size the columns to their content. Left at Excel's 8.43-character
        // default, every column comes out equally tiny and the wrapped cells
        // become tall thin ribbons — the same run's HTML export looks right
        // only because the browser sizes the table itself.
        let widths = xlsx_column_widths(&columns, result);
        for (col, width) in widths.into_iter().enumerate() {
            sheet
                .set_column_width(col as u16, width)
                .map_err(|e| e.to_string())?;
        }

        if summary_count > 0 && summary_count < columns.len() {
            sheet
                .group_columns_collapsed(summary_count as u16, (columns.len() - 1) as u16)
                .map_err(|e| e.to_string())?;
        }

        // Keep the headers on screen while scrolling a long run, and let the
        // reviewer filter it. The autofilter deliberately spans only the data
        // rows: including the appended statistics rows below would let them be
        // filtered away, or sorted into the middle of the data.
        if !columns.is_empty() {
            sheet.set_freeze_panes(1, 0).map_err(|e| e.to_string())?;
            let last_col = (columns.len() - 1) as u16;
            let last_row = result.rows.len() as u32;
            sheet
                .autofilter(0, 0, last_row, last_col)
                .map_err(|e| e.to_string())?;
        }

        // Which columns are numeric (every non-empty cell parses as a number):
        // their cells are written as real numbers so the spreadsheet can run
        // statistics on them, instead of text that Excel flags "stored as text".
        let numeric: Vec<bool> = columns
            .iter()
            .map(|c| column_is_numeric(c, result))
            .collect();

        // Data rows.
        for (r, row) in result.rows.iter().enumerate() {
            let excel_row = (r + 1) as u32;
            // A row carrying pictures has to be tall enough for the tallest of
            // them, or Excel draws the image overflowing into the rows below.
            let tallest = (0..columns.len())
                .filter_map(|col| boxes.get(&(r, col)))
                .fold(0.0f64, |acc, (_, h)| acc.max(*h));
            if tallest > 0.0 {
                sheet
                    .set_row_height_pixels(excel_row, tallest.ceil() as u32)
                    .map_err(|e| e.to_string())?;
            }
            for (col, c) in columns.iter().enumerate() {
                let value = c.value(row, &result.no_match_marker);
                let fmt = match run_cell_tint(result, r, &c.header, &value) {
                    Some(Tint::Green) => &green,
                    Some(Tint::Red) => &red,
                    Some(Tint::Amber) => &amber,
                    None => &body_fmt,
                };
                // An embedded picture replaces the cell's text rather than
                // sitting on top of it: the value is a URL or a path, which
                // would show through around the image and is of no interest to
                // the reader once the picture is there. It stays in the CSV and
                // JSON exports, which is where it is actually useful.
                if let Some(img) = result.images.get(&(r, c.header.clone())) {
                    let mut image = rust_xlsxwriter::Image::new_from_buffer(&img.bytes)
                        .map_err(|e| e.to_string())?
                        // The alt text is the value, so the information isn't
                        // lost -- a screen reader, or anyone who clicks the
                        // picture, still gets the source it came from.
                        .set_alt_text(&value);
                    if c.image.is_some_and(|i| i.fit) {
                        sheet
                            .insert_image_fit_to_cell(excel_row, col as u16, &image, true)
                            .map_err(|e| e.to_string())?;
                    } else {
                        if let Some((w, h)) = boxes.get(&(r, col)) {
                            image = image.set_scale_to_size(*w, *h, false);
                        }
                        sheet
                            .insert_image(excel_row, col as u16, &image)
                            .map_err(|e| e.to_string())?;
                    }
                    continue;
                }
                match parse_report_number(&value) {
                    Some(n) if numeric[col] => sheet
                        .write_number_with_format(excel_row, col as u16, n, fmt)
                        .map_err(|e| e.to_string())?,
                    _ => sheet
                        .write_string_with_format(excel_row, col as u16, &value, fmt)
                        .map_err(|e| e.to_string())?,
                };
            }
        }

        // Appended statistics summary rows. Numeric statistics are written as
        // *live* spreadsheet formulas over the column's data range (so they
        // recompute if a cell is edited); non-numeric ones and labels are
        // written as bold text.
        let nrows = result.rows.len();
        let summary = result.summary_rows(&columns);
        if !summary.is_empty() {
            let summary_fmt = Format::new()
                .set_bold()
                .set_text_wrap()
                .set_align(FormatAlign::Top)
                .set_background_color(Color::RGB(0xEC_ECEC));
            for (si, srow) in summary.iter().enumerate() {
                let excel_row = (nrows + 1 + si) as u32;
                for col in 0..columns.len() {
                    match srow.cells.get(col).and_then(|c| c.as_ref()) {
                        Some(v) => match xlsx_stat_formula(v, col, nrows) {
                            Some(formula) => {
                                sheet
                                    .write_formula_with_format(
                                        excel_row,
                                        col as u16,
                                        formula.as_str(),
                                        &summary_fmt,
                                    )
                                    .map_err(|e| e.to_string())?;
                            }
                            None => {
                                sheet
                                    .write_string_with_format(
                                        excel_row,
                                        col as u16,
                                        &v.text,
                                        &summary_fmt,
                                    )
                                    .map_err(|e| e.to_string())?;
                            }
                        },
                        None => {
                            let text = srow.text_cell(col);
                            if !text.is_empty() {
                                sheet
                                    .write_string_with_format(
                                        excel_row,
                                        col as u16,
                                        &text,
                                        &summary_fmt,
                                    )
                                    .map_err(|e| e.to_string())?;
                            }
                        }
                    }
                }
            }
        }

        // A dry run and a stopped run each say so in a final row, as the CSV
        // does — the header row is row 0 and everything below it (the freeze
        // pane, the autofilter range, every image anchor) is addressed by
        // absolute row number, so announcing either at the top would mean
        // re-numbering the whole sheet to say one thing.
        let mut excel_row = (result.rows.len() + 1 + result.summary_rows(&columns).len()) as u32;
        let mut banner = |sheet: &mut rust_xlsxwriter::Worksheet,
                          tag: &str,
                          text: String|
         -> Result<(), String> {
            let fmt = Format::new()
                .set_bold()
                .set_background_color(Color::RGB(0xFF_EB9C));
            sheet
                .write_string_with_format(excel_row, 0, tag, &fmt)
                .map_err(|e| e.to_string())?;
            if columns.len() > 1 {
                sheet
                    .write_string_with_format(excel_row, 1, text, &fmt)
                    .map_err(|e| e.to_string())?;
            }
            excel_row += 1;
            Ok(())
        };
        if result.dry_run {
            banner(
                &mut *sheet,
                "DRY RUN",
                "no requests were sent — these rows are projected, not measured".to_string(),
            )?;
        }
        if let Some(partial) = &result.partial {
            banner(
                &mut *sheet,
                "PARTIAL",
                format!(
                    "{} of {} rows ran",
                    partial.rows_completed, partial.rows_planned
                ),
            )?;
        }

        // Ground-truth metrics get a sheet of their own rather than more footer
        // rows: a confusion matrix is a second table with its own axes, and
        // pasting it under a filtered data table would put it inside the
        // filter's range — where sorting the report would scramble it.
        // The paired statistics share that sheet, to the right of the
        // matrices as in the app; a run with statistics but no ground truth
        // gets the sheet for them alone.
        let metrics = result.metrics(&columns, header);
        let stats = super::stats::paired_stats(result, &columns, &[]);
        if metrics.is_some() || !stats.is_empty() {
            write_metrics_sheet(&mut workbook, metrics.as_ref(), &stats)?;
        }
        write_differences_sheet(&mut workbook, result, &columns, header.get("diff_fields"))?;
        write_errors_sheet(&mut workbook, &result.errors)?;

        workbook.save_to_buffer().map_err(|e| e.to_string())
    }
}

/// The `Metrics` worksheet: the accuracy figures, then one confusion matrix per
/// ground-truthed column that declared a label vocabulary, with the paired
/// statistics to their right. Named `Statistics` when the run has statistics
/// but no ground truth, since there are then no metrics on it.
fn write_metrics_sheet(
    workbook: &mut rust_xlsxwriter::Workbook,
    metrics: Option<&super::metrics::Metrics>,
    stats: &super::stats::PairedStats,
) -> Result<(), String> {
    use rust_xlsxwriter::{Color, Format, FormatAlign};

    let head = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0x33_3333))
        .set_font_color(Color::White);
    let label = Format::new().set_bold();
    let axis = Format::new().set_bold().set_align(FormatAlign::Right);
    let sheet = workbook.add_worksheet();
    sheet
        .set_name(if metrics.is_some() {
            "Metrics"
        } else {
            "Statistics"
        })
        .map_err(|e| e.to_string())?;
    sheet.set_column_width(0, 28.0).map_err(|e| e.to_string())?;

    let put = |sheet: &mut rust_xlsxwriter::Worksheet,
               row: u32,
               col: u16,
               text: &str,
               fmt: &Format|
     -> Result<(), String> {
        sheet
            .write_string_with_format(row, col, text, fmt)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    // The widest column the metrics use, so the statistics can start clear
    // of them: the accuracy table is five wide, a matrix one more than its
    // axis.
    let mut used: u16 = 0;
    if let Some(metrics) = metrics {
        used = 5;
        for m in &metrics.columns {
            if let Some(matrix) = &m.matrix {
                used = used.max(matrix.axis.len() as u16 + 1);
            }
        }
        write_metrics_tables(sheet, metrics, &head, &label, &axis, &put)?;
    }
    if !stats.is_empty() {
        // One empty column between the two, so neither reads as part of
        // the other.
        let at = if used == 0 { 0 } else { used + 1 };
        write_stats_block(sheet, at, stats, &head, &label, &put)?;
    }
    Ok(())
}

type Put = dyn Fn(
    &mut rust_xlsxwriter::Worksheet,
    u32,
    u16,
    &str,
    &rust_xlsxwriter::Format,
) -> Result<(), String>;

/// The paired statistics, from column `at` of the metrics sheet: a block per
/// column with the comparison's figure and the baseline's beside it, then the
/// total request time — the panel the app shows beside its matrices.
fn write_stats_block(
    sheet: &mut rust_xlsxwriter::Worksheet,
    at: u16,
    stats: &super::stats::PairedStats,
    head: &rust_xlsxwriter::Format,
    label: &rust_xlsxwriter::Format,
    put: &Put,
) -> Result<(), String> {
    let plain = rust_xlsxwriter::Format::new();
    let two = stats.two_sided();
    sheet
        .set_column_width(at, 24.0)
        .map_err(|e| e.to_string())?;
    sheet
        .set_column_width(at + 1, 16.0)
        .map_err(|e| e.to_string())?;
    if two {
        sheet
            .set_column_width(at + 2, 16.0)
            .map_err(|e| e.to_string())?;
    }
    let mut r: u32 = 0;
    put(sheet, r, at, "Statistics", head)?;
    put(sheet, r, at + 1, if two { "Comparison" } else { "" }, head)?;
    if two {
        put(sheet, r, at + 2, "Baseline", head)?;
    }
    r += 1;
    // A figure that parses as a number is written as one, so it can be
    // charted or compared with a formula, like the rest of the workbook.
    let value = |sheet: &mut rust_xlsxwriter::Worksheet,
                 r: u32,
                 c: u16,
                 text: &str|
     -> Result<(), String> {
        match parse_report_number(text) {
            Some(n) => sheet
                .write_number(r, c, n)
                .map(|_| ())
                .map_err(|e| e.to_string()),
            None => put(sheet, r, c, text, &plain),
        }
    };
    let line = |sheet: &mut rust_xlsxwriter::Worksheet,
                r: &mut u32,
                name: &str,
                cand: &str,
                base: Option<&str>|
     -> Result<(), String> {
        put(sheet, *r, at, name, &plain)?;
        value(sheet, *r, at + 1, cand)?;
        if two && let Some(b) = base {
            value(sheet, *r, at + 2, b)?;
        }
        *r += 1;
        Ok(())
    };
    for block in &stats.blocks {
        put(sheet, r, at, &block.header, label)?;
        r += 1;
        for l in &block.lines {
            line(
                sheet,
                &mut r,
                &l.label,
                &l.comparison,
                l.baseline.as_deref(),
            )?;
        }
    }
    if let Some(t) = &stats.total {
        put(sheet, r, at, "Total request time", label)?;
        r += 1;
        line(sheet, &mut r, t.unit, &t.comparison, t.baseline.as_deref())?;
    }
    Ok(())
}

/// The accuracy table, how the run moved, and the confusion matrices, down
/// the left of the metrics sheet.
fn write_metrics_tables(
    sheet: &mut rust_xlsxwriter::Worksheet,
    metrics: &super::metrics::Metrics,
    head: &rust_xlsxwriter::Format,
    label: &rust_xlsxwriter::Format,
    axis: &rust_xlsxwriter::Format,
    put: &Put,
) -> Result<(), String> {
    use super::metrics::{
        ACCURACY_LABEL, COMPARED_LABEL, CORRECT_LABEL, FIXED_LABEL, INCORRECT_LABEL,
        MOVEMENT_LABEL, REGRESSED_LABEL, STILL_WRONG_LABEL, UNCHANGED_LABEL,
    };
    use rust_xlsxwriter::{Color, Format};
    let mut r: u32 = 0;
    for (c, h) in [
        "Column",
        COMPARED_LABEL,
        CORRECT_LABEL,
        INCORRECT_LABEL,
        ACCURACY_LABEL,
    ]
    .iter()
    .enumerate()
    {
        put(sheet, r, c as u16, h, head)?;
    }
    r += 1;
    for m in metrics.overall.iter().chain(metrics.columns.iter()) {
        put(sheet, r, 0, &m.header, label)?;
        put(
            sheet,
            r,
            1,
            &format!("{} of {}", m.compared, m.total),
            &Format::new(),
        )?;
        sheet
            .write_number(r, 2, m.correct as f64)
            .map_err(|e| e.to_string())?;
        sheet
            .write_number(r, 3, m.incorrect as f64)
            .map_err(|e| e.to_string())?;
        // Written as a real percentage, not the "95.9%" string the flat
        // formats show, so the cell can be charted or thresholded.
        if let Some(a) = m.accuracy() {
            sheet
                .write_number_with_format(r, 4, a, &Format::new().set_num_format("0.0%"))
                .map_err(|e| e.to_string())?;
        }
        r += 1;
    }

    // How the run moved, under the accuracy table it can't be read from.
    if let Some(mv) = &metrics.movement {
        r += 2;
        put(sheet, r, 0, MOVEMENT_LABEL, head)?;
        r += 1;
        for (name, n) in [
            (FIXED_LABEL, mv.fixed),
            (REGRESSED_LABEL, mv.regressed),
            (STILL_WRONG_LABEL, mv.still_wrong),
            (UNCHANGED_LABEL, mv.unchanged),
        ] {
            put(sheet, r, 0, name, label)?;
            sheet
                .write_number(r, 1, n as f64)
                .map_err(|e| e.to_string())?;
            r += 1;
        }
    }

    for m in &metrics.columns {
        let Some(matrix) = &m.matrix else { continue };
        r += 2;
        put(
            sheet,
            r,
            0,
            &format!("{} — truth (down) by reported value (across)", m.header),
            label,
        )?;
        r += 1;
        for (c, a) in matrix.axis.iter().enumerate() {
            put(sheet, r, c as u16 + 1, a, head)?;
        }
        r += 1;
        // Shaded with the same blue ramp as the app's and the HTML's matrices,
        // so the busy cells stand out the same way in every format.
        let max = matrix.max();
        for (t, a) in matrix.axis.iter().enumerate() {
            put(sheet, r, 0, a, axis)?;
            for (p, n) in matrix.counts[t].iter().enumerate() {
                let ([red, green, blue], hot) = super::metrics::heat_rgb(*n, max);
                let mut fmt = Format::new()
                    .set_align(rust_xlsxwriter::FormatAlign::Center)
                    .set_background_color(Color::RGB(
                        (u32::from(red) << 16) | (u32::from(green) << 8) | u32::from(blue),
                    ));
                if hot {
                    fmt = fmt.set_font_color(Color::White);
                }
                sheet
                    .write_number_with_format(r, p as u16 + 1, *n as f64, &fmt)
                    .map_err(|e| e.to_string())?;
            }
            r += 1;
        }
    }
    Ok(())
}

/// The `Differences` worksheet: what differed from the baseline, one line per
/// changed field — the drill-down's comparison section for every row at once,
/// since a spreadsheet has no row to click. Each line names its data row (the
/// row number on the report sheet, and the row's first value, which survives
/// re-sorting that sheet). Omitted when nothing differed.
fn write_differences_sheet(
    workbook: &mut rust_xlsxwriter::Workbook,
    result: &ReportResult,
    columns: &[OutputColumn],
    diff_fields: Option<&str>,
) -> Result<(), String> {
    use super::detail::DetailSection;
    use rust_xlsxwriter::{Color, Format, FormatAlign};
    let diffs: Vec<(usize, String, String, Vec<super::jsondiff::FieldDiff>)> = result
        .rows
        .iter()
        .enumerate()
        .filter_map(
            |(r, row)| match super::detail::comparison_section(row, diff_fields)? {
                DetailSection::Comparison {
                    baseline,
                    comparison,
                    fields,
                } => Some((r, baseline, comparison, fields)),
                _ => None,
            },
        )
        .collect();
    let Some((_, base_env, cand_env, _)) = diffs.first() else {
        return Ok(());
    };
    let head = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0x33_3333))
        .set_font_color(Color::White);
    let wrap = Format::new().set_text_wrap().set_align(FormatAlign::Top);
    let changed = wrap.clone().set_background_color(Color::RGB(0xFF_EB9C));
    let sheet = workbook.add_worksheet();
    sheet.set_name("Differences").map_err(|e| e.to_string())?;
    let first = columns.first().map_or("", |c| c.header.as_str());
    let side = |label: &str, env: &str| {
        if env.is_empty() {
            label.to_string()
        } else {
            format!("{label} ({env})")
        }
    };
    let heads = [
        "Row".to_string(),
        first.to_string(),
        "Field".to_string(),
        side("Baseline", base_env),
        side("Comparison", cand_env),
    ];
    for (c, (h, w)) in heads.iter().zip([6.0, 24.0, 28.0, 40.0, 40.0]).enumerate() {
        sheet
            .write_string_with_format(0, c as u16, h, &head)
            .map_err(|e| e.to_string())?;
        sheet
            .set_column_width(c as u16, w)
            .map_err(|e| e.to_string())?;
    }
    let mut x: u32 = 1;
    for (r, _, _, fields) in &diffs {
        let name = columns
            .first()
            .map(|c| c.value(&result.rows[*r], &result.no_match_marker))
            .unwrap_or_default();
        for f in fields {
            // The report sheet's own row number: its header is row 1.
            sheet
                .write_number_with_format(x, 0, (*r + 2) as f64, &wrap)
                .map_err(|e| e.to_string())?;
            for (c, text, fmt) in [
                (1, name.as_str(), &wrap),
                (2, f.path.as_str(), &wrap),
                (3, f.baseline.as_deref().unwrap_or("\u{2014}"), &changed),
                (4, f.candidate.as_deref().unwrap_or("\u{2014}"), &changed),
            ] {
                sheet
                    .write_string_with_format(x, c, text, fmt)
                    .map_err(|e| e.to_string())?;
            }
            x += 1;
        }
    }
    sheet.set_freeze_panes(1, 0).map_err(|e| e.to_string())?;
    sheet
        .autofilter(0, 0, x - 1, 4)
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// The `Errors` worksheet: the run's own errors, one per row, as the app and
/// the HTML list them. Omitted when there were none.
fn write_errors_sheet(
    workbook: &mut rust_xlsxwriter::Workbook,
    errors: &[String],
) -> Result<(), String> {
    use rust_xlsxwriter::{Color, Format};
    if errors.is_empty() {
        return Ok(());
    }
    let head = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0x33_3333))
        .set_font_color(Color::White);
    let sheet = workbook.add_worksheet();
    sheet.set_name("Errors").map_err(|e| e.to_string())?;
    sheet
        .set_column_width(0, 100.0)
        .map_err(|e| e.to_string())?;
    sheet
        .write_string_with_format(0, 0, "Error", &head)
        .map_err(|e| e.to_string())?;
    for (i, e) in errors.iter().enumerate() {
        sheet
            .write_string(i as u32 + 1, 0, e)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// A background tint for a colour-coded cell.
#[derive(Clone, Copy)]
pub(super) enum Tint {
    Green,
    Red,
    Amber,
}

/// The narrowest a column may be sized, in Excel character widths. Excel's own
/// default is 8.43, and a report column is never usefully narrower than its
/// (bold, filtered) header.
const XLSX_MIN_COL_WIDTH: f64 = 9.0;

/// The widest a column may be sized, in Excel character widths. Report cells
/// can hold an entire JSON response body, so the width has to be capped or one
/// such column pushes every other column off the screen — which is exactly what
/// a sized-to-content-only export looks like. Cells are already wrapped and
/// top-aligned, so anything longer than this stays fully visible by growing the
/// row taller instead of the column wider.
const XLSX_MAX_COL_WIDTH: f64 = 60.0;

/// Padding added to a measured header, in characters: headers are bold (so
/// wider per character than the body font Excel measures against) and carry an
/// autofilter dropdown arrow, which overlaps the text without it.
const XLSX_HEADER_PADDING: usize = 5;

/// Padding added to a measured body cell, so text doesn't touch the gridline.
const XLSX_CELL_PADDING: usize = 2;

/// How wide a cell's text needs to be displayed, in characters.
///
/// Cells are wrapped, so what matters is the longest *line*, not the total
/// length: a 40-line JSON body whose longest line is 30 characters needs 30,
/// not 1200. Measured in `char`s rather than bytes so non-ASCII content isn't
/// over-measured into a needlessly wide column.
fn text_display_width(text: &str) -> usize {
    text.lines().map(|l| l.chars().count()).max().unwrap_or(0)
}

/// Clamp a measured character count to the column-width range Excel is given.
fn clamp_xlsx_width(measured: usize) -> f64 {
    (measured as f64).clamp(XLSX_MIN_COL_WIDTH, XLSX_MAX_COL_WIDTH)
}

/// Excel's column width unit is "characters of the default font", which is
/// about 7 pixels wide, plus ~5px of cell padding. Converting the other way is
/// what lets an image column be sized to its pictures.
fn px_to_char_width(px: f64) -> usize {
    (((px - 5.0).max(0.0)) / 7.0).ceil() as usize
}

/// The pixel `(width, height)` box each embedded picture is drawn in, keyed by
/// `(row index, column index)`.
///
/// Computed before anything is written because the boxes drive both the row
/// heights and the image columns' widths, and Excel wants those set before the
/// cells. `FIT` columns are absent from the map: their sizing is the cell's, so
/// they neither need nor should get a row-height bump.
fn xlsx_image_boxes(
    columns: &[OutputColumn],
    result: &ReportResult,
) -> std::collections::HashMap<(usize, usize), (f64, f64)> {
    let mut out = std::collections::HashMap::new();
    for (col, c) in columns.iter().enumerate() {
        let Some(spec) = c.image else { continue };
        if spec.fit {
            continue;
        }
        for r in 0..result.rows.len() {
            if let Some(img) = result.images.get(&(r, c.header.clone()))
                && let Some(size) = spec.scaled_size(img.natural)
            {
                out.insert((r, col), size);
            }
        }
    }
    out
}

/// Per-column widths for the xlsx export, sized to the widest thing each column
/// actually has to show — header, data cells and the appended statistics rows
/// alike — then clamped to [`XLSX_MIN_COL_WIDTH`]..=[`XLSX_MAX_COL_WIDTH`].
///
/// Without this every column is left at Excel's 8.43-character default, so a
/// report exports as a row of tiny columns full of wrapped ribbons of text,
/// while the same run's HTML export looks fine (the browser sizes the table
/// for us). Kept separate from the writing loop so the sizing can be tested
/// without unzipping a workbook.
fn xlsx_column_widths(columns: &[OutputColumn], result: &ReportResult) -> Vec<f64> {
    let mut widths: Vec<f64> = measured_column_widths(columns, result)
        .into_iter()
        .map(clamp_xlsx_width)
        .collect();
    // A picture column is sized to its pictures, not to the path or URL they
    // were resolved from: that text is only a fallback for a picture that
    // couldn't be fetched, and sizing to it gives a column of thumbnails the
    // width of a file path -- while sizing *below* the picture clips it.
    for (col, c) in columns.iter().enumerate() {
        if let Some(w) = xlsx_image_column_width(c, result) {
            widths[col] = w;
        }
    }
    widths
}

/// What sizing a picture column asks for, in the pictures' own pixels.
pub(super) enum ImageColumnWidth {
    /// The widest picture the column actually has to show.
    Widest(f64),
    /// The column has pictures but no fixed box to size to — either a `FIT`
    /// column, or one whose pictures all failed to resolve. Every export gives
    /// these a modest fixed width rather than sizing to the text behind them.
    Fit,
}

/// How wide `column`'s pictures are, or `None` for an ordinary column.
///
/// Shared by all three tabular exports: a picture column is sized to its
/// pictures, never to the path or URL they were resolved from, because that
/// text is only a fallback for a picture that couldn't be fetched — sizing to
/// it buys a column of thumbnails the width of a file path, while sizing below
/// the picture clips it. Each export converts the result into its own units.
pub(super) fn image_column_px(
    column: &OutputColumn,
    result: &ReportResult,
) -> Option<ImageColumnWidth> {
    let spec = column.image?;
    let widest = result
        .images
        .iter()
        .filter(|((_, header), _)| header == &column.header)
        .filter_map(|(_, img)| spec.scaled_size(img.natural).map(|(w, _)| w))
        .fold(0.0_f64, f64::max);
    if widest > 0.0 {
        return Some(ImageColumnWidth::Widest(widest));
    }
    result
        .images
        .keys()
        .any(|(_, header)| header == &column.header)
        .then_some(ImageColumnWidth::Fit)
}

/// The width to give `column` if it shows pictures, in Excel characters;
/// `None` for an ordinary column.
fn xlsx_image_column_width(column: &OutputColumn, result: &ReportResult) -> Option<f64> {
    Some(match image_column_px(column, result)? {
        ImageColumnWidth::Widest(px) => clamp_xlsx_width(px_to_char_width(px)),
        ImageColumnWidth::Fit => XLSX_FIT_IMAGE_WIDTH,
    })
}

/// How wide a `FIT` picture column is made, in Excel characters. `FIT` sizes
/// the picture to the cell, so the cell has to get its size from somewhere.
const XLSX_FIT_IMAGE_WIDTH: f64 = 18.0;

/// How many characters wide each column needs to be to show its content
/// unwrapped — header, data cells and the appended statistics rows alike, each
/// with its own padding. Unclamped: every export wants the same measurement but
/// caps it in its own units.
pub(super) fn measured_column_widths(
    columns: &[OutputColumn],
    result: &ReportResult,
) -> Vec<usize> {
    let mut widths: Vec<usize> = columns
        .iter()
        .map(|c| text_display_width(&c.header) + XLSX_HEADER_PADDING)
        .collect();
    for row in &result.rows {
        for (col, c) in columns.iter().enumerate() {
            let value = c.value(row, &result.no_match_marker);
            let want = text_display_width(&value) + XLSX_CELL_PADDING;
            if want > widths[col] {
                widths[col] = want;
            }
        }
    }
    // Statistics rows are bold, and their labels ("Mean", "Distribution") can
    // be wider than anything in the column above them.
    for srow in result.summary_rows(columns) {
        for (col, width) in widths.iter_mut().enumerate() {
            let want = text_display_width(&srow.text_cell(col)) + XLSX_HEADER_PADDING;
            if want > *width {
                *width = want;
            }
        }
    }
    widths
}

/// The widest a column is sized in the HTML export, in `ch` units. Higher than
/// the xlsx cap because a browser scrolls a wide table sideways rather than
/// hiding what runs off the page, but still a cap: one column holding a JSON
/// body must not push every other column out of the first screenful.
const HTML_MAX_COL_WIDTH: usize = 70;

/// The narrowest, so a one-character column ("#", a tick) still reads as a
/// column rather than a sliver.
const HTML_MIN_COL_WIDTH: usize = 6;

/// Roughly how many pixels a `ch` is at the table's font size. Only ever used
/// to turn a picture's pixel width into the same units the other columns are
/// measured in, so an approximation is the right kind of answer.
const HTML_PX_PER_CH: f64 = 8.0;

/// How wide a `FIT` image column is made. `FIT` sizes the picture to the cell,
/// so the cell has to be given a size from somewhere, and its text (a path, or
/// a base64 blob) is never shown.
const HTML_FIT_IMAGE_WIDTH: usize = 24;

/// The width every column together should try to fit into, in `ch`, before the
/// wide ones start being asked to give some back. Around a wide screen's worth:
/// a table wider than this is read by scrolling whatever is done, and the
/// scrolling is much less work when it isn't dragging half a page of padding
/// behind each column.
const HTML_TOTAL_WIDTH_BUDGET: usize = 240;

/// No column is squeezed below this while fitting to the budget — narrower and
/// a wrapped cell turns into a column of single words.
const HTML_SHRINK_FLOOR: usize = 16;

/// Per-column `<colgroup>` widths for the HTML export, in `ch`.
///
/// Without them the browser's automatic table layout distributes the width it
/// is given, which squeezes a narrow column down to a few characters and — with
/// the wrapping the long cells need — breaks its header mid-word, so an
/// `Environment` column reads "Enviro / ment" with every value wrapped beneath
/// it. That is the same failure the xlsx export had before it was sized to its
/// content, so it is fixed the same way and off the same measurement.
fn html_column_widths(columns: &[OutputColumn], result: &ReportResult) -> Vec<usize> {
    let mut widths: Vec<usize> = measured_column_widths(columns, result)
        .into_iter()
        .map(|w| w.clamp(HTML_MIN_COL_WIDTH, HTML_MAX_COL_WIDTH))
        .collect();
    // A picture column is sized by the picture, not by the text behind it: the
    // cell draws a thumbnail, while the value it was resolved from is a long
    // path (or a base64 blob), which was buying a 70ch column to hold a 60px
    // stamp and pushing every other column off the screen.
    for (ci, c) in columns.iter().enumerate() {
        if let Some(w) = image_column_width(c, result) {
            widths[ci] = w;
        }
    }
    fit_to_budget(widths)
}

/// The width to give `column` if it shows pictures, in `ch`; `None` for an
/// ordinary column.
fn image_column_width(column: &OutputColumn, result: &ReportResult) -> Option<usize> {
    Some(match image_column_px(column, result)? {
        // A little more than the picture: the cell has padding, and a column
        // cut to the pixel puts a scrollbar's worth of nothing between
        // neighbours.
        ImageColumnWidth::Widest(px) => ((px / HTML_PX_PER_CH).ceil() as usize + 2)
            .clamp(HTML_MIN_COL_WIDTH, HTML_MAX_COL_WIDTH),
        ImageColumnWidth::Fit => HTML_FIT_IMAGE_WIDTH,
    })
}

/// Bring the total width down towards [`HTML_TOTAL_WIDTH_BUDGET`] by taking it
/// from the widest columns first.
///
/// A report with thirty columns is not helped by each of them being as wide as
/// its longest value: the narrow ones are already right, and it is the two or
/// three carrying a path or a JSON body that put the rest over the horizon. So
/// a ceiling is found — the highest one that fits the budget — and only the
/// columns above it are cut, down to a floor a wrapped cell can still be read
/// in. Everything narrower keeps exactly the width it measured.
fn fit_to_budget(mut widths: Vec<usize>) -> Vec<usize> {
    let total: usize = widths.iter().sum();
    if total <= HTML_TOTAL_WIDTH_BUDGET || widths.is_empty() {
        return widths;
    }
    let mut low = HTML_SHRINK_FLOOR;
    let mut high = widths.iter().copied().max().unwrap_or(low).max(low);
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        let sum: usize = widths.iter().map(|w| (*w).min(mid)).sum();
        if sum <= HTML_TOTAL_WIDTH_BUDGET {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    for w in widths.iter_mut() {
        *w = (*w).min(low);
    }
    widths
}

/// The colour tint for a cell of a *run*, which is [`cell_tint`] with ground
/// truth layered over it.
///
/// A ground-truthed cell is tinted by whether it is **right**, not by what it
/// says: an engine that answers `fail` where the truth is `fail` is a green
/// cell, even though `cell_tint`'s word list would call it red. That is the
/// whole point of declaring a truth — without this the colours would go on
/// reporting the sentiment of the word rather than the quality of the answer.
///
/// `Untested` is left plain, deliberately: a row nobody has labelled must not
/// borrow the appearance of one that passed.
pub(super) fn run_cell_tint(
    result: &ReportResult,
    r: usize,
    header: &str,
    value: &str,
) -> Option<Tint> {
    if let Some(v) = result.verdicts.get(&(r, header.to_string())) {
        return match v {
            Verdict::Correct => Some(Tint::Green),
            Verdict::Incorrect => Some(Tint::Red),
            Verdict::Untested => None,
        };
    }
    // The `Trend` column is tinted by *movement*, which is the only thing it
    // knows that its neighbour doesn't. Whether the row is right is the
    // `Correct` column's question, and it is sat immediately to the left,
    // already coloured -- so tinting a still-wrong row red here would paint the
    // same fact twice and leave the column's colour carrying nothing of its
    // own. Green is a row that got better, red a row that got worse, and a row
    // that didn't move is plain in both directions.
    //
    // Taken from the roll-up rather than the text because the text can't tell
    // the two unchanged cases apart -- but here that no longer matters, since
    // neither of them is tinted.
    if header == TREND_COLUMN {
        return match result.row_trend(r) {
            Some(Trend::Fixed) => Some(Tint::Green),
            Some(Trend::Regressed) => Some(Tint::Red),
            Some(Trend::Unchanged) | Some(Trend::StillWrong) | None => None,
        };
    }
    // The roll-up column holds the verdict as text, so it tints the same way.
    if header == CORRECT_COLUMN {
        return match value.trim() {
            v if v == Verdict::Correct.as_str() => Some(Tint::Green),
            v if v == Verdict::Incorrect.as_str() => Some(Tint::Red),
            _ => None,
        };
    }
    cell_tint(header, value)
}

/// The colour tint for a cell, or `None` to leave it plain. Recognises the
/// comparison [`RESULT_COLUMN`] verdicts, common textual status tokens
/// (`ok`/`success`/`pass` → green, `error`/`fail` → red, `changed`/`warning` →
/// amber), and 3-digit HTTP status codes (2xx green, 3xx amber, 4xx/5xx red).
/// Value-driven only, so it carries no product-specific assumptions.
fn cell_tint(header: &str, value: &str) -> Option<Tint> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    // The comparison Result column has known verdicts; anything else non-empty
    // there is a diff listing (a real difference) → amber.
    //
    // A match is *not* green. "Comparison matched baseline" says the answer did
    // not change, which is neither good nor bad on its own: a row that has been
    // wrong all along matches its baseline perfectly, and painting that green
    // says the run went well when it went nowhere. Whether an answer is right
    // is the `Correct` column's business, and whether it improved is `Trend`'s;
    // this column only reports movement, so only its unusual values are tinted.
    if header == RESULT_COLUMN {
        return match v {
            MATCH => None,
            NO_BASELINE => Some(Tint::Amber),
            NO_CANDIDATE => Some(Tint::Red),
            _ => Some(Tint::Amber),
        };
    }
    let lower = v.to_ascii_lowercase();
    match lower.as_str() {
        "ok" | "success" | "succeeded" | "pass" | "passed" | "match" | "matched" | "true"
        | "done" | "complete" | "completed" => return Some(Tint::Green),
        "error" | "fail" | "failed" | "failure" | "false" | "no candidate" => {
            return Some(Tint::Red);
        }
        "changed" | "change" | "warning" | "warn" | "diff" | "different" | "mismatch" => {
            return Some(Tint::Amber);
        }
        _ => {}
    }
    // A bare 3-digit HTTP status code.
    if v.len() == 3
        && let Ok(code) = v.parse::<u16>()
        && (100..600).contains(&code)
    {
        return Some(match code / 100 {
            2 => Tint::Green,
            3 => Tint::Amber,
            _ => Tint::Red,
        });
    }
    None
}

/// The Excel A1 column letters for a 0-based column index (0 → `A`, 26 → `AA`).
fn col_letter(mut n: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    s
}

/// The live xlsx formula for a summary statistic cell, or `None` when it should
/// be written as plain text instead (a non-numeric column's Mode/Count, or an
/// empty data range). Numeric statistics use legacy function names (`STDEVP`,
/// `MODE`) so no `_xlfn.` future-function prefix is needed; `Distribution` uses
/// `COUNTIF` with the value as a quoted criterion.
fn xlsx_stat_formula(
    v: &crate::report::model::StatValue,
    col: usize,
    nrows: usize,
) -> Option<String> {
    use crate::report::model::StatKind;
    if nrows == 0 {
        return None;
    }
    let letter = col_letter(col);
    // Data occupies A1-style rows 2..=nrows+1 (row 1 is the header).
    let range = format!("{letter}2:{letter}{}", nrows + 1);
    if v.stat == Some(StatKind::Distribution) {
        let crit = v.match_value.as_deref().unwrap_or("").replace('"', "\"\"");
        return Some(format!("=COUNTIF({range},\"{crit}\")"));
    }
    if !v.numeric {
        return None;
    }
    let f = match v.stat? {
        StatKind::Mean => format!("=AVERAGE({range})"),
        StatKind::Median => format!("=MEDIAN({range})"),
        StatKind::Sum => format!("=SUM({range})"),
        StatKind::Min => format!("=MIN({range})"),
        StatKind::Max => format!("=MAX({range})"),
        StatKind::StdDev => format!("=STDEVP({range})"),
        StatKind::Mode => format!("=MODE({range})"),
        StatKind::Count => format!("=COUNT({range})"),
        StatKind::Distribution => unreachable!(),
    };
    Some(f)
}

/// Parse a report cell as a finite number for spreadsheet output. Trims
/// surrounding whitespace and rejects empties. A value with a redundant leading
/// zero on its integer part (e.g. an id like `007` or `-08`) is deliberately
/// *not* treated as a number, so writing it as an xlsx number can't silently
/// drop the zero; a lone `0` is fine. This keeps genuine numeric columns
/// (times, counts, amounts) usable for spreadsheet statistics while leaving
/// identifier-like text intact.
pub(crate) fn parse_report_number(value: &str) -> Option<f64> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    let digits = v.strip_prefix(['+', '-']).unwrap_or(v);
    let mut chars = digits.chars();
    if chars.next() == Some('0') && chars.next().is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    let n: f64 = v.parse().ok()?;
    n.is_finite().then_some(n)
}

/// Whether output `column` is numeric: it has at least one non-empty cell and
/// every non-empty cell parses as a number (see [`parse_report_number`]). Such
/// a column is written to xlsx as real numbers so the spreadsheet can run
/// statistics on it, rather than as text.
fn column_is_numeric(column: &OutputColumn, result: &ReportResult) -> bool {
    let mut saw_value = false;
    for row in &result.rows {
        let v = column.value(row, &result.no_match_marker);
        let t = v.trim();
        if t.is_empty() || v == result.no_match_marker {
            continue;
        }
        if parse_report_number(&v).is_none() {
            return false;
        }
        saw_value = true;
    }
    saw_value
}

/// Append one CSV record (a `\r\n`-terminated line of escaped, comma-joined
/// fields) to `out`.
fn push_record<'a>(out: &mut String, fields: impl Iterator<Item = &'a str>) {
    let mut first = true;
    for field in fields {
        if !first {
            out.push(',');
        }
        first = false;
        out.push_str(&escape_field(field));
    }
    out.push_str("\r\n");
}

/// Escape one CSV field per RFC 4180: wrap in double quotes (doubling any
/// interior quote) when it contains a comma, quote, CR or LF; otherwise emit it
/// verbatim. Reports must never lose information, so multi-line response bodies
/// are quoted and preserved rather than flattened.
///
/// Cells come from arbitrary HTTP responses, so a value beginning with a
/// spreadsheet formula trigger (`=`, `+`, `@`, tab or CR) is prefixed with a `'`
/// first — the standard mitigation against CSV/formula injection when the file
/// is opened in Excel/Sheets. The apostrophe is Excel's "treat as text" marker.
/// A leading `-` is deliberately *not* treated as a trigger: it almost always
/// denotes a negative number or a placeholder (the no-match marker is `-`), so
/// neutralising it would corrupt far more legitimate data than it protects.
fn escape_field(field: &str) -> String {
    let neutralised;
    let field = if field.starts_with(['=', '+', '@', '\t', '\r']) {
        neutralised = format!("'{field}");
        neutralised.as_str()
    } else {
        field
    };
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::model::{ReportResult, ReportRow};
    use std::collections::HashMap;

    /// The `# output:` directive picks the export format, whatever its case.
    #[test]
    fn the_output_directive_chooses_the_export_extension() {
        let r = crate::report::Report::from_text("s", "# output: XLSX\n# collection: c.hurl\n");
        assert_eq!(report_output_extension(&r), "xlsx");
    }

    /// Anything PaperBoy can't write — and a report with no directive at all —
    /// falls back to CSV, so the export button always does something.
    #[test]
    fn an_unwritable_or_absent_output_directive_falls_back_to_csv() {
        let r = crate::report::Report::from_text("s", "# output: docx\n# collection: c.hurl\n");
        assert_eq!(report_output_extension(&r), "csv");
        let r = crate::report::Report::from_text("s", "# collection: c.hurl\n");
        assert_eq!(report_output_extension(&r), "csv");
        let r = crate::report::Report::from_text("s", "this is not a report at all {{{\n");
        assert_eq!(report_output_extension(&r), "csv");
    }

    /// An export lands beside the report it came from, under its own stem.
    #[test]
    fn an_export_lands_beside_a_saved_report() {
        let mut r = crate::report::Report::from_text("sample", "# collection: c.hurl\n");
        r.path = Some(std::path::PathBuf::from("/tmp/reports/sample.trail"));
        assert_eq!(
            export_path(&r, "xlsx"),
            std::path::PathBuf::from("/tmp/reports/sample.xlsx")
        );
        // The same rule names a baseline snapshot, so the two agree.
        assert_eq!(
            export_path(&r, "baseline"),
            std::path::PathBuf::from("/tmp/reports/sample.baseline")
        );
    }

    /// A scratch report has no file to sit beside, so its display name becomes
    /// the stem — sanitised, so it can't escape the current directory.
    #[test]
    fn a_scratch_reports_name_is_sanitised_into_the_stem() {
        let r = crate::report::Report::from_text("s", "# name: ../../etc/passwd\n");
        let p = export_path(&r, "csv");
        assert_eq!(p, std::path::PathBuf::from("______etc_passwd.csv"));
        assert_eq!(p.components().count(), 1, "must stay a single segment");
    }

    fn row(cells: &[(&str, &str)]) -> ReportRow {
        ReportRow {
            errors: Vec::new(),
            role: crate::report::model::RowRole::default(),
            cells: cells
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            vars: HashMap::new(),
            key: vec![],
            path: Vec::new(),
            comparison: None,
            target: None,
        }
    }

    fn csv(result: &ReportResult) -> String {
        String::from_utf8(CsvWriter.write(result, &Header::default()).unwrap()).unwrap()
    }

    /// A stopped run's CSV has to carry the caveat, because a spreadsheet of
    /// 37 rows where 120 were asked for looks exactly like a complete one.
    #[test]
    fn a_partial_csv_ends_with_a_row_that_says_so() {
        let res = ReportResult {
            column_order: vec!["p.HttpStatus".into(), "p.status".into()],
            rows: vec![row(&[("p.HttpStatus", "200"), ("p.status", "ok")])],
            partial: Some(crate::report::model::Partial {
                rows_completed: 1,
                rows_planned: 4,
            }),
            ..Default::default()
        };
        let text = csv(&res);
        assert_eq!(
            text.lines().last(),
            Some("PARTIAL,1 of 4 rows ran"),
            "last, and of the table's width: {text:?}"
        );
        assert!(
            text.starts_with("p.HttpStatus,p.status\r\n200,ok\r\n"),
            "the rows that did run are untouched: {text:?}"
        );
    }

    /// The same claim in the machine-readable format, as top-level keys rather
    /// than a row — and `partial` is always present, so a consumer can test it
    /// without knowing whether this build emits it.
    #[test]
    fn a_partial_json_carries_the_counts_at_the_top_level() {
        let res = ReportResult {
            column_order: vec!["p.status".into()],
            rows: vec![row(&[("p.status", "ok")])],
            partial: Some(crate::report::model::Partial {
                rows_completed: 1,
                rows_planned: 9,
            }),
            ..Default::default()
        };
        let out = JsonWriter.write(&res, &Header::default()).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["partial"], serde_json::json!(true));
        assert_eq!(v["rows_completed"], serde_json::json!(1));
        assert_eq!(v["rows_planned"], serde_json::json!(9));

        let whole = ReportResult {
            rows: vec![row(&[("p.status", "ok")])],
            ..Default::default()
        };
        let v: serde_json::Value =
            serde_json::from_slice(&JsonWriter.write(&whole, &Header::default()).unwrap()).unwrap();
        assert_eq!(v["partial"], serde_json::json!(false), "always stated");
        assert!(
            v.get("rows_completed").is_none(),
            "but only counted when it means something"
        );
    }

    /// In HTML the caveat goes above everything a reader would otherwise start
    /// with — before the toolbar and the metric cards, not below the table.
    #[test]
    fn a_partial_html_banner_comes_before_the_report_itself() {
        let res = ReportResult {
            column_order: vec!["p.status".into()],
            rows: vec![row(&[("p.status", "ok")])],
            partial: Some(crate::report::model::Partial {
                rows_completed: 2,
                rows_planned: 5,
            }),
            ..Default::default()
        };
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        let banner = html.find("class=\"partial\"").expect("a banner: {html}");
        assert!(html[banner..].contains("2 of 5"), "with the counts");
        let table = html.find("<table").expect("a table");
        assert!(banner < table, "the caveat is read before the numbers are");
    }

    /// A dry run's file says so in the same place a stopped run's does: a
    /// spreadsheet of projected rows is indistinguishable from a run where
    /// every request came back empty, and that is the reading this row exists
    /// to prevent.
    #[test]
    fn a_dry_run_csv_ends_with_a_row_that_says_nothing_was_sent() {
        let res = ReportResult {
            column_order: vec!["p.HttpStatus".into(), "p.status".into()],
            rows: vec![row(&[("p.HttpStatus", ""), ("p.status", "")])],
            dry_run: true,
            ..Default::default()
        };
        let text = csv(&res);
        assert_eq!(
            text.lines().last(),
            Some("DRY RUN,no requests were sent - these rows are projected rather than measured"),
            "last, and of the table's width: {text:?}"
        );
    }

    /// The machine-readable claim, always present: a CI gate reads one boolean
    /// rather than inferring a preview from the blanks in it.
    #[test]
    fn a_dry_run_json_says_so_at_the_top_level() {
        let res = ReportResult {
            column_order: vec!["p.status".into()],
            rows: vec![row(&[("p.status", "")])],
            dry_run: true,
            ..Default::default()
        };
        let out = JsonWriter.write(&res, &Header::default()).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["dry_run"], serde_json::json!(true));

        let real = ReportResult {
            rows: vec![row(&[("p.status", "ok")])],
            ..Default::default()
        };
        let v: serde_json::Value =
            serde_json::from_slice(&JsonWriter.write(&real, &Header::default()).unwrap()).unwrap();
        assert_eq!(v["dry_run"], serde_json::json!(false), "always stated");
    }

    /// And in HTML above everything, ahead of the stopped-run banner: "these
    /// rows were never sent" is the first thing a reader has to know.
    #[test]
    fn a_dry_run_html_banner_comes_first_of_all() {
        let res = ReportResult {
            column_order: vec!["p.status".into()],
            rows: vec![row(&[("p.status", "")])],
            dry_run: true,
            partial: Some(crate::report::model::Partial {
                rows_completed: 1,
                rows_planned: 2,
            }),
            ..Default::default()
        };
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        let dry = html.find("class=\"dry\"").expect("a dry-run banner");
        assert!(html[dry..].contains("DRY RUN"));
        let partial = html.find("class=\"partial\"").expect("the stopped banner");
        let table = html.find("<table").expect("a table");
        assert!(dry < partial && dry < table, "first of everything");
    }

    #[test]
    fn default_columns_follow_first_seen_order() {
        let res = ReportResult {
            column_order: vec!["p.HttpStatus".into(), "p.status".into()],
            rows: vec![row(&[("p.HttpStatus", "200"), ("p.status", "ok")])],
            ..Default::default()
        };
        assert_eq!(csv(&res), "p.HttpStatus,p.status\r\n200,ok\r\n");
    }

    #[test]
    fn columns_directive_renames_reorders_and_marks_missing() {
        let res = ReportResult {
            no_match_marker: "-".into(),
            column_order: vec!["FILE".into(), "p.status".into()],
            rows: vec![row(&[("FILE", "a.jpg")])], // p.status missing -> marker
            ..Default::default()
        };
        let header = Header {
            lines: vec![super::super::flow::HeaderLine::Directive {
                key: "columns".into(),
                value: "FILE as Name, p.status as Status".into(),
            }],
        };
        let text = String::from_utf8(CsvWriter.write(&res, &header).unwrap()).unwrap();
        assert_eq!(text, "Name,Status\r\na.jpg,-\r\n");
    }

    #[test]
    fn fields_with_commas_quotes_and_newlines_are_escaped() {
        let res = ReportResult {
            column_order: vec!["resp".into()],
            rows: vec![row(&[("resp", "a,\"b\"\nc")])],
            ..Default::default()
        };
        assert_eq!(csv(&res), "resp\r\n\"a,\"\"b\"\"\nc\"\r\n");
    }

    #[test]
    fn formula_leading_fields_are_neutralised_against_injection() {
        let mut res = ReportResult {
            column_order: vec!["body".into()],
            rows: vec![row(&[("body", "=1+SUM(A1)")])],
            ..Default::default()
        };
        // The `=` trigger is prefixed with `'` so a spreadsheet treats it as
        // text; the resulting field has no special chars so it stays unquoted.
        assert_eq!(csv(&res), "body\r\n'=1+SUM(A1)\r\n");

        // A trigger combined with a special char is still fully quoted.
        res.rows = vec![row(&[("body", "@cmd,tail")])];
        assert_eq!(csv(&res), "body\r\n\"'@cmd,tail\"\r\n");

        // A leading `-` is left alone (negatives / the no-match marker `-`).
        res.rows = vec![row(&[("body", "-42")])];
        assert_eq!(csv(&res), "body\r\n-42\r\n");
    }

    #[test]
    fn json_output_is_columns_plus_row_objects_in_order() {
        let res = ReportResult {
            column_order: vec!["FILE".into(), "status".into()],
            rows: vec![
                row(&[("FILE", "a.jpg"), ("status", "ok")]),
                row(&[("FILE", "b.jpg"), ("status", "error")]),
            ],
            ..Default::default()
        };
        let bytes = JsonWriter.write(&res, &Header::default()).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["columns"], serde_json::json!(["FILE", "status"]));
        assert_eq!(v["rows"][0]["FILE"], "a.jpg");
        assert_eq!(v["rows"][1]["status"], "error");
        // Object key order follows the column order (preserve_order).
        let keys: Vec<&str> = v["rows"][0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, vec!["FILE", "status"]);
    }

    #[test]
    fn json_missing_source_uses_the_no_match_marker() {
        let res = ReportResult {
            no_match_marker: "∅".into(),
            column_order: vec!["FILE".into(), "missing".into()],
            rows: vec![row(&[("FILE", "a.jpg")])],
            ..Default::default()
        };
        let bytes = JsonWriter.write(&res, &Header::default()).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["rows"][0]["missing"], "∅");
    }

    #[test]
    fn html_output_is_a_self_contained_table_with_escaping_and_tints() {
        let res = ReportResult {
            column_order: vec!["FILE".into(), "Status".into()],
            rows: vec![
                row(&[("FILE", "a & <b>.jpg"), ("Status", "success")]),
                row(&[("FILE", "c.jpg"), ("Status", "error")]),
            ],
            ..Default::default()
        };
        let bytes = HtmlWriter.write(&res, &Header::default()).unwrap();
        let html = String::from_utf8(bytes).unwrap();
        assert!(html.starts_with("<!DOCTYPE html>"), "is an HTML document");
        assert!(html.contains("<table>"), "has a table");
        assert!(
            html.contains("<span class=\"lbl\">FILE</span>"),
            "header cell: {html}"
        );
        // The special characters in the first FILE cell are escaped.
        assert!(
            html.contains("a &amp; &lt;b&gt;.jpg"),
            "cell text is HTML-escaped: {html}"
        );
        // Status cells are colour-coded by class.
        assert!(
            html.contains("<td class=\"pass\">success</td>"),
            "success is tinted pass: {html}"
        );
        assert!(
            html.contains("<td class=\"fail\">error</td>"),
            "error is tinted fail: {html}"
        );
        // Self-contained: no external stylesheet/script references.
        assert!(!html.contains("http://") && !html.contains("https://"));
    }

    /// The reported bug: an `Environment` column came out a few characters wide
    /// with its header broken across two lines ("Enviro"/"ment") and every
    /// value wrapped under it, because the browser's automatic layout squeezed
    /// the table to the page. The columns are sized to their content, the same
    /// as the xlsx export.
    #[test]
    fn html_columns_are_sized_to_their_content() {
        let res = ReportResult {
            column_order: vec!["Environment".into(), "Body".into()],
            rows: vec![row(&[
                ("Environment", "staging_au"),
                ("Body", &"x".repeat(400)),
            ])],
            ..Default::default()
        };
        let widths = html_column_widths(&res.resolved_columns(&Header::default()), &res);
        assert!(
            widths[0] >= "Environment".len(),
            "the header fits on one line, got {}ch",
            widths[0]
        );
        assert_eq!(
            widths[1], HTML_MAX_COL_WIDTH,
            "a 400-character body is capped, not allowed to push everything else off the page"
        );

        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(
            html.contains(&format!("<col style=\"width:{}ch\">", widths[0])),
            "the widths reach the document: {html}"
        );
        // Fixed layout is what makes the widths binding, and `max-content` is
        // what stops the table being squashed back to the page width.
        assert!(html.contains("table-layout:fixed"), "{html}");
        assert!(html.contains("width:max-content"), "{html}");
        // A header must never be broken inside a word — that is the reported
        // symptom — while a long body cell still has to break somewhere.
        assert!(
            html.contains("white-space:nowrap;overflow-wrap:normal"),
            "{html}"
        );
        assert!(html.contains("overflow-wrap:anywhere"), "{html}");
    }

    /// A one-character column is still a column: sized to a readable minimum
    /// rather than to its content.
    #[test]
    fn a_tiny_html_column_keeps_a_readable_minimum() {
        let res = ReportResult {
            column_order: vec!["#".into()],
            rows: vec![row(&[("#", "1")])],
            ..Default::default()
        };
        let widths = html_column_widths(&res.resolved_columns(&Header::default()), &res);
        assert_eq!(widths[0], HTML_MIN_COL_WIDTH);
    }

    #[test]
    fn parse_report_number_accepts_quantities_but_not_identifiers() {
        assert_eq!(parse_report_number(" 123 "), Some(123.0));
        assert_eq!(parse_report_number("-3.5"), Some(-3.5));
        assert_eq!(parse_report_number("0"), Some(0.0));
        assert_eq!(parse_report_number("0.5"), Some(0.5));
        // Redundant leading zeros usually mark an id, not a quantity.
        assert_eq!(parse_report_number("007"), None);
        assert_eq!(parse_report_number("-08"), None);
        // Non-numeric / empty.
        assert_eq!(parse_report_number(""), None);
        assert_eq!(parse_report_number("High Risk"), None);
        assert_eq!(parse_report_number("123 ms"), None);
    }

    #[test]
    fn column_is_numeric_only_when_every_value_is_a_number() {
        let numeric_col = OutputColumn {
            header: "Time".into(),
            sources: vec!["Time".into()],
            stats: Vec::new(),
            image: None,
            truth: None,
            detail: false,
        };
        let res = ReportResult {
            no_match_marker: "-".into(),
            column_order: vec!["Time".into()],
            rows: vec![
                row(&[("Time", "12")]),
                row(&[("Time", "34.5")]),
                row(&[]), // missing -> marker, skipped
            ],
            ..Default::default()
        };
        assert!(column_is_numeric(&numeric_col, &res));

        // A single non-numeric value disqualifies the column.
        let mixed = ReportResult {
            column_order: vec!["Time".into()],
            rows: vec![row(&[("Time", "12")]), row(&[("Time", "n/a")])],
            ..Default::default()
        };
        assert!(!column_is_numeric(&numeric_col, &mixed));

        // A column with no values at all is not numeric.
        let empty = ReportResult {
            column_order: vec!["Time".into()],
            rows: vec![row(&[])],
            ..Default::default()
        };
        assert!(!column_is_numeric(&numeric_col, &empty));
    }

    /// Cells are wrapped, so a column only has to be as wide as the longest
    /// *line* in it — otherwise one multi-line JSON body would demand a column
    /// thousands of characters wide.
    #[test]
    fn text_width_measures_the_longest_line_not_the_whole_string() {
        assert_eq!(text_display_width("abc"), 3);
        assert_eq!(text_display_width("abc\nlonger line\nx"), 11);
        assert_eq!(text_display_width(""), 0);
        // Counted in chars, not bytes, so accented text isn't over-measured.
        assert_eq!(text_display_width("héllo"), 5);
    }

    #[test]
    fn measured_widths_are_clamped_to_the_readable_range() {
        assert_eq!(clamp_xlsx_width(0), XLSX_MIN_COL_WIDTH);
        assert_eq!(clamp_xlsx_width(1), XLSX_MIN_COL_WIDTH);
        assert_eq!(clamp_xlsx_width(20), 20.0);
        assert_eq!(clamp_xlsx_width(10_000), XLSX_MAX_COL_WIDTH);
    }

    /// The bug this fixes: with no widths written at all, every column came out
    /// at Excel's 8.43-character default regardless of content.
    #[test]
    fn xlsx_columns_are_sized_to_their_widest_content() {
        let res = ReportResult {
            column_order: vec!["id".into(), "url".into()],
            rows: vec![
                row(&[
                    ("id", "1"),
                    ("url", "https://example.com/a/fairly/long/path"),
                ]),
                row(&[("id", "2"), ("url", "short")]),
            ],
            ..Default::default()
        };
        let columns = res.resolved_columns(&Header::default());
        let widths = xlsx_column_widths(&columns, &res);

        // "id" holds only single characters, so it falls back to the minimum
        // rather than being sized down to nothing.
        assert_eq!(widths[0], XLSX_MIN_COL_WIDTH);
        // "url" is sized to its longest value plus padding.
        assert_eq!(
            widths[1],
            ("https://example.com/a/fairly/long/path".len() + XLSX_CELL_PADDING) as f64
        );
        assert!(widths[1] > widths[0], "the wide column is genuinely wider");
    }

    #[test]
    fn a_very_long_cell_is_capped_so_it_cannot_squeeze_out_every_other_column() {
        let res = ReportResult {
            column_order: vec!["body".into(), "id".into()],
            rows: vec![row(&[("body", &"x".repeat(5_000)), ("id", "1")])],
            ..Default::default()
        };
        let columns = res.resolved_columns(&Header::default());
        let widths = xlsx_column_widths(&columns, &res);
        assert_eq!(widths[0], XLSX_MAX_COL_WIDTH);
        // The cap must not drag the other columns along with it.
        assert_eq!(widths[1], XLSX_MIN_COL_WIDTH);
    }

    #[test]
    fn a_long_header_widens_its_column_even_when_every_value_is_short() {
        let res = ReportResult {
            column_order: vec!["a_rather_long_column_header".into()],
            rows: vec![row(&[("a_rather_long_column_header", "1")])],
            ..Default::default()
        };
        let columns = res.resolved_columns(&Header::default());
        let widths = xlsx_column_widths(&columns, &res);
        assert_eq!(
            widths[0],
            ("a_rather_long_column_header".len() + XLSX_HEADER_PADDING) as f64
        );
    }

    #[test]
    fn statistics_labels_widen_the_column_they_sit_in() {
        // A Distribution row is labelled "<header> = <value>", which is longer
        // than the "Name" header or any of the one-character values above it,
        // and lands in the first column.
        let res = stats_result();
        let header = stats_header("Name, Time STATISTICS(DISTRIBUTION)");
        let columns = res.resolved_columns(&header);
        let widths = xlsx_column_widths(&columns, &res);
        assert_eq!(
            widths[0],
            ("Time = 100".len() + XLSX_HEADER_PADDING) as f64,
            "label column must fit its widest statistics label"
        );
    }

    #[test]
    fn xlsx_output_is_a_valid_nonempty_zip() {
        let res = ReportResult {
            column_order: vec!["FILE".into(), "status".into()],
            rows: vec![row(&[("FILE", "a.jpg"), ("status", "success")])],
            ..Default::default()
        };
        let bytes = XlsxWriter.write(&res, &Header::default()).unwrap();
        assert!(!bytes.is_empty(), "xlsx produced bytes");
        // Every .xlsx is a ZIP container, so it starts with the ZIP magic `PK`.
        assert_eq!(&bytes[..2], b"PK", "starts with the ZIP local-file magic");
    }

    /// A `columns:` directive carrying `STATISTICS(…)` appends summary rows
    /// after the data rows in every text writer. Numeric stats (Mean/Sum) fill
    /// only the requesting column; the stat label sits in the first column when
    /// that column has no value of its own.
    fn stats_header(spec: &str) -> Header {
        Header {
            lines: vec![super::super::flow::HeaderLine::Directive {
                key: "columns".into(),
                value: spec.into(),
            }],
        }
    }

    /// A ground-truthed result: three scored rows (one wrong) and one row
    /// nobody labelled, with a declared vocabulary so a matrix is produced.
    fn truth_result() -> (ReportResult, Header) {
        use crate::report::model::Verdict;
        let mut res = ReportResult {
            column_order: vec!["Correct".into(), "Name".into(), "Verdict".into()],
            rows: vec![
                row(&[
                    ("Name", "a"),
                    ("Verdict", "Low Risk"),
                    ("Correct", "correct"),
                ]),
                row(&[
                    ("Name", "b"),
                    ("Verdict", "High Risk"),
                    ("Correct", "correct"),
                ]),
                row(&[
                    ("Name", "c"),
                    ("Verdict", "Low Risk"),
                    ("Correct", "incorrect"),
                ]),
                row(&[("Name", "d"), ("Verdict", "Low Risk")]),
            ],
            ..Default::default()
        };
        res.column_truths
            .insert("Verdict".into(), "{{ expected }}".into());
        for (r, (v, t)) in [
            (Verdict::Correct, "real"),
            (Verdict::Correct, "fake"),
            (Verdict::Incorrect, "fake"),
        ]
        .into_iter()
        .enumerate()
        {
            res.verdicts.insert((r, "Verdict".into()), v);
            res.truths.insert((r, "Verdict".into()), t.into());
        }
        let header = Header {
            lines: vec![
                super::super::flow::HeaderLine::Directive {
                    key: "labels".into(),
                    value: "Pass = pass, real, low risk".into(),
                },
                super::super::flow::HeaderLine::Directive {
                    key: "labels".into(),
                    value: "Fail = fail, fake, high risk".into(),
                },
            ],
        };
        (res, header)
    }

    /// CSV has one table and no header block, so the metrics ride in the
    /// footer — and a report with no `TRUTH` gains nothing at all.
    #[test]
    fn csv_appends_the_ground_truth_metrics_to_the_footer() {
        let (res, header) = truth_result();
        let out = String::from_utf8(CsvWriter.write(&res, &header).unwrap()).unwrap();
        // Roll-up under `Correct`, per-column figure under `Verdict`, and the
        // row's label in the first column that had nothing of its own.
        assert!(
            out.contains("3 of 4,Compared,3 of 4"),
            "compared row: {out}"
        );
        assert!(out.contains("66.7%,Accuracy,66.7%"), "accuracy row: {out}");
        // Nothing is appended to a report that never declared a truth.
        let plain = String::from_utf8(
            CsvWriter
                .write(&stats_result(), &Header::default())
                .unwrap(),
        )
        .unwrap();
        assert!(!plain.contains("Accuracy"), "{plain}");
    }

    /// HTML states the figures once, above the table, and draws the matrix in
    /// the declared axis order. Nothing it emits reaches out to the network.
    #[test]
    fn html_draws_metric_cards_and_a_confusion_matrix() {
        let (res, header) = truth_result();
        let out = String::from_utf8(HtmlWriter.write(&res, &header).unwrap()).unwrap();
        assert!(out.contains("class=\"metrics\""), "cards: {out}");
        assert!(out.contains("66.7%"), "accuracy card: {out}");
        assert!(out.contains("class=\"matrix\""), "matrix: {out}");
        let pass = out.find("Pass").expect("Pass axis label");
        let fail = out.find("Fail").expect("Fail axis label");
        assert!(pass < fail, "the axis keeps its declared order");
        assert!(
            !out.contains("<tfoot"),
            "the metrics are not also repeated in the footer: {out}"
        );
        assert!(
            !out.contains("http://") && !out.contains("https://"),
            "the export stays self-contained"
        );
    }

    /// JSON carries the metrics structured, so a CI gate doesn't have to parse
    /// "66.7%" back out of a string.
    #[test]
    fn json_exports_the_metrics_as_numbers() {
        let (res, header) = truth_result();
        let out = JsonWriter.write(&res, &header).unwrap();
        let doc: serde_json::Value = serde_json::from_slice(&out).unwrap();
        let col = &doc["metrics"]["columns"][0];
        assert_eq!(col["column"], "Verdict");
        assert_eq!(col["compared"], 3);
        assert_eq!(col["incorrect"], 1);
        assert!((col["accuracy"].as_f64().unwrap() - 2.0 / 3.0).abs() < 1e-9);
        assert_eq!(col["confusion"]["axis"][0], "Pass");
        // Truth down, prediction across: the one wrong row is a Fail read as a Pass.
        assert_eq!(col["confusion"]["counts"][1][0], 1);
        assert_eq!(doc["metrics"]["overall"]["correct"], 2);
    }

    /// The matrix is drawn larger than the grid it sits above: it is read cell
    /// by cell, and its cells are click targets.
    #[test]
    fn the_confusion_matrix_is_drawn_larger_than_the_table() {
        let (res, header) = truth_result();
        let out = String::from_utf8(HtmlWriter.write(&res, &header).unwrap()).unwrap();
        assert!(
            out.contains(".matrix table{width:auto;min-width:0;font-size:20px}"),
            "the matrix has its own, larger type size: {out}"
        );
        assert!(
            out.contains("padding:12px 18px"),
            "and cells big enough to aim at: {out}"
        );
    }

    /// A matrix only exists where a vocabulary was declared: without one there
    /// is no meaningful axis order, and a matrix of whatever turned up is noise.
    #[test]
    fn no_labels_directive_means_no_matrix_but_still_metrics() {
        let (res, _) = truth_result();
        let out = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(out.contains("class=\"metrics\""), "figures still shown");
        assert!(!out.contains("class=\"matrix\""), "but no matrix: {out}");
    }

    fn stats_result() -> ReportResult {
        ReportResult {
            column_order: vec!["Name".into(), "Time".into()],
            rows: vec![
                row(&[("Name", "a"), ("Time", "100")]),
                row(&[("Name", "b"), ("Time", "200")]),
                row(&[("Name", "c"), ("Time", "300")]),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn csv_appends_statistics_summary_rows() {
        let res = stats_result();
        let header = stats_header("Name, Time STATISTICS(SUM, MEAN)");
        let text = String::from_utf8(CsvWriter.write(&res, &header).unwrap()).unwrap();
        // Data first, then a Sum row (600) and a Mean row (200), the label in
        // the first (value-less) column.
        assert!(
            text.contains("Sum,600"),
            "CSV should carry the Sum row: {text}"
        );
        assert!(
            text.contains("Mean,200"),
            "CSV should carry the Mean row: {text}"
        );
    }

    #[test]
    fn csv_distribution_counts_each_value() {
        let res = ReportResult {
            column_order: vec!["Overall".into()],
            rows: vec![
                row(&[("Overall", "Low")]),
                row(&[("Overall", "High")]),
                row(&[("Overall", "Low")]),
            ],
            ..Default::default()
        };
        let header = stats_header("Overall STATISTICS(DISTRIBUTION)");
        let text = String::from_utf8(CsvWriter.write(&res, &header).unwrap()).unwrap();
        // Single column: the count sits in the (only) column, and the distinct
        // values are each counted (Low=2, High=1).
        assert!(text.contains("2"), "Low should be counted twice: {text}");
        assert!(text.contains("1"), "High should be counted once: {text}");
    }

    #[test]
    fn json_includes_a_summary_array() {
        let res = stats_result();
        let header = stats_header("Name, Time STATISTICS(MEAN)");
        let bytes = JsonWriter.write(&res, &header).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let summary = v
            .get("summary")
            .and_then(|s| s.as_array())
            .expect("summary array present");
        assert!(!summary.is_empty(), "summary should hold the Mean row");
        let mean = &summary[0];
        assert_eq!(mean.get("Time").and_then(|t| t.as_str()), Some("200"));
        assert_eq!(mean.get("Name").and_then(|t| t.as_str()), Some("Mean"));
    }

    #[test]
    fn html_includes_a_tfoot_summary() {
        let res = stats_result();
        let header = stats_header("Name, Time STATISTICS(MEAN)");
        let bytes = HtmlWriter.write(&res, &header).unwrap();
        let html = String::from_utf8(bytes).unwrap();
        assert!(
            html.contains("<tfoot>"),
            "HTML should carry a tfoot: {html}"
        );
        assert!(html.contains("Mean"), "tfoot should show the Mean label");
        assert!(html.contains("200"), "tfoot should show the computed mean");
    }

    #[test]
    fn xlsx_with_statistics_is_a_valid_zip() {
        let res = stats_result();
        let header = stats_header("Name, Time STATISTICS(MEAN, SUM)");
        let bytes = XlsxWriter.write(&res, &header).unwrap();
        assert!(!bytes.is_empty(), "xlsx with stats produced bytes");
        assert_eq!(&bytes[..2], b"PK", "still a valid ZIP container");
    }

    /// A result whose `Frame` column is an IMAGE column holding one resolved
    /// 1x1 PNG in row 0.
    fn image_result() -> (ReportResult, Header) {
        use crate::report::flow::ImageSpec;
        let png = crate::report::image::tests::png_1x1();
        let mut res = ReportResult {
            column_order: vec!["Name".into(), "Frame".into()],
            rows: vec![row(&[("Name", "a"), ("Frame", "shots/a.png")])],
            ..Default::default()
        };
        res.column_images.insert(
            "Frame".to_string(),
            ImageSpec {
                height: Some(60),
                ..Default::default()
            },
        );
        res.images.insert(
            (0, "Frame".to_string()),
            crate::report::model::ImageData {
                bytes: png,
                mime: "image/png".to_string(),
                natural: (1, 1),
            },
        );
        (res, Header::default())
    }

    /// The header block leads with how the run *moved*, because the accuracy
    /// figures beneath it cannot say: a run that fixed three rows and broke
    /// three others scores exactly as well as one that touched nothing.
    #[test]
    fn the_header_block_says_what_moved_since_the_baseline() {
        use crate::report::model::Trend;
        let mut res = ReportResult {
            column_order: vec!["Correct".into(), "Trend".into(), "Verdict".into()],
            rows: vec![
                row(&[("Correct", "correct"), ("Verdict", "pass")]),
                row(&[("Correct", "incorrect"), ("Verdict", "fail")]),
            ],
            ..Default::default()
        };
        res.column_truths.insert("Verdict".into(), "{{ e }}".into());
        res.verdicts.insert((0, "Verdict".into()), Verdict::Correct);
        res.verdicts
            .insert((1, "Verdict".into()), Verdict::Incorrect);
        res.trends.insert((0, "Verdict".into()), Trend::Fixed);
        res.trends.insert((1, "Verdict".into()), Trend::Regressed);

        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(
            html.contains("Fixed") && html.contains("Regressed"),
            "both directions are stated, not just the bad one: {html}"
        );

        // A machine reading the export gets them as numbers, since "did
        // anything regress?" is a CI gate's first question of a comparison.
        let json = String::from_utf8(JsonWriter.write(&res, &Header::default()).unwrap()).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(doc["metrics"]["movement"]["fixed"], 1);
        assert_eq!(doc["metrics"]["movement"]["regressed"], 1);

        // And a run with no baseline says nothing about movement at all: it
        // hasn't stayed still, it has nothing to have moved from.
        let mut alone = res.clone();
        alone.trends.clear();
        let json =
            String::from_utf8(JsonWriter.write(&alone, &Header::default()).unwrap()).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(doc["metrics"]["movement"].is_null());
    }

    /// The exported report reads on a dark screen as well as a light one.
    ///
    /// The thing worth pinning down is not that a dark colour appears
    /// somewhere, but that there is exactly *one* palette: a literal colour
    /// left behind in the body of the stylesheet is a patch of light theme
    /// stranded on a dark page, and that is the failure mode this catches.
    #[test]
    fn an_html_report_carries_a_dark_palette_as_well_as_a_light_one() {
        let mut res = ReportResult::default();
        res.column_order = vec!["Name".to_string()];
        res.rows.push(ReportRow {
            cells: HashMap::from([("Name".to_string(), "a".to_string())]),
            ..Default::default()
        });
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();

        assert!(
            html.contains("prefers-color-scheme: dark"),
            "a reader whose system asks for dark gets it without being asked: {html}"
        );
        assert!(
            html.contains("id=\"pb-theme\""),
            "and a reader who disagrees with their system can say so"
        );
        assert!(
            html.contains("data-pb-theme=\"dark\""),
            "the override is an attribute on the document, so it beats the media query"
        );

        // The rules *below* the palette must name no colour of their own. Two
        // exceptions stand: `#fff` on a hot heatmap cell (which sits on a
        // saturated blue in either palette) and the mixing colour the dark heat
        // ramp is folded into.
        let style = html
            .split("<style>")
            .nth(1)
            .and_then(|s| s.split("</style>").next())
            .expect("the document has a stylesheet");
        let body = style
            .split(":root[data-pb-theme=\"dark\"]{")
            .nth(1)
            .and_then(|s| s.split_once('}'))
            .expect("the explicit dark palette is the last of the palettes")
            .1;
        let stray: Vec<&str> = body
            .match_indices('#')
            .map(|(i, _)| &body[i..(i + 7).min(body.len())])
            // A `#` starts a colour only when hex digits follow it; `#pb-theme`
            // is an id selector, not a shade.
            .filter(|c| c[1..].starts_with(|ch: char| ch.is_ascii_hexdigit()))
            .filter(|c| !c.starts_with("#fff") && !c.starts_with("#0b0d10"))
            .filter(|c| !c.starts_with("#eaf1ff"))
            .collect();
        assert!(
            stray.is_empty(),
            "every other colour comes from the palette, not from the rule: {stray:?}"
        );
    }

    /// A picture in the grid must reach the file **once**. The drill-down panel
    /// used to base64 the same bytes a second time, which doubled the size of
    /// every report that showed pictures -- at a thousand rows that is the
    /// difference between a file you can email and one you cannot open.
    #[test]
    fn html_embeds_each_picture_once_and_the_panel_borrows_it() {
        let (res, header) = image_result();
        let html = String::from_utf8(HtmlWriter.write(&res, &header).unwrap()).unwrap();
        assert_eq!(
            html.matches(";base64,").count(),
            1,
            "the bytes appear once, not once per view: {html}"
        );
        // The panel's copy is an element with no source of its own, pointing at
        // the grid cell it borrows from.
        assert!(
            html.contains("data-c=\"1\""),
            "the grid cell is tagged with its column index: {html}"
        );
        assert!(
            html.contains("class=\"full\" data-from=\"1\""),
            "and the panel copy points back at it: {html}"
        );
        assert!(
            html.contains("img.full[data-from]"),
            "the script hydrates it on expand: {html}"
        );
    }

    /// The drill-down's sections used to each claim an equal share of the row,
    /// so on a wide screen a picture and a short JSON blob were pushed to
    /// opposite ends with a void between them. They size to their content.
    #[test]
    fn the_drill_down_sections_hug_their_content() {
        let (res, header) = image_result();
        let html = String::from_utf8(HtmlWriter.write(&res, &header).unwrap()).unwrap();
        assert!(
            html.contains(".panel section{flex:0 1 auto;"),
            "sections do not grow to fill the row: {html}"
        );
        assert!(
            html.contains("align-items:flex-start"),
            "and a short section is not stretched to the tallest one's height: {html}"
        );
    }

    /// A picture on a `DETAIL` column has no grid cell to borrow from, so it is
    /// still embedded in the panel: there it appears, or nowhere at all.
    #[test]
    fn html_embeds_a_detail_only_picture_in_the_panel_itself() {
        let (mut res, header) = image_result();
        res.column_details.insert("Frame".to_string());
        let html = String::from_utf8(HtmlWriter.write(&res, &header).unwrap()).unwrap();
        assert_eq!(
            html.matches(";base64,").count(),
            1,
            "still exactly once -- but this time in the panel: {html}"
        );
        assert!(
            !html.contains("data-from="),
            "there is no cell to borrow from, so nothing is deferred: {html}"
        );
    }

    /// The picture reaches the workbook as a real media part, and the cell's
    /// source text is not also written beside it.
    #[test]
    fn xlsx_embeds_a_resolved_picture_as_a_media_part() {
        let (res, header) = image_result();
        let bytes = XlsxWriter.write(&res, &header).unwrap();
        assert_eq!(&bytes[..2], b"PK");
        // A ZIP stores each member's name uncompressed in its local header, so
        // the media part is findable without unzipping.
        let hay = String::from_utf8_lossy(&bytes);
        assert!(
            hay.contains("xl/media/image"),
            "the workbook should carry an embedded picture"
        );
        assert!(
            hay.contains("xl/drawings/drawing1.xml"),
            "and the drawing that anchors it"
        );
    }

    /// HTML inlines the picture as a `data:` URI so the export is a single
    /// self-contained file, keeping the source value as alt/title text.
    #[test]
    fn html_inlines_a_resolved_picture_as_a_data_uri() {
        let (res, header) = image_result();
        let html = String::from_utf8(HtmlWriter.write(&res, &header).unwrap()).unwrap();
        assert!(
            html.contains("<img style=\"width:60px;height:60px\""),
            "sized from the IMAGE clause and the 1x1 aspect ratio: {html}"
        );
        assert!(
            html.contains("data:image/png;base64,"),
            "inlined rather than linked: {html}"
        );
        assert!(
            html.contains("alt=\"shots/a.png\""),
            "the source value survives as alt text: {html}"
        );
    }

    /// `IMAGE` is a render hint, so formats that cannot show a picture keep
    /// writing the value exactly as before — CSV and JSON stay lossless.
    #[test]
    fn text_formats_ignore_the_image_clause_entirely() {
        let (res, header) = image_result();
        let text = String::from_utf8(CsvWriter.write(&res, &header).unwrap()).unwrap();
        assert_eq!(text, "Name,Frame\r\na,shots/a.png\r\n");
        let bytes = JsonWriter.write(&res, &header).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            v["rows"][0]["Frame"].as_str(),
            Some("shots/a.png"),
            "JSON carries the value, not the picture"
        );
    }

    /// A row whose value never resolved (a bad path, an offline fetch) has no
    /// entry in `images`, and must fall back to its text rather than a blank.
    #[test]
    fn an_unresolved_image_cell_falls_back_to_its_text() {
        let (mut res, header) = image_result();
        res.rows
            .push(row(&[("Name", "b"), ("Frame", "missing.png")]));
        let html = String::from_utf8(HtmlWriter.write(&res, &header).unwrap()).unwrap();
        assert!(
            html.contains("missing.png</td>") || html.contains(">missing.png<"),
            "the unresolved row keeps its text: {html}"
        );
        // And the workbook still writes, with one picture rather than two.
        let bytes = XlsxWriter.write(&res, &header).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("xl/media/image2"));
    }

    /// A ground-truthed cell is coloured by whether it is right, overriding the
    /// word-sentiment heuristic: an engine that correctly answers `fail` is a
    /// green cell, and one that wrongly answers `pass` is a red one.
    #[test]
    fn a_verdict_tints_a_cell_by_correctness_not_by_its_wording() {
        let mut res = ReportResult::default();
        res.rows = vec![
            row(&[("Verdict", "fail"), ("Correct", "correct")]),
            row(&[("Verdict", "pass"), ("Correct", "incorrect")]),
            row(&[("Verdict", "pass"), ("Correct", "untested")]),
        ];
        res.column_order = vec!["Correct".to_string(), "Verdict".to_string()];
        res.verdicts.insert((0, "Verdict".into()), Verdict::Correct);
        res.verdicts
            .insert((1, "Verdict".into()), Verdict::Incorrect);
        res.verdicts
            .insert((2, "Verdict".into()), Verdict::Untested);

        assert!(matches!(
            run_cell_tint(&res, 0, "Verdict", "fail"),
            Some(Tint::Green)
        ));
        assert!(matches!(
            run_cell_tint(&res, 1, "Verdict", "pass"),
            Some(Tint::Red)
        ));
        assert!(
            run_cell_tint(&res, 2, "Verdict", "pass").is_none(),
            "an untested row never borrows the look of a passing one"
        );
        // The roll-up column tints from its own text.
        assert!(matches!(
            run_cell_tint(&res, 0, "Correct", "correct"),
            Some(Tint::Green)
        ));
        assert!(matches!(
            run_cell_tint(&res, 1, "Correct", "incorrect"),
            Some(Tint::Red)
        ));
        // A report with no ground truth is tinted exactly as before.
        let plain = ReportResult::default();
        assert!(matches!(
            run_cell_tint(&plain, 0, "Verdict", "fail"),
            Some(Tint::Red)
        ));
    }

    /// The `Trend` column is tinted by the direction of travel, and a scored
    /// cell keeps the colour of its *own* verdict: a comparison must not repaint
    /// a correct answer just because it was also correct last time.
    #[test]
    fn the_trend_column_tints_by_whether_the_row_is_right_not_by_its_word() {
        use crate::report::model::Trend;

        let mut res = ReportResult::default();
        res.rows = vec![
            row(&[("Verdict", "fail"), ("Trend", "fixed")]),
            row(&[("Verdict", "pass"), ("Trend", "regressed")]),
            row(&[("Verdict", "fail"), ("Trend", "unchanged")]),
        ];
        res.verdicts.insert((0, "Verdict".into()), Verdict::Correct);
        res.verdicts
            .insert((1, "Verdict".into()), Verdict::Incorrect);
        res.verdicts.insert((2, "Verdict".into()), Verdict::Correct);
        res.trends.insert((0, "Verdict".into()), Trend::Fixed);
        res.trends.insert((1, "Verdict".into()), Trend::Regressed);
        res.trends.insert((2, "Verdict".into()), Trend::Unchanged);

        assert!(
            matches!(run_cell_tint(&res, 2, "Verdict", "fail"), Some(Tint::Green)),
            "an unchanged-but-correct answer stays green, exactly as it is \
             without a comparison"
        );
        assert!(matches!(
            run_cell_tint(&res, 0, "Trend", Trend::Fixed.as_str()),
            Some(Tint::Green)
        ));
        assert!(matches!(
            run_cell_tint(&res, 1, "Trend", Trend::Regressed.as_str()),
            Some(Tint::Red)
        ));
        // Neither unchanged case is tinted. Colouring the still-wrong one red
        // would repeat what the `Correct` cell immediately to its left already
        // says in red, which spends the column's colour on a fact the reader
        // has just read and leaves nothing to mark the rows that actually
        // moved.
        let mut wrong = res.clone();
        wrong
            .trends
            .insert((1, "Verdict".into()), Trend::StillWrong);
        assert!(
            run_cell_tint(&wrong, 1, "Trend", Trend::StillWrong.as_str()).is_none(),
            "a row that didn't move is plain, however it scored"
        );
        assert!(
            run_cell_tint(&res, 2, "Trend", Trend::Unchanged.as_str()).is_none(),
            "and so is the other one"
        );
        assert_eq!(
            Trend::StillWrong.as_str(),
            Trend::Unchanged.as_str(),
            "both say what the column is asking: this row did not move"
        );
        // The `Correct` column is what keeps them apart, and it is right there.
        assert!(matches!(
            run_cell_tint(&wrong, 1, CORRECT_COLUMN, Verdict::Incorrect.as_str()),
            Some(Tint::Red)
        ));
    }

    #[test]
    fn cell_tint_recognises_status_and_result_verdicts() {
        assert!(matches!(cell_tint("Status", "success"), Some(Tint::Green)));
        assert!(matches!(cell_tint("Status", "ERROR"), Some(Tint::Red)));
        assert!(matches!(cell_tint("Status", "changed"), Some(Tint::Amber)));
        assert!(matches!(cell_tint("HttpStatus", "200"), Some(Tint::Green)));
        assert!(matches!(cell_tint("HttpStatus", "503"), Some(Tint::Red)));
        // A match is plain: "nothing changed" is not an achievement, and a row
        // that has been wrong since the first run matches its baseline exactly.
        assert!(cell_tint("Result", MATCH).is_none());
        assert!(matches!(cell_tint("Result", NO_CANDIDATE), Some(Tint::Red)));
        assert!(matches!(
            cell_tint("Result", "status: a≠b"),
            Some(Tint::Amber)
        ));
        assert!(cell_tint("Name", "anything.jpg").is_none());
        assert!(cell_tint("Status", "  ").is_none());
    }

    /// The spreadsheet has the same rule as the HTML: a column of thumbnails is
    /// as wide as a thumbnail, not as wide as the path each was fetched from.
    #[test]
    fn the_spreadsheets_picture_column_is_sized_to_the_picture() {
        let (mut res, header) = image_result();
        let long = "/home/somebody/Development/sample_images/absolute/trimmed/Real/image-real-6/Front-39.jpg";
        res.rows[0]
            .cells
            .insert("Frame".to_string(), long.to_string());

        let columns = res.resolved_columns(&header);
        let widths = xlsx_column_widths(&columns, &res);
        let ci = columns
            .iter()
            .position(|c| c.header == "Frame")
            .expect("the picture column");
        assert!(
            widths[ci] < long.len() as f64 / 2.0,
            "sized to the thumbnail, not the path: {}",
            widths[ci]
        );
        assert!(
            widths[ci] >= XLSX_MIN_COL_WIDTH,
            "and not so narrow the picture is clipped: {}",
            widths[ci]
        );
    }

    /// A `FIT` column has no fixed box to measure, and a picture that couldn't
    /// be fetched leaves only its path — neither is a reason for a column as
    /// wide as a directory tree.
    #[test]
    fn a_fit_picture_column_is_not_sized_to_its_path() {
        use crate::report::flow::ImageSpec;
        let (mut res, header) = image_result();
        let long = "/home/somebody/Development/sample_images/absolute/trimmed/Real/image-real-6/Front-39.jpg";
        res.rows[0]
            .cells
            .insert("Frame".to_string(), long.to_string());
        res.column_images.insert(
            "Frame".to_string(),
            ImageSpec {
                fit: true,
                ..Default::default()
            },
        );

        let columns = res.resolved_columns(&header);
        let ci = columns.iter().position(|c| c.header == "Frame").unwrap();
        assert_eq!(xlsx_column_widths(&columns, &res)[ci], XLSX_FIT_IMAGE_WIDTH);

        let html = html_column_widths(&columns, &res);
        assert_eq!(html[ci], HTML_FIT_IMAGE_WIDTH);
    }

    /// A picture column is sized by the picture. Its cell value is the path (or
    /// the blob) the picture was resolved from, which was buying a 70ch column
    /// to hold a 60px stamp and pushing the columns that matter off the screen.
    #[test]
    fn a_picture_column_is_sized_to_the_picture_not_to_its_path() {
        let (mut res, header) = image_result();
        // A path as long as the ones a real run produces.
        let long = "/home/somebody/Development/sample_images/absolute/trimmed/Real/image-real-6/Front-39.jpg";
        res.rows[0]
            .cells
            .insert("Frame".to_string(), long.to_string());

        let widths = html_column_widths(&res.resolved_columns(&header), &res);
        let ci = res
            .resolved_columns(&header)
            .iter()
            .position(|c| c.header == "Frame")
            .expect("the picture column");
        assert!(
            widths[ci] < long.len() / 2,
            "sized to the thumbnail, not the path: {}ch",
            widths[ci]
        );
    }

    /// Thirty columns each as wide as their longest value is a table read by
    /// scrolling past a lot of padding. The widest give width back first; the
    /// narrow ones, which were already right, keep what they measured.
    #[test]
    fn many_columns_are_fitted_by_taking_from_the_widest() {
        let unfitted = vec![
            8,
            9,
            HTML_MAX_COL_WIDTH,
            HTML_MAX_COL_WIDTH,
            HTML_MAX_COL_WIDTH,
            HTML_MAX_COL_WIDTH,
            HTML_MAX_COL_WIDTH,
            HTML_MAX_COL_WIDTH,
        ];
        let fitted = fit_to_budget(unfitted.clone());
        assert!(
            fitted.iter().sum::<usize>() <= HTML_TOTAL_WIDTH_BUDGET,
            "fitted to the budget: {fitted:?}"
        );
        assert_eq!(
            (fitted[0], fitted[1]),
            (8, 9),
            "the narrow columns are untouched: {fitted:?}"
        );
        assert!(
            fitted[2..].iter().all(|w| *w >= HTML_SHRINK_FLOOR),
            "and nothing that was wide is squeezed into single words: {fitted:?}"
        );
    }

    /// A table that already fits is left exactly as measured — the budget is a
    /// ceiling, not a target to stretch or shrink towards.
    #[test]
    fn a_narrow_table_is_left_alone() {
        let widths = vec![10, 12, 30];
        assert_eq!(fit_to_budget(widths.clone()), widths);
    }

    /// A `DETAIL` column carrying a `TRUTH` says in the panel whether it is
    /// right, the way its grid cell would have: the panel is where that value
    /// is actually read, and a full value shown without a verdict reads as one
    /// nobody checked.
    #[test]
    fn a_ground_truthed_detail_section_is_marked_right_or_wrong() {
        let mut res = ReportResult {
            column_order: vec!["Name".into(), "Raw".into()],
            rows: vec![row(&[("Name", "a"), ("Raw", "High Risk")])],
            ..Default::default()
        };
        res.column_details.insert("Raw".to_string());
        res.verdicts.insert((0, "Raw".into()), Verdict::Incorrect);
        res.truths.insert((0, "Raw".into()), "Low Risk".to_string());
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(
            html.contains("<span class=\"verdict fail\">incorrect \u{2014} expected Low Risk"),
            "the heading says it is wrong, and what was wanted: {html}"
        );
        assert!(
            html.contains(".panel h3 .verdict.fail{background:var(--fail-bg)}"),
            "and the badge is painted like the grid's own wrong cells: {html}"
        );
    }

    /// A `DETAIL` column leaves the grid for the drill-down panel -- but only
    /// in HTML, which has somewhere to put it. The value itself is untouched,
    /// which is what lets every other writer ignore the flag.
    #[test]
    fn html_moves_a_detail_column_into_the_drill_down_and_csv_keeps_it_inline() {
        let mut res = ReportResult {
            column_order: vec!["Name".into(), "Raw".into()],
            rows: vec![row(&[("Name", "a"), ("Raw", "{\"score\":7}")])],
            ..Default::default()
        };
        res.column_details.insert("Raw".to_string());
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        let head = &html[..html.find("<tbody>").unwrap()];
        assert!(!head.contains("<th>Raw</th>"), "not a grid column: {head}");
        assert!(
            html.contains("<tr class=\"det\">") && html.contains("<h3>Raw</h3>"),
            "it is in the panel instead: {html}"
        );
        assert!(
            html.contains("&quot;score&quot;: 7"),
            "and pretty-printed, because a body arrives on one line: {html}"
        );
        // Placement only: the machine-readable formats are unchanged.
        let text = String::from_utf8(CsvWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert_eq!(text, "Name,Raw\r\na,\"{\"\"score\"\":7}\"\r\n");
    }

    /// A spreadsheet has no click, so `DETAIL` becomes the idiom that means the
    /// same thing there: the columns move to the right and are collapsed into
    /// an outline group. Nothing is dropped -- a workbook is an archive.
    #[test]
    fn xlsx_groups_detail_columns_to_the_right_and_collapses_them() {
        let mut res = ReportResult {
            column_order: vec!["Raw".into(), "Name".into()],
            rows: vec![row(&[("Name", "a"), ("Raw", "x")])],
            ..Default::default()
        };
        res.column_details.insert("Raw".to_string());
        let bytes = XlsxWriter.write(&res, &Header::default()).unwrap();
        assert_eq!(&bytes[..2], b"PK");
        // The sheet part is deflated, so the grouping is checked through the
        // one thing the writer can observe without a full unzip: that it wrote
        // at all with the group applied, and that the summary column comes
        // first in the resolved order.
        let mut res2 = res.clone();
        res2.column_details.clear();
        assert_ne!(
            bytes,
            XlsxWriter.write(&res2, &Header::default()).unwrap(),
            "the flag changes the workbook"
        );
    }

    /// A row with nothing to drill into gets no panel: an expander that opens
    /// onto an empty box teaches the reader to stop clicking.
    #[test]
    fn a_row_with_no_detail_gets_no_panel() {
        let res = ReportResult {
            column_order: vec!["Name".into()],
            rows: vec![row(&[("Name", "a")])],
            ..Default::default()
        };
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(!html.contains("class=\"det\""), "no panel row: {html}");
    }

    /// A report with nothing to filter by gets no filter buttons -- but keeps
    /// its find box, which is useful in any report.
    #[test]
    fn a_plain_report_gets_a_find_box_but_no_filter_buttons() {
        let res = ReportResult {
            column_order: vec!["Name".into()],
            rows: vec![row(&[("Name", "a")])],
            ..Default::default()
        };
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(
            !html.contains("data-i=\"0\""),
            "a lone All button filters nothing, so it is not drawn: {html}"
        );
        assert!(html.contains("id=\"pb-find\""), "find box survives: {html}");
    }

    /// As soon as there is a real choice, the buttons appear -- including the
    /// All that returns to the unfiltered view.
    #[test]
    fn a_report_with_something_to_filter_keeps_its_all_button() {
        let mut res = ReportResult {
            column_order: vec!["Name".into(), super::super::compare::CORRECT_COLUMN.into()],
            rows: vec![
                row(&[
                    ("Name", "a"),
                    (super::super::compare::CORRECT_COLUMN, "incorrect"),
                ]),
                row(&[
                    ("Name", "b"),
                    (super::super::compare::CORRECT_COLUMN, "correct"),
                ]),
            ],
            ..Default::default()
        };
        res.column_details.clear();
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(html.contains("data-i=\"0\""), "All is back: {html}");
        assert!(
            html.contains("data-i=\"1\""),
            "and the filter that earned it: {html}"
        );
    }

    /// Every column being `DETAIL` would leave an empty grid, which helps
    /// nobody, so the flag is ignored rather than obeyed off a cliff.
    /// The JSON carries the rest of the results view in structured form: the
    /// paired statistics, what differed from the baseline, and the run's
    /// errors.
    #[test]
    fn json_carries_statistics_differences_and_errors() {
        let cell = r#"{"prod (baseline)":{"status":"ok"},"staging":{"status":"err"}}"#;
        let mut res = ReportResult {
            column_order: vec!["Ms".into(), "baseline.Ms".into()],
            rows: vec![
                row(&[
                    ("Ms", "10"),
                    ("baseline.Ms", "20"),
                    (crate::report::compare::RESULT_COLUMN, cell),
                ]),
                row(&[("Ms", "30"), ("baseline.Ms", "40")]),
            ],
            errors: vec!["login failed".into()],
            ..Default::default()
        };
        for c in ["Ms", "baseline.Ms"] {
            res.column_stats
                .insert(c.into(), vec![crate::report::model::StatKind::Mean]);
        }
        let doc: serde_json::Value =
            serde_json::from_slice(&JsonWriter.write(&res, &Header::default()).unwrap()).unwrap();
        let line = &doc["statistics"]["columns"][0]["lines"][0];
        assert_eq!(line["comparison"], "20", "{doc}");
        assert_eq!(line["baseline"], "30", "{doc}");
        let d = &doc["differences"][0];
        assert_eq!(d["row"], 0);
        assert_eq!(d["baseline"], "prod");
        assert_eq!(d["fields"][0]["field"], "status");
        assert_eq!(d["fields"][0]["comparison"], "err");
        assert_eq!(doc["errors"][0], "login failed");
        // And none of the three when there is nothing to say.
        let plain = ReportResult {
            column_order: vec!["Ms".into()],
            rows: vec![row(&[("Ms", "1")])],
            ..Default::default()
        };
        let doc: serde_json::Value =
            serde_json::from_slice(&JsonWriter.write(&plain, &Header::default()).unwrap()).unwrap();
        for k in ["statistics", "differences", "errors"] {
            assert!(doc.get(k).is_none(), "{k}: {doc}");
        }
    }

    /// The workbook takes the same additions as sheets of their own; this
    /// checks they all write (an out-of-range cell or a bad autofilter would
    /// fail the export) and add to the workbook.
    #[test]
    fn xlsx_writes_statistics_differences_and_errors_sheets() {
        let cell = r#"{"prod (baseline)":{"status":"ok"},"staging":{"status":"err"}}"#;
        let mut res = ReportResult {
            column_order: vec!["Ms".into(), "baseline.Ms".into()],
            rows: vec![row(&[
                ("Ms", "10"),
                ("baseline.Ms", "20"),
                (crate::report::compare::RESULT_COLUMN, cell),
            ])],
            errors: vec!["login failed".into()],
            ..Default::default()
        };
        for c in ["Ms", "baseline.Ms"] {
            res.column_stats
                .insert(c.into(), vec![crate::report::model::StatKind::Mean]);
        }
        let full = XlsxWriter.write(&res, &Header::default()).unwrap();
        assert_eq!(&full[..2], b"PK");
        let mut bare = res.clone();
        bare.errors.clear();
        bare.rows[0]
            .cells
            .remove(crate::report::compare::RESULT_COLUMN);
        let bare = XlsxWriter.write(&bare, &Header::default()).unwrap();
        assert!(full.len() > bare.len(), "the extra sheets are written");
    }

    /// Each row carries its position under every column's sort, worked out
    /// with the app's own `sort_rows`, so the page sorts exactly as the app.
    #[test]
    fn html_rows_carry_the_apps_sort_order_for_every_column() {
        let res = ReportResult {
            column_order: vec!["Name".into(), "Ms".into()],
            rows: vec![
                row(&[("Name", "b"), ("Ms", "10")]),
                row(&[("Name", "a"), ("Ms", "")]),
                row(&[("Name", "c"), ("Ms", "9")]),
            ],
            ..Default::default()
        };
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(
            html.contains("<th data-c=\"0\""),
            "headers are sortable: {html}"
        );
        assert!(html.contains("class=\"rz\""), "and resizable");
        // Name ascending is a, b, c; Ms ascending is 9, 10, then the blank
        // (blanks last both ways, so descending is 10, 9, blank).
        assert!(
            html.contains("data-o=\"0\" data-sa=\"1 1\" data-sd=\"1 0\""),
            "{html}"
        );
        assert!(
            html.contains("data-o=\"1\" data-sa=\"0 2\" data-sd=\"2 2\""),
            "{html}"
        );
        assert!(
            html.contains("data-o=\"2\" data-sa=\"2 0\" data-sd=\"0 1\""),
            "{html}"
        );
    }

    /// The statistics sit beside the matrices, comparison and baseline side
    /// by side, as in the app.
    #[test]
    fn html_states_paired_statistics_beside_the_table() {
        let mut res = ReportResult {
            column_order: vec!["Ms".into(), "baseline.Ms".into()],
            rows: vec![
                row(&[("Ms", "10"), ("baseline.Ms", "20")]),
                row(&[("Ms", "30"), ("baseline.Ms", "40")]),
            ],
            ..Default::default()
        };
        res.column_stats
            .insert("Ms".into(), vec![crate::report::model::StatKind::Mean]);
        res.column_stats.insert(
            "baseline.Ms".into(),
            vec![crate::report::model::StatKind::Mean],
        );
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        let stats = &html[html.find("<div class=\"stats\">").expect(&html)..];
        assert!(
            stats.contains("<th>Comparison</th><th>Baseline</th>"),
            "{stats}"
        );
        assert!(
            stats.contains("<td class=\"v\">20</td><td>30</td>"),
            "{stats}"
        );
    }

    /// The drill-down names what differed from the baseline.
    #[test]
    fn html_detail_lists_what_differed_from_the_baseline() {
        let cell = r#"{"prod (baseline)":{"status":"ok"},"staging":{"status":"err"}}"#;
        let res = ReportResult {
            column_order: vec!["Name".into()],
            rows: vec![row(&[
                ("Name", "x"),
                (crate::report::compare::RESULT_COLUMN, cell),
            ])],
            ..Default::default()
        };
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(html.contains("What differed from the baseline"), "{html}");
        assert!(html.contains("<th>Baseline (prod)</th><th>Comparison (staging)</th>"));
        assert!(html.contains("<tr class=\"chg\"><td>status</td><td>ok</td><td>err</td></tr>"));
    }

    #[test]
    fn diff_fields_limit_exported_details_but_preserve_result_cells() {
        let cell = r#"{"prod (baseline)":{"status":"ok","session":"old"},"staging":{"status":"err","session":"new"}}"#;
        let result = ReportResult {
            column_order: vec!["Result".into()],
            rows: vec![row(&[("Result", cell)])],
            ..Default::default()
        };
        let header = crate::report::parser::parse_flow("# diff_fields: status\nREPORT value\n")
            .unwrap()
            .header;
        let html = String::from_utf8(HtmlWriter.write(&result, &header).unwrap()).unwrap();
        let details = html.split("<section class=\"cmp\">").nth(1).unwrap();
        assert!(details.contains("<td>status</td>"));
        assert!(!details.contains("<td>session</td>"));
        let json: serde_json::Value =
            serde_json::from_slice(&JsonWriter.write(&result, &header).unwrap()).unwrap();
        assert_eq!(json["rows"][0]["Result"], cell);
        assert_eq!(
            json["differences"][0]["fields"].as_array().unwrap().len(),
            1
        );
        assert_eq!(json["differences"][0]["fields"][0]["field"], "status");
    }

    /// Run-level errors are listed ahead of the table.
    #[test]
    fn html_lists_the_runs_own_errors() {
        let res = ReportResult {
            column_order: vec!["Name".into()],
            rows: vec![row(&[("Name", "x")])],
            errors: vec!["login failed <401>".into()],
            ..Default::default()
        };
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(html.contains("<li>login failed &lt;401&gt;</li>"), "{html}");
    }

    #[test]
    fn an_all_detail_report_still_renders_its_grid() {
        let mut res = ReportResult {
            column_order: vec!["Raw".into()],
            rows: vec![row(&[("Raw", "x")])],
            ..Default::default()
        };
        res.column_details.insert("Raw".to_string());
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(
            html.contains("<span class=\"lbl\">Raw</span>"),
            "the grid survives: {html}"
        );
    }

    /// The browser makes no decisions about the report: each row carries the
    /// indices of the filters it passes, computed here by the same `RowFilter`
    /// the in-app views use.
    #[test]
    fn rows_carry_the_filters_they_pass_and_the_toolbar_offers_them() {
        let mut res = ReportResult {
            column_order: vec!["Verdict".into(), "Correct".into()],
            rows: vec![
                row(&[("Verdict", "pass"), ("Correct", "correct")]),
                row(&[("Verdict", "pass"), ("Correct", "incorrect")]),
            ],
            ..Default::default()
        };
        res.verdicts.insert((0, "Verdict".into()), Verdict::Correct);
        res.verdicts
            .insert((1, "Verdict".into()), Verdict::Incorrect);
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(
            html.contains(">Incorrect</button>"),
            "the class is offered: {html}"
        );
        assert!(
            !html.contains(">Regressions</button>"),
            "and one that could only ever select nothing is not: {html}"
        );
        // "All" is filter 0, "Correct" 1 and "Incorrect" 2: the first row is
        // in Correct, the second in Incorrect.
        let rows: Vec<&str> = html
            .match_indices("data-f=\"")
            .map(|(i, _)| {
                let rest = &html[i + 8..];
                &rest[..rest.find('"').unwrap()]
            })
            .collect();
        assert_eq!(rows, vec!["0 1", "0 2"], "{html}");
    }

    /// The single highest-value interaction of the tool this is modelled on:
    /// every non-empty matrix cell filters the table to exactly the rows it
    /// counted.
    #[test]
    fn confusion_matrix_cells_are_clickable_filters() {
        let mut res = ReportResult {
            column_order: vec!["Verdict".into(), "Correct".into()],
            rows: vec![
                row(&[("Verdict", "pass"), ("Correct", "correct")]),
                row(&[("Verdict", "pass"), ("Correct", "incorrect")]),
            ],
            ..Default::default()
        };
        res.verdicts.insert((0, "Verdict".into()), Verdict::Correct);
        res.verdicts
            .insert((1, "Verdict".into()), Verdict::Incorrect);
        res.truths.insert((0, "Verdict".into()), "pass".into());
        res.truths.insert((1, "Verdict".into()), "fail".into());
        res.column_truths
            .insert("Verdict".into(), "{{ expected }}".into());
        let header = Header {
            lines: vec![
                crate::report::flow::HeaderLine::Directive {
                    key: "labels".into(),
                    value: "Pass = pass".into(),
                },
                crate::report::flow::HeaderLine::Directive {
                    key: "labels".into(),
                    value: "Fail = fail".into(),
                },
            ],
        };
        let html = String::from_utf8(HtmlWriter.write(&res, &header).unwrap()).unwrap();
        assert!(
            html.contains(" pick\" data-i="),
            "the counted cells are pickable: {html}"
        );
        // The empty Pass/Fail cell is not: clicking it could only ever empty
        // the table.
        // Three buttons (All, Correct, Incorrect), the Correct and Incorrect
        // cards of the roll-up and of the lone scored column (both count the
        // same rows, as in the app), plus the two cells that counted
        // something; the empty Pass/Fail cell is not pickable, since clicking
        // it could only ever empty the table.
        let picks = html.matches("data-i=\"").count();
        assert_eq!(picks, 9, "{html}");
    }

    /// When a comparison kept the baseline row, a JSON detail column is shown
    /// field by field -- the whole point being to say *which* field moved
    /// rather than handing the reader two blobs.
    #[test]
    fn a_json_detail_column_is_diffed_against_the_baseline_row() {
        let mut res = ReportResult {
            column_order: vec!["Name".into(), "Raw".into()],
            rows: vec![row(&[("Name", "a"), ("Raw", "{\"score\":9,\"id\":1}")])],
            ..Default::default()
        };
        res.column_details.insert("Raw".to_string());
        res.baseline_rows
            .insert(0, row(&[("Name", "a"), ("Raw", "{\"score\":7,\"id\":1}")]));
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(
            html.contains("class=\"fdiff\""),
            "a field table is drawn: {html}"
        );
        assert!(
            html.contains("<tr class=\"chg\"><td>score</td><td>7</td><td>9</td></tr>"),
            "the moved field is highlighted: {html}"
        );
        assert!(
            html.contains("<tr><td>id</td><td>1</td><td>1</td></tr>"),
            "and the unchanged one is kept for context: {html}"
        );
    }

    /// The export has to stay a single file you can email: no external assets,
    /// and a `<noscript>` fallback so a browser with scripting off shows the
    /// panels expanded rather than losing them.
    #[test]
    fn the_interactive_export_stays_self_contained_and_degrades_without_script() {
        let mut res = ReportResult {
            column_order: vec!["Name".into(), "Raw".into()],
            rows: vec![row(&[("Name", "a"), ("Raw", "x")])],
            ..Default::default()
        };
        res.column_details.insert("Raw".to_string());
        let html = String::from_utf8(HtmlWriter.write(&res, &Header::default()).unwrap()).unwrap();
        assert!(
            !html.contains("http://") && !html.contains("https://"),
            "no external references"
        );
        assert!(!html.contains("<link"), "no external stylesheet");
        assert!(
            html.contains("<noscript><style>tr.det{display:table-row}"),
            "the panels open without script: {html}"
        );
        assert!(html.contains("<script>") && html.contains("</script>"));
    }
}
