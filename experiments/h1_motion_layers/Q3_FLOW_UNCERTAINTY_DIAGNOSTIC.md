# Q3 diagnostic: is the estimated flow uncertainty calibrated inside a body?

## Errata, 2026-12-18: the numbers below do not describe the current code

Everything in this document was measured before the renderer texture fix in
`src/experiments/h1/scenarios.rs`. The original text is left exactly as recorded and is not
rewritten; this entry says what changed and what to use instead.

**What was wrong with the build these numbers came from.** The body texture was sampled at absolute
image coordinates (`texture_offset(x, y)`), so a moving body's interior was identical between
frames: the temporal gradient vanished, Lucas-Kanade returned zero flow with full confidence, and
the error measured inside a body was the body's own velocity (1.2 to 1.6 px/frame on these scenes),
not estimator noise. The fix samples the pattern in body-local coordinates (`texture_offset_local`)
and the background pattern in world coordinates, both in the same file. The flow inside a body is
now non-zero and the estimator's error there is small.

**Corrected numbers, same definitions, same command.** `h1-calibration`, dev seed 11, config
`experiments/h1_motion_layers/config.toml`, measured 2026-12-18 on the fixed scenes:

| scenario | error median (px) | error mean (px) | sigma median | sigma/error | within 1 sigma |
|---|---|---|---|---|---|
| h1-a | 0.0632 | 0.2126 | 0.6090 | 4.54 | 0.963 |
| h1-b1 | 0.0691 | 0.2243 | 0.6170 | 4.35 | 0.964 |
| h1-d2 | 0.0660 | 0.2350 | 0.6175 | 4.21 | 0.962 |

Commands: `issue1 h1-calibration --scenario h1-a --seed 11 --config
experiments/h1_motion_layers/config.toml`, and the same for `h1-b1` and `h1-d2`.

So the reported sigma is now 4.2 to 4.5 times the measured error and 96% of points fall within one
sigma, against the 1.22 to 1.41 times and 65-71% recorded in the H1 documents listed below. The
direction reverses: this document
concluded that sigma was 2.8 times too small inside a body; on the current code sigma over-states
the error inside body pixels by 1.9x (h1-a), 2.0x (h1-b1) and 4.4x (h1-d2) (`body_ratio`, mean
sigma over mean error on ground-truth body pixels, from the same command).

**Superseded, do not reuse:**

- the per-region median r table in this document (2.77 interior, 1.22 boundary, 0.74 background),
  the residual-variance ratios, and the prescription to inflate sigma by 2.8x;
- the global statement that sigma is 1.22 to 1.41 times the measured error with 65-71% of points
  within one sigma, and the 1.13 to 1.41 px error medians it rests on, where they appear in
  `H1_PROTOCOL.md` (Why v2 exists), `H1_VERDICT.md`, `H1_DEV_STATUS.md` and
  `H1_RESOLUTION_FINDING.md`.

**What replaces them:** the gradient-conditioned calibration in `H1_DEV_STATUS.md` (DK) and
`V2_STAGE_C_RESULTS.md` (DK, DL, DM), which measures sigma/error per flow-gradient bin on the
current code, plus the sigmoid correction `m(G)` recorded there (implemented behind
`--sigma-corrected`, default off, a net loss for clustering). The DK gradient table reproduces on
this build with `issue1 h1v2-sigma-calib --scenario h1-a --seed 11`.

**Not re-measured, treat as unknown on the current code:** the spatial correlation length (N_x =
3 px) and the residual-variance ratios reported below. The scene velocities also changed in the same
delta (h1-a 1.6 to 4.0 px/frame, h1-b1 and h1-d2 1.2 to 3.5), so the corrected numbers are not a
clean before/after of the renderer alone.

Evaluator-side only: the renderer's true flow is read here and never passed to inference.
Scenario H1-A, development seeds, 160x120, estimated flow from the repository's pyramidal
Lucas-Kanade plus the dense interpolation.

`r(x) = ||v_hat(x) - v(x)|| / sigma(x)`, with `sigma` the uncertainty the observation model
actually uses, recovered from the estimator's confidence exactly as inference does it.

## Per-region calibration, seed 11 (1680 interior, 400 boundary, 17120 background points)

| region | median r | IQR of r | residual variance | mean sigma² |
|---|---|---|---|---|
| object interior | **2.77** | 2.44 - 2.89 | 2.69 | 0.73 |
| object boundary | 1.22 | 0.80 - 1.68 | 2.25 | 2.02 |
| background | 0.74 | 0.42 - 1.28 | 3.80 | 5.23 |

Seeds 13, 17, 19 give interior medians 2.78, 2.77, 2.76; boundary 1.16, 1.22, 1.23; background
0.71, 0.66, 0.64. The pattern is stable across seeds.

## Spatial correlation of the residual inside the object

Autocorrelation of `v_hat - v` inside the object at offsets 1 to 8 px:
0.64, 0.44, 0.28, 0.16, 0.08, 0.04, 0.02, -0.01.

**N_x = 3 px** (first offset below e^-1 = 0.368), identical on all four seeds.

## Ratio of ratios

| quantity | value |
|---|---|
| Var(residual \| object) / Var(residual \| background) | 0.71 (0.88, 1.18, 1.14 on seeds 13/17/19) |
| Var(sigma² \| object) / Var(sigma² \| background) | 0.14 (0.13, 0.15, 0.13) |

The reported uncertainty in the object is about **5x smaller** than the residual actually is,
relative to the background. Inside the body the flow error is comparable to the background's while
the reported sigma is a fifth as large.

## What inflation would be needed

If `sigma` inside the object were the object's own residual standard deviation (1.64 px on seed
11), the median r inside the object becomes **1.01** (1.01 on all four seeds). So the correct
inflation is a factor of about 2.8 on the reported sigma, or equivalently a sigma derived from the
observed residual spread inside a coherent region rather than from the forward-backward error.

## Decision rule, applied

The stated rule was: if `N_x > 2 px` **and** `median(r) > 1.5` inside the object, then a
boundary-evidence test on its own will fail inside bodies, and the fix is that test with an
`N_x`-inflated uncertainty.

Measured: **N_x = 3 px, median(r) = 2.77**. Both conditions hold, on every development seed.

## What this implies

1. Lucas-Kanade's forward-backward error measures tracking consistency, not bias. Inside a
   textured rigid body tracking stays consistent while the flow is biased, so `sigma` is
   optimistic exactly where the layer model needs it to be honest. The review's prediction is
   confirmed by measurement.
2. The bias is spatially correlated over about 3 px, which is the aperture/patch scale. A
   boundary test that compares flow across a boundary must therefore inflate the per-side
   uncertainty by the correlated mass, not treat neighbouring pixels as independent evidence.
3. This explains the third attempt's result: propagating an uncertainty that was too small made
   fragmentation worse (coverage 0.54 -> 0.44) rather than better, because the model was told the
   body's noisy flow was trustworthy.
4. The calibrated inflation is a factor of ~2.8 inside bodies and needs no free parameter beyond
   the residual spread measured within a coherent region - which is what the per-mode covariance
   already estimates, but it was applied to the likelihood rather than to the observation sigma
   used by the boundary evidence.

## What this diagnostic does not do

It changes no criterion, no threshold and no code beyond the diagnostic itself. It does not
establish that an N_x-inflated boundary test will work; it establishes that an uninflated one
cannot, and by how much.
