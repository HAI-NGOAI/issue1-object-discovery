# Repair report

Scope: the owner's repair mission for Issue 1 (object discovery from raw RGB frames, Rust,
CPU-first, no pretrained models, no semantic labels, no ground-truth leakage in inference).
This report says what was wrong, what was changed, what was measured, and what remains wrong.

## Starting point

The reviewed baseline was commit `609f1a5`. A source audit at the start of the repair found
seven root causes; all are listed in `docs/AUDIT_REPORT.md`. The ones that mattered most:

1. **Two distance conventions.** Some gates compared squared distances against a linear
   tolerance, so a gate's effective size depended on which module it lived in.
2. **Scenario dispatch was not closed.** S4 was absent from the benchmark suite, and S5 could
   fall through to an unrelated check, so two of six scenarios were not really measured.
3. **The S4 identity check could not fail.** It asserted that some track existed before and
   after an occlusion, which the background satisfies. The scene also never fully occluded the
   object: an 8 px occluder against a ~2 px/frame traverse produced zero full-frame visibility
   gaps.
4. **Reasoning never reached the product.** Relations, hierarchy and factor records were
   computed by a side command, not by the normal pipeline.
5. **The discovery objective was degenerate.** It averaged disagreement over the pairs inside
   groups, so putting everything in one group always looked cheapest.
6. **The differential-motion control condition was a no-op for S1 and S4.** Their differential
   runs rendered byte-identical ground truth to their shared runs.
7. **Every grouping channel read centroid-level evidence.** None read a boundary, which is
   where object identity is actually carried in these scenes.

## What was changed

* One tolerance helper (`src/geometry/tolerance.rs`) with boundary tests; the cohort and
  model-consistency gates migrated to it.
* A closed `Scenario` enum owning id, config, renderer and check, with exhaustive dispatch;
  `benchmark-all` iterates `Scenario::all()` and matches exhaustively on the check.
* An identity-aware reappearance scorer for S4, evaluator-side only, plus a scene whose
  occluder is wide enough to hide the object for several frames.
* Relations, hierarchy, factor records and a long-term trajectory summary attached to the
  normal run's final snapshot.
* Persistent trajectories (`src/trajectory/`) keeping six evidence channels separate: motion,
  geometry, appearance, visibility, change energy, identity ancestry.
* Tracker assignment rebuilt around dormant candidates: each track keeps its own last mask,
  prediction extrapolates constant velocity, a predicted-position cost term with a
  gap-scaled gate, and a motion-plus-size consistency gate that rejects identity drift.
* A discovery stage (`src/discovery/`) with per-pair evidence channels reported separately
  (motion, change-series correlation, appearance, size, contact, boundary-normal residual
  discontinuity), five competing partitions, a correlation-clustering objective on
  residual-change evidence, and abstention when two hypotheses tie.
* A boundary-graph merge in the Felzenszwalb-Huttenlocher form, with boundary evidence
  aggregated across every window as a median and a per-edge window count.
* An absolute multi-entity response model (`src/factors/absolute.rs`) with per-entity gain and
  delay, a leave-one-out latent, a minimum support of two distinct entities, and held-out
  (first-half/second-half) validation. It decides the S6 verdict, and currently withholds it.
* Track ARI and variation of information alongside pair F1. Pair F1 is not inflated by background
  pairs (the scorer excludes every pair with a zero ground-truth label); it is inflated by label
  imbalance between objects, which is why merge-everything scores 0.45-1.00 on pair F1 while
  scoring track ARI 0 by construction.
* The two differential-condition defects fixed and verified by ground-truth hash, and a
  dataset manifest that records its condition.

## Measured effect (dev seeds, benchmark config, pair F1)

**Split: dev. Seeds: 7-61. Condition: shared. One run per cell.**

| Scene | before | after |
|---|---|---|
| S1 | 0.471 | 0.680 |
| S2 | 0.364 | 0.620 |
| S3 | 0.371 | 0.311 |
| S4 | 0.778 | 0.881 |
| S5 | 0.364 | 0.516 |
| S6 | 0.244 | 0.317 |

S3 is the one regression, and it is recorded rather than tuned away: the drift gate that lifted
the other five fragments S3's two touching bodies. Discovery recovers S3 to 0.633-0.673 without
the strict gate, so the regression belongs to the tracker, not to the scene.

## What is still wrong

Physical-unit discovery is not demonstrated: on the final split, track ARI reaches 0.5 in one of
twelve scenario-condition pairs (S4 differential 0.757; S4 shared is 0.452 and does not clear the
bar). Occlusion identity is not recovered: 0 of 1 gaps by
the same track. Shared-factor recovery cannot separate a shared cause from common-mode carriage.
Details, numbers and thresholds in `docs/VERDICTS.md` and `docs/KNOWN_LIMITATIONS.md`.
