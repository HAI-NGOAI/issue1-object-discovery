# H1 protocol

**Preregistration. Written and committed at 2026-12-18 10:00 EET, before any run on the test
seeds.** Nothing in this file changes after the test split has been executed.

## Hypothesis

> Probabilistic motion layers combined with long-term point trajectories reduce the
> fragmentation of one physical surface without merging spatially separate objects that happen
> to share the same motion.

H1 does not implement or claim physical-unit discovery. A motion-model ID is never reported as a
physical object ID, and no `physical_unit_id` is emitted.

## Model

Observations: for each sampled point, position, time, flow `y_i`, RGB, forward-backward error,
confidence `w_i`, covariance `Sigma_i = (sigma0^2 + kappa * e_FB^2) I_2`, visibility status and
trajectory ID. Camera motion is removed with the repository's ego-motion model before fitting.

Latent assignment `z_i in {1..M}` with `p(y_i | z_i=k) = N(y_i; phi_k(x_i,t), Sigma_i + Sigma_k)`.
`q_ik` is uncertainty about which model explains an observation, never a mixture of hidden
surface velocities.

**Visibility rule (load-bearing).** One visible surface assignment per opaque pixel. Velocities of
occluded layers are never summed. Depth ordering is not invented from flow; it is recorded only
when visibility change or occlusion evidence supports it. At disocclusion boundaries an
`AmbiguitySet` is preserved instead of forcing an assignment.

Model families: **A** affine (6 parameters per layer-frame); **B** affine plus R smooth spatial
basis coefficients with `Omega_deform = sum ||c||^2 + eta * sum ||laplacian(phi)||_F^2`, R small and
configurable. The flexible model is selected only when held-out prediction improves; otherwise the
uncertainty is preserved and the affine model stands.

Regularisation: spatial edge weight `omega_ij = exp(-||I_i-I_j||^2/2 sigma_I^2) *
exp(-||y_i-y_j||^2/2 sigma_v^2)` and temporal edges along a reliable trajectory, with strengths
`lambda_s`, `lambda_t`, `lambda_d`. Optimiser: mean-field E-step with neighbour potentials plus
weighted regularised least-squares M-step (documented as an approximation; no exact global optimum
is claimed). Multi-start, deterministic tie-breaking, iteration cap, convergence tolerance,
minimum effective support, dead/empty component handling, covariance floors, and explicit
convergence logging. Reaching the iteration cap is not convergence.

Model selection: candidate `M in {1..M_max}` per family, BIC plus held-out log-likelihood on
blocked train/validation splits, `N_eff` from blocked effective-sample estimation (blocks of
`block_px` pixels and `block_frames` frames, fixed before testing), selection stability across
restarts, and `uncertain_M` when candidates are indistinguishable.

GPCA on trajectories is implemented as an optional comparison only; if it does not change the H1
comparison it is reported as such and left out of the primary path.

## Long-term point trajectories

Deterministic grid seeds (plus feature seeds), propagated by bilinear flow sampling. Validity from
forward-backward consistency, image bounds, visibility evidence, maximum displacement and
confidence. Failed observations are marked missing, never propagated as zero motion. Stored per
trajectory: id, observations, first/last frame, valid and missing counts, mean confidence,
forward-backward error, visibility history. Short-range versus long-range consistency and drift
are reported.

## Motion modes versus spatial support

Motion models may span disconnected supports. Output carries `motion_model_id`,
`support_component_id`, `posterior_confidence`, `visibility_status`, `ambiguity_status`, and
`physical_relationship = unresolved` where a physical decision is not supported. Sharing a motion
model never merges component IDs.

## Scenarios (deterministic renderers, evaluator-side ground truth)

* **H1-A** one rigid surface with heterogeneous appearance (texture patches, low-texture areas,
  noise), one object, one motion mode, per-frame visible mask, true flow.
* **H1-B1** two separated objects with exactly shared motion, independent masks and appearance,
  visible gap. The main false-merge control.
