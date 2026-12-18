# Test and benchmark report

## Tests

Counts are labelled with the tree they belong to. The pre-repair audit
(`docs/AUDIT_REPORT.md`, commit `3e95c73`) counted 212 tests (190 library + 22 integration);
the repair added tests, and the post-repair count is below. Neither count was re-run for this
document.

| Suite | Count (post-repair) | Result |
|---|---|---|
| Library unit tests (`cargo test --release --lib`) | 217 | pass |
| `tests/gate1_pipeline.rs` | 4 | pass |
| `tests/gate2_tracking.rs` | 7 | pass |
| `tests/identifiability.rs` | 6 | pass |
| `tests/input_contract.rs` | 5 | pass |
| `cargo fmt --check` | not applicable | clean (post-repair; the pre-repair audit at `3e95c73` reported diffs) |

Tests added during the repair include: tolerance boundary cases (including the squared-versus-
linear defect), scenario dispatch (all six routed, S4 in the suite, no fall-through), pipeline
wiring (relations/hierarchy/factor reach the snapshot), reappearance scoring, the S6 factor
verdict (passes only on Supported, and not at all while the model is unvalidated), discovery
channel separation, the objective's two ordering properties, ARI/VI behaviour, and five
absolute-model cases (genuine shared influence, common-mode carriage, single entity,
differing delays, tie).

## Benchmarks

Command: `issue1 benchmark-all --config configs/<split>.toml --both-conditions`.
Seeds and thresholds: `docs/ACCEPTANCE_THRESHOLDS.md`, registered before the final run.

### Dev split, pair F1 (before -> after), shared condition

**Split: dev. Seeds: 7-61. Condition: shared. One run per cell.** "Before" is the pre-repair
tree, "after" is this tree.

| Scene | before | after |
|---|---|---|
| S1 | 0.471 | 0.680 |
| S2 | 0.364 | 0.620 |
| S3 | 0.371 | 0.311 |
| S4 | 0.778 | 0.881 |
| S5 | 0.364 | 0.516 |
| S6 | 0.244 | 0.317 |

### Final split (executed once, after thresholds were registered)

**Split: final. Seeds: 207-261** (S1 207, S2 221, S3 231, S4 241, S5 251, S6 261). Condition:
both, written shared / differential. Pair F1 is over region tracks with background pairs
excluded; **ARI is track ARI**, not pixel ARI.

Implemented relation grouping, shared / differential:

| Scene | pair F1 | track ARI | merge-everything F1 | check |
|---|---|---|---|---|
| S1 | 0.459 / 0.381 | -0.028 / -0.083 | 0.632 / 0.667 | pass / FAIL |
| S2 | 0.544 / 0.628 | 0.162 / 0.249 | 0.819 / 0.871 | pass / pass |
| S3 | 0.297 / 0.340 | -0.052 / 0.024 | 0.647 / 0.654 | pass / pass |
| S4 | 0.798 / 0.901 | 0.452 / 0.757 | 0.808 / 0.758 | FAIL / FAIL |
| S5 | 0.453 / 0.401 | 0.000 / 0.000 | 1.000 / 1.000 | pass / pass |
| S6 | 0.263 / 0.373 | -0.018 / 0.045 | 0.472 / 0.538 | FAIL / FAIL |

**Split: final. Seeds: 207-261.** Best discovery hypothesis (boundary graph merge, k=2), track
ARI shared / differential:
S1 -0.068 / -0.067, S2 0.012 / 0.010, S3 0.003 / 0.047, S4 0.034 / 0.256,
S5 0.000 / 0.000, S6 0.114 / -0.036.

**Split: final. Seeds: 207-261.** S4 identity: 1 visibility gap, 0 recovered by the same track,
1 by a different track.

Counted from the pair-F1 column above: the implemented grouping is above merge-everything in
**1 of 6 scenes** (S4 differential, 0.901 against 0.758) and below it in the other eleven of
twelve scene-condition pairs. The tracking threshold asks for 2 of 6, so the count fails it.

### Span table, all six scenes, both conditions (D-4)

The tracking threshold's first conjunct is a span condition, and it has never been tabulated.
The table below is the required form. **Only one row can be filled from the records in this
tree**, and it is a dev-config row: no artifact in the tree carries per-scene spans, and
`HISTORY.txt` contains no span measurement. The remaining eleven cells are marked not measured
rather than filled.

