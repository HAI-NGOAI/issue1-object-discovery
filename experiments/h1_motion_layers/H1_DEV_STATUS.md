# H1 development status

## Stage 0 headline finding

**The evidence can separate the two motions; the likelihood cannot see it.**

| measurement | H1-B1, seed 11 | meaning |
|---|---|---|
| separation between the two motion clusters | 3.01 px | the two motions are 3.01 px apart in the estimated flow |
| separation / tracker-propagated sigma | **0.82** | inside the uncertainty: the criterion correctly selects one motion |
| separation / within-cluster residual | **1.88** | outside the uncertainty: on the residual the data actually exhibits, the two motions are distinguishable |

The observation model claims 2.0 to 2.9 times more uncertainty than the data exhibits (reported
sigma 3.01 and 2.13 px against within-cluster spreads of 1.22 and 1.04 px). That gap, not the layer
formulation and not the criterion, is where H1 currently fails.

## Long-term point trajectories: implemented, and their contribution measured

`src/experiments/h1/trajectories.rs` builds point trajectories from a deterministic grid,
propagated by bilinear flow sampling with validity from image bounds, confidence and a maximum
displacement; failed observations are marked missing, never propagated as zero motion. In the
trajectory condition the trajectory is the unit of motion assignment: one latent per trajectory
across the frames it survives, which is what makes the temporal term a constraint.

H1-A, 8 development seeds, seed 11 shown and the range across seeds where it varies:

| Condition | trajectories | components | covering components | coverage | pair F1 | foreground precision | object modes | dominant mode share |
|---|---|---|---|---|---|---|---|---|
| oracle | no | 3 | 2 | 0.96 | 0.96 | 1.00 | 2 | 0.96 |
| oracle | yes | 3 | 2 | 0.94 | 0.95 | 1.00 | 2 | 0.94 |
| estimated | no | 66 | 33 | 0.56 | 0.52 | 0.11 | 4 | 0.58 |
| estimated | yes | 21-42 | 7-19 | 0.52-0.70 | 0.60-0.69 | 0.11-0.12 | 2-4 | 0.69 |

The trajectory term helps on the estimated condition: covering components fall from 33 to 7-19
and pair F1 rises from 0.52 to 0.60-0.69, with no change on the oracle condition where the flow
is already sound.

## Answer to the open question: what separates the 33 components

Not disconnected labelling. On estimated flow without trajectories the body's pixels are covered
by **4 distinct motion modes**, and the largest covers only **58%** of the object. The body is
being split by *mode assignment*, i.e. EM is fitting several statistically distinguishable
motions inside one body because the estimated flow inside it is noisy. The oracle condition shows
the contrast: 2 modes with the dominant one covering 96% of the object.

So the trajectory term is a partial fix (fewer pieces, better pairs) and the mode selection is
the real target: BIC prefers 4 modes for a single-motion body on estimated flow.

## A fix that failed, recorded

Merging modes whose predictions agree within 0.35 px on every observation produced a perfect
score on the headline metrics and was wrong: 1 covering component, coverage 1.00, pair F1 1.00,
but **foreground precision 0.11** and recall 1.00, because the merge collapsed the object's mode
into the background mode and labelled the whole frame as one support. This is exactly the failure
the specification warns about in section 10.2, a single large region scoring deceptively well on
coverage. The merge is disabled (`mode_merge_tolerance_px = 0.0`) and the negative result is kept
here rather than in a config default.

## Still to do before the test split

A mode-selection fix that survives the precision check (a spatial-support condition on merges, or
a minimum-support constraint that is not satisfied by noise inside one body); the
flexible-versus-affine held-out comparison on H1-E; ambiguity sets at disocclusion; calibration
and trajectory-quality metrics; runtime and memory; section-14 tests; section-15 diagnostics.

The protocol is unchanged and frozen (`H1_PROTOCOL.md`, commit fb72307). Test seeds unexecuted.

## Mode selection: two attempts, both measured, neither shipped

### Attempt 1 — spatial-coherence penalty inside the selection criterion

Each candidate `M` is scored as `BIC + lambda_coherence * penalty`, where the penalty is the
number of connected supports a mode needs beyond its first, computed from the hard assignment on
the observation grid. Result on H1-A estimated with trajectories: **no change**, still 4 modes,
19 covering components, coverage 0.68, pair F1 0.65, object precision 0.53, object recall 0.68.

### Attempt 2 — why it cannot work at this scale

Per-candidate scores on the same run:

| M | BIC | coherence penalty | score |
|---|---|---|---|
| 1 | 1633.75 | 28.00 | 1661.75 |
| 2 | -4787.84 | 17.00 | -4770.84 |
| 3 | -8527.66 | 10.00 | -8517.66 |
| 4 | -11169.51 | 8.00 | -11161.51 |