* **H1-B2** two objects, identical motion, no reliable visual boundary: abstention control.
* **H1-C** one articulated body with independently moving parts: multiple motion modes, one object.
* **H1-D1** static planar scene, moving camera. **H1-D2** static scene with multiple depths and
  lateral camera motion (parallax).
* **H1-E** one deforming body with a continuous known displacement field.

## Flow conditions

Both conditions run for every scenario: **oracle** (renderer true flow as the observation) and
**estimated** (RGB only, pyramidal Lucas-Kanade plus a dense interpolation, with forward-backward
error and confidence). The oracle condition is diagnostic and never replaces the RGB result.

## Seeds

```toml
development_seeds = [11, 13, 17, 19, 23, 29, 31, 37]
test_seeds = [101, 103, 107, 109, 113, 127, 131, 137, 139, 149]
```

Development seeds are used for debugging and tuning only. The test seeds are run once, after this
protocol is frozen, with no change to any threshold.

## Metrics (definitions fixed here)

* **Fragmentation** `F_j = #{support components c : IoU(c, G_j) >= tau_overlap}` with
  `tau_overlap = 0.2`; report mean, median, worst case, per object, and foreground coverage.
* **Pixel purity / overlap**: mean IoU, foreground precision, foreground recall, pixel purity,
  boundary F1.
* **False merging** on H1-B1 over foreground pixel pairs of different ground-truth objects,
  using **support-component** IDs: `FalseMergeRate`, pairwise precision/recall/F1, cross-object
  component merges. Deterministic pair sampling with a recorded sample size and seed.
* **Motion-mode accuracy**: estimated `M`, ground-truth mode count, ARI, VI, held-out residual.
  `M` is never scored as a physical-unit count.
* **Ambiguity calibration**: Brier score, expected calibration error, risk-coverage curve,
  selective risk at coverage {0.5, 0.7, 0.9}, abstention rate.
* **Trajectory quality**: mean and median length, valid observations per trajectory,
  forward-backward error, track fragmentation, drift, fraction valid over the configured window.
* **Runtime and memory** at 160x120: fitting time, trajectory time, total per-frame, p50/p95,
  peak RSS, modes evaluated, restarts and iterations; CPU model, OS, Rust version, profile, threads.

## Acceptance criteria (preregistered)

* **H1-A**: >= 50% reduction in mean fragmentation versus the SLIC baseline on the **estimated-flow**
  test run; mean pixel purity >= 0.8; no major loss of foreground coverage (foreground recall not
  below the baseline by more than 0.05); improvement consistent across seeds (>= 70% of test seeds
  show a reduction). Oracle-flow result reported separately.
* **H1-B1**: `FalseMergeRate <= 0.2`; pairwise F1 no worse than the baseline by more than 0.02;
  separated supports remain separate when the motion model is shared.
* **H1-B2**: no confident physical-unit claim where the observation is insufficient; unresolved
  is valid and expected.
* **H1-C**: multiple motion modes detected where parts genuinely move differently. No physical-unit
  count is evaluated.
* **H1-D**: camera-explained image motion is distinguished from evidence of independently moving
  objects; multiple parallax layers are permitted.
* **H1-E**: the flexible model improves held-out prediction over affine-only when deformation
  warrants it, or the system preserves uncertainty instead of forcing a rigid explanation.
* **Overall GO** only if H1-A passes, H1-B1 passes, H1-B2 fabricates no certainty, H1-C/D/E show no
  catastrophic failure of their stated objectives, results reproduce across test seeds, and
  runtime/memory are honestly reported. Otherwise **NO-GO** or **INCONCLUSIVE** with the exact
  failed criteria named. A passing test suite is not a GO.

## Runtime environment

To be recorded from the actual machine at run time: CPU model, thread count, OS, `rustc` version,
release profile. The development target is 160x120; a 50 ms per-frame figure is an objective, not
a claim.

## Known identifiability limitations

