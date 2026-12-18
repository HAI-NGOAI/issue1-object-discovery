# FAILURE_MODES.md: which of the listed failure modes are tested

The design lists failure modes the implementation must explicitly test. Status
below is what the code actually does, not what it aspires to.

Rows are numbered B-1 to B-16 in the order the issue register lists them, so this table can be
matched to the register directly. Split: every number quoted below is the **final** split, seeds
207-261, both conditions, unless the cell names another run. See
`docs/ACCEPTANCE_THRESHOLDS.md`.

| Row | Failure mode | Status | Where |
|---|---|---|---|
| **B-1** | Two objects share a motion because of a common platform and are merged | **Partly guarded.** The tracker still never merges regions because their motions look similar, and it merges only when one track's footprint ends up inside another region. But motion-similarity grouping now exists downstream: the discovery objective's term is `exp(-motion_distance_px / motion_tolerance_px)` and `boundary_graph_merge` merges region tracks outright. The platform case also has a named verdict: the absolute factor model returns `CommonMode` when a factor is supported but the gain is uniform and the delay spread is zero, which is indistinguishable from carriage. That verdict is not validated (`ABSOLUTE_MODEL_VALIDATED = false`) and the unit-level decision still abstains. | `src/tracking/track_state.rs`, `src/graph/mod.rs`, `src/discovery/mod.rs:340`, `src/factors/absolute.rs:61`, `tests/gate2_tracking.rs` |
| **B-2** | An articulated structure is fragmented because parts move differently | **Tested.** S2 exists (`configs/default.toml` `[scenario_s2]`, `render_s2` at `src/evaluation/scenarios.rs:1012`) and runs in both conditions. It is fragmented, and the benchmark reports it: pair F1 0.544/0.628 on the final split, below merge-everything in both conditions. | `src/evaluation/scenarios.rs`, `docs/TEST_AND_BENCHMARK_REPORT.md` |
| **B-3** | Contacting objects treated as a permanent rigid object | **Tested.** S3 exists (`[scenario_s3]`, `render_s3` at 1016) and `check_s3` (`src/relations/mod.rs:859`) fails the run if any pair is welded into one rigid body as a single winner, or if the contact family is dropped for every pair. It passes in both conditions on the final split. Note what that does and does not establish: the grouping itself is at chance on S3 (track ARI -0.052/0.024), so the pipeline neither welds the two units nor separates them. The test is that it does not claim a weld, not that it finds the contact relation. | `src/evaluation/scenarios.rs`, `src/relations/mod.rs:859`, `docs/TEST_AND_BENCHMARK_REPORT.md` |
| **B-4** | Shadows or illumination changes mistaken for moving objects | **Partially guarded, and untested.** Change energy uses residual motion and log area, not brightness, and colour is a weak tracking term only. **No illumination or shadow scenario exists**: all six multi-body scenes go through `render_multi_bodies` (738), which varies background gradient, blobs, body colour, body texture and noise, and never brightness. S6 is three disjoint units sharing one displacement, not an illumination variant. | `src/motion/change_energy.rs`, `src/evaluation/scenarios.rs:738` |
| **B-5** | Camera motion mistaken for object motion | **Tested.** Ego-motion is estimated first and residual flow is computed against it; the residual field keeps both observed and predicted displacement. | `src/motion/ego_motion.rs`, `tests/identifiability.rs` |
| **B-6** | A homography interpreted as 3-D rigid motion | **Tested and structurally prevented.** `geometry::pose_3d` has no constructor that returns a pose from an image-plane model. | `tests/identifiability.rs` |
| **B-7** | Monocular depth reported as metric | **Tested.** `geometry_status` distinguishes no depth, relative-only depth and metric depth; a frame with no unit scale is flagged relative-only. | `src/geometry/camera.rs` |
| **B-8** | Superpixel boundaries becoming permanent object boundaries | **No longer structural, and now the main mechanism.** Boundaries are no longer only a segmentation artifact: `boundary_graph_merge` merges region tracks on shared-boundary residual discontinuity, and unit discovery groups regions into units. A boundary is therefore treated as candidate object boundary, which is the failure mode, guarded only by the merge criterion's scale and by abstention when two hypotheses tie. | `src/discovery/mod.rs`, `src/motion/residual_flow.rs` |
| **B-9** | Low-rank solver absorbing local motion, or vice versa | **Tested and falsified.** A factor solver exists (`src/factors/`: PDHG solver, absolute model, baselines, complexity) and is wired into the normal run at `runner.rs:827` via `build_factor_record`. All 90 synthetic cases are `unresolved` and `faF = 1.000` in every case: the objective does absorb the shared component into `F`. Recorded as a measured negative in `docs/FACTOR_SOLVER_DECISION.md`. | `src/factors/*`, `src/pipeline/runner.rs:827`, `docs/FACTOR_SOLVER_DECISION.md` |
| **B-10** | Cross-correlation promoted to a directed causal edge | **Tested.** Edges carry `causal_status: "not_causal_evidence"`, a `heuristic_score` (never a probability), and a note; lagged edges are called propagation *candidates*. | `tests/gate2_tracking.rs`, `src/graph/mod.rs` |
| **B-11** | Barrier effect called a path-specific causal proof | **Not applicable.** No intervention module exists. | - |
| **B-12** | Ambiguous regions forcibly merged or split instead of represented as alternatives | **Tested at the mechanism level, never exercised on a benchmark scene.** Ambiguity within `tracking.ambiguity_margin` produces `unresolved` tracks with both hypotheses, and a region explained by two occluded tracks gets two parents. Ambiguity is now also represented downstream: discovery returns `selected: None` when two hypotheses are within `objective_tie_margin` (`src/discovery/mod.rs:625`), and the hierarchy keeps ambiguity sets that abstain. But on the benchmark the tracker's ambiguity path never fires: on S4 the track adopts background regions during the gap and never goes dormant, so re-association is never reached. | `src/tracking/track_state.rs`, `src/discovery/mod.rs`, `src/hierarchy/mod.rs`, `tests/identifiability.rs` |
| **B-13** | Non-local candidate caps hide genuine relations without reporting recall loss | **Reported, not tested.** Dropped-by-cap counts, probe coverage and a recall note are in every snapshot, and the note says exactly what is not measured: "Candidate recall lost to these caps is NOT measured against ground truth in this milestone." The caps are reported; they are not tested. | `src/graph/mod.rs:382-387` |
| **B-14** | Beam search described as globally optimal | **Tested.** `hierarchy::beam_greedy_search` exists (`src/hierarchy/mod.rs:334`) and the search is reported as approximate with a complexity estimate, never called optimal. | `src/hierarchy/mod.rs`, `tests` |
| **B-15** | Factor-solver SVD cost omitted from CPU claims | **Measured, and attached to the right path.** A full SVD runs per primal step, measured at 9.8 µs (8x12) to 533.1 µs (48x64) with its share of iteration time, and the fitted exponent is reported as a description, not a complexity proof. That cost is on the `factor-run` / `factor-bench` path. The normal run's factor record is produced by the absolute model, which fits gains in closed form and calls no SVD, so the `run` path's timings do not include it. | `docs/FACTOR_SOLVER_DECISION.md` §6, `src/factors/complexity.rs`, `run_manifest.json` |
| **B-16** | Final-test data used to tune thresholds and reused as independent | **Half fixed.** A final split exists (seeds 207-261) and was executed once, after the thresholds were registered, so the final numbers are not tuned. Parameters are still uncalibrated development guesses, and the dev split was used for every hyperparameter choice including the boundary scale `k`. | `docs/ACCEPTANCE_THRESHOLDS.md`, `docs/PARAMETER_CALIBRATION.md` |

## Additional failure modes found while building

- A track that vanished in front of a large background region was initially
  reported as *merged into the background*. Fixed: a merge now requires the
  vanished footprint to be a substantial part of the target region as well as
  mostly covered by it.
- Tracks that stayed occluded past the horizon were never retired, because they
  stopped being assignment candidates. Fixed with an explicit retirement pass.
- The ego-motion estimate was computed and then silently dropped, so every
  snapshot claimed no model had been estimated. Caught by a test that asserts
  the field is populated.
- The region perimeter was counted asymmetrically (right and down neighbours
  only), which made identical shapes score differently. Fixed by counting all
  four directions.
- Newly created tracks were added to the frame view but not to the tracker, so
  every frame created fresh identities. Caught by the identity-persistence test.

## Revision note

Rows B-1, B-2, B-3, B-8, B-9, B-12, B-13, B-14, B-15 and B-16 were stale and are rewritten
against this tree. **B-4 was left as it stands** even though the closure task asks for it to be
corrected: correcting it would assert an illumination scenario that no renderer produces. B-5,
B-6, B-7, B-10 and B-11 were checked and are accurate. Details:
`docs/RECONCILIATION.md` §2.6 and N-6.