Each additional mode buys roughly 2600 to 3300 in BIC while the coherence penalty is 8 to 28, two
orders of magnitude smaller. Any coherence weight large enough to flip the selection would have to
be ~100x the likelihood gain, which is not a principled scale but a thumb on the balance. The
route is abandoned at the two-attempt limit rather than tuned.

The reason the likelihood keeps improving is upstream: with a fixed covariance floor of 0.25 the
model treats noisy flow inside one body as several genuinely distinct motions, and splitting
always fits better. The lever is the **observation noise model** (per-observation uncertainty that
reflects the actual flow error, and a covariance floor tied to it), not a fragmentation penalty.
That is where the next attempt should go.

### Answer to the open question about the trajectory term

The trajectory term raises recall (0.56 -> 0.68) and lowers precision (0.62 -> 0.53) because it
aggregates a trajectory's flow as its **mean over frames**. A trajectory that runs along the body
boundary averages body and background flow, its mean is intermediate, and it is then assigned to
the body mode, which pulls a band of background into the body's support. It is a genuine
background bleed, not a threshold artefact, and the mode count is unchanged (4 in both cases), so
the trajectory term is currently sharpening nothing about the mode structure.

The fix implied by that: assign one label per trajectory but fit the models on the trajectory's
**per-frame** observations rather than its mean, so the motion evidence keeps its full contrast
while the identity stays temporally consistent.

## Observation noise model: implemented, measured, mode count unchanged

Per-mode residual variance is now estimated from each mode's own weighted residuals
(`Model::update_covariance`) with the floor scaled by the observation noise floor, instead of a
fixed 0.25 shared by every mode. H1-A, development seeds, seed 11 shown:

| condition | trajectories | covering components | coverage | pair F1 | object precision | object recall | object modes |
|---|---|---|---|---|---|---|---|
| oracle | no | 2 | 0.96 | 0.96 | 0.97 | 0.96 | 2 |
| estimated | no | 35 | 0.54 | 0.48 | 0.98 | 0.54 | 4 |
| estimated | yes | 17 | 0.69 | 0.69 | 0.55 | 0.69 | 4 |

The honest per-mode noise sharpens the estimated condition's precision (0.98 with a tight
support at 0.54 recall) and lifts pair F1 from 0.52 to 0.69 when trajectories are used, but the
**mode count does not move**: still 4 modes for a one-motion body on estimated flow. Per the
two-attempt rule this route stops here rather than moving to a fourth idea.

What the four-mode result means: BIC keeps buying modes because each one explains residual
variance that the others do not, even when the variance is flow noise. Fixing that needs the flow
error itself to be reported honestly per observation — the forward-backward error is available on
sparse points but the dense interpolation throws it away, giving every interpolated pixel the same
nominal variance. That is where the evidence is lost, and it is a change to the estimated-flow
observation model, not to the layer model.

## Trajectory per-frame fitting: implemented, broke, reverted

One label per trajectory fitted on the trajectory's per-frame observations is the intended form
and is implemented in the EM (group-aware E-step, one responsibility per trajectory). It measured
worse — 108 covering components, coverage 0.44, pair F1 0.34, object precision 0.32 — because the
pixel-to-observation mapping in `build_from_labels` indexes observations by trajectory id, which
stops being true once there is one observation per frame. The mean-flow form is restored and the
defect is recorded here rather than shipped.

## Dense flow uncertainty propagated: mode count does not move

The dense field now carries an uncertainty derived from the sparse evidence instead of one
nominal value everywhere: confidence decays geometrically with the number of dilation steps from
a measured point (`dense_confidence_decay_px`), and again with the disagreement between the
tracked points around it (`dense_disagreement_scale_px`). A pixel inside a well-tracked region
keeps its measured confidence; a pixel in a hole, or between tracked points that disagree, does
not.

**Mode count on H1-A estimated flow: 4, unchanged.** That is the number the criterion turns on,
and it did not move.

| condition | trajectories | modes | covering components | coverage | pair F1 | object precision | object recall |
|---|---|---|---|---|---|---|---|
| estimated | no | 4 | 39 | 0.44 | 0.37 | 0.51 | 0.44 |
| estimated | yes | 4 | 14 | 0.62 | 0.67 | 0.40 | 0.62 |
| oracle | yes | 2 | 2 | 0.94 | 0.95 | 0.79 | 0.94 |

Honest uncertainty made the estimated condition *more* fragmented, not less: fewer pixels carry
enough weight to hold a coherent support, so the body's support breaks up further (coverage 0.44
without trajectories against 0.54 with the uniform variance). The mode count is unchanged in every
variant tried: uniform variance, per-mode estimated covariance, and propagated dense uncertainty.

**Conclusion on H1-A: the preregistered criterion fails on the estimated condition.** The candidate
does not reduce fragmentation by 50% against the SLIC baseline on estimated flow, and its coverage
falls. Under the frozen protocol that is a NO-GO for H1-A, and therefore for the overall H1 GO,
whatever the other scenarios do.

