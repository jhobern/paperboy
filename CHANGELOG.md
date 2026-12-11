# Changelog

All notable changes to PaperBoy are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Releases before 0.1.2 predate this changelog and are not recorded here.


## [0.10.3] - 2026-12-11

### Added

- Request generators support `base64_file(path)` for sending local binary files
  inside JSON bodies. Relative paths resolve from the collection folder;
  unreadable files fail the request before it is sent.

## [0.10.2] - 2026-12-11

### Added

- Optional `# diff_fields:` selects fields or subtrees for report difference
  displays and exported difference summaries. Omitting it shows all fields;
  full responses, report results and scoring remain unchanged.
- The macOS Dock icon shows the number of reports with unread results, including
  background runs. Viewing results clears their count; the badge disappears
  when no unread results remain.

### Changed

- GUI reports open in Source view by default rather than Blocks.

### Fixed

- Opening a collection or selecting a request switches away from report output
  immediately, while preserving report results, edits and running work.
- GUI report row details keep wide comparison and changed-field tables in
  horizontal scroll panes, preventing long values from overlapping images
  and neighboring sections.

## [0.10.1] - 2026-12-10

### Fixed

- Dry-run previews and live results include report columns from both conditional
  branches, keeping ground-truth confusion matrices and timing summaries visible
  before the run finishes. Column discovery does not execute either branch.

## [0.10.0] - 2026-12-10

### Added

- Report fields support successive `jsonpath` operations to read JSON encoded
  inside response strings, including `WITH` fields using `TRUTH` and `DETAIL`.
  Each additional stage requires a JSON string; missing or invalid inputs and
  unsupported suffixes retain the tolerant no-match behavior.
- The GUI quit warning lists running reports and unexported results, including
  background reports and results already read. Review a report before exiting,
  cancel, or explicitly quit anyway; saving scripts is not treated as exporting.
- GUI reports with unread results show a bell in the workspace tree and Reports
  list. **Ready results** lists completed outputs and opens the exact result.
  Only viewing that report's Results with the window focused marks it read.
  This state lasts for the current session; it is not an OS Dock badge or history.
- The GUI Edit menu offers **View all changes**, grouping pending collection,
  environment and report edits, including parked workspace files. Review and
  selectively revert individual items, keep editing, or save one complete file.
  Temporary secret overrides remain masked and memory-only.
- View source changes for requests, environments and reports in the terminal
  and native interfaces, with individual-line selection, atomic selective
  revert and undo. Comparisons use the version last loaded or saved, not
  resolved request previews or Git history.
- Environment and report source baselines survive session restoration.
  Sessions without an original baseline explicitly report it as unavailable.
- Refresh individual provider-backed environment values without reopening the
  environment; the terminal's existing `r` action now refreshes successful
  resolutions as well as retrying failures.

### Changed

- The macOS Dock icon uses rounded corners, transparent margins and a subtle
  shadow to match native app icons. The in-app logo badge also has rounded corners.
- Environment actions distinguish temporary secret overrides from persistent
  literals and provider references. Closing an environment is named separately
  from deleting its source file, and copying masked values states what is copied.

### Fixed

- Save and Save As target the environment being edited when its panel has focus,
  opening the environment save dialog instead of saving a request or report.
- Selecting either side of a balanced line replacement selects both sides;
  reverting restores the original line instead of deleting its replacement
  and leaving a second revert to do. Hovering either side highlights the pair
  without moving the layout.
- Source-review rows no longer shift the layout on hover or selection.
  Environment headers and edited variables show their unsaved-change pencils;
  variable pencils open the source review.
- Failed report rows no longer claim "Comparison matched baseline" when both
  sides produced empty results. Comparisons report execution failure and keep
  the underlying baseline/candidate errors available.
- Incomplete Hurl edits (including typing `{{variable}}` in a file field) no
  longer replace the GUI Code editor with the malformed-request view or
  resize its editing area; drafts stay intact until valid.
- Reports discover unopened workspace environments in both interfaces. Pickers
  and validation no longer require opening each environment first; live runs
  resolve provider values only for environments they use, while previews do
  not invoke providers. Ambiguous names and resolution failures are explicit.
- Saving environment source no longer treats temporary secret overrides as
  saved. Environment revert restores source values and variable membership.
- Selective reverts preserve unrelated edits and reject stale selections or
  invalid partial documents without applying them.

## [0.9.0] - 2026-11-23

### Added

- GUI reports offer to load missing environments found in open workspaces or
  beside the report, with explicit source-path selection in diagnostics and run
  settings. No environment is loaded until the user chooses it.
- Persistent PaperTrail preparation caches with explicit `PERSIST` outputs,
  content-aware `FILES` and `KEY` identities, automatic environment isolation,
  optional cross-script namespaces, and current-entry refresh/invalidation.
- Bounded `RECOVER RETRY(n)` with response status, header, and JSON-body failure
  inspection. Successful recovery repeats the protected block without duplicated
  reporting, while exhausted retries and failed repairs remain errors.
- Private cache storage configurable through `PAPERBOY_CACHE_DIR`, atomic
  publication, and per-entry coordination for parallel workers and processes.

### Changed

- `paperboy --gui` now releases the terminal after GUI initialization, while
  reporting startup failures and keeping later diagnostics in `gui.log` beside
  the saved session. `--gui --foreground` retains the attached behavior for
  debugging. Terminal UI and headless runs are unchanged.

### Fixed

- CI environment-loading tests now expect the original source paths on Windows
  and macOS, matching discovery's filename-preserving behavior. The timeout test
  checks streaming diagnostics against their own request rather than requiring
  identical elapsed times across separate requests.

## [0.8.2] - 2026-11-20

### Fixed

- Command-line report validation now honours `--param` overrides when checking
  environment references, without warning about unused environment defaults.
  Missing environments still warn when their defaults remain in use.

## [0.8.1] - 2026-11-17

### Fixed

- Collection runs (`-c`, including `--batch`) now send `Content-Length: 0`
  for bodyless POST/PUT/PATCH/DELETE requests, matching the other runners.
  Existing Content-Length headers and requests with bodies or forms are
  unchanged; synthesized headers are not saved to the collection file.

## [0.8.0] - Unreleased

### Added

- **Row-local conditional recovery in PaperTrail.** `IF`/`ELSE` compares
  interpolated strings with `==`, `!=`, `AND` and `OR`. `TRY`/`RECOVER`
  handles request failures explicitly; `RETHROW` preserves an unhandled
  failure. Successful recovery remains visible in warnings. Existing trails
  retain their assertion semantics.
- **Configurable report image encoding.** `PRELUDE_IMAGE_MAX_EDGE` and
  `PRELUDE_IMAGE_QUALITY` control embedded image dimensions and JPEG quality,
  including saved runs. Invalid values produce diagnostics.
- Saved-run validation names collection entries that could not be parsed.

- **Durable headless report bundles.** `--run-state` saves authoritative raw
  target executions with stable case/execution IDs, private inspection,
  bundled images, revision checks, atomic snapshots and active completion
  journals. Separate processes can inspect, render, resume pending work, or
  rerun selected executions with validated request-only replacement bindings.
- **Exact-side repair.** Candidate-only reruns retain successful baselines;
  baseline-only reruns refresh every dependent comparison without executing
  candidates. `--whole-comparison` explicitly selects all sides. Existing GUI
  pair-wide behavior is unchanged.
- Saved-mode progress schema 2 carries run/revision/execution identity without
  streaming private response data. Existing report progress remains schema 1.
  Safe-state restrictions and possible replay after interruption are documented.
- **Copy as cURL in the GUI request editor.** Copy a POSIX-shell command for the
  selected request without sending it, using the active environment, captures,
  parameter defaults and freshly computed values. Includes request headers,
  cookies, query parameters, bodies and form/file fields, with response headers
  enabled for troubleshooting. The tooltip warns that resolved credentials are
  included. Unresolved variables and unsupported options are reported rather
  than silently producing an incomplete command.
- **Duplicate environments in the GUI.** Choose Duplicate from an environment's
  buttons or right-click menu and name the copy. Copies retain current variables
  and secret references without sharing the original's file or remote destination.
- **Drag to reorder request rows in the GUI.** Drag handles and insertion markers
  are available for headers, query parameters, cookies, options, form fields,
  assertions, captures and computed values.
- **What differed from the baseline, in the drill-down.** Clicking a row whose
  comparison didn't match now opens on a table of the fields that differed,
  the baseline's value beside the comparison's, each side named for its
  environment. A nested JSON value is broken down to the leaves that changed.
  The same section is in the HTML export's drill-down.
- **The HTML export matches the in-app results view.**
  - Click a column header to sort it: ascending, then descending, then back to
    run order. The ordering is the app's own (numbers by value, natural order
    for text, blanks last).
  - Drag a header's right edge to resize the column.
  - The paired statistics (comparison and baseline side by side) sit to the
    right of the confusion matrices.
  - The Fixed, Regressed, Correct and Incorrect cards filter the table when
    clicked, as in the app. Clicking the selected card again shows every row.
  - The run's own errors are listed above the table.
  - Row striping follows the visible rows after filtering or sorting.
- **The other exports carry the same summary.**
  - **Excel**: the Metrics sheet gains a Correct column, heat-shaded confusion
    matrices, and the paired statistics to their right. Statistics without
    ground truth get a Statistics sheet of their own. A Differences sheet lists
    what differed from the baseline, row by row. An Errors sheet lists the
    run's errors. Columns were already sortable from the header filters.
  - **JSON**: new `statistics`, `differences` and `errors` keys, each present
    only when there is something in it.
  - **PDF**: the confusion matrices (heat-shaded) and the paired statistics
    follow the table on pages of their own.
- **The running-report line follows the run, and leads back to it.** Starting a
  long report and going off to do something else is the point of running it in
  the background, but the **Running report… 502/684** line on the menu row was
  written by the editor on screen: navigate away and the count froze where you
  left it, which reads as a run that stalled rather than one still going. A
  parked run now keeps the line counting, and says so when it finishes.
  Clicking the line goes back to the report it is about — reopening it in the
  centre column, switching to its Workspace tab where it came from one, and
  landing on its results rather than the blocks it was built from. A report
  that has never been saved has no path to find it by, so for those the line
  keeps its ordinary click-to-copy.

- **Re-run many rows at once.** Re-running rows one right-click at a time was
  the wrong tool for what actually goes wrong: a network blip takes out dozens
  of rows together. Rows can now be picked out of the results grid —
  **ctrl-click** (command on macOS) a row in the GUI, **shift-click** to take
  everything between it and the last one picked (following the order *on
  screen*, so a sorted or filtered grid takes what the reader can see between
  them), or **`Space`** on a row in the terminal UI, with `Esc` to drop the lot.
  **Re-run the N selected rows** in the GUI's right-click menu, or `x` in the
  terminal UI, then sends them all as one batch: beside a run in flight, queued
  (↻) behind a re-run already going, or straight away otherwise. Picking the
  rows is spent by re-running them, so a selection still lit over requests
  already on their way can't send them twice.
- **Re-run the failed rows.** A report with a failed row offers a **Failed**
  filter — first on the bar, in `/`'s cycle in the terminal UI, and in the HTML
  export — and a **Re-run the failed rows** action beside it: in the GUI's
  right-click menu, or `Shift+X` in the terminal UI. It takes the failed rows
  the grid is *showing*, so narrowing with a filter or a sort narrows what goes
  again. A row counts as failed when its own request errored or when the
  baseline side of a comparison did.
- **Both sides' statistics, for the whole run.** A comparison's finished report
  states `STATISTICS(…)` twice — once for the candidate and once, in a
  `baseline.…` column, for the baseline it was measured against — so the reader
  can see whether the mean moved. The grid shown *while* a run streams is the
  uncollapsed rows, which have no such column, so until now the baseline's half
  only appeared when the very last row landed: a long comparison had to finish
  before it could be judged. The live footer now carries the baseline's figures
  too, as extra **`Mean (baseline)`**-style rows beneath the candidate's and
  under the same column, in both front-ends, and they keep their place on a run
  that was stopped part-way. The candidate's own row is named to match
  (**`Mean (comparison)`**) wherever the baseline's is there beside it, so
  neither half reads as the run's overall figure; a report with one side only
  keeps the plain `Mean`.

  The two halves now meet even when a field was renamed. A comparison names its
  copied column after the *query* it read (`baseline.dfa.TimeWait`), while the
  candidate's statistics are often declared on an alias of that same query
  (`"Response Time": TimeWait STATISTICS(MEAN)`) — so the baseline's mean used
  to land under the raw column, several columns away from the candidate's,
  where two halves of one measurement read as two unrelated numbers. The run
  now records what each field was renamed from, and the footer states the
  baseline's figures under the column that carries the candidate's.
- **A statistics panel beside the confusion matrix.** The GUI restates the
  footer's figures next to the matrix: one line per statistic, a comparison's
  two sides side by side under **Comparison** and **Baseline**, and the **total
  request time** each side has spent so far (live, so a run that is going to be
  slower says so long before the last row lands). The grid keeps its footer
  rows — this is a second reading of the same numbers, for the reader who wants
  the comparison rather than the column, and it uses space a matrix would
  otherwise leave empty to its right.

- **Re-run a single row of a finished report.** A transient failure — a dropped
  connection, a momentary 503 — used to leave one row wrong, and in a comparison
  it read as a regression or an improvement that never happened; the only fix
  was to re-run everything. Right-click a row in the GUI results grid and choose
  **Re-run this row**, or press **`x`** on it in the terminal UI. Only that
  row's loop iterations are sent again (both sides of a comparison row), with
  the parameters the result was run with, and the fresh answer replaces the old
  one in place — `Result`, `Correct`, `Trend`, the statistics footer and the
  error list included. The re-run uses the report as it was when the result
  was produced, so editing the script afterwards doesn't strand the result.
  **While a run is going**, a row that has already come back re-runs straight
  away, beside the run, and its fresh answer replaces both sides in the grid as
  soon as it lands — and survives the run's own result. While a *re-run* is
  going, further rows are queued (↻) and go as the next batch the moment it
  lands. A row filter that re-runs leave selecting nothing
  switches back to All. Not offered on a stopped run's partial grid.
- **The filter buttons are there from the start.** They used to appear one by
  one as rows turned up that matched them, shuffling the bar mid-run. A report
  now offers every filter it *can* answer from the first frame — Differences
  for a comparison, Incorrect for a ground-truthed report, Regressions and
  Improvements for both — even while one selects nothing yet (an empty
  Regressions on a scored comparison means "none"). The GUI always shows the
  bar, All at least; Waiting for pair sits last and is the only button that
  goes, when the run ends. The HTML export follows the same rule.
- **Stopping a run keeps everything that came back, and the run can be
  resumed.** A stopped run used to lose its summary, confusion matrix and
  filters, and stopping with a filter selected could leave an empty grid with
  no way back. Now the grid stays exactly as it was — rows, summary, matrix,
  filters and sorting all still work, and the grid goes back to All. **Resume**
  (a button beside Run in the GUI; `r` on a stopped run in the terminal UI,
  which asks: `y` resumes, `n` starts again from scratch) runs only the rows
  that hadn't come back, into their places, and finishes the report as a whole
  run would. Exporting a stopped run writes the pairs that came back, compared
  and scored, marked as covering part of the run.
- **Filters work while a run is going.** Differences, Incorrect,
  Regressions, Improvements and the confusion-matrix cells (and `/` in the
  terminal UI) pick from the rows that have come back, judged as the finished
  report will judge them; each case shows as both of its raw rows. A case with
  only one side back yet is not counted as a difference — it has its own
  **Waiting for pair** filter while the run goes. A filter picked mid-run
  carries over when the run finishes, unless the finished report has no rows
  for it.
- **Accuracy, Fixed/Regressed and the confusion matrix fill in while a run is
  going.** They used to appear only when the run finished. They are there from
  the first frame — every count, and every confusion-matrix cell, at 0 — and
  fill in as rows come back. Each baseline and
  comparison pair that has come back is now merged and scored as the finished
  report will score it, so a run's verdict on the comparison builds up live
  (GUI cards and matrices, the terminal UI's pinned summary). A baseline whose
  comparison row is still on its way isn't counted, so its answers can't stand
  in for the comparison's.
- **A Correct filter, and Correct/Incorrect cards that filter (GUI).** A
  ground-truthed report gets a **Correct** filter beside Incorrect, and a
  Correct count card beside the Incorrect one. Clicking either card selects
  its filter, the same rows its count is of (on the overall row, and on a
  column's own row when it is the only scored column); clicking it again
  shows every row.
- **Click a "Fixed" or "Regressed" card to see those rows (GUI).** The
  movement cards above a ground-truthed comparison now filter the grid to the
  rows they count, as confusion-matrix cells already did; clicking the
  selected card again shows every row.
- **Sort the results grid by any column.** Click a column header in the GUI, or
  press **`o`** on a column in the terminal UI: ascending, descending, then back
  to run order. Numbers sort numerically, text naturally (`img2` before
  `img10`), and empty cells always sink to the bottom. Works while a run is
  going too — rows still on their way wait at the bottom. View-only — exports
  keep the run's order.

### Changed

- **The GUI results grid keeps its column headers pinned** while the rows
  scroll under them (they still follow the rows sideways), and the hint line
  above the grid is gone — the cell, row and header interactions it described
  have tooltips of their own.
- **The results grid no longer shifts sideways during a run** (GUI and
  terminal UI). The
  drill-down caret column is reserved from the start for a report with
  `DETAIL` or `IMAGE` columns in the GUI (it used to appear with the first row
  that had something to show), and in both front-ends the status column stays
  in place after the run instead of disappearing when it finishes.

### Fixed

- **Request failures retain their cause.** Shared runner diagnostics now include
  Hurl's detailed HTTP failure reason and available libcurl error code instead
  of only a generic connection heading and request URL.
- **GUI failures no longer hide HTTP status or imply an empty response.**
  Received statuses, headers and bodies remain visible alongside validation
  failures. Attempts without a retained HTTP response say so explicitly, and
  an in-flight rerun no longer displays its previous failure.
- **Long GUI diagnostics wrap and can be copied.** Errors are selectable in a
  bounded scrolling area, with a Copy error action and a reminder to review
  potentially sensitive details before sharing.
- **Replacing long GUI field values no longer loses keyboard focus.** Fields
  retain their identity when shrinking out of or growing into a scrolling layout,
  so typing continues after replacing a long environment or request value.
- **Invalid request fields explain the problem inline.** Only the offending
  key or value turns red, with a visible explanation beneath its row. Value
  errors identify the unsupported character, including invisible line breaks
  and tabs; long valid values are still accepted.
- **Exporting a report's results ignored the report.** The GUI's Export
  dialog offered `results.csv` in whatever folder PaperBoy was started from,
  whatever the report's `# output:` said and wherever it was saved; it now
  offers the declared format, named for the report and beside it.
- **Browse… in the Export dialog no longer writes the file on the spot.** The
  location picked in the file chooser goes back into the Export dialog, so the
  format can still be changed before pressing Export.
- **Statistics claimed more precision than the figures they were computed
  from.** The mean of several hundred whole-millisecond timings was stated as
  `10365.865672` — six decimals, a millionth of a millisecond, from values
  measured to the nearest one. A derived statistic (`MEAN`, `MEDIAN`, `STDDEV`)
  is now stated to one decimal more than its inputs carry, which keeps the half
  an even-count median of whole numbers lands on, and never to more than three.
  `SUM`, `MIN` and `MAX` are exact — a min *is* one of the values — and print
  as they always did. The figures are the same everywhere they appear: the grid
  footer, the statistics panel, the terminal UI and every export.
- **The GUI's Export dialog and its Browse… disagreed about where the file
  goes.** Export wrote to the path in the dialog — for a report with no folder
  of its own, a bare name resolved against wherever PaperBoy was started — while
  Browse… opened on a different folder. The dialog now always holds a full
  path and says "Saved in: <folder>" under it, Browse… opens on that folder and
  file name, and cancelling Browse… returns to the dialog instead of closing
  it. A report with no folder of its own now defaults to the folder last
  browsed to.
- **A file chooser that didn't open said nothing.** Asking for one while
  another is still open (it may be behind the window) now says so in the
  status bar instead of silently doing nothing.
- **Exporting results could silently overwrite a file.** The GUI's Export
  dialog and the terminal UI's export both wrote straight over an existing
  file. Now the GUI says the file exists and turns Export into **Replace**
  (changing the name drops the warning), and the terminal UI asks to confirm
  the overwrite, as Save As already did. Saving a baseline snapshot asks the
  same way in the terminal UI.
- **Toggles and list rows across the GUI no longer shift when hovered or
  picked** — the results filter bar, the environment source filter, the node
  wizards' option switches, drop-down lists and the rest. egui outlines such a
  control only when hovered or selected, and with the theme's border that
  outline made it grow by a pixel each side, shoving its neighbours along under
  the pointer. Every one of them now keeps the same footprint in every state.
- **The drill-down did nothing while a report was running (GUI).** Clicking a
  row's caret mid-run now opens its panel, as it does once the run is over.
- **A row still waiting on its requests hid columns that were already
  known.** Since 0.7.0 a pending row shows a placeholder in place of anything
  the dry pass made up, which also swallowed columns the dry pass gets exactly
  right: `REPORT FILE AS Document`, `REPORT "{{DIR}}/{{FILE}}" AS Path`. A
  column built only from loop variables, parameters, environment values and
  assignments of those is now shown on a pending row as it will be; anything a
  response feeds — directly, through a capture or `[Gen]` value, or through an
  assignment of one — still shows the placeholder.
- **Live `STATISTICS` in a comparison mixed the baseline into the figure.**
  While a run with `ENVS BASELINE(…), COMPARISON(…)` streamed, the grid holds
  each case once per side, and the footer averaged (summed, counted…) both
  sides together — a number that described neither, and that jumped when the
  run finished. The footer now leaves out every baseline row that has a
  comparison row beside it, so the live figure is the one the finished report
  shows. Applies to the GUI and the terminal UI alike.


## [0.7.0] - 2026-09-30

### Added

- **`--fail-under PERCENT`: a quality gate for a report used as a deploy
  check.** A run in which every request was sent and read, and every answer was
  wrong, was a successful run — the report had been produced, so the process
  exited `0`. That is the right answer to "did the run work" and the wrong
  answer to the question a pipeline is actually asking. `--fail-under 95` holds
  the run to a threshold and exits **`5`** when it falls short. The figure is
  the whole run's `Correct` roll-up over the rows that had a `TRUTH` to compare
  against (rows with no ground truth are not counted as wrong — they were never
  asked). The comparison is unrounded, so `--fail-under 100` means every scored
  row was right; where the rounded figure would contradict the verdict, the
  summary prints both numbers to the precision that separates them. A report
  that scores no column at all is refused before anything is sent, rather than
  passing every deploy on no evidence, and `--dry-run` and `--postman-import`
  are refused for the same reason; a run that declared a `TRUTH` and then
  scored nothing exits `1` (a broken run), and a run that was stopped is not
  given a gate verdict at all.
  `5` is its own exit code because `1` is worth retrying and this never is. The
  threshold is deliberately not written into the report file: it is the
  caller's policy, not a fact about the run. With `--progress-json`,
  `run_finished` carries a `gate` object (and `null` without a gate, so
  "passed" and "never checked" stay distinguishable).

- **JUnit XML output (`-o results.xml`).** One `<testcase>` per row, named by
  the row's key so a case keeps its identity between runs: a failed request is
  an `<error>`, a wrong answer a `<failure>` carrying both sides of the
  comparison, and a dry run's cases are `<skipped>` — one status per case, an
  error outranking a failure, with the demoted verdict kept in `<system-out>`.
  The run's caveats (`DRY RUN`, `PARTIAL`, skips, warnings) go to
  `<system-err>` *and* to a run-level case, since some CI systems read output
  only from a case. Run errors that belong to no row become that same case, so a run that produced nothing
  *because* something was wrong is never reported as a green suite of zero
  tests. An ordinary `-o`, so `-o results.xml -o report.html` gives a pipeline
  its verdict and a human the detail from the same single run.


- **`--require-net-gain N`: a CI gate on whether the answers got *worse*.**
  `--fail-under` is an absolute floor, and a suite that has climbed well above
  it can break rows for months without ever reaching it — a run at 98% that
  breaks three rows in a hundred still clears `--fail-under 95` comfortably,
  and the only evidence is a number nobody is comparing with last week's. This
  gates on the change instead: rows fixed minus rows regressed, counted exactly
  as the `Trend` column counts them, over the rows scored on both sides of the
  report's baseline. `--require-net-gain 0` is "do not go backwards", which
  needs no maintenance as a suite improves; a positive number demands progress
  and a negative one is a tolerance. It fails the run with exit `5`, the code
  `--fail-under` already uses, and is refused before anything is sent when the
  report has no `TRUTH` or no baseline to measure against.

- **Prebuilt binaries and a container image.** Installing meant `cargo
  install`, which meant a Rust toolchain and the whole build-prerequisite list
  — on Windows, vcpkg, LLVM, Perl, NASM and a Visual Studio workload before a
  single request could be sent. Tagging a release now publishes binaries for
  Linux x86-64, macOS on Apple Silicon and Windows x86-64, with `SHA256SUMS`
  beside them, and `ghcr.io/jhobern/paperboy` for CI images whose slim base has
  no system libxml2. The desktop builds are one binary per platform rather than
  a split: the same file runs `-c`, the terminal UI and `--gui`, because the
  graphical front-end loads its display libraries only when `--gui` is passed
  and so costs nothing to a user who never opens it. Linux builds against the
  oldest supported runner, since glibc is backward but not forward compatible
  and building on the newest would have excluded every distro older than it.

- **Windows and macOS are now built and tested on every change.** CI ran
  entirely on Linux, so "PaperBoy runs on Windows" was a claim nothing
  enforced — the first person to test it did so by hand, one missing
  dependency at a time. Both platforms now build and run the full suite in the
  `gui` shape, which is the same binary that serves `-c`, the terminal UI and
  `--gui`. It also puts the build prerequisites under test rather than under
  documentation: the Windows job installs libxml2 from vcpkg with the
  `-static-md` triplet Rust's MSVC target needs and adds the NASM that
  OpenSSL's assembler requires, and the macOS job builds against the libxml2
  macOS itself ships, exactly as the release does.

- **`run_finished` carries the run's own figures.** A caller gating on quality
  itself had to parse the report the run had just written — or re-derive the
  numbers and risk disagreeing with the gate. The terminal `--progress-json`
  event now carries `rows_ok`/`rows_failed` beside `rows`, a `scored` object
  (`compared`, `correct`, `incorrect`, `accuracy`) and a `movement` object
  (`fixed`, `regressed`, `still_wrong`, `unchanged`), with
  `--require-net-gain`'s verdict alongside the counts it was drawn from. Both
  objects are `null` rather than zeroed when there is nothing to report: a run
  with no ground truth has not scored 0%, and one with no baseline has not held
  steady. Like the gates, they describe the run rather than the table, so a
  `# columns:` directive cannot change them.

### Changed

- **The missing-build-dependency message is a third shorter, and its commands
  can be pasted.** The build-prerequisite check explained each missing piece in
  a paragraph — how it was detected and which crate wanted it — which on
  Windows, where four things are typically missing at once, made a wall of
  prose nobody reads to the end. Worse, the install advice was one list mixing
  runnable commands with manual steps ("add NASM's folder to PATH"), and the
  commands carried trailing `#` comments that wrapped, so even the runnable
  lines didn't survive a copy. The message now lists what's missing by name,
  then a **Run:** block of nothing but commands, then a **Then:** block of the
  things no command can do. The detection evidence moved to the end, kept for
  arguing with a false negative rather than made the first thing read; the
  per-crate rationale lives in the README and the script's own header, which is
  where someone asking "why does it need this?" is going anyway.

  Two of the Windows commands were also wrong for a user pasting them. `vcpkg
  install …` cannot work in the shell that just bootstrapped vcpkg —
  `bootstrap-vcpkg.bat` builds `vcpkg.exe` inside the tree and adds nothing to
  `PATH` — so it is now called by its full path, taken from `VCPKG_ROOT` when a
  tree already exists. And the `winget` line is now one package per line with
  the agreement prompts pre-answered: a prompt part-way through a pasted block
  consumes the *next line* as its answer, which loses a command and leaves no
  sign that it happened.

  Finally, a bootstrapped vcpkg tree is no longer reported as no vcpkg at all.
  `setx` sets a variable for shells started *after* it, so following the advice
  and building in the same window left `VCPKG_ROOT` unset and the message read
  "no vcpkg installation found" — sending the user to reinstall something that
  was already working. `C:\vcpkg` and `%USERPROFILE%\vcpkg` are now checked for
  a bootstrapped `vcpkg.exe`, and if one is there the message says the variable
  is missing from *this shell* and the advice offers `setx VCPKG_ROOT …` in
  place of a second clone.

- **A report whose request failed now exits `1`.** It exited `0`: the failure
  existed only as text in the row's `.Error` cell, `run_finished` said `ok:
  true` with an empty `errors` list, and the same collection run through
  `paperboy -c` exited `1` — so whether a broken API failed your pipeline
  depended on which of PaperBoy's two runners you had used. A post-deploy smoke
  test could go green against a service that was refusing connections. A
  request that was sent and came back failed is now an error of the run, as it
  always was for a plain `REQUEST`; the row is still written with its error in
  the cell, because a report exists to show every case rather than stop at the
  first. **This changes the exit code of existing runs** — a pipeline that was
  passing on a broken API will now fail, which is the point. A failing
  `CLEANUP` is unaffected and remains a warning.


- **A row that hasn't run yet no longer shows zeros as if they were results.**
  While a report streams, the grid is a skeleton produced by a *dry* pass, so
  the slots the run has not reached carried that pass's filler — `Time` 0,
  `status` 0, empty captures. A `0` ms response that came back `0` reads like a
  measurement, and the reader is invited to draw a conclusion from a number
  nothing produced. Those cells now show a placeholder instead: `·` for a row
  that is queued and `…` for the row in flight, matching the glyphs the status
  column already uses for the same two states. A pending row's *parameters* are
  real — which file, which image, which environment the slot is for — and are
  still shown, so the table says what it is about to do and stays silent about
  what it has not yet found out. Applies to both the terminal grid and the GUI
  table, including a cell's drill-down.

- **The `?` help overlay now matches the keys the app actually has.** The
  shortcut list had drifted: the report grid's own navigation (`↑↓←→`, `Home` /
  `End`, `^↑` / `^↓` to jump a page) was undocumented, as were `F` (reformat a
  report), `^b` (body notes), `^f` and `Backspace` (filter and go up in a
  workspace tree), `^Y` (copy the status line) and `b` / `p` — the last two
  present on the Shortcuts tab but missing from the Reports tab, which is the
  tab someone reading about reports is on. Closing a tab (`^W`) and reopening
  one (`u`) were described as a single entry, though they are different keys in
  different places. A test now holds the two lists to each other so a report
  shortcut cannot be added to one and forgotten in the other.

- **The results panel's hint line dropped `Enter drill-down`.** The hint is the
  panel's border title, which truncates from the right, so the least guessable
  shortcuts were the ones being cut. `Enter` to open the thing under the cursor
  is the one binding a reader will try unprompted, and it is now documented in
  the help overlay along with the rest of the grid.

### Fixed

- **A `--dry-run` report no longer writes itself up as a scored run.** It wrote
  an unmarked file: every projected row scored against its ground truth, all of
  them `Correct: incorrect` because the cells a response would have filled were
  blank, a comparison `Result` claiming each row matched its baseline (two rows
  that were never sent are identical the way two blank pages are), and a footer
  asserting "Accuracy 0.0%" for a run that sent nothing. Nothing in the file
  said it was a preview, so a reader — or a CI gate — meeting it had no way to
  tell a catastrophic release from a run nobody had performed.

  A dry run now marks itself and scores nothing. The result carries the fact,
  and each format says it in its own idiom, exactly as a stopped run's
  `PARTIAL` does: a `DRY RUN` banner above the HTML, `"dry_run": true` at the
  top level of the JSON (and on `run_finished`, alongside the existing key on
  `plan`), a final `DRY RUN,…` record in the CSV, a bold row under the XLSX
  summary, and the PDF title. Ground-truth verdicts read `untested` rather than
  `incorrect`, the comparison `Result` reads `not run (dry run)`, and there are
  no metrics at all — a preview has no accuracy, not an accuracy of zero. The
  same principle a run that is given up on already followed.



- **A broken loop no longer blames the loop that follows it.** An error raised
  in the scope around a loop is inherited by the rows the loop produces —
  a request that failed before the loop is the reason every one of its rows is
  wrong. But a finished loop's errors are merged into the block's flat list so
  the run reports them exactly once, and that list was also what a *later*
  sibling loop inherited: a broken request in the first loop wrote itself onto
  every row of the second, which had run perfectly. Errors travel down into a
  loop, never sideways from the loop before it.

- **A request that reports its time twice no longer appears to have taken twice
  as long in JUnit.** Nothing stops a flow naming the `Time` intrinsic more than
  once for the same request — under its own name and under a `[Reports]` alias,
  or under two aliases — and every one of those columns holds the same
  milliseconds. The writer added them up. Totals are now collected per step, so
  a request spends its duration once; two *different* requests in a row still
  each spend their own.


- **A request written `repeat` *and* `retry` could hide a failure entirely.**
  Hurl reports every attempt at a request, and PaperBoy keeps only the one that
  counts: a poll that answered "pending" twice and then succeeded is one
  request that passed. The attempts to throw away were identified as "another
  result for this entry follows, and the entry is retried" — which is also true
  of the last attempt of a *repetition*, so with `repeat: 3, retry: 2` a
  repetition that exhausted its retries was quietly replaced by the next
  repetition's opening attempt. The failure vanished from the run, the report
  and the exit code, under exactly the options someone chose in order to be
  thorough. Attempts are now told apart by what the runner announces as it
  makes them, so a retry is a retry and a repetition stands on its own. Where a
  repetition did fail, the row is now built from *that* attempt rather than
  from whichever one passed, so the cells no longer show a `200` beside an
  error reporting a `500`.

- **`--fail-under` no longer fails a run that scored exactly what it asked
  for.** The comparison was made on the computed percentage, and `23 / 40` is
  `57.49999999999999` in floating point — so `--fail-under 57.5` blocked a
  release for hitting its target precisely, and said so in the only words it
  had: "accuracy 57.500000% — UNDER the required 57.500000%". The threshold is
  now held to the decimal it was written as, and the comparison is done in
  whole numbers on both sides.

- **A dry run of a broken report no longer produces a clean JUnit document.**
  Resolving a request happens before one would be sent, so `--dry-run` really
  can fail — and because every projected case is written as `<skipped>`, which
  carries no error, the failure was attributed to a row that then said nothing
  about it. `-o report.xml` reported `errors="0"` for a report that could not
  run at all. A dry run's errors are now carried by the run's own case, and the
  skipped case says which row they belong to.

- **Two report rows with the same name can no longer hide each other in JUnit
  output.** Colliding case names were already renamed `#1`, `#2` — but the name
  that renaming invents is one a row can already have (a suite holding `same`,
  `same` and `same #1` produced `same #1` twice), the run's own case was named
  after the suite *after* the rows had been made unique, and names that differ
  only by a tab or a control character are the same name to an XML parser.
  Since CI systems key a case on its name and keep the first of a pair,
  each of those hid a result. Names are now made unique as the consumer finally
  reads them, the run's case is named alongside the rows, and where the rows
  themselves say why there are two of them — two comparison clauses, two `ENVS`
  targets — the case is named for that rather than counted off, so it keeps its
  identity in a CI history.

- **A request that never sent is now named by its alias in the errors list.**
  A `REPORT REQUEST Ping AS ping` that failed before any attempt was made was
  reported under the request's name rather than the alias, so a request invoked
  twice under two aliases produced two identical error lines and left the
  reader to guess which step each came from.

- **A blank answer no longer adds an untitled row and column to the confusion
  matrix.** A scored row whose answer cell came back empty was labelled with
  the empty string, so the matrix grew an axis entry with no name — which reads
  as a rendering fault rather than as a result. It is now named `(no answer)`,
  parenthesised so it cannot be mistaken for a literal answer of the same
  words. The naming happens where every reader of a label already looks, so the
  matrix, the HTML/JSON/xlsx exports and the click-a-cell drill-down all agree
  on what the bucket is called and clicking it still returns exactly the rows
  it counted.

- **A report written on Windows can be opened on Linux.** The collection and
  output paths a report stores are deliberately relative, so that a report and
  the collection it binds to stay a working pair when the workspace is handed
  to someone else or committed. They were written with the host's own
  separator, so a report saved on Windows said `apis\\billing.hurl` — which on
  Linux is not a path into `apis/` but a single filename with a backslash in
  it, and names nothing. The walk-up form (`../apis/…`) already forced forward
  slashes for exactly this reason; now every relative path a report stores
  does. Absolute paths are left in the host's spelling, since they name a
  location on one machine and are shown to the user as such.

- **A file whose path arrives with a trailing `/` can be saved on Windows.**
  `collection.hurl/` and `collection.hurl` name the same file to a reader and
  two different things to the kernel, so a trailing separator is stripped
  wherever a path enters the app. That strip looked for the platform's
  *preferred* separator — a backslash on Windows — and so missed a trailing
  forward slash on the one platform that accepts both, leaving a perfectly
  ordinary collection unable to save, re-read or revert, with an error about a
  directory that is not one. Unix is unchanged, where a backslash is an
  ordinary character in a filename and must stay one.

- **Windows builds get past `hurl`'s unreachable icon, and `paperboy.exe` now
  has an icon of its own.** `hurl` 8.0.1's build script embeds a Windows icon
  from `../../bin/windows/logo.ico` — a path that resolves only inside hurl's
  own git checkout, and the published crate ships nothing outside its own
  directory. It is not conditional, so every Windows build of anything
  depending on it ends at `RC2135: file not found` and a panicked build script;
  `cargo install paperboy` on Windows could not have worked, which nothing had
  noticed because nothing had ever compiled PaperBoy on Windows. Upstream has
  fixed it (hurl#5207) but not released it. The release and CI builds supply
  the file the build script is reaching for, and supply **PaperBoy's** icon
  rather than fetching hurl's, since the resource is linked into the finished
  executable and would otherwise put the Hurl logo on `paperboy.exe`. Building
  from source needs the same one-line workaround until hurl 8.1.0, and the
  README gives it; the prebuilt binary is unaffected.

- **The macOS build runs on a Mac that has never seen Homebrew.** The released
  binary was linked against Homebrew's keg-only libxml2, baking an
  `/opt/homebrew/opt/libxml2/lib/libxml2.16.dylib` path into it — a location
  present on the build machine and on no user's Mac, where it would have failed
  at launch with a missing library. It was meant to be linked statically, and
  the build asked for exactly that — but Homebrew's bottle contains no
  `libxml2.a` at all, and pkg-config only emits a static directive when it can
  see one, falling back to an ordinary dynamic link without warning. The
  setting had therefore never done anything. Supplying the archive would not
  have helped either: Apple's linker has no `-Bstatic`, so a `-lxml2` against a
  directory holding both files takes the `.dylib` regardless. macOS ships
  libxml2 itself, but the SDK carries only its
  headers and a linker stub and no `pkg-config` file, so nothing could find the
  copy that is guaranteed to be there; the build now writes that file and links
  `/usr/lib/libxml2.2.dylib`, a path every Mac has. The release gate no longer
  only rejects a Homebrew path but requires the system one, so a build that
  silently stops linking libxml2 cannot read as a pass.

## [0.6.5] - 2026-09-23

### Fixed

- **A report written over a run that was given up on is back in report order.**
  Its rows are harvested as they *finish*, so under `PARALLEL` they arrived
  scrambled and nothing downstream sorted them — the report came out in
  completion order. That broke the one property that makes `PARALLEL`
  trustworthy (a report is the same at any degree) at exactly the moment
  someone is squinting at it, and made two stopped runs of the same corpus
  undiffable. Rows, and the per-row errors beside them, are now laid back into
  the canonical order before the report is written.
- **Nothing follows `run_finished` on the `--progress-json` stream.** Between
  the terminal event and the process exiting, a straggler row landing in the
  sink was still announced — the stream's one promise broken from the other
  end, and a consumer that finalises its state on `run_finished` would either
  throw or silently mis-record. `Progress` now latches: the terminal event is
  the last line, unconditionally.
- Sub-second grace periods no longer render as `within 0s` in the wind-down
  warning. Only reachable from a test today, since `--grace` takes whole
  seconds.


## [0.6.4] - 2026-09-23

### Added

- **The cell drill-down popup's text is selectable.** Opening a result cell to
  read a 200-line response body and then being able to copy only the whole of
  it was not selecting. Drag with the mouse to select, Alt+Drag to add a second
  region, `Shift`+arrows to extend from the keyboard, release to copy — the
  same gestures the panes behind the popup already answered to, so the popup is
  no longer the one place where the mouse stops working.

### Fixed

- **A click below the last row of a filtered result grid selects nothing.** The
  bounds check counted *all* the result's rows rather than the visible ones, so
  with a row filter up, clicking the empty space under the grid moved the cell
  cursor onto a row that wasn't on screen. The cursor is a visible-row index
  everywhere else; now it is here too.

### Changed

- `tui-panel-select` 0.2: the drag-to-select gesture in the popup is now driven
  by the crate's own `MultiSelectPanel::handle_mouse` instead of being wired up
  here. The report and main views keep their hand-written wiring, because there
  the selection spans several panels and the clearing and copying are decisions
  above any one of them.


## [0.6.3] - 2026-09-23

### Added

- **A headless run can be stopped without losing it.** `Ctrl-C` (or `SIGTERM`)
  during a report run no longer kills PaperBoy where it stands. It winds the
  run down instead: no new rows are started, the rows already in flight finish,
  `CLEANUP` runs, and the `-o` outputs you asked for are written and marked
  partial. The principle is the one the part-written output set already
  followed — the files are faithful renderings of a run that really happened,
  one level up.

  The order matters more than any single piece of it:

  | Step | Why |
  |------|-----|
  | Stop claiming rows | The switch is read where a row is *claimed*, so up to five live HTTP calls under `PARALLEL(5)` finish whole rather than being abandoned mid-upload. Work already paid for is kept. |
  | Run `CLEANUP` | The one that would actually bite. `CLEANUP` deletes sessions and releases locks; an interrupt that skipped teardown would leak them against a real service — worse than no interrupt handling at all. Every block returns on its ordinary path, so teardown is not a special case. |
  | Write the outputs, marked partial | A report that silently looks complete while covering 60% of the corpus is a trap. |
  | Exit `4` | "I was told to stop" is not "your API is broken" (`1`) and not "steps were skipped" (`3`). |

- **Partial reports say so in every format.** `ReportResult` now carries
  `partial` with `rows_completed` and `rows_planned`: a `PARTIAL` banner above
  the HTML (before the toolbar and the metric cards, so it is read before the
  numbers are), `"partial": true` plus both counts at the top level of the
  JSON, a final `PARTIAL,37 of 120 rows ran` record in the CSV (a row, not a
  comment — `#` is data in CSV, and a spreadsheet shows the last row as readily
  as the first), a bold amber row under the XLSX summary, and the PDF title.
  `partial` is *always* present in the JSON, so a consumer can test for it
  without knowing which build wrote the file.

- **`--grace SECONDS`** (default `30`) bounds the wind-down. If rows are still
  in flight when it expires, PaperBoy gives up on them and writes the report
  from the rows that did finish — a degraded rendering, without the metrics and
  ground-truth scoring that can only be computed over a complete run, and
  carrying a warning that `CLEANUP` may not have run. A **second** interrupt
  skips even that and exits `130`: the escape hatch for a `CLEANUP` hanging on
  the very service that stopped responding.

- **`--stop-on-stdin`** adds an explicit, cross-platform stop channel: a line
  reading `stop` on stdin begins the same wind-down, and so does EOF. Signals
  are awkward on Windows, where there is no `SIGTERM` to send a child process,
  and a caller already reading `--progress-json` from stderr gets a
  bidirectional protocol by adding one flag. Opt-in precisely because EOF
  counts, and most CI runners start processes with stdin already closed.

### Changed

- **`--progress-json` reports interruption rather than ending in silence.** A
  new `run_stopping` event names the trigger and the grace period, and
  `run_finished` gained `interrupted`, `partial`, `rows_completed` and
  `rows_planned`. The terminal-event promise stays unconditional: a stopped run
  ends with `run_finished` carrying `exit_code: 4`, never a silent EOF.
- Exit codes, a documented caller contract, gained `4` (stopped) and `130`
  (stop repeated, so forced).


## [0.6.2] - 2026-09-23

### Added

- **`--progress-json`: real-time run events for a program driving PaperBoy.**
  A headless report (`-r`) can now stream its progress as newline-delimited
  JSON on stderr — one object per line, flushed as it happens — instead of the
  human `done/total` counter. It is what an application embedding PaperBoy
  needs to show a live grid: the same picture the TUI and GUI draw from the
  same per-row hook, without parsing prose.

  Five events, each carrying `schema` (the stream version, so a consumer can
  refuse a newer PaperBoy rather than silently mis-read it):

  | Event | When |
  |-------|------|
  | `plan` | Once, after the projection pass and before anything is sent: `total` rows and the `columns` they will fill, so the empty grid can be drawn up front. |
  | `row_started` | A row's requests are in flight. Several are live at once under `PARALLEL`. |
  | `row_completed` | A row is finished: its `cells`, `ok`, and the `errors` *that row* raised. |
  | `output_written` | Each `-o` file as it lands (or fails), so a consumer knows which of a part-written set exist. |
  | `run_finished` | Last line: `warnings`, `skipped`, `errors` and the `exit_code` the process is about to exit with. |

  Every event carries `path`, the row's structural identity (`"0.3"`,
  `"0.1.2.0"`, `""` for a report with no loop). It is assigned before the run,
  and is unique and stable however `PARALLEL` workers interleave. Row events
  also carry `row_index`, the slot that row occupies in the projected grid —
  and, for a report that doesn't collapse an `ENVS` comparison, the index of
  its row in a `-o out.json` report. That is what makes the live grid and the
  finished file explicitly linkable: a consumer can hold a cheap live grid and
  read the full values from the report at the end.

  Progress stays cheap on purpose: `DETAIL` and `IMAGE` columns (the ones an
  author has already marked as drill-down content, a raw response body among
  them) are named in `plan` as `withheld_columns` and left out of every row,
  as is any cell over 4 KB (named in that row's `withheld`). The same bytes
  are already going to the report file.

  `--progress-json` replaces the human progress counter rather than
  interleaving with it, and suppresses the decorative summary when that would
  also land on stderr (`-o -`), so the stream is nothing but events.

  `run_finished` is emitted unconditionally. A fatal *setup* error — an
  unreadable collection, a mistyped `--param`, a validation failure — produces
  no `plan` and no rows, but still closes the stream with `run_finished`,
  `exit_code: 1` and the diagnostic in `errors`, so the promise of exactly one
  terminal event holds for every run that starts, and a consumer never has to
  read prose to learn why a run didn't happen. (A command-line *usage* error
  is the exception: it is rejected before PaperBoy runs.)

  `--dry-run --progress-json` streams the projected grid in full — `plan` and
  a `row_started`/`row_completed` pair per row, cells included — without
  sending a request, so a consumer can draw the grid, or exercise its own
  parsing, before committing to a real run.

### Changed

- `RowEvent::Completed` now carries the errors raised while producing the row
  alongside the row itself. The result-level error list is flat — it says that
  something failed, not which slot to paint red — so a streaming front-end had
  no way to tell a finished row from a finished-and-broken one until the whole
  run was over.


## [0.6.1] - 2026-09-23

### Fixed

- **A report's run settings ignored the keyboard when opened from the
  workspace tree.** `r`/F5 on a report row in a Workspace tab runs the report
  the tree has selected, and a report that declares `PARAM`s stops at its
  questions first — but those keys leave focus on the tree, and the report key
  map was only reached while the report *body* held focus. The box came up over
  the report and then watched the arrow keys walk the tree behind it, so a run
  could be started against values the user had never been able to change. The
  run settings now take the keyboard from whichever pane put them up, and hand
  it straight back to the tree on Esc.

- **A still run with failures ran two phrases together.** The movement line
  read "Movement Nothing movedStill wrong 33": its separators hung off the
  *figures*, and "Nothing moved" is a phrase with no figure to hang one off, so
  the next label arrived flush against it. The gap now belongs to the segment
  that follows.

- **The results grid's pinned band could be highlighted, but copied the rows
  behind it.** The metric summary and the column headers are painted *over* the
  scrolling panel, so the panel's first line is the first data row — a click
  measured against the whole pane landed as many rows too far down as there
  were pinned lines. Dragging across the summary therefore highlighted the
  summary and put a data row on the clipboard, and on a scored report (which
  pins a line per ground-truthed column) clicking a cell selected a row several
  below the one under the cursor. Clicks are now measured against the rows that
  actually scroll; the pinned band highlights nothing, because there is nothing
  there the panel could copy.

- **`y` over the results grid dropped the column names and the score.** It
  copied the panel's own text, which is the data rows alone, handing over a
  block of values with nothing saying what any column was. The copy now leads
  with the pinned band, exactly as the pane reads on screen.

- **A long answer wrapped the run settings' hint in half.** The Binding panel's
  summary named the key to change the answers *after* listing them, so one long
  path was enough to push "p to change" over the line ending — arriving as
  "p to" on one row and "change" on the next. The hint now sits with the label
  it belongs to ("Run settings (p to change): …"), where only the values wrap.


## [0.6.0] - 2026-09-18

### Added

- **`-o` is repeatable: one run, several output formats.** `paperboy -r
  report.trail -o out.html -o out.json` runs the requests **once** and renders
  the same result to every format asked for. It is what an application
  embedding PaperBoy needs — a rendering to drop into its own UI and a
  structure to parse alongside it — where running the report twice risked two
  answers that disagreed, took twice the traffic, and left no way to say which
  was the real one. `-` may be given at most once (two formats down one pipe
  would interleave into neither of them), the same path twice is refused as the
  typo it almost certainly is, and every requested format is checked *before*
  any request goes out, so a misspelled extension costs nothing rather than a
  full run. If one file can't be written the rest are left in place and the run
  exits `1`: they are faithful renderings of a run that really happened.

- **`--param NAME=VALUE` sets a report's declared `PARAM`s from the command
  line.** Repeatable, and documented in half a dozen places already — including
  the error a required parameter raises ("set it before running (--param
  NAME=…)") — but never actually implemented: the headless runner passed an
  empty set, so a `PARAM` could only ever take the default written in the
  `.trail`, and one with no default made a headless run impossible. It is now
  the answer to "one report, run against a different folder each time": a
  caller shelling out to PaperBoy passes `--param CASES_DIR=./batch-07` and the
  `FOR … IN FOLDERS "{{CASES_DIR}}"` loop follows, with the file left untouched.

  The value beats the declared default, is split on the *first* `=` only and
  taken verbatim afterwards (a path may contain `=` and may end in a space), and
  is held to the declaration's own rules — a `CHOICE` must be one of its
  options, a `NUMBER` must parse. A name the report doesn't declare is a setup
  error naming the ones it does, rather than a value that silently does nothing:
  the usual way a scripted command line drifts from the script it calls is that
  a parameter gets renamed, and the run would otherwise go on quietly using the
  default the caller believed it had replaced. Malformed arguments exit `2`
  (clap's "you invoked me wrongly"), an undeclared name exits `1`. The values in
  force are echoed in the run's header block, so "which folder did last night's
  run actually look at?" is answerable from the log rather than from the calling
  shell's history.

- **`AS` now names a step on a plain `REQUEST`, not just `REPORT REQUEST`.** A
  *step* is one execution of a request, and its name — not the request's name —
  is what identifies it. `REQUEST auth/session AS sess` is now legal, and `AS`
  may be written on either side of `USING(…)`, as it already could on a reported
  request. With no `AS`, the request's leaf name is used.

- **PaperTrail now checks that every step can be named, and that a name
  identifies one step.** Running the same request twice in one block without
  naming the two invocations is reported rather than silently treated as one
  thing, and a request whose name can't be an identifier (an imported
  `43_ocr_result`, say) is told to carry an `AS`.

  Uniqueness is lexical: a name must be unique along any one path from the top
  of the flow to the statement, which is exactly the set of steps a reference
  can see. Two sibling loops may therefore each contain a `CreateSession`, and
  may each report `AS Liveness` so that both halves fill one shared set of
  columns — a column is identified by its name, not by which statement filled
  it. A nested block may not reuse a name from a block enclosing it.

- **A capture reference can now say which step it means: `{{step.var}}`.** Two
  requests that both capture `token` used to leave only one of them reachable —
  the chain is flat and last-writer-wins, so `{{token}}` silently meant whichever
  ran most recently. `{{login.token}}` reaches that step's copy regardless.

  Qualified names are resolved in PaperTrail's own text — `USING(…)` values,
  assignments, computed columns — and are never handed to Hurl, whose expression
  grammar has no dotted path. Requests stay ordinary Hurl, runnable on their own
  outside any flow.

  Both halves are validated: the step must be one visible from where the
  reference is written (the same lexical scope rule as step names, so a
  reference cannot reach sideways into a sibling block, nor back at itself), and
  it must be a step whose request actually declares that capture.

- **`GRAPH … END` regions: order from dependencies, not from written order.**
  Inside a region PaperTrail reads what each request needs — the variables its
  Hurl entry interpolates *after* its `USING(…)` overrides are applied, so an
  override that replaces a URL or body takes the references it held with it —
  and what each produces: its captures, and the values its `# [Gen]` rows
  compute. It runs the ordering those imply. Writing the login after the
  request that needs its token now works, because the region says the graph is
  what is meant and the text is just where it was typed.

  A region can be named (`GRAPH release`) so that a run can be asked for part
  of it. It is otherwise transparent: wrapping an existing block in `GRAPH …
  END` changes the order requests are sent in and nothing else. The same rows
  come out, with the same columns, because a region is not a new kind of row —
  its `REPORT` cells merge into the enclosing block's row exactly as if the
  statements had been written inline.

  Two things are errors rather than guesses. A cycle — two requests each
  waiting on the other — stops the run before anything is sent, because the
  author has just said written order is not the specification, so falling back
  to it would be the one answer guaranteed to be wrong. And a bare `{{token}}`
  inside a region where two steps both capture `token` is ambiguous for the
  same reason: outside a region last-writer-wins has a written order to mean
  something, and inside one it does not. Qualifying it (`{{login.token}}`)
  says which.

- **`--targets a,b` runs part of a report.** The named steps and everything
  they transitively depend on are kept, and the rest of the flow is dropped
  before the run starts — so `--dry-run --targets` shows exactly what a real
  run would do. A target that no region declares is an error, not a silent
  empty run.

- **`--dry-run` lists a region's steps by depth.** Steps that nothing blocks
  are shown first, then the steps those release, and so on, which is how you
  check the shape of a region without sending anything. The grouping is a
  description of the graph, not the schedule: execution still takes each step
  as soon as it is ready.

  `PARALLEL(n) GRAPH` caps how many steps may overlap (see below).

- **`DEPENDS` states an edge the data does not show.** Inference can only see a
  value flowing from a capture to a reference, and real dependencies exist that
  leave no such trace: uploading a document that a later request fetches by an
  id it held all along ties the two together with nothing passing between them.
  Written order used to carry that by luck. `REQUEST dfa/result DEPENDS upload`
  says it, as a comma-separated list of step names.

  A declared edge is added before the inferred ones, so a step named by both
  keeps the reason the author wrote down. Depending on a name no step carries,
  or on itself, is an error. `DEPENDS` outside a `GRAPH` is also an error:
  written order already is the order there, so accepting it would let it look
  like it had done something.

- **Clauses may be written in any order, and gathered into a group.** `AS`,
  `DEPENDS`, `USING`, `RESPONSE`, `SHOW` and `HIDE` are now accepted in any
  order and each at most once, and a long statement may put them in brackets
  opening on the statement's own line:

  ```
  REQUEST dfa/result AS result (
      DEPENDS upload, session
      USING(query.id = "{{session.id}}")
  )
  ```

  Saving writes them back in one canonical order, so a file's shape doesn't
  depend on the order its author happened to type.

- **`CLEANUP` runs a request at the end of its block, in reverse dependency
  order.** It is written where it belongs — next to the thing it undoes — and
  deferred to the end of the flow, or to the end of each iteration inside a
  `FOR`. What it depends on is read from its own data references, so a logout
  holding `{{login.token}}` runs after everything else that needed the login,
  and before nothing.

  A cleanup whose dependency never succeeded is skipped: there is nothing to
  undo. A cleanup that *fails* is a warning, not an error — a teardown failing
  is nearly always a consequence of the real failure, and reporting it as a
  second error buries the first.

- **A step whose dependency failed is skipped rather than run.** Sending a
  request that is guaranteed to fail wastes a call and produces a second,
  misleading error. The skip is recursive — anything depending on a skipped
  step is skipped too — and each skipped step's row records which step it was
  waiting on, so the report says why it is empty instead of just being empty.

- **`PARALLEL(n) GRAPH` now overlaps steps, taking each the moment its
  dependencies are done.** Not wave at a time: waves are how the plan is
  *explained*, not how it runs, and holding a ready step back because a sibling
  at the same depth is slow would make a region cost the sum of its slowest
  member per depth — the cost the feature exists to remove. A degree is a cap,
  so a chain still runs one at a time however high it is set.

  Concurrency does not show in the output. Rows, cells, column order and the
  order errors are reported are merged in plan order, not completion order, so
  a report reads identically at any degree. Steps running at the same time also
  cannot see each other's captures: a step is handed its ancestors' values and
  nothing else, which is the same visibility rule a sequential region already
  had.

- **`--shuffle` varies the order among steps that may run in any order, and
  prints the seed.** A `GRAPH` is a *claim* that the declared and inferred
  edges are the complete set, and that claim cannot be verified. It can be
  falsified. With the default earliest-written tie-break, a missing edge is
  masked forever — written order quietly supplies the ordering the graph
  forgot, and the gap surfaces the first time something unrelated changes.
  Picking at random among the ready steps turns that latent hazard into a
  failure now.

  Seeded so the failure is reproducible rather than intermittent: the seed is
  printed on every shuffled run, and `--shuffle=SEED` replays it exactly. This
  is the path `go test -shuffle` and RSpec's `--order random` take for the
  identical problem. Shuffling only reorders steps that are *ready*; it is
  never licence to run a step before what it depends on.

- **Exit code 3 means "ran, but incomplete".** A run that skipped steps now
  exits 3 rather than 1. It implies 1 — a skip only ever follows a failure —
  and adds that the run did not cover everything, which is the difference
  between a release check that found a problem and one that never got far
  enough to look. The summary gained `Warnings` and `Skipped` lines, and the
  README now documents the exit codes, which it never did.

- **A report can now carry its own requests, in a `REQUESTS` section.** Plain
  Hurl, last in the file, after which `paperboy -r health.trail` runs with no
  `# collection:` line and no sibling `.hurl` file at all — the single-file
  monitor that a container image can hold one copy of. The section is kept
  verbatim, so the editor never reformats someone's Hurl, and it is split off
  before the flow grammar sees the text, so neither parser can be confused by
  the other's syntax. A flow may embed *and* reference a collection; both sets
  of requests are then available and a name declared by both is an error,
  because a reference has to mean one thing. An embedded request nothing calls
  is a warning — dead text in the one file that was supposed to be
  self-contained.

- **A JSON request body can now be laid out again: `p` in the main view,
  `Alt+P` in the request editor, and a **Format** button in the GUI's Body
  section.** A body pasted from a log or a browser's network tab arrives as one
  long line, and until now the only way to read it was to re-indent it by hand.

  The body is *not* round-tripped through a JSON parser, because four things a
  PaperBoy body is allowed to contain would not survive that: `//` and `/* */`
  comments (stripped), a bare `{{ TEMPLATE }}` standing where a value goes
  (`{"n": {{ COUNT }}}` isn't valid JSON, but it is a valid request), number
  spelling (`1.50` and `1e3` would come back `1.5` and `1000.0`, and a 19-digit
  id would lose its last digits to a float), and duplicate keys (a map keeps
  one). Instead the text is re-indented in place: every token is copied byte for
  byte and only the whitespace between tokens is rewritten, so key order,
  comments, templates and number spelling all come back exactly as written.

  The result is checked against the original before it replaces anything — same
  wire body, same comments — and a body that isn't JSON is refused with a
  message rather than mangled, so a GraphQL query or a form-encoded string is
  safe to press the key on. In the editor the cursor stays on the character it
  was on, and one Ctrl+Z puts the old layout back.

- **Captures are now visible — twice, because there are two questions about
  them.** `[Captures]` pulled values out of a response and fed them to the next
  request, and nothing ever showed what they were. Two views now answer the two
  different questions:

  - **"What did *this* request capture?"** — a **Captures** tab in the Response
    pane (both front-ends), listing the snapshot that request took when it last
    ran. A capture that has since been overwritten by a later run is marked
    *superseded*, so a stale figure can't sit there looking current.
  - **"What is `{{ VAR }}` worth *right now*?"** — the terminal UI's `v` popup,
    retitled **Variables**, and a matching **Variables** tab in the GUI's
    Environments panel. Both list the bound environment's variables and the live
    capture pool for the active tab, one after the other, in the order
    substitution applies them.

  This also fixes a view that was giving a wrong answer. Substitution reads the
  environment's variables *overridden by* the capture pool, but both front-ends
  listed the environment's rows and nothing else — so a captured `access_token`
  left the environment's row displaying a value that was **not** the one being
  sent. Such a row is now marked as overridden, with the winning value listed
  beside it.

  Captured values are masked by default (`m` in the terminal UI, a **Reveal**
  toggle in the GUI): a capture is very often a bearer token and, unlike an
  environment variable, carries no "secret" marking to go by. Copying still
  yields the real value. Values computed by `# [Gen]` are never listed, for the
  same reason the request preview refuses to substitute them into view.

  `v` now also opens on a tab with no environment loaded — previously the one
  case it refused, and the case where captures are the only variables there are.

### Changed

- **An environment now belongs to a tab.** PaperBoy used to have two layers: one
  environment activated app-wide, and optionally a second one *linked* to a
  collection, whose values won on a key collision. Both applied to a run, which
  meant reading a substituted value required knowing which of two environments
  had supplied it, and there was no way to have two tabs on two different
  environments at once — the thing people actually wanted the two layers for.

  There is now exactly one environment per tab. `a` in the Environments panel
  (and double-click, or right-click → Activate, in the GUI) sets the active
  tab's environment and nothing else's; every other tab keeps what it had. Open
  the same collection in two tabs and you can run it against staging and prod
  side by side.

  The 🔗 that joined a tab's title to its environment is gone with the layer it
  named — there is nothing to link when a tab simply *has* an environment — and
  the title now uses the same dim middot the Environments panel's own title
  does. The Glossary drops the icon with it.

  **Migration is automatic and nothing is lost.** A session saved by an earlier
  build hands its app-wide environment to exactly the tabs that had no linked
  environment of their own — which is precisely the set that was substituting
  from it — so a restored session substitutes what it did before. The state file
  stays readable by older builds.

- **A report bound to a collection no tab has open no longer inherits an
  environment.** Its base environment is the one on the tab holding that
  collection, and with no such tab there is none. Name it explicitly with an
  `# environment:` directive (or a `FOR … IN ENVS` loop, which already named its
  environments) to pin it down regardless of what is open.

- A dropped step name and where it was legible are one type rather than two
  structures every reader had to remember to combine, and a step's values now
  carry how each came to be rather than travelling beside a second map that
  said so. Both pairs had already failed in the same way — a reader that took
  one half and not the other — so the halves no longer exist to be taken
  separately. `Produced` lives in its own module precisely so that its fields
  can be private: within one file, "these are always written together" is a
  habit, and a habit is what went wrong.
- Column metadata (`STATISTICS`, `IMAGE`, `TRUTH`, `DETAIL`) is gathered by a
  single walk of the flow rather than four near-identical ones, and merged into
  the resolved columns by a single rule rather than two copies of it. The four
  walks had already drifted apart once: `SHOW(…)` contributes statistics only
  (a `SHOW` field has nowhere to write the other three), and a role clause's
  `BASELINE(…) SHOW(…)` likewise. Both asymmetries are now stated once, and
  pinned by a test, instead of being implicit in which of four functions
  happened to have the arm.

- **The GUI's "this request is running" marker now turns.** It has always been
  a circle-notch — the ring-with-a-bite-out-of-it every spinner is drawn from —
  but it stood still, which reads as a broken ring rather than as work in
  progress. That mattered most in the PaperTrail report generator, where the
  `done/total` counter beside it only moves when a request *finishes*: a run
  waiting on one slow endpoint looked frozen at exactly the moment a user wants
  reassurance that it isn't. Running rows in the report's results grid animate
  too, which they did not before.

  The ring is *painted* rather than spun as text. Rotating the real glyph looks
  right in a screenshot but jostles in motion, because the text pipeline rounds
  a glyph's position to a whole physical pixel before applying its angle — and
  a glyph spun about its own middle has to walk its corner around a circle to
  stay put, so it hops a pixel at a time instead of turning. A stroked arc is
  rounded nowhere and turns at sub-pixel precision. Its geometry was measured
  off the icon font so it sits among the still icons as if it were one of them,
  and it reserves exactly the width a real icon would: every glyph in that font
  is one em wide, which is what stops a request row from shifting sideways as
  its marker goes scheduled → running → finished.

### Removed

- **The `p` "link environment to collection" picker, and the linked/active
  distinction it existed to set up.** With one environment per tab there is
  nothing to link: `a` is the whole gesture. The GUI's "Linked" button and its
  link/unlink context-menu items are gone for the same reason.

- **The shadow-warning icon (`!`) beside a substituted value.** It marked a
  value the linked environment had overridden. With a single environment per
  tab a key is defined once or not at all, so there is nothing to shadow and
  nothing to warn about.

### Fixed

- **Three GUI labels drew tofu boxes where an icon belonged.** "＋ Add assert"
  and "＋ Add capture" used a full-width plus (U+FF0B), and the Postman key
  help said "Settings → API keys" with an arrow (U+2192); egui's bundled fonts
  carry none of the three. Rather than patch three rows, the GUI now maps
  every string it shows through a substitution table that swaps a character no
  bundled font can draw for the icon that means the same thing. The shared
  string table is untouched, so the terminal UI keeps the plain characters —
  a terminal renders them from the user's own font. A test sweeps the whole
  table, in all three languages, and fails if any string reaches the GUI
  carrying a character it cannot draw, so this class of bug cannot come back.

- **A multi-line value in the GUI's report results grid showed a tofu box.**
  A cell that has to fit a response body onto one row marks each collapsed
  line break with a symbol, and that symbol was `⏎` (U+23CE) — which none of
  the fonts egui bundles carries, so what the grid actually drew was an empty
  rectangle. It now uses a glyph from the icon font the rest of the GUI draws
  from. The terminal UI is unaffected and keeps `⏎`: a terminal's own font has
  it.

- **The GUI's status dots rendered as empty boxes.** The coloured dot beside
  each entry in the substitution legend asked for `●` (U+25CF). Of the fonts
  egui bundles only Hack carries that character, Hack is the *monospace*
  family, and a proportional label does not fall back into it — so the legend
  showed a row of tofu boxes rather than the colour key it exists to be. The
  icon font the rest of the GUI draws from has no solid disc at text size
  either, so the dots are now *painted* rather than typed: a disc is a centre
  and a radius, needs no font at all, and can be sized to the text beside it.
  The terminal UI was never affected — a terminal's font has the glyph.

- **`--postman-import -o ./API` works again.** `-o` carried a
  "requires `--report`" rule, so every Postman download that named a
  destination — including the one in `--help`'s own examples — was rejected
  before it started, with a usage message demanding a report the command has
  nothing to do with. `-o` now accepts either headless mode and is refused only
  when neither is present. Passing it more than once to `--postman-import` is
  an error rather than a silent "last one wins": a single download has a single
  destination.

- **The headless runner's documentation described the wrong function.** An
  earlier change inserted a helper into the middle of `report_cli::run`'s doc
  comment, so the entire description of the headless entry point — arguments,
  exit codes, output rules — was attached to a private seed generator, and
  `run` itself was left undocumented.

- **The GUI's **Compact** and **Reveal** toggles look like buttons when they are
  off.** Both were drawn with a control that frames itself only while selected,
  so an unselected toggle sat as bare text beside the framed **Copy** and
  **Probe** buttons next to it — reading as a label rather than as something
  clickable, and leaving the row looking half-rendered. They are now framed in
  both states, like every other toolbar toggle.

- **The build no longer refuses to start on Windows.** `build.rs`'s pre-flight
  check looked for bare `perl`, `make` and `cc`/`gcc`/`clang` filenames on
  `PATH`, which on Windows are `perl.exe` and friends — so every machine, however
  well provisioned, was reported as missing everything and the build was stopped
  before it began. The `PATH` walk now honours `PATHEXT`, and the checks that
  cannot be answered on an MSVC target are skipped rather than guessed: libxml2
  comes from vcpkg, `cl.exe` is found by cc-rs through the registry, and OpenSSL
  is built with `nmake`, which `openssl-src` finds the same way — none of the
  three has to be on `PATH`. `nasm`, which OpenSSL's MSVC build does expect
  there, is now advised about (a warning, never fatal), the libclang search
  knows about `libclang.dll` and LLVM's `bin` directory, and the install hint
  offers the vcpkg/winget/choco commands rather than an apt line.

- **The Windows build now gets told how to install libxml2.** On an MSVC target
  `libxml` consults vcpkg and nothing else, so the check is made against vcpkg's
  own tree: `build.rs` finds it the way vcpkg-rs does (`VCPKG_ROOT`, then
  `vcpkg integrate install` — never `vcpkg.exe` on `PATH`), works out the triplet
  vcpkg-rs will ask for (`x64-windows-static-md` by default, honouring
  `VCPKGRS_TRIPLET`, `VCPKGRS_DYNAMIC` and `crt-static`), and says which of the
  two is wrong: no vcpkg tree at all, or a tree without the port. The advice
  follows suit — bootstrap commands when there is no tree, and a
  `vcpkg install libxml2:<triplet>` naming the triplet actually wanted. The
  README gained a Windows section covering the same ground.

- `--targets` no longer misjudges where a pruned name was written when a
  `CLEANUP` above it has been removed. Position was counted as an index into
  `flow.nodes`, but removing a teardown shifts everything below it up a place,
  so a region recorded at index 2 was compared against a loop that had slid
  from 3 to 1 and "below" read as "above". A reference to a step no longer in
  the run went unreported and was handed back to be sent verbatim, and a
  teardown for a pruned step survived to be skipped at run time with an exit
  code claiming the run was incomplete. Position is now counted among the nodes
  pruning cannot remove, which nothing shifts.
- A `TRUTH` template is now read where it is written, like every other
  reference. Judging all of them against one flat set refused a run whose loop
  had its own live `gate`, over a name some region further down the file had
  dropped. Only the template that will actually be scored is checked — a truth
  a later statement overwrites for the same column is dead text, and refusing a
  run over one strands nothing.
- A `CLEANUP` whose value was minted by a `[Gen]` row now runs even when the
  same request also declared a capture for that name. The gate was read off the
  declared clauses, so the natural "mint an id, then read the server's
  canonical one back" create was treated as capture-gated: when the send failed
  the capture never fired, the minted id was the live value, and the teardown
  was skipped for a resource the request may well have created. The gate now
  asks which value actually answered — including for a step inside a `GRAPH`
  region, whose provenance now travels out of the fork beside the values it
  describes. A capture that *did* fire still gates on the step succeeding.
- `--targets` no longer drops a teardown, or refuses a run, over a name that was
  never in scope. Only top-level regions are pruned, so a pruned step's name is
  bound where its region is written — and a loop written *above* that region has
  its own, unrelated `gate`, which is exactly why step validation allows both.
  Handing the pruned name to every block alike removed a `CLEANUP release
  DEPENDS gate` whose own `gate` was alive, and reported a perfectly resolvable
  `{{gate.v}}` inside that loop as stranded, refusing the whole run.
- A `CLEANUP` written *above* the one it depends on is now dropped with it.
  Cleanups in one block all run when that block unwinds, so they are
  order-independent — but they were judged in one forward pass, which asked
  about `close DEPENDS purge` before `purge` had been dropped and then never
  asked again. `close` survived naming a teardown that appeared nowhere in the
  flow, to be skipped at run time with a warning pointing at it and its own
  resource left standing.
- A request's `# [Gen]` values are now threaded forward like its captures, and
  count as the step's outputs. They were computed, used for the send, and then
  dropped on the floor — so `{{sid}}` downstream kept resolving to whatever the
  environment was carrying, and `{{step.sid}}`, which validation explicitly
  permits, resolved to nothing at all. A `CLEANUP` reading a generated id also
  inferred no dependency on the step that minted it, because only captures were
  searched: with a stale `sid` in the environment the teardown deleted somebody
  else's live resource and reported success, while the qualified spelling of the
  same reference correctly skipped. A generated value now gates a teardown on
  having been *produced* rather than on the send having succeeded — it is known
  before the request leaves, so a create that failed after minting its id still
  lets the teardown run, which is exactly when the resource may need reclaiming.
- A dropped `CLEANUP` no longer drops a same-named one in a sibling scope. A
  step name means whatever it means in the block it is written in, and two
  sibling loops may each hold a `CLEANUP … AS gate` — step validation allows it
  precisely because neither can see the other. Recording dropped names in one
  flat set could not tell them apart, so pruning one loop's `gate` also removed
  the other loop's `release DEPENDS gate`, whose own `gate` was alive and well:
  a teardown silently dropped and its resource left standing, with the run
  still reading as green.

- An `ENVS` clause may name its environment through **anything in scope where
  it is written** — a parameter, a loop variable, an assignment, a capture —
  not only a parameter. The clause is resolved when the run *reaches* it,
  against everything then bound, so `BASELINE("prod-{{region}}")` inside a
  `FOR` has always worked; validation refused it anyway, on a rationale that
  was never true of the interpreter, and that error blocked the run in all
  three front ends. Every comparison whose sides are chosen per visit —
  region-by-region baselines, rolling pairs — was unreachable in practice.
  A reference nothing in scope can answer is now a warning, and only where the
  loaded environments' variable names are known, since an environment may
  supply the name itself.
- A plain `ENVS` loop written *inside* a comparison no longer erases it. A
  plain list compares nothing, so it cannot be a side of anything — but it was
  overwriting the side and the target it had inherited with its own
  environment's name, leaving every row unassigned. The comparison the report
  was written for then vanished from the output entirely: not a wrong verdict,
  no verdict at all.
- Two comparisons in one flow no longer share a baseline. Both clauses leave
  their own `ENVS` axis out of the row key — that is what lets a baseline and
  its candidate meet — so their rows land on the same key, and a collapse that
  indexed baselines by key alone kept whichever arrived first and measured the
  other comparison's candidates against a stranger, under a confident verdict,
  with the real baseline gone from the report. A row now records *which*
  comparison its side belongs to. Rolling pairs still share one identity, as
  they must: they are the same clause, told apart by the enclosing loop's key.

- A baseline snapshot taken before the row key changed is now refused outright
  rather than loaded and matched against nothing. Matching is exact key
  equality, so a stale file read cleanly, contributed no baseline to any row,
  and the report said `no baseline` as though none had ever been taken. The
  snapshot format carries a version; it is now `2`, and an older file asks to be
  retaken.
- A row produced under an `ENVS` loop that assigns no roles is no longer swept
  into somebody else's comparison. "Produced under a clause that assigns no
  roles" and "no side recorded" are different facts, and only the second may be
  guessed at by name — collapsing them let a plain `ENVS "a","b"` row be
  matched by name against an unrelated `BASELINE`/`COMPARISON` pair elsewhere in
  the flow and given a confident verdict it had no standing to receive.
- An ordinary step that refreshes a name is once again counted as producing it.
  "A request that has to be told a value is not the one that supplies it" holds
  of a request waiting on *its own response* — which is what a `CLEANUP` asks
  about its own dispatch moment — and of nothing else. An ordinary step captures
  long before any teardown runs, so the name is bound by then whatever bound it
  first; applying the exclusion to every statement dropped teardowns that read
  a perfectly well-supplied name.
- A binding written *below* a loop no longer vouches for a `CLEANUP` inside it.
  A loop body's teardowns run at the end of every iteration, so a name bound
  further down the page is not bound yet on any of them. The teardown survived
  pruning and went out with `{{sid}}` verbatim, once per item, with the run
  still reading as green.
- A `CLEANUP` that depends on a dropped `CLEANUP` is now dropped as well.
  Pruning recorded only dropped *steps*, so a teardown whose prerequisite had
  itself been pruned away stayed in the plan with a reference nothing could
  answer.
- A `TRUTH`, `STATISTICS`, `IMAGE` or `DETAIL` written inside a `GRAPH` region
  now reaches the report. A region is a scheduling device, not a scope, but the
  column collectors walked loop bodies and not region bodies — so the clause was
  dead text, and silently so, since a column with no metadata still renders.

- An environment that is a baseline in one comparison is no longer mistaken for
  one everywhere. A role is a position in a single comparison, not a property of
  the name: rolling pairs — `[("v1","v2"), ("v2","v3")]` against
  `BASELINE("{{A}}"), COMPARISON("{{B}}")` — make `v2` the candidate in one
  iteration and the baseline in the next. The collapse asked a set of names
  whether a row was a baseline, and asked that first, so the candidate row was
  filed as a baseline, its own pair lost its candidate, and the diff that was
  asked for came back as `no baseline`. Each row now carries the side it was
  produced on.
- Every `CLEANUP` the teardown sort cannot order is now refused, not just the
  members of the ring itself. Kahn's leftovers come out in arrival order, which
  throws away the well-formed edges *between* them, so a teardown two hops from
  a ring could be dispatched before the one it follows — whose verdict did not
  exist yet, so the reference was silently dropped and the request went out with
  `{{d.dkey}}` literal in its URL, counted as a success. A leftover is by
  construction downstream of a ring and could never have run.
- A `CLEANUP` reading a flat `{{tok}}` that only a refused ring could write is
  no longer fired at an older step's value — a destructive request aimed at a
  live resource belonging to somebody else, reported green. The same dependency
  spelled `{{a.tok}}` was correctly skipped, so the two spellings disagreed and
  the silent one was the dangerous one.
- A plain `ENVS "a","b"` loop is now part of the row key. Leaving the `ENVS`
  axis out is what lets a baseline and its candidate pair up, but that is true
  only of the loop assigning the *roles*; a plain list compares nothing. With
  both excluded, a comparison nested inside a plain `ENVS` loop collapsed every
  iteration onto one key, where a single baseline stood for the lot: each
  candidate was diffed against a stranger's baseline and labelled with that
  environment's name, while the other baseline's row vanished from the report.
  **Baseline snapshots taken before this change carry the old keys** and will
  not match rows from a plain `ENVS` loop; retake them.
- A `CLEANUP` that refreshes a name it was given is once again counted as
  producing it. "A request that reads a value is not the one that supplies it"
  is true of a request waiting on its own response and of nothing else: a
  rotate that reads the old `{{sid}}` from an assignment and captures a new one
  writes that name like anything else, and `--targets` was dropping the
  teardown that reads it — leaking the resource in silence, with the run still
  green. Assignments and parameters now count as binding a name too.
- A `CLEANUP` inside a loop body is no longer kept alive by one written outside
  it. A loop body is its own block: its teardowns run at the end of *every
  iteration*, while the enclosing block's run once the whole loop is over, so
  the outer capture has not happened when the inner one is dispatched. It went
  out with the placeholder verbatim.
- `--targets` no longer refuses a run over a `TRUTH` for a column the
  `columns:` directive never resolves. The directive *is* the resolved column
  set, so a flow truth whose column it omits — or renames with `AS` — is dead
  text that is never scored.
- An `ENVS` role named through anything but a parameter — a capture, a prelude
  assignment — now collapses. The run resolved the target against everything in
  scope, but the comparison re-derived it from the declared parameters alone, so
  it looked for the literal `{{setup.build}}` while the rows carried the real
  name and every comparison came back unmatched. The run's answer is carried out
  to the collapse instead of being guessed at twice. One written clause can name
  more than one target: `BASELINE("prod-{{region}}")` inside a `FOR` resolves
  afresh on every visit, so each text now carries the whole set of names it took
  rather than only the last. Keeping just the last measured the earlier
  iterations' rows against a stranger's baseline — and reported that comparison
  confidently instead of admitting there was no baseline to compare against.
- A `TRUTH` the header's `columns:` directive overrides is no longer checked by
  `--targets`. The header wins at evaluation time, so refusing a run over a
  template that will never be evaluated rejected a perfectly good report on the
  strength of dead text.
- A `CLEANUP` no longer counts as the producer of a name it captures twice. The
  old rule counted producers and excused the one under test, which a request
  capturing the same name in two places defeated — and which said nothing at all
  about a pair of teardowns each vouching for the other. Both fall out of a
  simpler rule: a request that has to be *told* a value is not the one that
  supplies it.
- `--targets` now checks a `TRUTH` template wherever it is attached — `REPORT
  "…" AS C`, `REPORT v AS C`, a `WITH` field, or the header's `columns:`
  directive. Only the first was checked, so the other three stranded in silence:
  the cell the truth names is gone, the placeholder survives substitution, and
  every row in the column scores `Untested` with nothing said about why.
- A `CLEANUP` whose request both reads and captures the same name no longer
  vouches for itself through pruning — nor, by surviving, for every sibling that
  reads that name. A request cannot answer its own `{{sid}}` out of its own
  response.
- A `CLEANUP` that depends on a member of a cycle is now skipped rather than
  sent with the reference still written `{{a.tok}}` in its URL. The cycle's
  members are marked before any teardown is dispatched, so the verdict holds
  whatever order the rest arrive in.
- A cycle among `CLEANUP`s is no longer *run*. Resolving the gate purely from
  what had already happened meant neither member of a ring could see the other,
  so nothing held either of them back and both were sent — a flat name falling
  through to whatever older step last stood in the capture chain, which is a
  destructive teardown aimed at somebody else's live resource. The report said
  none of them ran the whole time.
- `--targets` now reads a cleanup's `USING(…)` overrides when deciding whether
  pruning has stranded it. The collection entry alone got it wrong both ways: an
  override that replaced the text holding the reference had its teardown deleted
  and its resource leaked, while one that *introduced* a stranded reference was
  kept and dispatched with the placeholder on the wire.
- A cleanup can no longer be kept on the strength of a capture written by a
  sibling cleanup that the same pruning pass removes.
- A `TRUTH` template naming a step that `--targets` pruned is refused instead of
  scoring every row in the column `Untested` silently.
- A `CLEANUP` that reads a name a *sibling* cleanup captures now waits for that
  sibling. Cleanups run after every ordinary step in their block, so a sibling
  that captures the name writes it last and its value is the one on the wire —
  but the teardown was being ordered against an earlier producer and then sent
  against the sibling's resource.

  What a teardown *waits for* and what it is *gated on* are now answered
  separately. Ordering has to be settled before anything has run, so it can only
  ask which steps declare a name; the gate is re-resolved when the teardown is
  dispatched, against the step that actually wrote the value it is being handed.
  Deciding both up front was wrong in both directions: a sibling that was
  skipped wrote nothing, so gating on it abandoned a resource an earlier step
  had really made, while a sibling that ran without capturing vouched for a
  value belonging to a step that had failed.

- A cycle between cleanups reported at run time now names only the cleanups in
  the ring — those that can be reached from themselves. Everything downstream of
  a cycle also fails to sort, so a well-formed teardown that merely depended on a
  ring member was named as one of its members and its author sent to break a
  cycle it was not part of. The
  message now also says plainly that none of them ran and that what they cover
  has been left behind.

- A `CLEANUP` can no longer *read* a capture from a cleanup in an enclosing
  block, and an ordinary step can no longer read one at all. `DEPENDS` already
  refused the first of these; written as a value reference instead, the same
  impossible ordering passed validation, produced no edge, and put the literal
  `{{outer.token}}` on the wire without a word said.

- `--targets` no longer drops a teardown whose value another cleanup still
  produces. Only ordinary steps counted as producers when pruning, so a cleanup
  reading a sibling cleanup's capture was pruned as stranded even though the
  runner orders the two on exactly that reference — and the resource it covered
  was leaked. A cleanup written inside a region now also sees what is written
  beside the region.

- An `ENVS BASELINE(FILE("…"))` snapshot path is now checked for step
  references. It is resolved like a producer path, against the same map, but no
  check ever read it: a reference to a step that does not exist was accepted at
  open time, and one that `--targets` removed was not reported as stranded.

- A `CLEANUP` is now gated on the step that actually produced each value it
  reads, rather than on the last step that succeeded. Captures are recorded
  whether or not the request passed — a status or assertion can fail on a
  response that captured perfectly well — so the two are not the same step, and
  a teardown could be authorised by the one that succeeded and then sent with
  the identifier captured by the one that failed: the wrong resource deleted,
  and the right one leaked.
- A cleanup that reads another cleanup's capture now runs after it. The edge was
  inferred from the steps that had already run, and no cleanup has when the
  order is worked out, so the reference was dropped and the dependent could run
  first and fail substitution.
- A `DEPENDS` cycle between two or more cleanups is now refused. Nothing could
  order the ring, so every member read its prerequisite as unsuccessful and
  skipped — silently leaking every resource the ring was written to reclaim.
- A variable read by a `# [Gen]` row's expression now creates a dependency.
  Generator expressions are not templates and their bare identifiers carry no
  braces, but they are resolved from the same map, so a step whose only use of a
  capture was a generator got no edge and could be ordered before its producer.
- A `{{…}}` in a `[Reports]` field no longer creates one. Report queries are
  PaperBoy's own metadata and are evaluated verbatim, so the edge ordered a
  region — and made `--targets` drag in a producer — for a field that still
  failed to match.
- `--targets` no longer drops a cleanup whose value is still being produced by a
  surviving step outside the region, and now prunes cleanups written inside loop
  bodies rather than only those at the top level.
- `--targets` now refuses a selection that leaves out a step the rest of the
  report still refers to. The flow is not revalidated after pruning, so the
  reference would have reached the run as a literal `{{create.sid}}` — reported
  in a column, or sent in a URL.
- A dotted name in a producer path (`FILES "{{…}}"`, `TUPLES FROM "{{…}}"`) is
  now validated like any other step reference, so a prefix naming no step is an
  error rather than a path that silently resolves to nothing.
- A helper-qualified call such as `helper/ping` no longer counts as using an
  embedded request named `ping`. The alias resolves first, so the embedded
  request really was dead text and the warning was being suppressed.
- A cleanup is no longer gated on a sibling cleanup that merely declares a
  capture of the same name. No cleanup has run when the order is worked out, so
  "nothing wrote this name" was not evidence about any of them: a teardown whose
  value came from the environment was skipped over a name collision, leaking the
  resource while the run still read as green. A sibling counts only when nothing
  else can answer the reference.
- A cycle among cleanups is now reported as a run error. Validation refuses one
  written with `DEPENDS`, but an edge can also be inferred from one cleanup
  reading another's capture, and that ring was skipping itself in silence.
- A cleanup may no longer `DEPENDS` on one in an enclosing block. The outer
  block unwinds after the inner one, so it could never have run in time — the
  teardown was skipped on every iteration of every run, with only a warning.
- `--targets` no longer keeps a cleanup on the strength of a capture made only
  inside a loop body. An iteration runs on a fork whose captures are discarded
  at `END`, so the name never reaches a teardown written after the loop, and the
  request went out with the placeholder unsubstituted.
- A reference written in a list literal (`FOR X IN ["{{step.var}}"]`) or a
  `FOLDERS … WITH` role glob is now validated, and counted by the `--targets`
  strand check, like any other interpolated text.

- **A step-qualified name can no longer be answered by an environment
  variable.** `.vars` keys are not restricted to identifiers, so an environment
  could carry a flat `login.token` — and it answered `{{login.token}}` exactly
  when the step `login` had *not* captured one, which is precisely when the
  reference must fail. A run could therefore send a stale credential instead of
  reporting a missing capture. The qualified namespace is now kept to itself.

- **`CLEANUP` is a step, and is now validated like one.** Its name is checked
  for validity and uniqueness, its `USING` values for unknown qualified
  references, and its `DEPENDS` for unknown and self names — a typo in a
  teardown used to be a runtime warning and exit 0, so CI reported success
  while the cleanup never ran. Because a cleanup runs at the end of its block,
  its references are checked against the whole block rather than only what was
  written above it.

- **A step-qualified name written in a request's own Hurl is now refused.**
  Hurl has no dotted path, so the placeholder was passed through verbatim and
  the run failed on an undefined variable with no hint as to why.

- **A `CLEANUP` now follows the capture that actually won.** The flat chain is
  last-successful-writer-wins, but every step declaring the name was treated as
  required — so an earlier producer that failed skipped the teardown, leaking
  what the later, successful one had created.

- **A `CLEANUP` that depends on another `CLEANUP` runs after it.** Neither has
  run when the order is decided, so there was no depth to sort them by and
  reverse-written order could run the dependent first, which then skipped
  itself.

- **The report outline shows `DEPENDS` on a statement with a `WITH` block.**
  The expanded heading omitted it, which was the only view of such a statement
  — so the dependency was invisible everywhere in the editor.

- **CI now runs the GUI test suites it was only compiling**, and a build
  without the terminal UI no longer advertises one. A GUI-only build called
  itself headless and told the user to reinstall to get a front-end it already
  had.

- **Dependency inference now sees every field Hurl evaluates.** `[Options]`,
  `[Asserts]`, `[Captures]` queries, response headers and body, and a form
  field's content type all carry `{{…}}` and are all substituted, but none of
  them were scanned. A step whose only use of a capture was in an assert had no
  edge to the step that produced it and could be ordered before it, failing on
  an undefined variable. Conversely, *disabled* rows were scanned, inventing
  edges from text that is never sent. Both are fixed, and because the same scan
  decides which variables a request "needs", a disabled row no longer blocks a
  send on a secret it never uses.

- **`--targets` no longer runs the regions it wasn't given a target in.**
  A region containing none of the named targets was left entirely intact, so
  `--targets a` still sent every request of every other region — the opposite
  of what naming a target is for.

- **A comment inside a region no longer shifts what `--targets` keeps.** The
  filter counted steps while the plan counted body positions, so the two index
  spaces drifted apart at the first comment and the wrong steps were dropped —
  including, in the demonstrated case, the producer the target needed.

- **A `CLEANUP` is pruned along with the steps it was undoing.** Left behind, a
  declared dependency on a pruned step became a skip and an exit code saying
  the run was incomplete, while an inferred one could send the teardown with a
  variable nobody in this run ever set.

- **A step that panics no longer hangs the whole run.** The worker that
  unwound never decremented the region's in-flight count, so every other
  worker slept waiting for an arrival that could not come and `thread::scope`
  blocked joining them — turning a crash into a hang, which is the one failure
  a CI job cannot diagnose. The count is now released by a guard on unwind.

- **A malformed `REQUESTS` section is reported as malformed.** It used to be
  reported as "no collection to run against", because the check asked how many
  requests the section yielded rather than whether it existed — burying the one
  thing the author needed, which is why their Hurl didn't parse. The Hurl
  parser's reason is now shown, and its line number is counted from the
  `.trail` file rather than from the section, since the `.trail` is the only
  file the reader has open.

- **An embedded request is no longer counted as used by a call that resolves
  elsewhere.** `REQUEST folder/ping` against an external `folder/ping` was
  treated as a use of an embedded `ping` that in fact never ran, so the
  "never called" warning stayed silent.

- **A `GRAPH` region no longer trips the "this report emits no columns"
  warning.** The check looked inside loops but not inside regions, so a report
  whose only `REPORT` statements were in a `GRAPH` was told it would produce an
  empty table while producing a perfectly good one.


## [0.5.6] - 2026-09-11

### Added

- **The terminal UI is now a Cargo feature, so `--no-default-features` builds a
  headless-only binary.** A scripted `-c collection.hurl` or `-r report.trail`
  run in a CI image or Docker container never draws a frame, but it was still
  paying to compile the whole terminal front-end. Turning `tui` off drops 40
  dependencies and roughly a third of PaperBoy's own source, and the binary is
  otherwise identical — same arguments, same output, same reports. Run it with
  no arguments and it explains that this build is headless and how to get one
  that is not, rather than exiting silently as though something had run.

  `default = ["tui"]`, so `cargo install paperboy` is unchanged.

- **Continuous integration.** There was none. Every build shape — headless,
  terminal, terminal + GUI, and GUI alone — is now checked and kept
  warning-free, and the suite runs for both shipped shapes.

### Fixed

- **`--no-default-features --features gui` did not compile.** The GUI reached
  into the terminal UI for the `.trail` highlighter and for one remote helper,
  so asking for the graphical front-end without the terminal one failed
  outright. Nothing ever built that combination, so nothing caught it. The
  highlighter now lives alongside the other front-end-agnostic code (both
  front-ends draw from it, which was always the intent), and the remote helper
  is taken from `remote_flow`, where it was defined all along — the terminal UI
  was only re-exporting it.


## [0.5.5] - 2026-09-08

### Added

- **Two requests that compute the same `# [Gen]` name no longer share one value
  in a batch run.** A batch run is a single Hurl call over the whole file, so
  every generator was evaluated once into one shared set of variables — and two
  requests that each computed a `nonce` were both sent the first one's, which is
  exactly how a signature ends up computed over the wrong nonce. PaperBoy used
  to warn about this and send it anyway. The later claimants are now run under a
  name of their own (`nonce`, `nonce_2`, `nonce_3`), with that request's own
  references — placeholders *and* the bare names its expressions read — rewritten
  to match, so each gets a value computed for it and batch behaves as streaming
  always did. Only a name that actually collides is touched, and a minted name is
  checked against every environment key, generator name, capture,
  `[Options] variable:` and `{{reference}}` in the collection first, so it can
  never take one that is already spoken for.

- **A `jsonpath(text, path)` generator.** The generator language could hash,
  encode and sign a value but not *look one up*, so a `[Gen]` block that needed
  one field out of a JSON document had no way to get at it — a signature over
  `$.order.id` meant pasting the id in by hand. It takes the same notation
  `[Captures]` does, including `[?(@.name=='x')]` to pick an element out of a
  list, and it is the same implementation underneath, so the two cannot drift.
  What it will not do, it says: `..`, `*`, slices and unions are refused by
  name, pointing at `[Captures]`, rather than quietly returning nothing.

- **An imported pre-request wait becomes `[Options] delay`.** A Postman script
  that slept before sending — whether written as `setTimeout` or, as half of
  them are, a spin on the clock — was dropped along with the rest of the
  script. It now arrives as the Hurl option that means the same thing,
  *switched off*: the wait is real, but an imported collection that silently
  runs two seconds slower per request is its own kind of surprise. A wait in a
  *test* script is only reported, since it belongs to whatever ran next.

- **The import names a polling loop's numbers.** A script that re-ran its own
  request is the one `setNextRequest` shape Hurl expresses exactly, and the
  note now quotes the interval, the attempt bound and the assert that ends the
  poll — read off the script — so the reader can write the `[Options]` block
  without going back to read the JavaScript a second time. Anything it could
  not read is left as a blank to fill in rather than guessed at.

- **A retrying request now says so, while it is retrying.** A request carrying
  `[Options] retry: 5` with a `retry-interval` of a couple of seconds can be in
  flight for ten seconds or more, and every one of its attempts comes back at
  once when the poll finally settles — so PaperBoy showed a motionless
  "Sending…" that was indistinguishable from a hung server. Hurl reports each
  attempt as it starts (deliberately before it sleeps for the interval), and
  PaperBoy now listens: the Response pane's spinner reads `⟳ Sending… (retry 2
  of 5)`, and `paperboy -c` prints a line per attempt as it happens instead of
  the whole story at the end. `retry: -1` reads `retry 3 of ∞` — "will this
  stop?" is the question, and the answer is worth keeping in the shape of the
  sentence. A limit written `retry: {{max_attempts}}` is looked up rather than
  given up on, so it counts like any other; only a name nothing binds drops the
  total, since an invented one is worse than none.

- **The request summary lists the request's `[Options]` rows.** They were shown
  nowhere in the terminal UI, which is a poor place for the setting that
  decides how long a send can take: `retry`, `retry-interval` and `delay` all
  change what happens rather than describing what came back. They are listed
  first, above `[Captures]`, and fold away with the other sections. Disabled
  rows are left out, exactly as a disabled header is — they round-trip as
  comments and are not applied.

### Fixed

- **A note written above a request's name is no longer welded onto the name.**
  A comment block above a request gives no syntactic clue as to which of its
  lines is the name, and PaperBoy used to join the lot, so
  `# why this exists` above `# Login` turned into a request called
  `why this exists Login` — and was written back that way, losing the note for
  good. Only the last comment line above the method is the name now (which is
  exactly the line PaperBoy itself writes there), and everything above it is
  kept verbatim as a lead comment. Such a block now round-trips byte for byte.

- **An edit that only touches a comment is no longer thrown away.** Hurl Mode
  decided whether you had changed anything by comparing a hand-written list of
  fields, and that list had fallen behind: comments, `[Options]`, `[Gen]` and
  the recorded response were all absent from it. Adding a comment — or a
  `retry:` row — was parsed, judged identical to what you started with, and
  discarded without a word. The comparison is now made on the Hurl text itself,
  which covers every field by construction.

- **A request that succeeded after retrying is no longer reported as a
  failure.** `[Options] retry` means "keep asking until it holds", and Hurl
  duly hands back every attempt, settling the question with the last one for a
  given request. PaperBoy counted each attempt as an outcome in its own right,
  so a poll that answered `ResultUnavailable` twice and then succeeded printed
  `Passed: 0  Failed: 1` and exited non-zero — the one thing `retry` exists to
  prevent, undone at the last step. Superseded attempts are now marked at the
  point the result is read, so the runner, the terminal UI and `paperboy -c`
  cannot drift apart on the rule; the run's error line ignores them too, rather
  than reporting a successful poll by quoting the attempt that was thrown away.
  They are still printed, labelled `(retried)` — that a poll was pending twice
  is most of what you want to know about it. `[Options] repeat` is untouched:
  those are N runs that were asked for, and every one of them still counts.

- A `{{name}}` written inside a `[Gen]` expression is now refused, with a
  message naming what to write instead. Everywhere else in PaperBoy a variable
  is `{{name}}`, so reaching for the braces here is the natural mistake — but an
  expression names variables directly, which made `"{{SECRET}}"` a perfectly
  good *string literal* and `hmac_sha256("{{SECRET}}", m)` a signature over the
  ten characters of the placeholder: the right length, entirely plausible, and
  rejected with the same `401` as a wrong secret. That is precisely the class of
  failure the block exists to prevent, so it is a parse error at the moment it
  is typed. `\{` is the way out for a string that really does want a brace.

- Importing a Postman script that assembles a value out of other variables —
  `pm.environment.set("url", "{{base}}/orders")`, which is most of what these
  scripts do — now emits `concat(base, "/orders")` rather than a row whose value
  is the braces themselves. Hurl does not expand a value it has just
  substituted, so the old row sent `{{base}}/orders` to the server verbatim. A
  placeholder PaperBoy cannot name (`{{$randomFirstName}}`) is left to
  `CONVERSION-NOTES.md` instead, on the same principle as every other unclaimed
  dynamic: a plausible wrong value is harder to notice than a written-down gap.

### Added

- **A `[Gen]` block can now read the request it belongs to.** `method`, `url`,
  `path`, `query`, `header(name)`, `body` and `request_name` answer with what
  Hurl is about to send — the body as it goes on the wire, without the JSON
  comments the editor keeps or the header rows the user switched off — which is
  what a signature over "the thing I am about to send" has to be computed over.
  Until now the only way to sign a body was to paste it into the block a second
  time, and the copy that drifted was the one being signed. They read the text
  as authored and substitute it against the rows above them, so a row reading
  `body()` sees earlier rows filled in and later ones still as `{{name}}` —
  the one ordering in which a value cannot depend on a row that depends on it.
  With no request behind the block (the editor's live check on a row you are
  still typing) they report rather than answering with nothing: an HMAC over a
  silently empty body is a signature that authorises nothing.

- Every hash and MAC gained a `_b64url` variant — `sha256_b64url`,
  `hmac_sha256_b64url` and the rest — returning URL-safe Base64 without
  padding. That is the encoding a JWT is made of: `header.payload.signature` is
  three of them joined by dots, and the standard alphabet's `+`, `/` and `=`
  are all wrong in that position, so the existing `_b64` variants left anyone
  assembling a token to do the substitution by hand.

- Two text functions for taking a value apart: `split(text, separator, n)`,
  which counts from the end when `n` is negative — the last segment of a path
  is `split(path(), "/", -1)`, JavaScript's `.pop()`, which is the shape the
  scripts being ported are written in — and `regex(text, pattern)`, which
  answers with the first capture group if the pattern has one and the whole
  match otherwise. Both treat "no such piece" and "matched nothing" as faults
  rather than an empty answer, because that text goes on to be signed, sent or
  asserted against, and quietly nothing is the hardest kind of wrong to find.

- The Response panel's per-assert list now folds too, with the same `z`. A run
  whose checks all passed already says so in the `[Asserts] ✓ 8/8` badge beside
  the status, and listing all eight underneath spends the panel repeating it
  while pushing the body — the thing the badge cannot show — off the bottom. So
  the list starts folded when nothing failed and open when anything did, which
  is the case the reader came for; `z` overrides either way, and with the
  Response pane focused it acts on that list rather than on the request's
  summary.

- The terminal UI's `[Captures]`, `[Asserts]` and `[Generated]` summary above a
  request now folds, with `z`, and starts folded. A request that checks its
  response thoroughly can list more of those rows than the request itself has
  lines, at which point the pane is nearly all description; folded, they leave
  a counted one-line summary (`[Captures] 3 · [Asserts] 20`) so it is still
  obvious they are there. `z show details` / `z hide details` appears in the
  footer with the other shortcuts whenever the selected request has any of
  them. An unfolded list too long for the pane also now ends in a count of the
  rows that didn't fit, rather than simply stopping.

- **A computed value outlives the request that computed it.** A `# [Gen]` block
  is PaperBoy's pre-request script, and the point of signing a request with a
  `nonce` is usually that the *next* request quotes it back. Until now the
  block's results were used for the one send and thrown away, so the second
  request had nothing to substitute. They now go back into the collection
  alongside `[Captures]` values, which is what makes "run the next one on its
  own" work. Still memory only — a computed value can be an HMAC of a secret,
  and is in any case good for about one request — so nothing new reaches
  `state.json`.

- **Asserts and captures built from the response you just got.** Every API
  client but this one lets you look at a reply and say "check that next time";
  PaperBoy made you read the jsonpath off the screen and type it back into the
  wizard, which is slow and is the easiest place in the app to introduce a typo
  that later looks like a server fault. With a response on screen, `a` in the
  Response pane now opens a two-step palette: choose a value the server
  actually sent — the status, the duration, any header, any value in a JSON
  body, each listed beside what it currently is — then choose what to say about
  it. The rows in the second step are the Hurl lines themselves, so the choice
  is a preview of the text about to be written. Typing narrows the list, and
  whatever is selected in the body seeds the filter, so highlighting a token
  opens the list on the field holding it.

  The last row on every value is *keep it in a variable*: it adds a
  `[Captures]` row under a name derived from the field (`$.data.access_token` →
  `access_token`), which is the whole of the "log in, then use the token"
  workflow in three keystrokes. Choosing the status sets the `HTTP <status>`
  line rather than adding a second, competing claim in `[Asserts]`, and an
  assert already on the request is reported rather than silently duplicated.

  The vocabulary and the emitter are shared with the Postman importer, so an
  assert converted from a `pm.expect(...)` and one built here are spelled
  identically.

  In the GUI the same builder is a right-click away: *Assert this…* on a value
  in the response body resolves the field under the caret from the raw JSON —
  so it works on a minified body as well as a pretty-printed one — and an
  **Assert…** button beside Copy opens it on the full list. Right-clicking a
  header row offers the same for that header.

- **Computed values: a `# [Gen]` block for the things a request has to work
  out for itself.** Postman collections lean on pre-request scripts for values
  that cannot be written down in advance — a nonce, a timestamp, a
  Base64-encoded credential — and until now PaperBoy had no answer for them at
  all. A request can now carry a short block of assignments, evaluated once
  each time it is sent:

  ```
  # [Gen] 2
  # nonce = random_hex(16)
  # stamp = timestamp
  ```

  and use them as ordinary `{{ nonce }}` / `{{ stamp }}` placeholders. Because
  they *are* ordinary placeholders, the `.hurl` file stays portable: stock
  `hurl` parses it identically and runs it with `--variable nonce=…`, and a
  missing one is a loud `Undefined variable` rather than a request that
  silently goes out wrong. The block lives in comments for the same reason, so
  nothing outside PaperBoy has to understand it. Rows use `=` rather than `:`
  so they can never be mistaken for the disabled `# key: value` headers the
  same comment space already carries, and the block is length-prefixed like
  `# [Body]`, so a bad merge degrades into prose instead of half-loading.

  Thirty-five functions are available — UUIDs, timestamps and dates, random
  numbers, hex and alphabets, Base64, URL encoding, text work, and MD5, SHA-1,
  SHA-256, SHA-512 and their HMACs — and each row may read variables, captures
  and earlier rows, so a request can sign the nonce and timestamp it just
  computed. Hashes and signatures come in hex and `_b64` pairs rather than
  taking an encoding argument, because a signature in the wrong encoding is the
  right length, looks entirely plausible, and is rejected with the same 401 as
  a wrong secret. (For the same reason: `base64(sha256(m))` is not
  `sha256_b64(m)` — the first encodes the hex text, the second the digest.)
  All of it is pure Rust, so signing doesn't drag OpenSSL or a C toolchain into
  a `cargo install`.
  A row is evaluated once per send, so a nonce that appears in both a header
  and a signed body is the *same* nonce, which Postman's scripts cannot
  promise. Values are computed straight into the run, so one derived from a
  secret is no more exposed than the secret already was: it reaches no preview
  and no saved state.

  In the request preview a computed name keeps its braces and is coloured as
  loaded, rather than being flagged as an undefined variable, since the value
  genuinely doesn't exist until the request is sent — inventing one per frame
  would flicker and still not be what goes on the wire. A row that cannot be
  evaluated is reported before sending, naming the row and what is wrong with
  it, because "there is no function called `hmac_sha526`" is a far better way
  to learn of a typo than the 401 it would otherwise become.

  The block is editable as a **Computed** section in the request wizard
  (`Alt+0`, after Reports), with the same name/expression table the Reports
  section uses, so a signature can be authored without dropping into the raw
  file. Computed placeholders now draw in a theme colour of their own rather
  than borrowing the "loaded" one — the two mean different things, and a
  request that is waiting on a value it will compute reads differently from one
  whose variables are already resolved. Themes saved before the colour existed
  keep their old appearance rather than being repainted by the upgrade.

  Importing from Postman now uses the block where it can. `{{$guid}}`,
  `{{$randomUUID}}` and `{{$isoTimestamp}}` map to Hurl's own `{{newUuid}}` and
  `{{newDate}}` and need nothing supplied at all; `{{$timestamp}}` and
  `{{$randomInt}}` arrive as generated rows and simply work. The remainder are
  still renamed and reported, because guessing at `$randomFirstName` would send
  a plausible wrong value, and a request that quietly sends the wrong thing is
  worse than one that refuses to run. A dynamic variable used twice in a request
  yields a single row, since a name defined twice is a block whose meaning
  depends on which row won.

  The headless runner evaluates the block too, which it did not at first: a
  collection that ran from the UI came back "Undefined variable" from `-c`,
  which is the worst possible way to find out, since the whole point of the CLI
  is running in something that is not watching. Each request's rows are
  evaluated in its own window as it comes up, so a generator can read a value an
  earlier request captured and two requests each get their own nonce. `--batch`
  is one Hurl call over the whole file and has no such window, so there the
  blocks are evaluated once before the run and a name computed by two requests
  takes the first one's value for both. Failing rows are named on stderr in the
  same words the status line uses.

  `examples/postman/` holds collections to import and the `.hurl` file they
  should become once the blocks are written, including a request signed against
  the RFC 4231 test vector — a signing implementation that is self-consistently
  wrong passes every test written from its own output.

- **Computed values are something you write, not just something an import
  leaves behind.** The GUI could open a request carrying a `# [Gen]` block and
  never show it — the block survived only because the editor writes back what
  it parsed — so the GUI editor now has a **Computed** section beside Asserts
  and Captures, with the same name/expression table the terminal UI has.

  Both editors now offer the functions as you type. The terminal wizard
  completes the word being typed in an expression cell — including one inside
  another call, so `concat(sha` still finds `sha256` — and the GUI has a
  function menu on each row. Either way what is offered is the *signature*:
  thirty-five functions is more than anyone will remember the spelling of, and
  `hmac_sha256(key, message)` says which argument comes first, which the name
  alone does not.

  And both say what is wrong with a row while it is still a typo: an unknown
  function, the wrong number of arguments, an expression that doesn't parse.
  Not a name the block cannot see — an editor is often open on a request whose
  environment isn't loaded, and flagging `{{ api_key }}` there would train the
  user to ignore the one part of this that is always a real mistake.

- **Postman's pre-request and test scripts now carry across as far as Hurl can
  state them.** They used to be dropped whole, with a note. A pre-request
  script's `pm.environment.set` / `pm.collectionVariables.set` / `pm.variables.set`
  assignments now become `[Gen]` rows where the value is one PaperBoy can
  compute — `uuid.v4()`, `Date.now()`, `Math.floor(Date.now() / 1000)`,
  `new Date().toISOString()`, `pm.variables.replaceIn('{{$guid}}')`, and plain
  literals — so the nonce and stamp a collection is built around survive the
  import. A test script's `pm.response.to.have.status(…)` becomes the request's
  expected status, and `pm.expect(…)` checks on the body, headers and response
  time become `[Asserts]`.

  Only assertions the script runs *every* time are taken. Anything inside an
  `if`, a loop or a helper function is left out, however plainly it reads: a
  collection that asserts "Matched" down one branch and "NotMatched" down the
  other would otherwise import as a request that fails whichever way the
  response goes, which is worse than importing no assertion at all. A
  `pm.test(…, () => { … })` callback body is the exception, since it always
  runs.

  Scripts declared on a **folder or on the collection** are now read as well.
  Postman runs them for every request inside, and PaperBoy was reading only the
  request's own — so a collection whose ninety-five requests get their
  transaction id from one folder script imported with none of them having one.
  A note about an inherited script is filed against the folder that holds it,
  once, rather than repeated under every request that inherits it.

  A script that chose what ran next (`pm.execution.setNextRequest`) is called
  out separately: it is a lost *order*, not a lost assertion, and every request
  in such a collection still looks correct while the run does something else.
  And an empty script tab — Postman writes `"exec": [""]` for one that was
  opened and never used — no longer reports a script as lost when there was
  never one there.

- **The Requests list is a folder tree, so more than one folder can be open at
  once.** A collection with folders behaved like a directory browser: entering
  one replaced the list with its contents, and the way to see the request next
  to it in a sibling folder was to walk back out and down again. Real imports
  are not shaped for that — an imported Postman collection is mostly folders,
  and comparing two of them is the normal thing to want. The list now draws the
  same expand/collapse tree the Workspace pane and the GUI already use:
  `Enter`/`→` opens the folder under the cursor and leaves it open, `←` or
  `Backspace` closes it, everything stays indented in place, and any number of
  folders can be open at the same time. Closing a folder also closes what was
  open inside it, so reopening it doesn't unfold three levels nobody asked for.
  Which folders are open isn't saved — a restored session opens the ones around
  the request it restores, which is the answer that is right whatever was open
  when it closed. Nesting is still unlimited, and requests still run in the
  file's order regardless of how the tree is folded.

### Changed

- **The generator function dropdown is in alphabetical order.** The list was in
  the order the table declares them, grouped by kind — which reads well as
  source, but left anyone looking for `sha256` scanning two-thirds of a list
  with nothing to scan against. The related sets that grouping protected keep
  themselves together through their shared prefix (`random_*`, `hmac_*`), and
  the variables offered above the functions are still their own block. Both
  front-ends share the list, so both change together.

- **The banner row is gone.** It spent three rows — a bordered block — on the
  app name, a `[English]` language tag and the occasional runner error. The
  language tag said nothing that every other word on screen doesn't; the name
  moves to the terminal's own window title (restored on exit, and on a panic)
  and to the help overlay's heading, where it now carries the version; and the
  error joins the status message on the menu row, which is where the eye
  already goes for "what just happened". The request and its response get the
  three rows.

### Changed

- **A failed `# [Gen]` block is reported by its cause, not its cascade.** One
  undefined name at the top of a block fails every row that reads it, and every
  row that reads those — eight rows, one mistake, and the report was eight
  sentences of which seven said only that something else had gone wrong first,
  with the one that named the fault buried among them. Now: `message: nothing
  defines session_nonce; 7 further rows below it could not be worked out
  either`. Where every row failed that way, and there is no cause among them to
  name, they are all still described. The Response panel additionally stacks
  the faults one per line under the heading rather than joining them with
  semicolons — it is a panel, not a status bar, and joined into a paragraph the
  faults wrapped into each other.

- **Generated row names are checked.** A row's name is how its value reaches
  the request, and nothing was checking it: a row with an expression and no
  name computed a value under an empty key that no `{{placeholder}}` could ask
  for; a name like `my name` is one Hurl will never carry in a `{{…}}`; and two
  rows sharing a name both evaluated, the later silently overwriting the
  earlier, so what the request sent depended on the order of two rows that
  looked independent. All three are now refused, by the editor's live check and
  by the send in the same words — the earlier of two rows with one name is the
  one that stands.

- **Postman environment values that reference other variables are worked out on
  import.** Postman treats a value as a template and expands it when it is
  used, so `base_url = {{scheme}}://{{host}}` is ordinary there; a `.vars` value
  is not a template and nothing downstream expands one, so `{{host}}` used to
  arrive as text — or, when it was the whole value, be taken for an
  unrecognised provider reference and shown as unresolved. Chains are followed;
  `{{ op://… }}` and `{{ ssm:… }}` are left alone as the provider references
  they are. A reference this file cannot reach (a collection variable, a
  Postman global, or a loop) is left as written and named in a conversion note,
  rather than quietly becoming an empty string.

- The Generated section's column header now reads `Expression   (Enter list
  functions)` rather than `(Enter lists the functions)`, matching the
  key-then-verb shape every other shortcut hint in the terminal UI uses.

- **One word for the feature: "Generated".** The file marker has always been
  `# [Gen]`, the module is `generators.rs` and the errors are `GenError`, but
  the screen said *Computed* — so the thing you read about in the README and
  the thing you clicked on had different names. The user-facing wording is now
  *Generated* throughout (section tab, the ＋ button, the substitution legend,
  the theme colour), in all three languages. The marker in the file is
  unchanged, so existing `.hurl` files are unaffected.

- **The expression field completes what you type; the function button is gone.**
  Thirty-five functions is more than a menu is good for: you have to recognise
  the name you want in a list, when what you actually have in mind is the first
  three letters of it. And whatever the button beside the field was labelled
  (`Function…`, `ƒ Insert…`, a bare `ƒ`) it read as a command that would
  overwrite what was in the field. So the desktop field does the whole job
  itself now, from the same table the terminal wizard completes against, so the
  two front-ends cannot drift on what exists:

  - Type, and the functions whose names match are offered. ↑↓ move through the
    list, Enter or Tab accepts, Esc puts it away without leaving the field.
  - The list follows the *word the caret is in*, so completing the inner call of
    `base64(up` does not throw the outer one away.
  - An empty cell offers the whole list to browse, and Ctrl+Space asks for it
    back at any time — which is what the button was for.
  - The highlighted entry is explained in a line under the list, so you can tell
    `hmac_sha256` from `sha256` without leaving the field.
  - Accepting a call writes its argument *names* and selects the first, so
    `hmac_sha256(key, message)` says what it wants and the next keystroke fills
    it in, rather than leaving you inside empty brackets.
  - The variables the expression may read are offered alongside the functions,
    since a `[Gen]` expression names them bare: the environment's variables, the
    collection's captures and the rows *above* this one — but not the rows below
    it or the row itself, which the block would reject.
  - The empty field's hint says so: *Type to search functions, or Ctrl+Space to
    list them all*.
  - Typing in *front* of what is already there builds a call around it: the
    list filters on what has been typed (the word straddling the caret in
    `t|uuid` is `tuuid`, which matches nothing, so it used to go blank exactly
    when it was wanted), and accepting `base64` over `b|sha256(body)` gives
    `base64(sha256(body))` rather than losing the call that was there. The
    terminal wizard wraps on the same rule.

### Changed

- **The generated block reads as part of the request in the terminal UI.** A
  `# [Gen]` block has to be spelled as comments -- that is what keeps the file
  runnable by `hurl` itself -- but the Request Hurl view showed it as exactly
  that: unmarked text below the request, indistinguishable from a note somebody
  left. Its rows are now summarised above the divider beside `[Captures]` and
  `[Asserts]`, and the block below is coloured as a section. The `#` stays, so
  copying the pane still gives valid Hurl.

### Changed

- **The GUI's status message is drawn in the outcome's colour, as the terminal
  UI has always drawn it.** Every message shared the one dim grey the rest of
  the status bar uses, so "could not write file" looked exactly like a note
  about which theme was loaded. It now carries a tick or a warning sign and the
  matching colour -- the icon saying the same thing as the colour, for anyone
  who cannot tell the two apart -- and clicking it copies the text, which the
  terminal UI has long offered with `^y`. It has also moved up to the menu row,
  where the terminal UI puts it: at the foot of the window it sat among the
  logo, the theme name and the environment, none of which ever change on their
  own, and as far from the request just sent as the window allows. Those three
  stay where they were.

### Fixed

- **A response header row's stripe now reaches as far as its highlight.** The
  zebra striping came from `Grid::striped`, which paints across the grid — as
  wide as the widest name and value — while the row that hovers is the full
  width of the panel, so every stripe stopped short of the highlight laid over
  it. One rectangle now feeds both.


- **Postman collections written against the older script API import their
  captures again.** `postman.setEnvironmentVariable(...)` and
  `postman.setGlobalVariable(...)` -- the sandbox `pm.` replaced, and still
  what most untouched collections contain -- were not recognised, so every
  capture and every generated value in such a script was dropped *and* the
  conversion note said the script had nothing left in it.
  `JSON.parse(responseBody)` is now read as the response body it is, under
  whatever name the script gives it.
- **A script that reads part of the response through a name of its own is
  translated.** `const data = body.data;` followed by
  `pm.environment.set("id", data.id)` is an ordinary way to write against a
  response that nests everything one level down, and every call through such a
  name was dropped as unreadable. Names standing for part of the body -- and
  names built on those in turn -- now resolve, except where one is declared
  twice and the script alone cannot say which meaning applies.
- **A query parameter that appears more than once keeps all its values.**
  `?tag=a&tag=b` is how a list is sent, and the importer treated a name as
  accounted for the first time it saw it -- quietly narrowing the request to a
  single value.
- **Importing a Postman environment now says when it has written a secret into
  a plain file.** A variable Postman masks arrives here in the clear, and a
  `.vars` file has nowhere to hide it, so the import names the variables
  affected and the provider references (`{{ op://… }}`, `{{ ssm:… }}`) that
  keep the value out of the file.
- **A request deleted or reordered and left unsaved survives a restart.** The
  restored session adopted whatever was on screen when PaperBoy was closed as
  its record of the file, so a deletion or a drag came back looking as though
  it had been saved: the collection showed nothing to save, and closing a
  second time threw the change away without asking. The file is now re-read on
  restore and the list checked against it, so the change is still there to save
  (and an untouched session still comes back clean).
- **Completing an expression into a two-argument function no longer drops the
  second argument.** In the terminal UI, accepting `hmac_sha256` in front of
  `payload` wrote `hmac_sha256(payload)` -- which reads as a finished call and
  only reveals itself at send time, as "expects 2 arguments". The separator is
  now written in, so what is still missing is visible while the expression is
  on screen.
- **An edit that ends where it started no longer leaves a pencil on the
  request.** The terminal UI's request wizard marked a request edited on any
  difference from the one it opened on, rather than on a difference from the
  file: change a URL and change it back, add a header and remove it, and the
  pencil stayed -- and so did the collection's "unsaved changes", which is also
  why reverting a request appeared not to take. The marker is now re-derived by
  comparing against the saved text, as it already was everywhere else.
- **The GUI's Code tab no longer loses a request's link to its file.** Re-
  parsing the edited Hurl text produced a whole new request, and only the
  "added by hand" marker was carried across; the saved text it compares itself
  against, and its identity within the request list, were not. The request was
  left permanently marked as edited -- typing the original text back would not
  clear it -- and the collection reported that its list of requests had changed
  shape when it had not.
- **A request whose `# [Gen]` block failed is no longer sent by a whole-file
  run.** A failed row leaves its name unbound, and something else of that name
  is then used in its place -- an environment value, a capture from an earlier
  request -- so the request went out looking perfectly well-formed, signed with
  the wrong thing, and was answered `200`. The run *passed*. A single send has
  always refused; "Run All" and the CLI reported the error and sent it anyway.
  A streaming run now skips that one request and marks it failed; a batch run,
  which is a single Hurl call over the whole file and so cannot skip less than
  everything, refuses the run.

- **A `# [Gen]` block written above its request is no longer deleted when its
  row count is wrong.** A block whose count doesn't describe the lines below it
  is deliberately not read as a block -- that is the safe way for a signing
  block to fail -- and below a request those lines round-trip verbatim as
  prose. Above one, nothing claimed them: the title walk skips past a block
  marker on sight (a mangled `# [Gen]` written back as a title is worse), and
  the prose scan began at the method line. So the first save silently deleted
  the block the user was in the middle of fixing.

- **A row that reads a row that failed says so.** It was reported as "refers to
  itself, or to a row below it": the earlier row is unbound, which from the
  inside looks exactly like a row that has not run yet. One typo produced two
  errors, and the invented one was the louder.

- **A refused send is reported the way the pre-flight check reports it, once.**
  A request stopped by a failed `# [Gen]` row was shown as "Request error:
  broken: nothing defines nothing_defines_this" -- an English sentence from the
  runner (which has no `Strings`) under a heading naming a request that was
  never made. The failures now travel with the response, so both front-ends say
  what the check says, in the reader's language: "Generated values not set:
  ...". And they say it once: the check and the refusal are two channels
  carrying one finding, and printing it twice a few rows apart read as two
  things having gone wrong.

- **A request that cannot be built now stops sending.** A failed `# [Gen]` row
  (or an unreadable body file, or a parse error) means no entry ever runs, and
  the "nothing ran" path set the error and said nothing else — so the request
  stayed marked in-flight, showing the pending marker and "Sending…" until the
  app was restarted. The one case where the client knows *immediately* that
  the send is hopeless was the one case that looked like a wait on a dead
  server. Refusing to send is now announced like any other ending: the entry is
  marked failed and the response carries the reason.

### Added

- **The assert palette marks the value it is talking about.** The palette lists
  paths while the response shows text, so naming `$.data[0].token` to someone
  looking at six plausible tokens left them to solve the puzzle by reading. The
  row under the cursor is now marked where the response pane is showing it, and
  the pane scrolls to it if it is off screen. It is a mark, not a selection:
  `y` still copies whatever was selected by hand.

- **A hovered field lights its name as well as its value.** The pointer is
  usually on the name when a field is being aimed at, so a wash that started at
  the colon looked like a highlight that had stopped short. Name and value are
  washed alike: `exists`, `isEmpty` and `count` are assertions about the field
  rather than about its value, so the field is what the highlight points at --
  the same promise the headers tab makes with its whole row. Copying still
  takes the value alone.

- **The assert palette closed on keys that were not meant for it.** ←/→ switch
  response section in the pane behind the palette, and passed straight through
  it: the subject you had just hunted down was thrown away, and the next
  keystroke landed in the main view. One backspace too many while clearing the
  filter did the same. The palette now closes on Esc and nothing else, and any
  key with nothing to do does nothing.

- **The collapsed headers row said "{0} headers".** `i18n::fill` substitutes
  `{}`; the row was written with the numbered form and the placeholder went
  out as text. The table is now held to that rule by a test, along with the
  rule that a row's three translations take the same number of values.

- **`counter()` counted each send twice.** A `# [Gen]` block is evaluated twice
  on the way out -- once to find out whether anything in it is broken, so the
  cause can be named instead of the 401 it would produce, and once for real --
  and the check drew from the same counters the send does. A request numbering
  its pages went 1, 3, 5. The check now reads the counter it is about to
  report on rather than claiming a number from it.

- **A single assert sat in the middle of an empty tab.** The row was laid out
  right to left so the remove ✕ could be pinned to the right edge, but such a
  region claims the whole remaining height of the panel and centres its content
  in it: one assert floated halfway down the section and pushed
  "+ Add assert" and the expected status off the bottom. The row now reserves
  the ✕'s width and fills the rest, like every other table -- which also puts
  the field's left edge back in line with the sections above it, instead of
  indented by the width the right-aligned field was not using.

- **Aiming at a response header, not at its text.** A header row is the full
  width of the list, so the gap between the columns and the space after a short
  value belong to the row -- but the pointer had to be over one of the two
  labels for the row to light up or to offer "Assert this...". The whole row is
  now the target.

- **A collection whose path ended in a `/` could not be saved.** `collection.hurl/`
  and `collection.hurl` name the same file to a human and two different things
  to the kernel: writing to the first fails with "Is a directory" however
  ordinary the file is, and it cannot be read back or reverted either -- the tab
  was quietly cut off from its file. A trailing separator is now taken off
  wherever a path enters the app, including one already saved in a previous
  session, and a failed write says "Is a directory" rather than
  "Is a directory (os error 21)".

- **A pencil that would never clear is put right on restart.** Builds before the
  last fix re-stamped every restored request's record of its file from its own
  *edited* text, freezing whatever was unsaved into it: undoing the edit made
  the request differ from its "file" again, so the pencil stayed for good, and
  reverting would have restored the unsaved edit as though it were saved work.
  A record the file does not recognise is now re-read from the file.

- **A generated row you have named but not filled in says what is missing.** It
  used to be reported as a parse failure -- "can't read the expression
  (expression is empty)" -- which said the same thing twice and read as though
  the editor had broken, on a row that was simply half-written. Both the editor
  and the send now say "needs an expression".

- **Completing a function builds it around what is already there.** Putting the
  caret in front of `uuid` and choosing `timestamp` wrote `timestamp` over the
  `uuid` -- both editors asked whether a function *had* to be given an argument
  rather than whether it *could* be, so every function with an optional
  argument threw away the expression it was being wrapped around. Only a
  function that can hold nothing (`uuid`, `timestamp_ms`) replaces the word
  now, because there is nowhere else for it to go.

- **Pointing at a suggestion describes it.** The note and the preview under the
  list describe the highlighted row, but only the arrow keys moved the
  highlight — so scrolling the list with the mouse left them describing
  whatever the keyboard had last landed on. Hovering a row now selects it, and
  Enter takes the row being pointed at.

- **The suggestion list shows what the highlighted row would produce.** Whether
  a row replaces the word at the caret or builds a call around it depends on
  where the caret is and what the function can hold: good rules, but not ones
  anyone should have to work out from the result. The GUI's list now reads
  `-> timestamp(uuid)` under the highlighted row, before it is accepted.

- **"Revert to saved" works again after a restart.** A tab restored from the
  previous session brings back what was on screen, unsaved additions and all,
  and PaperBoy took that list as a description of the file — so if a request had
  been added and never saved, the list and the file disagreed about their
  length and *every* request in that tab refused to revert ("Nothing to
  revert"), leaving the pencil on requests whose saved version was sitting in
  the file all along. Each request now remembers the text its file held across
  the restart, and reverting falls back to finding itself in the file by that
  text.

- **A reverted request stops claiming to be edited.** Reverting throws away a
  request's edits by re-reading it out of the file, but the request was left
  with nothing to measure later edits against — so the next thing to touch it
  latched the pencil back on, over a request that matched the file exactly. It
  now takes the file it just came from as its baseline, as a request read or
  written at any other moment does. Reverting a whole workspace file does the
  same for every request in it.

- **Ctrl+Z belongs to whatever is being typed into.** The desktop window's
  global Ctrl+Z (undo the last request delete) consumed the key before any text
  field saw it, so undo did nothing in a URL, a header cell or a generated
  expression — it brought back a deleted request instead, which is not what the
  keyboard was aimed at. The global binding now stands down whenever a widget
  holds the keyboard, the way the `?` help key already did.

- **An edit undone stops counting as an edit.** Changing a request — a generated
  expression, a header, a URL — and then changing it back left the pencil marker
  on it, so it went on offering to save a file it already matched. Each request
  now remembers its text as of the last read or write and compares against it,
  the way a reordered collection already decided whether it was still reordered.
  A request restored from the saved session has no file to have agreed with, so
  there the marker latches as before.

- **A folder's requests are drawn under that folder.** A `.hurl` file is free to
  interleave folders — `Auth/Login`, `Users/List`, `Auth/Logout` is a perfectly
  ordinary import — and the tree drew each request where the file listed it, so
  the second `Auth` request appeared below the `Users` row, apparently inside a
  folder it is not in. Each folder's requests are now gathered under its row.
  The order requests *run* in is unchanged: it is the file's, whatever the tree
  looks like.

- **The substitution legend reads as a legend again.** The computed-value
  colour was labelled `computed at send` among a row of one-word labels
  (`loaded`, `literal`, `missing`), where it was three times the width of its
  neighbours in a pane that has none to spare. It is now `computed`; none of
  the other labels explain their timing either.

- **The terminal-background match was being read from a blank screen.** The
  colour used to extend PaperBoy's background into the strip below the last row
  was sampled after `Terminal::draw` returned — by which point ratatui has
  swapped its buffers and cleared the one it hands back, so the sample was
  always empty and the strip kept the terminal's own colour. It is now read
  from the frame while it is still being drawn.

- **The assert builder says what it is asking, and shows it in the response.**
  The dialog listed rows of `jsonpath "$…"` with nothing to say what the
  question was, and acted on the first click, so a row could not be looked at
  before it was chosen. Each step now leads with what it is asking and what the
  answer will do; rows are selected first and committed by a button, a
  double-click or Enter; and whichever value is under the pointer or the cursor
  is highlighted in the response body itself — as a real selection, so Ctrl+C
  yields exactly that value. A *Copy value* button, and a *Copy this value* item
  on the response's own context menu, reuse the same section-isolating logic for
  the far commoner case of just wanting the value. The buttons name what they
  do (*Add this check*, *Add capture*) and sit centred under the list.

- **The builder's rows no longer wrap, jitter or lose their title.** A long
  bearer token holds no break opportunity, so a wrapped row tore the literal off
  after its opening quote and left a `"` alone on a line; rows are now clipped
  with an ellipsis. A hovered or selected row picked up an outline that the
  resting state does not have, and grew by it — moving the row under the pointer
  and every row below it. And egui shrinks a window to its content, which elided
  this one's title to "Assert or capture from the res…", on the one dialog whose
  whole job is to say what it is for.

- **The terminal UI can browse the computed-value functions.** The expression
  cell completed a name you had started typing, which is no use to anyone who
  does not know there is a `hmac_sha256` to type — the GUI has had a function
  menu all along. Enter on an empty expression cell now lists every function
  with its arguments; typing narrows the list, Enter writes the call with the
  caret on the first argument, and Esc dismisses it. The column header says so,
  because that is where anyone stuck is already looking.

- **The Response section tabs step with the arrow keys.** They are a row of
  tabs, and Left/Right are what moves along a row of tabs everywhere else in
  the app; `i` was a shortcut nobody would guess, and is still there for anyone
  who learned it.

- **The response's status can be right-clicked.** It is the one subject with
  nothing in the body to aim at, so the only route to `HTTP 201` was the top row
  of the builder's list — not where anyone reading "201 Created" looks.

- **The terminal UI's header rows no longer bury the body.** A reply carries a
  dozen headers nobody opened the palette for, and listed flat they pushed the
  body — the reason it was opened — off the bottom of the box. They collapse to
  one row that opens them, in the place they used to occupy, and Esc closes that
  list rather than the whole palette. Typing still reaches a header by name
  without opening the group first.

- **The response says what "Assert this…" means before it is clicked.** The
  body is a wall of near-identical tokens, and a few pixels of pointer travel
  is the difference between a key, its value and the object around them.
  Hovering the body now washes the whole JSON value under the pointer in the
  accent colour, and the menu that opens acts on exactly what was lit. Header
  rows light in full — either half is the same subject — for the same reason.

- **The computed-values catalogue offers ready-made date formats.**
  `date(format)` named its argument and said nothing about what a format is,
  and the failure it produced — "date takes 1 arguments, not 0" — said less.
  There are some forty strftime specifiers, so the list is a handful of whole
  working calls (`date("%Y-%m-%d")`, `date("%d/%m/%Y")`, an ISO timestamp and
  so on) shown under the signature in both front-ends; picking one writes it
  complete. They double as examples of the syntax for anyone who wants a
  format that isn't offered.

- **The Function… button lines up with the row it is in.** It kept its default
  button padding, so it top-aligned against the fields beside it and hung below
  them — it is now sized and de-padded like the delete button on the same row.

- **The strip below the last row follows the theme.** A terminal window is
  rarely a whole number of character cells tall, and the leftover band at the
  bottom is not addressable — it kept the emulator's own background under an
  otherwise themed screen. PaperBoy now tells the terminal what its background
  is (OSC 11), updates it whenever the theme changes, and puts it back on exit
  and on a panic. The colour sent is the one on the bottom row of the frame —
  the footer's panel shade — rather than the theme's window background, which
  this layout covers everywhere and so never actually shows. Terminals that
  don't implement it are unaffected, and the emulator's own scrollbar is its
  chrome and stays in its own colours.

- **Postman deep-equality assertions carry across.**
  `pm.expect(pm.response.json().user).to.eql({ id: 7, name: 'Ada' })` is an
  ordinary Postman test whose argument is not a scalar, so the whole thing used
  to be dropped. Hurl has no predicate that takes a document, so it is now
  written out one leaf at a time (`jsonpath "$.user.id" == 7`, …) — which is
  also the better report, since a failure names the field that differed rather
  than printing two documents side by side. An array's length is pinned too,
  because per-index asserts alone pass on a longer list that starts the same
  way. A literal holding an expression is still dropped whole and noted: half a
  deep equality is an assertion nobody wrote. Chai's `.to.equal` on an object is
  *reference* equality, which no two parsed documents satisfy, so it is
  deliberately not read as a deep one.

- **`setNextRequest` is now four notes, not one.** A script choosing what runs
  next is a lost *order*, and there are four different orders with four
  different fixes: a request that re-ran itself is a polling loop (Hurl writes
  that as `[Options] retry`), an unconditional jump is an order you can write
  down (in the file, or as `REQUEST` lines in a PaperTrail flow),
  `setNextRequest(null)` means the requests after it did *not* run and now
  will, and a name built at run time is not in the file to reorder at all. One
  note covering all four sent every reader looking for the wrong fix.

- **A note about a folder's script is filed against the folder again.** The
  test asking whether a request had a script of its own answered "yes" for a
  request carrying its own assertions *and* an inherited jump, so the folder's
  problem was reported once per request underneath it — eighteen identical
  notes on a real collection. Each note now goes to whoever actually wrote the
  script it came from.

- **`$randomAlphaNumeric` is computed rather than left to be supplied**, as the
  one character Postman documents it to be. The `pm.variables.replaceIn` table
  is now read off the same list as plain placeholders, so the two can no longer
  come to disagree about which names PaperBoy claims.

- **"Run All" ignored `# [Gen]` blocks entirely.** A collection whose requests
  signed themselves ran correctly one request at a time and sent a literal
  `{{sig}}` when run as a whole, which comes back as an unexplained 401. Run
  All now evaluates each block the same way the headless runner does.

- **A Postman assertion on the first line of a script escaped the "only
  sometimes" rule.** `if (ok) pm.expect(…)` written as line one imported as an
  unconditional assert, because the guard looked for the end of a previous
  statement and read *no previous statement* as *nothing in front of it*. An
  assertion that only sometimes applies, imported as one that always does,
  turns a passing collection into a failing one.

- **An expected string's spaces survive the import.** Tails were read off
  whitespace-stripped text, so `.to.equal("Not Found")` became an assert for
  `"NotFound"` — one that fails on a perfectly correct response.

- **A batch run silently gave two requests one nonce.** Batch is a single Hurl
  call over the whole file, so it has one variable set: where two requests each
  compute a `nonce`, they share the first one's value and the second request's
  signature is computed over the wrong input. Nothing said so. Both front-ends
  now name the colliding rows before starting a batch Run All, and `--batch`
  prints the same warning — pointing out that a streaming run gives each
  request its own.

- **A computed value no longer reads as an undefined one.** A report that used
  a name the request computes was warned about on every validation — "may not
  be set", of a value that is set, by the request, every time it is sent — and
  a panel full of warnings nobody can act on is a panel nobody reads. A `[Gen]`
  row now defines its name for its own request and for the ones after it, the
  same way a capture does.

- **Choosing a function writes the whole call, where the caret is — and
  Ctrl+Z takes it back.** Picking one from the list left a half-written
  `sha256(` tacked onto the *end* of the expression, so completing inside
  `base64(` produced `base64(sha256(`, with two brackets to close by hand and a
  fault reported until they were. Both editors now write `sha256()` at the
  caret, replacing the part-typed name, and leave the caret between the
  brackets ready for the argument; in the GUI the field takes focus back, so
  the next keystroke goes where it was aimed. Undo works through it too: the
  insert is recorded as one reversible step, where before Ctrl+Z jumped back
  past it to whatever the field last held — usually nothing — with no way to
  return.

- **The request wizard's text fields undo.** They bound Ctrl+Z to nothing at
  all — every other text surface in the app has undone since 0.4 — and they
  recorded no history either, because a wizard cell is driven a keystroke at a
  time rather than through the shared editor key handler. Typing runs are now
  recorded by the editor itself, so `Ctrl+Z` / `Ctrl+Shift+Z` step back and
  forward in whichever cell has focus, one typing run at a time. Leaving a cell
  ends its run, so coming back and typing more is its own step.

- **Accepting a function suggestion no longer jumps out of the cell.** Focus
  moved on to the next field the way it does after a header name — but a
  header name is a finished value and `sha256()` is not, so the caret waiting
  between the brackets was abandoned along with the call.

- **"Revert to saved" is offered on a plain collection's requests, not only a
  workspace's.** Discarding one request's edits was reachable by right-click in
  a workspace tree and nowhere else, so a collection opened as a single file
  had no way back to what was on disk short of closing the tab and losing every
  other edit with it. The same item — same confirmation, since a revert has no
  undo — now sits below Delete on any edited request whose collection has a
  file behind it.

- **A report run refuses a request whose computed value failed.** It evaluated
  the block, threw the errors away, and sent the request with `{{sig}}` still
  in it — a 401 whose cause was three screens away, on the one path that by
  definition has nobody watching. The interactive send already refused; now
  both do, naming the row and what is wrong with it.

- **The README is a third of its former length.** It had grown to 9,000 words
  of prose aimed at nobody in particular, and a reference nobody finishes is not
  a reference. It is now written for people who already know what an HTTP client
  is: the rationale essays are gone (the reasoning lives here and in the code),
  the shortcut tables keep the keys worth memorising and defer the rest to the
  in-app `?` overlay, and the facts that actually catch people out — the build
  prerequisites, that a loaded environment substitutes nothing until it is
  activated or linked, that a temporary git workspace is never cleaned up — are
  still there.

- **A `{{ variable.name }}` Hurl would quietly mangle is now refused instead of
  sent.** Hurl reads a variable name only as far as the first character outside
  letters, digits, `_` and `-`, and then discards the rest without a word — so
  `{{ api.key }}` went on the wire as the value of `api`. PaperBoy's own
  substitution accepts the dotted name happily, which meant the request preview
  showed the correct value while the server was asked something else entirely,
  and the only symptom was an answer that made no sense. Sending is now blocked,
  and the message names the placeholder and what Hurl would have made of it
  (`{{ api.key }} → api`). A name Hurl can't read at all — `{{ $timestamp }}`
  pasted out of Postman, say — is caught in the same place, rather than
  surfacing later as a collection that loads as nothing. Hurl's own
  `{{ newUuid }}` and `{{ newDate }}` are unaffected.

- **"Extract to parameter" no longer offers a name Hurl can't use.** The prompt
  accepted anything PaperBoy's own substitution would match, so `api.key` was
  allowed — building a request that the check above then refuses to send. It is
  now held to the same rule at the point the name is typed.

- **An assert built from a response is one stock `hurl` can read.** A field
  name holding a quote, a backslash or a newline was escaped for the Hurl
  string but not for the jsonpath inside it, so a capture on `a"b` produced a
  file that either refused to parse or — worse — parsed into a query for a key
  that is not there and quietly matched nothing. A response value containing
  `{` was another: written literally, it became a Hurl template, and the
  request asserted against whatever that template expanded to. Both are now
  escaped at both layers, and every generated line is parsed back with Hurl's
  own parser as part of the test suite.

- **A number in exponent notation is asserted as the number.** A response
  saying `1e3` produced `jsonpath "$.n" == 1e3`, which Hurl does not read as a
  number; the value is now written out in full. Something too large to spell
  that way offers `exists` instead of an `==` that would quietly assert a
  rounded value the server never sent.

- **"Revert to saved" reverts the request you asked for.** It matched by
  position in the list, so reverting after adding, deleting or reordering
  anything restored a *different* request's text over the selected one. It now
  resolves the request through the identity it was loaded with, and declines —
  saying so — where that is ambiguous, such as an unsaved duplicate that still
  shares its original's identity.

- **The Postman importer no longer mis-reads the scripts it converts.** The
  pass over a script's JavaScript was defeated by ordinary code: a regex
  literal containing a brace ended the enclosing block early, so whole folders
  of assertions were silently dropped — importing a real 98-request collection
  now yields 46 asserts where it yielded 16. A string containing an escaped
  quote ended in the wrong place, taking the rest of the statement with it.
  Assertions inside a condition were taken as unconditional in several shapes
  the earlier check missed, which is exactly the case that imports as a request
  failing whichever way the response goes. And the notes explaining what was
  dropped are attributed to the script that actually contained it.

- **A generator can no longer hang or crash the run that evaluates it.** A row
  referring to itself, directly or around a cycle, recursed until the stack ran
  out; nesting is now bounded and reported as the error it is. `timestamp`
  arithmetic that overflowed panicked rather than complaining. And a `# [Gen]`
  block written above its request line — the layout this README's own example
  uses — was parsed into the *previous* request's title; both positions are now
  read, and the block is written below the line on save.

- **The assert/capture palette says what it needs and shows where it is.**
  `a` with nothing to build from reported "No response to save.", which is
  about a file rather than about the request that has not been sent yet. A key
  with nothing to do on the palette's second step used to close the palette and
  leak the *next* keystroke into the main view, so typing "contains" out of
  habit threw away the field just chosen and opened the New Request wizard on
  the `n`. A list longer than its box now says how far down it is, `a` is
  advertised in the Response footer where it works, and capturing a field that
  is already captured offers the name it already has rather than writing the
  same jsonpath under a second one.

- **The GUI's assert builder quotes the response, not the view of it.** With
  the Compact overview on, a selection in the body produced a `body contains`
  holding the *shortened* text — `"aneh...ureol"` — which no reply ever
  contains, so the assert could only fail. The selection is now translated back
  through the same shortening map, so a partial selection inside a compacted
  string expands to the text the server actually sent. The response body's
  cursor state is also per-request now: selecting a value, sending a different
  request and right-clicking used to build an assert out of the previous
  reply's selection. A request is addressed by its identity rather than its
  position, so a builder left open across a reorder writes where it was opened.
  An empty capture name keeps the dialog open and says the name is needed
  instead of closing it and writing nothing, and a `204 No Content` — which has
  a status and headers worth asserting on — offers the button at all.

- **The Computed table's cells stay with their rows.** In the GUI, a cell was
  identified by where it sat, so deleting a row moved the row below it into the
  deleted row's editing state — cursor, selection and undo history — and
  switching request while a cell was focused carried that state onto whatever
  row now sat in that position. Cells are now keyed by the request they belong
  to and by their own contents. A bad variable name is flagged as you type
  rather than at send time.

  In the terminal wizard, function completion now works inside a call you have
  already accepted (`concat(sha` finds `sha256`), suggests functions whose
  arguments are all optional, and writes the completion at the caret instead of
  at the end of the cell. A single edit is a single undo step again — pressing
  Enter recorded two identical checkpoints, so the first Ctrl+Z appeared to do
  nothing.

- **"Revert to saved" says no before you commit, not after.** A request the
  file has never held — one added in this session, or a duplicate that still
  shares its original's identity — has no saved version of its own to go back
  to. Both front-ends asked for confirmation anyway and then did nothing, which
  reads as a broken command. They now say so up front, through the same check
  the revert itself uses, so the two cannot drift apart.

- **A run reports every pre-flight warning, not just the first.** A broken
  generator hid a batch collision behind it, so fixing what the status line
  complained about surfaced the next problem and the same run failed twice over
  one set of mistakes.

- **The request list marks the requests that compute values**, and the wizard's
  computed-error line ends in an ellipsis rather than being cut mid-sentence by
  the edge of a narrow terminal — a truncated "unknown function" reads as a
  different, shorter complaint.


## [0.5.4] - 2026-09-04

### Added

- **Import every Postman workspace at once.** The wizard could only ever take
  one workspace at a time, which is fine for trying PaperBoy out and useless
  for the thing people actually want it for: leaving Postman. An account with
  forty workspaces meant forty passes through the same four steps, re-entering
  the key, the destination and the format each time. Both front-ends can now
  take the lot — `Ctrl+A` on the workspace list in the terminal UI (`Ctrl`,
  because every printable key on that screen types into the filter), an
  **Import all** button beside **Next** in the GUI — and the headless import
  has `--postman-all` to match. Everything the list is *showing* is imported,
  so a filtered list imports what it shows rather than quietly taking more
  than was asked for.

  Each workspace lands in its own folder inside the destination, keeping the
  `Collections/` + `Environments/` layout a single import has always produced;
  two workspaces that both hold a "Billing API" therefore keep both, rather
  than one being renamed to " (2)" with nothing to say which it came from. Two
  workspaces that share a *name* get separate folders too.

  The whole run still goes through one importer and one confirmation step: the
  rate-limit pacer's picture of the account's real budget is worth more the
  more calls are left to make, and the estimate, the ETA and the monthly-budget
  warning now cover the entire import, so backing out before a forty-workspace
  download still costs nothing. A workspace with nothing in it is dropped, and
  one the key has lost access to is reported and skipped rather than ending the
  run — an account is not a migration's fault. Anything that would fail for
  every remaining workspace, such as a rejected key or an exhausted monthly
  quota, still stops the plan instead of being logged forty times.

### Added

- **A preference for the old Esc behaviour.** Esc on a request form with unsaved
  edits asks before discarding them, which is the right default for a form with
  no autosave — but it is also a second keypress in a loop some users run dozens
  of times an hour, and they had learned Esc as simply "close this". Settings →
  Preferences → **Esc discards request edits without asking** puts the one-press
  discard back. Off by default, so nobody gets it by accident.

### Changed

- **The saved key references are a dropdown hanging off the key field**, like
  the request wizard's header-name suggestions: anchored under the field, in a
  bordered popup that says what Enter does, filtered by what has been typed, and
  dismissed with Esc. As a permanent list inside the form it read as another row
  of the form — or, drawn dim, as more ghost text.

- **The everyday file pickers sort Postman exports out for themselves.** Postman
  writes collections and environments to the same `.json` extension, and only
  the dedicated *Import from Postman exported file* entry knew that. Pointing
  **Open Collection** at an exported environment therefore got "not a valid
  collection file" for a file PaperBoy can plainly read, and the reverse
  happened on the environment picker. Both now follow the content and say which
  shelf the file landed on. PaperBoy's own formats are still taken at their
  word; a `.json` that is neither still gets the picker's own complaint.

- **Waiting for a 1Password approval no longer counts against the import.** A
  key written as `{{ op://… }}` is fetched by running the provider's CLI, which
  can leave an approval prompt on screen for as long as it takes the user to
  reach it. The wizard was counting that from the moment they pressed Enter, so
  it would claim two minutes spent fetching a workspace list it had not yet been
  allowed to ask for — and feed those minutes into the download's ETA. Both
  clocks now start when the key arrives.

### Fixed

- The Postman importer's allowance line stopped flickering between two
  unrelated numbers. Postman meters listing calls (10 per 10 seconds) and fetch
  calls (300 per minute) as separate accounts, and an import draws on both
  within the same second; the line reported whichever call answered last, so
  "calls left before reset" flipped between 9 and 283 several times a second
  and read as though the allowance itself were unstable. It now reports the
  limit actually holding the import up — the one spacing the calls out — and
  retires a reading once the window it described has reset, so a bucket the
  import has finished with stops speaking for it. The monthly count belongs to
  the account rather than to either bucket, so it still follows whichever call
  reported most recently.

- Single-line fields keep their text colour when focus moves elsewhere. An
  unfocused field was dimmed, which is also how an *empty* field draws the
  example of what belongs in it — so a Postman key source, a git URL or a theme
  name that had been filled in looked unanswered as soon as the user tabbed
  past it. Focus is now said by the highlight background alone, and dim means
  only "nobody has typed this yet".

- The saved key references offered under the Postman wizard's key field were
  drawn in the same dim as every placeholder on screen, so the line telling a
  user their old 1Password path is one keystroke away read as ghost text. They
  are now marked and drawn at full weight, like the choices they are.

- The destination row's `[Enter to choose…]` hint is drawn dim, so it reads as a
  hint rather than as the last segment of the folder path it sits beside. The
  options screen's footer says "Space toggle" rather than the vaguer
  "Space change".

- Enter on a saved key reference now fills the field and stops there, the way
  the request wizard's suggestion dropdown behaves. It used to connect on the
  same keystroke — one press fewer, but it committed a form the user was still
  reading, and picking a remembered reference is exactly the moment they want
  to look at what they picked. The panel's hint says so while the list is open.

- The request wizard's dropdowns (header names, header type, content type) paint
  the theme's panel colour. `Clear` only resets cells to the *terminal's* default
  background, so the popups showed whatever colour sat behind the app — a hole
  in the middle of an otherwise themed screen.


## [0.5.3] - 2026-09-03

### Added

- **A build-time check that names the missing dependency.** `hurl`'s libxml2
  requirement used to announce itself as `failed to run custom build command for
  libxml v0.3.16`, five levels down a dependency tree, which tells a user
  nothing about what to install. PaperBoy now has a `build.rs` that checks, up
  front, every system prerequisite its tree has and Cargo cannot supply, and
  when one is absent stops the build with what is missing, how it knows, which
  part of the build wants it, and the command *this* machine wants — chosen by
  looking for the package manager that is actually installed (Homebrew,
  MacPorts, apt, dnf, yum, zypper, pacman, apk) rather than by guessing from the
  OS name. It is silent when everything is present.

  The list is the result of auditing the tree rather than guessing: **libxml2**
  and **pkg-config** to find it (`libxml` binds the system copy, and Hurl's
  XPath asserts and captures *are* libxml2); a **C compiler**, **perl** and
  **make**, which are the price of the `static-curl`/`static-ssl` choice that
  spares users a system libcurl and OpenSSL — `openssl-src` really does run
  `perl Configure` and then `make`; and **libclang**, which `bindgen` `dlopen`s
  to generate `libxml`'s bindings. Nothing else qualifies: `libz-sys` falls back
  to compiling its bundled zlib, and the `gui` feature adds no build-time system
  dependency at all, because `wayland-sys` is built with `dlopen`, `khronos-egl`
  with `dynamic`/`libloading`, and `x11-dl` tolerates a failed probe — those
  X11/Wayland libraries are needed to *run* the GUI, not to build it.

  Failing rather than merely warning is deliberate, and was settled by
  measurement: Cargo runs a dependency's build script and the root package's
  *concurrently*, so this check can't be scheduled ahead of `libxml`'s to
  pre-empt it, and on a real failing build a warning alone landed 65
  `Compiling …` lines above the error, with no replay at the end — comfortably
  lost. Failing puts the message last on screen (Cargo echoes a failing build
  script's own output inside its error report), puts PaperBoy's name on the
  error, and skips the several minutes of compiling that preceded the identical
  failure before.

  Because stopping a build is a strong move, it is hedged three ways: only
  certain checks can stop it — a `pkg-config` verdict or a file on `PATH`, never
  the heuristic libclang search, which can only advise; everything downgrades to
  a warning when the probe might not match the one that matters (cross-
  compilation, or target-suffixed/host-prefixed `PKG_CONFIG_*` variables that
  send the real probe somewhere this one didn't look); and
  `PAPERBOY_SKIP_DEP_CHECK=1` bypasses it entirely, so a false positive never
  needs a new release to get past. Two things it will not do, each also settled
  by experiment: it never prompts, because a build script's stdin, stdout and
  stderr are all pipes, so a question would reach nobody and nothing could
  answer it; and it never installs anything, since that would let `cargo
  install` silently mutate the system, and `sudo` would deadlock with no TTY for
  a password. It also avoids the "always re-run" build-script idiom, which would
  recompile PaperBoy on every single
  `cargo build`.

### Documentation

- **`cargo install paperboy` needs libxml2 on the system, and the README now
  says so.** Several people hit `error: failed to run custom build command for
  libxml` — the `libxml` crate is a binding to the system libxml2 (it locates it
  with `pkg-config` and generates bindings with `bindgen`/`libclang`), not a
  vendored copy, and it arrives as a hard, feature-less dependency of `hurl` and
  `hurl_core`, whose XPath support in `[Captures]`/`[Asserts]` *is* libxml2. It
  therefore can't be dropped or feature-gated away. Installing & running gained
  a Build prerequisites section with the per-platform package commands
  (`pkg-config` + libxml2 headers + clang), the Homebrew `PKG_CONFIG_PATH`
  escape hatch, and the reason no libcurl/OpenSSL `-dev` package is listed
  alongside them: those are statically vendored from source via
  `static-curl`/`static-ssl`, so libxml2 is the only library that must already
  be installed.
- **Why it can't just be vendored.** The same README section now records the
  answer to the obvious follow-up: libcurl and OpenSSL are vendored here only
  because `curl-sys` ships a `static-curl` feature that compiles them from
  source, which a direct `curl` dependency switches on and feature unification
  applies to `hurl`'s copy. `libxml` has no such feature (`runtime`/`static`
  only pick how `bindgen` finds `libclang`), there is no `libxml2-src` crate to
  lean on, and nothing PaperBoy can do from the outside reaches a transitive
  build script — no `links` key means no `DEP_*` metadata, a published crate's
  `[patch]` is ignored for consumers, `cargo install` doesn't read a packaged
  `.cargo/config.toml`, and dependencies' build scripts run first. Documented
  alongside it is `libxml`'s own escape hatch, `LIBXML2=/path/to/libxml2.dylib`
  (passable through `cargo install --config 'env.LIBXML2="…"'`), which skips
  pkg-config and bindgen for anyone who already has the library.


## [0.5.2] - 2026-09-02

### Changed

- **The requests list is now in the collection's own order.** Folders were
  sorted alphabetically and hoisted above the loose requests, in both UIs, so
  the list on screen could bear no resemblance to the file it came from — and
  a `.hurl` collection is a *sequence*: requests that capture a token for the
  ones below them have to run in that order, which is the order Run All uses.
  Rows now follow the file exactly, a folder appearing where its first request
  does and holding that position for the rest of its requests.

- **The GUI's response body can be selected again, and double-click selects a
  word.** It was drawn with `.interactive(false)` to keep it read-only, which
  in egui also removes selection — so the one panel whose entire purpose is
  text you want to copy out of was the one panel you could not drag across.
  Backing it with `&str` (read-only *and* interactive) restores egui's own text
  selection: double-click a word, triple-click a line, drag a range, Ctrl+A,
  Ctrl+C — while typing into it still does nothing.

- **An unresolved secret can be typed over.** A provider reference that failed
  to resolve (`op` not installed, auth declined, the shell variable never
  exported) was painted in the GUI as a verdict — "unresolved" — with no field
  to put a value in, so a user holding the value in their clipboard had no way
  to get it into the app short of editing the `.vars` file and reloading. That
  cell is now editable, prefilled with the reference so it says *which* name is
  missing. An `op://`/`ssm:` value typed there is kept in memory only, exactly
  as in the TUI: the reference stays in the file, and the pasted secret is never
  written to `state.json`. The TUI already allowed this.

- **The undefined-variable warning now names the environment you forgot to
  activate.** Loading a `.vars` file only adds it to the Global Environments
  list; nothing is substituted until it is made active or linked, so a user
  who loaded their variables, saw them listed, and ran anyway got a red band
  naming variables they had just watched load. The warning (TUI status line
  and GUI banner alike) now says which loaded environment defines them and
  that it is neither active nor linked — the difference between a typo and a
  file sitting one keystroke away from working.

- The README gained a "Loading an environment isn't enough" section covering
  active vs linked, and the `a` / `p` keys that set them, which the keyboard
  shortcuts table had never listed. It also notes that a defined-but-empty
  variable is not undefined and warns about nothing — it is substituted as an
  empty string, which with Basic Auth produces a well-formed request and a
  puzzling `401`.


## [0.5.1] - 2026-08-27

### Added

- **The GUI's Workspace tree can be driven from the keyboard.** A plain
  collection tab's request list already answered to the arrow keys, but a
  Workspace tab's left pane — the filesystem tree of folders, collection files,
  reports and environments, with expanded collections' requests nested among
  them — was mouse-only, so a keyboard user could reach a workspace's contents
  only by pointing at each row. With the Requests panel focused, the arrows now
  move a cursor through the tree (Home/End to the ends, PageUp/PageDown ten
  rows at a time), and, because a tree is not a flat list, **Right** expands a
  collapsed folder or collection — or steps into its first child once open — and
  **Left** collapses an open one or climbs to its parent, the idiom every file
  tree uses. **Enter** does whatever the row is for (toggle a folder, open a
  collection, run a request, open a report or environment), **F2** renames the
  file or the request under the cursor, and **Delete** removes it — each through
  the very same action the mouse raises, so the two can never disagree about
  what Delete means on a `.trail` file versus a request, and each honouring the
  same confirmation (a disk delete always asks; a request delete obeys the
  *Confirm deleting a request* preference). The cursor is drawn as a quiet focus
  outline rather than the filled highlight that marks the loaded file, since the
  two are different things that often sit on different rows, and it is shown only
  while the panel holds focus. Clicking a row moves the cursor onto it, so the
  mouse and the keyboard never fight over where "here" is, and the bindings stand
  down entirely while a dialog is open or a text field has the keyboard, so a
  Delete keystroke can never reach past a dialog you are typing in to the file
  behind it.

- **`Ctrl+S` saves in the terminal UI.** It is the one shortcut every user
  arrives already knowing, and until now the terminal UI did not bind it at
  all: saving lived under `f` ▸ Save, and the keypress fell through to the
  bare-`s` Settings arm, so the save reflex opened a menu. In the report view it
  meant something else again — "export the results as CSV" — so the same chord
  wrote a file nobody asked for. It now means one thing everywhere, and the same
  thing the GUI has always meant by it: write what is in front of you back to
  the file it came from — the open report if there is one, otherwise the active
  collection — falling back to "Save As" when that document has never been
  written anywhere, because a save shortcut that does nothing on an unsaved file
  is no use on exactly the files most likely to need it. A bare `s` still opens
  Settings. Report CSV export moves to **`Ctrl+E`**.

- **Deleting a request asks first.** `x` in the Requests list removed the
  highlighted request on the spot, while deleting an *environment* one pane over
  has always been gated by a confirmation — the inconsistent half being the one
  that throws away more work, since a request carries a body, headers, asserts
  and captures that took longer to write than an environment row, and `x` sits
  one key away from the list navigation. There is now a
  "Confirm before deleting a request" preference, on by default and sitting
  beside its environment counterpart, so anyone who would rather lean on `u`
  can have the old behaviour back. The deletion stays undoable either way.

- **The footer offers `c` on a Workspace tab.** There `c` copies the
  highlighted request into another collection file in the workspace — the one
  place the key reaches outside the collection being viewed — but the footer's
  `c duplicate` hint is deliberately suppressed on a workspace, which left the
  workspace meaning advertised nowhere but the help overlay. It now gets its
  own hint, with its own wording, shown only on a row where it would do
  something.

- **The wizard's section tabs show which sections have something in them.** The
  request wizard has ten tabs, and with one of them open the bar is the only
  view of the other nine — but the labels alone said nothing about which were
  populated, so the only way to find out was to visit each one or switch to the
  "All" tab and read the whole stack. A section holding content is now drawn on
  a filled background rather than dimmed. A background rather than a dot or a
  count, so that marking a tab costs no width: the bar already has ten labels to
  fit across the dialog.

- **The GUI's request list can be driven from the keyboard.** Tab moved a
  glowing focus border around the panels, but the Requests panel it landed on
  answered to nothing: selecting a request meant clicking it, and running,
  renaming or deleting one was buried in a right-click menu, so a keyboard user
  could not pick, run or delete a request at all — and F5, which runs the
  *selected* request, was unreachable because nothing but the mouse could
  select one. With the panel focused, the arrow keys now move the selection
  (Home/End jump to the first/last request), Enter runs it, F2 renames it and
  Delete deletes it; the selected row is scrolled into view so a jump in a long
  collection doesn't land off-screen. The keys stand down while a dialog is up
  or a text field (a rename box, the list filter, a URL cell) has the keyboard,
  so Delete and the arrows edit what you are typing rather than reaching past it
  to destroy a request. A Workspace tab's list is a filesystem tree of folders,
  collections, reports and environments rather than a flat list of requests, so
  its rows are still driven by the mouse.

- **The GUI has an F1 keyboard-shortcuts overlay, a Help menu and visible menu
  accelerators.** Almost nothing about the GUI's keyboard was discoverable: it
  had no help overlay at all (the terminal UI has one), and of its menu items
  only Save admitted to having a shortcut. Pressing F1 — or Help ▸ Keyboard
  Shortcuts — now opens a grouped, dismissible overlay listing every GUI
  shortcut with a short description, built from the keys the app actually binds
  so it can't drift out of date. Save As, Close Tab and Undo Delete Request now
  show their accelerators (Ctrl+Shift+S, Ctrl+W, Ctrl+Z) next to them the same
  way Save always showed Ctrl+S. All of it is translated across English, French
  and Danish.

- **A JSON request body can carry comments.** People arriving from Postman
  bring bodies annotated with what each field is for, and Hurl has nowhere to
  put them — `hurl_core` rejects `//` outright — so until now they had to be
  deleted at the door. The body is now kept as you wrote it, comments and all,
  and stripped on the way out: the request that is sent, and the body that
  every other Hurl runner reads in the `.hurl` file, are strict JSON. The notes
  ride along in a `# [Body]` block that Hurl ignores, so the file stays valid
  and `hurlfmt` leaves it byte-for-byte alone. Both `//` and `/* … */` are
  understood, and a slash that isn't a comment is left alone — a `"url":
  "https://example.net"` keeps its slashes, and a body that was never JSON in
  the first place is never touched at all, since truncating a GraphQL query at
  a slash would be far worse than not annotating it.

  Because the file carries the body twice, the two can be made to disagree by
  editing one and not the other outside PaperBoy. The body in the file always
  wins — it is what runs — and when the notes no longer describe it they are
  **kept in the file as ordinary comments** rather than quietly deleted, so
  nothing you wrote is ever thrown away on your behalf. A body that is merely
  reformatted, or has its keys reordered, still counts as the same body, so
  running someone else's formatter over a collection doesn't orphan every
  comment in it.

  Commenting out a field works the way you would expect, including the last one
  in an object or array: the comma that used to separate it is dropped from the
  body that gets sent, so `// "draft": true` on the final line leaves valid JSON
  behind rather than a body no server will accept.

  When notes do come loose from their body, the request says so rather than
  leaving you to notice that your comments have quietly stopped following it
  around. `Ctrl+B` in the terminal UI, or a notice beside the body in the
  graphical one, offers the two answers that are actually available: take the
  notes back as the body, or delete them and keep the body as it is. Neither
  happens on its own, and doing nothing is always the third option — the notes
  are still there precisely because nothing was thrown away without asking.
  Taking them back is offered only when they would still make a valid body; when
  they wouldn't, the reason is written on the button rather than left for you to
  find out by pressing it.

  Raw Mode is the one place where a body and its notes can be edited apart,
  since it shows you both copies at once, so it now works out which one you
  meant by comparing what you saved against what you were given. Edit only the
  notes and they become the body — otherwise the copy that gets sent would
  silently win and your edit would look ignored. Edit only the body and it is
  kept, as it always was, with the notes preserved beside it. Edit both and
  there is no honest way to merge two edits into one body, so the body is used,
  the notes are kept as you left them, and you are told that is what happened
  instead of being left to find out. Notes that would not survive being written
  back as a body are never applied, however plain the intent.

- **A collection with one broken request no longer opens as nothing.** A
  `.hurl` file is parsed as a whole, so a single line Hurl rejects failed the
  entire file: the collection opened empty, every other request in it became
  unreachable, and the only way back in was a text editor. That is a poor trade
  at the best of times, and worse given the damage is often PaperBoy's own — a
  bad merge, a half-finished hand-edit, an escaping bug.

  The file is now read in pieces. What parses becomes requests as before; what
  doesn't is kept exactly as it was written, shown in the list as an unreadable
  request, saved back byte for byte, and repairable in Raw Mode, which opens on
  the offending text and turns it back into a real request the moment it
  parses. Where the file was cut is only ever a guess — a body may well contain
  a line that reads like a request — so a piece that fails is retried with its
  neighbours joined on before anything is declared unreadable, and no request
  is ever cut away from its own response.

  Such a request is never sent: it has no method or URL to send. "Run All"
  skips it and runs the rest, and the command-line runner says which requests
  it skipped and why rather than failing the whole run to parse.

  A multiline body is never cut into. Bodies hold data that reads exactly like
  requests — HTTP logs, fixtures, lists of routes — and cutting one apart would
  leave the fragments looking like requests in their own right, which a "Run
  All" would then dutifully send. Recovering a large damaged file is also
  quick: joining pieces back together only ever helps one that was cut off
  part-way, so it is no longer attempted for a request that is simply
  wrong.

  Taking notes back as the body now asks the only question that matters —
  would this survive being saved and reopened — rather than merely whether the
  comments strip cleanly. Text with no comments in it is not thereby a body,
  and a file Hurl cannot read comes back as no requests at all, so offering to
  adopt a stray line of prose was offering to delete a collection. A marker
  claiming no lines is no longer treated as empty notes that could replace a
  real body, and a marker with a damaged count no longer hides well-formed
  notes below it or brings the interface down when the request is drawn.


- **The Requests list can be searched — `/` in the terminal UI, a filter box
  in the graphical one.** The terminal UI's list shows one folder at a time and
  the GUI's tree keeps folders collapsed, so in a collection of any size the
  request you want is usually the one you can't see, and the only way to it was
  to remember which folder you filed it under. Typing narrows the list to
  matching requests from the *whole* collection, flattened out of their folders
  — a search that hid its matches inside collapsed folders would be no search
  at all — and each match shows its full title, since two folders can each hold
  a `Login` and the folder rows that told them apart are gone. Matching is a
  case-insensitive substring of the whole title, so `auth/` narrows to a folder
  just as readily as a name does. The filter belongs to the tab, so each one
  keeps its own and both front-ends narrow it the same way; it isn't remembered
  across restarts, where a collection that looked like it had lost most of its
  requests would be a poor greeting. In the terminal UI, Enter keeps the filter
  and hands the keyboard back to the list, and Esc clears it — landing the
  cursor on the request that was found, folder and all, rather than back where
  the search started.

- **Requests can be dragged into a new order in the graphical UI.** Drag a
  request and a line shows which two requests it will land between; the drop
  applies the same reorder `Alt+↑`/`Alt+↓` does in the terminal UI. Reordering
  is turned off while the list is filtered, in both front-ends: the gap between
  two matches can span any number of requests that aren't on screen, so a move
  there would travel an unpredictable distance for reasons nothing on screen
  explains.

- **Requests can be reordered — `Alt+↑` / `Alt+↓` in the Requests
  list.** A collection's order is not cosmetic: `Run All` follows it, so it
  decides whether a login runs before the request that uses the token it
  captures. Until now nothing in either front-end could change that order — the
  only way was to delete a request and recreate it further down. "One place"
  means one place *as shown*: folders are derived from request titles, so a
  folder's requests can sit far apart in the file with other folders' requests
  in between, and the move steps over those rather than swapping with them.

- **`c` duplicates the highlighted request.** Building a family of
  near-identical requests — the same call with a different header or body per
  scenario — previously meant retyping the whole thing in the wizard. The copy
  is inserted directly beneath its original (not appended out of sight) and the
  selection follows it, so it is ready to edit. On Workspace tabs `c` keeps its
  existing meaning of copying to a chosen collection file.

- **The Response pane can now show the response headers.** They were being
  captured all along and shown by the GUI, but the terminal UI drew only the
  body, so anything carried in a header — a `Location` on a redirect, a
  `WWW-Authenticate` challenge, rate-limit counters, the `Content-Type` that
  explains a body that isn't parsing — was invisible. The pane now carries
  section tabs (`Body` / `Headers`) on its top border, stepped with `i` and
  back with `Shift+I` while the pane has focus. The headers are drawn through
  the same panel the body uses, so they scroll, mouse-select and copy
  identically, and a section with nothing in it says so rather than going
  blank.

  The tabs are on the border rather than a row of their own because the pane is
  often only two or three rows tall. `i` was chosen over `[`/`]` or
  Ctrl+Left/Right — both of which already mean "previous/next collection tab"
  from every pane — so that no key changes meaning depending on which panel
  happens to hold the cursor; the collection tab bar is on screen at the same
  time, so there would be no telling which one a press was aimed at. It is a
  ring rather than a two-way toggle so that further sections can be added
  without needing another key.

- **Escape now asks before throwing away an edited request.** The request wizard
  has no autosave and F2 is the only thing that persists, so a single mistyped
  Esc silently discarded everything that had been entered — with no undo and
  nothing to show it had happened. Esc on a wizard with unsaved changes now
  offers Save, Discard or Keep editing, defaulting to Keep editing so answering
  it on reflex costs nothing. Save runs the same checks F2 does, so a request
  that couldn't be saved normally isn't quietly saved this way either. An
  untouched form still closes on the first Esc: prompting when there is nothing
  to lose would only train the habit of dismissing the prompt unread.

- **The Response pane now says when a response had no body.** A response that
  carried nothing left the Response pane completely blank below the status line,
  which reads as PaperBoy having lost the body rather than the server never
  having sent one — an easy conclusion to jump to on the bare `404`s and `500`s
  plenty of servers return. Such a response now says so explicitly. The note is
  drawn over the panel rather than through it, so it is never selectable and a
  whole-panel copy still yields an empty body rather than the placeholder text.

- **The GUI can now duplicate a request, matching the terminal UI.** Right-click
  a request in the tree and choose Duplicate (next to Rename) to get a copy
  beside its original, ready to edit. It shares the terminal UI's rules for
  what that means: a fresh name of its own (`Login` → `Login (2)`) rather than
  one that collides with the original and makes both ambiguous to reports, and
  no inherited response, since a copy that has never been sent hasn't earned
  one.

- **The GUI can now undo a request delete, matching the terminal UI's `u`.**
  Deleting a request from the tree used to be final — no confirmation and no
  way back. Edit ▸ Undo Delete Request reopens the most recently deleted
  request as close as possible to where it was, and is greyed out when there
  is nothing to restore. It shares one undo history (and its 20-entry cap)
  with the terminal UI, so a request deleted from either front-end can be
  brought back from either.

- **A report's Results columns can be resized by dragging their borders.** The
  grid sizes every column automatically — a wide body or a long file path is
  cut to fit the window, with the full value on hover or in the cell viewer —
  which is the right default but leaves no way to say "I want to read *this*
  column and I don't mind the rest getting narrow". Hovering the border between
  two header cells now shows a resize cursor, and dragging it sets that column's
  width by hand; double-clicking the border hands the column back to the
  automatic fitter. A hand-set column is taken out of the fit entirely — it
  keeps exactly the width you gave it while the untouched columns go on sharing
  what is left, so widening one column never quietly reshapes its neighbours —
  and if the widths you pin add up to more than the window, the table scrolls
  sideways rather than crushing anything back below a legible minimum. The
  widths are remembered per report view for as long as the columns stay the
  same, and are dropped automatically when a different report (or a re-run that
  produces different columns) makes a width pinned to the old columns
  meaningless.

### Fixed

- **Stepping through a list with the arrow keys no longer drags the scrollbar
  with it.** Both of the graphical UI's Requests lists — a collection's requests
  and a Workspace tab's file tree — asked to re-*centre* the row under the
  cursor on every keyboard move. The effect was that the cursor appeared to
  stand still in the middle of the panel while the whole list slid past beneath
  it, and even a step between two rows already plainly on screen scrolled the
  view. They now scroll the least they can to bring the row into sight, and
  nothing at all when it is already visible, which is how a list behaves
  everywhere else.

- **Graphical UI: a request that hasn't been sent no longer describes a reply.**
  The response panel's three sections each fell back to their own "nothing here"
  note — `(empty body)`, `(no headers)`, `(no assertions)` — regardless of
  whether a response had ever arrived. Every one of those is a statement about a
  reply that was received, so an untouched request appeared to report that the
  server had answered and sent nothing back. All three now say the request has
  not been run yet, while a request that genuinely came back empty (a `204`, say)
  still says so.

- **A file or folder in a Workspace tree can be renamed.** The tree let you
  *create* collections, reports, environments and folders, and drag them
  between folders, but never rename one — the only recourse was to make a fresh
  copy under the new name and delete the original. Right-clicking any file or
  folder row now offers Rename, seeded with its current name. A file keeps the
  extension that says what it *is*: rename `orders.hurl` to "invoices" and it
  becomes `invoices.hurl`, not a nameless file the tree no longer recognises and
  silently stops drawing — the extension is how a collection is told from a
  report from an environment, so a rename changes a file's name without ever
  changing (or losing) its kind. The name is refused if it is really a path (a
  separator or a `..`, which would move the item elsewhere on disk rather than
  rename it) or is already taken, and everything the tab was holding the file by
  — the loaded collection, the open report, the expanded rows, the remembered
  selection — follows it to its new name.

- **A file or folder in a Workspace tree can be deleted.** The same gap: items
  could be created and moved but never removed from the tree. Right-clicking a
  file or folder now offers Delete, always behind a confirmation that cannot be
  switched off — deleting from disk has no undo, unlike deleting a *request*
  (which Ctrl+Z brings back), so the preference that can silence the
  request-delete prompt deliberately doesn't reach this one. The confirmation
  says what is about to go: for a folder, how many files it will take with it,
  and, whenever there are unsaved in-memory edits under the item, that those
  will be lost with it. Deleting the file a tab had loaded leaves the tab on its
  tree rather than showing a phantom of a file that is gone, and deleting a
  folder forgets every expanded row and selection that lived inside it.

- **Requests in a Workspace tab can be dragged to reorder them.** A plain
  collection tab has always let you drag a request to a new position; the
  Workspace tab's tree — drawn by different code — left its request rows out of
  that entirely, so a request in a workspace could be selected and run but never
  reordered. Its rows now drag exactly like the plain list's, with the same
  insertion line drawn *between* rows (never a highlight *on* one, which the
  tree already uses to mean "drop this file into that folder"). A request only
  ever reorders within its own file: a drag whose source is a different
  collection than the row under the pointer is refused, since moving a request
  between files is what the transfer flow is for. Only the loaded file's rows
  are draggable — a request shown from another file is listed from a cached
  name/method snapshot, not the live list, and loading that file mid-drag to
  make it real would reshape the tree out from under the pointer.

- **Right-clicking a request in a Workspace tab offers the actions that apply to
  a request.** The tree gave every row the *tree's* menu — the "New collection /
  report / environment in this folder" entries — so right-clicking a request
  offered only ways to create a *sibling file*, none of the things you actually
  do to a request. The menu now leads with Run, Rename, Duplicate and Delete,
  routed through the very same handlers the plain request list uses so the two
  menus can never disagree (the delete-confirmation preference, the copy's
  unique title, the rename dialog), and keeps the workspace-only Revert and the
  "New… in this folder" entries below them. A row for a collection the tab
  hasn't loaded loads that file first and only then acts — the same
  load-then-act double-clicking to run one already did — so an action can never
  land on the wrong request through a stale index.

- **Graphical UI: menu mnemonics are visible without pressing Alt first.** The
  underline under `F`ile, `E`dit and the rest was only drawn once a lone `Alt`
  had armed the menu bar — a Windows convention that assumes you already know
  the mnemonics are there. Since the underline is the only thing that advertises
  them, the menus simply looked as though they had none. Also fixed a latent
  off-by-one that could underline the wrong character in a translated title.

- **Graphical UI: resizing a report column no longer resizes the others.**
  Dragging one border widened that column by taking the room out of every other
  column on screen, so fixing one truncated heading started truncating the rest.
  The automatic columns now keep the width they would have had regardless, and
  the table grows into its horizontal scroll bar instead.

- **Graphical UI: report column borders are visible at rest.** The divider was
  drawn only while the pointer was on it, so nothing said the columns could be
  resized or where the handle was. It is now a faint rule at all times, firming
  up under the pointer and taking the accent colour while dragging.

- **Graphical UI: dialogs can no longer grow taller than the window.** The
  keyboard-shortcuts overlay ran off the top and bottom at once, putting both its
  heading and its Close button out of reach. Dialogs are now capped to the
  viewport, which hands the overflow to the scroll bar that was meant to take it.

- **Undoing a reorder clears the unsaved marker again.** Dragging a request out
  of place and back — or deleting one and undoing the delete — used to leave the
  collection marked unsaved with nothing left to save, in both the terminal UI
  and the GUI. Reordering, deleting and restoring are now measured against the
  order the file was last read from or written to disk, so a collection that
  ends up back where it started says so.

- **The workspace tree says which collection holds unsaved edits.** A Workspace
  tab shows one file at a time, so an edit to a file you have since switched
  away from is invisible by construction: its requests are parked in memory and
  its rows are drawn from a name cache. The tab's own pencil says *something* is
  unsaved; the tree now says which file, and which of its requests — the same
  pencil the graphical UI has always drawn there.

- **Copying or moving a request in a workspace starts on the collection it came
  from.** The destination picker opened on whichever file sorted first, so in a
  workspace of any size the first move was always scrolling back to where you
  already were. It now opens on the source file — the row you are already
  thinking about, and a safe place to land, since confirming it copies the
  request into its own file or, for a move, does nothing at all.

- **`Alt+↑↓` reordered the wrong requests in a Workspace tab.** A Workspace
  tab's left pane is the filesystem tree — folders, collection files, reports
  and environments, with the open collection's requests nested among them —
  while every other tab's is a plain list of requests. The cursor counts rows
  of whichever is on screen, but the reorder read that number against the
  request list, so it moved whichever two requests happened to sit at those
  offsets: with the cursor on the first request of a tree, the *last* two
  swapped. Both keys now resolve the cursor against the tree they are actually
  drawn on, and a request will only trade places with one from the same file at
  the same depth, since a request can only move within its own collection.

- **`/` searched the wrong panel in a Workspace tab.** Pressed on the Requests
  panel it jumped the focus to Environments and started filtering *those*
  instead — in a workspace, which is the commonest way to open a collection and
  the case where a search is worth most. The exclusion was justified in a
  comment on the grounds that the tree "has its own Ctrl+F filter", which was
  never true: Ctrl+F there toggles which file *types* the tree shows and has
  never searched anything. `/` now filters the workspace tree by name, keeping
  each match's ancestors so the results still read as a tree rather than as a
  list of names with nothing to say which file they came from. While a filter
  is typed every folder counts as expanded — a search that could only find what
  was already on screen would be no search at all — though collection files are
  left as they are, since opening every one on each keystroke would stall a
  large workspace.

- **A reordered collection now says it has unsaved changes.** Every other
  unsaved edit announces itself where it happened — a `✚` on an added request,
  a `✎` on an edited one — but reordering, deleting or restoring a request
  belongs to no single request, so nothing on screen carried it. The quit
  prompt counted it all the same, which left you told you had unsaved work and
  given nowhere to look for it. A tab holding unsaved changes now carries a
  `✎`, counting the files a Workspace tab has parked out of sight as well as
  the one it is showing.

- **The request wizard keeps its shortcut hint where every other dialog keeps
  it.** The list of keys was appended to the wizard's title, along the *top*
  border, while every other panel in the app puts its hint along the bottom
  edge — so the one mode with the most bindings to discover was also the one
  that hid them somewhere the eye had not been trained to look. It now uses the
  same bottom-border hint as everything else, and drops whole items off the end
  on a narrow terminal instead of letting the last one be clipped mid-word.

- **Deleting a request in the GUI now asks first, and Ctrl+Z takes it back.**
  A right-click ▸ Delete removed a request the instant it was clicked, with no
  confirmation and no accelerator; the only way back was a menu item ("Edit ▸
  Undo Delete Request") that advertised no shortcut and wasn't wired to Ctrl+Z
  — even though the GUI already had a *Confirm deleting an environment*
  preference, so the two dangers were inconsistent. There is now a matching
  *Confirm deleting a request* preference (on by default, persisted alongside
  the environment one), honoured before every GUI delete — the context menu and
  the new Delete key alike — and Ctrl+Z now undoes the last request deletion by
  exactly the code the menu item runs, so the shortcut and the menu can't
  disagree. The binding stands down while the report editor is on screen, whose
  own Ctrl+Z (block-structure undo, and the source view's text undoer) keeps
  winning while it holds the keyboard.

- **"Run All" in the GUI asks before firing a collection full of writes.** The
  Run All button ran every request the moment it was clicked. Combined with
  double-click-to-send, a collection of POSTs and DELETEs was one stray click
  from executing against a real server. Run All now confirms whenever the
  collection contains any request whose method is not GET, saying how many
  requests will run and how many of those are writes; a read-only (all-GET)
  collection still runs with no friction.

- **Two Postman folders that log in as different users no longer share one
  token.** PaperBoy replaces an OAuth 2.0 configuration with a real token
  request and reuses that request wherever the same configuration appears, and
  it decided "the same" from the token URL, the grant type and the client id
  only. Two folders hitting one identity provider with different credentials
  therefore collapsed into a single login: the second folder's requests went
  out authenticated as the *first* folder's user, which looks like a
  permissions bug in the API rather than an import bug. The username, password
  and client secret now count towards a configuration's identity.

- **A generated token no longer overwrites a collection variable.** The token
  request always captured into `access_token`. If the collection already
  defined a variable of that name — a hand-managed token, very common in
  exports that used to do this by hand — the capture quietly replaced it part
  way through the run. Generated names now skip anything already in use.

- **A Postman request whose name contains a newline no longer imports as two
  requests.** The name becomes the `# title` comment above the request, and
  everything after the newline landed on its own line below it, where the Hurl
  parser read it as the start of a second, runnable request. Titles are now
  flattened to a single line, which also covers a multi-line name pasted into
  the request wizard.

- **A commented-out line in a Postman test script no longer creates a
  capture.** The scan for `pm.environment.set(...)` looked at the script as
  plain text, so a call inside `//`, inside `/* */` or quoted in a string
  produced a capture that then rewrote the value later requests were sent
  with. Comments and string literals are now skipped.

- **GraphQL variables given as an object are no longer dropped.** Postman
  usually stores them as a JSON string, and the importer insisted on that; an
  export that stored the real object produced a request with no variables at
  all, which the server rejects for a reason that points nowhere near the
  import.

- **URLs are no longer lost or truncated on import.** A URL that Postman kept
  only as structured pieces (no raw text) imported as an empty URL; an enabled
  query parameter present in the pieces but missing from the raw text was
  dropped; and a `#` in the URL silently truncated it, because Hurl reads the
  rest as a comment. The pieces are now rebuilt into a URL, missing parameters
  are merged back in once, and a fragment is removed with a note saying so.

- **An imported AWS signature no longer sends an empty region**, and the note
  on an API key sent as a header no longer describes it as a query parameter.

- **The Postman API key is no longer handed to a redirect target.** Imports
  followed redirects with libcurl, which strips `Authorization` on a hop to
  another host but re-sends custom headers — and the key travels in
  `x-api-key`. Redirects are now followed by hand and a cross-origin hop is
  refused rather than trusted.

- **A failed Postman API call no longer panics on a non-ASCII error body**, a
  long non-ASCII request name no longer aborts the whole import with a
  filename the filesystem refuses, and listing a workspace's items gives up
  after a bounded number of pages instead of following a broken cursor
  forever.

- **The headless runner counts a repeated request once.** With
  `[Options] repeat`, the progress counter ran past the total (`[3/2]`) and the
  summary reported more results than requests. Each request now contributes one
  result, and it only passes if every one of its runs passed.

- **A session saved by a newer build loses one field, not the session.** Two
  fields nested inside a saved request — a form field's kind and a comment's
  anchor — were not covered by the lenient reader, so an unrecognised value
  discarded every tab, collection and environment instead of just that field.

- **An error message no longer loses its detail.** The tidy-up that removes a
  trailing `(os error 2)` matched anywhere in the text, so
  `load failed (os error 2) for config(prod)` was cut back to `load failed`.

- **Filtering the Environments panel and then pressing Tab no longer takes the
  keyboard hostage.** `/` puts that panel into a typing mode, and Tab is
  deliberately not consumed by it so the keyboard can leave — but nothing
  switched the mode off on the way out. It stayed armed in a pane nobody was
  looking at any more and quietly swallowed every printable key in the
  application: the Requests list's `x`, `u`, `c` and `n` all stopped working,
  and so did `q`, which reads as the terminal UI simply having locked up. The
  mode is now parked when the panel loses focus rather than cancelled, so the
  query survives and coming back resumes typing where you left off, and the
  blinking cursor no longer advertises a capture that isn't happening.

- **Deleting a request in a Workspace tab no longer un-deletes itself.** A
  Workspace tab holds its edits in memory and re-reads the file from disk when
  it switches away and back, so it has to know when there is something worth
  keeping — and it decided by scanning the requests for edit markers. A
  deletion leaves no request behind to carry one, so it read as "nothing has
  changed": delete a request, look at another file in the same tab, come back,
  and the request was there again. "Save workspace edits" ignored a
  delete-only change for the same reason, including for files parked when the
  tab switched away from them. The collection now records a structural change
  — a request removed or restored — alongside the per-request markers.

- **Closing a Workspace tab now warns about a deletion.** The "you have unsaved
  edits" prompt counted edited requests, and a deleted one leaves nothing to
  count, so a tab whose only change was a deletion closed without asking and
  took the change with it.

- **A copied request no longer takes its original's name.** A request's title
  is its identifier — reports address requests by name — so two entries sharing
  one made the reference ambiguous and broke it for *both* of them, not just
  the copy. Copies are now given a name of their own (`Login` → `Login (2)`,
  counting on rather than nesting to `Login (2) (2)`), keeping their folder so
  a namesake elsewhere in the collection isn't treated as a clash. A copy also
  no longer inherits the original's last response, which credited it with a
  result it hadn't produced.

- **A multipart request no longer sends the wrong file.** Files sent from
  outside the collection's folder are copied in beside it so Hurl's sandbox
  will accept them, and two fields sending different files that share a name
  had the second one renamed to `photo_1.png`. Nothing checked whether the
  request already had a real file called `photo_1.png` — if it did, one field
  overwrote the other's copy and both fields uploaded the same bytes, silently
  and with the right names on the wire. Generated names are now checked against
  every name already claimed.

- **A repeated request no longer credits its results to the wrong requests.**
  `[Options] repeat` and `retry` make a single request report more than once,
  and results were handed out one request at a time regardless: every result
  after the repeat landed on the request before it, and the last request's
  result was dropped entirely, leaving it looking like it had never run. Each
  result now says which request it came from.

- **A request title containing `-` or `=` no longer loses it.** Titles are
  written as `# ` comments, and comment banners (`# ----`) are stripped when
  reading them back — but the stripping ran over the whole line rather than its
  ends, so `# Get user-profile` came back as `Get userprofile` and was written
  back that way on the next save, breaking every report that addressed the
  request by name.

- **A multi-line environment value is no longer truncated to its first line.**
  Pasting a PEM key or a JSON blob into a variable kept only the text before
  the first newline, both in the saved `.vars` file and in the session restored
  on the next start — and the value on screen still looked complete until then.
  The `.vars` format is one `KEY=value` per line and cannot hold a newline, so
  the newlines are now folded to spaces as the value is entered, where you can
  see it happen, rather than silently at the point of writing.

- **A setting written by a newer PaperBoy no longer costs you the whole
  session.** One unrecognised value — a language, or a view this build doesn't
  have — made the entire `state.json` unreadable, so every tab, collection and
  environment was silently dropped and the next save overwrote the file that
  still held them. Unknown values now fall back to the default and cost only
  that one setting, and a state file that genuinely cannot be read is moved
  aside to `state.json.unreadable` instead of being overwritten.

- **Wide characters no longer displace the text cursor.** Single-line fields
  measured text in characters rather than terminal columns, so CJK text, emoji
  and box-drawing glyphs put the caret, the horizontal scroll and the selection
  highlight progressively further from where they belonged — the caret could
  sit inside a glyph, a narrow field could scroll too little to bring the caret
  into view at all, and the "text continues" marker could land in a wide
  glyph's second cell, where terminals never draw it.

- **Clicking where a deleted wizard row used to be no longer crashes.** The map
  of what is where on screen is built as the wizard is drawn and reused until
  the next frame; deleting a row with the keyboard changed the rows without
  rebuilding it, so a click on the stale rectangle could focus a row that was
  no longer there and the next keystroke ended the program.

- **Saving a request without changing it no longer rewrites it.** A status
  check can live either on the `HTTP` response line or as a `status ==` assert;
  the wizard shows both the same way, and on save it always wrote the first one
  back onto the `HTTP` line. Opening a request that used the assert form and
  saving it unchanged therefore moved the check and marked the request edited.
  Requests now keep their status check where they had it.

- **`--dry-run` and `--output` are no longer accepted and ignored.** Both only
  mean anything alongside `--report`, and without it they were parsed happily
  and did nothing — a scheduled run asking for a report file exited 0 having
  written none. They now require `--report` and say so.

- **A collection with nothing to run, and a report with failing rows, now exit
  non-zero.** Both printed their complaint and exited 0, so a collection that
  had failed to parse — or a report whose checks had failed — passed CI
  silently.

- **Two validation messages no longer print `{0}` instead of the name they are
  about.** The alias diagnostics used a placeholder the formatter doesn't
  understand, in all three languages.

### Changed

- **Errors no longer end in `(os error 2)`.** The operating system's error
  number is repeated after a message that already says what went wrong, and
  means nothing to the person reading it. It is now dropped from what is shown
  in the status line.


- **`/` now filters the Requests list when that list has focus.** It previously
  always jumped to the Global Environments panel, wherever you pressed it. It
  still does from every other pane — the pane you are looking at decides which
  list "find me one of these" means, the same way `x` and `u` already do. A
  Workspace tab is the exception: its left pane is the filesystem tree, which
  has its own `Ctrl+F` filter, so `/` there keeps its environments meaning
  rather than silently doing nothing.

- **`u` now undoes the last deletion in the pane you are looking at, and only
  that.** `u` was never a single time-ordered undo: it restores a deleted
  request in the Requests list, a deleted environment in the Global
  Environments panel, and — from anywhere else at all — reopened a closed tab.
  So deleting a request, glancing at the response, and pressing `u` handed back
  some tab closed ten minutes earlier while the request stayed gone, with no
  hint as to which stack had been walked. Reopening a tab is now scoped to the
  tab bar, matching the `x` that closes one there. Nothing becomes harder to
  reach: closing a tab already moves the focus to the tab bar, whether it was
  closed with `x` there or `Ctrl+W` from any pane, so the undo is waiting where
  the status bar's "press (u) to reopen" says it is. A standalone report tab
  keeps `u` on every pane, having no request or environment list to compete.

- **Panel shortcut hints no longer get cut off mid-word.** A hint that didn't
  fit on a panel's border was simply clipped by the renderer, so the
  Environments panel showed "g go to act" — which reads as a rendering fault
  rather than a shortage of room. Hints are now built as a priority-ordered
  list and whole items are dropped from the end until what remains fits, so
  everything on screen is legible and the help overlay (`?`) is still the
  complete list. The Environments panel had no width check of any kind before
  this; the Requests list had one, but it measured against the panel's full
  width instead of the room inside its borders, so it could still clip by a
  column or two.

- **"w browse workspace" moved to the footer.** It used to sit beside the
  collection name on the Requests panel's top border, shown only when the name
  left room for it — which is why it seemed to come and go for no reason: a
  long workspace name simply squeezed it out, with nothing to say why. The
  footer spans the terminal and is where every other pane-independent shortcut
  already lives, so the hint now appears for every Workspace-bound tab however
  long its name.

- **`? help` and `q quit` sit at a fixed spot at the front of the footer.**
  They are the two hints that are always present and never change, but they
  were at the end, so they slid left and right as the context-dependent hints
  around them came and went. A hint that moves is one you have to re-find every
  time; they now follow `Tab focus` at the head of the row, ahead of everything
  that varies.

- **`x` and F2 no longer act on the collection tab from anywhere.** Both were
  fall-through cases, so as well as their scoped uses — `x` deleting a request
  in the Requests list or an environment in the Environments panel, F2 renaming
  an environment there — they also closed and renamed the whole active tab from
  the Request and Response panes, where the thing under the cursor is a request
  and nothing suggests a keypress is aimed at the tab bar. Reading a response
  and pressing `x` took the collection with it. Both now act on a tab only from
  the tab bar itself. Ctrl+W still closes the active tab from any pane, which is
  the OS-wide convention for exactly that and isn't a key anyone presses by
  accident while reading.

- **The footer no longer restates the arrow keys and Enter.** `↑↓ move` and
  `Enter edit` led a single-line footer that was being truncated before it
  reached the hints specific to PaperBoy — at 80 columns the Response pane's
  own shortcuts never appeared at all. Arrow keys moving a highlight and Enter
  opening it are the two most universal conventions in a list UI, so the room
  goes to the keys that aren't guessable instead. `x` and F2 are now shown only
  in the panes where they actually do something, and `n` is labelled "New
  Request" rather than "New Request/Var" — the variable half of that key
  belongs to the environment popup, a different context with its own keys, and
  never applied to the pane the footer is describing.

- **Ctrl+C no longer quits.** Every other application treats it as "copy", so it
  was being pressed by reflex part-way through dragging out a selection — and it
  quit *harder* than `q` did, setting the exit flag directly and skipping even
  the unsaved-work confirmation. It now copies the selection when there is one.
  With nothing selected it always raises the exit confirmation, even when
  confirm-on-exit is switched off, so a stray Ctrl+C can never end the session
  outright; while an overlay is open it is swallowed entirely, since raising the
  exit popup there would replace whatever half-finished form was in it.

- **Esc quits from the top level, like `q`.** Backing out of a terminal
  application with Esc is close to universal intuition. It still only quits once
  it has run out of things to close: an open menu, an active text selection or
  an environment filter is dismissed first, and only the next press means quit —
  through the same confirmation `q` uses, so nothing unsaved is lost. (Clearing
  a selection now also clears one made in a report, which previously stayed
  stuck: Esc reported there was a selection, dropped nothing, and did so
  forever.)

- **Tab and Shift+Tab move between the buttons of every confirmation popup.** A
  row of choices is a form, and Tab is how a form is walked; previously only the
  arrow keys (and `h`/`l`) worked. This covers all of them — the Yes/No
  confirmations, the workspace storage and reload prompts, the unsaved-changes
  prompts and the wizard's own discard prompt. The wizard's prompt now wraps at
  both ends like the other six, instead of clamping.

- **`[` and `]` keep cycling the request wizard's section tabs all the way
  round.** They used to stop working at Body: cycling moved focus into the
  section, and the Body section's only field is a text editor, so every further
  bracket was typed into the body instead of moving on. Cycling now parks on the
  tab bar itself — which is a focus stop of its own, shown underlined — and Down
  or Enter steps into the section when you're ready. Brackets still type
  normally once focus is inside the Body, because JSON arrays have to be
  typeable.

- **Installation now recommends `cargo install paperboy --locked`.** Without it
  Cargo re-resolves every transitive dependency to whatever is newest at install
  time; `--locked` builds the versions PaperBoy was published and tested
  against, from the lockfile shipped in the package, so the build is
  reproducible and a freshly compromised semver-compatible release five levels
  down can't silently reach your binary. The trade-off is that pinned
  dependencies don't pick up their own patch releases either, so the pin is only
  as current as the last PaperBoy release. The motivating case: `arrayref` — a
  transitive dependency of `winit`, and so of the GUI — had releases yanked on
  2026-08-20 after a supply-chain attack (since resolved), and while the yank
  stood a plain `cargo install paperboy` failed outright while `--locked` kept
  building. It took the terminal-only build down with it, because Cargo resolves
  optional dependencies whether or not the feature enabling them is on.

### Fixed

- **Down from the wizard's Name field no longer stops on an invisible row.**
  When editing an existing request the target-collection cycler isn't drawn —
  the request already belongs to a collection — but it stayed in the focus ring,
  so the cursor appeared to vanish and Down had to be pressed twice to reach
  Method. It is now skipped whenever it isn't on screen.

- **A Header, Cookie, Query, Options or Form row can no longer destroy the whole
  collection.** Hurl decides what a line inside a request is by its first
  character, so a row keyed with a leading `[` was written out as `[Body]:
  value` — which Hurl reads as a malformed section header rather than a `key:
  value` row. The damage wasn't local: a `.hurl` file that doesn't parse yields
  *no* requests at all, so one such row silently emptied the entire collection
  the next time it was loaded. The same held for a name containing `:`, `#`,
  `"`, `\`, `;`, `,` or whitespace, and for a value containing a newline, a tab
  or a backslash. The request wizard now refuses to save any of them, staying
  open on the offending cell and saying why (as it already does for a missing
  URL), and the GUI flags the cell as you type it. As a backstop for every other
  producer — Postman import, Raw Mode, a hand-edited file — such a row is now
  written out commented, so the file still loads and the row stays visible
  instead of taking its neighbours with it.

- **Rows with a valid but unusual name are no longer dropped when a collection
  is reloaded.** PaperBoy's reader accepted a narrower set of names than Hurl
  itself does, and a row it didn't recognise was quietly discarded rather than
  reported — so `filter[name]`, `{{VAR}}`, `X-Ké`, `$X` and names beginning with
  `-` or `_` survived being saved but not being loaded again. Reader and writer
  now share one definition of a writable name, so every row PaperBoy will write
  is a row it can read back.

- **A `file,…;` or `base64,…;` request body is no longer deleted when the
  collection is saved.** Neither form has a textual value, and PaperBoy's reader
  returned "no body" for both — indistinguishable from a request that genuinely
  has none, so the line was dropped the next time the file was written. Saving
  rewrites *every* request in a collection rather than only the edited one, so
  editing any request anywhere silently emptied the body of every file- or
  base64-bodied request in the same file, with no error and no visible change to
  hint at it. Expected response bodies were lost the same way. Both forms are
  now preserved verbatim. Note that a body file outside the run's file root is
  still rejected by Hurl at run time — unlike `[Form]` and `[Multipart]` files,
  body files aren't yet staged into scope.

- **The Browse button in the run settings sat lower than the field beside it.**
  A button is slightly taller than a text field, and egui centres each item
  against the height the row has reached *so far* — so a taller button placed
  after the field grew the row downwards once the field had already been
  positioned, leaving the two sharing a top edge with the button hanging below
  it. Each parameter's row now claims the height of the tallest control it could
  hold before anything goes in it, so the field and the button are centred on
  the same line. Rows holding a dropdown or a plain field come out the same
  height as each other too.


## [0.5.0] - 2026-08-20

### Changed

- Request names in the collection and workspace trees no longer read as
  disabled. Every row was framed like a button and its name painted in the
  colour reserved for things that don't apply, which — once themes gave the
  raised surface a colour of its own — turned the tree into a column of grey
  chips. A row that isn't selected is now plain text with no frame; the
  hover wash and the selection fill are the only backgrounds. Segmented
  controls (section tabs, the body-mode switch) keep their frames. The
  report and git-ref lists were framed the same way and are fixed with it.

- **Themes name their own surfaces, and four new ones are offered.** Every
  panel, field, button and border used to be mixed out of one `panel` colour
  with such small factors that the field wash and the button wash landed two
  RGB points apart — so a dark theme was a flat sheet with slightly different
  sheets drawn on it, which is exactly how it looked. A theme now names its
  field, raised and recessed surfaces and its border colour outright, the
  ground sits further from the panels above it, and borders no longer borrow
  the colour used for dim *text*. Graphite is retuned on the new roles, and
  there are four more themes to choose from: **Midnight** (deep blue),
  **Evergreen** (slate green), **Espresso** (warm brown) and **Daylight** —
  the first light theme, with the GUI now taking its light/dark furniture from
  the theme's own ground. The three language presets are retuned too, without
  the school-bus yellow selection. Custom themes saved before this change keep
  exactly the colours they had: the four new ones are optional when loading and
  fall back to the shades the app used to derive.

- **A raw body and form fields are now an error, not a note.** Hurl builds both
  onto the same libcurl handle: the form is written first, then the body
  overwrites it, and the `Content-Type` is still taken from the form — so the
  request is sent with none of its form fields and a body labelled as a form,
  and comes back with a perfectly good response to something nobody asked for.
  A body of one stray space was enough to do it. Both front-ends now refuse to
  send such a request and say which one it is, the GUI's Body section names the
  problem and offers to remove the body, and the terminal UI's request panel
  says so before Send is ever pressed.

- **The GUI's Body section shows the raw body or the form fields, not both.**
  They are mutually exclusive on the wire, so a request that posts a form now
  gets the whole panel for its fields instead of half of it, and the choice is
  a control rather than a sentence explaining that you shouldn't fill both in.
  Which one is showing is remembered per request, and starts on whichever the
  request already carries.

- **A row of fields now reads as one row.** With every cell carrying a wash of
  its own, striping the table behind them gave each row two competing
  backgrounds and made the fields look like they were floating on the table
  rather than being it, so the stripes are gone. The fields in a row also line
  up: the remove ✕ used to share a cell with the note beside it, and a button
  is taller than a field, so the note settled a couple of pixels low and every
  row sagged towards its right-hand edge. The ✕ is now a column of its own,
  reserving exactly the width it takes, so the headers stay over the fields
  they name whether the table is empty or full, and it no longer hangs below
  the row it ends. The rows themselves are laid out top-aligned instead of on a
  grid: a grid centres each cell against a row height it only discovers as the
  cells are added, so every cell sat a fraction of a pixel lower than the one
  before it — invisible in the arithmetic, a whole pixel on screen, and the
  reason the table looked as though it sloped downhill. The same fix applies to
  the header, query, cookie, option, form-data and environment-variable
  tables.

- **The "send this row" column header is a tick again.** It was a bare
  `\u{2713}`, which none of the bundled fonts have a glyph for, so it rendered
  as an empty tofu box — it now uses the same Phosphor tick every other mark in
  the GUI does.

- **Fields read as content, not as a grid of boxes.** Every editable value in
  the GUI was drawn as a sunken, outlined text box, so a panel of headers or
  environment variables was mostly chrome with the content — the part anyone is
  actually there to read — a minor detail inside it. Fields now carry a faint
  wash instead of a border, in the manner of the report editor's chips, and
  grow their outline only when the pointer arrives or they take focus. The
  affordance is deferred, not removed. Buttons, checkboxes and combo boxes keep
  their outlines: an outline is how a *control* says it is a control, and the
  flattening is scoped to the fields rather than applied to the whole style.

- **A value too long for its field is no longer hidden in it.** Bearer tokens,
  URLs with a query string and a couple of `{{ variables }}` in them, form
  paths, assertions — the longest strings in the app all lived in one-line
  fields that showed a dozen characters and scrolled the rest out of sight, so
  reading a value meant dragging through it. Values, descriptions, URLs,
  assertions, form fields and environment values now wrap onto as many lines as
  they need and the row grows to fit, which is what the terminal UI has always
  done (it edits the Hurl source directly, wrapped). Enter still cannot break a
  value across lines: these are single-line values that wrap for reading, and a
  header with a newline in it would not survive being written out as Hurl.

### Added

- **Ctrl+F finds text in a report's source view.** Reports grow past a screenful
  quickly, and the only way to reach a request or a parameter halfway down was to
  scroll for it. Ctrl+F opens a find bar above the editor: every occurrence is
  shaded as you type, the current one more strongly, and a counter shows where
  you are. Enter and Shift+Enter step forward and back while the box has focus,
  F3 and Shift+F3 do the same from anywhere (so you can search, edit the script,
  and jump on without going back to the box), and Escape closes the bar. Each
  jump selects the match and scrolls it into the middle of the pane.

- **`USING(…)` can be reached without opening the source view.** The request
  node's configure dialog only drew its parameter section when the named request
  already declared parameters — so on a collection where none does, which is the
  usual state of an existing collection, the dialog showed no sign the clause
  existed and there was no way to add one. The canvas chip was no help either:
  it renders only a clause that is already there. The section is now always
  shown; when the request declares nothing it says so and points at
  Extract to parameter. Per-call overrides (`multipart.document = "{{FILE}}"`)
  have a control for the first time in both front-ends — a target box and a
  value box — and a target naming no part of a request is flagged as it is typed
  rather than written out into a flow that wouldn't parse.

- **The GUI's Headers table offers the common header names.** The terminal UI's
  request wizard has always suggested them in its Key column; the GUI's Headers
  table was a bare text box, so the names had to be remembered and typed. A
  caret beside the key opens the same list, narrowed to whatever has been typed
  so far. It is a caret rather than a popup that appears as you type, because
  someone who doesn't know the list exists would never trigger the latter — and
  a shortcut rather than a dropdown, because any header name is legal and the
  field stays free text. Only sections with a vocabulary get the caret: a query
  parameter's name is the API's business. Both front-ends now read one list, so
  they can't drift apart.

- **Jump to the active environment.** In a workspace of several hundred
  environments the one currently in effect is the row you most often want back —
  to read it, edit it or turn it off — and it is exactly the row you can never
  find again. The Environments panel now has a control that goes straight to it:
  `g` in the terminal UI, a crosshair button in the GUI's panel header. Both
  widen whatever is hiding the row first (the name filter, then the
  global/workspace source), because a "take me to it" that silently did nothing
  behind a filter would be worse than no control at all — and both leave the
  filters untouched when the row was on show all along. Neither front-end offers
  the control when no environment is active.

- **Requests can declare parameters, and PaperTrail calls say what they use.**
  Driving a shared request from a report meant editing the request itself —
  putting `{{FILE}}` where the file name went — which left it broken for anyone
  who wanted to send it on its own, and re-broke the report the moment they
  fixed it. A request now declares the names a caller may steer it by in its own
  `[Options]` section, using Hurl's native `variable:` option
  (`variable: FILE=./samples/example.pdf`). PaperBoy reads that as a **default**
  rather than an assignment: sent on its own the request uses the declared
  value, so it stays a complete working request; sent from a flow that has the
  name in scope, the flow's value wins. Nothing else about the request changes,
  and the file is still ordinary Hurl.

  `REQUEST` and `REPORT REQUEST` gained a matching `USING(…)` clause. A bare
  name in it — `REPORT REQUEST upload_document USING(FILE)` — is an assertion,
  not a binding: the value still arrives through ordinary variable scope, but
  the statement now fails loudly, at validation time and before anything is
  sent, on a collection whose request never declared `FILE`. That was the one
  real hazard of the feature: a script that reads exactly like a working one,
  pointed at an unprepared collection, quietly uploading the author's sample
  file on every row. A statement that calls a parameterised request without
  naming its parameters is a warning for the same reason.

  For a collection you can't edit, the same clause takes per-call overrides —
  `USING(multipart.document = "{{FILE}}", header.X-Run = "{{RUN_ID}}")` — which
  patch the copy being sent and leave the collection on disk alone. Targets are
  `url`, `body`, `header.*`, `query.*`, `form.*`, `multipart.*`, `cookie.*`,
  `option.*` and `basic_auth.user`/`.pass`. Adding a header this way is normal
  and allowed; naming a `form.`/`multipart.` field the request doesn't have is
  an error rather than a new field, because a typo there would send a subtly
  wrong body and still report success.

  Neither half has to be typed. The request editor's `[Options]` section now
  names the parameters its `variable:` rows declare — in both front-ends —
  because a grid of key/value cells was the one place that never said a
  `variable:` row was anything other than an ordinary option. And a request node
  in either report editor offers a checkbox per parameter the request declares,
  with the declared default beside it, so `USING(FILE)` is a tick rather than a
  piece of syntax to learn. The checklist sits above the reporting options
  because `USING` belongs to the send: a plain `REQUEST` gets it too. A
  requirement naming something the request doesn't declare is still listed, with
  no default shown, so that error can be cleared where it is seen instead of
  only in the source view; per-call overrides have no control and are carried
  through the form untouched.

  Declaring a parameter is itself two edits that have to agree — replace the
  value with `{{NAME}}`, add the matching `variable:` row — and the request
  sends something subtly wrong if they don't, so both front-ends now do it in
  one action: `Ctrl+P` on any wizard field in the terminal UI, or right-click →
  *Extract to parameter…* on a URL, body, form/multipart value or header, query,
  cookie or option value in the GUI. A name is suggested from the value (a path
  suggests its file stem, so `./samples/example.pdf` suggests `EXAMPLE`) and can
  be edited before it is created. Extracting the *same* value twice reuses the
  one declaration rather than adding a near-duplicate beside it — two fields
  carrying the same file come to read one parameter — while a name the request
  already declares for a *different* value is refused, because reusing it would
  silently repoint the field at the other one's default. In the URL and the
  body a selection extracts only the selected run; the terminal wizard's URL and
  body fields gained Shift+←/→ selection to make that possible.

- **The Postman import browses as a tree.** Looking inside a collection was a
  "Preview" button that swapped the view for a list, which read as "go somewhere
  else" when all the user wanted was to look inside the thing in front of them.
  Workspaces and collections are now rows with a caret, expanded in place. The
  workspace row is new: choosing which workspace to import from used to offer no
  way to see the collections in it, so "is this the workspace I meant?" was a
  question you answered by importing it and looking. Nothing is fetched until a
  node is opened, and each is fetched only once.

- **Tabs close from their own corner.** Every closable tab now carries a small
  ✕, drawn dim until the pointer is over it and painted in the ordinary text
  colour rather than a warning red — closing a tab is routine, not dangerous.
  Middle-click and the right-click menu still work; the built-in Request tab has
  no ✕, since it cannot be closed. The mark is interacted after the tab itself
  so it wins the overlap, otherwise closing a tab would also switch to it on the
  way out.

- **A report's parameters are edited with the right control for their type.** A
  `PARAM` block used to be a flat label: the declaration was visible but its
  default could only be changed by editing the `.trail` by hand. Each kind now
  gets the editor it deserves — `ENV` offers a dropdown of the loaded
  environments, `CHOICE` a dropdown of its own declared options, `FOLDER` and
  `FILE` a text box with a Browse button, and `TEXT`/`NUMBER` a plain box.
  Clearing the box removes the default rather than storing an empty string, so
  the parameter goes back to being required. The chip edits the *declaration's*
  default — the value that travels with the file under version control — not the
  value of the run in front of you.

- **Type-to-filter on the collection chooser.** The list of collections a report
  can bind to is as long as the workspace, and it was pick-by-scrolling. It now
  opens with the same filter box the request dropdown has always had (the code
  is now shared between the two rather than written twice), narrowing as you
  type and saying so when nothing matches.

- **"Improvements" sits beside "Regressions" in the results filter bar.** A run
  that is compared against a baseline knows both which rows came right and which
  broke, and the metric cards have always counted both — but only the breakages
  could be listed. "We fixed nine and broke two" is a different story from "we
  broke two", and the reader had no way to check the first half of it. The new
  filter selects exactly the rows whose trend is `fixed`, in the terminal UI, the
  GUI and the interactive HTML export alike, and — like every other filter here —
  it is only offered when there are rows in its class, so it never appears as an
  empty button implying nothing improved.

- **Globs take brace alternation: `MATCH "*.{webm,mov,mp4}"`.** A corpus almost
  always spells the same role several ways — a liveness clip is a `.webm`, a
  `.mov` or an `.mp4`, and the face crop beside it is named `crop_face` or
  `facefromdoc`. Matching only `*` and `?` meant one loop per spelling, so a
  script stopped describing the corpus and started enumerating it. Alternatives
  may nest, may hold their own wildcards, and work anywhere a glob does —
  `FILES … MATCH`, `FOLDERS … MATCH` and `WITH role="…"` alike. An unclosed `{`
  is still a literal brace, so a file that really is named `weird{name` matches
  itself.

- **Report columns can address a value by a filter: `jsonpath
  "$.CardInfo[?(@.key == 'full_name')].value"`.** An API that returns its fields
  as a list of `{key, value}` objects — which is common enough to be a house
  style — offered no addressable path to a named field at all, so every such
  column had to be captured in the collection and read back through a computed
  column. `==` and `!=` against a quoted string or a number are supported, and
  the left-hand `@.path` may be any dotted path within the element. A filter
  that matches once yields that value; several matches yield the list. (The
  filter already yields the matching value, so a trailing `nth 0` on top of one
  is an error rather than a no-op.)

- **A Postman collection can be read before it is imported.** A workspace list
  is a list of names, and a name is no help deciding whether this is the
  workspace you meant — the previous screen could only say "23 collections, 500
  environments, about eleven minutes". The confirmation step now lists the
  workspace's collections and opens any of them: the requests, in their
  folders, exactly as the import would land them, plus anything in that
  collection that would not convert cleanly. It is built by running the real
  conversion over the fetched collection, so it cannot promise something the
  import then doesn't deliver.

  It reads collections rather than whole workspaces on purpose. Postman has no
  "list the requests in a workspace" endpoint — the only way to know what is in
  one is to fetch every collection in it, one call each, on the same rate limit
  the import itself has to live inside. Fetching all of them to answer a
  question about one would spend the budget the screen exists to protect. So a
  collection is fetched only when asked for by name, one at a time, and each is
  remembered once read: opening it again, or coming back to it after looking at
  another workspace, costs nothing. `p` in the terminal UI, a caret per row in
  the GUI.

- **A request keeps the prose that explains it.** Postman lets each request
  carry a description, and 88 requests in the exports on hand use it — often as
  the only statement anywhere of what the request is for or what it needs. The
  importer dropped all of it. Descriptions now import as comments in the
  request's header region, where Hurl keeps them and PaperBoy already
  round-trips them. They deliberately don't join the title: the title is the
  request's *name* and is what every list in the app shows, so a paragraph
  there would be unreadable.

- **A GraphQL request imports as a GraphQL request.** Postman keeps the query
  and its variables in separate boxes, which made the importer treat GraphQL as
  a protocol it didn't speak and drop the body entirely. On the wire GraphQL is
  an ordinary JSON `POST` of `{"query": …, "variables": …}`, so that is what it
  now becomes, with the variables nested as an object rather than the string
  Postman stores them as. Variables that are half-written and don't parse are
  left out instead of being sent as a quoted blob the server would reject.

- **A request whose body is a file says so.** Hurl can send a file as a whole
  request body, but PaperBoy has nowhere to keep one — such a body writes out
  correctly and then reads back as nothing, so importing it would produce a
  request that quietly loses its body the first time the collection is
  reopened. The conversion report now names the file Postman had (or says none
  was ever chosen, which is both of the ones in the exports on hand) so it can
  be attached as a form or multipart part instead.

- **Postman's send-time switches are honoured.** Postman strips the body from
  a `GET` unless the request explicitly turns body pruning off, so a `GET`
  stored with a body is the remains of an edit rather than a request that sends
  one — importing it anyway changed what the collection did, and some servers
  reject a `GET` with a body outright. The setting is now read, and inherited
  from the folder and collection the way Postman inherits it, so the 318
  requests in one real export that deliberately keep their bodies still do.
  Where a body is left out the conversion report says so, since the text is
  plainly visible in the export. `strictSSL: false` — Postman being told not to
  verify the certificate — becomes Hurl's `insecure` option, without which the
  request imports and then simply fails against the box it was written for.

- **A switched-off query parameter survives the import.** Postman leaves
  disabled parameters out of the URL text and records them separately, so
  reading the text alone threw them away entirely. They are part of the
  request — the optional filter someone turns on now and again — and PaperBoy
  has a switched-off row for exactly that, so they now import switched off
  instead of disappearing.

- **AWS-signed Postman requests import signed.** An AWS Signature v4 covers
  the method, path, headers and body, so it can only be computed at send time —
  there is no header PaperBoy could write into the file. That made it the one
  auth type where every request underneath it silently lost its credentials.
  Hurl exposes the signing curl already does, so `awsv4` auth now imports as an
  `aws-sigv4` request option with the keys in `user`. The region and service are
  named only when the export names them, since curl works both out from the
  hostname and a blank guess would be worse than none. A session token becomes
  the `x-amz-security-token` header. Both AWS collections in the exports on hand
  store nothing in the auth block at all — Postman keeps the keys elsewhere — so
  a bare block signs with `{{aws_access_key_id}}` and `{{aws_secret_access_key}}`
  and the report says where to put them.

- **A Postman collection that authenticates with OAuth 2 arrives able to
  authenticate.** Postman fetches the token itself, behind the scenes, and
  never writes it into the export — so a collection whose folder said
  "client credentials, here is the token endpoint" imported as a pile of
  requests with no credentials on them at all, and the configuration that
  would have explained why was silently dropped. PaperBoy doesn't need any
  hidden machinery for this: a token request is just a request, and
  `[Captures]` hands its answer to the ones that follow. Importing an OAuth 2
  collection now generates exactly that — a `POST` to the token endpoint
  asserting `HTTP 200` and capturing `access_token`, placed in the folder that
  declared the auth and ahead of the first request that needs it, with
  `Authorization: Bearer {{access_token}}` added to the requests that inherit
  it. Identical configurations on six folders share one token rather than
  fetching six. Postman's choices are honoured: client credentials go in the
  Basic header or the form body as configured, and a token can be added as a
  query parameter instead. Only the grants that are genuinely just an HTTP
  POST are generated — `authorization_code` and the rest need a browser, a
  redirect and a human, so they are reported instead of half-built. A request
  that sets its own `Authorization` keeps it: real exports routinely have a
  hand-written token request sitting inside the folder that configures OAuth 2,
  which would otherwise end up asking for a token using a token it doesn't have
  yet. Where Postman stored no client credentials (it keeps them outside the
  export, which is most of them) the request refers to `{{oauth_client_id}}`
  and `{{oauth_client_secret}}`, and the conversion report says so.

### Fixed

- **A wall of errors no longer hides the results.** A run that fails at one
  step fails at it for every row, so the error list above the grid was
  routinely as long as the table — forty wrapped errors pushed the rows off the
  bottom of a pane that doesn't scroll, leaving no way to reach the very thing
  the errors were about. The list is now a folding, scrolling box of bounded
  height headed by its own count.

- **A file override may be written the way the collection spells it.** A
  `[Multipart]` file row *stores* the path alone — `file,PATH; TYPE` is how a
  `.hurl` file writes it — so a report that copied that spelling into
  `USING(multipart.clip = "file,{{V}};video/webm")` (the obvious thing to do,
  since it is what the row looks like on screen) sent
  `file,file,/a/b\;video/webm; video/webm` and failed on a path nobody had
  written. Both spellings are now read the same way, and one that names no
  content type keeps the row's own.

- **A long path in the run settings is shown by its end.** A `FOLDER`/`FILE`
  parameter's box is narrower than the answer, and it showed the front of it —
  but every corpus under one tree shares a prefix, so
  `/home/you/Development/dfa_in…` said nothing about which folder was actually
  selected. It now reads `…les/absolute/trimmed`, and clicking in swaps the
  abbreviation for the whole value with the caret at the end.

- **`USING(…)` is accepted on either side of `AS`.** `REPORT REQUEST x USING(…)
  AS y` — the order every documented example writes, and the natural one, since
  the alias reads as a trailing label — was a syntax error; only
  `AS y USING(…)` parsed. Both orders now parse to the same statement.

- **A declared parameter is no longer warned about as possibly unset.** A
  request that declares its own defaults with `[Options] variable:` was still
  reported as "may not be set" by the report validator, which made a properly
  parameterised collection noisier than an unparameterised one — exactly
  backwards. Names the request declares are now known to be set; an undeclared
  `{{VAR}}` beside them still warns.

- **A report opens on the tab you left it on.** Clicking a report in the
  workspace tree always landed on the results grid if it had any, so reading
  the source of two reports side by side — open one, open the other, go back —
  meant re-picking Source on every visit. The chosen tab now travels with the
  parked run. A run that *finished* while the report was put away still opens
  on its rows: that tab was picked before there was anything to see.

- **A long line in the report block editor can be scrolled to.** The blocks
  pane only scrolled vertically, and chips are laid out on one non-wrapping
  line (a clause broken across two lines reads as two statements) — so a
  request carrying a `USING(…)` and a `SHOW(…)` simply ran off the right edge
  with no way to reach its tail. The pane now scrolls both ways, sized to its
  widest row rather than to the pane.

- **Tab stays inside a dialog.** The dimmed sheet behind a dialog swallowed
  clicks but not keyboard focus, so tabbing past the last field walked on into
  the panels underneath — where the next keystroke went into whatever request
  or environment the dialog was asking about. Focus is now confined to the
  dialog, as it is in every other desktop dialog.

- **A report bound to a Postman collection no longer claims the collection
  isn't loaded.** PaperBoy treats a Postman `.json` export as a collection
  everywhere else — the workspace tree lists them, opening one imports it, the
  report settings dropdown offers them, and the headless runner runs them — but
  report *validation* read the bound file and tried to parse it as Hurl text.
  JSON is not Hurl, so the parse failed and every request name in the report was
  checked against nothing, under the message "The collection isn't loaded, so
  request names can't be checked yet" — about a file the user could see selected
  in the settings panel. The primary collection and each `AS` helper are now
  imported the same way the runner imports them.

- **Opening an environment you already have loaded reloads it, instead of
  asking an unanswerable question.** Pressing Enter on a workspace environment
  that was already open matched on its *name* alone, so the same file counted as
  a clash with itself: the terminal UI raised the four-way Replace / Keep both /
  Abort / Rename popup, in which none of the answers is "just show me the file
  I asked for", and the GUI quietly added a second `dev (2)` beside the stale
  original. The two cases are now told apart by where the environment came from
  — same file (by path, resolved so a relative and an absolute route to it
  count as one, or same git origin) is a reload, refreshed in place and keeping
  the entry's identity so linked collections stay linked. Two genuinely
  different files that happen to share a name still clash, and still ask.

- **The environments panel says which key changes its source.** With a
  workspace open the panel shows only some of the environments, and the `o` that
  cycles between Workspace, Global and All was documented only on the help
  screen — so a list that looked short for no apparent reason stayed that way.
  The key now sits on the panel's own border beside `a` and `/`, and only when
  there is a workspace to switch between, since with global environments alone
  it does nothing.

- **The environments panel's source filter says "All", not "Both".** The button
  sits *before* the two it refers to, so "Both" was a pronoun with nothing behind
  it yet — you had to read on to find out what the two things were. (GUI only;
  the terminal UI's filter is unchanged.)

- **Edits to a report survive a look at something else.** Opening another file
  in a workspace — an environment in a neighbouring folder, say — and coming back
  to a report showed the report as it was on disk: the block editor was rebuilt
  from the file on the way back in, so everything typed since the last save was
  quietly gone. There was no prompt and no error, which made it the worst kind
  of data loss: the one you only notice later. An editor with unsaved changes is
  now parked when it is closed and handed back when the same report is reopened,
  so navigating away costs nothing.

- **A report can bind to a collection that isn't open in a tab.** Picking a
  collection in the block editor kept reporting "The collection isn't loaded, so
  request names can't be checked yet", because bound collections were only ever
  looked up among the open tabs — and in a workspace the `.hurl` you point a
  report at is usually one you have not opened. The reference is now resolved
  against the report's own folder and parsed from disk when no tab has it, so
  request names validate and autocomplete, and a report whose collection was
  never opened simply runs. An open collection still wins, so unsaved edits are
  what you are checked against; `git:` references are never fetched, because
  validation must not go near the network.

- **Chips no longer lose their padding when they carry a modifier.** A chip
  tethered to another one is laid out with the gap between them set to zero, and
  a child `Ui` inherits its parent's spacing — so the zero leaked *inside* the
  chip and its text box came out flush against its label. Only rows with a
  modifier were affected, which is why `AS document` looked cramped next to
  every other chip. The frame now restores the normal item spacing for its
  contents; the tether itself is unchanged.

- **Every file picker opens where the last one left off.** The report editor's
  pickers — corpus folders, baseline files, parameter defaults — always started
  at the top of the workspace, so picking three files from the same deep folder
  meant walking down to it three times. Finished dialogs now record the folder
  they landed in, and a picker with no starting folder of its own begins there.
  The parameter picker additionally starts from the value it is editing, resolved
  against the report's folder.

- **The default-environment warning reads in every language.** The em dashes in
  the report warnings were written as raw bytes rather than characters, so the
  message arrived as "isn't loaded â€" pick another before running". They are
  now proper characters in all three languages.

- **A long "Run settings" line no longer eats the report toolbar — or drags the
  whole report off the left of the pane.** The chip is the only item on that row
  that stretches, and it was laid out before the buttons beside it, so on a pane
  narrower than the settings were long it claimed every remaining pixel and
  pushed Export and Save baseline past the left edge of the editor. Worse, an
  overflowing row widens the region it sits in, so everything below it — the
  metric cards, the filters, the results grid, the detail pane — was drawn
  hanging off the left too, clipped mid-word, which is what made the view appear
  to lose space from the wrong side after dragging a splitter. The chip is now
  laid out last, taking only what the buttons leave, and its one-line eliding
  actually applies: a widget silently overrides the wrap settings of the text it
  is given unless that text is already laid out, so the "…" the chip asked for
  was never being used. Long settings now shorten to fit and read in full on
  hover, and nothing on the row goes without.

- **Selecting a request no longer nudges the rows around it.** A tree row is a
  selectable whose frame only appeared once the row was picked or hovered, and
  because a frame's stroke is compensated inside its own margin, the framed row
  came out two pixels wider and taller than the frameless one — so clicking a
  request grew its name and pushed every request under it down the panel. The
  border is now drawn *inside* the row that was already there instead of around
  it, so selection and hover only recolour a row that never moves — and the
  list keeps its original spacing rather than every row reserving room for a
  border it isn't showing.

- **The request and workspace trees are tighter.** Rows were separated by the
  app-wide gap between *controls* and padded like buttons, which spaced a
  folder of requests out as if each one were a thing to press. A tree row is
  one line of a list, so rows now sit on their own, denser rhythm — more of a
  long folder fits on screen, and the tree reads as one block instead of a
  stack of widgets. The environments panel is a list of rows too, and is
  spaced to match rather than being the airy one under the trees.

- **Environment rows light up under the pointer.** Every other list in the app
  says which row a click is about to land on; the environment list, alone,
  showed nothing at all, so double-clicking a row to activate it was aimed
  blind. Collapsible tree rows now paint the same hover wash the request tree
  does.

- **A huge environment value no longer swallows the panel.** Values wrap so a
  token can be read rather than scrubbed through, but a JWT wraps to a hundred
  lines, and one variable was pushing every other one off the screen (and the
  Add button with them). A wrapping field now grows to at most six lines and
  scrolls within itself after that — the whole value is still there to read,
  select and edit, and the variables around it stay put. The same cap applies
  to header, parameter and URL fields. A field only takes the viewport when it
  actually overflows, so a one-line URL still sits on the same row as the
  method picker and Send.


  Workspace tab a request kept its pass/fail tick and its response only while
  the file it lives in stayed loaded: opening another folder re-read that file
  from disk, and a freshly parsed request has never been run, so both the
  marker and the response were gone on the way back — at the exact moment
  someone goes to compare one request's answer with another's. Results are now
  parked per file, like unsaved edits already were, and handed back when the
  file returns; the tree draws the marker for requests whose collection isn't
  loaded too, since being run is a fact about the request, not about which file
  the tab happens to hold. Results are matched by *what* the request is as well
  as where it sits, so a file changed outside PaperBoy can't hand a stale
  response to whatever now occupies that position, and they stay in memory —
  a response is a point-in-time answer from a server and has no business
  surviving a restart. Both front-ends show it.

- **A request row is clickable all the way across.** A row in the request tree
  is a method badge, a name and a couple of markers, but only the name was a
  widget — clicking `GET`, or the gap after the name, did nothing, so picking a
  request meant aiming at its text. The whole line is one target now, and
  hovering it says so. (The terminal UI hit-tests by which line a click landed
  on, so its rows have always worked this way.)

- **A collection with an unexpected field imports again instead of arriving
  empty.** Postman's export format is only loosely enforced by Postman itself,
  and a field documented as a string turns up as anything — every one of the
  real IDKit workspace exports carries `{"key": "tokenRequestParams",
  "value": []}` inside its oauth2 block. The importer read those fields
  strictly, and serde abandons the *whole* document on the first type error, so
  a single unexpected array in one auth block emptied a workspace of all its
  requests. Worse, an unreadable collection and an empty one looked identical:
  the failure was reported as "no requests". String fields now coerce — numbers
  and bools stringify, and a structure or `null` reads as blank — so a shape we
  don't understand costs one value rather than the collection, and a collection
  that genuinely cannot be read now says so as a conversion note.
- **An imported request keeps its path variables.** Postman writes a URL
  placeholder twice — as `/:batch_id` in the URL text, and again in a list of
  declared variables holding the value to put there. The importer read only the
  text, so fifty requests in one real export arrived asking the server for a
  batch literally named `:batch_id`, and the mistake was invisible until the
  404 came back. Declared placeholders now import as ordinary `{{batch_id}}`
  variables, keeping the request parameterised instead of baking one value in,
  and the value Postman would have substituted is carried into the collection's
  variables. Only whole path segments are rewritten and only for names the
  export declares, so a port (`host:8080`), a scheme and a colon in a query
  value are left alone. Path variables belong to a request but a `.vars` file
  holds one value per name, so when two requests declare the same name
  differently the first is kept and the clash is reported rather than guessed.

- **A variable nothing defines no longer looks perfectly fine.** A typo'd
  `{{ tokn }}`, or a collection run before its environment was activated, was
  the only broken thing on screen with no mark on it: the editor coloured every
  *known* variable by its status — green for loaded, cyan for literal, orange
  for loading, red for failed — and painted unknown ones in plain body text,
  identical to the characters around them. The request then ran, and the
  mistake surfaced minutes later as an unexplained 401 from a server that had
  been sent the literal text `{{ tokn }}`. Undefined variables are now red in
  both front-ends and listed in the substitution legend, the GUI names them in
  a band above the request editor so the ones scrolled out of view still count,
  and the terminal UI names them in the status line when a request is sent (it
  runs requests through its own path, which had been left out). Names a
  request *captures* from an earlier response are treated as defined even
  before they hold a value, since "log in, then use `{{ token }}`"
  is correct and warning about it would only teach you to ignore the warning.
  The run is reported, not blocked — sending a literal `{{ tokn }}` is valid
  Hurl, and refusing to send is a worse answer than sending and saying why it
  failed.

- **Switching environments takes one gesture.** The buttons that activate, link,
  save and delete an environment live inside the row's collapsing body, so
  changing which environment is active meant expanding a row, clicking *Active*,
  and folding it back up — three gestures for the thing the panel is most often
  opened to do, repeated every time you moved between staging and production.
  The row header now answers directly: double-click it to activate (and again to
  deactivate), or right-click it for the same actions the body offers without
  opening it at all. The menu names them by what the click will do, so an active
  environment offers *Deactivate* rather than a button labelled *Active* that you
  have to reason about.

- **An imported collection keeps its folders in the workspace tree.** Postman
  exports nest their requests in folders, and importing one names each request
  after the path it came from — `Auth/Login`, `Auth/Tokens/Refresh`. The
  workspace tree then threw all of that away and listed only the last segment,
  so a hundred requests from twenty folders arrived as one flat run of names
  with several rows called `Login` and no way to tell them apart. Those titles
  now nest: each segment is a folder row that opens and closes like any other,
  starting closed, with the folders holding the request you have selected opened
  for you so it is never hidden. The requests list inside a single collection
  already read `/` this way — it is the workspace tree that was ignoring it.
  Both front-ends, and a collection you have only expanded (never opened) nests
  too.

- **A finished Postman import says what it did.** The dialog used to simply
  vanish on success: a tab quietly switched, the request panel still showed
  whatever was open before, and nothing said what had landed or where. It now
  ends on a receipt — the workspace's name, how many collections and
  environments came with it, the folder they were saved to, anything that had
  to be skipped, and the fact that the folder is now a tab with its collections
  listed on the left. An import that finishes while it is running in the
  background brings the receipt back on screen, because that is exactly the case
  where nothing else would have told you.
- **Every request in the workspace tree says what it does.** The `GET`/`POST`
  badge used to appear only for the requests of the collection currently loaded;
  every other expanded collection was a list of bare names, so finding the POST
  meant opening files one at a time. The method is now cached alongside the name
  and shown for every listed request, in both front-ends.
- **A report's run settings are easier to find, and easier to trust.** The
  values a report will run with used to be a dim, truncated label sitting beside
  a separate *Run settings* button, and a line you can read but not act on reads
  as a status message rather than a question. The summary is now the control
  itself: click it (or press `p`, in both front-ends) to change the values.
  Anything unanswered is painted in the colour the app uses for "not settled
  yet" — or the error colour where it would actually stop the run — so an
  unanswered report looks unanswered. Both front-ends now call the thing by the
  same name, *Run settings*, and a table or preview left on screen after its
  answers have changed says *changed since this run* rather than being described
  by values it wasn't produced with. The terminal UI's binding panel is also
  sized to what it holds, so a long base directory can no longer wrap and push
  the run-settings line out of sight.
- **Importing from Postman is where people look for it.** It used to be a leaf
  three levels down — *Open ▸ Workspace ▸ From Postman…* — which asks a
  newcomer to decide that what they want is a "workspace" before they can find
  the word "import" at all. **Import from Postman** is now its own top-level
  File entry in both front-ends, and it offers the two routes by what the user
  actually has: *From an exported file (.json)…*, which needs no API key and
  works out by itself whether the file holds a collection or an environment,
  and *From my Postman account…*, which connects and brings whole workspaces
  over. The old deep entry stays where it was, renamed *From a Postman
  account…* so it can't be confused with the file route, and an empty request
  list now offers the import directly — that is the screen where "where are my
  requests?" is being asked.

- **The Postman importer says what it wants of you.** The first thing the
  importer asks is where your API key comes from, and it defaults to reading it
  from 1Password rather than having you paste one — deliberately, because a
  pasted key is a live credential while a reference is only its address. But it
  never said so: the field showed `Private/Postman/credential`, which reads like
  a value you should already have, and nothing mentioned that the key is fetched
  fresh on every run, that nothing is stored, or that 1Password's `op` command
  has to be installed. Each source now carries a line of plain English saying
  exactly that, and the examples are written as shapes (`vault/item/field`) so
  they cannot be mistaken for answers. The workspace field says "leave blank to
  choose from a list" rather than "blank: choose from a list", and the Hurl
  conversion note no longer names a file the user has not seen yet.

- **The desktop dialogs all look like the same program.** A pass over every
  window and dialog found four things drifting: the Postman and Git wizards
  painted every field label in the accent blue while the rest of the app uses
  dim grey and saves accent for status; the run-settings modal drew its own
  title at body size, next to dialogs whose titles are a size larger; the
  parameter cards annotated themselves at a size no other text in the app uses;
  and the confirmation dialogs left their question uncoloured, so the sentence
  the dialog exists to ask was fainter than the buttons under it. All four now
  follow the same rules, the finished-import dialog leaves by *Close* rather
  than *Cancel*, and a test paints every dialog and fails if any of them
  reaches for a third text size.

- **A Postman import no longer stops the desktop app.** Bulk imports are paced
  around Postman's rate limit and can run for many minutes, and the dialog held
  the whole app while they did — nothing to answer, and nothing else possible.
  The download step now sits over a working app rather than in front of one,
  and *Continue in the background* puts it away entirely: progress carries on
  in the status bar, clicking there brings it back, and it reappears by itself
  if the import fails or needs an answer. Opening the importer while one is
  already running returns to that one instead of discarding its progress.

- **A ground-truthed `DETAIL` column says whether it was right.** A column
  carrying both `DETAIL` and `TRUTH` leaves the grid for the drill-down, and
  with it went the green/red that said whether the answer was correct — so the
  one place the full value is actually read was the one place that stayed
  silent about it. The section heading now carries the verdict, and a wrong
  answer says what was expected instead, in the desktop app and the interactive
  HTML export alike. An unlabelled row still says nothing rather than borrowing
  the appearance of one that passed.

- **No workplace-specific names in the code.** Test fixtures, sample values and
  the report editor's block-preview chips used real internal project and
  environment names. They now use neutral ones (`api_staging`, `api_dev`,
  `classify_result`, `samples/real`), so nothing about a particular API is
  carried in the source.

- **The run-settings summary is legible.** The line naming the values the next
  run will use sat in the toolbar at the small text style — finer than the
  report it describes, and it is meant to be read. It is set at body size now,
  with the whole of it on hover when the toolbar has to truncate it.

- **A picture's path in the drill-down is readable again.** The caption under a
  full-size picture inherited the panel's justified column layout, which spread
  its first line's letters across the full width (`/ h o m e / j o n a…`). It is
  laid out plainly now.

- **A Postman import no longer queues behind its own latency.** Items were
  fetched strictly one at a time, so on a link with high round-trip times the
  import crawled at one or two items a second even with hundreds of calls still
  available in the account's allowance. Up to six fetches are now in flight at
  once. The pacer is still the sole gatekeeper — it hands out slots without
  holding its lock across the wait, so workers sleep in parallel rather than
  queueing on each other — and results are put back into request order before
  anything is written, so the names given to duplicate items don't change from
  run to run.
- **The test suite no longer invokes the real `op` or `aws` command.** Running
  the tests could pop up a 1Password authorisation prompt: the asynchronous
  secret resolution already swapped in a do-nothing resolver under test, but
  the synchronous path used when parsing a `.vars` file or resolving a single
  reference still shelled out for real. Both now go through the same
  test-aware default.
- **A slow Postman import now says what it is waiting for, and how much
  allowance is left.** Listing a large workspace draws on Postman's strictest
  rate limit, so the importer paces itself and backs off when told to — but
  only the *download* screen ever drew that, leaving the listing step sitting
  on "Checking what that workspace holds…" for minutes with nothing to
  distinguish it from a hung app. The busy line now names the reason for the
  wait and how long it has been waiting, and both front-ends show the account's
  own figures, taken from the rate headers we were already reading and
  discarding: calls left before the window resets, calls left this month, and
  the spacing currently being kept between calls. The remaining-time figure is
  also labelled as the estimate it is — it moves about as paced waits land
  inside the average.

- **The Postman wizard stops moving under the cursor.** Choosing where the API
  key lives changes the label beside the key field ("API key" versus
  "1Password item"), and both front-ends were sized to their contents: in the
  terminal the value column jumped sideways, and in the GUI the whole dialog
  grew and shrank. The label column and the dialog width are now reserved for
  the widest source, so switching between them changes nothing but the label.

- **A GUI dialog now behaves like a dialog.** They were anchored to the middle
  of the window and fixed in size, so one could not be dragged aside to read
  what it was covering, and the file/collection pickers inside the git and
  Postman wizards were stuck at a few visible rows however large the window
  was. Dialogs now open centred but can be moved, the two wizards can be
  resized (with their lists growing to fill them), and the app behind is
  covered by a dimmed sheet that blocks clicks and keyboard shortcuts — so a
  second wizard can no longer be opened on top of the first, and Ctrl+S no
  longer saves the tab hidden behind the dialog. The sheet blocks *input*
  only: the app keeps painting and background work (a git fetch, a running
  report) keeps finishing while a dialog is up.

- **A workspace downloaded from git arrives with its environments and
  reports.** The recommended file filter took `.hurl` and `.json` only, so a
  repo holding requests, `.vars` environments and `.trail` reports downloaded
  the requests and quietly dropped everything they needed to run — the only way
  to get them was "All files", which also dragged down every unrelated binary in
  the repo. The recommended filter is now "files PaperBoy can open" and covers
  all four. Workspaces already pinned to the old filter keep working.

### Changed

- **Running a report that asks for values now always stops at the questions
  first.** Run opens the run settings; Run again — from the settings — starts
  the run. The values decide what the run *means* and a run can take minutes,
  so they are worth a glance on the way past; more practically, this is the way
  back to them once results have filled the screen, which previously took
  knowing that `p` existed. Opening the questions discards nothing, so the
  unexported-results warning is held back until the run actually starts.

- **Hints no longer explain the arrow keys.** Every list in the app said
  "↑↓ move", which is the one thing nobody needs telling — it crowded out the
  keys that *are* worth knowing in the same line. Arrows are still advertised
  where they don't just move a cursor: `Shift+↑/↓` reorders, `←/→` picks or
  steps into a folder, `↑/↓` changes an export format or a colour channel.

- **`p` toggles a report's questions, and the hint says so.** A report that
  asks for values opens on them, so the old "Esc back" pointed at a step its
  user never took. `p` now closes the questions as readily as it opens them —
  the way `v` toggles the results grid — and the hint reads "p show the
  report". Esc still works, unadvertised.

- **Long pick-lists in a report filter as you type.** The environment and
  choice pickers used to treat any letter as "cancel", which made picking one
  of a dozen loaded environments a scroll. Typing now narrows the list on a
  case-insensitive substring, Backspace widens it again, and `j`/`k` no longer
  move the cursor there — a letter is a letter.

- **Clicking a report's results grid or its questions selects the report.**
  Both moved their own cursor while keyboard focus stayed on the panel beside
  them, so the next keypress went somewhere the user wasn't looking. Run
  settings rows also answer the mouse now: one click selects, a second opens
  the row's editor.

- **Save no longer asks whether you meant it.** Saving a collection,
  environment or report back to the file it came from used to raise a
  confirmation counting the changes about to be written. Overwriting that file
  with those changes is what Save *means*, so the dialog was asking the user to
  confirm the thing they had just asked for — two keystrokes on the way to
  every save. It now writes immediately. *Save As* still confirms before
  overwriting a **different** file, which is a real surprise worth catching.

### Added

- **The GUI asks a report's questions on the way to a run.** A report that
  declares `PARAM`s now stops at a run-settings dialog when Run (or Dry run)
  is pressed: one tinted card per parameter in the Blocks editor's own idiom,
  a drop-down for a closed set of answers or for an environment, a Browse
  button beside a `FOLDER` or `FILE` path, and the raw name and type dimmed
  alongside for anyone who goes on to read the source. Both Run and Dry run
  are offered as exits whichever button opened it, and neither will start
  while a required value is missing. The questions are asked once per editing
  session — so a preview can be followed straight by the run it previewed —
  and again only when the report changes what it declares. A `Run settings`
  button and a summary of the chosen values (`REGION=au · TICKET=FR-12`) sit
  in the toolbar, so what the next run will use is always on screen and one
  click away. Answers are remembered per report between runs and survive a
  trip to another tab, and a dry run previews with the same values the real
  run would use. The form is built by the shared core, so the two front-ends
  can't drift apart.

- **The terminal UI asks the same questions the same way.** A report that
  declares `PARAM`s no longer opens on a run-settings *view* it takes an Esc to
  leave; the questions come up in a box over the report when Run (`r`) or Dry
  run (`d`) is pressed, so what you're about to run stays on screen behind
  them. `r` and `d` inside the box are both exits — either one counts as the
  answer, so previewing and then running doesn't ask twice — and Esc puts the
  box away without answering. Like the desktop app, the questions are asked
  once per editing session and again only when the report changes what it
  declares; `p` reopens them, and the binding panel names the values the next
  run will use.

- **A comparison can be pointed at its two stacks by parameter.** An `ENVS`
  clause may name an environment (or a `FILE(…)` snapshot) through a parameter
  — `BASELINE("{{BASELINE_ENV}}"), COMPARISON("{{COMPARE_ENV}}")` — so the
  report that compares staging against dev this week compares another pair next
  week without being edited or copied. Both halves of a comparison resolve the
  same way, so the collapse still finds the rows the loop produced. Validation
  judges such a name by what it means rather than by what it says: it must name
  a declared `PARAM` (an `ENVS` clause is read before anything has run, so a
  capture or an assignment would mean something different depending on where
  the run had got to), and a default that currently names an unloaded
  environment is a warning rather than the error a literal name gets.

- **The terminal UI asks for the values a report declares.** A report with
  `PARAM`s opens on a *Run settings* view (`p` from the source, Esc back)
  listing one row per parameter: what it asks for in words, the value this run
  will use, and its raw name and type dimmed beside it. Enter opens whichever
  control the type deserves — a list of a `CHOICE`'s own choices or of the
  loaded environments, the file browser for a `FILE`/`FOLDER` (stored relative
  to the report, like `# root:`), a text field for the rest — and a value the
  type wouldn't accept is refused there rather than at the run. Pressing `r`
  with a required value still unanswered doesn't run: it says which one and
  puts you back on the row. The answers are remembered per report (and survive
  a restart), so a report someone runs every week opens on last week's answers
  and is a glance and an `r`.

- **Reports can ask for a value before they run.** A `PARAM` statement declares
  a variable whose value is offered to the user rather than baked into the
  file, so a report that differs from run to run only by its environment, its
  input folder or an API version no longer has to be edited or copied to be
  re-run:

  ```
  PARAM ENV    TARGET  = "staging_au"            LABEL "Environment"
  PARAM CHOICE("v4.2", "v4.3") VERSION = "v4.3"  LABEL "API version"
  PARAM FOLDER IMAGES  = "./tickets"
  ```

  A parameter is an assignment the user has a say in — `{{TARGET}}` reads it
  like any other variable — with a type (`TEXT`, `NUMBER`, `ENV`, `FOLDER`,
  `FILE` or `CHOICE(…)`) so each front-end can put the right control behind it,
  and an optional `LABEL` to prompt with. Omitting the default makes the
  parameter required. Parameters live in the prelude, so the whole set can be
  read off a report without running it; validation says so when one is written
  too late or hidden in a loop, when two share a name, or when a default
  disagrees with its own type. Where no `LABEL` is written one is derived from
  the name rather than shouting the identifier at whoever is running the
  report — `TICKET_REF` asks for "Ticket ref" — and two parameters that end up
  asking the same question are flagged. A run binds whichever values it was
  given, falling back to the declared defaults, and holds them to the same
  rules as the defaults — a choice off the list, a number that isn't one, or a
  required parameter nobody supplied stops the run with a reason instead of
  producing plausible-looking rows built from a URL with a hole in it. The run
  settings that offer the values, and the `--param` flag that supplies them
  headlessly, are next.

- **The Postman importer remembers where your key lives.** A key read from
  1Password, SSM or the environment is kept as a *reference* — the address, not
  the credential — and offered back next time, the same way the git wizard
  offers the repositories you have used: a dropdown under the key field in the
  terminal (↓ to open), a Recent menu beside it in the GUI. The list is
  filtered to the source you have chosen, so picking SSM doesn't offer
  1Password paths, and only references that Postman actually accepted are
  kept. A pasted key is never written to disk.

- **The Postman importer offers 1Password first.** A pasted API key is a live
  credential sitting in a text field, where a reference is only its address, so
  the wizard now opens on 1Password and lists pasting last. Pasting is still
  supported, and an existing key is still recognised for whatever source it
  came from.

- **The GUI File menu names what it opens before where it comes from.** It used
  to lead with the source — "Open", "Open from Git", and a bare "From
  Postman…" that never said what a Postman import produces. It now follows the
  terminal's shape: **Open ▸ Workspace ▸ From Postman…**, with every source for
  a thing listed together (a file, a folder, Git, Postman), and **Save As ▸
  Collection ▸ To Git…** the same way round. Entries that cannot work — pushing
  a workspace that never came from git, saving a report with none open — stay
  visible but disabled rather than being hidden or silently failing.
- **Reports load from Git in the GUI.** The terminal has always offered it; the
  GUI's git wizard only knew about collections, environments and workspaces, so
  a `.trail` living in a repo had to be cloned by hand first. Open ▸ Report ▸
  From Git… now lists the repo's `.trail` files, opens the chosen one in the
  report editor, and remembers where it came from so Save As ▸ Report ▸ To Git…
  pushes straight back to it.

- **The GUI's git wizard offers the repositories you have already used.** The
  terminal has kept a list of recent remote URLs for a while and offers it under
  the URL field; the GUI kept writing to the same list but never showed it, so a
  git URL had to be typed out (or pasted from somewhere else) every time. Both
  the load and the save wizard now show a **Recent** menu beside the URL field,
  backed by that same shared list — a repo opened in one front-end is offered by
  the other — and both URL and token fields carry their examples inside them.

- **The GUI's Postman importer asks where the key lives, like the terminal
  does.** The connect step wanted an API key and hinted, in prose, that a
  provider reference could be typed instead — which only helps someone who
  already knows the syntax. It now offers the source (pasted key, 1Password,
  AWS SSM, environment variable) beside the field and writes the reference
  itself, so a 1Password user types the item path their password manager shows
  them. The remaining steps lost their stacked explanations: the fields carry
  their examples inside them and the window title says what the dialog is, so
  the options screen no longer repeats it back.

- **Every GUI dialog can be left by Escape or by its corner.** The windows had
  no ✕ and ignored Escape, so a dialog opened by accident could only be
  answered — and the destructive confirmations re-arm themselves when they are
  clicked away, so "wait for it to go" was not an option either. All of them
  (rename, new name, theme editor, export results, revert to saved, the unsaved
  quit/close warnings, the workspace reload offer, the Postman importer, the
  git load wizard and the report node wizard) now carry a close button and
  treat both it and Escape as their own Cancel, so dismissing does exactly what
  the Cancel button did — an unanswered reload offer, for instance, is still
  recorded on the tab and comes back next launch rather than being lost.

- **The wizards say less and show more.** The Postman importer, the git load
  wizard and the git save wizard were each a stack of fields with a sentence of
  explanation underneath every one — a screen of prose to answer two questions.
  They now follow the request editor's shape: a label column with the value
  beside it, and the shortcut keys on the panel's bottom border rather than
  taking a row of the body. What a field wants is shown as a dim example *in*
  the field, where the answer is about to be typed ("https://github.com/owner/
  repo", "Private/Postman/credential", "blank: choose from a list"), so the
  explanation is read at the moment it is needed and costs nothing when it
  isn't. The Postman connect step went from twelve rows to four and the git
  ones from eight to two; the wording that survived is shorter throughout. If
  it took a paragraph to say what a field was for, the field was not clear
  enough.

- **Reports export as PDF.** `# output: pdf`, or a `.pdf` filename in either
  front-end's export dialog, writes a printable landscape A4 document: the
  table sized to its content and fitted to the page, the column headers
  repeated on every page, cells tinted exactly as the spreadsheet and the HTML
  tint them, an `IMAGE` column's pictures embedded at the size the clause asked
  for, and the statistics and ground-truth figures in the footer. `DETAIL`
  columns are left out of the table — paper has no click, and a drill-down
  column is usually a whole response body that would crush every other column
  in a printed grid; the lossless exports still carry them. The file is
  assembled by hand rather than through a PDF crate, so the format costs no new
  dependency: text is wrapped here against Helvetica's real glyph widths, a
  JPEG is embedded byte-for-byte as the DCT stream it already is, and anything
  else reuses a PNG's own compressed pixel stream.

- **The Postman importer takes a key reference, not just a key.** The wizard's
  API key field now accepts the same `{{ … }}` provider references a `.vars`
  file does — `{{ op://Private/Postman/credential }}`, `{{ ssm:/path }}`,
  `{{ env:NAME }}` — resolved when you press Enter, so nobody has to fetch a
  live credential out of 1Password and paste it into a form (the headless
  `--postman-key` has accepted these all along; now the front-ends match). An
  import lists, plans and downloads with a client apiece, so the resolved value
  is held for the run rather than prompting three times, and — like every
  resolved secret — it is never written to disk. A reference the provider won't
  answer is reported as such instead of being sent as a key. The terminal
  wizard no longer expects you to know that syntax: its first row is a **key
  source** — Paste, 1Password, AWS SSM or an environment variable — and once
  you have picked one you type only the part you can read off the provider (the
  item path 1Password's own "Copy Secret Reference" gives you, the parameter
  name, the variable name) and the wizard assembles the reference. Only a
  pasted key is masked on screen; an item path is an address rather than a
  credential, and hiding it would only stop you checking you typed it right. A
  wizard reopened on an existing key shows it the way it was entered, and
  someone who already knows the syntax can still type it in full — it is
  recognised rather than wrapped a second time.

- **A report says what moved, not just how it scored.** Two runs that both score
  98% are not the same run if one of them fixed three rows and broke three
  others, and the accuracy figures cannot tell them apart. The metrics header —
  in the exported HTML, in the GUI and in the terminal — now leads with how the
  run moved against its baseline: how many rows were **Fixed**, how many
  **Regressed**, and how many are **Still wrong**, or a single "Nothing moved"
  where every scored row landed where it did last time. The xlsx `Metrics` sheet
  and the JSON export carry the same figures as numbers, so a CI gate can ask
  "did anything regress?" without counting rows. A run with no baseline says
  nothing about movement: it hasn't stayed still, it has nothing to have moved
  from.

- **The exported HTML report has a dark mode.** It was a white page whatever the
  screen it was opened on, which is a bright thing to hand someone at the end of
  a long day. It now follows the reader's own system setting, and carries a
  **Dark**/**Light** toggle at the end of its toolbar for when the two disagree
  — a dark desktop and a report going on a projector. The choice is remembered
  between openings where the browser allows it. Every colour in the file now
  comes from one palette declared in one place, including the confusion matrix's
  heatmap, which is mixed back toward the page rather than glowing on it.

- **Open an exported report where it belongs.** The interactive HTML export is
  written to be read in a browser and the xlsx in a spreadsheet, but both
  front-ends stopped at naming the file, leaving you to go and find it. After a
  successful export the terminal UI opens it with **Ctrl+O** and the GUI grows
  an **Open** button beside Export, each handing the file to the desktop's
  default application. The offer only stands while the file still describes the
  run on screen — a rerun withdraws it, because an "open" that shows the
  previous run's numbers is worse than none.

- **The terminal results view states the score and filters the rows.** It drew
  the grid and nothing else, so a ground-truthed run had to be exported to find
  out how it did, and there was no way to ask for just the rows that were wrong.
  A summary is now pinned above the grid — compared, incorrect and accuracy per
  scored column — and **`/`** cycles the same filters the GUI's bar and the
  interactive HTML export offer (All, Differences, Incorrect, Regressions). The
  results panel's own title says which filter is up and how many rows of how
  many it leaves on screen, so the grid pays no rows for it. Both read from the shared
  metrics and filter modules, so all three views quote the same accuracy and
  hide the same rows. A report with no ground truth and nothing to filter is
  drawn exactly as before.

- **`TRUTH`, `DETAIL`, `STATISTICS` and `IMAGE` are syntax highlighted.** The
  per-column clauses were the only part of PaperTrail the source view treated as
  plain data, so `TRUTH "pass" DETAIL` read as a column name and a string. They
  now take the same colour their editor chips carry, and their arguments
  (`WIDTH`, `HEIGHT`, `FIT`, `MEAN`, `COUNT`, …) are accented — but only inside
  their own parentheses, so a column honestly called `count` or `width` stays
  plain text.

- **The GUI results view has confusion matrices and per-row drill-down.** Each
  ground-truthed column's matrix is drawn under the metric cards, shaded off the
  same ramp the HTML export uses, and every non-empty count is a button that
  selects the rows it counted. A row with pictures or `DETAIL` columns gets an
  expander that opens a panel holding its pictures at full size, its detail
  columns in full, and a field-by-field diff against the baseline where there is
  one. `DETAIL` columns now leave the in-app grid for that panel, exactly as they
  leave the exported table.

- **The GUI results view has metric cards, row filters and a find box.** The
  figures and filters that made the interactive HTML export worth exporting are
  now drawn natively above the results grid, so a ground-truthed run can be
  judged and picked through without exporting it first. The filters offered are
  the ones the run has something to select (differences, incorrect rows,
  regressions), the find box narrows whatever the filter chose, and the count
  reports how many of the run's rows survive both. Both are computed from the
  same `metrics`/`filter` core the HTML writer uses, so the two views can never
  disagree. A run that is still streaming is shown unfiltered, since filtering
  hides pending rows.

- **`TRUTH`, `IMAGE` and `DETAIL` are editable in both structured editors.**
  The three trailing clauses attach identically to a `WITH` field, a
  `REPORT <var> AS` column and a computed column, so all three forms in the TUI
  node editor and the GUI block editor now show one shared clause block instead
  of carrying the clauses invisibly and writing them back untouched.

  `IMAGE` is a toggle that reveals `FIT`, `HEIGHT` and `WIDTH` — most columns
  are not pictures, and three permanently-visible size rows would bury the two
  rows every column needs. `FIT` and a pixel size answer the same question, so
  picking `FIT` clears the sizes rather than emitting a spec a writer would have
  to arbitrate. A clause on its own is now enough to promote a bare
  `REPORT <var>` to the named form, falling back to the variable's own name.

- **Columns can be marked as supporting evidence with `DETAIL`.** A bare
  `DETAIL` flag, alongside `STATISTICS(…)`, `IMAGE(…)` and `TRUTH "…"` on any
  named column, says the column is worth keeping but not worth a slot in the
  main grid:

  ```
  REPORT REQUEST classify AS c WITH
      Verdict: jsonpath "$.decision" TRUTH "{{ expected }}"
      Payload: jsonpath "$.raw" DETAIL
  END
  ```

  It is *placement*, not content: a `DETAIL` column is still exported to CSV and
  JSON, still compared, and still stored in a baseline snapshot. Writers that
  have somewhere to put it use it; the rest ignore it.

- **The HTML export is interactive.** Clicking a row (or pressing Enter/Space on
  it) opens a drill-down panel holding the row's pictures at full size, its
  `DETAIL` columns pretty-printed, and — when the run compared against a
  baseline — a field-by-field diff of whichever of them are JSON on both sides,
  with the fields that moved highlighted. Lists of `{key, value}` objects are
  aligned by their `key` rather than by position, so a response whose checks
  come back in a different order no longer reads as "everything changed".

  Above the table there is a filter toolbar — **All**, **Differences**,
  **Incorrect**, **Regressions**, each offered only when the report has rows in
  that class — a live text search, and clickable confusion-matrix cells that
  narrow the table to exactly the rows a cell counted.

  The file is still a single self-contained document with no external references
  of any kind, and with scripting disabled it renders every panel expanded
  rather than losing them.

- **xlsx groups `DETAIL` columns.** They move to the right of the summary
  columns and are written as a collapsed outline group — the spreadsheet idiom
  for the same idea as the HTML drill-down.

- **PaperTrail reports can be scored against a ground truth (`TRUTH`).** A
  column can name the answer it *should* have given, and the report says whether
  it was right:

  ```
  # labels: Pass = pass, ok, low risk, real
  # labels: Fail = fail, reject, high risk, fake

  FOR ROW IN TUPLES FROM "labels.csv"
      REPORT REQUEST classify AS c WITH
          Verdict: jsonpath "$.decision" TRUTH "{{ expected }}"
      END
  END
  ```

  The clause goes wherever `STATISTICS(…)` and `IMAGE(…)` go — on a
  `REPORT … AS …`, on a computed column or on a `WITH` field — and the three may
  be written in any order. The template is interpolated **per row**, because the
  label almost always arrives as a loop binding: a named field of a
  `TUPLES FROM "labels.csv"` manifest, or the folder name a `FOLDERS` loop is
  standing in. Nothing new has to be read from disk — the producers that already
  bring in the files bring in their labels too.

  The optional, repeatable `# labels:` setting declares the vocabulary once, so a
  truth file that says `real` and an engine that answers `Low Risk` match without
  a line of translation in the flow. Without it, values still compare as
  themselves, ignoring case and surrounding space.

  Each scored cell is tinted by whether it is **right** rather than by what it
  says — an engine that correctly answers `fail` is a green cell — and a
  reserved `Correct` column (`correct` / `incorrect` / `untested`) summarises
  each row for CSV, which has no colour, and for sorting in a spreadsheet.

  A ground truth is **data, not an assertion**: a mismatch never fails a run,
  never sets an exit code and never emits a diagnostic — `[Asserts]` is where a
  run says something went wrong. A row whose label is missing or blank reads
  `untested` and is never scored as a pass, so the figures can't be inflated by
  exactly the rows nobody has checked.

  Both editors support it: a **Ground truth** row in the `WITH` field form, and
  one settings row per declared label class with an "add label class" entry
  beside "add helper collection".

- **Ground-truth scores are summarised as accuracy and confusion matrices.** A
  report scored with `TRUTH` now reports how well it did, not just cell by cell:
  a per-column *compared / incorrect / accuracy* summary, plus a confusion
  matrix whenever a `# labels:` setting declares the axis. The figures reach
  every format from one shared model, so no two views can disagree: footer rows
  in CSV and the live grids, a `metrics` object in JSON, metric cards and a
  heat-mapped matrix in HTML, and a second *Metrics* worksheet in xlsx.

  The denominator counts only rows that were actually compared, so adding
  unchecked rows can't inflate an accuracy, and a report that scored nothing
  says so rather than claiming 0%. Values the labels don't declare get their own
  axis entry rather than being dropped, so the matrix always adds up to the
  accuracy printed beside it.

- **A comparison says which way each row moved (`Trend`).** This is the feature
  the ground truth was for: *a change towards the truth is good, a change away
  from it is bad.* A report that has both a `TRUTH` column and a comparison
  (`BASELINE`/`COMPARISON` roles or a `# baseline:` snapshot) grows a reserved
  `Trend` column reading `unchanged`, `fixed`, `regressed` or `still wrong`.

  It is additive: the existing `Result` column still holds the structural diff,
  so a row is routinely `Result: changed` *and* `Trend: fixed` — which is the
  useful reading, not a contradiction. Two rows that changed identically as far
  as `Result` is concerned are told apart by `Trend` alone. The row roll-up
  favours the bad news (one regressed column makes the row a regression), and
  `still wrong` is deliberately distinct from `regressed`: it is failing, but it
  is not *new*.

  Reports with no truth, or no comparison, are unchanged — no column appears.

- **A `SHOW(…)` field can carry its own `STATISTICS(…)`.** Writing
  `SHOW(Time STATISTICS(MEAN, MAX), Status)` attaches summary rows to a column
  where it is named, on both `REPORT REQUEST … SHOW(…)` and
  `BASELINE(…) SHOW(…)`. Previously the only way to add a statistic to a shown
  column was the `# columns:` directive — which is an exhaustive whitelist, so
  naming one column there hid every other one. Baseline statistics apply to
  every `baseline.<alias>.<field>` column the comparison produces.

- **The GUI's File menu opens and saves reports, and Ctrl+S saves.** *Open ▸
  Report* loads a `.trail` file into the editor and lists it beside the session's
  other reports (reopening the same file reuses its tab); *Save ▸ Report* writes
  the source back out and adopts the path. **Ctrl+S** saves whatever is in
  front of you — the open report, otherwise the active collection — writing
  straight to its file when it has one, and only asking where when it doesn't.

- **PaperTrail columns can hold pictures (`IMAGE`).** A column whose value is a
  picture *source* — an image URL the response handed back, a path on disk, a
  `data:` URI or a bare base64 blob — can be marked `IMAGE`, and every export
  that can show a picture draws it instead of the text:

  ```
  REPORT REQUEST face AS f WITH
      Frame: jsonpath "$.best_frame.url" IMAGE(HEIGHT 110)
      Score: jsonpath "$.best_frame.score"
  END
  ```

  The clause goes wherever `STATISTICS(…)` goes — on a `REPORT … AS …`, on a
  computed column, on a `WITH` field, or inline in `# columns:` — and takes
  `HEIGHT n`, `WIDTH n` (either alone scales proportionally, both together fix
  the box) or `FIT` to size to the cell. With no options a picture is drawn
  110 px high.

  `IMAGE` is a **render hint, never a value**: the cell keeps its text. That is
  what keeps the CSV and JSON exports byte-for-byte what they were, keeps
  baseline snapshots textual, and lets a format that can't show pictures fall
  back to the text with no rule of its own. The **xlsx** export embeds the
  picture (widening the column and heightening the row to fit) and keeps the
  source as its alt text; **HTML** inlines it as a `data:` URI so the export
  stays a single self-contained file.

  Where the picture comes from is worked out from the **value's shape**, so one
  clause covers every case and a report never has to declare which kind it
  meant. A value that can't be turned into a picture leaves the cell as text and
  records a note — a broken thumbnail must never fail a report. `IMAGE` columns
  are left out of baseline/`ENVS` comparison, because picture URLs are usually
  signed and expiring and diffing them would flag every row while burying the
  changes that matter. A **dry run** still resolves local paths and `data:`
  URIs, but never fetches a URL: a run that reports "no requests sent" must not
  quietly have made a hundred GETs.

- **PaperTrail `FOLDERS` loops can now walk a nested tree.** `FOR CASE IN
  FOLDERS "inputs" MATCH "**/case_*"` takes the same `MATCH` glob `FILES`
  already took: it filters folder **names**, and recurses through the tree when
  the glob contains `**` (a bare `MATCH "**"` filters nothing and simply visits
  every folder at every depth). Previously `FOLDERS` could only see the
  immediate children of one directory, so an input set laid out as
  `<type>/<batch>/<case>/` — the shape most test corpora actually have — had to
  be flattened by hand before a report could be run over it.

  Because a recursive walk necessarily passes through container folders that
  hold no case files, such a folder is now **skipped** rather than failing the
  run: a recursive walk *searches* a tree for the folders that fit the shape.
  A flat `FOLDERS "cases"` walk still *enumerates* a set you named, so there a
  mis-shaped member remains a loud error, exactly as before.

  In both editors the glob box that `FILES` loops offer is now offered for
  `FOLDERS` loops too, so the way to narrow (or deepen) the walk is visible
  rather than something you have to know to type.

- **`FOLDERS … WITH` roles can be marked optional** with a trailing `?`:
  `WITH front="*_front.*", back="*_back.*"?`. An optional role that matches no
  file binds the empty string instead of failing the run, so a genuinely
  optional input — a document with no back side, a case with no expected-result
  file — no longer forces you to either split the corpus in two or drop the
  role entirely. Matching *more* than one file stays an error whether or not
  the role is optional: PaperTrail will not pick one of two candidates for you,
  because the choice would silently depend on directory order.

- **A report can pull requests from more than one collection.** `# collection:`
  is now repeatable, and every collection after the first must be given a name:

  ```
  # collection: ./face.hurl
  # collection: ./shared/auth.hurl AS auth

  REQUEST auth/login
  REPORT REQUEST verify AS v
  ```

  Requests in a helper are referred to as `alias/request` everywhere a request
  name is accepted. The alias is **required** rather than optional so a bare
  name always means the report's own collection: a name can never quietly
  change which request it runs because a helper was added, and a helper's
  request can never be reached by accident. For the same reason an alias that
  collides with a top-level virtual folder is an error rather than a precedence
  rule — PaperTrail does not pick between two readings of a name.

  Both editors list the helpers in *Report Settings* (add, rename the alias,
  re-point the file, remove — the primary collection stays put), and every
  request picker, completion and validity tint offers and resolves the
  qualified names. A helper that is already open as a tab is read from the tab,
  so unsaved edits are seen; otherwise it is read from disk. A `git:` helper
  must be opened first, since validating a report should not do network I/O.

- **Reports can break a request's `Time` into its parts.** Three new per-request
  intrinsics sit alongside `Time` and always sum to it: `TimeSetup` (DNS, TCP
  connect and the TLS handshake), `TimeWait` (request sent → first response
  byte, the closest thing to "what the server took") and `TimeDownload`
  (receiving the body). They answer the question `Time` alone can't: when a wide
  `PARALLEL(…)` run makes response times climb, was that the server, or was it
  your own machine and uplink getting to it?

  Unlike the other intrinsics these are emitted **only** when a `SHOW(…)` or
  `columns:` clause names them, so no existing report gains columns; the request
  form in the TUI and the GUI lists them un-ticked. Like `Time`, they are
  excluded from a comparison run's compared fields, since they always differ.

- **Reindent a PaperTrail script (`F` in the TUI, *Reindent* in the GUI).** Wrap
  an existing block in a new outer loop and its whole body is suddenly one level
  short; this puts every line back at its real block depth, four spaces a level.

  **Only leading whitespace changes** — comments, blank lines and the spacing
  inside a statement are preserved exactly, so it is safe to run over a file you
  didn't write. (That rules out the obvious implementation of parsing to a flow
  and re-serializing it: the AST has nowhere to keep a body comment, so a
  round-trip through it deletes them.) The result is verified by re-parsing it
  and comparing against the original, so reindenting can never change what a
  report does; a script that doesn't parse is left alone rather than guessed at,
  and it is a single undo step.

- **`WITH` blocks open out in the TUI node editor.** A
  `REPORT REQUEST … WITH … END` used to collapse to a single `… WITH …` row, so
  its fields were invisible from the outline and there was no obvious way to add
  one. Each field is now a row of its own, under the request and above the
  block's `END`, with an `add a field…` row at the end: Enter edits a field,
  Delete removes just that field, Shift+↑/↓ reorders the column within its
  block, and `a` anywhere in the block adds another.

- **Import a whole Postman workspace from inside PaperBoy.** Until now this
  was CLI-only; both front-ends now have a wizard for it. Give it a Postman API
  key, pick a workspace from the list it fetches, choose what to bring across
  and where to put it, and the imported folder opens as a workspace. In the
  terminal it's **File ▸ Load ▸ Workspace ▸ From Postman…**; in the GUI it's
  **Open from Git ▸ From Postman…** (beside the other whole-folder sources).

- **The wizard says what an import will cost before it spends anything.**
  Postman rate-limits its API, so the confirmation step lists what was found,
  explains that the download is paced deliberately, estimates how long it will
  take, and warns when the import would eat an uncomfortable share of the
  account's remaining monthly API budget. Nothing is downloaded until that
  question is answered, so backing out there is free.

- **A live estimate while it runs.** The progress view counts items, names the
  one in flight, and shows a remaining time extrapolated from the rate actually
  being achieved rather than the published one — a throttled account is exactly
  when an estimate is worth having. When the importer is deliberately idle it
  says so, rather than looking hung.

- **A workspace id can be given up front to skip the list.** Paste an id or a
  Postman workspace address into the optional field on the first step and the
  wizard goes straight to the options — that listing call sits on Postman's
  tightest rate-limit bucket, so it isn't made when the answer is already
  known. The workspace's real name is picked up later and used for the folder.

- The wizard offers the same **convert-to-Hurl** option as
  `--postman-format hurl`, so an import can drop Postman's JSON entirely.

- **A Postman import can now be converted to Hurl on the way in.** Pass
  `--postman-format hurl` and collections arrive as `.hurl` files and
  environments as `.vars` files, so the imported folder owes nothing to
  Postman. The default is unchanged: Postman's own JSON, byte for byte.

- **Anything the conversion can't carry across is written down.** Hurl has no
  pre-request scripts and no OAuth 2, so a converted import leaves a
  `CONVERSION-NOTES.md` listing, request by request, exactly what was dropped —
  and no file at all when nothing was. A collection this build can't read is
  kept as its original JSON rather than converted into an empty one, so
  converting can never cost you data.

- **Hovering a block in the visual report editor highlights it — and everything
  that would move with it.** Pointing at a line lights that block, and pointing
  at a `FOR` loop also lights its whole body and its `END`, so what a drag is
  about to pick up is visible before the drag starts rather than only once the
  block is in mid-air.

- **`STATISTICS` can be dropped onto a `WITH` field.** A request's `WITH` fields
  are the columns it actually produces, and the grammar has always allowed a
  summary on one — but the block editor had nowhere to drop it, because a field
  isn't a block. Each field row is now its own drop target, and the request line
  above it explains why it refuses (it names no single column of its own).

- **The desktop app can now save Workspaces and Reports to Git, not just
  collections.** Saving to Git in the desktop app could only ever push a single
  collection to a single branch. It now offers the same choices the terminal
  app has always had: push a whole Workspace folder back to where it came from,
  push an open Report, save the collection's environment alongside it in the
  same commit, and tag a release instead of committing to a branch. The
  Workspace and Report entries appear under *Save to Git* and are only
  selectable when there is something for them to push.

- **Download a whole Postman workspace from the command line.** Moving an
  account into PaperBoy meant exporting each collection by hand, or writing a
  script against the Postman API. `paperboy --postman-import` lists the
  workspaces your API key can see, and
  `paperboy --postman-import --postman-workspace <ID|URL> -o <FOLDER>`
  downloads that workspace's collections and environments into a folder you can
  open as a PaperBoy workspace. The workspace can be named by its id or by its
  address in Postman, so the browser address bar can simply be pasted.

  The key comes from `--postman-key` or `$POSTMAN_API_KEY`, and may be a
  `{{ … }}` provider reference — `--postman-key '{{ op://Private/Postman/credential }}'`
  works exactly as it would in a `.vars` file, so the key need not appear in
  your shell history. It is never written to disk and is stripped from any error
  message.

  Postman rate-limits its API, and does so far more tightly for listing than for
  fetching, so the import paces the two separately and adapts to the limits
  reported in each response — a sixty-collection workspace takes about fifteen
  seconds rather than the seventy a single uniform delay would cost. The run
  says up front how many items it will fetch and roughly how long that will
  take, and warns if it would consume most of what is left of your plan's
  monthly API allowance.

  A collection that has been deleted since the listing is reported and skipped
  rather than ending the run; a rejected key or an exhausted monthly quota stops
  it immediately, because neither improves by being retried. Everything is
  written to a staging folder and moved into place in one step, so an
  interrupted import never leaves a folder that looks like a workspace but is
  missing half its collections, and an existing destination is left alone unless
  `--overwrite` is given. `--postman-what` limits the import to just collections
  or just environments.

- **The Environments panel has a filter box, and shows the open workspace's
  environments.** With an account's worth of environments loaded, finding the
  one you want meant scrolling a list of hundreds. The panel now filters by
  name — `/` in the terminal UI, a box above the list in the GUI — and, when a
  Workspace tab is open, lists every environment file in that workspace
  alongside the global ones, marked with a `⌂` (a folder icon in the GUI) so the
  two can be told apart. Workspace files that haven't been opened yet are listed
  too, dimmed, and open when you select them, so a folder of environments is
  browsable without hunting through the tree for each one. In the terminal UI
  `Esc` clears an applied filter, and Postman `.json` environments are now
  recognised by the Workspace tree, so they appear as environments rather than
  as collections.

- **An environment file in a Workspace tree can be made the active environment
  directly.** Previously it could only be opened, after which it still had to be
  found again in the Environments panel and activated there. Right-clicking one
  now offers "Set as active environment" in the GUI, and in the terminal UI both
  `a` and a right-click on the row do the same — loading the file first if it
  isn't open yet, reusing it if it is, and leaving the screen where it was.

- **A `FOR` loop's variable, folder and file pattern are now edited on the chip
  itself.** The loop head used to be one long label, which gave no hint that the
  folder it reads from or the name it binds were things you could change — both
  were only ever found by opening the wizard. `FOR` is now followed by a box for
  the loop variable, the source keyword, a box and a picker button for the
  folder (or file, for `TUPLES FROM`), and a `FILES` loop's `MATCH` pattern. The
  picker starts in the folder the loop already names and writes what you choose
  back relative to the report, so a report stays portable. Parts that no single
  box could speak for — a destructuring pattern like `FOR (NAME, URL) IN …`, a
  list literal, a `FOLDERS … WITH` role list — are still shown as text and still
  edited through the wizard.

- **Workspaces can be organised into folders from the app.** Right-clicking any
  row in a Workspace tree (or the tree's own `New` menu) now offers "New
  folder…" alongside the three file kinds, so a workspace can be tidied up
  without leaving PaperBoy for a file manager. The new folder is revealed and
  opened ready to have things dragged into it, and its name goes through the
  same containment checks as a new file, so it can't be created outside the
  workspace.

- **"Save all changes" on the unsaved-changes warning.** Quitting with edits
  that really would be lost now offers to write them out rather than only
  offering to discard them. It saves exactly what the warning counts — every
  edited file a Workspace tab is holding, including the ones it isn't currently
  showing — and if a file can't be written the quit is called off and the file
  that refused is named, so nothing is lost to a failed save.

- **The Environments panel can be narrowed by source.** When a Workspace holds
  hundreds of imported environments, hand-made global ones were buried in the
  same list, and switching the name filter back and forth was a poor substitute
  for saying which source you wanted. Both front-ends now offer a compact
  Both/Global/Workspace source toggle that composes with the name filter and
  remembers the choice across restarts.

- **The GUI's top-level menus can be reached from the keyboard.** Pressing `Alt`
  on its own arms the menu bar and underlines each menu's mnemonic letter, which
  then opens that menu; `Alt`+letter as a single chord does the same thing in
  one keystroke. `Esc`, a second `Alt`, or opening a menu puts the underlines
  away again. The mnemonics are translated alongside the menu titles rather than
  derived from them, so each language gets letters that suit its own words
  (`F`/`V`/`S` in English, `F`/`A`/`P` in French, `F`/`V`/`I` in Danish).

### Changed

- **The test suite no longer opens a file chooser.** One GUI test exercises the
  guard that stops a second Browse click opening a rival dialog — and it did so
  by opening a real one, which put a native folder chooser in front of whatever
  its author was doing and took the keyboard with it, with nobody in the test to
  answer it. Under `cfg(test)` a picker (and a native error alert) now opens
  nothing and resolves as a cancel, so the polling and unwind paths stay
  covered without anything reaching the screen.

- **The active environment is always on screen.** The Environments panel is a
  scrolling list, and importing a Postman workspace can put a few hundred
  entries in it — so the one carrying the checkmark was almost never visible,
  and a filter could hide it outright, leaving no way to answer "what am I
  about to run against?" without going to look for it. The panel now pins the
  active environment on a line of its own above the list, in green with its
  checkmark (and its git icon where it came from a remote); clicking that line
  jumps to its row. With nothing active it says so, rather than disappearing
  and shifting the list under the cursor. The GUI already carried this in its
  status bar.

- **A picture column in the HTML report is sized to the picture.** It was sized
  to the text behind the picture — the path (or the base64 blob) the image was
  resolved from — so a column drawing a 60-pixel thumbnail claimed seventy
  characters of width and pushed the columns that carry the answers off the
  screen. It is now measured from the thumbnail the `IMAGE` clause asks for.

- **A wide report is fitted rather than left to sprawl.** Thirty columns each as
  wide as their longest value make a table that is read by scrolling past a lot
  of padding. The columns are now fitted to a budget by taking the width back
  from the widest first, down to a floor a wrapped cell is still readable in;
  every column that was already narrow keeps exactly the width it measured, and
  a table that fits is left untouched.

- **"Comparison matched baseline" is no longer green.** A match says the answer
  did not change, which is neither good nor bad on its own — a row that has been
  wrong since the first run matches its baseline perfectly, and tinting that
  green reported a good run where nothing had happened. The `Result` column now
  tints only its unusual values (no baseline, no candidate, a real difference).
  Whether an answer is *right* is the `Correct` column's job, and whether it
  *improved* is `Trend`'s.

- **The HTML report's drill-down is no longer mostly gaps.** Each section in an
  expanded row claimed an equal share of the row's width, so on a wide screen a
  picture and a short JSON blob were shoved to opposite ends with a void
  between them, and a short section was stretched to the height of the tallest.
  Sections now size to their own content, sit next to each other, and wrap when
  they run out of room — with a reading-width cap so one long block cannot take
  the whole panel.

- **An import lands next to the last one.** The Postman importer suggested a
  folder inside the app's working directory — which, for anyone starting the
  terminal UI from a project, meant downloaded workspaces landing inside that
  repository. It now remembers the folder each import was written into and
  suggests it for the next one (the GUI too, which was defaulting to the home
  directory), so a shelf of downloaded workspaces stays a shelf. The choice is
  kept with the rest of the session state, so it survives a restart.

- **The confirmation screen asks for the key it wants.** "Enter import · Esc
  cancel" sat in the dim footer style used for status text, so the last screen
  before a long download read as though the download were already happening.
  It now says **"Press Enter to start the download"** in the accent, in bold.

- **Left and Right change an option in the Postman importer**, as they do on
  every other two-way choice in the app — the format row draws Hurl and JSON
  side by side, so an arrow pointed at one of them now picks it. The
  destination row still takes arrows as cursor movement, since it is a path
  being typed.

- **A folder picker takes Space for "here, under this name".** Every
  "save into a folder" picker — exporting a report, saving a collection or a
  workspace, choosing where a Postman import lands — opens with the name already
  worked out in its inline field, and then asked you to Tab into that field and
  press Enter to accept it. **Space** now saves into the folder on screen under
  the name already there, and **Enter on a file row** — which previously did
  nothing at all, and so read as a stuck dialog — does the same. Enter on a
  *folder* row still descends into it, and Tab is still there for renaming
  first.

- **The Postman importer's estimate counts a collection and an environment
  separately.** It priced every fetch at the pacing interval alone, which is the
  floor, not the cost: the round trip is what the time actually goes on, and a
  collection — a whole document of requests, scripts and examples — takes far
  longer to come back than an environment's short list of variables. A
  23-collection, 500-environment workspace was quoted at "about 2 minutes" for a
  download that ran for well over ten. The running ETA is now extrapolated per
  kind too, so the minutes-remaining figure measured on the collections at the
  front of the queue is no longer applied to the environments behind them.

- **The Postman importer reads like the rest of the terminal UI.** Its connect
  form spaced three fields out over sixteen rows with blank lines between them
  and clipped the API-key hint mid-word at the panel edge ("it is never wri…").
  The hints now wrap — in every language, however long the translation — each
  field's own accented label is what starts its group, and the padding is gone.
  The confirmation screen no longer borrows the git dialog's "Tab switch field ·
  Enter connect" hint on a screen with no fields and nothing left to connect to;
  it says Enter imports. The download screen gives its progress bar the width of
  the terminal rather than a fixed 74 columns, and draws only the rows it has
  something to put in, instead of reserving empty ones for an ETA that hasn't
  been worked out yet.

- **The `Trend` column is tinted by which way a row moved, and nothing else.**
  It coloured a still-failing row red, which repeated in red exactly what the
  `Correct` cell immediately to its left already said — spending the column's
  colour on a fact the reader had just read, and leaving nothing to mark the
  rows that actually moved. Green now means a row got better, red that it got
  worse, and a row that didn't move is plain in both directions, right or
  wrong.

- **A still-failing row's `Trend` reads `unchanged`.** The column answers one
  question — *did this row move?* — and for a row that was wrong before and is
  wrong now the answer is no, so `still wrong` was answering a different
  question in the column's own words. It now reads `unchanged` like the other
  row that didn't move, with `Correct: incorrect` beside it saying which of the
  two it is, and the cell still tinted red. Nothing else is lost: the tint and
  the row filters read the scored cells rather than the column's text, so a
  still-failing row is never confused with a passing one.

- **The confusion matrix in an HTML export is drawn at readable size.** It was
  set at the grid's own type size, so the handful of numbers a reader scans
  across and down to find the one wrong cell were the smallest thing on the
  page. The matrix now has roughly twice the type size and matching cell
  padding — which is also most of the click target, since every cell filters the
  table below it.

- **The GUI asks for an export filename itself.** Exporting a report's results
  used the desktop's own save dialog, whose format dropdown — tucked in the far
  bottom corner — only *filtered* the listing: picking "Excel" left the name
  ending `.csv`, and since PaperBoy chooses its writer by extension, the file
  came out a CSV. Export now opens PaperBoy's own dialog, with the format
  sitting next to the filename and changing it rewriting the extension, the way
  the terminal UI has always worked. `Browse…` still opens the desktop picker
  for anyone who wants to go looking for a folder.

- **The row drill-down uses the width it has, opens on a click, and resizes.**
  The in-app panel stacked its sections down the pane, so a full-height
  photograph buried the response body a screen below it; it now lays them across
  the pane in readable-width columns, the same layout the interactive HTML
  export's flex row produces. Clicking anywhere in a row that has a drill-down
  now opens it, rather than only the caret doing so — a row with nothing to
  drill into keeps the cell inspector, which is otherwise the only way to read a
  truncated value. The divider between the grid and the panel can be dragged,
  and the height is saved with the rest of the GUI's geometry, so a reader who
  wants a big picture pane keeps it between runs and between sessions.

- **The report editor's header is one row, not three.** The title, the
  Blocks/Source/Results toggle and (in the results view) a near-empty band
  holding Baseline and Export were three stacked strips above a table. They are
  now one line — what the document is, which way you are looking at it, what you
  can do to it — which hands two rows of the window back to the rows being read.
  The run's status moved up beside the Run button that started it.

- **The results view's summary block can be resized.** The metric cards, the
  filter bar and the confusion matrices took whatever height they wanted, so a
  report with a matrix per ground-truthed column left almost nothing for the
  rows the matrices are describing — and opening a drill-down under it left less
  still. The block now scrolls within a height of its own, with a splitter under
  it to set that height, saved with the rest of the GUI's geometry. A report
  with no matrices still reserves no empty space.

- **A drill-down picture's path is legible.** The caption under a full-size
  photograph was set at the small text style, leaving the one line that says
  *which* file of a thousand this row is as a fine grey thread. It is now body
  size and wraps rather than being cut off.

- **A confusion-matrix cell is clickable across the whole cell.** The click
  sense sat on the digits rather than on the block of colour around them, so
  selecting the rows a cell counted meant hitting a target the width of the
  number — a "7" was a few pixels wide in the middle of something that looked
  like a button. The whole cell now takes the click, and shows the pointing-hand
  cursor to say so.

- **The in-app confusion matrix is drawn large enough to read.** The counts and
  their axis labels were set at the small text style, so the matrix — a thing
  read by comparing one cell against another at a glance — came out as a grid of
  little grey numbers. The cells are now uniformly wide, evenly padded and set
  above body size, with the counts centred in their block of colour. The sizes
  are derived from the app's body text height, so the matrix still follows the
  text scale rather than being pinned to a fixed pixel size.

- **A report embeds each picture once, downscaled.** `IMAGE(HEIGHT 110)` used
  to be a sizing *hint* only: the full-resolution source file was embedded
  regardless, and the interactive HTML export then embedded a second copy of the
  same bytes for the drill-down panel. A thousand-row report over 2 MB
  photographs produced a file measured in gigabytes to show pictures 110 pixels
  tall.

  Pictures are now re-encoded to at most 640 pixels on their longest edge when
  resolved, which is sized for the drill-down view — the grid scales the same
  copy down in CSS, and the HTML panel now borrows its picture from the row's
  own cell instead of carrying a duplicate. A picture already within the cap,
  or in a format this build has no encoder for, is still embedded exactly as it
  was: unshrinkable must never mean unusable.

- **A label class is edited as two fields in the GUI's report settings.**
  `# labels:` used to be a single text box, so declaring a vocabulary meant
  remembering both the `=` and the comma rules. The class is now split around
  its `=` — the label on the left, the spellings that mean it on the right —
  the same way a helper collection is split around its `AS`, with example hints
  (`Low Risk` / `real, genuine, pass`) rather than descriptions.

- **The GUI's "Report settings" title is a heading**, the same size every
  wizard panel titles itself with, rather than small caption text.

- **Summary statistics are behind a toggle in the TUI's `WITH` field editor.**
  The six `STATISTICS(…)` choices used to be listed unconditionally, which made
  the wizard mostly a wall of checkboxes for the common case of a plain column.
  There is now a *Summary statistics* switch, and the choices only appear while
  it is on. Turning it on seeds `COUNT` so the clause is never empty, and
  turning it off clears the ticks — a hidden list can't leave a clause behind.

- **A hovered tile in the GUI block editor recolours itself.** The hover
  highlight used to be a band painted *behind* the row, which was easy to miss
  on a densely packed row. The tiles that a drag would carry now deepen their
  own fill and outline as well, so what is about to move is obvious before the
  mouse button goes down. The tile keeps its own colour — only the intensity
  changes — and the label is untouched.

- **The GUI's *Report Settings* panel fills the pane and says what it is.** It
  was laid out in a fixed-width box with a wide empty margin to its right, and
  carried no heading to explain what the directives above the report were.

- **The GUI's last hardcoded display strings now come from the translation
  table**, so French and Danish get them too: the language names in Settings,
  the Raw Request view's JSON / Hurl toggle, the URL, assertion and file-path
  field hints, and the name a new report is created with.
- **A custom HTTP verb's badge follows the theme.** Methods PaperBoy has no
  colour for fell back to a fixed grey, which was the only colour in the GUI
  that ignored the active theme; they now use the theme's dim colour.

- **The Postman wizard's destination is now chosen in the file browser**, in
  the terminal UI, instead of being typed as a path. It was the only place in
  PaperBoy that asked you to know a folder path before you had seen one; it now
  opens the same picker as every other "save into a folder", seeded at the
  suggested destination and offering the folder name back for editing.
  Cancelling the picker leaves the wizard exactly as it was. (The GUI already
  used the native folder picker.)

- The Postman import's state machine is now **shared between the terminal UI
  and the GUI**, joining the git load and save flows. Every decision about what
  an import does — validation, ordering, pacing, cancellation, what counts as a
  failure — lives in one place, so the two front-ends cannot drift apart.

- **The visual report editor's Send button is gone from the menu bar.** It ran
  whatever request was selected in the active collection — the same thing the
  Send button beside the URL does — but it was drawn on every screen, including
  ones with no request in sight, so it could fire at something off-screen. The
  keyboard shortcuts it advertised now appear on the real Send button.

- **Key/value tables give their Description column room to be read.** The key
  and value columns between them claimed the entire width, leaving the note a
  sliver a word wouldn't fit in; all three now take a share. The column titles
  also sit where the fields below them will be even when the table is empty, so
  adding the first row no longer makes the headings jump apart.

- **The workspace tree and the results grid are no longer rebuilt on every
  frame.** Drawing the workspace list re-read the whole folder tree off disk —
  a recursive directory scan sixty times a second, so simply moving the mouse
  over a workspace was continuous filesystem I/O. Drawing a results grid
  re-measured every cell in the table to size its columns, and computed the
  `STATISTICS` summary rows once *per column* while doing it. Both now reuse
  their last answer until something they depend on actually changes: about 8×
  less work for the tree and 6× for the grid, and more on a large workspace or
  a long report.

  The tree is re-read whenever PaperBoy itself creates, moves or deletes a
  file, and otherwise at most a few times a second, so a change made outside
  PaperBoy (another editor, a `git pull`) still appears without a refresh.

- **Syntax highlighting is no longer recomputed on every frame.** Both the
  PaperTrail source editor and the request Code view re-ran their highlighter
  over the entire buffer each frame — every keyword, `{{ VAR }}` and error line
  re-classified sixty times a second for text that hadn't changed. Each now
  keeps its last colouring and rebuilds only when something it depends on
  moves: the text, the error line, the loaded environments, the request names,
  the theme, the font size or the wrap width.

  The Code view was additionally running a *second*, complete highlighting pass
  purely to find out which kinds of substitution appeared in the buffer, so it
  could label the legend beneath it — and threw the coloured result away. That
  pass is now a plain scan that only answers that question.

- **Every terminal-UI file picker can be filtered by typing.** Only the three
  "open an existing collection / environment / report" pickers took a typed
  filter; the folder pickers did not — including the one that chooses the
  source folder for a `FOR … IN FILES/FOLDERS` loop, which is browsed against a
  real corpus tree and is exactly where sifting a crowded directory matters. All
  of them now narrow as you type, with the same `Filter:` strip showing what is
  being matched.

  Two keys keep their existing meaning: in a "save to folder" picker typing only
  filters while the *list* has focus (Tab moves to the filename field, where the
  same keys type a name), and in the three folder pickers `Space` still confirms
  the current directory rather than entering a space.

- **Both apps now run the same saving logic.** Loading from Git was unified in
  the previous release; saving now follows, so a fix or an improvement to
  saving reaches the terminal and the desktop at the same time instead of one
  of them drifting behind.

- **Both front-ends now drive one shared "load from a git remote" flow.** The
  terminal UI and the GUI each had their own copy of the wizard, and the copies
  had drifted. The steps, the background work and the recorded provenance now
  live in one place, so a fix or an improvement to the flow reaches both.

- **The report editor has been restyled to look like a working tool.** The
  drag-and-drop view is the part of PaperBoy used by people who don't otherwise
  write code, and several of them reported it looked childish enough that they
  were reluctant to show it to colleagues. Nothing about how it works has
  changed — no gesture, command or layout is different — but six things about
  how it looks are:

  - A block's category is now carried by a colour bar down its leading edge
    rather than by the fill of the whole block. The hues are unchanged and just
    as easy to tell apart, but a flow of ten blocks is no longer ten filled
    panels of colour.
  - Chip and block corners are much less rounded, and spacing and control
    padding are tighter throughout the GUI, which fits more of a report on
    screen.
  - Chip labels are now set as two kinds of word: the editor's own keywords in
    the interface font, and names you supplied in a monospace one, so
    `BASELINE(staging)` no longer reads as a single phrase. Inline fields are
    monospace for the same reason.
  - Chip label contrast has been fixed. Category-coloured text on a tint of the
    same colour fell as low as 2.3:1 in places, which is below the accessibility
    floor for body text; every category on every built-in theme now passes WCAG
    AA, and there is a test to keep it that way.
  - Icons throughout the GUI are drawn in a lighter weight so they stop
    competing with the labels beside them.
  - The synthetic row at the top of a flow is drawn as a caption rather than in
    a keyword's colour. It marks where the report starts and, unlike the `END`
    that closes a loop, is not something that appears in the file — colouring it
    like syntax implied there was a `BEGIN` keyword to write, and there isn't.

- **PaperBoy now opens on a neutral dark theme.** The three language themes are
  saturated flag colours with a bright yellow selection, which look striking and
  read as unserious in an office. A new "Graphite" preset — a near-neutral grey
  ground with a single restrained blue accent — is what a fresh install starts
  on. The language themes remain, "Follow language" remains a choice you can
  make, and an existing install keeps whatever theme it already had.

- **The Workspace filter no longer hides folders.** With the filter on, a folder
  containing nothing it matched was left out of the tree entirely, which made
  the tree impossible to organise with: a folder created to tidy files into
  disappeared the moment it was made, and there was nowhere to drop the first
  one. The filter still applies to files, which is what it was for.

- **A clause that qualifies another chip is now drawn as one pill with it.** In
  the report editor's drag-and-drop view, `SHOW(…)` belongs to the `BASELINE`
  before it, and `STATISTICS(…)` to the column before it, but the thin bracket
  that said so was drawn beside the chips and read as decoration — it never made
  clear which of the two owned the other. The pair now sits flush inside a single
  outline with the meeting corners squared off, the way a segmented control does,
  and hovering either half outlines both. Each chip keeps the colour its own kind
  always has, so a `SHOW` still reads as a `SHOW`.

- **The two front-ends now share one copy of the application state.** The
  terminal UI kept its own duplicate of everything it had in common with the
  graphical one — the open tabs, the global environments, the themes and every
  persisted preference: 26 fields, plus a hand-written second copy of the code
  that reads and writes `state.json`. The two could drift, and had: a default
  changed in one place stayed unchanged in the other, and the terminal UI
  carried a field of the GUI's window geometry that nothing there ever read,
  purely so saving from the terminal didn't wipe it. `TuiApp` now owns a
  `Session` and reads straight through it, so there is a single copy in the
  process and a single writer of the state file. Nothing about either front-end
  behaves differently, with one exception noted below.

- **A Workspace whose folder has vanished now says so in the GUI too.** The
  explanation ("the folder for this Workspace is gone") was written when the
  terminal UI restored a session and was lost when the graphical one did, which
  left an empty tab and no reason for it. Both front-ends now restore state
  through the same code, so both report it.

- **The GUI is now behind a `gui` Cargo feature, and is no longer built by
  default.** `cargo install paperboy` builds only the terminal UI and the
  headless runner; `cargo install paperboy --features gui` adds the graphical
  one. eframe/winit/wgpu more than doubled the dependency tree (225 crates to
  482) and dominated the build, which is a poor trade for anyone who only wants
  PaperBoy in a terminal. Nothing else changes: the saved-state format is
  identical, so a terminal-only build still round-trips a GUI user's window and
  panel geometry, and `--gui` on a build without the feature prints the command
  to install one that has it rather than failing to parse the flag.

### Added

- **Revert a workspace file, or one request, from the tree.** Right-clicking a
  row that carries the "edited" pencil offers to put it back the way it is on
  disk: a request row reverts that request, a collection file row reverts every
  edit in the file — including one edited and then switched away from, whose
  changes were until now only reachable by reopening it. The GUI hangs this on
  the row's context menu; a terminal has nowhere to put one, so the gesture
  raises the same confirmation `Ctrl+R` does. A clean row offers nothing rather
  than a greyed-out entry.

### Fixed

- **A report line that runs off the edge now says so.** The terminal UI's
  report Source view clips long lines rather than wrapping them (they are code,
  and wrapping would break the 1:1 relationship between a row on screen and a
  line in the file), but it clipped them silently — the only way to discover
  that something had been cut off was to enter edit mode and walk the cursor
  along the line. A clipped row now ends in the same dim `…` the wizard's
  truncated cells use. The results grid's rows, header included, are marked the
  same way when columns run past the right edge; a row of trailing padding
  doesn't count as something you're missing.

- **Every other long list scrolled the way the workspace tree used to.** The
  tree was fixed to let the cursor travel through the visible rows; the same
  defect (a list rebuilt from scratch each frame, so it always scrolled the
  minimum needed to reveal the selection and pinned it to the bottom edge) was
  in nine more lists: the Global Environments panel, the environment popup's
  variables, the workspace file picker, the git branch/tag and file pickers,
  the Postman workspace picker, the theme list and the new-theme base list, and
  the wizard's header-name and content-type dropdowns. All ten now share one
  remembered scroll position, which also keeps their mouse hit-testing honest —
  a click lands on the row it was drawn on rather than on where the old
  formula assumed the list had scrolled to. Lists that can't overflow their
  popup (a three-row dropdown, a menu sized to its own items) are unchanged.

- **Three panels stopped redoing the same work on every frame.** The Global
  Environments panel rescanned the whole workspace folder from disk several
  times a frame; it now reads the workspace scan cache both front-ends already
  share (and the terminal UI, which did the same, reads it too). The git load
  wizard re-filtered and re-lowercased every path in the remote repository on
  every frame of the file picker; the filtered list is now kept until the
  filter, the selection or the file list itself changes — keyed on an explicit
  generation counter rather than on anything derived from the list's contents,
  because two different repositories can hold the same number of files. And the
  report editor's Source view rebuilt its highlighter's set of known request
  names — a formatted string per request, per helper — on every frame; it is
  now rebuilt only when a name in it actually changes.

- **The workspace tree scrolled with the cursor instead of the cursor moving
  through the tree.** Walking up a long tree kept the selected row pinned to the
  bottom edge of the panel while everything else slid past it. The list's scroll
  position now persists between frames, so the cursor travels through the
  visible rows and the tree only scrolls once the cursor reaches an edge — what
  every other list does. Switching tabs still starts at the top: another tree's
  scroll position means nothing in this one.

- **Saving an edited request threw the workspace selection to the top.** The two
  lists index differently — a Workspace tab's cursor walks the file tree, an
  ordinary tab's walks the requests — and committing the request wizard wrote a
  requests-list index into the workspace's cursor. The selection now stays on
  the request that was just saved.

- **A workspace report wouldn't run from the tree.** With a report showing in
  the right pane, `r` and `d` did nothing unless focus had first been moved
  into the report body — even though the tree's selection *was* that report.
  Both keys now run and preview it from either pane. Only those two: every
  other report key already means something to the tree, and a letter that
  changes meaning with the right pane's contents is how a key map becomes
  unlearnable.

- **A spreadsheet's picture column was as wide as a file path.** A column of
  thumbnails was sized to its pictures only when they had a fixed height and
  had all been fetched; a `FIT` column, or one whose pictures failed to load,
  fell back to the text underneath them — which in a real run is a hundred
  characters of directory nobody reads, leaving the rest of the report pushed
  off the screen. Such a column now gets a modest fixed width, the same rule
  the HTML export follows.

- **An import that stopped on a full folder offered to run again unchanged.**
  Nobody presses a key while a download runs, so the failure was blamed on the
  last screen that *had* seen one — the confirmation — and dismissing "already
  exists and is not empty" put you back on "start the import", pointed at the
  same occupied folder. A failure is now attributed to the screen actually on
  display, so it returns to the options, with the destination still filled in,
  ready to be pointed somewhere else or told to overwrite.

- **A converted Postman collection could arrive unreadable, and say nothing.**
  Two things Postman exports quite normally came out the other side as Hurl that
  Hurl cannot parse: its **dynamic variables** (`{{$guid}}`, `{{$timestamp}}` —
  a `$` is not a legal template name) and a **file part with no file chosen**
  (`key: file,;`). Either one failed the *whole* file, so a collection of sixty
  requests opened as none, with nothing on disk to suggest why — the same
  workspace imported as raw JSON was fine. Dynamic variables are now renamed to
  ordinary ones (`{{$guid}}` → `{{guid}}`, so the value has to be supplied, and
  the conversion notes say so), a file part with no file is written switched off
  so it can be filled in later, and — as a backstop for anything else — a
  conversion whose output does not read back keeps the original JSON, which
  always opens, and records the parse error against the collection's name.

- **Dismissing a Postman import error goes back to what can be fixed.** A
  rejected API key fails while the workspaces are being listed, so the step it
  interrupted was "choose a workspace" — of a list that was never fetched.
  Pressing Esc dropped the user on an empty picker with nothing to pick, no way
  forward and no way back. It now returns to the key prompt, with the key still
  in the field to correct; a failure with no workspace chosen goes back the same
  way, and a failed download returns to the options it was started from rather
  than a progress bar that cannot be resumed.

- **A results row shows the pointing hand across its whole width.** The row was
  clickable end to end but only looked it over the words in a cell, because the
  cells take the hover from the row target wherever they overlap it. The cursor
  now follows the row, not its text.

- **An export offers the report's name from the folder the report works in.** A
  saved report already exported beside itself; an unsaved one offered a bare
  filename, which would have landed wherever PaperBoy was started from rather
  than in the report's `# root:` directory the terminal UI's picker opens in.

- **A whole results row opens its details, not just the words in it.** The click
  target for expanding a row was the *text* of a cell, so the gaps between
  columns, and the empty space in a short column, did nothing — a row of mostly
  blank cells was nearly unclickable. The row itself is now the target; the
  cells still win where they overlap, so each keeps its own hover text and its
  value inspector.

- **A `FOR` loop can be picked up and dragged.** The loop head's only drag
  handle was the word `FOR` itself, making a loop the one block in the editor
  you had to hit a three-letter target to move. Every fixed word on the head —
  `FOR`, `IN FILES`/`IN FOLDERS`/`IN ENVS`, `MATCH` and the tail — is now a
  handle, while the boxes between them are not, so a click meant for a field
  still never starts a drag. Clicking a loop head also selects it (and
  double-clicking opens its wizard), which it never did before.

- **A column's clauses no longer look merged into the column.** `STATISTICS`,
  `IMAGE`, `TRUTH` and `DETAIL` are drawn tethered to the column they belong to,
  as one pill split into segments — but with nothing marking the splits, a
  column carrying all four came out as a single long blob of text. Each segment
  now has a visible seam down its leading edge, so the pill reads as the
  segmented control it is meant to be.

- **Hovering a chip highlights what a drag would actually pick up.** Resting the
  pointer anywhere on a line lit the whole block, including when the pointer was
  on a clause that a plain drag would pull out on its own — the highlight
  promised to move the line and letting go would have detached one chip. A
  detachable chip now outlines itself, and holding Ctrl (which is what turns the
  same gesture into a whole-line drag) hands the highlight back to the block.

- **A Workspace tab comes back to the report it was on.** A report opened from
  a Workspace folder tree belongs to that tab, so it is closed when you leave —
  but nothing reopened it when you came back, and the tab returned showing
  whichever collection its tree had loaded last. Switching tabs now restores the
  tab you arrive at from the same selection a restart restores from, so a report
  you glance away from is still there when you look back.

- **File > Save writes straight to the file, and Save As asks.** The File menu
  offered only the asking kind, so saving a report you had just edited meant
  walking through a file dialog to name the file it already had. There is now a
  top-level **Save** (Ctrl+S) that writes whatever is in front of you — the open
  report, otherwise the active collection — back where it came from, and a
  **Save As…** submenu (Ctrl+Shift+S) holding the pickers that were there
  before. Something that has never been saved still falls through to the picker,
  since there is no file to write to. Ctrl+S and the menu entry now run the same
  code, so they cannot disagree about what "save" means.

- **The block editor draws a column's `IMAGE`, `TRUTH` and `DETAIL` clauses.**
  Only `STATISTICS` was rendered, so a ground-truthed or picture-bearing column
  looked identical to a plain one and the clauses could be edited but never
  seen. Named columns now carry a chip per clause (detachable, like the
  statistics chip), and a `WITH` field shows its clauses in its own row, where
  its `STATISTICS(…)` already was.

- **A plain HTML report no longer shows a lone "All" filter button.** The row
  filters are offered only when a report actually has something to filter by (a
  baseline to differ from, a ground truth to be wrong against, or a trend to
  regress in); without one of those, "All" was a button whose only possible
  effect was the state it was already in. The Find box and the row count are
  unaffected — those are useful in every report.

- **The Open and Save dialogs no longer freeze the window.** Every native file
  picker was called straight from the frame loop and blocked it until the user
  chose a file, so the window stopped repainting and the desktop offered to
  force-quit the "not responding" application. It also stalled every other
  per-frame poll — including the one that collects a finished report run, which
  is why exporting results could report there was nothing to export.

  Every dialog now runs on a worker thread and is collected when it answers:
  File > Open and File > Save, the report editor's `root:` / `baseline:` /
  `collection:` settings and its loop folder pickers, the `FILES`/`FOLDERS`
  node wizard, Form and Multipart file values, the workspace's New Collection /
  Report / Environment, the Postman import destination, and the git workspace
  storage prompt.

  Because the window now stays live while a chooser is open, pressing Browse a
  second time no longer opens a rival dialog, and a path that arrives for a row
  which has since been deleted (or a collection that has been closed) is
  dropped rather than written somewhere it no longer belongs.

- **Live summary statistics no longer count rows that haven't run yet.** The
  results grid fills in a skeleton row per pending request, whose `Time` and
  `Status` are numerically zero rather than empty — so a `STATISTICS(MEAN)` on
  `Time` was dragged toward zero and only became correct once the last row
  landed. Pending rows are now excluded from every summary figure, so a running
  report's statistics describe the rows it has actually finished.

- **Ctrl+Z in the GUI report source editor really undoes.** The edit appeared to
  flash away and the cursor jumped, but the text came back: the editor ran its
  own undo stack over the same buffer as egui's `TextEdit`, whose built-in
  undoer (which can't be turned off) wrote its history back within the frame.
  The source view now uses egui's undo alone; the editor's own stack still
  serves the structural blocks view, where there is no `TextEdit` to argue with.

- `FOR ROW IN TUPLES FROM "manifest.csv"` — the documented way to read a
  manifest's columns by name — no longer reports a destructuring mismatch. It
  put one error on the run for every row of the manifest, which was the loudest
  possible complaint about the usage the cookbook recommends. A pattern that
  really does destructure is still checked.

- **A commented-out column inside a `WITH` block is no longer destroyed by the
  editors.** Comments survived everywhere else in a report, but a `WITH` block
  had nowhere in the syntax tree to keep one, so commenting a column out and
  then touching that request from either editor silently deleted the line. A
  commented `WITH` field is now kept verbatim, in place, and shown dimmed in the
  outline so it can be found again to uncomment. It is not offered to the field
  editor, since there is no field there to edit.

- **A renamed timing column no longer makes every row of a comparison
  differ.** Timing intrinsics were excluded from baseline and `ENVS`
  comparisons by *column name*, so `"Response Time": Time STATISTICS(MEAN)` in
  a `WITH` block produced a column whose name is not an intrinsic and was
  compared — and an elapsed time never repeats, so every row read as changed
  and buried the differences that mattered. Timing columns are now recorded by
  **provenance** when the report runs: `Time`, `TimeSetup`, `TimeWait` and
  `TimeDownload` are left out of the diff under any name. Non-timing intrinsics
  are unaffected — a renamed `Status` still shows when it changes.

- **The TUI `WITH` field wizard closes back to where it was opened from.**
  Pressing Enter or Escape in the wizard reached from *+ add a field* in the
  outline dropped you into the full request form, which then had to be closed
  as well. It also left the cursor on the request line rather than the field
  that had just been edited.

- **HTML exports no longer squeeze their columns.** The table was laid out at
  `width:100%`, so a browser narrowed every column to fit the page and then
  broke text inside words — an `Environment` header came out as "Enviro" /
  "ment" with every value under it wrapped. Columns are now sized to their
  content the same way the xlsx export sizes them (clamped to a readable range,
  so one enormous JSON body can't push everything else off the page), headers
  are never broken mid-word, and a wide report scrolls sideways instead of
  being crushed.

- **Comments in a report body are no longer deleted.** A `#` line among the
  statements was treated as whitespace and thrown away when the script was
  parsed, so the moment you touched the report in either node editor — which
  re-writes the script from the parsed flow after every edit — the comment was
  gone. Commenting a block out to disable it therefore destroyed it, with no
  way to get it back. Comments are now part of the flow, keep their place among
  the statements, are shown as their own (dimmed) row in the outline so they can
  be found and uncommented again, and round-trip byte for byte — including the
  indentation inside a commented-out block. Comments *inside* a `WITH` block are
  still dropped.

- **The TUI's report node editor can now edit the report's settings.** The
  outline gained a Settings section above the flow, listing every header
  directive the language has — `collection`, `output`, `environment`, `root`,
  `baseline` and `columns` — driven by the same four keys as the flow below it
  (Enter configure, `e` edit as text, Delete clear, `a` add). Previously only
  the collection could be bound from the outline and everything else meant
  dropping back to the raw source. The directive table now lives in the shared
  core rather than in the GUI, so the two editors can't drift apart again.

- **The report Validation panel was stuck one row tall.** It was sized by
  counting diagnostics, but a parse error is a single diagnostic a whole
  sentence long — so in the one state where you most need to read the message it
  got one row and clipped the rest. The panel is now sized to the text it
  actually draws, wrapping included, and capped at five rows so it can't take
  over the editor above it. Anything past the cap still scrolls.

- **The `../` row ignored the file browser's filter.** Typing to narrow a picker
  left the parent entry pinned to the top of the results — the one row that
  never matched what you'd asked for. It is now filtered on the name it shows,
  so `..` or `.` keeps it and anything else drops it. A query that matches
  nothing at all draws a "No matching files" box that keeps the folder name and
  the key hints, and Backspace, Esc and ← still get you out of it.

- **Typing in a report block and pressing Run threw the typing away.** The
  header's buttons acted before the blocks below them were redrawn, so an
  inline field that had not yet been committed — it commits when it loses
  focus, which is the very click that pressed the button — never got the
  chance: Run ran the *previous* version of the report and the edit was lost
  with it. Run, Dry run, Save and Close now act at the end of the frame that
  pressed them, on what is actually on screen.
- **Deleting or moving a block while typing in another one could rename the
  wrong block.** The same collision inside the Blocks view: the field's commit
  was applied *after* the structural edit, so it landed on whichever block had
  shuffled into that position — renaming a block the user never touched, and
  losing the edit they had actually made. Field commits are now applied first,
  while the positions they were written against still hold, and the toolbar's
  delete/move act on the block that was highlighted when the button was
  pressed.
- **Clicking the `SHOW(…)` on an ENVS comparison loop did nothing.** A report
  request's `SHOW` opens the field checklist when clicked; the baseline's own
  `SHOW` — whose checklist lives in the ENVS form — did not, leaving no way to
  reach it by clicking the thing it belongs to.

- **Saving a workspace or a report to Git said "Save collection to Git"**. The
  dialog had one hardcoded title for all three save targets, so two of the
  three announced themselves as something they weren't. Each target now titles
  its own dialog.
- **A dialog could crash the GUI instead of asking its question.** The shared
  modal shell unwrapped egui's "did the window draw?" result twice; a frame in
  which the window wasn't drawn panicked. An undrawn frame is now simply not an
  answer — the dialog stays open and asks again.

- **The hint under the Postman import options said "Enter connect"**, which was
  true on none of the rows it appeared over — Enter actually chose a folder,
  flipped a toggle, or started the import depending on where the cursor was.
  The hint now describes the row the cursor is on.

- **A file browser filter no longer makes the folder you open look empty.** The
  typed filter stayed applied when you moved to another directory, so descending
  into a folder you had just filtered *to* showed nothing but `../` — the query
  that matched the folder's name rarely matches anything inside it. The filter
  now belongs to the directory it was typed in and clears when you arrive
  somewhere new.

- **The `FOR … IN FILES` source-folder picker no longer says it is choosing a
  Workspace.** It borrowed the Workspace picker's hint line wholesale, so it
  offered "Space choose as Workspace" while actually setting a loop's source
  folder.

- **Stopping a report in the visual editor stops it now, not eventually.** Stop
  raised the worker's cancel flag but kept hold of the run, so the button stayed
  a Stop button — and the report stayed unrunnable — until the worker actually
  wound down. Cancelling never aborts a request already in flight, and a
  `PARALLEL` batch has a lot of them, so the wait could be a long one. The run
  is now retired the moment you stop it and the next click starts a fresh one,
  matching the terminal UI. Rows that had already come back are kept, so you can
  still read, save or export a partial result.

- **The report validation panel no longer flickers when the mouse moves.** Two
  separate causes: the warnings were re-derived on every frame (a full
  revalidation, dozens of times a second, even though nothing had changed), and
  the per-request variable warnings were emitted straight out of a hash set, so
  each rebuild shuffled them into a different order. Validation is now re-run
  only when the report, the requests it uses or the loaded environments actually
  change, and those warnings come out in alphabetical order.

- **A running report is no longer cancelled by clicking a tab.** The report
  editor is closed and rebuilt whenever you navigate — click a tab, open a
  request, pick another file — and closing it dropped the run with it, which
  cancelled the worker mid-flight and threw away every row it had already
  collected. Runs now live alongside the editor rather than inside it: they keep
  going while you are elsewhere, keep collecting rows, and are still there
  (still streaming, if they haven't finished) when you come back. Two reports
  can be in flight at once.

- **`ENVS BASELINE(…) SHOW(Time)` now actually shows the baseline field.** The
  clause is meant to put the baseline's value beside the candidate's as
  `baseline.<request>.<field>`, but the copy could only see fields the rows
  already carried — and an intrinsic like `Time` is suppressed on any request
  that declares its own `[Reports]`/`WITH` fields. The result was that the
  documented example produced no baseline column at all, in the results grid or
  in any export. Naming an intrinsic in a baseline `SHOW(…)` now keeps it on the
  rows, exactly as naming it in the request's own `SHOW(…)` does.

- **The dry-run preview now shows its grid the way the results view does.**
  The preview wrapped every line, so a wide grid folded over several lines and
  lost its column alignment. Only the prose around the grid wraps now; the grid
  clips, and `←`/`→` scroll it sideways.

- **The report results grid now scrolls sideways.** A report with more columns
  than fit on screen clipped the rest away with no way to reach them; the
  arrow keys now carry the view along with the cell cursor, so walking right
  brings the remaining columns into view (and walking back returns).

- **Clicking the Request or Response panel in the terminal UI now selects it.**
  Those two panels — and the report view's — were the only ones a click didn't
  focus, so they could only be reached from the keyboard.

- **A click no longer overwrites your clipboard.** Releasing the mouse used to
  copy unconditionally, and with nothing selected that meant copying the whole
  panel, so simply clicking on a response replaced whatever you had copied
  earlier. Dragging out a selection still copies it on release, and `y` still
  copies the whole focused panel when nothing is selected.

- **Imported Postman requests now carry the auth they inherit.** A collection
  or folder that sets its auth once at the top applies it to every request
  underneath, which is how nearly every real collection is organised. PaperBoy
  was only reading auth written on the request itself, so such a collection
  imported as a set of unauthenticated requests. A request that opts out with
  Postman's "No Auth" is respected too.

- **API-key auth is now imported.** Previously only basic and bearer auth came
  across; an API key sent as a header or a query parameter is now mapped as
  well.

- **Collection-level variables are no longer dropped on import.** A Postman
  collection can define its own `{{base}}`-style defaults, without which its
  URLs don't resolve. Converting to Hurl now writes them out as an environment
  you can select.

- **The GUI's report source editor now indents like the terminal one.** Pressing
  Enter carried the caret back to column 0, so every line of a `FOR` or `WITH`
  body had to be re-indented by hand. A new line now inherits the current line's
  indentation and gains a level after a block opener, and a line that becomes
  `END` snaps back to the indent of the block it closes. Splitting a line in the
  middle is still a plain newline, and Shift+Enter remains an escape hatch. Both
  front-ends now share one set of indentation rules.

- **Tab in the GUI report source editor now indents four spaces.** It inserted a
  literal tab character, which nothing else in PaperBoy writes — so a report
  saved from the source view was indented inconsistently with the same report
  serialised by the block editor. Shift+Tab and Backspace clear a level in the
  same four-column steps the terminal editor uses. Tab does not leave the field
  (press Escape for that).

- **The GUI now exports report results in the format the report asks for.** Its
  save dialog always defaulted to CSV, ignoring the `# output:` directive, so a
  report declaring `# output: xlsx` had to have its extension retyped by hand
  every time — while the terminal UI had offered the declared format as the
  default all along. The dialog now leads with that format and suggests the same
  filename the terminal UI does, `{time}` token included, with the other three
  formats still one click away.

- **The GUI can now save a run as a `.baseline` snapshot.** Only the terminal UI
  could, so producing the file that `BASELINE(FILE(…))` and the `# baseline:`
  directive read meant switching front-ends. A Baseline button now sits beside
  Export in the results view, suggesting the same `<report>.baseline` name.

- **A rejected file path no longer sends the desktop app back to the start.**
  Entering a path that would write outside the repository now reports the
  problem on the path step itself, so it can be corrected in place.

- **The terminal app now refuses file paths that escape the repository.** This
  check existed only in the desktop app; a path like `../elsewhere.hurl` is now
  rejected in both.

- **Saving to Git from the desktop app no longer fails on a collection that was
  never loaded from Git.** It now starts from a suggested file name and the
  repository's default branch, as the terminal app does.

- **Exported spreadsheets no longer arrive as a row of tiny columns.** Every
  column in an `.xlsx` export was left at the spreadsheet's default width
  regardless of what it held, so a URL or a response body became a tall, narrow
  ribbon of wrapped text while the same run's HTML export looked fine. Columns
  are now sized to their widest content — header, cells and statistics rows
  alike — with a floor so short columns stay readable and a ceiling so one very
  long value can't push everything else off the screen. Anything past the
  ceiling still wraps, as before, so nothing is hidden. The header row is also
  frozen and given a filter, so a long run can be scrolled and sifted without
  losing track of which column is which.

- **A report that reuses a saved `.baseline` snapshot now warns before it
  runs.** Referring to a snapshot file that isn't there — a renamed file, or a
  typo — was the one baseline reference that got no advance check, so the
  problem only appeared as an unmatched comparison once the whole run had
  finished. The path is now checked alongside every other reference, once the
  report has been saved somewhere for a relative path to resolve against.

- **Copying no longer leaves a trail of unkillable processes behind.** Every
  copy — from the Request, Response and Reports panels alike — stranded a
  clipboard helper that was never cleaned up, so a long session accumulated
  dozens of them in the system's process and application lists. They could not
  be closed, because a process in that state can only be cleared by the program
  that started it. PaperBoy now clears each helper as soon as it has done its
  job.

- **Copying no longer flashes an entry into the desktop's application bar.**
  On GNOME and other desktops that lack the newer clipboard protocol, the
  Wayland helper has to open a real window to take ownership of the clipboard,
  which the desktop then shows as a running application for as long as the copy
  survives. PaperBoy now prefers the X11 helper where one is reachable, which
  needs no window at all and still reaches Wayland applications through the
  usual clipboard bridge. Set `TUI_PANEL_SELECT_CLIPBOARD=wayland` to force the
  previous behaviour on a desktop where the bridge is unavailable.

- **Running the test suite no longer overwrites your clipboard.** Tests that
  exercised a copy path wrote to the real desktop clipboard, discarding
  whatever you had copied, and spawned a helper process for each one. Copies
  are now disabled while the tests run.

- **Menus in the terminal UI no longer close the instant they open.** The File
  and Settings menus, and the quit confirmation, disappeared within a fraction
  of a second of being opened, which left no way to reach any of them — or to
  quit PaperBoy from its own interface. The wizard-polling that runs on every
  pass of the event loop took the open overlay before checking whether the
  overlay was the one it was interested in, and dropped whatever it found.

- **The `FOR` loop's inline fields are no longer cramped or cryptic.** Three
  small things made loops harder to use than they needed to be. The boxes were
  fixed-width, so any real folder path or an alias longer than a word was
  visibly cut off with nothing to indicate there was more; they now grow to fit
  what's in them, up to a limit that keeps the rest of the statement on screen.
  The full explanation of a field was being used as the placeholder *inside* it,
  where it rendered as an unreadable stub — most notably the `MATCH` pattern,
  which read "Only files ..." — so the boxes now show a short placeholder
  (`*.json`, `folder`, `name`) and the explanation appears on hover, on both the
  box and the `MATCH` keyword itself. That explanation has been rewritten to say
  what the field *is* — a filename pattern, with examples — rather than
  describing what it filters out. Finally, the folder picker beside the path was
  drawn without a frame and read as a printed-on icon rather than a button;
  it now has a proper button frame, a pointing-hand cursor and a tooltip saying
  what it opens.

- **Environment rows now keep the same expand/collapse shape before and after
  opening.** Workspace environment files used to be plain dimmed load rows with
  no disclosure triangle, then silently changed into collapsible rows after
  being clicked. Every environment row now carries the same right/down caret
  icons as the Workspace tree, and expanding an unopened workspace environment
  loads the file and reveals its variables in one gesture.

- **The Response pane's compact view no longer shortens object keys.** It
  shortened every long quoted string, so a body with descriptive key names came
  out as rows of `"auth...ifier": "aneh...rucg"` — unreadable, which is the
  opposite of what an overview is for. Only values are compacted now; a key is
  left whole however long it is, recognised by the `:` that follows it (with any
  spacing between). Copying still yields the full, uncompacted text.

- **Postman environments now load at all.** PaperBoy only ever read `.vars`
  files, so a Postman environment export — a JSON document of `key`/`value`
  entries — was rejected as "not an environment file", and the Load Environment
  pickers hid `.json` outright so it couldn't even be selected. Postman
  environments now import into the same model: enabled variables become
  environment entries, and a value written as a provider reference
  (`{{ op://… }}`, `{{ ssm:… }}`, `{{ env:… }}`) still resolves exactly as it
  would in a `.vars` file. Variables Postman had disabled are skipped, since a
  `.vars` environment has no "present but switched off" state. Both the bare
  export and the `{"environment": …}` envelope an account backup writes are
  accepted.

- **Postman collections taken from an account backup now import.** Postman's
  "Export all data" backup and its API wrap each collection in a
  `{"collection": …}` envelope, where a single "Export collection" writes the
  bare `{"info": …, "item": …}` document. PaperBoy only recognised the bare
  shape, so every file in a backup's `Collections/` folder was not detected as
  Postman at all, fell through to the Hurl parser and opened as "not a
  collection". Both shapes are now unwrapped and imported.

- **Chips no longer sit a pixel out of line with each other.** A chip built
  around a dropdown — `REQUEST`, `BASELINE`, `COMPARISON` — was sized by egui to
  the same formula as every other chip, so the two agreed at egui's default text
  size and drifted a fraction of a pixel apart once the app scaled its text up,
  leaving an uneven bottom edge. The dropdown's height is now derived from the
  chip height rather than arriving at it independently.

- **A tethered clause now really does sit flush against the chip it qualifies.**
  The reduced spacing was applied while laying out the clause itself, but egui
  fixes the gap between two widgets when the *first* of them is added, so it had
  no effect and the pair was always drawn a full gap apart.

- **Quitting no longer warns about edits that quitting would not lose.** The
  warning counted every unsaved request edit, but an ordinary tab's requests are
  written to the session state exactly as they are, edit markers included, so
  those edits are still waiting — still flagged as unsaved — next time PaperBoy
  starts. The dialog therefore reappeared on every quit, for the same requests,
  no matter how many times it was dismissed. Only a Workspace tab genuinely
  loses work on exit, because it is bound to a live folder and re-reads its
  selected file from disk, so only its edits are counted now.

## [0.3.0] - 2026-08-06

### Added

- **A warning before unsaved request edits are thrown away.** Quitting, or
  closing a tab, while requests hold edits that were never written to a file now
  asks first and says how many are at stake. A Workspace tab's requests are
  deliberately not carried across restarts, and edits parked for a file you have
  switched away from live only in memory, so this was the point at which work
  disappeared without a word. The terminal UI folds the same warning into its
  exit confirmation, which now appears even with confirm-on-exit switched off
  (matching how unsaved *secret* edits already behaved).

- **Drag a clause from one line onto another.** A `SHOW`, `PARALLEL`,
  `STATISTICS`, `WITH` field, `BASELINE`/`COMPARISON` role — anything you can
  pull off a block — can now be dropped on another block instead of only in the
  bin, and it arrives with the value it was carrying (`SHOW(Time, Status)` keeps
  its columns). Hold **Shift** as you drop to leave the original in place and
  drop a copy, so one loop's `PARALLEL(4)` can be cloned onto its neighbours.

- **The line opens up to show where a modifier will land.** Dragging a modifier
  over a block now slides its chips aside and draws a dashed placeholder, the
  size of the block that will fill it and labelled with what it will say, so you
  can see how the drop changes the statement before letting go.

- **`REPORT <var>` is a palette block.** Previously the only way to report a
  variable was to drop `REPORT` on a `VARIABLE` block, which left no way to
  report a captured value or a loop variable.

- **A pencil marks anything edited but not yet saved.** It shows next to a
  request in the Requests list and the Workspace tree, next to a Workspace
  collection file that still has unsaved edits, and on the tab of any
  collection holding them — so it is obvious what a Save would write.

- **`STATISTICS` is now a block you can drag.** It joins the modifier palette
  and drops onto a `REPORT <var> AS <name>` or a computed column.

- The `BASELINE`/`SHOW` bracket in the block editor is now drawn above the pair
  as well as below it, so the two chips read as enclosed rather than merely
  underlined — much easier to pick out in a long compare line.

- Every chip that can be pulled out of a line now says so on hover, spelling out
  the plain-drag / Ctrl-drag distinction that was otherwise invisible.

- Reported variables and computed columns now have wizards of their own in both
  front-ends, closing the last two palette blocks that could only be edited as
  raw text. `REPORT <var>` offers a checklist of the variables actually in scope
  at that point in the flow — assignments, loop binders, `FOLDERS` role names and
  the `[Captures]` of requests earlier in the flow — plus a free-text row for
  names bound only at run time, and an `AS` name with `STATISTICS(…)` when a
  single variable is picked. `REPORT "…" AS <name>` gets a template field, a
  column name and the statistics checklist. The scope scan (`vars_in_scope`)
  lives in the shared core, so the terminal UI and the GUI offer the same list.

- **The PaperTrail block editor is now a complete way to write a report.**
  Reports open in a drag-and-drop **Blocks** view in the GUI, and it no longer
  makes you drop into Source to finish the job:

  - **Collections are chosen by name, not by path.** The `collection` dropdown
    lists the collections in the report's own workspace first, by name with
    their location underneath, and hides ones from outside that workspace
    behind a toggle. What it *writes* is still a path — a relative one, now
    including `../` for a collection in a sibling folder, so a workspace stays
    portable between machines instead of baking in paths that only exist on the
    one it was built on.
  - **Report settings are editable.** A fixed-width panel above `BEGIN` exposes
    the header directives — `collection`, `output`, `environment`, `root`,
    `baseline` and `columns` — stacked one per line, boxed so they read as
    settings for the report rather than the first steps of it, and lined up
    with the flow below. `collection` and `output` are always shown (only a
    missing `collection` is highlighted as an error — `output` defaults to
    CSV); the others are appended from the **Add a report setting** button
    beneath them. Any setting that is set can be cleared with its `×`.
    Anything with a closed set of valid values is a dropdown (`collection`,
    `environment`, and `output`, which names a format — `csv`, `json`, `html`
    or `xlsx` — rather than a filename); `root` and `baseline` are paths with a
    Browse button, stored relative to the report when they live beside it.
    These apply to the report as a whole rather than running as a step, so they
    are deliberately a fixed strip and not draggable blocks.
  - **A matching `END`** now closes the flow under the last block, mirroring
    the `BEGIN` at the top.
  - **`PARALLEL(n)`** loops expose their maximum concurrency as an editable
    number, and report-request blocks expose their `STATISTICS(…)` and
    `HIDE(…)` column lists alongside `SHOW(…)`.
  - **Every block and setting has hover help** explaining what it is and what
    each editable part of it does.
  - **The Source view is syntax-highlighted** with exactly the same colours as
    the terminal UI (the two share one highlighter), and the line the parser
    rejected is underlined.

- **Whole workspaces load from a git remote in the GUI**, matching the terminal
  UI: collections, environments and entire workspace trees, all without a local
  clone.

- **The GUI remembers your layout.** Window size, every panel width and height
  you dragged, which view was open, and which request or report you were on are
  saved to `state.json` and restored on the next launch. The terminal UI carries
  this geometry through untouched rather than rounding it into its own
  character-cell layout.

- **Every GUI file dialog reopens where you left it**, per kind of file.

- **A Workspace tab reopens on whatever you last selected in its tree.** A
  `.trail` report or `.vars` environment opened from the tree previously left no
  trace at all, so the tab came back with an empty right-hand pane. The
  selection is saved relative to the workspace root, and dropped on load if that
  file has since been deleted or renamed — a workspace is a live folder.

- **Workspaces can be grown and rearranged in the GUI.** A **New** menu on the
  workspace panel adds a collection, report or environment at the root, and a
  right-click on any row offers the same inside that row's folder. Items can be
  dragged onto a folder to move them there, or dropped below the tree to move
  them back to the root; open tabs, the open report and the expanded-folder set
  are all repointed at the file's new home. Creating and moving are both held
  inside the workspace root — symlinks included — and neither will overwrite an
  existing file. The terminal UI has the same two gestures: **Shift+N** names a
  new file in the highlighted folder (its extension — `.hurl`, `.trail` or
  `.vars` — chooses whether it is a collection, report or environment), and
  **Shift+M** moves the highlighted file or folder into a destination picked
  with `Space`, refusing to escape the workspace, overwrite, or nest a folder
  inside itself exactly as the GUI does.
- **A dry run in the GUI.** **Dry run**, beside Run in the report editor,
  previews what the report would produce — every loop expanded, every variable
  resolved, the projected row count and the output grid itself — without
  sending a single request. Producer and resolution problems, and any
  variable-availability warnings, are listed above the grid. This is the
  terminal UI's `d` preview, and both now share one implementation.
- **`BASELINE(…) SHOW(…)` is editable.** A `SHOW` on a comparison's
  baseline used to be invisible in the GUI: preserved if you had written it by
  hand, but with nothing to view or change it. It now appears as its own chip,
  placed immediately after the `BASELINE` it belongs to and joined to it by a
  bracket (it keeps `SHOW`'s own colour: three same-coloured chips in a row read
  as three peers, so it is the bracket, not the hue, that says which one it
  qualifies), and the ENVS form offers its fields as a checklist boxed and
  indented beneath that baseline's row — so there is no mistaking it for something governing the
  comparisons.
- **Row descriptions are saved.** Headers, cookies, query parameters, options
  and form fields have always had a Description column in the terminal UI's
  request wizard, but whatever you typed there was thrown away on submit — it
  had nowhere to live in the Hurl format and no field in PaperBoy's model. Each
  row now carries its note through save, reload, request export/import and the
  session state, written as a `# @desc …` comment line directly above the row
  (a trailing comment would be ambiguous, since a header value may legitimately
  contain `#`). The GUI's key/value tables gained the matching Description
  column, and a section that already carries notes opens with that column
  showing. Postman's per-parameter documentation is imported into it instead of
  being discarded.

- **Double-clicking an environment in a workspace opens it.** It now reveals and
  scrolls to that environment in the Global Environments panel, expanding it if
  it was collapsed — the same gesture the collection and report rows already
  had.
- **The block editor helps with the first report.** An empty flow says what to
  drag in rather than showing a bare `BEGIN`/`END`; the `collection` dropdown
  always offers **Browse…** (and explains itself when no collection is loaded,
  where it used to be simply an empty menu); a flow that sends requests but
  reports none warns that the report will have no columns, which is the single
  most common reason a first report comes back blank; and a modifier chip
  dropped on a block that won't take it now says why — distinguishing "wrong
  kind of block" from "that clause is already there" — instead of springing
  back in silence.

- **The terminal UI's node editor reaches the GUI block editor's feature set.**
  Following the GUI's chips block by block, but presented as forms rather than
  as things to drag onto each other:

  - The request form gained the `HIDE(…)` checklist beside its `SHOW(…)` one
    (they are separate clauses in the language, so they are separate lists —
    each row names the clause it writes), and a `WITH … END` field list with an
    add row. A `WITH` field opens its own small form for the column name, the
    Hurl query behind it and the `STATISTICS(…)` checklist; Enter returns to
    the request form it came from, Esc likewise.
  - `PARALLEL` is no longer only on/off. Ticking it reveals a digits-only
    max-concurrency row that writes `PARALLEL(n)`; blank still means "use the
    prelude's `MAX_PARALLEL`", and is labelled as such rather than shown as an
    empty box.
  - **A comparison's `BASELINE(…) SHOW(…)` is edited in the `FOR … IN ENVS`
    form** — where the baseline it qualifies already lives — rather than as a
    block of its own. The checklist lists what the loop's *body* reports, and
    appears only once there is a baseline for it to apply to. Nothing is ticked
    by default, because an empty baseline `SHOW` means "carry nothing across".
  - `FOR … IN FOLDERS` now opens the loop form (variable, folder picker,
    `PARALLEL`) instead of only a bare folder browser; its `WITH role="glob"`
    clauses are preserved.
  - `VARIABLE = VALUE` and `LIST NAME = [ … ]` gained forms, so the two most
    common non-request blocks no longer route straight to the raw line editor.
    A tuple list or a computed producer still does — a flat form would flatten
    structure those carry.

  The raw "edit as a line" escape hatch is unchanged and still reaches anything
  the forms don't, but it has moved off `Enter` (which now opens the block's
  form) onto `e`, where it already was for every other block.

### Fixed

- **Request rows now carry stable widget ids.** A row's decorations (method
  badge, run marker, edit pencil) come and go with which collection is loaded,
  and `egui` numbers widgets by how many came before them, so switching
  collections renumbered every row after them. Each row is now keyed to the
  request it draws. (This also silenced a red id-clash outline that flashed
  around the edit pencil in debug builds; `egui` only runs that check when
  `debug_assertions` are on, so release builds were never affected.)

- **A drop placeholder was drawn at the wrong indent.** A block dropped just
  after `BEGIN` (or just after a `FOR` header) lands one level in, but its
  silhouette was drawn flush against the margin. The preview now uses the depth
  the block will actually land at.

- **Refusing a duplicate `REPORT` explained the wrong thing.** Dragging `REPORT`
  onto an already-reported request answered "REPORT can only be added to a
  request or a SET assignment" instead of saying it is already there.

- **Edits were thrown away when you opened another collection from a
  Workspace.** A Workspace tab shows one file's requests at a time, and loading
  the next file overwrote them without saving. The outgoing file's unsaved
  edits are now parked and handed back when you reopen it. Saving a collection
  (locally or to git) now also clears its edit markers in the GUI, which it
  previously never did.

- **A `STATISTICS(…)` clause was invisible in the block editor.** It was in the
  source and in the wizards, but nothing drew it — on a named report column it
  now gets its own chip (tethered to the column it summarises), and on a `WITH`
  field it is shown on that field's row.

- **A chip only snaps off a line if the statement survives without it.** Pulling
  `REPORT` off a reported *column* would have taken the whole statement with it,
  so grabbing that chip now moves the line instead — the same rule, applied
  centrally, for every chip present and future.

- **Dragging the `WITH` chip now carries its fields with it.** Detaching `WITH`
  removes the whole block, but only the keyword chip used to move; the fields
  now float with it and their space is ghosted, so what moves is what goes.

- **A chip dragged out of a line now looks like it has been picked up.** It
  floats under the pointer and leaves the same dashed grey ghost in its slot
  that a dragged block does, so the gesture is visible (and obviously
  reversible) instead of appearing to do nothing until the drop.

- **Dragging one block out of a long line works again.** The `BASELINE`,
  `COMPARISON`, baseline `SHOW` and `WITH` chips had no detach action, so a
  plain drag on any of them fell through to "move the whole line" — which, on a
  compare loop, is every chip there is. They are now detachable (and carry a `×`
  like every other modifier), so a plain drag pulls just that clause out and
  Ctrl/Cmd+drag still moves the line. Dropping either half of a comparison
  degrades the loop to a plain pass over the environments that remain, rather
  than writing a `BASELINE(…)` with no `COMPARISON(…)`.

- **`columns:` could not be added from the report settings panel.** It was
  seeded with an empty value, and an empty value means "remove this directive",
  so choosing it from the add menu did nothing at all.

- Optional report settings keep their `×` while still unset, so one added by
  mistake can be taken off again instead of being stuck showing its prompt.

- **The GUI dry-run button appeared to do nothing.** It built the preview
  correctly but, unlike a real run, never switched to the Results view — and
  the toolbar it lives on spans every view, so from the Blocks view (where you
  press it) the button looked dead. Both paths now go through one place.
- **The run marker no longer hides under the scrollbar.** The pass/fail tick
  next to a request sits at the right edge of the list, where egui draws its
  scrollbar over the content rather than reserving a gutter for it, so a
  scrolling collection put the bar straight through the marker. Both the
  request tree and the workspace tree now leave it room.
- **The GUI's Response panel follows the selection.** It showed whatever came
  back most recently, so clicking through a collection left one request's body
  and status sitting under a different request's name. It now shows the
  selected request's own last response — and its own "sending" state, so a
  request still on the wire spins while selecting a settled one shows what that
  one actually got back. This is what the terminal UI has always done; both
  read the same per-entry record.

- **Report validation speaks the reader's language.** The diagnostics under the
  block editor were the last hardcoded English strings in the UI; they are now
  rows in the shared string table like everything else, and were reworded away
  from source syntax at the same time — a report with no collection says "No
  collection chosen" rather than "missing '# collection:' header", which is not
  a header the user of the block editor ever sees.

### Changed

- **The dry run is no longer a popup.** In both front-ends the preview now
  appears in the report's own results pane, in the place — and with the same
  scrolling — the real results occupy, and is dismissed with Esc or superseded
  by a real run. As a modal it stacked above the cell viewer it could spawn,
  which left no way back to the cell.
- **The GUI results table fills the window and keeps its columns in it.**
  Columns are measured and then fitted to the available width: a narrow table
  is stretched to fill the window instead of huddling at the left edge, and a
  wide one is squeezed — taking the room from the widest columns first, so a
  three-character `Status` column isn't punished for a sprawling response
  column beside it. Only when even the minimum widths can't fit does the table
  overflow into a horizontal scroll bar. Truncated cells are, as before, one
  click away from the cell viewer.
- **The GUI File menu is grouped by verb** (New / Open / Save / Import-Export)
  instead of one flat list.
- **The active environment is unmissable in the GUI** — ticked, coloured and
  banded in the Global Environments list, rather than marked with a small dot.
- **Terminal UI file browsers filter folders as well as files.** Typing a filter
  now hides non-matching folders too, which is what makes it usable in a large
  tree. The `../` parent entry is always exempt so you can never filter yourself
  into a dead end.

### Removed

- **"Import Postman" from the GUI File menu.** **Open ▸ Collection** accepts a
  Hurl `.hurl` file or a Postman `.json` export and works out which it is, so
  the separate entry was a trap for anyone who didn't find it.

### Fixed

- **The drop marker in the block editor is the *shape* of the block being
  dragged.** It used to be a fixed one-row gap running the full width of the
  editor. It is now drawn as the block's own silhouette — one rounded outline
  per row it will occupy, at that row's own width and indent — so a dragged
  `FOR` loop shows its short head, its indented body and its short `END` rather
  than a solid slab nothing like the block in hand. As the gap animates open
  the marker is revealed rather than stretched, so the block never appears to
  change size on the way in.
- **The dashed outline left behind by a picked-up block traces the block.** It
  started at the editor's far-left margin regardless of how deeply the block was
  nested (the indent is laid out *inside* the row, so it was included in the
  measured rect), and its corners were square inside a rounded fill. It now
  starts at the block's own indent and is dashed around a rounded path with the
  same corner radius the blocks have.
- **Dragging a `FOR` loop no longer comes apart.** The lifted rows were being
  transformed from inside the loop's head row, so egui only moved the shapes it
  had already painted and the body appeared to lag behind the head. The whole
  lifted subtree is now transformed once, after all of it is painted.
- **The block editor's palette and diagnostics panel widths now persist.** They
  were only reapplied on the one startup path that restored a session report, so
  opening a report any other way — from the reports list, freshly created, or
  from a Workspace tree — silently reset them to the defaults, which read as the
  setting not being saved at all. Every report now opens through one place.
- **The desktop icon on Linux** is documented and works: the first GUI launch
  installs a `.desktop` entry matching the window's Wayland app id (see the
  README for the rescan caveat).

## [0.2.0] - 2026-08-04

### Added

- **Native file & folder pickers in the GUI.** Every place the GUI chooses a
  path now opens the operating system's own file dialog instead of a typed-path
  text box: opening a collection, environment or workspace folder; saving a
  collection, environment, response or exported report results; picking the
  folder for a report's `FOR … IN FILES` / `FOLDERS` node; and choosing the
  file for a `File` / `Base64` form field. (The terminal UI keeps its in-app
  browser overlay, which is the right fit for a terminal.)

  desktop GUI (built on eframe/egui) alongside the terminal UI and the headless
  CLI runner — all three drive the *same* shared core (collections,
  environments, the Hurl request model, request running, git-remote load/save,
  themes and translations), so anything you build in one front-end round-trips
  through the others. Launch it with `paperboy -g`. The terminal UI remains the
  default when no flag is given.

  The GUI mirrors the TUI feature-for-feature: a Postman-style layout with a
  collapsible collection/folder tree, the request editor (Params, Headers,
  Body, Auth, Cookies, Options, Asserts, Captures and a resolved-request Code
  view), the response viewer (Body/Headers/Asserts), the Global Environments
  panel (activate, link, edit variables, resolve `env:` / `ssm:` / `op://`
  secrets), report tabs, the theme editor, and loading/saving collections and
  environments to a git remote with no local clone. **Tab** cycles the panels
  in the same order as the terminal UI (Tabs → List → Main → GlobalEnv →
  Response), and **Shift+Tab** cycles backwards.

  Interactions that needed keyboard shortcuts in the terminal become native GUI
  gestures: panels are resized by dragging their splitters (rather than with
  keys), selection, scrolling and clipboard use the platform's own handling, and
  collection tabs switch by clicking. Every built-in and custom **theme** applies
  to the GUI unchanged (the shared RGB `ThemeSpec` is mapped onto egui's visual
  style), and all GUI text flows through the existing `i18n` table, so English,
  French and Danish are all covered. GUI icons (the tree's folder/file/report/
  environment glyphs, the run/close/add controls and the pass/fail markers) are
  drawn from a bundled **Phosphor** icon font, so they render consistently on
  every machine rather than depending on which emoji fonts the host has
  installed.

- **A Scratch-style PaperTrail report editor in the GUI.** Report tabs (and
  `.trail` files opened from a workspace) now open in an interactive editor that
  mirrors the terminal UI's node editor. A **Blocks** view shows the report flow
  as stacked, nested, colour-coded blocks — assignments, list declarations,
  request and report steps, and `for` loops — that you add from a palette,
  reorder (move up/down), delete, and edit inline (either as a single grammar
  line or, for request steps, by picking a request from the bound collection).
  A **Source** view exposes the raw `.trail` text; the two round-trip through
  the same parsed flow, so an edit in one is reflected in the other. A live
  validation panel flags parse errors and diagnostics against the bound
  collection and environments, and **Ctrl+Z** undoes structural edits. The pure
  flow-editing and validation logic is shared with the terminal UI, so both
  front-ends stay in lock-step.

- **Running PaperTrail reports from the GUI.** The report editor now has a
  **Run** button that executes the report against its bound collection on a
  background thread (so the window stays responsive), streaming results into a
  live **Results** grid: the projected rows appear immediately (greyed), each
  row un-greys and fills as its requests complete — several at once under a
  `PARALLEL` loop — and the finalized table (including any `ENVS`/baseline
  comparison collapse and `STATISTICS(…)` summary rows) replaces it at the end.
  **Stop** cancels a run in flight while keeping the rows completed so far, and
  **Export…** writes the results to CSV, JSON, HTML or XLSX (chosen by the file
  extension). Running reuses the same front-end-agnostic executor and run-input
  assembly as the terminal UI, so a report produces identical results in either
  front-end.

- **Workspaces in the GUI.** *File → Open workspace…* points the GUI at a
  folder of collections and shows its filesystem tree in the left panel, exactly
  like the terminal UI: folders expand and collapse, collection files list their
  requests inline, and selecting a request opens it in the editor on the right
  (double-click runs it). Selecting a `.vars` file loads it as a global
  environment, and selecting a `.trail` report opens it in the PaperTrail block
  editor in the centre pane. The expand/collapse state is the same set the
  terminal UI persists, so a workspace opened in one front-end round-trips
  through the other.

- **A drag-and-drop block palette for the GUI report editor.** The Blocks view
  now has an always-visible palette split into **Blocks** (base statements —
  `REQUEST`, `REPORT` variable, an assignment, `LIST`, and the three `FOR`
  loops) and **Modifiers** (`REPORT`, `PARALLEL`, `WITH`, `AS`). Drag a base
  block into the report and the existing blocks slide apart to open an animated
  gap with a placeholder showing exactly where it will land. A report line is
  now *composed* from several chips rather than one opaque row: dropping the
  `REPORT` modifier onto a `REQUEST` turns it into a reported request
  (`[REPORT] [REQUEST …]`), `PARALLEL` onto a `FOR` runs it concurrently, `WITH`
  adds an ad-hoc field to a report request, and `AS` names a report column — and
  each attached modifier shows as its own chip with a `×` to detach it. A
  modifier only highlights and accepts a drop where it is valid for the block it
  is over. Picking a request from the name picker now renames in place, keeping
  a report request's `AS` / `WITH` / `RESPONSE` modifiers intact. The
  compositional edit operations live in the shared flow-editing core, so they
  are available to both front-ends.

- **Legible report chips, drag-to-reorder, a trash bin, and node wizards for
  the GUI report editor.** A report line's clauses each render as their own
  chip so a long line stays readable: a reported request now shows separate
  `RESPONSE(…)`, `SHOW(…)` and `HIDE(…)` chips (each with a `×` to detach it),
  and a `FOR … IN ENVS` role loop shows its `BASELINE(…)` and `COMPARISON(…)`
  as distinct chips. Blocks and chips already in the report are now themselves
  drag sources: drag a whole row to **reorder** it (the surrounding blocks slide
  apart to show where it will land, just like dropping from the palette), or
  drag a row or a modifier chip onto the new **trash bin** at the foot of the
  palette to delete the block or detach the modifier. Double-clicking a block
  (or a request/`ENVS`/files node) opens a **configuration wizard** — a modal
  form ported from the terminal UI's node editors — so you tick fields, pick
  requests and environments and set `RESPONSE`/`SHOW`/alias options through
  checkboxes, combo boxes and radio buttons instead of hand-editing the grammar
  line. The wizard, detach and move operations all run through the shared
  flow-editing core, so the terminal UI and GUI stay in lock-step.

- **Everything-is-a-drop-target, wizard-on-drop and inline pickers for the GUI
  report editor.** Placing blocks is now far more forgiving and guided. A
  modifier chip (`WITH`, `AS`, `REPORT`, …) can be dropped **anywhere along its
  line** — the whole row to the right of the base block accepts it — and a block
  dropped in the **empty space beneath the last line** simply becomes the last
  line, so you no longer have to hit a thin strip. Dropping a new block (or
  attaching a modifier) now **opens its configuration wizard straight away**, so
  you fill it in there rather than in a separate step. The palette's two
  overlapping `REPORT` entries are combined: a plain **VARIABLE** block sets
  `VAR = VALUE`, and the single `REPORT` modifier now drops onto either a
  request *or* a variable (adding a `REPORT (VAR)` line after the assignment).
  Every node kind now has a wizard — assignments, lists and `FOLDERS` loops get
  purpose-built forms, and anything else falls back to a raw-line editor — so no
  block is ever left uneditable, and the old always-on raw text box under a
  selected line is gone. Finally, enumerable fields are now **inline dropdowns
  right on the chip**: a request chip's name and a `BASELINE`/`COMPARISON`
  environment are picked from a combo box (of the bound collection's requests /
  the loaded environments) without opening the wizard at all. These edits use
  the shared flow-editing core, keeping both front-ends in lock-step.

- **Uniform chips, an editable `WITH` block and a filterable request picker for
  the GUI report editor.** A round of polish makes the block editor feel more
  direct. Every chip is now laid out to the **same height**, so a row no longer
  grows taller where it hosts a dropdown or text field, and the drop **ghost
  matches that height** so the gap that opens is exactly the size of the block
  being dropped. A modifier chip's `×` now reliably **detaches** it (its click is
  no longer swallowed by the chip's drag handle). An `AS` alias is edited **in
  place** through a small text field right on the chip, and a report request's
  `WITH … END` fields now render as a **nested block** under the line — like a
  `for` loop — where each `name: query` field has an *add-field* affordance and a
  little wizard, rather than being crammed onto the line. The request picker is
  now a single **filterable combo** with a type-to-narrow search box, mirroring
  the terminal UI's request filter. Finally, the delete target is a distinct
  full-width **trash bar** that only appears while you are dragging a block or
  chip, so it never reads as just another palette block. The `WITH`/alias edits
  run through the shared flow-editing core, keeping both front-ends in lock-step.

- **A resizable report validation panel and a Response "compact view".** The
  report editor's validation panel can now be **dragged taller** (GUI) / shows
  many more problems at once and scrolls (TUI), so a report with a long list of
  errors no longer hides them below the fold. The response viewer gains a
  **compact view** toggle — a button in the GUI, the `c` key in the terminal UI
  (while the Response pane is focused) — that shortens long string *values* to a
  `"head…tail"` overview so a body full of opaque tokens/hashes/base64 can be
  skimmed at a glance. It is display-only: copying still yields the **full,
  untruncated body**. The truncation itself lives in the shared core, so both
  front-ends stay in lock-step.

- **The compact overview now copies the full string even from a partial
  selection (TUI).** Previously only a whole-panel copy of the compacted
  Response view returned the untruncated body; drag-selecting a shortened
  `"head…tail"` value copied exactly what was on screen. The compaction now
  records a column map back to the full body, so a drag-selection over compacted
  text copies the **full, untruncated** value(s) it covers. The `c` compact-view
  toggle is also listed in the `?` help panel. The terminal footer drops four
  rarely-needed shortcut hints (`r` reload-var, `f` file, `s` settings and the
  `[`/`]` tab-cycling reminder) so it no longer overflows on a narrow terminal —
  the keys themselves still work.

- **Disabled request rows now read as greyed-out in both front-ends.** A
  key/value row whose enable checkbox is unticked (a header, query param,
  cookie, option or multipart form field) isn't sent, so its key and value are
  now drawn in the dim colour — obvious at a glance that it's inactive, instead
  of looking identical to an active row. Applied in the GUI's key/value editors
  and mirrored in the terminal UI's request wizard.

- **The GUI request Code view is now editable.** The **Code** tab (Hurl source
  or the resolved-JSON preview) was previously read-only; it is now a full-width
  editor that fills the panel at a fixed size (rather than shrinking to fit its
  text). Edits are re-parsed on the fly straight back into the request — Hurl via
  the shared Hurl parser, JSON via the request-JSON round-trip — so typing a new
  header, method or body updates the rest of the editor live. Your text stays put
  while you type (it only re-syncs from the request when you switch request or
  representation, or leave and return to the tab), and an unparseable edit keeps
  your text on screen with an inline error rather than discarding it. `{{ VAR }}`
  placeholders are still colour-coded by resolution status (without being
  substituted, so the buffer edits cleanly). This brings the GUI in line with the
  terminal UI's editable raw Hurl/JSON views.

- **PaperTrail chips: plain-drag detaches, Ctrl-drag moves the line, and
  SHOW/HIDE/RESPONSE are click-to-edit.** You no longer have to grab the base
  block to rearrange a report line, and every chip is now individually useful.
  Plain-dragging a modifier chip (e.g. `RESPONSE PRETTY`, `SHOW(Time)`, an `AS`
  alias) picks up *that chip* to detach it; holding **Ctrl/Cmd** while dragging
  *any* chip lifts the whole line (or subtree) to move it — so a long
  `REPORT REQUEST … RESPONSE PRETTY SHOW(Time) …` can be reordered by grabbing
  any of its chips, not just the `REQUEST` one. Clicking a `SHOW`, `HIDE` or
  `RESPONSE` chip now opens the request wizard on its field pickers so you can
  change which fields are shown/hidden without retyping the clause.

- **PaperTrail block palette adds SHOW, HIDE, RESPONSE and a computed-column
  block.** Auditing the drag/drop report editor turned up constructs you could
  render but not *create* from the palette. You can now drop **RESPONSE** (adds a
  `RESPONSE PRETTY` clause), **SHOW** and **HIDE** modifiers onto a `REPORT
  REQUEST` — seeding a sensible default field you then refine in the request
  wizard — and drop a new **`REPORT "…" AS`** computed-column block for a value
  computed from other columns. Each round-trips through the report text and can
  be detached again (SHOW/HIDE/RESPONSE) like the other modifiers. Both
  front-ends share the underlying model, so the terminal UI's node-insert menu
  offers the computed-column block too.

- **GUI report blocks now lift and float while you drag them.** Dragging a block
  in the PaperTrail block editor now picks it up: the block follows the pointer
  in a floating layer and its original slot goes blank, so it reads as physically
  moved rather than staying put with only a payload cursor. On drop it lands in
  the target gap as before. (The whole line — including any nested `WITH` fields
  — floats together.)

- **Dragging a `FOR` loop now lifts the whole loop.** Picking up a loop header
  used to float only the header while its body and `END` stayed behind; a loop
  now floats as a single unit — the header, every nested statement inside it and
  the closing `END` all lift together under the pointer and leave one contiguous
  blank gap where they were, so it reads as physically picking up the entire
  loop (matching how a single block already behaved).

- **A dragged block now leaves a dashed "ghost" where it came from.** While a
  block (or a whole `FOR` loop) floats under the pointer, its original slot is
  marked with a faint dashed placeholder, so a block picked up by accident is
  obviously reversible — the outline shows where it started and where dropping
  it back would return it.

- **A `REPORT REQUEST … WITH` now reads as one enclosed unit.** A report request
  that carries a `WITH … END` block is drawn inside a single subtle bordered
  container spanning the request line and all its `WITH` fields, so it's clear
  the whole thing is one block you drop *around* — never into the middle of its
  `WITH` statements. (Dropping near it already landed after the whole unit; the
  border makes that visually obvious.)

- **GUI report editor: the end-of-list drop marker now matches a block's
  height.** When you drag a block (or a new palette block) past the last row,
  the highlighted "drop here" mark at the bottom of the report is now sized to a
  full block instead of a fixed 26px sliver, so it matches the insert-strip gap
  and reads as the same-sized ghost of the block being dropped.

- **The GUI request "Code" section is now called "Raw Request" and opens on
  Hurl by default.** The renamed section (Raw Request / Requête brute / Rå
  anmodning) still toggles between the Hurl source and the resolved-JSON
  preview, but now honours the **Default Request View** preference for which one
  it opens on — and that preference now defaults to **Hurl**, PaperBoy's native
  request format, instead of JSON. Both front-ends share the preference, so the
  terminal UI's Main panel also renders and copies Hurl out of the box.

- **GUI polish: app icon, resizable block palette, roomier edit fields, an "All"
  request view, and clearer report chips.** The desktop GUI now shows the
  PaperBoy logo as its window/taskbar icon and in the status bar (in place of
  the generic gear). In the PaperTrail block editor the divider between the
  block **palette** and the report is now **drag-resizable** (like the other
  splitters). Every key/value table (request Headers, Params, Cookies, Options,
  Captures and the environment variable editor) now **stretches its value field
  to fill the panel** instead of leaving it stuck at a narrow fixed width. The
  request editor gains an **"All"** tab — now the default — that stacks every
  section (Params, Headers, Body, Auth, Cookies, Options, Asserts, Captures) in
  one scrollable form, and a **Name** field, mirroring the terminal UI's
  edit-request wizard. Finally, PaperTrail keywords/chips are now **coloured by
  category** (`REPORT`/`WITH` in the substitution colour, `RESPONSE` in the
  accent, `SHOW` green, `HIDE` dimmed, `AS`/`BASELINE`/`COMPARISON` amber) in
  both the GUI chips and the terminal source highlighter, so a long report line
  reads at a glance.

- **GUI follow-ups: roomier key fields, aligned form rows, distinct
  `WITH`/`PARALLEL` chips, and a Linux taskbar launcher.** Key/value tables
  (request Headers, Params, Cookies, Options, Captures, the environment variable
  editor and the Body form/multipart fields) now **split their spare width ~35%
  key / ~65% value** so the key grows with the panel too, instead of staying a
  fixed sliver next to a filling value. The Body **form/multipart rows are now a
  grid**, so the Text/File kind dropdowns and their values line up in shared
  columns rather than drifting downwards row by row. PaperTrail chip colours are
  further de-conflicted: **`WITH`** now reads in the accent (a block opener,
  distinct from `REPORT`'s substitution colour) and **`PARALLEL`** in the error
  hue, so it stands apart from the blue loop/`SET` chips it sits beside — mirrored
  in the terminal highlighter. On Linux the GUI now installs a per-user
  freedesktop launcher (`~/.local/share/applications/paperboy.desktop` plus a
  logo copy under `~/.local/share/paperboy/`) so the **taskbar/dock shows the
  PaperBoy logo** rather than a generic icon; it is written only if absent and
  never blocks launch.

- **GUI PaperTrail chip polish: aligned dropdown labels, matched field
  backgrounds, and a distinct `REPORT` colour.** The keyword label on a chip
  that hosts a dropdown (`BASELINE`/`COMPARISON`/`REQUEST`) is now **vertically
  centred against the combo-box text** rather than floating above it. The
  editable **`AS` alias field** now paints with the same lighter fill as the
  neighbouring combo-box buttons instead of the darker sunken text-edit
  background, so a report line reads uniformly. And a report's **substituted
  values** (the reported variables and computed templates) are now drawn in the
  plain text colour, leaving the **`REPORT`** keyword its substitution colour so
  the two are no longer indistinguishable — matching the terminal highlighter,
  where reported values are plain identifiers.

- **GUI key fields now grow with the panel instead of collapsing to a sliver.**
  In every key/value table (request Headers, Params, Cookies, Options, Captures,
  the Body form/multipart fields and the environment variable editor) the
  **key** text box now reliably takes ~40% of a row's free width (the value
  fills the rest). A bare `TextEdit` clamps its width to the grid cell's
  available width, which stays tiny for a non-last column whose neighbour fills,
  so the key rendered as a ~24px sliver regardless of the intended split; the
  field is now allocated its width up front so the ~40/60 key/value split
  actually takes effect.

- **GUI report block editor: deeper nesting indent, stable selection, and
  click-to-deselect.** Statements inside a `FOR`/`PARALLEL`/`WITH` block are now
  indented further (per-level step widened) so nesting is easier to read at a
  glance. Selecting a block now **recolours it in place** without changing its
  size or position — the selection outline previously used a thicker stroke that
  expanded the chip by a pixel and nudged it and its neighbours. And **clicking
  any empty space in the block pane deselects** the current block (matching the
  usual editor gesture), so you're no longer stuck with a block selected.

- **GUI report results: a cell inspector.** Clicking any cell in a report's
  Results grid now opens a small floating window showing that cell's **full,
  unflattened value** (JSON bodies are pretty-printed one field per line),
  so a long string that's truncated in the grid can be read in full, selected,
  and copied (a **Copy full value** button copies the whole cell). Esc or the
  window's close button dismisses it. This mirrors the terminal UI's result-cell
  popup.


## [0.1.10] - 2026-08-03

### Changed

- **Creating a new report now goes through a destination-folder browser.**
  Previously, `Shift+R` in a Workspace tab (and `R` in the workspace picker)
  opened a bare "name a new report" prompt that only accepted a path relative
  to the workspace root. Both now open a folder browser instead, seeded to the
  highlighted folder (or the workspace root), so you navigate to where the
  report should land and name it there (a missing extension defaults to
  `.trail`). In a Workspace tab, `Shift+R` opens this browser no matter which
  pane has focus — so a report started while viewing the workspace always lands
  *in* the workspace. If the chosen folder lies inside an open Workspace, the
  report is created **embedded** in that workspace's tree; otherwise it opens as
  a **standalone** report tab bound to the file. Pressing `Ctrl+N` in the
  browser is an escape hatch that abandons the folder choice and opens an
  unsaved scratch report tab instead.

  When launched from within a Workspace the browser is **scoped to that
  workspace**: only folders are selectable and it can't navigate above the
  workspace root, so a report can only land inside the workspace. The
  workspace's own files (collections, environments and existing reports) are
  shown alongside the folders — non-selectable — so it's visually clear the
  picker is scoped inside the workspace. Typing a `subfolder/name` path in the
  filename field creates the subfolder on the spot. A destination that
  *resolves* outside the workspace once symlinks are followed — e.g. through a
  symlinked folder — is refused rather than silently written outside the tree.

- **Report tabs now use the same 📊 icon as reports in the Workspace tree**, so
  a report reads the same whether it's a standalone tab or a workspace row.

### Added

- **`WITH` fields can now rename intrinsics, carry statistics, and use quoted
  names.** In a `REPORT REQUEST … WITH … END` block, a field's value may be an
  intrinsic name (`HttpStatus`, `Time`, `Asserts`, `Error`, `Response`) to alias
  that intrinsic under a friendlier column — e.g. `Status: HttpStatus` — instead
  of only accepting a Hurl query. A field may append its own
  `STATISTICS(MEAN, …)` clause (identical to a `columns:` statistics clause,
  attached to the field's `alias.name` column), and a field name may be a quoted
  string so a column header can contain spaces (`"Response Time": Time`). All
  three compose: `"Response Time": Time STATISTICS(MEAN, MEDIAN)`.

- **A configure wizard for `FOR … IN FILES` loops, and a `PARALLEL` toggle on
  every loop wizard.** In the report node editor, `Enter` on a `FILES` loop now
  opens a structured form — like the `ENVS` one — to set the loop variable, pick
  the source folder (the file picker is a keystroke away, and pre-selected for a
  freshly-inserted loop), type an optional `MATCH` glob, and toggle whether the
  loop runs `PARALLEL`. The `ENVS` wizard gained the same `PARALLEL` checkbox, so
  a loop's concurrency can be set from the node editor instead of by hand.

- **JSON cell values are pretty-printed in the report cell viewer.** Drilling
  into a report-grid cell whose entire value is a single JSON document (`Enter`
  on the cell) now shows it indented, one field per line, instead of a dense
  single line. Cells that aren't whole-value JSON are shown unchanged.

- **Type-to-filter in the load browsers.** In the Open Collection / Load
  Environment / Open Report file dialogs, start typing to filter the visible
  files by name (case-insensitive substring) on top of the existing extension
  filter. Backspace trims the query and the first Esc clears it (a second Esc
  then closes the dialog); an active filter is shown beneath the list.

- **Inserting a node in the report node editor opens its configure view
  immediately.** Picking a kind from the node palette now drops you straight
  into that node's most helpful editor — the same view `Enter` opens on an
  existing node — instead of the raw line prompt: a `FOR … IN FILES`/`FOLDERS`
  loop opens the source-folder browser (choosing the folder is the whole point
  of the loop), and a `FOR … IN ENVS` loop opens the baseline/comparison/mode
  popup. Kinds without a dedicated form yet (report-var, assignment, list) still
  open the line prompt.

- **Reuse a saved baseline snapshot inside an `ENVS` comparison with
  `FILE(…)`.** A `BASELINE(…)`/`COMPARISON(…)` role argument may now be
  `FILE("path")` instead of an environment name — e.g.
  `FOR TARGET IN ENVS BASELINE(FILE("prod.baseline")), COMPARISON("staging")`.
  The named `.baseline` snapshot (the same kind exported from the results grid,
  resolved relative to `# root:`) is loaded once and stands in for a live run of
  that role, so a fixed reference can be compared against without re-running it;
  the live comparison env still runs each time. Accepted on both roles, so you
  can diff live-vs-snapshot either way, or snapshot-vs-snapshot. In the ENVS
  configure overlay, press `f` on a role to turn it into a `FILE` reference and
  cycle it through the snapshots found in the report's directory. This is the
  loop-scoped counterpart of the report-wide `# baseline:` directive.

- **Rerunning a report warns before discarding unexported results.** Running a
  report again (`r` / `F5`) when the current results haven't been saved anywhere
  since the run that produced them now asks to confirm first — the results would
  otherwise be replaced with no way to get them back. Exporting the results
  (CSV / JSON / HTML / XLSX) or saving a `.baseline` snapshot counts as saving
  them, so the next rerun goes straight through; the warning also never
  interrupts cancelling a run that's still in flight.

- **The Help window (`?` / `F1`) is now searchable.** Start typing to filter
  every tab's entries down to those whose shortcut/keyword or description
  contains what you typed (case-insensitively), keeping each match's section
  heading and dropping sections with nothing left; the active filter is echoed
  under the tab strip. The filter persists as you switch tabs (`Tab` / `←→`), so
  a search can be checked against the Shortcuts, Glossary and Reports views in
  turn; Backspace trims it, the first `Esc` clears it and a second `Esc` closes
  Help. Scrolling (`↑↓` / `PgUp` / `PgDn` / `Home` / `End`) and the grouped,
  titled sections are unchanged.

- **`Ctrl+↑` / `Ctrl+↓` page the report results cursor.** In a results grid the
  Ctrl-modified up/down arrows now move the cell cursor a whole screenful at a
  time (clamped to the grid), so a long report can be traversed quickly without
  holding an arrow key. Plain arrows still step one cell; `Ctrl+←/→` still cycle
  tabs for a standalone report.

- **The Response pane now shows the request duration.** Alongside the status
  line it reports the transfer time (e.g. `Time: 123 ms`) — the same figure a
  report surfaces as the per-request "Time" column — for the selected entry's
  last run.

- **Summary statistics for report columns with `STATISTICS(…)`.** A column can
  now request one or more summary statistics — numeric `MEAN`/`MEDIAN`/`MIN`/
  `MAX`/`SUM`/`STDDEV`, `MODE` and `COUNT` (any column), or `DISTRIBUTION` (a
  per-value count for a categorical column such as an overall verdict). Attach
  them inline in the `columns:` directive
  (`proc.Time AS "Time (ms)" STATISTICS(MEAN, MEDIAN)`) or on a `REPORT`
  statement (`REPORT Overall AS Verdict STATISTICS(DISTRIBUTION)`); the computed
  values are appended as footer rows below the data, and shown in the in-app
  grid (styled as an italic-accent footer) and in every CSV/JSON/HTML export. In
  the **xlsx** export the numeric statistic cells are written as **live
  spreadsheet formulas** (`AVERAGE`, `MEDIAN`, `SUM`, `MIN`, `MAX`, `STDEVP`,
  `MODE`, `COUNT`, `COUNTIF`) over the data range, so they recalculate if you
  edit the sheet. The `FILES`/`ENVS` loop wizards are unaffected. The Reports
  Help tab (`?`) documents the new `STATISTICS`/`HIDE`/`BASELINE(FILE(…))` forms,
  and a from-scratch guide covering every PaperTrail feature lives at
  `docs/reports/00-tutorial.md`. See `docs/reports/02-grammar.md` §8.1.

### Changed (backlog)

- **Report column titles stay pinned while scrolling.** The results grid's
  header row now stays fixed at the top of the pane as the data rows scroll
  underneath it, so you can always see which column you're reading in a long
  report. Mouse-wheel and `Ctrl+↑/↓` paging scroll the body without disturbing
  the header, and clicking the header row still starts a text selection rather
  than selecting a cell.

- **The report results footer no longer explains the arrow keys.** The
  `↑/↓/←/→ cursor` segment was dropped from the results hint line (the arrow
  keys are self-evident); the `Enter` drill-down / `v` / `x` / `B` hints remain.

- **Selected rows in the request, workspace and environment lists no longer show
  a leading `› ` caret.** The selected row is already highlighted, so the caret
  was redundant; dropping it reclaims two columns of width for the row text.

- **Exporting a report's results moved from `x` to `Ctrl+S`.** A bare `x` in a
  report view used to export the last run, but `x` deletes the selected
  environment/request one pane away in the collection view, so the shared key
  felt unsafe. Export is now `Ctrl+S` (the help window, results hint line and
  `paper_trail.md` reference are updated to match); `x` no longer does anything
  in a report view.

### Fixed

- **Arrowing up out of the request wizard's Body returns to the column you were
  editing.** Leaving the multiline Body upward used to drop onto the Form
  section's "+ Add" row, losing the table cell you came from. It now returns to
  the exact Headers/Cookies/Queries/Options or Form cell (row *and* column) that
  was last focused, falling back to the old section-step only when no table cell
  has been visited.

- **A collection that fails to parse now explains *why* instead of just "not a
  valid collection".** When a `.hurl` file can't be loaded, the status (and the
  CLI/`--batch` and report-runner messages) now name the offending line and the
  concrete reason from the parser — e.g. `line 54: parsing filename` for a
  `[Multipart]` `file,;` with an empty filename — so a single malformed line
  that makes `hurl_core` reject the whole file is easy to find. A failed Postman
  JSON import still shows the generic message (a Hurl-parse reason would be
  meaningless there).

- **PaperBoy no longer writes a `.hurl` file it can't read back.** A
  `[Multipart]`/`[Form]` file field left with no file path used to serialize to
  an invalid `file,;` line — which PaperBoy's own parser then rejected on
  reload, stranding the whole collection. Saving such a collection (locally, to
  a Workspace, when moving/copying a request between files, or when pushing to
  git) is now refused with a message naming the request and the empty field, so
  the problem is fixed before it reaches disk.

- **The load-browser filter strip now matches the theme.** The one-line
  "Filter: …" strip shown beneath the file list while type-to-filtering was
  drawn on the terminal's default background (and as a single flat accent
  colour), so it stood out from the rest of the dialog. It now fills the theme
  panel background with a dim label + accent query, like the export-format strip
  and the Help filter.

- **Backspace in the request wizard's Asserts/Captures/Reports cells no longer
  types a literal `h`.** On terminals without the keyboard-enhancement protocol
  `Backspace` arrives as `Ctrl+H`; the wizard's text cells now treat that as a
  delete (matching the multiline editor) instead of inserting an `h`.

- **The mouse wheel now scrolls a report results grid freely.** With a cell
  highlighted, the wheel used to be pinned — every frame re-centred the view on
  the selected cell, so scrolling snapped straight back. The wheel now scrolls
  the viewport directly (leaving the cursor put, even off-screen); the view only
  re-centres when keyboard navigation actually moves the cursor.

- **The report cell drill-down popup grows to fit long values.** A cell whose
  value is one long line (e.g. a big JSON body) used to open a two-line popup
  because the box was sized by logical line count, ignoring soft-wrapping. It is
  now sized to the wrapped row count (still capped at the terminal height), so
  there's far less scrolling inside the popup.

- **Numeric report columns export as real numbers in `.xlsx`.** Every cell used
  to be written as text (with a leading `'` guard), so a column like `Time`
  couldn't be summed or averaged in a spreadsheet. Columns whose every value is
  a number are now written as numbers; identifier-like values (empty, or with
  redundant leading zeros) and mixed columns stay text. CSV export is unchanged.

- **The Response pane no longer shows "Sending…" for idle requests.** While one
  request was in flight, *every* request's Response pane showed the sending
  spinner because it was driven by a single shared flag — so you couldn't look
  at another request's last response until the send finished. Sending state is
  now tracked per request: only the request that's actually in flight shows the
  spinner, and selecting any other request shows its own last response.



## [0.1.9] - 2026-08-03

### Fixed

- Mouse feedback now matches the selected-row model: first clicks select rows,
  second clicks activate Global and Workspace environments plus structured
  report nodes, and only the primary Run hint starts the selected request.


## [0.1.8] - 2026-08-01

### Added

- **Conventional mouse navigation across the TUI.** Visible tabs, menus,
  request/environment rows, report grids and node outlines, request-wizard
  fields/dropdowns, confirmation choices, browser rows, theme controls and
  scrollable panels now respond to ordinary left-click and wheel input while
  preserving the existing text selection, scrollbar dragging and keyboard
  behaviour.


## [0.1.7] - 2026-07-30

### Changed

- **The request wizard's section titles are now coloured bands.** Each section
  header (Headers, Cookies, Queries, Options, Form, Body, Asserts, Captures,
  Reports) is drawn as a full-width filled strip rather than plain text, so in
  the stacked "All" view it's obvious where one section ends and the next
  begins. The section the cursor is in gets a solid accent bar (matching the
  active section-tab styling); the others get a subtle inset band, and empty
  sections' compact `Label   (＋ Add …)` lines share the same banding, with
  their labels padded to a common width so the `(＋ Add …)` actions all line up
  in one column despite the differing label lengths.

- **The build no longer needs a system libcurl.** libcurl and OpenSSL are now
  compiled and statically linked from source (via the `curl` crate's
  `static-curl`/`static-ssl` features), so the resulting binary is
  self-contained with no runtime libcurl dependency. Building now requires a C
  compiler, `perl` and `make`; the previous hand-written pkg-config shim
  (`.cargo/config.toml` + `.curl/`) has been removed.

- **Stopping a report run now keeps the partial results.** Previously, pressing
  `r` to cancel a running report discarded all streamed rows and restored
  whatever grid was showing before the run started. Now the partial grid is
  retained: rows that finished keep their real responses, and rows that hadn't
  started yet remain as greyed skeleton placeholders. The view stays on the
  Results grid so the partial output can be inspected, saved, or exported
  immediately. Closing a running report tab also retains the partial result in
  the stashed tab (reopenable with `u`). A new status message "Run stopped —
  partial results kept" reflects the change.

- **The response's expected status is now editable in the request wizard.** A
  request's `HTTP <code>` status expectation is surfaced in the `[Asserts]`
  table as a `status == <code>` row, so it can be changed or removed like any
  other assert (previously it was only reachable through raw Hurl/JSON editing).
  Editing the row updates the expectation and typing a new `status == <code>`
  assert sets it; both round-trip back to the canonical `HTTP <code>` line.

### Added

- **Workspace tree: environments show as their own rows, `.vars` is filtered
  in, and `Ctrl+F` toggles the filter.** Environment files (`.vars`) in a
  workspace now appear in the tree with a distinct icon and open (Enter / Right)
  as a global environment — the same as File → Load → Environment — instead of
  being mis-parsed as a collection. The tree's file-type filter now includes
  `.vars` alongside `.hurl`, `.json` and `.trail`, and **Ctrl+F** toggles that
  filter directly from the tree (previously only reachable from the `w`
  picker's Tab), so folders cluttered with images or other files can be shown or
  hidden without leaving the tree. The choice is persisted per workspace.

- **The request `[Options]` section is now editable in the wizard.** A new
  **Options** section tab (between Queries and Form) lets you add, edit, disable
  and delete Hurl request options (`retry`, `insecure`, `variable: host=…`, and
  so on) as a key/value table, just like Headers or Queries. It cycles with the
  other tabs (`[`/`]`, PageUp/PageDown) and has a direct **Alt+4** jump; the
  remaining section jumps shift up by one (Form is now Alt+5 … Reports Alt+9).

- **Workspace file tree: real expand/collapse replaces the old breadcrumb.**
  The workspace tab's file list is now a proper multi-folder tree: any number of
  folders can be expanded at once, their open/closed state persists across
  restarts, and you can see files from several parts of the tree simultaneously.
  Navigation keys follow normal file-tree conventions — **Right** / **Enter**
  expands a collapsed folder (Enter on an already-open folder collapses it);
  **Left** collapses an expanded folder, or moves the cursor to the parent of a
  collapsed folder / file; **Up**/**Down** move across visible rows as usual.
  Opening a collection file or a report works exactly as before.  The old
  breadcrumb ("enter one folder at a time" + `../` row) is gone; there is no
  longer a "current folder" appended to the panel title.  The expanded-folder
  set is saved in `state.json` under a new `workspace_expanded_paths` field;
  older state files without the field load cleanly with all folders collapsed.

- **Workspace tree: expand a collection to list its requests inline.** Opening a
  collection in the workspace tree now keeps its request names listed beneath it
  until you collapse it, giving a clearer picture of the whole workspace.
  Several collections can be expanded at once, and each collection's expanded
  state persists across restarts alongside folders (same
  `workspace_expanded_paths` set). **Right**/**Enter** on a collection loads and
  expands it; **Left** or a second **Enter** collapses it. Requests of a
  collection that isn't the loaded one are shown dim by name only; highlighting
  one just previews its name, while **Enter**/**Right** loads that collection and
  jumps straight to the highlighted request. The loaded collection's name is
  drawn in the accent colour (and the others dim) so it's clear which collection
  the coloured requests belong to.

- **Dry-run preview now shows the real output grid.** Pressing `d` on a report
  opens the same column/row table the full run would produce — but with all
  HTTP-response fields blank because no request is sent. Loop bindings, variable
  assignments, `ZIP` pairings, producer structure and column headers are all
  resolved and visible, so the shape and size of the run are immediately clear
  before you commit to sending any traffic.

- **Variable-availability static analysis.** The report validation panel (and
  the dry-run overlay) now warns when a `{{VAR}}` referenced by a request may
  not be defined by the time that request runs. The check walks the flow in
  execution order, tracking variables from the environment, `FOR` loop binders,
  explicit assignments, `FOLDERS … WITH` role names, and `[Captures]` blocks of
  earlier requests. It is conservative — sources that can't be statically
  resolved (provider references, `TUPLES FROM` column names, unknown env names)
  are treated as "may define" so no false positives are emitted. Warnings are
  non-blocking and never prevent a run.

- **Drill down into any Results-grid cell with a popup.** In the Results view
  of a report, arrow keys now move a highlighted cell cursor across the grid.
  Pressing **Enter** (or clicking a cell a second time) opens a scrollable
  popup showing the column name and the full cell value — useful for long
  values that are truncated in the grid. The popup supports text selection and
  copy (matching the existing request/response panels), and **Esc** closes it.

- **`REPORT REQUEST … HIDE(a, b, …)` drops columns you don't want.** Mirroring
  `SHOW(…)`, a `HIDE(…)` clause removes the named field suffixes (intrinsics like
  `Response`/`Time`, `[Reports]` fields or `WITH` fields) from a request's report
  output. It is applied last, so it works in every case — the default column set,
  a `SHOW(…)` selection, or a `WITH`-restricted one. Naming the same field in both
  `SHOW` and `HIDE` is now a validation error, and both keywords are highlighted
  in the report source editor.

- **Keep baseline fields when comparing environments.** In a
  `FOR … IN ENVS BASELINE(…), COMPARISON(…)` comparison, a `SHOW(field, …)` clause
  after `BASELINE(…)` copies the chosen baseline fields into each candidate row as
  `baseline.<request>.<field>` — but only for requests that actually report that
  field. This lets a report show, say, both environments' `Time` side by side so
  you can spot a performance regression, not just the comparison env's timing.
  `SHOW` is only valid on `BASELINE` (it's a parse error on `COMPARISON`), and the
  new columns are selectable/renamable through the `columns:` directive like any
  other.

- **Load choosers hide files that can't be what you're opening.** The local
  "Open Collection", "Load Environment" and "Open Report" browsers now show only
  the matching file types (`.hurl`/`.json`, `.vars`/`.env*`, `.trail`) plus
  folders to navigate — the same sets the git picker already uses — so loading
  from a busy directory isn't buried under unrelated files. Press `Tab` to toggle
  the filter off (show everything) and on again for an oddly-named file.

- **Workspace picker shows report files with an icon and updated filter label.**
  Report files (`.trail`) now display with a report icon (📊) in the workspace
  quick-browse popup (opened with `w`), so they stand out from plain collection
  files. The popup's filter label is also updated to show
  "Filter: .hurl/.json/.trail" instead of just ".hurl/.json".

- **Pick a `FOR … IN ENVS` loop's environments from the loaded ones.** In the
  report node editor, pressing **Enter** on a `FOR … IN ENVS` node now opens a
  small configure form instead of the raw line editor: choose the loop
  variable, switch between **Iterate** (`ENVS "a", "b"`) and **Compare**
  (`ENVS BASELINE(…), COMPARISON(…)`) mode, and pick each environment by cycling
  through the environments you've actually loaded (`←/→`) rather than typing
  their names. `b` marks the baseline, `n` adds an environment and `x` removes
  one — mirroring how the request node already cycles request names.

- **Revert a request or an environment to its last saved version.** Press
  **Ctrl+R** in the Requests list to discard a request's in-memory edits and
  reload it from the collection's file on disk, or **Ctrl+R** in the environment
  entries popup to drop every unsaved change to that environment (edited values
  go back to their saved value; hand-added variables are removed). Both actions
  ask for confirmation first (there is no undo) and are a no-op with an
  explanatory status when there's nothing to revert — a scratch collection/env
  with no file, an unedited request, or an environment with no unsaved changes.

- **`REPORT <var> AS <name>` renames a variable's column inline.** Alongside
  `REPORT (VAR)` (which uses the variable's own name as the header) you can now
  write `REPORT FILE AS "Pretty name"` to project a single variable under a
  chosen column heading, without a separate `# columns:` directive. The pretty
  name follows the usual quoting rules (quote it when it contains spaces or
  punctuation); a bare word needs no quotes. Round-trips through the raw editor
  and the structured node editor.

- **`paperboy -r report` can resolve its collection and environment from the
  report itself.** The headless report runner no longer requires `-c`: when it
  is omitted, the report's own `# collection:` header is used, resolved relative
  to the report's folder (so a workspace report "just runs"). Likewise, with no
  `-e`, the report's `# environment:` header supplies the base variables.
  Explicit `-c`/`-e` flags still override the headers; a report with neither a
  flag nor a `# collection:` header fails with a clear error.

- **Postman import now recovers `[Captures]` from test scripts.** A request's
  Postman `test` script often stores a value out of the response with
  `pm.environment.set("token", jsonData['token'])` (or `.collectionVariables`/
  `.globals`/`.variables`); the importer now scans those calls and emits the
  equivalent `[Captures]` line (`token: jsonpath "$.token"`), so captured
  variables survive the import instead of being dropped. Simple accessor chains
  (`json['a']['b']`, `json.a.b`, array indices) are mapped; anything more exotic
  is skipped rather than guessed.

- **Multiple `-e/--env` environments on the CLI report runner.** `-e` is now
  repeatable, so a headless report that compares environments —
  `FOR TARGET IN ENVS BASELINE("prod"), COMPARISON("staging")` — can be run with
  `paperboy -c coll.hurl -e prod.vars -e staging.vars -r report.trail`. Each
  file is loaded and made selectable by its file stem (the name an `ENVS` clause
  references); the first `-e` also serves as the base variable layer for
  requests outside any `ENVS` loop. Passing two files that share a stem is a
  fatal error (an `ENVS` clause could not tell them apart). A single `-e` behaves
  exactly as before; a plain collection run (`-c` without `-r`) still uses only
  the first environment and warns if more are given.

- **Live per-row status icons in the streaming results grid.** While a report
  runs, each row now shows a status marker in a leading column: `·` (dim) for a
  row still scheduled, `…` for a row whose requests are in flight, and `✓`
  (green) once its result lands — reusing the same glyphs as the collection
  view's Run-All markers. Under a `PARALLEL` loop several rows show `…` at once,
  so the grid makes it obvious at a glance what has finished, what is running,
  and what is still queued.

- **Create a new report directly in a workspace.** In the workspace file
  picker, press **R** to name and create a brand-new `.trail` inside the
  workspace (subfolders allowed; a missing extension defaults to `.trail`).
  The file is written straight away, appears in the workspace tree next to its
  collections, and opens as a workspace-pinned report ready to bind to a
  collection and edit — mirroring the **n** new-collection action.

- **Load and save `.trail` files to a git remote.** Reports now use the same
  git flow as collections and environments: **File → Load → Report → Git** pulls
  a `.trail` straight from a repo (no local clone — only that file is fetched),
  and **File → Save → Report → To Git…** pushes the report's source back,
  repinning its origin so the next save appends to the same branch. This lets a
  team keep a report versioned alongside the collection it drives.

- **Reports warn up front when a `# baseline:` snapshot is missing.** If a
  report references a saved `.baseline` snapshot that isn't on disk, the report
  view (and the CLI) now flag it as a warning while you edit — instead of only
  finding out mid-run that there's nothing to compare against.

- **Reports export to JSON, HTML and Excel, not just CSV.** A report's results
  can now be written in four formats, chosen by the output file's extension (or a
  `# output:` header): **CSV**, **JSON** (a `{ columns, rows }` document),
  **HTML** (a self-contained, styled page you can just double-click open in a
  browser — ideal for handing a run to someone with no spreadsheet program), and
  **`.xlsx`** (a real Excel workbook). The HTML and xlsx outputs colour-code
  recognisable status/result cells (green = pass/`OK`, red = error, amber =
  changed) so a large run is easy to scan, exactly like the hand-made reports
  this feature replaces. In the report view, `x` (export) picks the format from
  the filename you type; on the command line, `-o out.xlsx` (or `-o out.html` /
  `-o out.json`) does the same, and omitting `-o` uses the report's `# output:`
  format. (The `.xlsx` writer is pure Rust — no external tools required.)

- **Turn a request into a reported one (or back) from the node editor.** The
  report node editor's per-node configure form now has a **Report** checkbox:
  tick it to promote a plain `REQUEST` into a `REPORT REQUEST` (which reveals
  the response-format, alias and field options), or un-tick it to drop reporting
  again — no need to retype the line. The request name is now chosen inline on
  the form too (Space/←→ cycle through the bound collection's requests). This
  answers "how do I add REPORT to a line in the node editor?" without leaving
  the structured view.

- **Open a report in place inside its workspace tab.** A `.trail` in a Workspace
  tab's file tree now shows *in that same tab's right pane* — the tree stays on
  the left driving navigation, exactly as it does for collections and requests,
  so a workspace no longer splits into a separate report tab. Selection follows
  the tree highlight: moving the cursor onto a report row shows it embedded (no
  `Enter` needed, just like landing on a request row shows that request), and
  moving off it returns the pane to the request/response view — the report is
  retained in the background with its edits intact, so highlighting it again
  re-shows it instantly. `Enter` on a report row opens its node editor (the
  report equivalent of a request's edit wizard) and moves focus into the body;
  `Tab` moves focus between the tree and the report body. The tree keeps focus
  and its highlighted row throughout, so selecting a report no longer jerks the
  cursor back to the top, and every report action (edit, node editor, run,
  results grid, dry-run, bind, columns, export, undo, save/revert) works
  unchanged on the embedded report. The report a workspace tab is showing is
  saved with the session and restored in place on the tree — as is a
  highlighted-away report that still has unsaved edits, so moving off a dirty
  report and quitting no longer loses those edits. Standalone reports
  (File → Load Report, with no workspace) are unchanged — they still open as
  their own full-screen tab.

- **Run reports from the command line.** A report can now be run headlessly
  without opening the TUI: `paperboy -c collection.hurl -e env.vars -r
  report.trail` runs the flow and writes its table, then exits — ideal for
  scripting, CI, or a scheduled nightly run. `--dry-run` expands the report and
  prints the projected table without sending a single request (handy before a
  big run), and `-o` chooses where the output goes: `-o -` streams clean CSV to
  stdout for piping (all human/progress text is diverted to stderr), `-o
  out.csv` writes a named file, and omitting it derives the filename from the
  report's `# output:`/`# name:` headers next to the report file — honouring the
  `{time}` token so repeated runs don't overwrite each other. Live runs print a
  `done/total` progress counter as rows complete. Validation errors block a live
  run (as in the TUI) but a `--dry-run` still previews; `-r` requires `-c`.
- **Report results stream in live, row by row.** Running a report no longer
  waits for the whole run to finish before showing anything: the results grid
  appears immediately as a greyed-out skeleton of every projected row (in
  canonical order, so you see the run's shape and size up front), then each row
  lights up and fills with its response as that iteration completes, with a
  running `done/total` progress count in the status bar. Ideal for the big runs
  (500–1000 documents) — you get a real sense of progress instead of a frozen
  wait, and can watch which rows are done and which are still pending. Rows
  arriving out of order (under `PARALLEL`) still land in the right slot, and the
  final comparison/`Result` verdict is folded in once the run finishes. Cancel
  (a second `r`) still discards the partial run and restores the prior grid.
- **Timestamp your report output with `{time}`.** Put `{time}` anywhere in a
  report's `# name:` (e.g. `# name: staging_{time}`) and every file the run
  writes — the CSV export, a saved `.baseline` — is stamped with the local time
  it was produced (`staging_2026-07-26-204500.csv`, `YYYY-MM-DD-HHMMSS`), so
  running the same report repeatedly leaves a trail of files instead of
  overwriting one. The token expands only when a file is written (the source and
  the tab name keep the literal `{time}`), and a name with a token drives the
  export filename even for a saved report — landing next to it.
- **Report dry-run preview marks soft-wrapped lines.** Long binding/error lines
  in the dry-run overlay (`d`) now show the same dim `↵` end-of-line marker the
  Request/Response panels use, so a wrapped sample reads unambiguously as one
  logical line instead of several — much easier to scan.
- **Undo in the structured node editor (Ctrl+Z).** The node editor now keeps a
  per-report undo stack: every structural edit (insert, replace/edit, delete,
  move, folder pick, and the REPORT REQUEST detail form) snapshots the flow
  first, so **Ctrl+Z** takes back an accidental change — restoring both the
  source and the node selection — and can be pressed repeatedly to step back
  through the session's edits. It mirrors the source editor's Ctrl+Z, and a
  brief status confirms each undo (or notes when there's nothing left to undo).

- **PaperTrail reports — structured node editor.** Press **`n`** in a report to
  switch the flow between the source text and a new keyboard-driven *node*
  editor: the flow is shown as a navigable outline (a "Begin" root, one row per
  statement, `FOR …` loops with their nested body and an `END` row) that you
  build by inserting, removing and moving whole nodes instead of typing text.
  **`a`** (or Insert) opens an insert palette of node kinds; choosing `REQUEST`
  / `REPORT REQUEST` opens a request picker prepopulated from the bound
  collection's request titles, so names are never mistyped (rows are coloured
  green when the name resolves, amber when it doesn't). **`e`**/Enter edits the
  selected node (request nodes reopen the picker; other nodes open an
  "edit as line" prompt), **`f`** opens a **folder browser** to choose a
  `FOR … IN FILES/FOLDERS` loop's source directory (no path typing) or, on a
  `REPORT REQUEST` node, a **detail form** — cycle its response format
  (`RESPONSE RAW/PRETTY`), type an `AS` alias, and tick which of the fields it
  can emit (its intrinsics, `[Reports]` fields and any `WITH` fields) are shown
  (`SHOW(…)`), so a noisy field (e.g. a base64 `Response`) can be dropped
  without editing text (leaving everything ticked emits them all). **Del**/Backspace
  removes the node, and **Shift+↑/↓** (or `K`/`J`) moves it among
  its siblings. Both editors are views over the same
  flow AST — every structural edit re-serializes back to the source text — so
  you can freely switch between them, and the logic is front-end agnostic for a
  future GUI. `?` Help and the Reports page document the node keys.
- **PaperTrail reports — new Reports view (work in progress).** A report is a
  new kind of tab, opened with **Shift+R**, that lives alongside the collection
  tabs but takes the whole body (no list / environment / response panels, so it
  fits small screens). Each report holds a PaperTrail flow (`.trail` source)
  that will drive a bound collection against ranges of files/environments to
  produce a tabular report. This first slice adds the tab itself: a view of the
  flow source with its live validation (bound-collection status, parse errors,
  and per-statement diagnostics). The source is edited **inline** — press
  **`e`**/Enter to give the source panel edit focus and type directly into it
  (edits apply live; Esc returns to navigation mode where single letters are
  shortcuts again), mirroring the request wizard's text cells. Report tabs are
  persisted (source text is snapshotted so an unsaved scratch report survives a
  restart), and the Help (**`?`**) overlay gains a **Reports** tab explaining
  what a report is, the report shortcuts, and the flow language. Running a
  report, CSV export, and binding a collection follow in later updates.
- **Syntax highlighting in the report source.** The PaperTrail source now
  highlights as you read and edit it: keywords (REQUEST, REPORT, FOR, END, …)
  are drawn in the theme accent, `{{var}}` substitutions reuse the app's
  substitution colour, `#` comment lines are dimmed, and the exact line the
  parser rejects is recoloured and underlined so a malformed flow is obvious at
  a glance. The read-only source and validation panels are now scrollable
  `MultiSelectPanel`s (with a scrollbar) for a consistent feel with the rest of
  the app — scroll the source with the arrow keys (Home/End jump to the
  top/bottom) when it isn't in edit focus.
- **Report source editor: word-wise cursor movement and name completion.**
  While editing a flow, **Ctrl+←/→** now moves the cursor one word at a time
  (instead of jumping to the line ends), and typing a `REQUEST` (or `REPORT
  REQUEST`) name — or an environment name on a `FOR … IN ENVS` clause — shows a
  dim inline suggestion of a matching name that **→** or **Tab** fills in, so
  names stay correct and discoverable even though the report view can't show the
  collection or environment lists. Completion is quote-aware: a matching name
  that contains spaces is auto-quoted on accept (typing `Up` completes to
  `"Upload document"`), completion keeps matching even after you type one of the
  name's spaces, and completing inside an already-opened `"` fills the rest of
  the name and appends the closing quote — so an accepted completion always
  parses.
- **Run a report and export its results to CSV.** A bound report can now be
  **run** (**`r`**/F5): PaperBoy drives the flow against its bound collection and
  shows the produced rows in a results **grid** (columns follow the flow's
  `columns:` directive, else the reported fields in first-seen order). **Tab**
  (or **`v`**) flips between the flow source and the grid, and **`x`** exports the
  last run to a CSV file — chosen through the regular **file picker** (browse to
  a folder and confirm the name) rather than being dropped into the app's
  working directory — as RFC 4180, so multi-line response bodies are preserved.
  A report that isn't ready to run — unbound, unparseable, or with validation
  errors — says why in the status bar instead of running. The run happens on a
  **background thread** so the UI stays responsive; a `⏳ Running…` indicator
  shows in the binding panel and pressing **`r`** again **cancels** the in-flight
  run (an already-issued request finishes, but no further ones start).
- **Dry-run preview (`d`).** Before firing any requests, press **`d`** in the
  Reports view to expand the flow with a no-op runner and preview the result: the
  projected **row count**, a sample of the first iterations' resolved variable
  bindings (e.g. `FILE=…, PREFIX=…`), and any producer/request-resolution
  problems (empty globs, `ZIP` length mismatches, unresolved request names). This
  catches Cartesian-product blow-ups and mis-wired loops without sending a single
  HTTP request. The overlay scrolls with the arrow keys and closes with Esc.
- **`# environment:` report header.** A report can now name a single, already
  loaded environment to run against — `# environment: staging` — used as the
  run's base variable layer for a plain, no-comparison run. It makes a report
  self-contained and reproducible (the named env is used regardless of which
  environment is active or pinned in the app); when omitted, the run falls back
  to the app's active plus the bound collection's pinned environment as before.
  Naming an environment that isn't loaded is a validation error (mirroring
  `ENVS`), and the report's binding panel shows the chosen environment. Multi
  environment comparison still uses a `FOR … IN ENVS` loop.
- **Environment comparison — the `Result` column.** A report that loops over
  environments with roles — `FOR TARGET IN ENVS BASELINE("prod"),
  COMPARISON("staging")` — now collapses each document's baseline and candidate
  runs into a single output row (the row key excludes the environment axis, so
  the two align) and adds a reserved **`Result`** column describing the diff.
  The candidate's values are shown; `Result` reads `OK` when every reported
  field matches the baseline, or a `field: baseline→candidate` summary of each
  field that changed (falling back to the whole `Response` for a request that
  declares no `[Reports]`/`WITH` fields). Multiple comparisons are grouped per
  document, and an unmatched row still appears (`no baseline` / `no candidate`).
  `Result` is shown by default and can be renamed/reordered like any column via
  `# columns:` (e.g. `# columns: FILE as Name, Result, proc.status as Status`).
- **Compare against a saved run — `.baseline` snapshots (`# baseline:`).** The
  `Result` column now has a second source: instead of comparing two environments
  in one run, a report can compare *this* run against a **saved snapshot of an
  earlier accepted run** — the "did this release change anything?" workflow.
  After a run, press **Shift+B** in the results view to save the run as a
  `.baseline` JSON file (via the same folder picker as CSV export, seeded with
  `<report>.baseline`). Add a **`# baseline: <path>`** header directive (the path
  resolves like producer paths — relative to `# root:`/the report's folder) and
  every subsequent run diffs its reported fields against the snapshot to fill the
  same `Result` column (`OK`, a `field: was→now` summary, `no baseline`, or `no
  candidate`), reusing the environment-comparison engine so the two read
  identically. A live `ENVS BASELINE/COMPARISON` clause takes precedence; the
  directive is flagged as ignored when both are present, and a missing/invalid
  snapshot is a non-fatal run error (rows are still produced).
- **Chain loop sources end-to-end — `CONCAT(...)`.** A new producer,
  `CONCAT(a, b, …)`, appends the items of each input into one longer stream, so
  a single `FOR` body can run the same requests over documents gathered from
  several unrelated folders without duplicating the loop —
  `FOR DOC IN CONCAT(FILES "batch-jan", FILES "batch-feb", FILES "rescans")`.
  Unlike `ZIP` (which pairs positionally and needs equal lengths), `CONCAT`
  inputs may be different lengths and an empty input contributes nothing; every
  input must share the same arity (mixing e.g. a `FILES` with a `ZIP(...)` is a
  validation error). `CONCAT` composes with the other producers and can be
  named with `LIST`.
- **Choose which response fields a request contributes — `SHOW(...)`.** A
  `REPORT REQUEST` can now be followed by `SHOW(field, field, …)` to emit only
  the listed fields (in that order) instead of every intrinsic and `[Reports]`
  field. This is the lever for keeping a heavy body — a base64 image, say — out
  of the report: `REPORT REQUEST process AS proc SHOW(status, score)` drops the
  whole-body `proc.Response` column entirely while keeping the small extracted
  fields. Listing a field the request can't produce is a validation warning.
- **Column picker overlay (`c`).** In the Reports view, `c` opens an interactive
  checklist of every column the last run produced (plus the flow's loop/assign
  variables). Space toggles a column in or out, Shift+↑/↓ reorders, and Enter
  writes the selection back to the flow's `# columns:` directive — so a
  non-programmer can shape the output without editing the directive by hand.
  (Run the report once first, so its available columns are known.)
- **Reports view editing and results refinements.** A batch of usability
  improvements to the Reports view: the results grid, source and validation
  panels all support **mouse selection, copy** (drag to select, **`y`** copies
  the selection or the whole panel) and show the **line-wrap** indicator, like
  the response view. Syntax highlighting now also colours the `# collection:`
  and `# environment:` header references and `FOR … IN ENVS` names by whether
  they currently resolve (loaded/found vs missing). In the source editor,
  pressing **Enter** keeps the current line's indentation — and adds one level
  after a `FOR` — while typing `END` snaps the line back to its matching `FOR`'s
  indent, so nested blocks stay aligned without manual spacing. The binding
  panel now names the **base directory** that relative `FILES`/`FOLDERS` paths
  resolve against (the report's own folder once saved, else the working
  directory, flagged as a fallback). Plain **←/→** arrows on the tab bar now move
  across report tabs too (previously only Ctrl+←/→ and `[`/`]` did).
- **Request names are highlighted in report scripts.** The name on a `REQUEST`
  (or `REPORT REQUEST`) line now lights up green when it resolves to a request
  in the bound collection and amber when it doesn't — mirroring how `# collection:`,
  `# environment:` and `ENVS` names are coloured — so a mistyped or unbound
  request name is obvious at a glance. Both bare (`REQUEST Oauth`) and quoted
  (`REPORT REQUEST "Upload document"`) names are coloured, and keyword-looking
  words inside a quoted name (e.g. a name containing `for`) are still left alone.
- **Undo and word-delete in every text editor (Ctrl+Z / Ctrl+Backspace).** All
  of PaperBoy's text fields and multi-line editors — the request wizard cells,
  the report source editor, git/save prompts, and so on — gain **Ctrl+Z** to
  undo (and **Ctrl+Shift+Z** to redo) and **Ctrl+Backspace** to delete the
  previous word. A run of typing collapses into a single undo step, and
  Ctrl+Backspace removes a whole `"…"` quoted token in one go, so a quoted
  request name deletes as a unit. (Implemented in the shared `tui-line-editor`
  crate, so it applies everywhere consistently.)
- **Report view: Tab cycles focus across the editor, results and tab bar.**
  In the report view, **Tab** now rotates focus **editor → results grid → tab
  list → editor** (Shift+Tab reverses it; the results stop is skipped until the
  report has been run), so the tab bar is reachable from the keyboard without
  leaving the report. The focused area is highlighted (and the unfocused body
  dimmed). The plain **`v`** key still simply flips between the source and the
  results grid.
- **Load and save reports through the File menu, and re-point them with `b`.**
  A report is now a first-class file: **File ▸ Load ▸ Report** opens a `.trail`
  flow into a new tab, and **File ▸ Save ▸ Report** writes the active report back
  to its file (**Save As** opens a folder chooser seeded with `<name>.trail`).
  The Reports view also gains a **`b`** (bind) action that lists the open
  collections and re-points the report's `# collection:` header at the chosen
  one — preferring a path relative to the report file (so a report and its
  collection committed together stay linked), then an absolute path, then the
  collection's name for an unsaved scratch collection. Saving to a git remote
  follows in a later update.
- **Author a request's `[Reports]` fields in the request editor.** The New/Edit
  Request wizard gains a **Reports** section (a tab beside Asserts and Captures,
  reachable with **Alt+8**, PageDown, or Tab). Each row is a `name: <hurl query>`
  pair — authored exactly like a Capture — that names a value to pull from the
  response into a generated report (e.g. `status: jsonpath "$.status"`). The
  section round-trips through collection save/load (stored as a spec-safe
  `# [Reports]` comment block), and a request with no report fields contributes
  its whole response to a report instead.

- **Export format picker in the report export dialog.** Exporting a report's
  last run (**x**) now shows a `CSV / JSON / HTML / XLSX` strip above the
  filename, with the active format highlighted; **↑/↓** (while the filename
  field is focused) cycles it, rewriting the filename's extension. The format
  has always been chosen by that extension — so typing `.json` still works — but
  the picker makes it discoverable, and the dialog is no longer mislabelled
  "Export Report CSV" (its `x export` hint was likewise misleading).

- **Resize the workspace tree from the report view.** `<` and `>` now widen and
  narrow the pinned workspace column while viewing a report, the same as in the
  collection view.

- **Pencil marker on environments with unsaved edits.** The Global Environments
  panel now shows a `✎` in a column to the *left* of any environment name that
  has added or modified variables — matching the Requests list's modified/added
  marker placement (and the same glyph already used per-variable in the entries
  popup) — so unsaved changes are visible without opening the environment.

### Changed

- **Report binding and validation panels moved to the bottom.** In the report
  editor view, the collection binding info and validation diagnostics now appear
  at the bottom of the panel (below the source editor) instead of at the top.
  This keeps the layout stable when scrolling past different reports in a
  workspace — the sections that change height per report no longer cause jarring
  layout shifts above them.

- **`REPORT REQUEST` column selection now uses a union model.**  The emitted
  columns are the union of (a) the request's `[Reports]` fields, (b) any `WITH`
  fields, and (c) any fields explicitly named in `SHOW(…)`.  Intrinsics
  (`HttpStatus`, `Time`, `Asserts`, `Error`, `Response`) are included by default
  only for a *bare* request that has no `[Reports]` and no `WITH` fields; once
  any declared field exists, intrinsics are suppressed unless `SHOW` names them.
  `SHOW(…)` is now **additive** rather than a whitelist — it force-includes the
  named fields (its practical purpose is bringing a specific intrinsic back on a
  request that has declared fields); naming a field that is already in the set is
  harmless, and naming a non-existent field is silently ignored.  `[Reports]`
  and `WITH` fields are always emitted unless removed by `HIDE`.  This removes
  the previous asymmetry where a `[Reports]`-only request kept its intrinsics
  while a `WITH`-only request suppressed them — both now behave consistently.

- **Environment-comparison `Result` cells are now readable, structured JSON.**
  The old run-on `field: a→b; …` summary is replaced by a compact single-line JSON
  object keyed by environment name — the baseline carries a `(baseline)` suffix —
  listing only the fields that differ. Values that are themselves JSON are embedded
  structurally rather than escaped, so a differing breakdown reads as nested JSON
  instead of a wall of backslashes, and the cell can be parsed by JSON-aware tools.

- **The report grid highlights the request that's currently running.** While a
  report streams, the running row is drawn in the theme's `pending` colour and
  bold so it stands out at a glance; queued rows stay dimmed and finished rows
  return to normal. (Change the `pending` colour in your theme if you'd rather it
  read differently.)

  tab.** Selecting a `.trail` from a workspace tab's tree used to spawn a
  *separate* report tab (so one workspace could sit in the strip twice). It now
  replaces that same tab's right pane — the request editor + response give way
  to the report body while the pinned workspace tree stays on the left — exactly
  as opening a collection/request from a workspace never spawns a new tab.
  Opening a collection/request from within the embedded report returns the right
  pane to the request/response view (the report is kept, so re-selecting it
  restores its edits/results); the tree keeps its highlight on the report you
  opened instead of jumping back to the top; and the workspace tab's Save menu
  now offers Report alongside Request/Collection/Workspace. Which report is
  embedded is remembered across a restart, reopening pinned to its tree.
  Standalone reports (File → Load Report with no workspace) still open as their
  own tab, unchanged.

- **The File → Save submenu now only lists what you can actually save.** The
  Save menu was a fixed list of all six kinds (Request, Collection, Environment,
  Workspace, Report, Response) regardless of context; it now shows just the ones
  that apply. A collection tab offers Request and Collection (plus Workspace when
  it's workspace-backed); a report tab offers Report; Environment appears when an
  environment is loaded, and Response when there's a response to write. This
  removes the confusing (and previously no-op) cases such as "Save Request" or
  "Save Collection" while a report tab is active.

- **Report files now use the `.trail` extension (was `.report`).** A PaperTrail
  file describes *how to build* a report, not the report output itself, so the
  extension now matches the language (`.trail`) to make that distinction clear.
  This is a **breaking change**: existing `.report` files are no longer
  recognised anywhere (workspace trees, the git and local file pickers, the CLI
  `-r` runner) and must be renamed to `.trail` by hand. New reports are created
  and saved as `.trail`; the `# collection:`/`# environment:` headers inside a
  report are unaffected.

- **Enter opens the report node editor; `e` edits the raw source.** Pressing
  **Enter** in a report now opens the structured node editor — mirroring how
  Enter opens the request wizard on a collection — while **`e`** is the
  dedicated raw source-text editor. On a report whose source doesn't parse there
  is no node outline to show, so Enter falls back to the raw editor (the one that
  can fix the source). **Esc** backs out of the node view to the source view.
  The `n` key, which used to toggle source/nodes, is now unbound — reserved for a
  future "new request" binding.

- **Tab in a report only swaps focus with the workspace tree now; `v` swaps
  source and output.** Pressing **Tab** in a workspace report toggles focus
  between the report body and the pinned file tree — it never jumps onto the
  results grid (an easy mis-hit) and never stops on the tab bar. In a standalone
  report (no tree) Tab is inert. To flip the body between the editor and the run
  output, use **`v`** (advertised in the panel hint once a run exists). Switch
  tabs with `[`/`]`, PageUp/PageDown, or Ctrl/plain arrows.

- **Report source autocomplete is now case-insensitive and fixes casing.**
  Typing a request or environment name fragment matches regardless of case
  (typing `r` offers `Report value`), and accepting the completion rewrites the
  fragment with the name's canonical spelling — so a lowercased `r` becomes `R`
  rather than leaving `report value`.

- **The report source editor remembers your last cursor position.** Leaving edit
  mode (Esc) and returning (`e`) — or flipping to the node view and back — now
  restores the caret where it was instead of jumping to the end of the buffer
  (clamped to the current text if the source changed meanwhile).

- **Simpler, consistent keys in the report node editor.** `f` now always opens
  the **File** menu (as it does everywhere else) instead of doing double duty as
  a per-node "detail" key. Configuring a node — a request's options, a loop's
  folder, or an assignment's text — is now on **Enter** (a single "configure
  this node" form whose shape follows the node kind), and `e` remains the raw
  "edit the source line" escape hatch. The request form's long shortcut hint
  moved off the title onto a footer, so a long request name no longer truncates
  it.

- **Tab in the report source editor indents.** While editing a report's source,
  **Tab** now inserts four spaces (one indent level) instead of doing nothing —
  unless a request/environment name completion is pending, in which case it
  still accepts the completion. **Backspace** in a line's leading whitespace
  deletes back to the previous four-space stop (so one press clears a whole
  indent level), and both Tab and Backspace snap a bare `END` back to its
  opener's indent, matching the existing space-key behaviour.

- **Clearer "matched baseline" comparison result.** A comparison row that agrees
  with its baseline on every field now reads **Comparison matched baseline** in
  the `Result` column instead of a terse `OK`, so an exported CSV/JSON is
  self-explanatory.

### Fixed

- **Prompt dialogs no longer clip their title.** A single-line prompt used a
  fixed-width box, so a long title — most visibly the workspace **New report
  (path relative to workspace)** prompt, and longer still in French/Danish —
  ran past the panel border and lost its trailing `Esc cancel` (and the box's
  own right edge). The box now widens to fit its title (clamped to the terminal
  width).

- **The request wizard's combined "All" view no longer hides populated
  sections when several are stacked.** With nine sections (Headers, Cookies,
  Queries, Options, Form, Body, Asserts, Captures, Reports) the fixed layout
  could overflow the dialog and let the ratatui solver compress the tallest
  table — most visibly the Headers table, which on smaller terminals collapsed
  to *zero* visible rows (so a request loaded from a `.hurl` file appeared to
  have no headers even though they were parsed correctly). The All view now
  (1) collapses each **empty** section to a single compact `Label   (＋ Add …)`
  line — dropping its unused `Key / Value / Description` column-title row so the
  populated sections get the space — and (2) **scrolls the whole stack** (whole
  sections at a time, keeping the focused section on screen, with a scrollbar in
  the reclaimed rightmost column) whenever the naturally-sized sections are
  still collectively taller than the dialog body. The stale hint text that read
  "Alt+1-6 jump" is corrected to "Alt+1-9" to match the nine section jumps.
  Two follow-up glitches in that view are also fixed: the per-section scrollbar
  no longer extends past the last data row into the pinned "＋ Add …" line (it
  now covers only the scrollable data region), and pressing **Up** to leave a
  section now stops on the "＋ Add …" line of the populated section above it
  (instead of jumping straight into that section's last data row).

- **A failed assertion no longer hides the response.** When a request's
  `HTTP <status>` expectation or an `[Asserts]` check failed, the Response panel
  replaced the whole response with the error text. It now keeps showing the full
  response — status line, assertions, and body — with the failing check(s)
  marked with a cross in the error colour and the `[Asserts]` badge counting the
  failures, so the response you were inspecting stays visible. A runner error
  that isn't already spelled out by a failing assertion (for example a failed
  `[Captures]`) is surfaced as one error-coloured line above the body. A
  transport failure that returned no response at all still shows the error on
  its own, as before.

- **Headers separated from the request line by a blank line are no longer
  dropped on load.** Hurl permits blank lines — and prose comment lines —
  between a request's method/URL line and its header block, and between header
  rows (likewise for the `[QueryStringParams]`, `[Cookies]`, `[Form]` and
  `[Multipart]` sections). PaperBoy's source-scan treated the first such line as
  "end of block", so a `.hurl` file whose request looked like `POST …` / blank
  line / headers loaded with every header silently gone. The scan now matches
  `hurl_core`: it skips leading and interior blank/comment lines within a block,
  bounding each block by the next structural anchor (the body, the following
  section, or the response's `HTTP` line) so trailing and fully commented-out
  (disabled) rows are still recovered. When a request has no such anchor below
  its headers (no body, section or response), the scan stops at the blank line
  separating it from the next request, so one entry can never absorb the
  following entry's title/banner as a stray header.

- **Prose comments in `.hurl` files are no longer silently discarded on load.**
  Free-standing comment lines (banners, section notes, anything that isn't a
  request title, a disabled `# key: value` row, or the `# [Reports]` block) used
  to vanish the first time PaperBoy parsed a collection, so saving the file back
  or opening it in the raw editor lost them. They now round-trip: each comment
  is anchored to the nearest structural block (the header block, body,
  `[Cookies]`/`[Query]`/`[Form]` section, the response, `[Asserts]`,
  `[Captures]`, a file-leading banner, or the end of the entry) and re-emitted
  in that position. This matters for the `[Reports]` feature, which works by
  injecting comments into the `.hurl` file, and for the raw editor, which now
  shows the comments it did before.

- **Request `[Options]`, expected response headers/body, and the response HTTP
  version are no longer silently dropped on load.** `hurl_core` parses all four,
  but PaperBoy's request model discarded them, so saving a collection back (or
  opening a request in the raw editor) erased any `[Options]` section, expected
  response header rows, expected response body, and a specific `HTTP/x.y`
  version (it was normalised away to a bare `HTTP`). They now round-trip through
  the model and serializer unchanged — including disabled (`#`-prefixed)
  `[Options]` rows — and the execution-affecting `[Options]` and the real
  response header/body assertions are carried into the run instead of being lost.

- **Copying no longer makes the clipboard helper flicker in the app bar.** On
  Wayland/X11 the background `wl-copy`/`xclip` helper PaperBoy forks to own the
  selection is now placed in its own session (via `setsid()` in the child before
  `exec`), so the desktop environment no longer briefly lists it as a running
  application — the Ubuntu app bar no longer expands and contracts on every copy.
  (Requires `tui-panel-select` 0.1.5.)

- **"Save Request" no longer crashes when a report tab is active.** The File ▸
  Save ▸ Request action indexed the active tab straight into the collections
  list, but a report tab's index points past it — so invoking it while a report
  was focused panicked with an out-of-bounds error. It's now a guarded no-op
  (a "no request" status) in that context. (A future change will hide the option
  entirely when it doesn't apply.)

- **"Save Environment As" remembers where environments live.** A never-saved
  environment's "Save As" prompt used to offer only a bare `name.vars` filename,
  dropping the file in the process working directory; it now seeds the prompt
  inside the last folder an environment was loaded from or saved to. Saving an
  environment also records its folder for next time.

- **A cancelled report run can be restarted immediately.** Pressing `r` while a
  report was running cancelled it, but the run stayed marked "running" until the
  background worker finished winding down (which, mid-`PARALLEL` batch, could
  take a while), so the next `r` was read as *another* cancel instead of a fresh
  start. Cancelling now retires the run at once — the running marker clears, the
  partial grid rolls back to whatever was showing before, and the very next `r`
  starts a new run. The detached worker keeps winding down in the background;
  its late results are ignored. (In-flight requests already dispatched still
  finish — aborting a request mid-flight isn't possible — but no *new* requests
  fire once cancelled.)

- **A workspace report now reopens focused on its pinned tree.** Reopening the
  app restored a workspace *collection* with focus on its file tree but a
  workspace *report* with focus on the editor — an inconsistency for the same
  workspace. A workspace report now resumes on its pinned tree, matching a
  collection (a standalone report, which has no tree, still resumes on the
  editor).

- **Blank lines in a report source no longer break selection and highlighting.**
  The read-only source view dropped blank separator lines from what it drew
  while still counting them in its selection/scroll geometry, so a mouse
  selection or the highlighted parse-error line landed one row off for every
  blank above it. The source panel now renders one row per line (blanks
  included), keeping the view exactly aligned with selection and highlighting.

- **The report body border now dims when the workspace tree has focus.** In a
  workspace report the source/nodes/results panel's border stayed lit even when
  focus was on the pinned file tree, so it was ambiguous which pane was active.
  The body border now lights only when it (or its editor) actually holds focus.

- **Ctrl+Backspace no longer types a literal `h` in the raw-mode and value
  prompts.** The raw request / raw-JSON editor and the environment-value / save
  prompts have their own key handling that lacked a word-delete binding, so on
  terminals without the keyboard-enhancement protocol — where Ctrl+Backspace
  arrives as Ctrl+H — the keystroke fell through to plain typing and inserted an
  `h`. These prompts now delete the previous word on Ctrl+Backspace (and its
  Ctrl+H alias), matching every other editor in the app.

- **The runner "Request Error" is now copyable and selectable.** The error shown
  when a request fails to send (e.g. an unresolved `{{VAR}}`) lives in a
  separate channel from the top status line, so **Ctrl+Y** did not grab it and
  the Response panel drew it as non-selectable text. Ctrl+Y now also copies the
  runner error, and the Response panel renders it through the selectable body
  panel so it can be mouse-selected and `y`-copied like any response.

- **A `columns:` directive or `#` comment containing accented/non-ASCII text no
  longer crashes.** Two report code paths sliced UTF-8 text at a fixed byte
  offset while scanning for the ` AS ` keyword (in a `# columns:` header) or a
  directive key (when BIND or the column picker rewrites the header). A
  multi-byte character (e.g. `naïve`, `café`, `año`) landing on that offset
  panicked — crashing the whole TUI on BIND/column-apply, or the run on a
  non-ASCII column header. Both now compare bytes on char boundaries.

- **Report names, aliases and computed-column headers containing spaces or
  punctuation now survive a save/reload.** The serializer only quoted names
  that contained whitespace, and never quoted an `AS <alias>` / computed
  `AS <header>` at all. A name with a space (`AS "Overall Result"`) or a
  bareword terminator (`REQUEST "a,b"`, `"get(id)"`) was written unquoted and
  then failed to re-parse, silently corrupting the report on the next load.
  Such names are now re-quoted whenever they aren't a valid bare token.

- **The report editor now auto-indents `PARALLEL` loops and `REPORT … WITH`
  blocks.** Pressing Enter after a block-opening line indents the body one
  level, and typing `END` snaps back to the opener's indent. Previously only a
  plain `FOR` line was recognised, so `PARALLEL FOR` / `PARALLEL(n) FOR` loops
  and `REPORT REQUEST … WITH … END` blocks were left un-indented and their
  `END` never dedented. Block recognition now runs the PaperTrail grammar's own
  parser, so it stays in step with the language.

- **Outer-scope report columns now fill in live, not only at the end.** A
  `REPORT REQUEST` placed *outside* a loop (e.g. a top-level `REPORT REQUEST
  "Get token"`) produces a column that applies to every row. Previously that
  column stayed blank in the live results grid for the whole run and only
  populated when the run finished — on a 500–1000 document run it looked like
  the column never worked. Its value is now broadcast onto each row *as the row
  streams in*, so the grid is correct throughout the run (the final export was
  always correct).

- **A file that disappears mid-run now names itself in the error.** When a
  request loads a local file during a report run (a Base64 file body, or a
  `[Form]`/`[Multipart]` file) and that file has been deleted since the run's
  file list was built, the run still emits the row with a non-fatal error (as
  before) — but the message now includes the missing file's path (e.g.
  `Base64 file error: /photos/gone.png: No such file or directory`) instead of a
  bare "No such file", so it's obvious *which* file vanished.
- **Ctrl+Backspace (word-delete) now works on terminals without the
  keyboard-enhancement protocol.** Such terminals report Ctrl+Backspace as a
  bare **Ctrl+H**, which previously did nothing (or inserted a stray character)
  in the report editor and other text fields; it is now accepted as an alias for
  Ctrl+Backspace, so word-delete works everywhere regardless of terminal
  support.
- **Compressed response bodies are now decoded before display.** When a request
  sends its own `Accept-Encoding` header (e.g. `gzip, deflate, br`), the server
  compresses the response and libcurl doesn't auto-decode it, so PaperBoy was
  showing the raw compressed bytes as garbled text in both the CLI runner and
  the TUI response panel. The body is now decompressed by its `Content-Encoding`
  before it's shown (and pretty-printed if it's JSON); `[Captures]`/`[Asserts]`
  were unaffected as Hurl already decoded internally for those.

- **A symlink loop under a `FILES … MATCH "**/…"` producer no longer crashes the
  run.** The recursive file walk followed directory symlinks, so a link that
  pointed back at an ancestor (a cycle) recursed forever and overflowed the
  stack, aborting the process. The walk now recurses only into real
  subdirectories and skips directory symlinks, so a cyclic tree terminates
  cleanly while ordinary files (and file symlinks) are still listed.

- **CSV report exports are hardened against spreadsheet formula injection.**
  Report cells carry arbitrary HTTP response text, so a value beginning with a
  spreadsheet formula trigger (`=`, `+`, `@`, tab or CR) could execute as a
  formula when the exported `.csv` was opened in Excel or Google Sheets. Such a
  field is now prefixed with an apostrophe (the "treat as text" marker) so it is
  shown literally; a leading `-` is left alone so negative numbers and the
  no-match marker keep their value. JSON/HTML/xlsx exports were never affected.

- **Closing a report tab while its run is still streaming no longer leaves it
  stuck.** A tab closed mid-run was stashed (for reopen with `u`) with its live
  progress state intact, but the background poller can only reach *open* tabs —
  so reopening it showed a permanently greyed, half-filled "running" grid that
  never completed. Closing a running tab now cancels its worker, retires the
  run, and restores the grid that was showing before the run started.

- **A `# columns:` directive that names two columns the same is now rejected.**
  Two columns resolving to the same header (e.g. `columns: FILE AS X, p.status
  AS X`) collided in JSON output — where rows are keyed by header, so the second
  column silently overwrote the first and a column vanished. Such a directive is
  now flagged as an error while you edit (and blocks the run), so every export
  format stays faithful; give each column a distinct `AS <name>`.


## [0.1.6] - 2026-07-18

### Added

- **Status-code assertions appear in the `[Asserts]` list.** A bare `HTTP 200`
  status line is now shown as a synthesized `status == 200` row at the top of a
  request's `[Asserts]` section (in both the Request preview and the Response
  view) and is counted in the pass/fail badge, so an implicit status check is
  no longer invisible.
- **"Run All" streams results as they finish.** By default Run All (Alt+F5) now
  runs each request on its own and stamps each pass/fail marker in the Requests
  list the instant that request completes — matching the CLI's default — with a
  status-bar note that automatic cookies aren't carried between requests in this
  mode. A new **Run All in batch mode** preference (Settings → Preferences)
  switches back to running the whole collection in one execution, which chains
  Hurl's cookie jar and `[Captures]` across every request.
- **The Settings and Preferences menus have shortcut keys.** Each row now shows
  a `(letter)` mnemonic — like the File menu — that activates it directly.
- **The tab bar scrolls when it overflows.** When more collection/workspace
  tabs are open than fit across the top, the bar now scrolls to keep the active
  tab in view and shows `‹`/`›` markers so you can tell there are more tabs off
  each edge.
- **Request names are shown in the Requests list.** A request with a name set
  (in the request editor) now displays that name in the list instead of its
  URL; unnamed requests still show the URL.
- **Query parameters section in the request editor** — the New Request wizard
  gains a `[Query]` section alongside Headers and Cookies, with the same
  enabled checkbox / key / value / description columns and the same navigation
  shortcuts.
- **Disabled request rows now survive a save to disk.** A disabled Header,
  Cookie, Query or Form row is written to the `.hurl` file as a commented
  `# key: value` line instead of being dropped, so its enabled/disabled state
  is no longer lost when a collection is saved and reloaded. On load, a
  commented line that still looks like a real request row is read back as a
  disabled entry (ordinary prose comments are left untouched), and the Raw Hurl
  view shows disabled rows as those comments so you can see exactly what will be
  saved and sent.
- **Soft-wrapped lines are marked in the Request and Response panels.** When a
  long line in the request preview or response body wraps onto further rows, a
  dim `↵` now appears in the panel's rightmost column on each continued row, so
  a wrapped line reads unambiguously as one line rather than several separate
  ones. The marker sits in a reserved column and never hides any content.
- **"Save to folder" dialogs have an inline file-name editor.** The folder
  browser for "Save Collection As…" and "Save Workspace…" now shows a file-name
  field at the bottom: press `Tab` to focus it, edit the name, and press `Enter`
  to save into the current folder (a missing `.hurl` extension is added
  automatically). This replaces the previous two-step "pick folder, then answer
  a separate name prompt" flow.
- **The status/error line can be copied with `^y`.** Messages in the top bar —
  including long Hurl parse errors — can't be mouse-selected, so `Ctrl+Y` now
  copies the current status line to the clipboard (the message stays on screen).

### Changed

- **A failed status assertion now explains itself.** Instead of the terse
  `Request error: Assert status code: HTTP 200`, the Response pane now reads
  e.g. `Expected status 200 but got 404 Not Found (GET https://example/x)`,
  naming the expected and actual status and the request that failed.
- **"Save Collection As…" opens a folder chooser.** Saving a collection (or the
  Scratch Space) to a new location now lets you browse to and pick the
  destination folder before naming the file, matching "Save Workspace…".
- **The Raw Hurl editor explains why text won't save.** When saving from Raw
  Mode fails, the status line now gives the specific reason and line number
  (e.g. `[Captures] is a response section — add an 'HTTP' status line above it
  (use 'HTTP *' to accept any status)`) instead of the generic "expected exactly
  one request".
- **The default-new-request URL no longer occupies the top bar.** The persistent
  "Default New Request URL" readout has been removed from the header; the `b`
  shortcut still opens the editor for it (and it remains documented in Help).

### Fixed

- **Truncation ellipsis is placed correctly for multi-byte text.** The dim `…`
  shown at the end of a clipped, unfocused wizard cell (Header/Cookie/Query/Form)
  is now positioned by character width rather than byte length, so cells
  containing non-ASCII text no longer mark themselves as truncated too early.
- **The "Target collection" selector in the New Request wizard cycles again.**
  `←`/`→` (or `h`/`l`) once more move the new request between collections
  instead of doing nothing.
- **Form-row arrow keys reach the enabled checkbox and skip inert cells.**
  `←`/`→` now step onto a Form row's leading enabled checkbox, and skip the
  Content-Type cell on a Base64 File row (where it doesn't apply) rather than
  stopping on it.
- **Closing the request editor returns focus to the Requests list.** Cancelling
  or submitting the editor opened from the list no longer jumps focus to the raw
  request view; it stays on the collection's Requests list where it was opened.

### Internal

- **The Request and Response body panels now use `tui-panel-select`'s
  `MultiSelectPanel`** instead of PaperBoy's own re-implemented
  selection/scroll/wrap plumbing. The crate type owns multi-region selection,
  keyboard extension, drag-autoscroll, scroll clamping, styled/plain content,
  and the new end-of-row wrap marker; PaperBoy keeps only the app-specific
  cross-panel orchestration (copy ordering, syntax-highlighted content,
  scrollbar drag). No user-facing behaviour change beyond the wrap marker above.
- **The clipped-cell truncation ellipsis moved into `tui-line-editor`** (as a
  reusable `TruncationMarker` / `render_clipped_line`), so PaperBoy's wizard
  cells render it through the shared crate rather than a local copy.
- **The vertical scrollbar's row↔scroll mapping and thumb rendering moved into
  `tui-panel-select` 0.1.4** (behind its default-on `scrollbar` feature). The
  wizard tables and the Request/Response body panels now share the crate's
  `render_scrollbar`, and mouse clicks on a body-panel scrollbar map to a scroll
  position through `MultiSelectPanel::scroll_to_track_row`, replacing PaperBoy's
  local scrollbar math. No user-facing behaviour change.


## [0.1.5] - 2026-07-16

### Fixed

- **Bodyless `POST`/`PUT`/`PATCH`/`DELETE` requests now only switch to having
  `Content-Length: 0`** if there are no Forms and no Body.
- Requests with a Form field with a `Type` of `Base64 File` will now correctly
  send as `[Multipart]` requests. 

## [0.1.4] - 2026-07-15

### Added

- **"Base64 File" form field type** — the Form section's `Type` dropdown gains
  a "Base64 File" option alongside Text and File. Like a File field its `Value`
  cell opens a file picker (`Enter`/`Ctrl+F`), but at send time the field is
  transmitted as plain **Text** whose value is the file's base64 encoding
  (unwrapped, single line). A new "Base64 Prefix" column lets you prepend a
  string to that encoding — e.g. a `data:image/png;base64,` prefix — so the
  request value becomes `<prefix><base64>`. Saved collections round-trip the
  file reference and prefix so the field reloads as a Base64 File.
- **Custom themes** — Settings → Theme opens a theme editor. The three
  built-in per-language looks are now named, non-deletable presets (Britannia,
  Parisian Purple, Dannebrog) you can pick from a list. `Ctrl+N` opens a popup
  to create your own: name it (with a blinking cursor ready for typing) and
  choose an existing theme to copy its colours from, and it's added to the list,
  activated, and opened for editing. Select a custom theme and step into the
  colour rows (`→`/`Tab`) to change any of its eleven colours; press `Enter` on
  a colour to open a picker where you dial each R/G/B channel with the arrow
  keys (`←`/`→` ±1, `Ctrl`+`←`/`→` or `PageUp`/`PageDown` ±16) or type a
  `0`–`255` value — the whole UI previews live as you go, `Enter` applies (and
  auto-saves), `Esc` cancels. Rename a custom theme from the editable name row
  above the colours (`Enter` submits the new name). `Ctrl+D` deletes a custom
  theme, moving focus to the theme just above it. Built-in presets are
  read-only. Changing language still switches to that language's preset unless
  you've manually chosen a theme.
- **Reopen a deleted Global Environment** — deleting an environment (`x` in the
  Global Environments panel) is now undoable: press `u` to reopen the most
  recently deleted one, restored to where it was. Both the deletion and the
  reopen are reported in the status bar.
- **"Confirm before deleting an environment" preference** — Settings →
  Preferences gains a toggle (on by default) to skip the delete-environment
  confirmation popup; with it off, `x` deletes straight away (still undoable
  with `u`).

### Changed

- **`[` / `]` switch section tabs in the New Request wizard** — an
  easier-to-reach alias for `PageUp`/`PageDown` (which still work), matching
  the main view's tab keys. They only cycle tabs when focus is on a non-text
  field (Method, Target, or a "+ Add …" row), so the brackets can still be
  typed into URLs, JSON bodies, and header/cookie/form values.

### Internal

- **Reusable TUI components split out into standalone crates, published to
  crates.io, and consumed as dependencies** (repository:
  [`paperboy-tui`](https://github.com/jhobern/paperboy-tui)). PaperBoy no longer
  vendors these in-tree — they're ordinary dependencies now. No user-facing
  behaviour change.
  - **`tui-panel-select`** — panel-scoped mouse selection, resize-stable wrap
    cache, and cross-platform clipboard copy, behind a simple `SelectablePanel`
    API. Also provides an opt-in batteries-included
    `SelectablePanel::handle_mouse` (configured via `MouseConfig`, e.g.
    copy-on-release) that wires up drag-to-select-to-copy in one call while the
    low-level `begin`/`extend`/`copy_selection` methods stay available, and a
    default-on `terminal-guard` feature whose `TerminalGuard` RAII helper
    enables mouse capture (and optional keyboard enhancement) and restores the
    terminal on drop *and* on any panic — PaperBoy's TUI setup uses it.
  - **`tui-rgb-picker`** — the R/G/B channel-slider colour picker (state, input,
    and a styleable/localizable ratatui widget); the theme editor consumes it,
    supplying its own colours, labels and hint.
  - **`tui-line-editor`** — the single- and multi-line text editor primitive
    (cursor, selection, masking, and the scrolling/field renderers); PaperBoy's
    `editor` module is a thin theming shim over it. (`tui-textarea` was
    evaluated but only supports ratatui 0.29, incompatible with PaperBoy's
    ratatui 0.30.)

### Fixed

- **Bodyless `POST`/`PUT`/`PATCH`/`DELETE` requests now send `Content-Length:
  0`** — matching what Postman and browsers send. libcurl (which the runner
  uses) omits the header for a bodyless request over HTTP/2, and some servers
  reject such a request with `400 Bad Request`; the header is now added
  automatically at run time (unless the request has a body/form fields or you
  set `Content-Length` yourself). Saved `.hurl` files are unaffected.
- **Postman import no longer fails on `null` string fields** — collections
  exported from Postman routinely carry an explicit `"value": null` (or null
  `src`) on blank `file` form-data entries. A single such `null` previously
  aborted the whole import and the file couldn't be opened as a collection;
  these are now treated as empty strings.

## [0.1.3] - 2026-07-15

### Added

- **Move / copy requests between workspace collections** — `m` moves and `c`
  copies the selected request into another collection file in the workspace
  (chosen through a picker); the change is written straight to disk.
- **Undo hints in the status bar** — closing a tab or deleting a request now
  shows a message naming the `u` key to reverse it.

### Fixed

- Environment files whose name carries an extra suffix (e.g.
  `environment.env.dev-au`) now show their full name in the Environments panel
  instead of being truncated to `environment.env`. Only the known environment
  extensions (`.env` / `.vars`) are hidden; any other suffix is kept verbatim.

## [0.1.2] - 2026-07-15

### Added

- **Save Workspace to Git** — push an entire workspace tree back to a remote
  branch or tag, with no local clone (only the files being written are fetched
  or touched).
- **Workspace destination picker for new requests** — when a new request
  targets a workspace, choose which collection it joins, or create a brand-new
  collection in the workspace by entering a relative path (subfolders and a
  default `.hurl` extension are handled for you).
- **"Always save when prompted" preference** (Settings → Preferences, off by
  default) — automatically pick *Save* whenever an action would otherwise pop
  up a Save / Discard / Cancel choice.
- **Unsaved-changes warning** when switching away from a workspace collection
  that has edits, so in-memory changes are no longer lost silently.
- **File browser reset shortcut** (`Ctrl+R`) — jump straight back to the folder
  the picker originally opened in after navigating away.
- **Move / copy requests between workspace collections** — `m` moves and `c`
  copies the selected request into another collection file in the workspace
  (chosen through a picker); the change is written straight to disk.
- **Undo hints in the status bar** — closing a tab or deleting a request now
  shows a message naming the `u` key to reverse it.

### Changed

- **Redesigned the File → Load / Save menus** into a two-step flow: first pick
  *what* (Request / Collection / Environment / Workspace / Response), then pick
  the source (Local / From Git) or destination (Save / Save As / To Git). Git
  and local options are no longer duplicated across one long list. `←` / `→`
  (and `Esc` / `Enter`) step out of and into submenus.
- **Reworked the workspace request list** into a filesystem tree + accordion:
  browse folders and collections inline with breadcrumb navigation, open the
  highlighted folder or collection with `→` (or `Enter`), and run just the
  current folder's requests with `Alt+F5`. Press `w` to pop up the full
  workspace tree at any time.
- **Improved file-browser Left/Right navigation** — it is now directional and
  retraces multiple levels (Left ×N then Right ×N returns to the start), and
  `→` no longer climbs back up through the `../` row.
- **Simplified the git collection loader** — it no longer prompts "also load an
  environment" as a separate step.
- **Filtered the git file picker** to the relevant file types instead of listing
  every file in the repository.

### Fixed

- Variables no longer show as *shadowed* when the linked environment is also the
  active (global) environment.
- Dotted environment filenames (e.g. `.env.dev-au`) keep their full name, while
  collection tab titles hide only real `.hurl` / `.json` extensions.
- The environment file picker reopens in the last environment folder instead of
  the last folder used by any picker.
- `F2` renames the selected environment when the Environments panel is focused
  (previously it was shadowed by the tab-rename binding).
- `[Form]` file paths containing spaces are now handled correctly when staging,
  checking existence, and emitting Hurl.
- A new request saved with an empty name no longer appears nested under a folder
  derived from its URL.
- A request with an empty URL can now be saved (its URL is validated at run
  time) instead of being silently discarded.

### Internal

- Refactored a range of verbose, "reinvented" code from earlier development into
  standard-library and crate-backed equivalents — including moving the Postman
  importer onto typed serde DTOs — with behavior preserved and the full test
  suite green.
