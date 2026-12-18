# Test and benchmark report

## Tests

| Suite | Count | Result |
|---|---|---|
| Library unit tests (`cargo test --release --lib`) | 217 | pass |
| `tests/gate1_pipeline.rs` | 4 | pass |
| `tests/gate2_tracking.rs` | 7 | pass |
| `tests/identifiability.rs` | 6 | pass |
| `tests/input_contract.rs` | 5 | pass |
| `cargo fmt --check` | — | clean |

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

| Scene | before | after |
|---|---|---|
| S1 | 0.471 | 0.680 |
| S2 | 0.364 | 0.620 |
| S3 | 0.371 | 0.311 |
| S4 | 0.778 | 0.881 |
| S5 | 0.364 | 0.516 |
| S6 | 0.244 | 0.317 |

### Final split (executed once, after thresholds were registered)

Implemented relation grouping, shared / differential:

| Scene | pair F1 | ARI | merge-everything F1 | check |
|---|---|---|---|---|
| S1 | 0.459 / 0.381 | -0.028 / -0.083 | 0.632 / 0.667 | pass / FAIL |
| S2 | 0.544 / 0.628 | 0.162 / 0.249 | 0.819 / 0.871 | pass / pass |
| S3 | 0.297 / 0.340 | -0.052 / 0.024 | 0.647 / 0.654 | pass / pass |
| S4 | 0.798 / 0.901 | 0.452 / 0.757 | 0.808 / 0.758 | FAIL / FAIL |
| S5 | 0.453 / 0.401 | 0.000 / 0.000 | 1.000 / 1.000 | pass / pass |
| S6 | 0.263 / 0.373 | -0.018 / 0.045 | 0.472 / 0.538 | FAIL / FAIL |

Best discovery hypothesis (boundary graph merge, k=2), ARI shared / differential:
S1 -0.068 / -0.067, S2 0.012 / 0.010, S3 0.003 / 0.047, S4 0.034 / 0.256,
S5 0.000 / 0.000, S6 0.114 / -0.036.

S4 identity on the final split: 1 visibility gap, 0 recovered by the same track,
1 by a different track.

### Ablations

**Discovery objective.** The original mean-over-pairs objective selected a one-group partition on
every scenario (S1: one group 0.088, three groups 0.129; margin 0.0000 everywhere). The
correlation-clustering form produces margins of 5.1 to 68.5 and selects non-trivial partitions.

**Boundary evidence coverage.** A last-window boundary graph produced 18-42 groups for two-body
scenes and ARI at or below chance. Aggregating boundary evidence across windows as a median with
a per-edge window count reduced group counts to 4-17 (k=2) and 2-7 (k=8), and produced the first
above-chance ARI on S1 (0.165 at k=8) and 0.311/0.345 on S2/S4 differential at k=2/k=8.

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
both conditions runs in about 45-50 seconds on the development machine.