The trajectory term's measured trade, restated with the final numbers: with trajectories the
estimated condition moves from precision 0.51 / recall 0.44 to precision 0.40 / recall 0.62, i.e.
it buys recall with precision through boundary bleed. It is not free and must be reported with both
numbers.

## Boundary evidence test and calibrated sigma: implemented, and they exposed a bigger defect

Implemented per the review direction: for each adjacent mode pair, `delta(x) = phi_k - phi_l`,
`Sigma_delta = Sigma_k + Sigma_l + N_x * Sigma_flow` with `N_x = 3 px` (the measured residual
correlation length, a named config value with its provenance in the config file), and a merge when
the mean Mahalanobis statistic over boundary points falls below the chi-square threshold (5.991,
2 dof, 95%).

**Result: every pairwise statistic came out at 1e-11 or smaller, and all modes merged into one.**
Coverage 1.00, pair F1 1.00, object precision 0.11 — the failure mode the criterion warned about.

### Why: the modes were identical

Printing the fitted modes on H1-A estimated flow:

```
mode 0: affine=[-0.001,0.002,0.136,-0.001,-0.002,0.211] cov=0.250 support=393.6
mode 1: affine=[-0.001,0.002,0.136,-0.001,-0.002,0.211] cov=0.250 support=393.6
mode 2: affine=[-0.001,0.002,0.136,-0.001,-0.002,0.211] cov=0.250 support=393.6
mode 3: affine=[-0.001,0.002,0.136,-0.001,-0.002,0.211] cov=0.250 support=393.6
```

All four modes have the same parameters to three decimals, the same covariance and the same
support. The "4 modes" were four copies of one global fit. That is the classic mixture
singularity: with M identical components the log-sum-exp gains `log M` per observation for free, so
BIC prefers more copies of the same model. It explains why every noise-model variant left the mode
count at 4: the count was never measuring distinct motions.

It also explains the boundary statistic: `phi_k - phi_l = 0` for every pair, so no boundary test
could separate them, whatever the inflation.

### Duplicate detection: implemented, over-collapsed, disabled

A dedupe pass that collapses components with the same parameters was added and immediately
over-collapsed: H1-A oracle went from 2 legitimate modes to 1 covering the whole frame (precision
0.11). It is behind `dedupe_duplicate_modes = false` until the collapse criterion distinguishes
"duplicate of one global fit" from "two genuinely different motions that happen to be close".
With it off, the previous numbers are restored: oracle 2 modes, coverage 0.94, pair F1 0.95, object
precision 0.79.

### Against the stated falsification criteria

* "If mode count reaches 1 per body but object precision drops, the N_x inflation is too
  aggressive — refine the estimator, not the threshold." Mode count reached 1 and precision fell
  to 0.11, so by that rule the estimator is at fault. The measured reason is not the inflation: it
  is that EM converges every component onto the same global affine solution on estimated flow, so
  there is no per-body mode to find.
* "If 4 modes survive and the calibration now shows median r near 1, the test statistic or
  threshold is wrong." Not reached: calibration is unchanged at median r 2.77 inside the object,
  because the observation sigma the boundary test uses is still the forward-backward one.

## Data-driven initialisation: components start distinct and collapse inside EM

Initialisation now clusters the observed flow field and fits one affine model per cluster
(`init_from_flow`), instead of starting every component at the same global solution.

Initial per-component parameters, H1-A estimated, seed 11, one restart, four candidate modes:

```
init mode 0: affine=[ 0.000,-0.000, 0.059,-0.001,-0.000,-0.006] cov=0.250
init mode 1: affine=[-0.002,-0.001, 1.053,-0.003, 0.000, 0.452] cov=0.250
init mode 2: affine=[-0.000,-0.002, 0.773,-0.001, 0.001,-0.604] cov=0.250
init mode 3: affine=[ 0.000, 0.001,-0.458,-0.001, 0.000, 0.507] cov=0.250
```

Final parameters of the same run:

```
mode 0: affine=[0.001,-0.000,0.156,-0.003,-0.001,0.215] cov=0.250 support=388.5
mode 1: affine=[0.001,-0.000,0.156,-0.003,-0.001,0.215] cov=0.250 support=388.5
mode 2: affine=[0.001,-0.000,0.156,-0.003,-0.001,0.215] cov=0.250 support=388.5
mode 3: affine=[0.001,-0.000,0.156,-0.003,-0.001,0.215] cov=0.250 support=388.5
```

So the components **start distinct and collapse during EM**, not at initialisation. The collapse is
not in the assignment either: the group assignment counts split at the first iterations
(`[2602, 2059]`, then `[812, 2397, 1452]`), so different groups do go to different modes, and the
parameters still converge to the same values. That places the defect in the refit/convergence
cycle — the weighted least-squares step and the covariance update — rather than in the
initialisation or the E-step.

Metrics after the change, H1-A estimated, seed 11: 4 modes, 19 covering components, coverage 0.62,
pair F1 0.66, object precision 0.23, object recall 0.62. Precision fell from 0.40, so this variant
is not an improvement as it stands; it is recorded because it localises the defect.