* Flow-based depth ordering is not identifiable; only visibility evidence is used.
* A homography explains planar camera motion only; parallax is expected in H1-D2 and is not a
  failure of the model.
* Two objects with identical motion and no visible boundary are not separable from motion alone;
  H1-B2 exists to make that explicit.
* Regularised latent mixtures make BIC approximate; held-out likelihood and stability are reported
  alongside it.

---

# Amendment v2, registered before any v2 run

**Registered at commit of this file, before v2 numbers exist.** v1's numbers stay in the repository
as history and are not evidence for or against the layer formulation.

## Why v2 exists: v1 is INCONCLUSIVE, not a failure

Measured on the fixed scenes (dev seed 11, estimated condition, `h1-calibration`):

| scenario | estimator error median (px) | estimator error mean (px) | separation the scenario asks for (px) |
|---|---|---|---|
| H1-A | 1.405 | 1.580 | 1.6 |
| H1-B1 | 1.254 | 1.473 | 1.2 |
| H1-B2 | 1.223 | 1.543 | 1.0 |
| H1-C | 1.256 | 1.536 | 1.1 |
| H1-D1 | 1.132 | 1.283 | 1.0 |
| H1-D2 | 1.248 | 1.399 | 1.4 |
| H1-E | 1.268 | 1.594 | 0.6 |

The reported observation sigma is 1.22 to 1.41 times the measured error and 65-71% of points fall
within one sigma (63% expected for a calibrated 2D Gaussian), so the uncertainty is honest. The
separations v1 asks the model to resolve are 0.6 to 1.6 px against a 1.13-1.41 px estimator error.
**v1 therefore cannot distinguish a model that fails to separate from a model that correctly
declines to separate motions below its own resolution.** That is why v1 is inconclusive for the
layer question, and why no verdict about the layer formulation may be drawn from it.

The one v1 result that does bear on the question: H1-A oracle, with exact flow, keeps two distinct
components (u-translation 2.229 at support 485.7 against 0.200 at support 4175.3). Representation
and separation both work above the resolution floor.

## What changes in v2, and nothing else

Scenario separations are raised to 3-5 px, which is 2-4 times the measured estimator error:

| scenario | v1 separation | v2 separation |
|---|---|---|
| H1-A | 1.6 | 4.0 |
| H1-B1 | 1.2 | 3.5 |
| H1-B2 | 1.0 | 3.0 |
| H1-C | 0.8 with ±1.1 in v | 3.0 with ±3.0 in v |
| H1-D1 | 1.0 | 3.5 |
| H1-D2 | 0.6 and 2.0 | 3.0 and 5.0 |
| H1-E | 0.6 | 3.0 |

Unchanged: the scenarios themselves, the metrics, the criteria, the oracle and estimated conditions,
the development seed set, and the frozen test seeds (101-149), which remain unexecuted.

Recorded caveats carried forward: H1-E's renderer produces a rigid translation, not a deformation,
so H1-E does not test the flexible family until a real deformation renderer exists. H1-B2 renders
both bodies with `texture: false`, so its interiors cannot produce flow by construction and B2 must
not be used as evidence about motion layers.

## v2 results (dev seed 11, recorded after the amendment above was committed)

