# FAILURE_MODES.md — which of the listed failure modes are tested

The design lists failure modes the implementation must explicitly test. Status
below is what the code actually does, not what it aspires to.

| Failure mode | Status | Where |
|---|---|---|
| Two objects share a motion because of a common platform and are merged | **Guarded, not solved.** Regions are never merged by motion similarity; tracking only merges when one track's footprint ends up inside another region. A zero-lag graph association is labelled a shared-factor candidate. The unit-level decision is out of scope (Gate 4). | `src/tracking/track_state.rs`, `src/graph/mod.rs`, `tests/gate2_tracking.rs` |
| An articulated structure is fragmented because parts move differently | **Not applicable yet.** No S2 scenario exists. Residual flow per region would be the evidence. | — |
| Contacting objects treated as a permanent rigid object | **Not applicable yet.** No S3 scenario; no rigid-union relation exists to be wrong about. | — |
| Shadows or illumination changes mistaken for moving objects | **Partially guarded.** Change energy uses residual motion and log area, not brightness, and colour is a weak tracking term only. No illumination scenario exists to test it. | `src/motion/change_energy.rs` |
| Camera motion mistaken for object motion | **Tested.** Ego-motion is estimated first and residual flow is computed against it; the residual field keeps both observed and predicted displacement. | `src/motion/ego_motion.rs`, `tests/identifiability.rs` |
| A homography interpreted as 3-D rigid motion | **Tested and structurally prevented.** `geometry::pose_3d` has no constructor that returns a pose from an image-plane model. | `tests/identifiability.rs` |
| Monocular depth reported as metric | **Tested.** `geometry_status` distinguishes no depth, relative-only depth and metric depth; a frame with no unit scale is flagged relative-only. | `src/geometry/camera.rs` |
| Superpixel boundaries becoming permanent object boundaries | **Structural.** Nothing downstream treats a region as an object; tracking splits and merges across boundaries. | `src/tracking/` |
| Low-rank solver absorbing local motion, or vice versa | **Not applicable yet.** No factor solver exists; the decision document records it as open. | `docs/FACTOR_SOLVER_DECISION.md` |
| Cross-correlation promoted to a directed causal edge | **Tested.** Edges carry `causal_status: "not_causal_evidence"`, a `heuristic_score` (never a probability), and a note; lagged edges are called propagation *candidates*. | `tests/gate2_tracking.rs` |
| Barrier effect called a path-specific causal proof | **Not applicable yet.** No intervention module exists. | — |
| Ambiguous regions forcibly merged or split instead of represented as alternatives | **Tested.** Ambiguity within `tracking.ambiguity_margin` produces `unresolved` tracks with both hypotheses; a region explained by two occluded tracks gets two parents. | `src/tracking/track_state.rs`, `tests/identifiability.rs` |
| Non-local candidate caps hide genuine relations without reporting recall loss | **Tested.** Dropped-by-cap counts, probe coverage and a recall note are in every snapshot. Recall against ground truth is *not* measured, and the note says so. | `src/graph/mod.rs` |
| Beam search described as globally optimal | **Not applicable yet.** No beam search exists. | — |
| Factor-solver SVD cost omitted from CPU claims | **Not applicable yet.** No SVD in the pipeline; the reported timings cover exactly the stages listed in the manifest. | `run_manifest.json` |
| Final-test data used to tune thresholds and reused as independent | **Not done, and stated.** No final test set exists; parameters are development guesses. | `docs/PARAMETER_CALIBRATION.md` |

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
