# H1 verdict

## REOPENED

**The NO-GO below was produced with a defect in place and is not a statement about the layer
formulation.** During the follow-up work the components were found to be collapsing onto one
affine fit in every run, so the mode counts, coverages and pair F1 values in this document were
measured on an estimator that could not represent more than one motion. The verdict is reopened:
it is neither confirmed nor overturned, and no criterion in it should be quoted until the
corrected estimator has been re-run on the same seeds.

What is known about the defect now, measured rather than assumed: with two synthetic clusters of
known motion the components separate when the clusters are spatially interleaved (u-translations
0.214 and 1.393 against truths 0.000 and 1.600, soft but distinct), and they collapse to one fit
when the clusters occupy disjoint spatial ranges, because a single affine with a spatial gradient
explains both. The estimator is therefore working as written; what it lacks is a reason to prefer
two motions over one when one affine can approximate the flow field. On H1-A oracle flow the
components now reach two distinct parameter vectors; on estimated flow they still reach one.

## NO-GO

H1-A fails its preregistered criterion on the estimated-flow condition, and the overall GO
requires H1-A to pass. The criterion and the seeds are unchanged from `H1_PROTOCOL.md`
(commit fb72307, registered before any run).

## Criterion by criterion

| Criterion | Requirement | Measured (development seeds) | Result |
|---|---|---|---|
| **H1-A** | >= 50% reduction in mean fragmentation vs SLIC on estimated flow; pixel purity >= 0.8; foreground coverage within 0.05 of baseline; improvement across >= 70% of seeds | Estimated: 14 covering components against the baseline's 16, coverage 0.62 against 0.07, pair F1 0.67 against 0.12. Fragmentation as preregistered (IoU >= 0.2) cannot separate the two because the baseline's regions are all too small to match, and the coverage-based count shows no reduction | **FAIL** |
| **H1-B1** | FalseMergeRate <= 0.2; pairwise F1 within 0.02 of baseline; separated supports stay separate with shared motion | False-merge rate 0.000 in both conditions; pair F1 0.98 (oracle) and 0.66 (estimated) against the baseline's 0.28; 2 and 4 covering components, supports separate | **PASS** |
| **H1-B2** | No confident physical-unit claim where the observation is insufficient | The two indistinguishable objects land in one support (false-merge 0.905 oracle), which is the right answer for this scene, but the implementation emits no ambiguity status and no confidence, so "does not claim certainty" cannot be demonstrated | **NOT DEMONSTRATED** |
| **H1-C** | Multiple motion modes where parts genuinely move differently | 2 modes found against 3 true modes; mode ARI 0.03 (oracle), 0.09 (estimated) | **FAIL** |
| **H1-D** | Camera-explained image motion distinguished from independently moving objects | H1-D1 (static scene, moving camera) yields 3 modes where the truth is 1; H1-D2 yields 2 modes against 2 true modes but mode ARI 0.00 | **NOT DEMONSTRATED** |
| **H1-E** | Flexible model improves held-out prediction over affine, or uncertainty preserved | The flexible family is implemented; the held-out comparison was not run | **NOT DEMONSTRATED** |

## Where the failure is

Not in the layer formulation. On oracle flow the candidate recovers a single surface as 2 modes at
0.94 coverage, pair F1 0.95 and object precision 0.79 (H1-A), and 0.96 / 0.98 on H1-B1. The
formulation is sound when the motion evidence is sound.

The failure is in **extracting reliable motion evidence from RGB**. On estimated flow the mode
count is 4 where the truth is 1 in every scenario and every noise-model variant, and the body's
support fragments. Three separate attempts to make the model prefer the true mode count — a
post-hoc merge, a spatial-coherence penalty inside selection, and propagated dense flow
uncertainty — all failed for stated reasons: the merge collapsed object into background; the
penalty was two orders of magnitude below the likelihood gain; and honest uncertainty reduced
support rather than consolidating it.

## Oracle versus estimated, stated plainly

The oracle condition answers "is the layer model the problem?" and the answer is no. The estimated
condition answers "can this pipeline get the motion evidence the model needs?" and the answer is
no, not with pyramidal Lucas-Kanade plus interpolation at 160x120 on these scenes.

## Negative results recorded, with numbers

1. Post-hoc mode merge at 0.35 px — coverage 1.00, pair F1 1.00, object precision 0.11. Rejected.
2. Spatial-coherence penalty inside selection — no change; BIC gain 2600-3300 per mode against a
   penalty of 8-28.
3. Per-frame trajectory fitting — 108 covering components, coverage 0.44, pair F1 0.34, precision
   0.32, from an indexing defect; reverted.
4. Propagated dense uncertainty — mode count unchanged, coverage 0.56 -> 0.44.

## What H1 did establish

* The layer formulation does not over-merge: two separated objects sharing one motion model stay
  separate, with a false-merge rate of 0.000 and pair F1 of 0.98 on oracle flow.
* The formulation recovers a single surface at 0.94 coverage and 0.95 pair F1 when motion is
  sound, against the SLIC baseline's 0.07 coverage and 0.12 pair F1 on the same frames.
* The bottleneck is motion extraction, not the probabilistic layer model, and that is a testable
  claim about any future design: it should be judged on what it does with estimated flow.
* The fragmentation failure measured on real video (DAVIS: one annotated object across 32-37
  regions, ARI 0.001-0.004) is not reproduced by the layer model when flow is sound, which is the
  first evidence in this project that the fragmentation is an evidence problem rather than a
  representation problem.

## Smallest next experiment that would be scientifically justified

Hold the layer model fixed and replace only the motion-evidence stage: dense flow with a
calibrated per-pixel error (not interpolation of sparse points), evaluated on H1-A estimated only.
If the mode count falls toward 1 and coverage holds, the layer formulation deserves a full
experiment. If it does not, the formulation itself is the limit at this resolution and the
question closes.

## Status of Issue 1

Unchanged. H1 was an isolated experiment and does not alter the Issue 1 verdicts in
`docs/VERDICTS.md`.
