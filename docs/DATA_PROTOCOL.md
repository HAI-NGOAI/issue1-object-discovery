# DATA_PROTOCOL.md: status PARTIAL

## What exists

Two dataset writers, both deterministic given the seed:

```text
<dir>/frames/frame_NNNN.i1f        # learner input
<dir>/ground_truth/gt.json         # evaluator only: unit and platform masks (RLE), ids, velocities
<dir>/manifest.json                # scene parameters, seed, condition, paths
```

* `issue1 render-s1` writes the two-body platform scene (S1).
* `issue1 benchmark-all` renders and runs all six scenarios, S1 to S6, in both conditions, from
  `configs/<split>.toml`. S2 (articulated), S3 (contact), S4 (occlusion and reappearance), S5
  (deformation) and S6 (shared displacement) all have renderers: `render_s2` to `render_s6` in
  `src/evaluation/scenarios.rs` (lines 1000-1016), each built on `render_multi_bodies` (738).
* The differential-motion control condition is a per-scene flag (`differential_motion`,
  `body_velocity_px_per_frame`). The dataset manifest records which condition it holds, and the
  S1 and S4 differential scenes were verified by ground-truth hash after they were found to be
  byte-identical to their shared twins.

The learner path (`issue1 run`) takes a frames path. It has no parameter for ground truth, and
`tests/gate1_pipeline.rs` deletes the ground-truth directory and confirms every snapshot
`content_hash` is unchanged.

## Splits

Three splits exist as versioned config, disjoint in seeds and identical in every other
parameter:

| Split | Config | Seeds (S1..S6) | Purpose |
|---|---|---|---|
| dev | `configs/split_dev.toml` | 7, 21, 31, 41, 51, 61 | development and hyperparameter choice |
| val | `configs/split_val.toml` | 107, 121, 131, 141, 151, 161 | hyperparameter confirmation |
| final | `configs/split_final.toml` | 207, 221, 231, 241, 251, 261 | executed once, after thresholds were registered |

The only hyperparameter the split is allowed to choose is the boundary-graph scale `k`,
selected on dev from {2.0, 8.0}. `docs/ACCEPTANCE_THRESHOLDS.md` registers the splits and the
thresholds before the final run.

## Baselines and ablations

Implemented and measured: three grouping baselines scored through the same path as the method
(`evaluation::grouping::baselines`: over-segmentation only, the implemented grouping, and
merge-everything); four factor baselines over 90 synthetic cases (`src/factors/baselines.rs`,
reported in `docs/FACTOR_SOLVER_DECISION.md` §5); and the ablations listed in
`docs/TEST_AND_BENCHMARK_REPORT.md` (discovery objective, boundary coverage, boundary scale,
appearance gates, held-out factor validation).

Not implemented: a no-hierarchy ablation, an ambiguity-disabled ablation, and any ablation of the
tracker's own gates beyond the appearance-gate attempts recorded in `HISTORY.txt`.

## What does not exist yet

* **A separate-process label boundary.** Ground truth is in a separate directory and is never
  read by the learner, but there is no separate process or encryption boundary. For a real final
  test the evaluator should run in a separate process with the labels mounted only after
  predictions are stored. The directory boundary is enforced by test, not by the operating
  system.
* **An illumination or shadow variation.** No renderer produces one; see
  `docs/FAILURE_MODES.md`, row B-4, and `docs/RECONCILIATION.md` N-6.

## Reproducibility

Every run records: config text and hash, git commit (or the reason it is unavailable), input hash
over all observable frame bytes, machine description, per-stage timings, peak RSS and the
artifact list. Snapshot `content_hash` excludes wall-clock timings, so two runs on the same input
and config are directly comparable.

## Superseded history

Before the repair this document read the following. The text is the pre-repair text, from the tree audited at commit `3e95c73`:

> **What does not exist yet.** Splits. There is one seed per run. Development/validation/final
> seeds are not separated, and no combination is held out. **Scenario coverage.** Only S1 is
> rendered. S2 (articulated), S3 (contact), S4 (occlusion and reappearance), S5 (deformation) and
> S6 (common cause with illumination and shadow variants) are not implemented. **Baselines and
> ablations.** Over-segmentation only, flow clustering only, tracking plus appearance, motion
> without factor separation, and the no-ambiguity diagnostic ablation are not implemented.

That text is kept here rather than deleted, because it is what the tree actually did at that
commit. It is no longer true of this tree: all six scenarios render, the three splits exist, and
the baselines listed above run. The one clause that was never true, at that commit or this one,
is "S6 (common cause with illumination and shadow variants)": S6 has always been three disjoint
units sharing one displacement, with no illumination variant. Corrected under F-1; see
`docs/RECONCILIATION.md` §2.5.
