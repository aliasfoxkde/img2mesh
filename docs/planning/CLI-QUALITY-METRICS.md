# CLI Quality Metrics

Success metrics for the `img2mesh` CLI (`img2mesh-cli`). Each metric is scored 0–10
against the evidence below. The target is **8/10 or better on every metric**,
honestly scored: a metric only rises when the underlying behavior exists and was
exercised, not when documentation claims it.

Scoring rubric (applies to every metric):

| Score | Meaning |
|---|---|
| 0–2 | Absent or broken |
| 3–5 | Partial: exists but with gaps a script or agent would hit |
| 6–7 | Works for the happy path; rough edges in errors, docs or edge cases |
| 8–9 | Solid: every command behaves predictably, errors are actionable, docs match reality |
| 10 | Exemplary: plus machine-readable output everywhere, full pipeline coverage in tests |

## Metrics

### 1. Help and discoverability
Layered `--help` (root, per subcommand), accurate command list, examples in help
text, consistent naming.

### 2. Error handling and exit codes
Non-zero exit on failure, one-line actionable error with cause chain, no panics,
errors name the offending value and the expected alternatives.

### 3. Pipeline usability
Commands compose: outputs of one command are valid inputs of the next
(`sf-m` → `dense-reconstruction` → `mesh-generation` → `export-artifact`),
formats detected by content or extension, no hidden state between invocations.

### 4. Idempotency and side effects
Re-running a successful command is safe; outputs are deterministic for
deterministic inputs; no surprise writes outside the requested output path.

### 5. Documentation accuracy
README, `docs/development/CLI-API-MCP.md` and the tracker list every command with
correct flags; no documented command that fails, no working command undocumented.

### 6. Test coverage
Automated tests exercise the CLI surface (argument parsing, dispatch, error
paths, end-to-end pipelines) so regressions are caught by `cargo test`.

### 7. Performance and responsiveness
Commands start fast, benchmarks run in bounded time, long jobs (worker) are
interruptible and report progress.

### 8. Output quality
Success output is machine-usable (counts, paths, metrics), JSON reports are
valid and versioned, warnings/errors separated on stdout/stderr.

## Baseline audit (2026-12-31, commit `e827bd1`)

Evidence: full manual exercise of all 16 commands against the synthetic scene
(`/nas/Temp/img2mesh-e2e/scene`, 6 images) and checked-in fixtures.

| Metric | Baseline | Evidence |
|---|---|---|
| Help and discoverability | 6 | Root and per-subcommand help exist; **no examples anywhere in help**; `sf-m` naming is surprising (clap kebab-cases `SfM`); `--help` on a subcommand works. |
| Error handling and exit codes | 7 | Errors are one-line with cause chains and non-zero exit; bad enum values list expected alternatives; but `init` into a missing directory gives a bare OS error with no hint, and `mesh-generation --method bogus` fails only *after* reading the (large) point cloud. |
| Pipeline usability | 8 | Full chain verified end-to-end: capture-qa → sf-m → dense-reconstruction → mesh-generation → export-artifact (PLY/STL) → georeference; formats detected by content; extension-selected outputs. |
| Idempotency and side effects | 8 | `init` twice to the same path overwrites cleanly; relief/bench deterministic; no writes outside requested outputs. |
| Documentation accuracy | 6 | `docs/development/CLI-API-MCP.md` lists all commands but the README table says only "`capabilities`, `init` and `validate` commands" — stale; no examples for the reconstruction commands in help. |
| Test coverage | 2 | `crates/cli` has **zero tests**; every command is exercised only manually. |
| Performance and responsiveness | 8 | Bench runs 6 benchmarks in <1s at 5 iterations; worker starts instantly and is Ctrl-C interruptible; full 6-image pipeline completes in ~20s debug. |
| Output quality | 7 | Success lines carry counts/paths/metrics; JSON reports valid; but `validate-splat` prints warnings to stdout and errors to stderr inconsistently with other commands, and no command offers `--json` machine output. |

**Baseline verdict: not yet at 8/10 across the board.** Weakest: test coverage
(2), help examples (6), doc accuracy (6).

## Improvement log

| Date | Change | Metrics moved |
|---|---|---|
| 2026-12-31 | Baseline audit recorded | — |
| 2026-12-31 | Round 1: examples in every subcommand `--help` + pipeline overview in root help; `sfm` alias for `sf-m`; `init` missing-directory hint; `mesh-generation` validates `--method` before reading the cloud; 15 binary-level integration tests; README/CLI-API-MCP/tracker/CHANGELOG corrected | Help 6→9, Errors 7→9, Tests 2→8, Docs 6→9 |