Duplicate detection remains disabled. The boundary test remains disabled: with identical components
its statistic is numerically zero, and it can only be judged once the components stay distinct.

## Two-cluster trace: where the collapse actually happens

Instrumented the two-cluster test (cluster A: u-translation 1.6; cluster B: 0.0), printing per
iteration the mean responsibility of each cluster in each mode, the fitted u-translation of each
mode, and its support mass:

```
init 0: u-translation 0.000      init 1: u-translation 1.600
it 0: qA=[0.07, 0.93] qB=[0.93, 0.07] affine=[0.00, 1.60] support=[0.0, 0.0]
      mstep k0: weightA=172.2  weightB=2227.8
      mstep k1: weightA=2227.8 weightB=172.2
it 1: qA=[0.47, 0.53] qB=[0.53, 0.47] affine=[1.54, 1.87] support=[2400.0, 2400.0]
it 2: qA=[0.50, 0.50] qB=[0.50, 0.50] affine=[1.88, 1.91] support=[2400.0, 2400.0]
it 3: qA=[0.50, 0.50] qB=[0.50, 0.50] affine=[1.90, 1.90] support=[2400.0, 2400.0]
```

Read against the two branches that were posed:

* The responsibilities are **not** equal at it 0: they are 0.07 / 0.93, correctly separated. So the
  E-step is not equalising first.
* The M-step receives the **correct** weights: mode 0 gets 172 on cluster A and 2228 on cluster B,
  mode 1 the reverse.
* And the fitted parameters are still wrong: mode 0, which is weighted 13:1 towards cluster B
  (u = 0), comes out at u-translation **1.54**, and mode 1, weighted 13:1 towards cluster A
  (u = 1.6), comes out at **1.87**.

A separate test isolates the fit routine: `Model::fit` given hard 0/1 cluster weights recovers
1.600 and 0.000 exactly. So the fit honours weights when called directly, and the same routine
called from the M-step with the same data produces the opposite assignment.

**The defect is between the weight vector and the stored parameters inside the M-step loop**, not
in the E-step, not in the responsibilities, and not in the fit routine itself. The next thing to
check is the M-step loop's indexing: whether `models[k]` is the model whose weights were just
built, or whether the loop writes into a different element than the one the weights belong to.

### The 1.899 number explained

1.899 is the least-squares intercept of a fit over **both** clusters at once (slope -0.018, which
is what a single line through u=1.6 at x≈20 and u=0 at x≈100 gives). It is not a weighted average
of the two true translations; it is the union fit. So the models are being fitted on all the data,
which is consistent with the weights being applied to the wrong model rather than with a ridge or
an intercept absorbing the difference.

## The M-step was not the defect, and the audit items are fixed

The earlier reading that the M-step writes weights into the wrong element was wrong, and the trace
shows why: with the two clusters in **disjoint x ranges**, one affine with a spatial gradient
explains both motions almost perfectly, so the mixture correctly converges to one component. The
intercept 1.899 was that union fit, not a swap. The fit routine honours its weights (hard 0/1
weights recover 1.600 and 0.000 exactly), and the M-step passes the right weights.

With the test clusters **spatially interleaved** on a checkerboard, no single affine explains both,
and the components separate: after one M-step, u-translations 0.116 and 1.487 against truths 0.000
and 1.600, converging to 0.214 and 1.393. Soft responsibilities with the covariance floor shrink
the two toward each other; they stay distinct and bracketing. Both tests are permanent and the
whole suite passes with none ignored (219 tests).

Fixed, per the audit:

* `build_components` now uses the propagated per-pixel uncertainty for each pixel's observation
  variance instead of a fixed nominal value.
* The trajectory observation variance is now the mean of the trajectory's per-frame observation
  variances instead of `mean(1 - confidence)` treated as a pixel error.

H1-A, development seeds, seed 11, after these fixes:

| condition | modes | distinct parameter vectors | covering components | coverage | pair F1 | object precision | object recall |
|---|---|---|---|---|---|---|---|
| oracle | 4 | 2 | 11 | 0.89 | 0.89 | 0.80 | 0.89 |
| estimated | 4 | 1 | 21 | 0.58 | 0.58 | 0.49 | 0.58 |

Distinct parameter vectors on oracle: `[-0.0012,0.0002,0.2008,-0.0003,0.0000,0.0502]` against
`[-0.0171,0.0008,2.2299,-0.0043,0.0002,0.5575]`, a Euclidean distance of 2.07 in parameter space
and 2.03 px in u-translation. On estimated flow all four vectors are identical to four decimals,
so the pairwise distance is 0.0000.

## Calibrated sigma: applied, and it does not produce a second motion on estimated flow

`sigma_inflation = 2.8` is applied wherever an observation variance is built, with its provenance
in the config file (Q3: inside a body the forward-backward sigma is 2.8x too small).

Median r after calibration, H1-A estimated:

| seed | object interior | object boundary | background |
|---|---|---|---|
| 11 | 0.99 | 0.43 | 0.26 |
| 13 | 0.99 | 0.41 | 0.25 |
| 17 | 0.99 | 0.44 | 0.24 |

The object interior is now calibrated exactly as intended (2.77 -> 0.99). The boundary and the
background are **over-corrected**: their median r falls from 1.22 and 0.74 to 0.43 and 0.26, which
means sigma is now too large there. A single uniform multiplier is right where it was measured and
wrong elsewhere; the correction needs to be region-dependent, and the natural observable for that
is the per-mode residual covariance, which is already estimated.

H1-A, development seeds, seed 11, calibrated sigma:

| condition | modes | distinct parameter vectors | covering components | coverage | pair F1 | object precision | object recall |
|---|---|---|---|---|---|---|---|
| oracle | 4 | 1 | 2 | 0.94 | 0.95 | 0.79 | 0.94 |
| estimated | 4 | 1 | 17 | 0.43 | 0.47 | 0.96 | 0.43 |

**On estimated flow the calibrated sigma does not produce a second distinct motion.** The oracle
condition also loses its distinct pair (2 -> 1), because the inflation makes every component's
likelihood flat enough that one global fit wins. So the inflation buys precision on estimated flow
(0.96 against 0.49) at the cost of coverage (0.43 against 0.58) and does not change the mode
structure.

## Boundary test re-enabled: it still cannot separate

With the calibrated sigma and the boundary test on:

| condition | modes before | modes after | boundary statistics | coverage | pair F1 | object precision |
|---|---|---|---|---|---|---|
| oracle | 4 | 3 | 1.7e-12 | 0.94 | 0.95 | 0.79 |
| estimated | 4 | 1 | 1e-17 to 1e-15 | 1.00 | 1.00 | 0.11 |

On oracle it removes one duplicate and leaves every metric unchanged, which is the correct
behaviour for a test that finds no evidence of a boundary between identical components. On
estimated flow it still merges everything, because the components are identical there and the
statistic is numerically zero. It cannot be judged as a separator until components stay distinct
on estimated flow, and that is not a threshold question.

## Resolution test: 2x does not restore a second motion

Same H1-A, same seeds, scenes at 320x240 instead of 160x120 (`config_2x.toml`), calibrated sigma
and boundary test off.

| condition | modes | distinct parameter vectors | covering components | coverage | pair F1 | object precision | object recall |
|---|---|---|---|---|---|---|---|
| oracle, all dev seeds | 2 | 1 | 2 | 0.96 | 0.98 | 0.79 | 0.96 |
| estimated, seed 11 | 4 | 1 | 11 | 0.61 | 0.66 | 0.88 | 0.61 |
| estimated, seed 11 at 1x, for comparison | 4 | 1 | 17 | 0.43 | 0.47 | 0.96 | 0.43 |

Doubling the resolution improves the estimated condition's coverage (0.43 -> 0.61), pair F1
(0.47 -> 0.66) and fragmentation (17 -> 11 covering components) and costs some precision
(0.96 -> 0.88). **It does not produce a second distinct parameter vector**: still 1 of 4, the same
collapse as at 1x.

### Q3 calibration at 2x

Post-calibration median r, seeds 11 and 13: object interior 0.98 and 0.99, boundary 0.43 and 0.44,
background 0.31 and 0.30, with N_x = 3 px and ratio of ratios 0.70 / 0.17 (residual / sigma²).

Dividing out the applied 2.8x inflation gives the uncalibrated values at 2x: object interior 2.74,
boundary 1.20, background 0.87. At 1x the uncalibrated values were 2.77, 1.22 and 0.74.

**The error inside the body does not improve with resolution** (2.77 -> 2.74) and neither does its
correlation length (N_x = 3 px at both resolutions). So the flow error inside a body is a bias that
scales with the body's own motion, not a sampling artifact of the pixel grid, and the resolution
hypothesis is not supported by either of the two measurements that would confirm it.

Note on the comparison: the oracle row is over all eight development seeds and the estimated row is
seed 11 alone, because the full estimated run at 320x240 exceeds the execution window. The
seed-11 oracle at 2x is 2 covering components, coverage 0.96, pair F1 0.98.

## Resolution hypothesis: negative result, closed

At 2x resolution (320x240) the uncalibrated flow error inside the body is 2.74 px against 2.77 at
1x, and the residual correlation length is N_x = 3 px at both resolutions. The error inside a body
is therefore a bias that scales with the body's own motion, not a sampling artifact of the pixel
grid. Resolution is not revisited.

## Stage 0 item 6: what the motion-mode sample set contains

**Inference samples the whole frame.** `flow_observations::from_flow` builds an observation for
every pixel with non-zero confidence, and the trajectories are seeded on a grid across the whole
frame (`trajectories::build`, step 2). No object mask, foreground filter or label enters the
inference input.