| scenario | flow | modes | reference | covering components | coverage | pair F1 | object precision | object recall |
|---|---|---|---|---|---|---|---|---|
| H1-A | oracle | 3 | 2 | 4 | 0.47 | 0.54 | 0.47 | 0.47 |
| H1-A | estimated | 1 | 2 | 1 | 1.00 | 1.00 | 0.11 | 1.00 |
| H1-B1 | oracle | **2** | 2 | 2 | 0.53 | 0.59 | 0.40 | 0.53 |
| H1-B1 | estimated | 1 | 2 | 1 | 1.00 | 0.67 | 0.05 | 1.00 |
| H1-B2 | oracle | **2** | 2 | 2 | 0.76 | 0.60 | 0.33 | 0.76 |
| H1-B2 | estimated | 1 | 2 | 1 | 1.00 | 0.67 | 0.06 | 1.00 |
| H1-C | oracle | 2 | 4 | 4 | 0.71 | 0.75 | 0.65 | 0.71 |
| H1-C | estimated | 1 | 4 | 1 | 1.00 | 1.00 | 0.21 | 1.00 |
| H1-D1 | oracle | **2** | 2 | 2 | 0.63 | 0.63 | 0.50 | 0.63 |
| H1-D1 | estimated | 1 | 2 | 1 | 1.00 | 0.67 | 0.07 | 1.00 |
| H1-D2 | oracle | **3** | 3 | 5.5 | 0.43 | 0.47 | 0.73 | 0.43 |
| H1-D2 | estimated | 1 | 3 | 1 | 1.00 | 0.67 | 0.07 | 1.00 |
| H1-E | oracle | **2** | 2 | 2 | 0.81 | 0.82 | 0.72 | 0.81 |
| H1-E | estimated | 1 | 2 | 1 | 1.00 | 1.00 | 0.16 | 1.00 |

**Oracle:** five of seven scenarios now select the reference number of components (B1, B2, D1, D2, E),
H1-C selects 2 against 4, and H1-A selects 3 against 2. Coverage on the oracle condition is 0.43 to
0.81, well below the 0.89 the same model reached at 1.6 px separation, so larger motion costs
coverage.

**Estimated:** every scenario still selects one component covering the whole frame, with object
precision 0.05 to 0.21. The tracker now under-recovers the larger motion as well: on H1-A it returns
a mean of 2.58 px against a declared 4.00, i.e. 0.65 of the motion, where at 1.6 px it recovered
0.89.

---

# Amendment v3, registered before any v3 run

**Registered at commit of this file, before any v3 number exists.**

## Finding that forces v3

The background in every H1 scene is a smooth linear gradient with no spatial structure
(`scenarios.rs::background`), so the estimated flow field has no constraint on background pixels.
Measured on H1-A, estimated, dev seed 11, with the corrected flow estimator: background flow has
mean [1.269, -0.588], standard deviation 3.637 px and reported sigma 2.332 px against a true
[0.000, 0.000]. Inside the bodies the same field has median error 0.043 px.

The background covers the larger part of every frame. So the estimated condition through v1 and
pre-fix v2 was never a test of the layer formulation: it was a test of what the layer code does
when most of its input is unconstrained noise. This is a scene defect of the same kind as the
body-texture bug recorded in `H1_RESOLUTION_FINDING.md`.

## Consequence, registered now

No estimated-condition result from v1 or pre-fix v2 is evidence about the layer formulation.
That includes every estimated row in the v2 table in `H1_VERDICT.md`, which is retained only as
history. Only the oracle condition tested the formulation, because it uses the scenes' own
analytically rendered flow.

## What changes in v3, and nothing else

* `scenarios.rs` renders the background with spatial structure at a frequency well below Nyquist
  (0.03-0.11 cycles/px), pinned in world coordinates, so a static background is sampled at the
  same world position in every frame and a moving background would carry its texture with it.
  Bodies, their velocities, the truth fields, the metrics, the criteria, the development seeds and
  the frozen test seeds are unchanged.
* The estimated condition is re-run after the change and reported beside the oracle condition.

## What does not change

Thresholds are not touched. The test seeds 101-149 remain unexecuted. The registered criteria are
not amended: H1-A's fragmentation criterion is unsatisfiable as written (see `H1_VERDICT.md`,
registered-criterion defects) and replacement wording is pending from the spec's author.

---

# Amendment v4, registered before any v4 run

**Registered at commit of this file, before any v4 number exists.**

## Finding: the oracle condition was not a controlled comparison

`scenarios.rs` sets `confidence = 1.0` on every pixel of the truth flow field. `from_flow` derives
both the observation weight and the observation variance from that confidence:

    fb        = sqrt(-ln(conf) * 2 * sigma_fb^2)
    weight    = exp(-fb^2 / (2 * sigma_fb^2)).clamp(w_min, 1)
    variance  = sigma0^2 + kappa * fb^2

