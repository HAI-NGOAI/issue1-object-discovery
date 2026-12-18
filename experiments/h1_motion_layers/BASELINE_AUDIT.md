# H1 baseline audit

Recorded before implementing the H1 candidate. Every path below was read in the current working
tree; nothing is substituted for the real baseline.

## Current baseline implementation

| Component | Location | What it actually does |
|---|---|---|
| Over-segmentation | `src/vision/oversegmentation.rs` | Two proposal methods: `slic`, a deterministic SLIC-style clustering in CIELAB + image space with connectivity repair, a region-count cap and an explicitly evaluated graph energy; and `grid`, a uniform block partition kept as a transparent alternative. Entry point `segment(rgb, cfg) -> SegmentationResult`. |
| Optical flow | `src/vision/optical_flow.rs` | Pyramidal sparse Lucas-Kanade with three separately recorded rejection mechanisms: forward-backward consistency, local consistency against the cell median, and RANSAC outliers marked later by the ego-motion stage. `FlowPoint` carries `x0,y0,x1,y1,status,fb_error,min_eig,uncertainty_px`. Rejected points are kept with a status, not deleted. |
| Feature points | `src/vision/feature_points.rs`, `grid_points(w,h,step,margin)` | Deterministic grid seeds plus feature-based seeds. |
| Image ops | `src/vision/image_ops.rs` | Gray conversion, box downsample, central gradients. |
| Camera motion | `src/motion/ego_motion.rs` | Global image-motion model per window, used to camera-compensate residuals. |
| Residual flow | `src/motion/residual_flow.rs` | Per-point camera-compensated residual, plus `boundary_residuals`: boundary-normal residual discontinuity per region pair with a combined uncertainty. |
| Tracking | `src/tracking/track_state.rs` | Region-level gated assignment, dormant-track prediction, occlusion evidence, split/merge records, ambiguity hypotheses on the track. |
| Trajectory representation | `src/trajectory/mod.rs` | Per-track history with separate channels: motion, geometry, appearance, visibility, change energy, identity ancestry. Region-level, not point-level. |
| Grouping used by the benchmark | `src/relations/mod.rs::group_tracks`, scored in `src/evaluation/grouping.rs` | Deterministic k-means over mean residual with a BIC-style group count; the benchmark's `motion_grouping_with_relations` method. |
| Ground truth | `src/evaluation/scenarios.rs`, `identity.rs`, `grouping.rs` | Rendered masks and object IDs, read only inside `src/evaluation/`. Inference receives `.i1f` RGB packets. |
| Reusable untouched | `src/input/` (container), `src/rng.rs`, `src/hash.rs`, `src/logging/`, `src/geometry/tolerance.rs`, `src/config.rs` validation pattern | I/O, determinism, artifact writing, tolerance helpers, config validation. |

## What the baseline produces, measured

* Six controlled scenarios, both conditions: `docs/TEST_AND_BENCHMARK_REPORT.md`. Adjusted Rand
  index 0.452 (S4 shared) down to 0.000 on several scenes; pair F1 beaten by merge-everything on
  every scene of the final split.
* DAVIS 2017 validation, three sequences at 240x180: one annotated object covered by 32-37
  regions, ARI 0.001-0.004, unit stage `unresolved` on all three (`docs/DAVIS_DIAGNOSTIC.md`).

The fragmentation H1 targets is measured, not assumed.

## Reuse plan for H1

Reused directly, without touching `pipeline/runner.rs` or any production default:

* `vision::oversegmentation::segment` for the SLIC baseline in the harness.
* `vision::optical_flow::track_points` and `FlowPoint.fb_error` / `uncertainty_px` for the
  estimated-flow condition and for the confidence model of section 4.3.
* `vision::feature_points::grid_points` for trajectory seeds.
* `motion::ego_motion` for camera compensation.
* `input` container for writing H1 frames, `rng`/`hash` for determinism, `logging` for artifacts.

New work required by H1, not available to reuse:

* Dense forward/backward flow *fields* with a per-pixel consistency error. The existing flow is
  sparse; the oracle condition supplies dense truth, and the estimated condition needs a dense
  classical interpolation plus a backward pass to compute `e_FB`.
* Long-term **point** trajectories (the existing trajectories are region-level).
* Motion-layer EM, model families, model selection, support components, and the H1 metrics.

## Baseline adapter

The adapter (experiment-only, `src/experiments/h1/`) receives RGB frames and, per condition, a
flow field. It runs `oversegmentation::segment` on the same frames the candidate sees and derives
its grouping with the same `relations::group_tracks` logic on the same flow evidence. It is
accepted only if, on a fixed deterministic scene, its region count and grouping match the current
pipeline's output for that scene. Any unavoidable difference is recorded in `H1_RESULTS.md`.

## Known limitations inherited by the experiment

* The existing flow is sparse and computed at a working scale; a dense field for H1 is built by
  interpolation, which is itself an approximation to be reported.
* Region-level tracking is not point-level identity; H1 must not reuse region IDs to define its
  motion observations (specification section 5).