| Scene | Condition | Split | Trajectories | Mean span (windows) | Mean span / run | Gaps | Status |
|---|---|---|---|---|---|---|---|
| S1 | shared | `configs/default.toml`, seed 7, 24 frames (not a split) | 140 | 24 | 1.00 | 0 | measured (`docs/REPAIR_STATUS.md`) |
| S1 | differential | - | - | - | - | - | not measured |
| S2 | shared | - | - | - | - | - | not measured |
| S2 | differential | - | - | - | - | - | not measured |
| S3 | shared | - | - | - | - | - | not measured |
| S3 | differential | - | - | - | - | - | not measured |
| S4 | shared | - | - | - | - | - | not measured |
| S4 | differential | - | - | - | - | - | not measured |
| S5 | shared | - | - | - | - | - | not measured |
| S5 | differential | - | - | - | - | - | not measured |
| S6 | shared | - | - | - | - | - | not measured |
| S6 | differential | - | - | - | - | - | not measured |

What fills the table: run `benchmark-all --config configs/split_final.toml --both-conditions`
and read `WindowSnapshot::trajectories` from each run's final snapshot, which already carries the
trajectory summary (span, gaps, per-channel samples). Report the ratio, not the absolute span,
so scenes with different frame counts are comparable. Note the frame counts: S1 has 24 frames in
`configs/default.toml` and 36 in every split config including the dev split, which is why the one
measured row is labelled as a config run and not as a split. Even the S1 row must be re-measured
before it can support a final-split statement. The artifact path is not settled: the master file and this report imply
`artifacts/final/benchmark.json`, `docs/REQUIREMENTS_TRACEABILITY.md` defines
`artifacts/benchmark_all/benchmark.json`, and neither exists in this tree. See
`docs/RECONCILIATION.md` N-3.

### Ablations

**Split: dev, seeds 7-61** unless stated. These are mechanism ablations, not threshold
evaluations.

**Discovery objective.** The original mean-over-pairs objective selected a one-group partition on
every scenario (S1: one group 0.088, three groups 0.129; margin 0.0000 everywhere). The
correlation-clustering form produces margins of 5.1 to 68.5 and selects non-trivial partitions.

**Boundary evidence coverage.** A last-window boundary graph produced 18-42 groups for two-body
scenes and track ARI at or below chance. Aggregating boundary evidence across windows as a median
with a per-edge window count reduced group counts to 4-17 (k=2) and 2-7 (k=8), and produced the
first above-chance track ARI on S1 (0.165 at k=8) and 0.311/0.345 on S2/S4 differential at
k=2/k=8.

**Boundary scale k.** k=2.0 vs k=8.0 trades scenes against each other; k stays in the dev split
as a hyperparameter and the config default remains 2.0.

**Appearance gates for identity drift.** Gate 0.5 changed no benchmark number (the drift distance
measured 0.284) and broke merge recording; gate 0.15 changed six numbers and did not fix
identity; both reverted with their numbers in `HISTORY.txt`.

**Held-out factor validation.** Fitting the delay on even windows and scoring on odd destroyed
delayed responses (an odd delay maps events between parities) and was replaced by a
first-half/second-half split. Held-out scoring removed two false positives (S2 shared,
S2 differential) and also rejected S6 differential, the true positive.

## Timing

Per-stage timings are recorded in every snapshot (`timings_ms`). The full six-scenario suite in
both conditions runs in about 45-50 seconds on the development machine. Timings are from the
development machine, dev split; they are not a benchmark result and carry no threshold.

## Real-video diagnostic

`docs/DAVIS_DIAGNOSTIC.md` reports a diagnostic run on three DAVIS 2017 validation sequences.
Its ARI is **pixel ARI**, computed over all pixels by an evaluator script, and it is not
comparable with the track ARI in this report. Its precision of 1.000 comes from the same
background-pair exclusion described above plus DAVIS annotating salient objects only, so it
measures "makes almost no merges", not "merges correctly". That caveat travels with the number
everywhere the number is quoted.

## Revision note

Both benchmark tables previously lacked seeds; they now carry them. ARI columns are named as
track ARI so they are not compared with the pixel-level ARI in the DAVIS diagnostic. The span
table required by D-4 is new, and eleven of its twelve cells are published as not measured
because no record in this tree carries them. The test-count and formatting rows now say which
tree they belong to. Details: `docs/RECONCILIATION.md` §2.2, §2.4, §2.5 (F-7).