So with `conf = 1.0` everywhere the oracle condition handed inference variance
`sigma0^2 = 0.25 px^2` and weight `1.0` on every observation, while the estimated condition handed
it whatever its measured confidence implied. The two conditions therefore differed in the
observation model as well as in the flow values, and any comparison between them was uncontrolled.

## What changes in v4, and nothing else

The oracle condition uses the truth flow values with the estimated field's confidence for the same
frame pair. Variance, weight, observation count and the validity mask are then identical between
conditions by construction, and the only difference is the flow values themselves.

Unchanged: scenarios, bodies, velocities, truth, metrics, criteria, thresholds, development seeds.
The frozen test seeds 101-149 remain unexecuted. H1-A's fragmentation criterion remains
unsatisfiable as registered and is not amended here.

---

# Amendment v5, registered before any H1-C articulation run

**Registered at commit of this file, before any v5 number exists.** This amendment specifies the
joint-model family, the decision rule and the ambiguity output for the articulation work. It is
registered first so that H1-C's result cannot be a threshold fitted to H1-C.

## AQ: the joint model, specified before fitting

Two parts k = 1, 2 of one physical unit, each with a rigid motion. Two joint families are admitted,
and neither is a free-form merge:

* **Prismatic.** Both parts share a translation `t_common` (2 parameters) and an axis direction
  `a(phi)` (1 parameter); part k additionally has a signed displacement `s_k` along that axis (1
  parameter each). Parameters: 2 + 1 + 2 = **5 for two parts**, against **12** for two independent
  affine fits.
* **Revolute.** Both parts share a pivot `p` (2 parameters) and a translation (2 parameters); part
  k has a rotation `theta_k` about the pivot (1 parameter each). Parameters: 2 + 2 + 2 = **6 for two
  parts**, against 12.

Both joint families are strictly more constrained than two independent affine fits, so an
articulated hypothesis is never an over-parameterised explanation. With 4800 observations at the
160x120 development resolution (one per 2x2 pixel block) and the smallest part in H1-C carrying
several hundred, both families are supported by the data.

**Identifiability conditions, stated before running.** The prismatic family is identifiable only
when the two parts' relative displacement along the axis is non-zero. The revolute family's pivot is
not identifiable when both parts are pure translations; for pure translation the revolute family
degenerates towards the prismatic one with the pivot at infinity. H1-C's parts translate (u = 3 with
v = ±3), so the prismatic family is the one that can be identified there and the revolute family
cannot. If H1-C's articulation is not prismatic in the rendered motion, the honest outcome is
ambiguity, not a merge.

## AO: the decision rule, a comparison of hypotheses

For each adjacent pair of support components, under one observation model (same flow, same
variances, same weights):

* `H_separate`: the two existing independent affine fits restricted to those components'
  observations.
* `H_articulated`: the best joint fit over the same observations, minimised over both families.

Merge into one unit only when `BIC_separate - BIC_articulated > 10`. The margin is registered at
**10** because that is the standard "very strong evidence" boundary of the BIC scale, chosen before
any H1-C measurement and not fitted to one. No single statistic decides: both hypotheses are scored
on the same data with the same observation model, and the parameter counts enter through BIC.

## AP: ambiguity instead of a forced decision

When `|BIC_separate - BIC_articulated| <= 10`, the pair is emitted in an **AmbiguitySet**: the pair,
both BIC values, the difference, and `physical_relationship = unresolved`. Nothing is merged and
nothing is split. This is the first place in H1 where ambiguity is a first-class output rather than
a label on a decided pixel, and it is reported as a count and a list beside the unit count.

## Nothing else changes

Criteria are not amended. Thresholds other than the newly registered BIC margin are not touched.
The frozen test seeds 101-149 remain unexecuted.

---

# Amendment v6, registered before any Stage B run

**Registered at commit of this file, before any v6 number exists.**

## Framing: Stage B implements a declared term, it does not extend the model