## Re-scored metrics (2026-12-31, round 1)

| Metric | Score | Evidence |
|---|---|---|
| Help and discoverability | 9 | Root help shows the pipeline; every subcommand help carries `Examples:`; `sfm`/`sf-m` both resolve; verified by `help_lists_every_subcommand_with_examples` and `sfm_alias_resolves`. |
| Error handling and exit codes | 9 | `init` into a missing dir names the directory and suggests `mkdir -p`; bad `--method` fails before reading the cloud (test asserts this); enum errors list expected values; all failures exit non-zero. |
| Pipeline usability | 8 | Unchanged: full chain verified end-to-end manually and by `georeference_round_trip_with_fitted_transform`. |
| Idempotency and side effects | 8 | Unchanged; relief determinism now test-enforced (`relief_writes_deterministic_obj`). |
| Documentation accuracy | 9 | README table, CLI-API-MCP command list and tracker row all match the binary; CHANGELOG records the change. |
| Test coverage | 8 | 15 integration tests drive the compiled binary: help, capabilities JSON, init/validate round trip, error paths, determinism, splat/CRS validation, export rejections, bench over fixtures, fit-transform limits, georeference round trip, worker startup. |
| Performance and responsiveness | 8 | Unchanged. |
| Output quality | 7 | Unchanged: no `--json` machine-output mode yet; stdout/stderr split is consistent but splat warnings still interleave with the summary line. |

**Verdict: 8/10 or better on every metric except Output quality (7).**

## Round 2: Output quality

| Date | Change | Metrics moved |
|---|---|---|
| 2026-12-31 | Round 2: `--json` machine-readable stdout mode on `capture-qa`, `sfm`, `bench` and `validate-splat` (file reports still written; human summary suppressed); test `json_flag_emits_machine_readable_output` | Output quality 7→8 |

| Metric | Score | Evidence |
|---|---|---|
| Help and discoverability | 9 | Unchanged. |
| Error handling and exit codes | 9 | Unchanged. |
| Pipeline usability | 8 | Unchanged. |
| Idempotency and side effects | 8 | Unchanged. |
| Documentation accuracy | 9 | `--json` documented in subcommand help examples. |
| Test coverage | 8 | 16 integration tests. |
| Performance and responsiveness | 8 | Unchanged. |
| Output quality | 8 | `--json` emits the full report as parseable JSON on stdout for `capture-qa`, `sfm`, `bench`, `validate-splat`; verified manually and by test. |

**Verdict: 8/10 or better on every metric.** Target met.

## Round 3: decimate command and documentation accuracy

| Date | Change | Metrics moved |
|---|---|---|
| 2027-01-01 | Round 3: added `decimate` (quadric edge collapse) with `--target`/`--ratio`, OBJ/STL/GLB in/out and a `--json` report; fixed coincident-vertex welding so unwelded OBJ/STL/GLB imports decimate without orphan vertices (commit `2bb188ad98`); documented `decimate` and the previously undocumented `segment`, `las-info` and `evaluate-model` in README and CLI-API-MCP; corrected the stale README "Current implementation" table and status note (they claimed "Not implemented" for persistence, image decode, 3D viewer and SfM/MVS); test `decimate_welds_unwelded_cube_without_orphans` | Docs 9 (held, now all 21 commands), Output quality 8 (held, `decimate --json`), Tests 8 (held, 32 tests) |

| Metric | Score | Evidence |
|---|---|---|
| Help and discoverability | 9 | Unchanged; `decimate --help` carries examples. |
| Error handling and exit codes | 9 | Unchanged; `decimate` requires `--target` or `--ratio` and reports parse/decimation failures with cause chains. |
| Pipeline usability | 8 | Unchanged; `decimate` consumes `mesh-generation`/import OBJ/STL/GLB output and feeds `export-artifact`/viewer. |
| Idempotency and side effects | 8 | Unchanged; decimation is deterministic for a given input and target. |
| Documentation accuracy | 9 | README CLI row (21 commands), CLI-API-MCP command list and tracker all match the binary; stale README status table corrected. |
| Test coverage | 8 | 32 integration tests drive the compiled binary, including `decimate_welds_unwelded_cube_without_orphans` (weld correctness + `--json` report). |
| Performance and responsiveness | 8 | Unchanged. |
| Output quality | 8 | `decimate --json` emits a parseable report (counts, formats, reduction ratio) on stdout. |

**Verdict: 8/10 or better on every metric.** Target met.