**The ground-truth mode count counts only non-zero mode ids.** `metrics::evaluate` builds
`gt_modes` by filtering `truth.mode_id != 0`, so the static background is excluded.

Consequence, stated plainly: for H1-A the correct oracle reference is **2 modes** (the moving body
plus the static background as separate observable motion processes), not 1. Every statement in
earlier reports that "the truth is 1 mode" is wrong, and the measurements read differently:

| H1-A | measured modes (oracle) | measured modes (estimated) | correct reference |
|---|---|---|---|
| earlier reports | 2 | 4 | 1 (wrong: background excluded) |
| corrected reading | 2, **correct** | 4, **two too many** | 2 (body + static background) |

The oracle condition was not under-performing; it was matching the correct reference all along. The
estimated condition produces four components where two are warranted, and after the mixture
correction all four share one parameter vector, so it cannot represent even the body/background
split. The `gt_mode_count` metric itself needs a whole-frame variant before any mode-count
acceptance rule is stated, and no M=1 or M=2 rule will be applied until it has one.

## Stage 0 items 1 and 3: the mixture likelihood, and the duplicate bonus that was still there

**Formulation chosen: learned weights (Option B), because that is what the code does.** Each
component's weight is its responsibility mass, `alpha_k = support_k / sum_j support_j`, and
`log alpha_k` enters the likelihood: `ell_g = logsumexp_k(log alpha_k + ell_gk)`. No additional
`-ln M` is subtracted anywhere, and the BIC parameter count includes `M - 1` independent weights.

**Parameter count verified from the type, not assumed.** `Model` carries 6 affine coefficients,
1 residual covariance, and one coefficient per flexible basis pair. So an affine component is
7 parameters, not 6, and

    p_M = 7M + (M - 1)          BIC = -2 ell + p_M ln(N_eff)

`N_eff` counts independent blocks (`block_px` x `block_px` x `block_frames`) rather than raw
observations, because neighbouring pixels share a residual correlation length of N_x = 3 px
(measured) and successive frames of one trajectory are not independent. Ordinary BIC is not valid
for mixture models (the regularity conditions fail and the likelihood is unbounded for collapsing
covariances); it is used as a relative comparison across M with the same N_eff, and held-out
likelihood is reported alongside it.

**The duplicate-component bonus was still present before this change, and it is now gone.** On a
single-motion dataset (one cluster, u = 1.6, 7200 observations):

| | log-likelihood | BIC | components |
|---|---|---|---|
| M = 1 | 2495.330 | -4957.147 | 1 |
| M = 2, before the fix | 7485.990 | -14900.167 | 2 (both u = 1.6) |
| M = 2, after the fix | 2495.330 | -4918.847 | 2 (both u = 1.6) |

The before-fix gain is 4990.66, which is exactly `7200 * ln 2`: the duplicate components were being
paid `ln M` per group for free, precisely the defect the review predicted. After the fix the two
components give the same likelihood as one (difference 0.000) and BIC prefers M = 1. This is the
regression test `duplicate_components_get_no_likelihood_bonus`, and it fails on the old code.

## Stage 0 item 6, metric side

`gt_mode_count_whole_frame` is added: object motion modes plus the static background as one further
observable process. H1-A therefore has a whole-frame reference of 2.

H1-A, seed 11, calibrated sigma, boundary test off, mixture corrected:

| condition | modes | whole-frame reference | covering components | coverage | pair F1 | object precision | object recall |
|---|---|---|---|---|---|---|---|
| oracle | 2 | 2 | 2 | 0.94 | 0.95 | 0.79 | 0.94 |
| estimated | 4 | 2 | 17 | 0.43 | 0.47 | 0.96 | 0.43 |

## Stage 0 canary diagnosis: the scalar sigma inflation is what flips it

Per-M selection trace, H1-A oracle, seed 11:

| sigma_inflation | M=1 ll | M=2 ll | M=2 BIC | selected |
|---|---|---|---|---|
| 2.8 (as configured) | -2124.112 | -2124.112 | 4333.780 | **M = 1** |
| 1.0 | 395.271 | 432.568 | -779.579 | **M = 2** |

n_groups, distinct group ids and the observation count all read 4661 in the same run, and `N_eff`
reads 300.0 in both, so the group bookkeeping is not involved: `groups.len()`, `max(groups)+1` and
the number of distinct ids agree exactly.

At `sigma_inflation = 2.8` the likelihood is **identical for every M**, which is the mixture
normalisation doing its job: the components are duplicates, and duplicates now earn nothing. The
single component then wins on the BIC penalty. At `sigma_inflation = 1.0` the second component
earns 37.3 in likelihood and BIC selects it.

So the canary flip is caused by the scalar 2.8x inflation applied to **every** observation. Q3
measured that inflation inside bodies, where the forward-backward sigma is 2.8x too small; it also
measured that the background is already over-conservative (median r 0.74 before the inflation, 0.26
after). Applying the body's correction to the background raises its variance by 7.8x, and the
body/background motion difference then sits inside the noise. This is exactly why the owner's C-11
addition specifies a **directional per-point Sigma_flow(x, t)** rather than a scalar multiplier.