The config audit (BF, `H1_DEV_STATUS.md`) found seven declared-and-unread fields. Four of them are
the multi-channel framework the spec requires: `lambda_spatial`, `sigma_intensity`,
`sigma_velocity`, `lambda_temporal`. H1 as run so far implemented a per-group motion mixture with no
spatial coupling, no intensity channel, no velocity channel, no temporal term and no ambiguity.
Stage B makes the declared spatial term live for the first time; it is not an addition to the model.
`lambda_spatial` keeps its registered value of 1.0 and is not fitted.

## Boundary strength

Per frame, luminance Sobel magnitude `g`. Normalised boundary strength `w = g / (g + g_med)`, where
`g_med` is the median Sobel magnitude **of that frame**. No constant is introduced: `w = 0.5` at the
median edge by construction and the map adapts per scene.

## Region growing, threshold swept and not chosen in advance

Regions are grown over the image by merging adjacent pixels while `min(w_i, w_j) < t`. `t` is
**swept** over `[0.3, 0.4, 0.5, 0.6, 0.7]` and every value is reported with its region count and its
unit-level assignment numbers. No value is chosen until the sweep is visible, and the sweep is
reported in full including the values that do worse.

## Motion prior and ambiguity

Each region takes its motion mode from the **summed posterior responsibility** of its pixels over
the fitted modes, not from a majority vote, so the posterior is preserved. A region whose top two
modes' shares fall within `ambiguity_margin` (0.15, declared from the start and unread until now) is
emitted with `AmbiguityStatus::Ambiguous` and counted, and its pixels are reported as unresolved
rather than assigned. The count of ambiguous regions is reported per scenario; it is the first time
the ambiguity path runs anywhere in H1.

## Also enabled

`use_boundary_test = true`: the boundary evidence test between adjacent modes is switched on, since
boundary evidence is now the point of the construction. Its effect on mode counts is reported
separately from the region change, so the two are not confounded.

## Nothing else changes

Criteria are not amended. No other threshold is touched. The frozen test seeds 101-149 remain
unexecuted. The E-step neighbour potential with the corrected sign
`(lambda_spatial / 4) * sum_neighbours (1 - w_rs) * q_neighbour[k]` is part of Stage B and is
reported separately from the region construction, so each can be measured on its own.

---

# Amendment v9, registered before any trajectory-consistency run

**Registered at commit of this file, before any v9 number exists.**

## Finding that forces v9

The unit-purity audit (v11 in `H1_VERDICT.md`) traced the body-unit bleed to the trajectory label
path: with `use_trajectories = true`, labels come from `build_from_labels`, and a trajectory seeded
inside a body carries that body's mode into every pixel of its seed cell, including background
pixels it passes through. Body-unit purity is 0.51-0.72 with trajectories and 0.81-1.00 without.

## The rule, parameter-free

A pixel may take a trajectory's mode only if the pixel's **own** flow is consistent with that mode's
prediction at that pixel. Consistency uses the experiment's existing evidence standard, not a new
threshold:

    r   = observed_flow(pixel) - mode_prediction(pixel)
    var = sigma_inflation^2 * sigma0_px^2 + covariance_floor     (the variance build_components uses)
    d2  = (r_u^2 + r_v^2) / var
    consistent  iff  d2 <= boundary_chi2 = 5.991                  (95%, 2 degrees of freedom)

`boundary_chi2` is the registered boundary-evidence threshold already used for mode merging; the
test is the same Mahalanobis form, so no new parameter is introduced.

A pixel whose flow contradicts the trajectory's mode keeps its own per-pixel assignment: the mode
that minimises `d2` at that pixel, under the same variance.

## Cases the rule must not break, stated before the run

* **A trajectory on a genuinely uniform surface** must still bind its pixels together: every pixel it
  covers has flow consistent with the mode, `d2 <= 5.991`, so all are retained.
* **A trajectory crossing a boundary** must not: pixels beyond the boundary have flow inconsistent
  with the mode, so they are reassigned to their own mode and no longer inherit the crossing
  trajectory's label.

