# Repair status: measured state of Issue 1

Every number here was produced by `benchmark-all --both-conditions` on the repository's
own scenes and is reproducible from the artifacts. Where a capability has no measurement,
it says so. This document is the source the section-12 deliverables are written from.

## Capability verdicts

| Capability | Verdict | Evidence |
|---|---|---|
| Temporal tracking (long-term trajectories) | PARTIAL | Trajectory representation built and attached to every run (S1: 140 trajectories, mean span 24 of 24 windows, 0 gaps). Dormant-track re-association lifted S2 pair F1 0.364 -> 0.620, S6 0.244 -> 0.317, S1 0.471 -> 0.680. No identity continuity across occlusion. |
| Occlusion identity recovery | NO-GO | S4: 1 visibility gap, 0 recovered by the same track, 1 by a different track. The track adopts background regions during the gap and never goes dormant, so re-association is never reached. Motion+size and appearance gates were tried and reverted with their numbers recorded. |
| Physical-unit discovery | NO-GO | ARI above chance only for the implemented relation grouping on S2 (0.349) and S4 (0.684). Every discovery hypothesis is at or below chance elsewhere. The boundary graph merge, once boundary evidence was aggregated over windows, returns 2-7 groups for 2-body scenes (correct order) but ARI never exceeds 0.345. |
| Hierarchical organisation | UNMEASURED as a capability | Hierarchy records reach the normal pipeline snapshot and S6's collapse check consumes them, but no per-capability metric (parent/child correctness) has been computed. |
| Shared-factor recovery | NO-GO | Absolute multi-entity model built with per-entity gain and delay, held-out (first-half/second-half) validation. It rejects S1, S2, S3-differential, S5, S6-differential, and still supports S3-shared and S6-shared. It is conservative, not discriminative. S6's verdict is withheld behind `ABSOLUTE_MODEL_VALIDATED = false` rather than passed on an unvalidated model. |

## Grouping metrics, both conditions (pair F1 / ARI)

Implemented relation grouping vs the strongest discovery hypothesis vs merge-everything:

| Scene | impl F1/ARI | best discovery F1/ARI | merge-everything F1/ARI |
|---|---|---|---|
| S1 shared | 0.680 / 0.000 | 0.680 / 0.086 (graph, k=2) | 0.680 / 0.000 |
| S1 differential | 0.405 / -0.097 | 0.688 / 0.165 (graph, k=8) | 0.672 / 0.000 |
| S2 shared | 0.620 / 0.349 | 0.619 / 0.001 | 0.596 / 0.000 |
| S2 differential | 0.341 / -0.026 | 0.652 / 0.311 | 0.596 / 0.000 |
| S3 shared | 0.311 / -0.030 | 0.673 / 0.051 | 0.649 / 0.000 |
| S3 differential | 0.387 / -0.033 | 0.673 / 0.088 | 0.667 / 0.000 |
| S4 shared | 0.881 / 0.684 | 0.797 / 0.193 | 0.792 / 0.000 |
| S4 differential | 0.881* / 0.447 | 0.797 / 0.345 | 0.792 / 0.000 |
| S5 shared | 0.516 / 0.000 | 1.000 / 0.000 | 1.000 / 0.000 |
| S5 differential | 0.514 / 0.000 | 1.000 / 0.000 | 1.000 / 0.000 |
| S6 shared | 0.317 / -0.086 | 0.577 / 0.124 | 0.553 / 0.000 |
| S6 differential | 0.444 / 0.209 | 0.577 / 0.103 | 0.563 / 0.000 |

\* S4 differential's implemented-grouping F1 is taken from the run after the condition was
made real; earlier S4 differential numbers were reruns of the shared condition.

Reading: pair F1 flatters merge-everything, which scores ARI 0 everywhere by construction.
ARI is at or below chance for every method on S5 in both conditions, and on S1 and S3 the
only above-chance result is the aggregated boundary graph merge at k=8 (0.165 and 0.088).
Those two scenes cannot currently demonstrate or refute discovery.

## Defects found and fixed during the repair

1. Distance-versus-linear tolerance convention (R1).
2. Scenario dispatch: S4 missing from the suite, S5 falling through to an unrelated check (R2).
3. The S4 check asserted that some track spanned the occlusion, which the background satisfies;
   the scene also never fully occluded an object (8 px occluder, ~2 px/frame). Both fixed; the
   check now scores identity across a real gap.
4. The discovery objective averaged disagreement over pairs inside groups, so one group always
   won. Replaced with a correlation-clustering form on residual-change evidence.
5. The differential-motion condition was a no-op for S1 and S4 (byte-identical ground truth).
   Both fixed and verified by hash.
6. A differential dataset manifest was byte-identical to its shared twin; it now records its
   condition.

## Known limitations

* Boundaries are only measured where the residual field sampled points; aggregation over
  windows reduces but does not remove missing edges.
* Per-entity delays in the factor model fit noise on real data; the delay search has a
  complexity penalty and held-out scoring but still cannot separate a shared cause from
  common-mode carriage.
* Entities for the factor model come from the discovery partition, which is itself
  unvalidated, so a factor fit on wrong entities cannot be identified.
* The identity-drift ambiguity set (keeping the drift patch and the returning object as
  competing continuations) is not implemented.