Full Stage 0 verification set at `sigma_inflation = 1.0`, seed 11:

| scenario | flow | modes | effective | predictively distinct | covering components | coverage | pair F1 | object precision | object recall | false-merge |
|---|---|---|---|---|---|---|---|---|---|---|
| H1-A | oracle | 2 | 2 | 1 | 2 | 0.89 | 0.90 | 0.80 | 0.89 | 0.000 |
| H1-A | estimated | 1 | 1 | 1 | 1 | 1.00 | 1.00 | 0.11 | 1.00 | 0.000 |
| H1-B1 | oracle | 1 | 1 | 1 | 1 | 1.00 | 0.67 | 0.05 | 1.00 | 1.000 |
| H1-B1 | estimated | 1 | 1 | 1 | 1 | 1.00 | 0.67 | 0.05 | 1.00 | 1.000 |
| H1-C | oracle | 1 | 1 | 1 | 1 | 1.00 | 1.00 | 0.20 | 1.00 | 0.000 |
| H1-C | estimated | 1 | 1 | 1 | 1 | 1.00 | 1.00 | 0.20 | 1.00 | 0.000 |
| H1-D1 | oracle | 1 | 1 | 1 | 1 | 1.00 | 0.67 | 0.07 | 1.00 | 1.000 |
| H1-D1 | estimated | 1 | 1 | 1 | 1 | 1.00 | 0.67 | 0.07 | 1.00 | 1.000 |

Every scenario except H1-A oracle collapses to a single component covering the whole frame. That is
the next thing to diagnose and it is independent of the sigma question: with the normalisation
correct, the estimator genuinely prefers one motion everywhere except on H1-A oracle.

The configuration is left at `sigma_inflation = 2.8` because that is the approved C-11 scalar and
flipping it to 1.0 would be recovering a number rather than fixing a cause. The canary therefore
fails at the committed configuration, and Stage 0 is not complete.

## Directional per-point Sigma_flow implemented: the canary passes at the committed configuration

The scalar `sigma_inflation` multiplier is gone from the inference path. Each observation now
carries the estimator's own per-point uncertainty, `FlowPoint::uncertainty_px` (the round-trip
residual combined with the conditioning of the local linear system), propagated into the dense
field as `FlowField::sigma`: it grows with the distance from the nearest tracked point in units of
N_x = 3 px, and again with the disagreement between the tracked points around it. Trajectory
observations take the mean of their frames' per-point uncertainties.

**Canary, H1-A oracle, seed 11, committed configuration:** M=2 selected, ll(M=1) 395.271,
ll(M=2) 432.568 (gain 37.3), BIC(M=2) -779.579 against BIC(M=1) -750.616. It passes because the
likelihood and the criterion are right, not because inflation was turned off.

Q3 calibration with the directional sigma, seeds 11 and 13: object interior median r 4.17 and 4.15,
boundary 2.36 and 2.36, background 1.20 and 1.08. The uncertainty is now **too small** in all three
regions, worst inside the body: `uncertainty_px` from the round-trip residual and conditioning does
not capture the aperture bias that Q3 measured, so the calibration target (median r near 1) is not
met. This is recorded as an open calibration item, not tuned.

Stage 0 verification set, seed 11, directional sigma:

| scenario | flow | declared | effective | predictively distinct | covering | coverage | pair F1 | precision | recall | false-merge |
|---|---|---|---|---|---|---|---|---|---|---|
| H1-A | oracle | 2 | 2 | 1 | 2 | 0.89 | 0.90 | 0.80 | 0.89 | 0.000 |
| H1-A | estimated | 1 | 1 | 1 | 1 | 1.00 | 1.00 | 0.11 | 1.00 | 0.000 |
| H1-B1 | oracle | 1 | 1 | 1 | 1 | 1.00 | 0.67 | 0.05 | 1.00 | 1.000 |
| H1-B1 | estimated | 1 | 1 | 1 | 1 | 1.00 | 0.67 | 0.05 | 1.00 | 1.000 |
| H1-C | oracle | 1 | 1 | 1 | 1 | 1.00 | 1.00 | 0.20 | 1.00 | 0.000 |
| H1-C | estimated | 1 | 1 | 1 | 1 | 1.00 | 1.00 | 0.20 | 1.00 | 0.000 |
| H1-D1 | oracle | 1 | 1 | 1 | 1 | 1.00 | 0.67 | 0.07 | 1.00 | 1.000 |
| H1-D1 | estimated | 1 | 1 | 1 | 1 | 1.00 | 0.67 | 0.07 | 1.00 | 1.000 |

## Separate defect, independent of sigma: single-component collapse on every scene but H1-A oracle