## Reported

For trajectories whose seed cell is inside a body and whose path leaves it (and the reverse), the
number of pixels each claimed before the rule and after it. Then the three-way comparison: the
current trajectories-on table, the same with the rule, and trajectories off.

## Nothing else changes

Criteria are not amended. No other threshold is touched. Test seeds 101-149 remain unexecuted.

---

# Registration record: changes registered outside this protocol

Two changes were registered in the coordination messages and in `H1_DEV_STATUS.md` but were **not
written into this protocol at the time**, although code comments cited them as "amendment v7" and
"amendment v8". They are listed here with what was actually registered, when, and where. Nothing
below was backdated into a protocol section, because inserting a section now would make this
document claim a registration date it did not have.

| record | change | registered | where it was actually registered | commit that carries it |
|---|---|---|---|---|
| R7 | Stage B inverted construction: motion proposes the partition, an image edge is admitted as a boundary only where the two sides disagree in motion, with the separation measured in observation sigmas at the registered `boundary_chi2` | 18:41 EET | the coordination message to the reviewer and `H1_DEV_STATUS.md` ("Stage B, second construction") | `53941ce` |
| R8 | Neighbour potential in the E-step, `(lambda_spatial/4) * sum_neighbours (1 - w_rs) * q_neighbour[k]`, plus the same potential on the label field by ICM, and the pairwise energy included in the criterion's log-likelihood | 18:44 EET | the coordination message to the reviewer and `H1_DEV_STATUS.md` (v10 section of `H1_VERDICT.md` for the results) | `1b6beb6`, fixed in `049459c` |

Code comments that cited "amendment v7" and "amendment v8" now cite R7 and R8 instead.

---

# Amendment v10: frozen H1-A criterion and frozen test seed set

**Registered before any test seed runs. Owner-approved wording, 2026-12-19 13:34 EET.**

This amendment replaces the H1-A bullet of "Acceptance criteria (preregistered)" for the purposes of
the frozen run. The earlier bullet is not deleted; it is superseded for H1-A, and it stays in the
record as what was registered before.

## Frozen criterion, H1-A

Evaluated on the estimated-flow condition, over the frozen test seed set below, at the frozen commit
and configuration recorded in the same commit as this text.

| item | condition |
|---|---|
| dominant coverage | `candidate.coverage_fraction >= 0.8` |
| purity | `candidate.pixel_purity >= 0.8` |
| recall | `candidate.foreground_recall >= baseline.foreground_recall - 0.05` |
| stability | the four other items hold on at least 7 of the 10 seeds (70 per cent) |
| false merges | `candidate.false_merge_rate <= 0.2` |

Field mapping, stated so the criterion cannot drift: dominant coverage is `coverage_fraction`,
purity is `pixel_purity`, recall is `foreground_recall` against the SLIC baseline in `baseline`,
stability is counted per seed over the other four items, and false merges are `false_merge_rate`.
`largest_mode_share` is reported alongside coverage as supporting evidence and is not part of the
criterion. No other threshold is added and none is adjusted.

**Reported but not evaluated:** the mean fragmentation reduction of `candidate.mean_fragmentation`
against `baseline.mean_fragmentation`, per seed and averaged. The owner's frozen wording does not
include the earlier 50 per cent reduction clause, so this number no longer decides H1-A. It is
reported as a measured column because it is the quantity the experiment exists to measure, and it is
explicitly not a pass or fail line.

## Frozen test seed set

Ten seeds, the set already in `config.toml`: **101, 103, 107, 109, 113, 127, 131, 137, 139, 149**.
Not 101-149 as a contiguous range. Consistency is therefore 7 of these 10.

## What the verdict will and will not establish

It closes Issue 1's physical claim on the H1 synthetic scenes at 160x120 with the repository's own
renderer. It says nothing about real video, shadows, reflections, full occlusion, the main pipeline,
or any scene outside the seven H1 scenarios.
