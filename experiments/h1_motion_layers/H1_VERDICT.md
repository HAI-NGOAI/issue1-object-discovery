# H1 verdict

# Mapping: amendment, verdict section, commit, run

One row per change, so any number seen in the code, the protocol or this document can be traced to
the others. "Run governed" is the commit whose numbers the change applies to.

| protocol amendment | registration record | verdict section | commit that carries the change | run governed |
|---|---|---|---|---|
| v2 (scenario separations 3-5 px) | protocol v2 | v2 | `2463b8a` (17:15) | `12eb3e0` (17:18) |
| v3 (background texture) | protocol v3 | v3 | `f9afbc8` (18:03:14) | `09c5d66` (18:07:02) |
| v4 (controlled oracle) | protocol v4 | v4 | `604b3d1` (18:07:31) | `cf61441` (18:10) |
| v5 (joint model, BIC margin, AmbiguitySet) | protocol v5 | — | `7690aab` (18:20) | no run: articulation never built |
| v6 (Stage B regions, ambiguity live) | protocol v6 | DEV_STATUS "Stage B, first implementation" | `3aad6ea` (18:32:18) | `9066bc3` (18:37) |
| R7 (motion-proposes, edges gate) | registration record | DEV_STATUS "Stage B, second construction" | — | `53941ce` (18:41) |
| R8 (neighbour potential) | registration record | v10 | `1b6beb6` (18:44), fixed `049459c` (18:45) | `1b6beb6`, `049459c` |
| v9 (trajectory consistency) | protocol v9 | v12 | `70210d5` (18:48:59) | `8fb0ca5` (18:52) |
| — (P5 three outputs) | — | v5 | `0a11c7c` (18:18) | `0a11c7c` |
| — (merge tolerance) | — | v6 | `7690aab` (18:20) | `7690aab` |
| — (H1-C/H1-D2 characterisation) | — | v7 | `72ecd53` (18:24) | `72ecd53` |
| — (gradient absorption, connectedness) | — | v8 | `a1e8d1f` (18:27) | `a1e8d1f` |
| — (unit-level assignment) | — | v9 | `8bf4eae` (18:30) | `8bf4eae` |
| — (config audit) | — | DEV_STATUS "Config audit" | `f186ea7` (18:31) | `f186ea7` |
| — (unit-purity audit) | — | v11 | `a27a77e` (18:48) | `a27a77e` |

Protocol amendments run v2-v6 and v9; verdict sections run v2-v12. The two schemes are different
sequences, and the table above is the only place they are joined.

## INCONCLUSIVE for the layer question (v1)

H1 v1 is **inconclusive**, not a failure and not a NO-GO for the layer formulation. The v1 scenarios
separate motions by 0.6 to 1.6 px while the estimator's measured median error on the same scenes is
1.13 to 1.41 px, with a reported sigma that is 1.22 to 1.41 times the measured error (65-71% of
points within one sigma). At those separations the experiment cannot distinguish a model that fails
to separate from a model that correctly declines to separate below its own resolution. See the v2
amendment in `H1_PROTOCOL.md` and the D table in `H1_DEV_STATUS.md`.

The historical NO-GO below was produced on scenes whose body interiors did not move at all (the
texture was pinned to image coordinates), so it is void as evidence. It is kept because history is
not rewritten.

## Open items on the oracle condition (v2, dev seed 11)

Both are downstream of the mode-count criterion rather than of the flow, and both are logged rather
than acted on until the estimated condition works:

* **H1-A over-segments on oracle flow**: 3 components selected against a reference of 2, with
  coverage 0.47 and 4 covering components. The body and the background are found, and a third
  component is invented.
* **H1-C under-segments on oracle flow**: 2 components selected against a reference of 4, with
  coverage 0.71. Two of the articulated body's three motion modes are merged.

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

---

# v2 verdict, on corrected flow (dev seed 11)

**Code path.** Trajectory label path (`use_trajectories = true` in both config files throughout the experiment); oracle condition still uncontrolled (truth field carries confidence 1.0), corrected in v4.

Registered criteria are unchanged (H1_PROTOCOL.md, "Acceptance criteria"). Only the input changed:
the flow estimator's inter-level scaling is fixed (`f8f5c24`), so the estimated condition now
recovers body velocity instead of losing a third of it. v1 numbers and the pre-fix v2 numbers are
history and are not evidence here.

## Is the estimated condition a sound input?

Partly, and the part that is not sound decides how the table may be read. On H1-A, estimated,
dev seed 11 (`h1-calibration`, `h1-separation`):

* Inside the bodies: median estimator error 0.043 px, body sigma 0.570 px, recovered body velocity
  [4.005, 1.004] against a declared [4.000, 1.000].
* On the background: the estimated field has mean [1.269, -0.588] with std 3.637 px and sigma
  2.332 px, against a true [0, 0].

The background carries no texture, so its flow is unconstrained noise. The estimated condition
therefore tests the layer formulation on a field where the accurate half is the small half. The
oracle condition is the clean test of the layer formulation; the estimated condition tests the
whole chain including an input the scenes do not provide.

## v2 table, corrected flow, dev seed 11

| scenario | flow | modes | reference | covering components | coverage | pair F1 | object precision | object recall | mean fragmentation | pixel purity |
|---|---|---|---|---|---|---|---|---|---|---|
| H1-A | oracle | 3 | 2 | 4.00 | 0.47 | 0.54 | 0.47 | 0.47 | 2.00 | 0.96 |
| H1-A | estimated | 1 | 2 | 1.00 | 1.00 | 1.00 | 0.11 | 1.00 | 0.00 | 0.89 |
| H1-B1 | oracle | **2** | 2 | 2.00 | 0.53 | 0.59 | 0.40 | 0.53 | 1.00 | 0.71 |
| H1-B1 | estimated | 1 | 2 | 1.00 | 1.00 | 0.67 | 0.05 | 1.00 | 0.00 | 0.90 |
| H1-B2 | oracle | **2** | 2 | 2.00 | 0.76 | 0.60 | 0.33 | 0.76 | 1.00 | 0.68 |
| H1-B2 | estimated | 1 | 2 | 1.00 | 1.00 | 0.67 | 0.06 | 1.00 | 0.00 | 0.88 |
| H1-C | oracle | 2 | 4 | 4.00 | 0.71 | 0.75 | 0.65 | 0.71 | 1.00 | 0.89 |
| H1-C | estimated | 3 | 4 | 29.00 | 0.43 | 0.53 | 0.53 | 0.43 | 1.00 | 0.97 |
| H1-D1 | oracle | **2** | 2 | 2.00 | 0.63 | 0.63 | 0.50 | 0.63 | 1.00 | 0.67 |
| H1-D1 | estimated | 1 | 2 | 1.00 | 1.00 | 0.67 | 0.07 | 1.00 | 0.00 | 0.87 |
| H1-D2 | oracle | **3** | 3 | 5.50 | 0.43 | 0.47 | 0.73 | 0.43 | 1.50 | 0.91 |
| H1-D2 | estimated | 1 | 3 | 1.00 | 1.00 | 0.67 | 0.07 | 1.00 | 0.00 | 0.87 |
| H1-E | oracle | **2** | 2 | 2.00 | 0.81 | 0.82 | 0.72 | 0.81 | 1.00 | 0.84 |
| H1-E | estimated | 1 | 2 | 1.00 | 1.00 | 1.00 | 0.16 | 1.00 | 0.00 | 0.84 |

SLIC baseline, all scenarios, both conditions: 140 components, mean fragmentation 0.00, pixel
purity 1.00, object precision 1.00, coverage 0.05-0.19, pair F1 0.067-0.284, foreground recall 1.00.

Fix effect on the estimated condition, measured by rebuilding without the scaling: one mode in all
seven scenarios before the fix; after it, H1-C moves from 1 to 3 modes and the other six do not
change. The fix is what makes the body flow accurate, but the estimated collapse is not caused by
body-flow error, because repairing it moves one scenario of seven.

## Criteria, evaluated

* **H1-A**: FAILS its primary criterion. It asks for a >= 50% reduction in mean fragmentation
  against the SLIC baseline; the baseline's mean fragmentation is already 0.00 and the candidate's
  is 0.00, so the reduction is 0%. The criterion is also unsatisfiable by construction: the
  baseline sits on the metric's floor. Purity 0.89 >= 0.8 passes and foreground recall 1.00 does
  not fall below the baseline, but both are satisfied degenerately by a single component covering
  the whole frame (object precision 0.11, reference count 2). H1-A must be re-registered with a
  fragmentation metric that can distinguish 140 oversegmented regions from 1 under-segmented
  component before it can be evidence either way.