With the mixture normalisation correct and the directional sigma in place, every scenario except
H1-A oracle selects **one** component that covers the whole frame: H1-B1 coverage 1.00 with object
precision 0.05 and false-merge rate 1.000; H1-C coverage 1.00 with precision 0.20; H1-D1 coverage
1.00 with precision 0.07 and false-merge 1.000. A single affine over the whole frame is the
maximum-entropy answer when the evidence does not separate two motions, and the correct
normalisation now lets it win. That is the next defect to diagnose and it is independent of the
uncertainty question.

## Model-residual sigma: implemented, broke the canary, reverted

Tried sigma driven by the model residual rather than the tracker residual:
`var = sigma0^2 + N_x * mode_covariance` in the E-step and the final likelihood, with the mode
covariance being the weighted residual spread of the points assigned to that mode.

Result, H1-A oracle seed 11: the likelihood became **identical for every M** (395.271 for M=1, 2
and 3) and the criterion selected M=1. The canary regressed from 2 modes to 1.

Cause: every component starts at the covariance floor, and a pair of duplicate components has
exactly the same covariance, so with sigma driven by that covariance the duplicates are
indistinguishable by construction - the per-observation variance was the only term that
distinguished a point near a mode from a point far from it. The change was reverted and the canary
re-reads 2 modes with coverage 0.89 and object precision 0.80.

Recorded as a negative result. The observation that motivated it stands and is not explained away:
on H1-B1 the within-cluster spread is 1.22 and 1.04 px against a reported sigma of 3.01 and 2.13,
so the tracker's propagated uncertainty is 2.0 to 2.9 times larger than the residual the data
exhibits. What that means for the separation ratio, computed against the within-cluster spread:

    separation 3.01 px / sqrt(1.22^2 + 1.04^2) = 3.01 / 1.60 = 1.88

Above one. So on the residual the data actually exhibits, the two motions on H1-B1 **are**
distinguishable, and it is the tracker-derived sigma that hides them. The open question is how to
use that residual inside the likelihood without making duplicate components indistinguishable,
which is what the naive substitution did.

## Per-point local model-residual sigma: third construction, tried and reverted

Constructed sigma per (point, mode) from the mean squared residual of the observations near that
point, evaluated for that mode, accumulated over N_x and floored by the tracker's per-point
uncertainty. Result on H1-A oracle seed 11: ll 395.271 for M=1, M=2 and M=3 - identical - so the
criterion again selected M=1 and the canary regressed from 2 modes to 1. Reverted; the canary
re-reads 2 modes, coverage 0.89, object precision 0.80.

Why it cannot work as built: when two components have identical parameters, their residuals are
identical at every point, so any sigma that is a function of those residuals is identical for the
two components too, and the duplicate pair stays exactly indistinguishable - which is the correct
behaviour for exact duplicates, but it means this construction cannot help the EM separate a pair
that has not already separated. The separating signal has to come from somewhere that is not a
function of the fitted modes alone.

Three constructions of sigma have now been tried: the tracker's propagated uncertainty (works, but
pessimistic by 2.0-2.9x against the residual), a mode-only covariance (duplicates indistinguishable
by construction), and a per-(point, mode) local residual (duplicates indistinguishable again). Per
the rule, a fourth construction is not attempted without a decision.

## Data-only sigma from the local flow spread: REVERTED, falsified by the two-cluster test

This construction held the canary and the duplicate test, and it is still wrong: it inflates sigma
exactly where two motions meet, which is where the evidence for two motions lives. The two-cluster
synthetic test shows it directly - two motions 1.6 px apart interleaved on a checkerboard are
collapsed to one component at 0.805, because the local flow spread inside a block that contains
both motions is large and suppresses the difference. Reverted.

Fourth construction, and a different family from the first three: sigma is computed from the raw
flow field alone, with no reference to any fitted mode. For each observation, the local variance of
the observed flow vectors within an N_x-sized block, accumulated over N_x and added to the
tracker's per-point variance.

* Duplicate regression test: **PASS**. M=1 and M=2 with identical components both give ll 2495.330,
  and BIC prefers M=1 (-4957.147 against -4918.847).
* Canary: **PASS**. H1-A oracle seed 11 selects M=2 with ll 432.186 against 395.271 for M=1, a
  36.9 likelihood gain, BIC -778.815 against -750.616.
* Verification set: **unchanged**. H1-A oracle 2 modes, coverage 0.89, pair F1 0.90, precision
  0.80; H1-A estimated 1 mode, coverage 1.00, precision 0.11; H1-B1, H1-C and H1-D1 each 1 mode
  covering the whole frame, with precisions 0.05, 0.20 and 0.07.

So this construction is compatible with the corrected likelihood - it does not break anything - but
it does not produce a second motion on the scenes that need one. The estimate of the separation
ratio under it is about 3.01 / (sqrt(2) * 2.1) ≈ 1.0, i.e. right at the boundary, but that is an
arithmetic estimate from the within-cluster spread and not a measurement of the new sigma field, so
it is not reported as a result.