* **H1-B1**: FAILS. FalseMergeRate is 1.00 estimated against a limit of 0.2. The pair F1 condition
  (no worse than the baseline by more than 0.02) passes: 0.666 against 0.284.
* **H1-B2**: FAILS its "no confident claim where the observation is insufficient" requirement in
  the estimated condition: it reports one component at coverage 1.00 over two spatially separate
  supports with FalseMergeRate 1.00 and `uncertain_modes: false`.
* **H1-C**: not achieved in either condition. Oracle detects 2 modes against a reference of 4;
  estimated detects 3 against 4 but with 29 covering components and coverage 0.43. No
  physical-unit count is evaluated, as the criterion requires.
* **H1-D**: oracle distinguishes the moving bodies (D1 2 of 2, D2 3 of 3). Estimated does not
  (1 mode in both). Camera motion versus independent motion is therefore shown only under exact
  flow.
* **H1-E**: not testable. The renderer produces a rigid translation, so the flexible family is
  never exercised (recorded in the v2 amendment before these numbers existed).

## Verdict: NO-GO

Named criteria: H1-A's fragmentation criterion (0% against a required 50%, with the baseline on
the metric's floor) and H1-B1's FalseMergeRate (1.00 against a limit of 0.20). Six of seven
estimated scenarios collapse to a single component; H1-B2 makes a confident full-coverage claim
over two separated supports.

What is supported by measurement: with exact flow, the layer representation separates motion
above the resolution floor, selecting the reference component count in 5 of 7 scenarios (B1, B2,
D1, D2, E) with coverage 0.43-0.81 and object precision 0.33-0.73. The formulation is not refuted;
the estimated-input chain and two of the registered criteria are what fail.

## Open items carried forward

* H1-A oracle over-segments: 3 modes against a reference of 2, coverage 0.47.
* H1-C oracle under-segments: 2 modes against a reference of 4, coverage 0.71.
* H1-A's fragmentation criterion is unsatisfiable as registered (baseline at floor).
* The estimated condition's background flow is unconstrained by the scenes; either the scenes need
  textured backgrounds or the criterion must be stated for a textured field.
* No flow-level production benchmark exists in this tree (instrumentation gap).

## Registered-criterion defects (no criteria amended here)

These are structural properties of the registered criteria, not results of any run. They are
recorded so the criteria can be reviewed once, and nothing in them was changed by this experiment.

**H1-A's primary criterion is unsatisfiable.** It asks for a >= 50% reduction in mean fragmentation
against the SLIC baseline. Measured, both conditions, every scenario: the baseline's mean
fragmentation is 0.00 and its pixel purity is 1.00, because SLIC produces 140 small regions and no
region is split between two truths. 50% of 0.00 is 0.00, so the required reduction is 0.00 and the
achieved reduction is 0.00: the criterion can only be met if the baseline's own metric were above
zero, which it is not. Replacement wording is required from the spec's author.

## Criteria that pass or fail degenerately, with numbers

* **H1-A pixel purity >= 0.8**: passes at 0.89 with a single component covering the whole frame,
  which merges both true supports. Object precision 0.11 against a reference count of 2. A
  degenerate pass: the sub-criterion is satisfied by the worst possible solution.
* **H1-A foreground recall within 0.05 of the baseline**: passes at 1.00 against 1.00 for the same
  single whole-frame component. Also degenerate.
* **H1-A fragmentation reduction >= 50%**: unsatisfiable, see above.
* **H1-A "consistent across >= 70% of test seeds"**: not evaluable. The test seeds are frozen and
  unexecuted, so no verdict can satisfy the overall GO condition as registered until they run.
* **H1-B1 pair F1 no worse than the baseline by more than 0.02**: passes at 0.666 against 0.284.
  The bar is weak rather than degenerate: the baseline's F1 is low because SLIC covers only
  0.09-0.19 of the frame, so a single whole-frame component clears it while merging both supports.
* **H1-B1 FalseMergeRate <= 0.2**: fails at 1.00. This one discriminates correctly: the baseline's
  FalseMergeRate is 0.00 and the candidate's is 1.00.
* **H1-B2 "no confident physical-unit claim where the observation is insufficient"**: fails
  (one component at coverage 1.00 over two separated supports, `uncertain_modes: false`), but the
  criterion names no metric and no threshold, so it cannot be evaluated mechanically. It is a
  qualitative criterion registered beside quantitative ones.
* **H1-C "multiple motion modes detected where parts genuinely move differently"**: no threshold
  and no required count are registered, so "detected" cannot pass or fail mechanically. Oracle
  detects 2 of 4, estimated 3 of 4.
* **H1-D "camera-explained motion distinguished from independent motion"**: no metric, no
  threshold, no required output named. Unevaluable as registered.
* **H1-E flexible model**: the criterion is a disjunction ("improves held-out prediction ... or
  preserves uncertainty") with no threshold, and the renderer produces a rigid translation, so the
  flexible family is never exercised.

---

# v3: estimated condition on a textured background (dev seed 11)

**Code path.** Trajectory label path; oracle still uncontrolled; background texture added in this version.

Scene change per amendment v3 (registered at `f9afbc8`, before any v3 run): the background carries
low-frequency spatial structure pinned in world coordinates. Nothing else changed.

## Background flow, before and after (dev seed 11)

| scenario | background mean before | background std before | background mean after | background std after |
|---|---|---|---|---|
| H1-A | [1.269, -0.588] | 3.637 | [0.102, 0.033] | 0.618 |
| H1-B1 | [1.270, -0.725] | 3.435 | [0.119, 0.004] | 0.606 |
| H1-C | [1.264, -0.859] | 3.959 | [0.142, -0.025] | 0.763 |
| H1-D2 | [-0.917, 0.538] | 3.486 | [-0.164, -0.002] | 0.776 |

Background flow is now near zero with a sub-pixel spread, against a true [0, 0]. One side effect,
reported rather than smoothed over: body recovery on H1-A moved from [4.005, 1.004] to
[3.611, 0.925] against a declared [4.000, 1.000], i.e. from 0.1% to 9.7% short. The body mean is
computed over the body mask, which includes the low-texture patch, so part of the change is the
estimator trading body-interior accuracy for boundary agreement with a now-textured background.

## v3 table, both conditions, dev seed 11

| scenario | flow | modes | reference | covering components | coverage | pair F1 | object precision | object recall | mean fragmentation | pixel purity | FMR |
|---|---|---|---|---|---|---|---|---|---|---|---|
| H1-A | oracle | 3 | 2 | 4.00 | 0.47 | 0.54 | 0.47 | 0.47 | 2.00 | 0.96 | 0.00 |
| H1-A | estimated | **2** | 2 | 2.00 | 0.63 | 0.70 | 0.52 | 0.63 | 1.00 | 0.74 | 0.00 |
| H1-B1 | oracle | 2 | 2 | 2.00 | 0.53 | 0.59 | 0.40 | 0.53 | 1.00 | 0.71 | 0.20 |
| H1-B1 | estimated | **2** | 2 | 2.00 | 0.62 | 0.66 | 0.41 | 0.62 | 1.00 | 0.86 | 0.12 |
| H1-B2 | oracle | 2 | 2 | 2.00 | 0.76 | 0.60 | 0.33 | 0.76 | 1.00 | 0.68 | 0.61 |
| H1-B2 | estimated | **2** | 2 | 2.00 | 0.81 | 0.60 | 0.30 | 0.81 | 1.00 | 0.91 | 0.67 |
| H1-C | oracle | 2 | 4 | 4.00 | 0.71 | 0.75 | 0.65 | 0.71 | 1.00 | 0.89 | 0.00 |
| H1-C | estimated | 2 | 4 | 2.00 | 0.74 | 0.77 | 0.62 | 0.74 | 1.00 | 0.77 | 0.00 |
| H1-D1 | oracle | 2 | 2 | 2.00 | 0.63 | 0.63 | 0.50 | 0.63 | 1.00 | 0.67 | 0.14 |
| H1-D1 | estimated | 3 | 2 | 3.00 | 0.62 | 0.65 | 0.45 | 0.62 | 1.50 | 0.96 | 0.00 |
| H1-D2 | oracle | **3** | 3 | 5.50 | 0.43 | 0.47 | 0.73 | 0.43 | 1.50 | 0.91 | 0.09 |
| H1-D2 | estimated | 2 | 3 | 2.00 | 0.73 | 0.74 | 0.47 | 0.73 | 1.00 | 0.70 | 0.06 |
| H1-E | oracle | 2 | 2 | 2.00 | 0.81 | 0.82 | 0.72 | 0.81 | 1.00 | 0.84 | 0.00 |
| H1-E | estimated | 2 | 2 | 8.00 | 0.49 | 0.65 | 0.09 | 0.49 | 1.00 | 0.95 | 0.00 |

Estimated condition selects the reference count in 4 of 7 scenarios (H1-A, H1-B1, H1-B2, H1-E),
over-segments H1-D1 (3 against 2) and under-segments H1-C (2 against 4) and H1-D2 (2 against 3).
Before the background fix it selected the reference count in 0 of 7.

## Criteria on v3

* **H1-A**: still fails. Mean fragmentation is 1.00 against the baseline's 0.00, so the registered
  ">= 50% reduction" is not met (and cannot be, see the criterion defect above). Pixel purity is
  0.74, below the registered 0.8. Foreground recall 1.00 passes.
* **H1-B1**: now PASSES. FalseMergeRate 0.12 against a limit of 0.20; pair F1 0.66 against the
  baseline's 0.284. Before the background fix FalseMergeRate was 1.00 and it failed.
* **H1-B2**: still makes a confident claim over separated supports (FalseMergeRate 0.67, coverage
  0.81, `uncertain_modes: false`). The criterion has no numeric threshold, so this is a
  qualitative failure, not a measured one.
* **H1-C**: detects 2 modes against a reference of 4 in both conditions. Not achieved.
* **H1-D**: oracle distinguishes the bodies in D1 and D2; estimated over-segments D1 (3 against 2)
  and under-segments D2 (2 against 3).
* **H1-E**: untestable; the renderer is a rigid translation.

## Observation that is not explained yet

On H1-A, H1-D1 and H1-E the estimated condition now scores better than the oracle condition on
coverage or pair F1 (H1-A: 0.63 and 0.70 estimated against 0.47 and 0.54 oracle). Exact flow should
be an upper bound on an estimated one. Two candidate explanations are untested: the oracle field is
piecewise constant with discontinuities exactly on the body boundary while the estimated field is
smooth across it, and the observation variances differ between the two conditions. Recorded as an
open item rather than explained away.

## Status

NO-GO stands, with different named criteria than the v2 verdict: H1-A's purity (0.74 against 0.8)
and its unsatisfiable fragmentation criterion. H1-B1 moves from fail to pass. The test seeds remain
unexecuted and the criteria amendment is still pending from the spec's author.

---

# v4: is the oracle condition an upper bound? (AG-AJ)

**Code path.** Trajectory label path; oracle controlled from this version onward.

## AG: the observation model each condition handed inference

`h1-obs-stats`, H1-A and H1-D2, dev seed 11:

| scenario | condition | observations | valid | zero weight | variance mean | variance median | variance min | variance max | weight mean | weight median | weight min |
|---|---|---|---|---|---|---|---|---|---|---|---|
| H1-A | oracle | 4800 | 4800 | 0 | 1.529 | 0.358 | 0.250 | 14.809 | 0.784 | 0.947 | 0.05 |
| H1-A | estimated | 4800 | 4800 | 0 | 1.529 | 0.358 | 0.250 | 14.809 | 0.784 | 0.947 | 0.05 |
| H1-D2 | oracle | 4800 | 4800 | 0 | 1.755 | 0.365 | 0.250 | 13.986 | 0.748 | 0.944 | 0.05 |
| H1-D2 | estimated | 4800 | 4800 | 0 | 1.755 | 0.365 | 0.250 | 13.986 | 0.748 | 0.944 | 0.05 |

Identical by construction after amendment v4.

Before v4 they were not. `scenarios.rs` sets `confidence = 1.0` on the truth field, and `from_flow`
derives weight and variance from that confidence, so the pre-v4 oracle handed inference variance
`sigma0^2 = 0.25 px^2` and weight `1.0` on every observation, against the estimated condition's
measured distribution above (variance up to 14.8 px^2, weight down to 0.05). Those figures are
derived from the code path and the scene's constant confidence, not measured, because the pre-v4
path no longer exists to measure.

## AH: which it was

It was a defect in the oracle construction, not a property of the layer formulation. Fixed by
amendment v4: the oracle condition uses truth flow values with the estimated condition's own
confidence, so variance, weight, observation count and validity are identical and the flow values
are the only difference.

## AI: behaviour at the body boundary

| scenario | condition | boundary pixels | mean flow step across the boundary | boundary pixels within 1 px of truth |
|---|---|---|---|---|
| H1-A | oracle | 300 | 5.717 px | 100% |
| H1-A | estimated | 300 | 0.837 px | 49.3% |
| H1-D2 | oracle | 456 | 5.614 px | 100% |
| H1-D2 | estimated | 456 | 0.504 px | 45.4% |

The oracle's flow is piecewise constant with a ~5.7 px discontinuity between adjacent pixels. The
estimated field spreads the same change over several pixels: its step between adjacent boundary
pixels is 0.5-0.8 px, and at those pixels it is within 1 px of the truth only about half the time.
The two conditions are therefore fitting a step function in one and a ramp in the other. **The
explanation first offered for this - that a spatial prior prefers the ramp - is void: there is no
spatial term in the E-step at all** (`lambda_spatial` is declared in the config and never read; see
the config audit in `H1_DEV_STATUS.md`). The effect is currently unexplained. The candidate
explanation that survives is a mixture-likelihood one: under a single assigned mode a boundary
pixel's own flow is either on one side of the step or the other, and whichever mode it is assigned
to, the step puts a larger residual on it than the ramp does, which changes the responsibilities and
the coverage without any regularisation being involved. That candidate has not been measured.

## v4 table, controlled oracle, dev seed 11

| scenario | flow | modes | reference | covering components | coverage | pair F1 | object precision | object recall | mean fragmentation | pixel purity | FMR |
|---|---|---|---|---|---|---|---|---|---|---|---|
| H1-A | oracle | 2 | 2 | 2.00 | 0.66 | 0.72 | 0.53 | 0.66 | 1.00 | 0.74 | 0.00 |
| H1-A | estimated | 2 | 2 | 2.00 | 0.63 | 0.70 | 0.52 | 0.63 | 1.00 | 0.74 | 0.00 |
| H1-B1 | oracle | 2 | 2 | 2.00 | 0.54 | 0.59 | 0.40 | 0.54 | 1.00 | 0.79 | 0.20 |
| H1-B1 | estimated | 2 | 2 | 2.00 | 0.62 | 0.66 | 0.41 | 0.62 | 1.00 | 0.86 | 0.12 |
| H1-B2 | oracle | 2 | 2 | 2.00 | 0.77 | 0.60 | 0.32 | 0.77 | 1.00 | 0.87 | 0.61 |
| H1-B2 | estimated | 2 | 2 | 2.00 | 0.81 | 0.60 | 0.30 | 0.81 | 1.00 | 0.91 | 0.67 |
| H1-C | oracle | 2 | 4 | 4.00 | 0.69 | 0.74 | 0.65 | 0.69 | 1.00 | 0.89 | 0.00 |
| H1-C | estimated | 2 | 4 | 2.00 | 0.74 | 0.77 | 0.62 | 0.74 | 1.00 | 0.77 | 0.00 |
| H1-D1 | oracle | 2 | 2 | 2.00 | 0.69 | 0.68 | 0.52 | 0.69 | 1.00 | 0.94 | 0.10 |
| H1-D1 | estimated | 3 | 2 | 3.00 | 0.62 | 0.65 | 0.45 | 0.62 | 1.50 | 0.96 | 0.00 |
| H1-D2 | oracle | 2 | 3 | 2.00 | 0.63 | 0.63 | 0.47 | 0.63 | 1.00 | 0.70 | 0.15 |
| H1-D2 | estimated | 2 | 3 | 2.00 | 0.73 | 0.74 | 0.47 | 0.73 | 1.00 | 0.70 | 0.06 |
| H1-E | oracle | 2 | 2 | 2.00 | 0.83 | 0.84 | 0.72 | 0.83 | 1.00 | 0.92 | 0.00 |
| H1-E | estimated | 2 | 2 | 2.00 | 0.49 | 0.65 | 0.09 | 0.49 | 1.00 | 0.95 | 0.00 |

Controlling the observation model removes most of the inversion: the oracle is now better on H1-A
(0.66/0.72 against 0.63/0.70), H1-D1 (2 modes against 3, coverage 0.69 against 0.62) and H1-E
(0.83/0.84 against 0.49/0.65). It remains worse on H1-B1, H1-B2 coverage, H1-C and H1-D2, which is
consistent with the boundary measurement above rather than with an observation-model difference.

## AJ: can the oracle condition be called an upper bound?

No. After v4 the observation model is identical, so the two conditions are now a controlled
comparison, but the oracle's flow is a step function at object boundaries that no estimator
produces. Exact per-pixel flow is therefore
not an upper bound on what the layer model can score; it is a different input with different
statistics. The two conditions are reported as two tests: oracle measures the formulation with the
flow values removed as a source of error, estimated measures the whole chain on a field a flow
estimator can actually produce. Where the oracle scores lower, the reason is measurable (boundary
step 5.7 px against 0.5-0.8 px) and is recorded as a limitation of the oracle condition.

The v3 table, taken with the uncontrolled oracle, is superseded by the v4 table above.

---

# v5: the three outputs separated (P5, AK/AM/AN)

**Code path.** Trajectory label path; oracle controlled.

H1 now reports three counts that were previously collapsed into one: motion modes, support
components, and an evaluator-side physical-unit aggregation (`src/experiments/h1/outputs.rs`).
The aggregation joins support components that share a motion model and touch; articulated and
contact relations are not implemented yet, so H1-C cannot yet show one unit carrying three modes.
No per-pixel `physical_unit_id` is emitted: the spec forbids it, and the unit count carries the
grouping rule in a `method` field so it cannot be read as an identity claim. The evaluator fills
`reference_object_count` from the truth's distinct object ids, background included.

## Three-way counts, dev seed 11, both conditions

| scenario | flow | motion modes | support components | physical units | reference objects | unresolved pairs |
|---|---|---|---|---|---|---|
| H1-A | oracle | 2 | 2 | 2 | 2 | 1 |
| H1-A | estimated | 2 | 2 | 2 | 2 | 1 |
| H1-B1 | oracle | 2 | 4 | 4 | 3 | 3 |
| H1-B1 | estimated | 2 | 4 | 4 | 3 | 3 |
| H1-B2 | oracle | 2 | 3 | 3 | 3 | 2 |
| H1-B2 | estimated | 2 | 4 | 4 | 3 | 3 |
| H1-C | oracle | 2 | 2 | 2 | 2 | 1 |
| H1-C | estimated | 2 | 2 | 2 | 2 | 1 |
| H1-D1 | oracle | 2 | 4 | 4 | 3 | 2 |
| H1-D1 | estimated | 3 | 11 | 11 | 3 | 16 |
| H1-D2 | oracle | 2 | 3 | 3 | 3 | 2 |
| H1-D2 | estimated | 2 | 3 | 3 | 3 | 2 |
| H1-E | oracle | 2 | 4 | 4 | 2 | 3 |
| H1-E | estimated | 2 | 4 | 4 | 2 | 3 |

Reading: H1-A, H1-C and H1-D2 produce the right number of physical units in both conditions; their
failures are mode-count failures, not support-component failures. H1-B1, H1-B2 and H1-E split the
background into separate supports because the bodies cut it into disconnected regions, which the
aggregation counts as separate units: the "extra" units are background pieces, not fabricated
objects. H1-D1 estimated over-segments severely (11 supports, 16 unresolved pairs).

## AM: what the two remaining failures actually are

**H1-D1 over-segments: the extra components are background splits carried by a duplicated mode.**
Fitted modes, estimated: mode 0 `[-2.1289]` translation with support 498.3; mode 1
`[-0.0559]` with support 2562.5; mode 2 `[-0.0559]` with support 331.2. Modes 1 and 2 are
numerically identical to 1e-4, so the model count is 2 distinct, not 3. The background is split
across those two identical modes into two large supports (8572 and 5068 pixels) plus nine small
ones. Oracle on the same scene gives 2 modes, 4 supports, the background in one piece.

**H1-D2 under-segments: the missing piece is a motion mode, not a support component.** Components
are exactly right (3 supports: one background at 14816 pixels, two bodies at 1948 and 1880), and the
unit count equals the reference object count in both conditions. But both bodies are assigned to
one mode: mode 0 `[-0.9447]` carries support 522.8 while mode 1 `[-0.0822]` carries 2912.8, so the
two bodies' differing apparent motion under the camera is merged into a single affine translation
rather than resolved into two. Oracle shows the same structure with `[-1.2186]` and `[-0.0971]`.

So the two failures are different in kind: D1 is a duplicate-mode plus background-fragmentation
failure, D2 is a mode-resolution failure with correct supports. Neither is a support-component
failure, which is why the three-way report was needed.

---

# v6: the duplicate-mode defect (AR) and the re-reading of the unit counts

**Code path.** Trajectory label path; oracle controlled; merge tolerance 0.001.

## Re-reading recorded before anyone reads the unit counts as over-segmentation

H1-A, H1-C and H1-D2 produce the correct physical-unit count in both conditions, so their failures
are **mode-count failures, not support-component failures**. H1-B1, H1-B2 and H1-E exceed the
reference object count only because the bodies cut the background into disconnected pieces, so the
extra units are **background pieces, not fabricated objects**.

## AR: why a duplicate mode survives the coherence penalty

`mode_merge_tolerance_px` was `0.0`, so `merge_similar_modes` merged two modes only when their
predicted displacements were *exactly* equal in floating point. On H1-D1 estimated, modes 1 and 2
have affine coefficients identical to 1e-12 but not bit-identical, so they were never merged, and
the printed "2 of 3 distinct" was the only sign.

The spatial coherence penalty does not catch this. It measures fragmentation *within* each mode, and
the duplicate pair divides the background into two spatially coherent halves, one per mode: each
mode's own support is connected, so there is nothing for the penalty to charge.

Measured sensitivity, H1-D1 estimated, merge tolerance swept over five orders of magnitude:

| merge tolerance (px) | modes | support components | physical units | mean fragmentation | coverage | pair F1 | object precision |
|---|---|---|---|---|---|---|---|
| 0.0 (previous) | 3 | 11 | 11 | 1.50 | 0.62 | 0.65 | 0.45 |
| 1e-6 | 2 | 3 | 3 | 1.00 | 0.62 | 0.62 | 0.45 |
| 1e-3 | 2 | 3 | 3 | 1.00 | 0.62 | 0.62 | 0.45 |
| 0.05 | 2 | 3 | 3 | 1.00 | 0.62 | 0.62 | 0.45 |
| 0.2 | 2 | 3 | 3 | 1.00 | 0.62 | 0.62 | 0.45 |

The outcome is identical from 1e-6 to 0.2 px, so the value is not a tuned knob: any tolerance above
floating-point noise gives the same answer. `mode_merge_tolerance_px` is now `0.001` in both config
files, three orders of magnitude below the smallest measurable flow difference and far above the
1e-12 spread between the duplicates. Flagged explicitly because it is a threshold change: it fixes a
degenerate float-equality comparison, and the five-point sweep is the evidence that it is not fitted
to a metric.

## v6 table, dev seed 11, both conditions

| scenario | flow | motion modes | reference modes | support components | physical units | reference objects | coverage | pair F1 | object precision | fragmentation | pixel purity |
|---|---|---|---|---|---|---|---|---|---|---|---|
| H1-A | oracle | 2 | 2 | 2 | 2 | 2 | 0.66 | 0.72 | 0.53 | 1.00 | 0.74 |
| H1-A | estimated | 2 | 2 | 2 | 2 | 2 | 0.63 | 0.70 | 0.52 | 1.00 | 0.74 |
| H1-B1 | oracle | 2 | 2 | 4 | 4 | 3 | 0.54 | 0.59 | 0.40 | 1.00 | 0.79 |
| H1-B1 | estimated | 2 | 2 | 4 | 4 | 3 | 0.62 | 0.66 | 0.41 | 1.00 | 0.86 |
| H1-B2 | oracle | 2 | 2 | 3 | 3 | 3 | 0.77 | 0.60 | 0.32 | 1.00 | 0.87 |
| H1-B2 | estimated | 2 | 2 | 4 | 4 | 3 | 0.81 | 0.60 | 0.30 | 1.00 | 0.91 |
| H1-C | oracle | 2 | 4 | 2 | 2 | 2 | 0.69 | 0.74 | 0.65 | 1.00 | 0.89 |
| H1-C | estimated | 2 | 4 | 2 | 2 | 2 | 0.74 | 0.77 | 0.62 | 1.00 | 0.77 |
| H1-D1 | oracle | 2 | 2 | 4 | 4 | 3 | 0.69 | 0.68 | 0.52 | 1.00 | 0.94 |
| H1-D1 | estimated | 2 | 2 | 3 | 3 | 3 | 0.62 | 0.62 | 0.45 | 1.00 | 0.94 |
| H1-D2 | oracle | 2 | 3 | 3 | 3 | 3 | 0.63 | 0.63 | 0.47 | 1.00 | 0.70 |
| H1-D2 | estimated | 2 | 3 | 3 | 3 | 3 | 0.73 | 0.74 | 0.47 | 1.00 | 0.70 |
| H1-E | oracle | 2 | 2 | 4 | 4 | 2 | 0.83 | 0.84 | 0.72 | 1.00 | 0.92 |
| H1-E | estimated | 2 | 2 | 4 | 4 | 2 | 0.49 | 0.65 | 0.09 | 1.00 | 0.95 |

One of the three failures is removed: H1-D1 no longer over-segments (2 modes, 3 units, matching the
3 reference objects in both conditions). The remaining mode-count failures are H1-C (2 against 4)
and H1-D2 (2 against 3), and the articulation work in amendment v5 addresses H1-C.

---

# v7: what H1-C can and cannot test (AS), and the H1-D2 merge mechanism (AT)

**Code path.** Trajectory label path; oracle controlled.

## AS: H1-C renders translations, not a joint

`scenarios.rs::Ellipse` carries `cx, cy, rx, ry, object, mode, vel, color, texture`. There is no
orientation and no angular velocity, and the render loop only ever translates a body
(`cx = b.cx + b.vel[0] * t`), with one special case for H1-E's horizontal stretch. No body rotates.

H1-C renders three ellipses that share `object: 1` and move as `[3, 0]`, `[3, 3]` and `[3, -3]`.
Their relative motions are `[0, 3]` and `[0, -3]`: opposite directions along the same axis, plus the
third part static relative to the first. That is not a revolute joint (no rotation exists to
estimate), and it is not a prismatic joint either (one prismatic joint has one axis and one sign;
these parts move in opposite directions along one axis). The honest description is **one object with
three independently moving parts**, which is a rigid-part hierarchy, not a kinematic joint.

Consequence: fitting either joint family to H1-C would exercise machinery the scene cannot test.
The answer to AS is (iii): articulation is untested until the renderer gains rotation, and H1-C's
"one articulated physical unit" claim is not supported by the scene as rendered.

## AT: the H1-D2 merge is a velocity gradient, not a failure to fit

Per-component reconciliation, H1-D2, dev seed 11, with each component's own truth flow and its
mode's prediction at that component's centroid:

| condition | component | pixels | mode | truth flow mean | mode flow at centroid | truth objects |
|---|---|---|---|---|---|---|
| estimated | 0 | 14816 | 1 | [-0.20, 0.00] | [-0.04, 0.00] | [0, 1, 2] |
| estimated | 1 | 1948 | 0 | [-1.64, 0.00] | [-2.95, 0.01] | [0, 1] |
| estimated | 2 | 1880 | 0 | [-1.97, 0.00] | [-4.94, 0.01] | [0, 2] |
| oracle | 0 | 15364 | 1 | [-0.25, 0.00] | [-0.04, 0.00] | [0, 1, 2] |
| oracle | 2 | 1680 | 0 | [-1.99, 0.00] | [-4.94, 0.00] | [2, 0] |
| oracle | 1 | 1600 | 0 | [-1.64, 0.00] | [-3.04, 0.00] | [1, 0] |

Both bodies' pixels go to **mode 0**, and that mode predicts `-2.95` at one body's centroid and
`-4.94` at the other's. One affine cannot hold two velocities, but it does not have to: its linear
terms supply the difference exactly. Mode 0's affine is
`[-0.0152, -0.0310, -0.9447, ...]`, and the two centroids differ by `dx = 60`, `dy = 35` px, so the
predicted difference is `a0*60 + a1*35 = -0.912 - 1.085 = -2.00 px`, which is precisely the gap
between the two bodies' true velocities. The model explains two spatially separated objects moving
2 px apart as one layer with a velocity gradient, and BIC prefers that (2 extra linear parameters
already inside the affine) over a third mode (7 more parameters).

The same mechanism explains H1-C. Its fitted part mode is
`[0.0004, 0.0026, 2.7835, -0.1144, -0.0058, 10.5019]`: the `u` translation is 2.78 px, and the `v`
component varies with `x` through `a3 = -0.1144 px/px`, which spans the limbs' `+3` and `-3` as a
gradient across the 160 px frame. All three parts, and the whole of the frame's width, are one
mode's support.

So the two remaining mode-count failures are the same failure: **an affine mode absorbs spatially
separated, distinct motions as a velocity gradient.** It is a property of the layer formulation, not
of the flow estimate (both conditions show it), and it is the mirror image of the H1-B case the
criteria do cover (separate supports sharing one motion must stay separate); nothing in the
registered criteria tests one mode spanning separate supports with different motions.

---

# v8: the gradient-absorption finding (AU), and whether connectedness can repair it (AV/AW)

**Code path.** Trajectory label path; oracle controlled.

## AU: named finding — an affine mode absorbs separated motions as a velocity gradient

An affine motion model has six parameters, two of which are linear in position. A single mode can
therefore fit two spatially separated supports whose velocities differ by `d` pixels across a
centroid separation `(dx, dy)` without adding a mode, provided `a0*dx + a1*dy = d`.

Measured, H1-D2, dev seed 11, estimated condition: mode 0's affine is
`[-0.0152, -0.0310, -0.9447, ...]`, the two bodies' centroids are `dx = 60`, `dy = 35` px apart, and
`a0*60 + a1*35 = -0.912 - 1.085 = -2.00 px`, against a true velocity difference of 2.00 px between
the bodies rendered at `-3` and `-5` px/frame. The mode predicts `-2.95` at one body's centroid and
`-4.94` at the other's. The oracle condition shows the same structure (`-3.04` and `-4.94`), so this
is a property of the layer formulation, not of the flow estimate.

The same mechanism explains H1-C: its part mode is
`[0.0004, 0.0026, 2.7835, -0.1144, -0.0058, 10.5019]`, where `a3 = -0.1144 px/px` spans the limbs'
`+3` and `-3` vertical velocities across the frame width, and all three parts land on one mode.

Model selection prefers this because the two linear coefficients are already inside the affine,
while a third mode costs seven parameters. It is not a fitting failure: the merge is the cheaper
explanation under BIC.

**Why this was invisible.** The registered criteria test the opposite case. H1-B1 and H1-B2 ask that
separate supports sharing one motion stay separate. No registered criterion tests one mode spanning
separate supports with *different* motions, which is the case that fails here. That gap, not a
missing measurement, is why the failure went unrecorded until the per-component reconciliation.

## AV: does connectedness discriminate the failure from the legitimate case?

For every mode in every scenario and both conditions: the disconnected support pieces it spans, their
sizes, and the truth object each piece sits on (`mode_pieces` in the run output).

| scenario | condition | mode | pieces | largest share | piece sizes | truth objects per piece |
|---|---|---|---|---|---|---|
| H1-D2 | estimated | 0 | 2 | 0.51 | 1948, 1880 | 1, 0 |
| H1-D2 | oracle | 0 | 2 | 0.51 | 1680, 1600 | 0, 1 |
| H1-C | estimated | 0 | 1 | 1.00 | 4692 | 1 |
| H1-C | oracle | 1 | 2 | 1.00 | 4180, 4 | 1, 1 |
| H1-B1 | estimated | 0 | 5 | 0.52 | 1440, 1276, 52, 16, 8 | 0, 0, 0, 0, 0 |
| H1-B1 | oracle | 0 | 3 | 0.49 | 1212, 1204, 36 | 0, 0, 0 |
| H1-B2 | estimated | 0 | 6 | 0.90 | 3072, 248, 56, 24 | 0, 0, 0, 0 |
| H1-B2 | oracle | 0 | 4 | 0.89 | 2696, 312, 24, 4 | 0, 1, 0, 0 |
| H1-D1 | estimated | 0 | 16 | 0.51 | 1740, 1600, 8, 4 | 0, 0, 0, 0 |
| H1-D1 | oracle | 0 | 14 | 0.50 | 1680, 1572, 28, 16 | 0, 2, 0, 0 |
| H1-E | estimated | 0 | 4 | 0.90 | 2568, 164, 108, 4 | 0, 1, 0, 0 |
| H1-E | oracle | 0 | 2 | 0.90 | 3452, 384 | 0, 1 |

Reading:

* **H1-D2 is discriminated.** It is the only case where a mode spans two *comparable* pieces
  (largest share 0.51) sitting on *different* truth objects, in both conditions. That is exactly the
  signature of one mode absorbing two bodies.
* **The legitimate background cases are not flagged** by a comparable-pieces rule: B1, B2, D1 and E
  split the background into pieces that all sit on object 0, or into one large piece plus pieces of
  4-384 px.
* **H1-C is not addressable by connectedness at all.** Its three parts overlap into one connected
  union (torso `cx=80, rx=26` spans x 54-106; the limbs at `cx=56` and `cx=104` with `rx=10` sit
  inside that span), so there is no disconnected piece to separate. C's merge is a gradient absorbed
  *within* a connected region.

So connectedness discriminates the D2 case from the background case only with a relative-size
condition (second piece at least ~20% of the largest), and it cannot touch the C case.

## AW: the conditional form, and what it would and would not buy

The conditional rule as specified — a mode may span pieces separated by occlusion but not pieces
separated by a different object — would fire on H1-D2 in both conditions and on no other run except
tiny pieces of 4-384 px in B2, D1 and E. Without a size condition it fires on 5 of 14 runs, four of
them on pieces of a handful of pixels, so the occlusion channel needs a registered size criterion
before it is enforced. With one, it fixes H1-D2 and leaves H1-C untouched, because C's failure is
connected-region gradient absorption rather than a disconnected support.

Conclusion for the multi-channel framework: this is the first place where an occlusion channel buys
something the motion channel cannot, and it is worth implementing for the D2 class. It is not a
repair for H1-C, and H1-C's case would need a bound on a mode's velocity gradient relative to its
own spatial extent, which is a new parameter and is not implemented.

## AX: H1-C cannot test articulation as rendered

The renderer carries no orientation and no angular velocity, and translates every body. H1-C renders
three parts of one object moving `[3, 0]`, `[3, 3]` and `[3, -3]`; the relative motions are `[0, 3]`
and `[0, -3]`, which is neither a revolute joint nor a single prismatic joint. H1-C's claim to be
"one articulated physical unit" is therefore a **scene limitation**, not a candidate failure, and
articulation stays untested until the renderer carries rotation, which is a scene change requiring
an amendment that invalidates H1-C's current numbers.

---

# v9: unit-level assignment accuracy (AY), and what the verdict is actually about (AZ)

**Code path.** Trajectory label path; oracle controlled. This is the table whose numbers v11 later traced to the trajectory path.

Counts say how many units there are. This section measures whether each unit is one surface and
whether each surface is one unit, which is the physical claim H1 exists to test. Per unit: the
fraction of its pixels on its majority truth object (purity). Per truth object: the fraction of its
pixels in its dominant unit, and the number of units holding at least 1% of its pixels.

| scenario | condition | unit (pixels, purity, majority object) | truth object (pixels, dominant-unit share, units covering >= 1%) |
|---|---|---|---|
| H1-A | oracle | u0 16040 p 0.96 o0; u1 2604 p 0.53 o1 | o0 16564 dom 0.93 units 2; o1 2080 dom 0.66 units 2 |
| H1-A | estimated | u0 16140 p 0.95 o0; u1 2504 p 0.52 o1 | o0 16564 dom 0.93 units 2; o1 2080 dom 0.63 units 2 |
| H1-B1 | oracle | u0 16192 p 0.95 o0; u2 1212 p 0.60 o0; u3 1204 p 0.60 o0 | o0 16844 dom 0.91 units 3; o1 900 dom 0.54 units 2; o2 900 dom 0.54 units 2 |
| H1-B1 | estimated | u0 15852 p 0.96 o0; u2 1440 p 0.56 o0; u1 1276 p 0.63 o0 | o0 16776 dom 0.90 units 3; o2 900 dom 0.71 units 2; o1 900 dom 0.53 units 2 |
| H1-B2 | oracle | u0 15608 p 0.97 o0; u1 312 p 1.00 o0 | o0 15416 dom 0.98 units 2; o2 428 dom 1.00 units 1; o1 100 dom 1.00 units 1 |
| H1-B2 | estimated | u0 15232 p 0.97 o0; u1 248 p 1.00 o0 | o0 15107 dom 0.98 units 2; o2 350 dom 1.00 units 1; o1 87 dom 1.00 units 1 |
| H1-C | oracle | u0 14456 p 0.92 o0; u1 4180 p 0.65 o1 | o0 14722 dom 0.90 units 2; o1 3914 dom 0.69 units 2 |
| H1-C | estimated | u0 13952 p 0.93 o0; u1 4692 p 0.62 o1 | o0 14722 dom 0.88 units 2; o1 3922 dom 0.74 units 2 |
| H1-D1 | oracle | u0 14408 p 0.95 o0; u1 1680 p 0.51 o0; u2 1572 p 0.54 o2 | o0 15232 dom 0.90 units 3; o1 1236 dom 0.67 units 2; o2 1204 dom 0.71 units 2 |
| H1-D1 | estimated | u0 15244 p 0.94 o0 | o0 14320 dom 1.00 units 1; o2 498 dom 1.00 units 1; o1 438 dom 1.00 units 1 |
| H1-D2 | oracle | u0 15364 p 0.94 o0; u2 1680 p 0.60 o0; u1 1600 p 0.55 o1 | o0 16184 dom 0.89 units 3; o1 1252 dom 0.70 units 2; o2 1208 dom 0.55 units 2 |
| H1-D2 | estimated | u0 14816 p 0.96 o0; u1 1948 p 0.55 o1; u2 1880 p 0.61 o0 | o0 16184 dom 0.87 units 3; o1 1252 dom 0.85 units 2; o2 1208 dom 0.61 units 2 |
| H1-E | oracle | u0 12664 p 0.96 o0; u1 3452 p 0.72 o1; u3 2144 p 1.00 o0 | o0 15624 dom 0.78 units 4; o1 3020 dom 0.83 units 2 |
| H1-E | estimated | u0 15760 p 0.91 o0; u1 2568 p 0.58 o1 | o0 15352 dom 0.93 units 2; o1 2984 dom 0.50 units 2 |

## What the numbers say

The background unit is clean: purity 0.91-0.97 in every run. The body units are not. A body's unit
has purity 0.51-0.72, meaning roughly a third to a half of the pixels it claims are background, and
the body itself is split: only 0.50-0.85 of a body's pixels land in its dominant unit, with the rest
in the background unit. Every body object is covered by two units in 12 of 14 runs; the exceptions
are H1-B2, where the bodies are rendered without texture and therefore produce almost no motion
evidence at all.

H1-D1 estimated is the mirror image: one unit covers the background at purity 0.94 and the two
bodies each get their own unit at dominant-unit share 1.00, but their units are small (498 and 438
pixels) and the background unit holds 15244 pixels, so the assignment is clean while the mode count
is what failed earlier.

## AZ: the verdict is not only a mode-count verdict

The unit counts match the reference object count in H1-A, H1-C, H1-D1 and H1-D2, but matching counts
does not mean the assignment is right. At pixel level, a body's own unit contains roughly half
background and roughly a third of the body sits in the background's unit. So:

* **The physical claim is not satisfied.** One surface is still fragmented (a body's pixels split
  across two units) and units are not one-surface (body units half background). That is measured
  directly here, for the first time in this experiment, and it is the number the verdict should have
  rested on from the beginning.
* **The NO-GO therefore stands on both grounds**: the mode-count failures (H1-C, H1-D2) and the
  unit-assignment failures above.
* **But the registered criterion for the physical claim is the one that is unsatisfiable** (H1-A's
  fragmentation reduction against a baseline already at 0.00). So the physical claim has never been
  measured by a valid registered criterion: the unsatisfiable criterion is why a real failure of the
  physical claim went unmeasured, not why it was absent.
* **The correct reading of the verdict**: NO-GO, with the physical claim failing on unit-level
  assignment accuracy (body units 0.51-0.72 purity, body pixels split across two units) and the
  mode-count claim failing on H1-C and H1-D2 through the gradient-absorption mechanism. It is not a
  refutation of the layer formulation; it is a measured failure of both claims at this resolution
  with this observation model.

---

# v10: the declared spatial term, implemented and measured (BQ-BU)

**Errata (added after v11).** The explanation given in this section for the flat `lambda_spatial`
sweep - that the label field was already at a minimum of the combined objective - is **superseded**.
The sweep was flat because neither the E-step term nor the label ICM runs on the trajectory path,
which is the default. The numbers below are unchanged and correct; the reasoning is not. See v11.
The original text is kept so the record shows what was believed at the time and what replaced it.

`lambda_spatial` is live for the first time. The E-step now carries the neighbour potential
`(lambda_spatial/4) * sum over 4 neighbours of (1 - w_rs) * q_neighbour[k]`, with the registered
normalisation for `w_rs`, and the same potential is applied to the label field by five ICM sweeps,
because the pixel labels are assigned separately from the E-step and would otherwise never see it.
The criterion sees the same objective: the log-likelihood used by BIC now includes the pairwise
energy, so mode selection maximises the function the assignment optimises.

## Sensitivity to lambda_spatial (BS), H1-A estimated, dev seed 11

| lambda_spatial | modes | units | frame assigned | unit purities |
|---|---|---|---|---|
| 0.25 | 2 | 2 | 97.1% | 0.95, 0.52 |
| 0.5 | 2 | 2 | 97.1% | 0.95, 0.52 |
| 1.0 | 2 | 2 | 97.1% | 0.95, 0.52 |
| 2.0 | 2 | 2 | 97.1% | 0.95, 0.52 |
| 4.0 | 2 | 2 | 97.1% | 0.95, 0.52 |

Flat across a 16-fold range. 1.0 stays because it is the declared value; nothing is chosen from
the sweep.

## Full table with the spatial term live (BT)

| scenario | condition | modes | components | units | coverage | pair F1 | unit purities (largest first) |
|---|---|---|---|---|---|---|---|
| H1-A | oracle | 2 | 2 | 2 | 0.66 | 0.72 | 0.96, 0.53 |
| H1-A | estimated | 2 | 2 | 2 | 0.63 | 0.70 | 0.95, 0.52 |
| H1-B1 | oracle | 2 | 3 | 3 | 0.52 | 0.59 | 0.95, 0.60, 0.61 |
| H1-B1 | estimated | 2 | 3 | 3 | 0.62 | 0.66 | 0.96, 0.55, 0.61 |
| H1-B2 | oracle | 2 | 4 | 4 | 0.76 | 0.60 | 0.96, 0.38, 1.00 |
| H1-B2 | estimated | 2 | 4 | 4 | 0.80 | 0.60 | 0.97, 1.00, 1.00 |
| H1-C | oracle | 2 | 2 | 2 | 0.69 | 0.74 | 0.92, 0.65 |
| H1-C | estimated | 2 | 2 | 2 | 0.74 | 0.77 | 0.93, 0.62 |
| H1-D1 | oracle | 2 | 3 | 3 | 0.62 | 0.62 | 0.94, 0.54, 0.52 |
| H1-D1 | estimated | 2 | 3 | 3 | 0.67 | 0.66 | 0.95, 0.52, 0.53 |
| H1-D2 | oracle | 2 | 3 | 3 | 0.63 | 0.63 | 0.94, 0.60, 0.55 |
| H1-D2 | estimated | 2 | 3 | 3 | 0.73 | 0.74 | 0.96, 0.55, 0.61 |
| H1-E | oracle | 2 | 2 | 2 | 0.80 | 0.82 | 0.96, 0.72 |
| H1-E | estimated | 2 | 4 | 4 | 0.51 | 0.65 | 0.90, 0.57, 1.00 |

Body-unit purity is unchanged at 0.52-0.62. Some structure moves: H1-B1 estimated goes from 4 units
to 3, H1-E oracle from 4 components to 2, H1-D1 estimated redistributes its two body units from
dominant-share 1.00 to purities 0.52 and 0.53. The bleed does not move.

## Why the spatial term cannot fix it

At the pixels in question the data cost difference between the two modes is of order
`16 / 0.25 = 64` (a 4 px flow difference at variance `sigma0^2 = 0.25`), while the neighbour reward
is at most `lambda * (1 - w)` per neighbour, about 2 at the largest registered lambda. The label
field is therefore already a minimum of the combined objective: no value of lambda moves those
labels, which is why the sweep is flat. The mislabelling is not a free choice the spatial term could
have corrected; it follows from the flow values themselves in the boundary band, where the estimated
field ramps between the two motions and the oracle's step assigns each pixel to whichever side it
falls on.

That is a finding about the formulation as implemented: a first-order neighbour potential cannot
repair a label field whose errors come from continuous boundary-band flow values, and the two
constructions that failed before it failed for the same underlying reason.

## BU: scene difficulty, recorded as a limitation

Mean normalised boundary strength, dev seed 11: the body silhouette stands at 0.765-0.795 against
0.233-0.427 in the body interior and 0.457-0.463 in the background. That is about 1.8-3.3 times the
body's own texture and 1.65-1.74 times the background. **No natural-image reference exists in this
tree, so no comparison against real imagery is claimed.** The numbers say the renderer's texture is
aggressive relative to its silhouettes; whether that makes the scenes harder than reality is not
measured here.

---

# v11: unit-purity audit (BV-BX) — the labels are not what the metrics assumed

**The physical-claim verdict rests on a unit-purity metric that was under audit while it was written.
What the audit found is that the numbers are correct and the mechanism behind them is not the one
described in v9/v10. The corrected account is below; the v9 numbers stand, the v9 explanation does
not.**

## BV: the pixel trace

H1-A estimated, pixels that are counted as background inside the body's unit, traced individually
(`H1_TRACE=1`). Every sampled pixel looks like this:

| pixel | truth | unit (unit's majority object) | label mode | cost argmin | flow | sigma | cost of mode 0 / mode 1 |
|---|---|---|---|---|---|---|---|
| (37,39) | 0 | 1 (object 1) | 0 | 1 | [0.02, 0.08] | 0.39 | 7.6 / 0.0 |
| (40,39) | 0 | 1 (object 1) | 0 | 1 | [-0.00, 0.00] | 0.38 | 7.7 / 0.0 |
| (48,39) | 0 | 1 (object 1) | 0 | 1 | [-0.07, -0.01] | 0.40 | 7.9 / 0.0 |

The label is not the per-pixel cost argmin. These pixels are background, their flow is background,
the background mode's cost is zero and the body mode's cost is about 8, and yet they carry the
body's mode. So the label did not come from the per-pixel assignment at all.

## The step that puts them there

The default configuration uses `use_trajectories = true`, so the labels come from
`support_components::build_from_labels` via the trajectory path, not from `build_components`. A
trajectory seeded inside the body carries the body's mode label to every pixel in its seed cell,
including background pixels it passes through. The per-pixel cost comparison never runs on that
path.

Two consequences, both measured:

* The spatial neighbour potential added in v10 was applied in `build_components` and by the label
  ICM, neither of which runs when trajectories are active. **The flat lambda sweep in v10 was
  therefore flat because the code never executed, not because the label field was at a minimum of
  the combined objective.** The cost analysis in v10 was incomplete, and this is the outcome the
  review named as most informative: the labels are genuinely not where I assumed.
* The unit-purity numbers in v9 are real, and they are produced by the trajectory path.

## BX: the corrected physical claim

Trajectories on (the default) against off, dev seed 11, units and their purities:

| scenario | condition | trajectories on | trajectories off |
|---|---|---|---|
| H1-A | oracle | 2 units, 0.96, 0.53 | 2 units, 0.99, 0.91 |
| H1-A | estimated | 2 units, 0.95, 0.52 | 2 units, 0.99, 0.84 |
| H1-B1 | oracle | 4 units, 0.95, 0.60, 0.60 | 3 units, 0.99, 0.87, 0.87 |
| H1-B1 | estimated | 4 units, 0.96, 0.56, 0.63 | 17 units, 1.00, 1.00, 1.00 |
| H1-B2 | oracle | 3 units, 0.97, 1.00, 1.00 | 2 units, 0.99, 0.47 |
| H1-B2 | estimated | 4 units, 0.97, 1.00, 1.00 | 4 units, 1.00, 1.00, 1.00 |
| H1-C | oracle | 2 units, 0.92, 0.65 | 2 units, 0.98, 0.93 |
| H1-C | estimated | 2 units, 0.93, 0.62 | 6 units, 1.00, 0.99, 0.81 |
| H1-D1 | oracle | 4 units, 0.95, 0.51, 0.54 | 3 units, 0.99, 0.89, 0.91 |
| H1-D1 | estimated | 3 units, 0.94, 1.00, 1.00 | 5 units, 1.00, 1.00, 1.00 |
| H1-D2 | oracle | 3 units, 0.94, 0.60, 0.55 | 3 units, 0.98, 0.91, 0.87 |
| H1-D2 | estimated | 3 units, 0.96, 0.55, 0.61 | 8 units, 1.00, 1.00, 1.00 |
| H1-E | oracle | 4 units, 0.96, 0.72, 1.00 | 2 units, 0.99, 0.95 |
| H1-E | estimated | 4 units, 0.91, 0.58, 1.00 | 6 units, 0.95, 1.00, 1.00 |

The corrected account of the physical claim: **the trajectory path trades purity for fewer units.**
Body-unit purity rises from 0.51-0.72 with trajectories to 0.81-1.00 without them, while the unit
count rises from 2-4 to 2-17. That is the fragmentation-versus-merging trade the experiment exists
to measure, and as implemented the trajectory half of the H1 thesis buys fewer, larger units at the
cost of units that are no longer one surface.

The physical claim is still not satisfied, and for a sharper reason than v9 stated: the trajectory
path, which is half the formulation under test, is what degrades the assignment.

---

# v12: the trajectory-consistency rule (BY-CB)

Registered at `70210d5` (amendment v9) before any number: a pixel takes a trajectory's mode only if
the pixel's own flow is consistent with that mode's prediction under the experiment's existing
chi-square standard, `d2 = (r_u^2 + r_v^2)/var <= boundary_chi2 = 5.991`, with `var` the same
construction `build_components` uses. A pixel that fails keeps its own per-pixel assignment.

## Pixels reassigned by the rule (BZ)

| scenario | condition | pixels reassigned of 19200 |
|---|---|---|
| H1-A | oracle | 1588 (8.3%) |
| H1-A | estimated | 1529 (8.0%) |
| H1-B1 | oracle | 404 (2.1%) |
| H1-B1 | estimated | 856 (4.5%) |
| H1-C | oracle | 1702 (8.9%) |
| H1-C | estimated | 2439 (12.7%) |
| H1-D2 | oracle | 1310 (6.8%) |
| H1-D2 | estimated | 1453 (7.6%) |

## Three-way comparison (CA)

Units and their purities, largest first: trajectories on / on + rule / off.

| scenario | condition | on | on + rule | off |
|---|---|---|---|---|
| H1-A | oracle | 2, 0.96, 0.53 | 2, 0.99, 0.91 | 2, 0.99, 0.91 |
| H1-A | estimated | 2, 0.95, 0.52 | 2, 0.99, 0.85 | 2, 0.99, 0.84 |
| H1-B1 | oracle | 4, 0.95, 0.60, 0.60 | 4, 0.95, 0.52, 0.52 | 3, 0.99, 0.87, 0.87 |
| H1-B1 | estimated | 4, 0.96, 0.56, 0.63 | 4, 0.98, 0.50, 0.52 | 17, 1.00, 1.00, 1.00 |
| H1-B2 | oracle | 3, 0.97, 1.00, 1.00 | 3, 0.97, 1.00, 1.00 | 2, 0.99, 0.47 |
| H1-B2 | estimated | 4, 0.97, 1.00, 1.00 | 4, 0.97, 1.00, 1.00 | 4, 1.00, 1.00, 1.00 |
| H1-C | oracle | 2, 0.92, 0.65 | 2, 0.96, 0.88 | 2, 0.98, 0.93 |
| H1-C | estimated | 2, 0.93, 0.62 | 4, 1.00, 0.94, 0.75 | 6, 1.00, 0.99, 0.81 |
| H1-D1 | oracle | 4, 0.95, 0.51, 0.54 | 4, 0.95, 0.69, 0.73 | 3, 0.99, 0.89, 0.91 |
| H1-D1 | estimated | 3, 0.94, 1.00, 1.00 | 3, 0.98, 1.00, 1.00 | 5, 1.00, 1.00, 1.00 |
| H1-D2 | oracle | 3, 0.94, 0.60, 0.55 | 3, 0.97, 0.57, 0.87 | 3, 0.98, 0.91, 0.87 |
| H1-D2 | estimated | 3, 0.96, 0.55, 0.61 | 3, 0.98, 0.57, 1.00 | 8, 1.00, 1.00, 1.00 |
| H1-E | oracle | 4, 0.96, 0.72, 1.00 | 4, 0.96, 0.74, 1.00 | 2, 0.99, 0.95 |
| H1-E | estimated | 4, 0.91, 0.58, 1.00 | 5, 0.87, 0.67, 1.00 | 6, 0.95, 1.00, 1.00 |

## CB: what the rule buys

**It is a partial recovery, not a full one, and it is the first positive result about the trajectory
half of the thesis.** The rule keeps the unit counts at the trajectories-on level (2-5 units against
2-17 with trajectories off) while raising body-unit purity on 10 of 14 runs: H1-A 0.52 to 0.85, H1-C
estimated 0.62 to 0.75, H1-D1 oracle 0.51 to 0.69, H1-D2 oracle 0.55 to 0.87, H1-E estimated 0.58 to
0.67. It does **not** reach the trajectories-off purities in any scenario, and on H1-B1 estimated it
is worse than without the rule (0.56 to 0.50).

So the trajectory mechanism as implemented does add something - it keeps units few and large - and
the rule removes roughly half of the purity cost of that. It does not make the trajectory path
equivalent to the per-pixel path, and it does not close the physical claim: body units remain 0.50
to 1.00 pure rather than one surface each.

---

# v13: labels from the per-pixel assignment, trajectories as EM evidence only (CM-CQ)

Single change, as directed by the outside review: with `use_trajectories = true`, labels now come
from `build_components(modes, per-pixel observations)` instead of `build_from_labels(trajectories)`.
Trajectories still feed the EM fit. Nothing else changed: no new parameter, no threshold moved,
`from_flow()` untouched, the oracle path untouched, the chi-square 5.991 rule left in place though
unused on this path, `lambda_spatial` and the other absent channels untouched, no criterion amended,
test seeds unexecuted.

## CP: the trace, before the numbers

* The run prints `h1 label source: build_components(per-pixel obs)` on every invocation.
* Sampled pixels from `H1_TRACE=1` show `label == argmin_k cost(pixel, mode_k)`: H1-A estimated
  (63,44) truth object 0, label mode 0, argmin mode 0, costs [1.8, 1.9]; H1-A oracle (68,44) truth 0,
  label 0, argmin 0, costs [0.0, 7.6]; H1-B1 estimated (60,44) truth 1, label 1, argmin 1, costs
  [3.5, 1.3]. The label is the per-pixel cost minimum in every sampled case, which is what the
  trajectory path could not produce.

## CO: the four numbers, dev seed 11, v12 baseline against this change

| case | measure | v12 | now |
|---|---|---|---|
| H1-A estimated | body-unit purity | 0.52 | **0.84** |
| H1-A estimated | unit count | 2 | 2 |
| H1-B1 estimated | body-unit purity | 0.56 (0.50 with the rule) | **0.64 and 0.77** |
| H1-B1 estimated | FalseMergeRate | 0.12 | **0.00** |
| H1-A oracle | body-unit purity | 0.53 | **0.91** |
| H1-A oracle | coverage | 0.66 | 0.91 |
| H1-B1 oracle | body-unit purity | 0.60 | **0.87** |
| H1-B1 oracle | coverage | 0.52 | 0.88 |

Runtime, fit plus label construction per run of 8 frames: H1-A estimated 222 ms before, 210 ms after;
H1-B1 estimated 200 ms before, 198 ms after. About 26 ms per frame against the 44 ms reference
budget, and the change does not move it.

## CQ: which branch of the falsification table this is

H1-A purity 0.84 is inside the 0.75-0.90 target, H1-B1 estimated purity 0.64/0.77 is above the 0.56
floor, FalseMergeRate is 0.00 against the 0.20 limit, and both oracle cases improve rather than
regress. So the first branch applies: **the fix works.**

One number does not match the expectation attached to that branch: H1-B1 estimated now yields 7
units where the trajectories-on path gave 4. The falsification table treats a jump to 2-17 units as
evidence that trajectories stopped contributing to the EM fit. That is not what happened here: the
EM input is unchanged, and the mode counts are identical before and after on both oracle cases
(2 for H1-A, 2 for H1-B1). The extra units come from the label path, not the fit - per-pixel labels
fragment a body into more connected components than seed-cell ownership did. That is the cost side
of the same trade: the change recovers purity and gives back some of the unit-count benefit on this
scenario. It is reported rather than smoothed: unit counts are now 2 for H1-A and 7 for H1-B1
estimated, against 2 and 4 before.
