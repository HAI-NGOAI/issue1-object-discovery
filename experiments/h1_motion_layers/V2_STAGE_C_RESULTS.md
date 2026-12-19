# Stage C prototype: particles, rigid clusters, rotation test (DC)

Status: prototype run complete on the development seed only. Frozen test seeds untouched.
Command: `h1v2-clusters`. Code: `src/experiments/h1/v2/mod.rs`. Dev seed 11, config
`experiments/h1_motion_layers/config.toml`, `frames` from that config, particles on a step-2 grid
(4800 whole-field particles at 160x120).

## What the prototype is

Stage B: every step-2 pixel with non-zero flow confidence becomes a particle carrying the
estimator's own per-point flow sigma (`FlowField.sigma`, the Q3 propagated uncertainty).

Stage C: hard-assignment EM over K clusters. Each cluster is a rigid transform
`v = t + theta_dot * J(p - mu)` with `J(p) = (-p_y, p_x)`, plus an isotropic spatial Gaussian
`N(mu, s^2)` on particle position. Cluster count chosen by BIC with 7 parameters per cluster
(3 motion, 2 centre, 1 sigma, 1 weight). No pretrained model, no semantic label, no ground truth in
inference. Ground truth enters only in the composition report and in the `support=body` diagnostic.

## Registration status

Test R was registered by the parent before it was built and run: two bodies separated along x with
a velocity difference perpendicular to that separation, required outcome "two clusters or
unresolved, never one confident cluster". Scene `test-r`, built on seed 11, bodies at x = 50 and
x = 110 (separation (60, 0)) with velocities (0, +3) and (0, -3).

The premise in the registration needs one correction, measured: the arrangement is absorbable by a
single rotation **at the level of the two centroid velocities only**. A rotation's velocity field is
linear in position; each body's velocity is constant. So a single rotation leaves a residual that
grows across each body: 0.0645 * 13.46 = 0.87 px/frame at the cluster's RMS radius, 1.29 px/frame
at the ellipse edge (rx = 20), against a flow sigma of ~0.5-1 px. The single-cluster fit is therefore not competitive rather than merely
disfavoured (loglik -7731.07 against -2558.24).

## Results, estimated flow, dev seed 11

Whole-field support (the real inference path, 4800 particles):

| scene | BIC k | objects found | obj1 dominant cluster | obj2 dominant cluster |
|---|---|---|---|---|
| h1-a | 2 | background + 1 body cluster | 0.944 | - |
| h1-b1 | 4 (velocity init) / 4 (spatial init) | background split + 2 body clusters | 0.956 | 0.938 |
| h1-d2 | 4 (velocity init) / 3 (spatial init) | background split + 2 body clusters | 0.987 | 0.970 |
| test-r | 4 (velocity init) / 3 (spatial init) | background split + 2 body clusters | 1.000 | 1.000 |

Body support (`support=body`, ground-truth body pixels only, evaluator-only diagnostic):

| scene | init | BIC k | obj1 dominant cluster | obj2 dominant cluster |
|---|---|---|---|---|
| h1-a | velocity | 2 | 0.963 | - |
| h1-a | spatial | 3 | 0.960 | - |
| h1-b1 | velocity | 3 | 0.974 | 1.000 |
| h1-b1 | spatial | 2 | 1.000 | 1.000 |
| h1-d2 | velocity | 3 | 0.994 | 0.970 |
| h1-d2 | spatial | 2 | 1.000 | 0.974 |
| test-r | velocity | 2 | 1.000 | 1.000 |
| test-r | spatial | 2 | 1.000 | 1.000 |

Test R: required outcome met on both supports and both inits. Two clusters, 100% / 100%, no
confident merged cluster. Per-cluster rotation on the body-support fit: theta_dot = +0.00007
(statistic 0.039) and -0.00023 (statistic 0.409), both below the registered 5.991, so neither body
cluster is flagged as rotating.

## Defense 1, measured on H1-D2 rather than assumed

One-cluster fit on H1-D2 body support (615 particles): `s = 33.05 px`, so 2s = 66.1 px against a
centre separation of 69.5 px (60 in x, 35 in y). The two bodies sit inside 2 sigma of one fitted
centre. **The spatial Gaussian does not separate them.** What carries the separation is the motion
term: the two bodies differ by 2 px/frame against a flow sigma of ~0.5-1 px, and BIC prefers two
clusters on that evidence (body-support BIC 8146.5 at k=1 against 5916.6 at k=2).

So Defense 1 as stated ("the fitted Sigma_k separates the bodies") is not supported on H1-D2. The
representation still separates them, by motion. Recorded as a measured result, not adjusted.

## Defense 2, rotation significance per cluster

The reported statistic is `curl^2 / sigma_curl^2` with `curl = 2 * theta_dot` and
`sigma_curl = 2 * SE(theta_dot)`, so the identity `theta_dot^2 / var(theta_dot)` is the registered
form. `var(theta_dot)` comes from the weighted residual variance and the inverse weighted normal
matrix; because both scale with the weights, a global multiplier on the flow sigma cancels and the
calibrated 1.22-1.41x factor cannot change the statistic.

Body clusters in the accepted solutions, estimated flow:

| scene / cluster | theta_dot | statistic | accepted | effect across cluster radius |
|---|---|---|---|---|
| h1-a body cluster | -0.00103 | 8.50 | yes | 0.019 px/frame |
| h1-b1 body cluster A | -0.00546 | 5.03 | no | 0.066 px/frame |
| h1-b1 body cluster B | +0.00129 | 0.196 | no | 0.016 px/frame |
| h1-d2 body cluster A | +0.00075 | 2.64 | no | 0.011 px/frame |
| h1-d2 body cluster B | -0.00079 | 1.08 | no | 0.013 px/frame |
| h1-d2 k=3 cluster c2 | +0.00104 | 6.70 | yes | 0.015 px/frame |
| test-r body cluster A | +0.00007 | 0.039 | no | 0.001 px/frame |
| test-r body cluster B | -0.00023 | 0.409 | no | 0.003 px/frame |

Limitation, measured and not corrected: on whole-field fits the **static background** clusters also
accept rotation. Statistic 79.6 (h1-a), 4110 (test-r), 14024 (h1-d2) with |theta_dot| ~1e-4
rad/frame, an effect of 0.0005 to 0.007 px/frame. The per-particle flow errors are spatially correlated,
so the effective sample size is far below n = 4000 and the nominal 5% level of the chi-square 1
threshold 5.991 is not achieved. The test as registered is anti-conservative on this data. Pairing it
with an effect-size bound is a decision for the parent; no bound was added.

## Code defects found and fixed during the run

The first sweep was run with a defective initialisation and its numbers are void:

1. Initialisation split the particles into K equal-count blocks by velocity rank. Two distinct
   velocities each holding less than 1/K of the particles land in the same block, so on H1-D2 the
   two bodies were merged before EM started and the merge was reported as a converged optimum
   (k=2, 615 particles in one cluster). Replaced by deterministic farthest-point seeding, in
   velocity space or in position space, selected by `--init`.
2. The rotation statistic mixed an unweighted residual sum with weighted normal equations, so it
   depended on the absolute sigma scale. Now weighted on both sides.
3. The no-rotation fit left `s = 0`, which the EM clamped to the floor and which made the
   rotation-disallowed comparison meaningless. `s` is now computed in both branches.

## Limitations recorded, not fixed

- Object count from a whole-field fit is not usable: the static background is not a single Gaussian
  in flow noise, so BIC keeps paying for extra background clusters and k runs to the sweep limit.
- A single body over-segments: on h1-a body support, k=2 splits off 19 of 520 particles (3.7%),
  spatial init reaches k=3 with 7 and 14. The registered model has no outlier component and no
  minimum-cluster-size prior, so no fix was added.
- Co-moving separation depends on initialisation: h1-b1 separates at k=2 with spatial seeding but
  needs k=3 with velocity seeding. Hard-assignment EM cannot settle this; the blocked-Gibbs
  inference is the mechanism that would.
- Small clusters fit anything: 6-particle clusters in the sweep reach theta_dot = 0.20 rad/frame
  with statistic 6.43. Any cluster-count criterion must carry a minimum size.

## What this does not claim

This is dev seed 11 only. Several runs use ground-truth body support, which is a diagnostic of the
representation, not a pipeline result. The dominant-cluster fractions above are not the Issue 1
object purity metric and are not comparable to it: different support, different particle grid,
different definition. No frozen metric moved in this work, and the Issue 1 path was not touched.

## Regression set, dev seed 11, measured after the change

| run | object precision | object recall | pixel purity | false merge rate | objects |
|---|---|---|---|---|---|
| h1-a estimated | 0.842 | 0.935 | 0.917 | 0.000 | 1 |
| h1-a oracle | 0.911 | 0.911 | 0.950 | 0.000 | 1 |
| h1-b1 estimated | 0.707 | 0.977 | 0.961 | 0.000 | 2 |
| h1-b1 oracle | 0.872 | 0.880 | 0.933 | 0.011 | 2 |

Unchanged against the recorded state (H1-A 0.84 estimated / 0.91 oracle, H1-B1 0.707 within the
recorded 0.64-0.77 band, FMR 0.00 on H1-A). `cargo test --release`: 227 passed, 2 ignored.

## DG: heavy-tailed motion likelihood, implemented and measured

Implemented as a 2D Student-t motion density with a per-dimension scale equal to the particle's own
flow sigma, including the normalising constant (`ln_gamma` by Lanczos) so the likelihood is
comparable across tail values. The tail is estimated by profiling `nu` over
{1.5, 2, 2.5, 3, 4, 5, 6, 8, 10, 15, 20, 30, 50, 100, 1e6}, with 1e6 standing for the Gaussian
limit, jointly with the cluster count: for each k the profile maximiser is taken, then BIC selects k.
Command: `h1v2-clusters --nu auto` (default). `--nu gauss` reproduces the earlier Gaussian results
exactly, partition for partition; only the absolute loglik and BIC constants shift, because the
normalised Student-t carries a different constant.

Fitted tail, estimated flow, dev seed 11:

| scene / support | nu_hat at k=1 | at k=2 | at k=3 | BIC-best |
|---|---|---|---|---|
| h1-a body | 5 | 1e6 | 1e6 | k=2, 4897.9 |
| h1-a whole field | 2.5 | 1e6 | 1e6 | k=2, 58533.4 |
| h1-b1 body | 20 | 100 | 1e6 | k=3, 5327.2 |
| h1-b1 whole field | 3 | 1e6 | 1e6 | k=3, 60904.8 |
| h1-d2 body | 8 | 1e6 | 1e6 | k=3, 6371.3 |
| h1-d2 whole field | 2 | 1e6 | 1e6 | k=2, 63409.8 |
| test-r body | 1.5 | 1e6 | 1e6 | k=2, 5371.0 |
| test-r whole field | 2 | 4 | 1e6 | k=3, 61095.7 |

**The tail parameter is not stable, and it is not identified independently of the cluster count.**
At k=1 it lands between 1.5 and 20 depending on the scene; at k=2 six of the eight cases run to the
Gaussian boundary and the other two sit at 100 and 4; at k=3 all eight are at the boundary. The reading is direct: at k=1 the tail is
absorbing structure the single cluster cannot explain, not describing a property of the flow noise.
A tail estimated this way cannot be reported as a flow statistic.

**The heavy tail does not remove the H1-A over-segmentation.** At k=1 with the tail fitted (nu=5) the
BIC is 5048.9; at k=2 with the Gaussian tail it is 4897.9. Two clusters still win by 151. So the
outlier term was the wrong diagnosis: the split-off group is not a tail event, it is a group with
enough coherent evidence to pay for its own cluster.

## DH: minimum cluster size, derived

Derivation. The flow field is estimated by Lucas-Kanade on a support window of radius 3 px, so the
finest-level support is 2*3+1 = 7 px across, and two particles closer than that are measured from
overlapping image content. A cluster whose entire diameter fits inside one support window therefore
has no motion measurement of its own: its members' flow is the same measurement as its
neighbours'. Such a cluster cannot be a physical unit, so the floor is a **diameter of 7.0 px**,
taken from the estimator's own configuration rather than chosen. The floor is geometric, so unlike a
particle-count prior it does not move when the particle step changes.

Measured effect, estimated flow, dev seed 11, all four scenes, both supports: **the floor removes no
cluster anywhere.** The smallest cluster diameter seen in any fit is 7.5 px (the 6-particle group in
h1-b1 at k=3); every other cluster in every fit is 16.9 px or larger. On h1-a the split-off group of 19 particles has diameter 53.8 px, the
same extent as the body itself (59.5 px), so no size floor can remove it. The floor is a valid
constraint to keep in the model, but it is inert at this resolution and it does not address the
failure the parent asked it to address.

## Where the h1-a over-segmentation actually comes from

Measured with the silhouette diagnostic (`boundary_fraction`, the fraction of a cluster's members
that have a 4-neighbour belonging to a different ground-truth object; evaluator-only, never an input
to inference):

| scene / support | split-off cluster | boundary fraction | main body cluster | boundary fraction |
|---|---|---|---|---|
| h1-a body | 19 particles | 0.474 | 501 particles | 0.056 |
| h1-b1 body | 6 particles | 0.667 | 227 / 221 particles | 0.106 / 0.090 |
| h1-d2 body | 11 particles | 0.364 | 311 / 293 particles | 0.087 / 0.085 |

The particles that break off sit on the silhouette at 4 to 8 times the rate of the body interior. So
the cause is the flow evidence at the object boundary, not the shape of the likelihood: silhouette
particles carry flow contaminated by the background, they disagree with the body coherently, and a
cluster explains them. The fix belongs in Stage B particle selection or in the boundary flow sigma,
which is a scope question, not something to change quietly here.

## DI: object comparison reported on body support

The whole-field cluster count stays as a diagnostic only. Every object comparison above and in any
table reported from here is on body support, because the static background is a surface that BIC will
always split further, so a whole-field k is not an object count.

## DF: not implemented

The rotation statistic is unchanged: still `theta_dot^2 / var(theta_dot)` with a Gaussian weighted
residual variance, still compared against the registered 5.991. The effective-sample-size correction
is registered as a proposed amendment and waits for Crets.

## DK: is the flow sigma miscalibrated where the gradient is large?

Measured, dev seed 11, estimated flow, residual = Euclidean magnitude of the estimated flow minus the
rendered truth at the same pixel, sigma = the per-point field sigma, exactly the definitions the Q3
diagnostic uses. Command: `h1v2-sigma-calib`.

H1-A, by flow gradient magnitude `G = sqrt(ux^2 + uy^2 + vx^2 + vy^2)`:

| G bin | n | err p50 | err p90 | sigma p50 | sigma/err | within 1 sigma |
|---|---|---|---|---|---|---|
| [0.00, 0.01) | 1981 | 0.054 | 0.130 | 0.585 | 10.86 | 0.957 |
| [0.01, 0.02) | 2335 | 0.051 | 0.099 | 0.394 | 7.68 | 0.991 |
| [0.02, 0.05) | 9549 | 0.059 | 0.112 | 0.393 | 6.70 | 0.993 |
| [0.05, 0.10) | 3853 | 0.078 | 0.158 | 0.391 | 5.04 | 0.979 |
| [0.10, 0.20) | 486 | 0.135 | 1.976 | 0.402 | 2.98 | 0.864 |
| [0.20, 0.50) | 251 | 0.878 | 3.882 | 0.528 | 0.60 | 0.426 |
| [0.50, 1.00) | 263 | 1.084 | 3.925 | 0.549 | 0.51 | 0.464 |
| [1.00, 2.00) | 321 | 1.697 | 4.074 | 0.574 | 0.34 | 0.343 |
| [2.00, 5.00) | 161 | 2.008 | 4.066 | 0.682 | 0.34 | 0.385 |

H1-A, by distance to the nearest object boundary: err p50 is 0.09 at 0-1 px and 0.06 beyond 12 px,
but err p90 is 3.78 at 0-1 px against 0.12 beyond 12 px, while sigma p50 is 1.26 against 0.39. So the
error near a boundary is bimodal: most pixels are fine, a large minority are wrong by 3 to 4 px.

**The answer to DK is yes, and the miscalibration runs in both directions.** In smooth regions the
sigma overstates the error by 5 to 11 times; at G above 0.5 it understates the error by 2 to 3 times.
The same pattern holds on H1-B1, H1-D2 and Test R (sigma/err 4.9-7.7 below G = 0.1 and 0.29-0.42
above G = 1.0).

**The Q3 calibration figure does not describe the current code.** `h1-calibration` on the same dev
seed now reports error median 0.063, sigma median 0.609 and ratio sigma/error 4.54 on H1-A (4.35 on
H1-B1, 4.21 on H1-D2), against the 1.405 / 1.833 / 1.26 recorded in
`Q3_FLOW_UNCERTAINTY_DIAGNOSTIC.md`. The Q3 table predates the renderer texture fix: the current
median error is 0.06 px, not 1.4 px. The Q3 document needs an errata note before its 1.22-1.41x
figure is used again; that figure is not the calibration of the code as it stands.

## DL: registered sigma correction

Registered before applying. Form: `m(G) = m_min + (m_max - m_min) * G^p / (G50^p + G^p)`, a sigmoid in
log G, applied as `sigma_corrected = sigma * m(G)` and depending only on the estimated field's own
gradient, so nothing from truth enters inference. Truth is used once, here, to establish the
relationship; that is calibration, not leakage.

Fitted on dev seed 11, pooled over H1-A, H1-B1, H1-D2 and Test R, weighted by bin count, against the
measured median residual per gradient bin: `p = 1.32`, `G50 = 0.860`, `m_min = 0.1009`,
`m_max = 3.7335`, weighted RMS 0.103 in multiplier units. Constants in
`src/experiments/h1/v2/calib.rs` with this provenance.

Fit quality, measured against the fit: at low G the fit gives 0.11 against 0.09-0.11 measured; at
G = 1.4 it gives 2.49 against 2.37-2.96; at G = 3.2 it gives 3.18 against 2.87-3.47. The knee is
where it fits worst: at G = 0.32 the fit gives 0.87 against 1.66 on H1-A but 0.69 on H1-D2, and at
G = 0.71 it gives 1.68 against 1.02 on H1-B1 and 2.29 on Test R. The knee position varies by scene
and a smooth three-parameter form cannot follow it. That is the fit's limitation, stated rather than
smoothed away.

After the correction, H1-A by gradient: sigma/err is 1.10, 0.94, 1.03, 1.09, 1.15, 0.51, 0.86, 0.83,
1.01 across the same bins, and within-1-sigma is 0.616, 0.537, 0.560, 0.577, 0.578, 0.406, 0.487,
0.495, 0.634. Before the correction the same figures were 10.86 to 0.34 and 0.957 to 0.343. So the
correction repairs the calibration across the gradient range except in the knee bin, where it halves
the discrepancy rather than removing it.

## DM: does the H1-A split survive the correction?

**No, it does not go away: the split survives and gets stronger.** With the corrected sigma, H1-A on
body support still selects k=2, with 14 of 520 particles split off (2.7%, was 19), boundary fraction
0.500 in the split-off group against 0.059 in the body cluster (was 0.474 against 0.056). The BIC
margin in favour of two clusters grows from 151 to 886, because a tighter interior sigma makes the
deviant particles stand out more, not less.

Other scenes with the corrected sigma, body support:

| scene | k | composition | note |
|---|---|---|---|
| h1-d2 | 2 | obj1 1.000 / obj2 0.993 | slightly better than 1.000 / 0.974 uncorrected |
| test-r | 2 | obj1 1.000 / obj2 1.000 | unchanged |
| h1-b1 | 3 | obj1 0.388 / 0.612, obj2 0.744 / 0.256 | **worse**: each body is cut in half spatially |

So the correction is a real calibration fix and a net loss for clustering: it repairs the sigma to
error ratio and it breaks the co-moving case, where the two bodies have no motion contrast to be
separated by and the tighter motion term makes the model cut through both of them spatially instead.
It is therefore implemented behind a flag (`--sigma-corrected`, default off) and is **not** adopted
as the default. Recorded as a negative result.

## DN: the size floor stays as a registered constraint

Kept. Stated: it removed no cluster on any of the four scenes at either support, and the smallest
cluster diameter observed was 7.5 px against the 7.0 px floor. It is geometric and will bite at other
resolutions and particle steps; it is not a fix for anything measured here.

## DO: rotation statistics, corrected provenance

The statistics 79.566 (H1-A), 4110.27 (Test R) and 14023.99 (H1-D2) are from the post-initialisation-
fix whole-field runs and stand. The pre-fix sweep did not contain Test R at all, and its H1-D2
background statistic was 14588.35, so those three values cannot have come from it; the H1-A value is
identical in both because the partition there is unchanged by the initialisation. Clean numbers:

| scene | background cluster | theta_dot | statistic | s (px) | effect across s |
|---|---|---|---|---|---|
| h1-a | 4232 particles | +9.0e-6 | 79.566 | 60.94 | 0.0005 px/frame |
| h1-d2 | 4025 particles | +1.18e-4 | 14023.99 | 60.25 | 0.0071 px/frame |
| test-r | 4034 particles | -6.4e-5 | 4110.27 | 60.64 | 0.0039 px/frame |

## DQ: registered amendment to the rotation statistic (approved by Crets, two conditions)

Registered before running, at 21:15 EET on 2026-12-18, HEAD 6965e1e plus the DK/DL work in the
working tree. The registered statistic is not replaced; a corrected statistic is reported alongside it
and the registered one stays in the record.

Statistic: `T = theta_dot^2 / var(theta_dot)` as registered. Amendment: estimate the spatial
correlation length `xi` of the cluster's own motion residuals, in pixels, from the empirical
autocorrelation of the residual field, and use an effective sample size
`n_eff = n / (pi * xi^2 / step^2)` where `step = 2` px is the particle grid. Then
`T_eff = T * (n_eff / n)`, since the variance of the estimate scales as 1/n for independent samples.
`xi` is measured from the cluster's own residuals, which are available at inference, so nothing from
truth enters. No new threshold is introduced: the comparison stays at 5.991.

Condition 1, Crets: before applying `n_eff`, measure whether `T` correlates with the cluster's
boundary-particle fraction. If high `T` coincides with a high boundary fraction, the problem is bias
from boundary flow contamination and `n_eff` alone is not enough; the fallback then is to exclude
boundary particles from the rotation test or to use a robust estimator. No effect-size bound is to be
added.

Condition 2, Crets: after the `n_eff` correction, `T_eff` must fall below 5.991 for static background
clusters. If it stays above, the problem is not variance, the analysis must be revisited and rotation
is not accepted.

Fallback if either condition fails: report it and return to the analysis rather than accepting the
correction.

## DF: effective-sample-size correction, run under Crets's two conditions

Run after the DK/DL work, as directed. The registered statistic `T` is kept and `T_eff` is reported
alongside it; nothing replaces the registered number.

### Condition 1: does `T` correlate with the cluster's boundary fraction?

Over 91 clusters collected from every scene, both supports and both fallback settings:

- Pearson `r(log10 T, boundary fraction) = 0.054`
- Spearman `rho = -0.057`
- The confound that does exist is cluster size: `r(log10 T, n) = 0.384`

**Condition 1 answer: no.** High `T` does not coincide with a high boundary fraction. The clusters
with the largest `T` are the large whole-field background clusters, whose boundary fractions are
0.035 to 0.053, i.e. the lowest in the data. The largest boundary fractions belong to tiny clusters
whose `T` is inflated by degeneracy instead (19 particles with 3 fitted parameters, residual variance
near zero). So the boundary-bias explanation for high `T` is not supported, and the fallback is not
indicated by this condition.

### Condition 2: does `T_eff` fall below 5.991 for static background clusters?

Whole-field static background clusters, estimated flow:

| scene | cluster | n | xi (px) | n_eff | T | T_eff | verdict |
|---|---|---|---|---|---|---|---|
| h1-a | background | 4232 | 3.0 | 598.7 | 79.566 | 11.256 | **above 5.991** |
| h1-d2 | background | 4031 | 9.0 | 63.4 | 14588.351 | 229.314 | **above** |
| test-r | background | 4047 | 5.0 | 206.1 | 13738.982 | 699.721 | **above** |
| h1-b1 | background | 4261 | 13.0 | 32.1 | 0.313 | 0.002 | below (T was already negligible) |

**Condition 2 fails on three of four scenes.** For h1-d2 the correction would have to reduce the
sample to fewer than two independent observations to reach 5.991, so no plausible correlation length
rescues it. Per Crets's instruction the problem is therefore not variance, rotation is not accepted
from this test, and the analysis returns to him rather than being repaired here.

### The registered fallback, also run

Excluding silhouette particles (`--exclude-boundary`, evaluator-only since the boundary comes from
truth) does not reduce the background rotation: `T` goes 79.566 to 110.075 on h1-a, 14588.351 to
12087.244 on h1-d2, 13738.982 to 12846.267 on test-r. The fallback fails in the same direction as
condition 2.

### What the measurement says

The fitted background rotation is a small, systematic, deterministic trend in the estimated flow
field, not noise: `theta_dot` is 9.0e-6, 1.18e-4 and -6.4e-5 rad/frame, which across the field radius
is 0.0005, 0.0072 and 0.0038 px/frame, i.e. 0.8%, 11% and 6.5% of the 0.06 px median flow error. A
significance test on 4000 correlated samples detects a sub-percent trend and reports it as rotation.
Neither variance scaling nor boundary exclusion can remove a deterministic trend, which is why both
conditions behave the way they do.

Consequence, recorded and not acted on beyond this: `T` remains usable as a diagnostic on body-sized
clusters, where it reads 0.039 to 8.504 and `T_eff` 0.006 to 5.195, and Test R's required outcome is
unchanged (two clusters, 100% / 100%). It cannot be used to certify "no rotation" on a large cluster.
Deciding what replaces it is a registered-test decision for Crets, so nothing was substituted.

## DT: the combined table

Rotation per cluster with boundary fraction, estimated flow, dev seed 11, body support, BIC-selected
fit:

| scene | cluster | n | theta_dot | T | T_eff | boundary fraction |
|---|---|---|---|---|---|---|
| h1-a | body | 501 | -0.001034 | 8.504 | 1.203 | 0.056 |
| h1-a | split-off | 19 | -0.014641 | 214373498 | 30327646 | 0.474 |
| h1-b1 | body A | 227 | -0.005459 | 5.032 | 0.131 | 0.106 |
| h1-b1 | body B | 221 | -0.004643 | 3.347 | 0.170 | 0.090 |
| h1-d2 | body A | 311 | +0.001039 | 6.700 | 0.948 | 0.087 |
| h1-d2 | body B | 293 | +0.000488 | 1.663 | 0.235 | 0.085 |
| test-r | body A | 283 | +0.000072 | 0.039 | 0.006 | 0.092 |
| test-r | body B | 283 | -0.000231 | 0.409 | 0.058 | 0.092 |

H1-A split survival, the DT question: it survives with the sigma correction on (k=2, 14 of 520
particles, boundary fraction 0.500 against 0.059) and with it off (k=2, 19 of 520, 0.474 against
0.056). The split-off group is half silhouette particles in both cases. The correction changes the
size of the group, not the fact of it.

Regression set after all of this, dev seed 11: h1-a object precision 0.842 estimated / 0.911 oracle,
h1-b1 0.707 / 0.872, false merge rate 0.000 on h1-a and 0.011 on h1-b1 oracle, fit time 222.8 ms
estimated against 218.99 ms at 6919e41. `cargo test --release`: 227 passed, 2 ignored.

## DU: pair statistics before any merge rule exists

Registered before the merge was written. Stage D's merge rule needs a motion-difference statistic,
and the specification's formula `T = ||v_i - v_j||^2 / (sigma_i^2 + sigma_j^2)` leaves the noise
scale open: per-point noise, or the uncertainty of the difference of two cluster means. The choice
is the design, not the threshold, so it is measured before the rule is written.

Command, dev seed 11, whole-field support (4800 particles on the step-2 grid), estimated flow,
cluster count by BIC except where a count is forced:

```
issue1 h1v2-unit-pairs --scenario h1-a|h1-b1|h1-d2 --seed 11 --config experiments/h1_motion_layers/config.toml [--k N]
```

Code: `src/experiments/h1/v2/units.rs` (`pair_report`), reported by `h1v2-unit-pairs`.
`v` is each cluster's rigid model evaluated at the midpoint of the two centroids; `dv_t` is the
distance between the fitted translations. `sigma_med` is the cluster's own median per-point sigma.

### Clusters, whole-field, BIC-selected count

| scene | k | cluster | n | t (px/frame) | theta_dot | sigma_med | residual rms | composition |
|---|---|---|---|---|---|---|---|---|
| h1-a | 2 | c0 body | 568 | (3.983, 0.969) | -0.002606 | 0.398 | 0.204 | obj1=491, obj0=77 |
| h1-a | 2 | c1 background | 4232 | (0.005, 0.001) | 0.000009 | 0.393 | 0.145 | obj0=4203, obj1=29 |
| h1-b1 | 4 | c0 body 2 | 253 | (3.525, 0.049) | -0.001965 | 0.520 | 0.402 | obj2=213, obj0=40 |
| h1-b1 | 4 | c1 background | 4261 | (0.011, 0.001) | 0.000023 | 0.393 | 0.401 | obj0=4241 |
| h1-b1 | 4 | c2 body 1 | 277 | (3.394, 0.020) | -0.005321 | 0.519 | 0.519 | obj1=217, obj0=60 |
| h1-b1 | 4 | c3 stray | 9 | (2.353, 1.453) | -0.152800 | 0.482 | 0.193 | obj0=5, obj2=4 |
| h1-d2 | 4 | c0 body 2 | 371 | (-4.967, 0.036) | -0.000087 | 0.490 | 0.206 | obj2=293, obj0=78 |
| h1-d2 | 4 | c1 collapsed | 0 | - | - | - | - | - |
| h1-d2 | 4 | c2 background | 4025 | (-0.009, -0.004) | 0.000118 | 0.393 | 0.303 | obj0=4015 |
| h1-d2 | 4 | c3 body 1 | 404 | (-2.940, 0.044) | 0.002831 | 0.464 | 0.284 | obj1=309, obj0=92 |

### The four pairs the decision needs, three denominators

| pair | contact | min particle distance | dv at midpoint | D1 cluster sigma | D1 global sigma (0.393) | D2 means, reported sigma | D3 means, measured residual |
|---|---|---|---|---|---|---|---|
| h1-a body / background | yes | 2.0 px | 4.085 | 53.46 separate | 54.06 separate | 52996 separate | 212379 separate |
| h1-a body / split-off (k=3, 5 particles) | yes | 2.0 px | 2.078 | 8.63 ambiguous | 13.98 separate | 62.90 separate | 3911 separate |
| h1-b1 body 1 / body 2 | **no** | 26.0 px | 0.578 (dv_t 0.134) | 0.62 merge | 1.08 merge | 167.01 separate | 189.03 separate |
| h1-d2 body 1 / body 2 | **yes** | 2.0 px | 1.982 | 8.62 ambiguous | 12.70 separate | 3326.71 separate | 12502.36 separate |

Thresholds: 5.991 (95%) and 9.21 (99%), 2 dof, as registered.

### What the measurement says

1. **D2 and D3 cannot be the merge rule.** With 250 to 4300 particles per cluster the cluster mean
   is measured to about 0.02 px, so any real motion difference is significant by three to five
   orders of magnitude. Under those denominators nothing ever merges, including the boundary layer
   that is supposed to merge. They answer "is the mean difference resolvable", not "is this the
   same motion", and the first question is always yes at this sample size.
2. **D1 with the cluster's own sigma is the only usable denominator**, and it is the one the
   observation model itself uses for those points. The whole-field sigma is a different number:
   `h1-calibration` reports 0.609 over all 19200 pixels, while the particles that reach Stage C
   carry a median of 0.393, because densification spreads confidence over interpolated pixels that
   are not sampled as particles. Using 0.609 for every point moves h1-a body/background from 53.5
   to 22.5, still separate, but it is not the sigma of the points being compared.
3. **The specification's expected numbers do not reproduce on this build.** Body/split-off is 8.63
   (ambiguous band), not 2.56; body/background is 53.5, not 10.2. The reason is measured: the body
   moves at 4.0 px/frame after the renderer texture fix and the boundary layer at half of that, so
   the motion difference is 2.08 px/frame against a per-point sigma of 0.4 to 0.6. T = 2.56 would
   need sigma 0.65 for both clusters.
4. **H1-A has no split-off cluster at the BIC-selected count.** Whole-field k=2 gives body (568)
   and background (4232) and nothing else; the split-off is a body-support phenomenon (19 of 520
   without the sigma correction, 14 with it), and on the whole-field path at k=3 it is 5 particles,
   not 14. Stage D therefore has nothing to merge on H1-A at the count the inference path selects.
5. **Rule 2 is load-bearing, measured.** The two H1-B1 bodies differ by 0.134 px/frame of
   translation, T = 0.62, so motion alone merges them; only their 26 px separation prevents it.
   This is the case Rule 2 exists for, and it is the only thing between Stage D and a false merge
   on H1-B1.
6. **H1-D2's two bodies are in contact at particle resolution** (minimum distance 2.0 px, T = 8.62,
   ambiguous band), so Rule 2 does not protect them and Rule 3 fires instead of a decision. The
   contact is created by contaminating particles: the body clusters carry 78 of 371 and 92 of 404
   background particles, and it is those assigned particles that touch. Contact measured on
   particle adjacency is contact between assignments, including wrong ones.
7. **Small clusters are unstable and can carry nonsense.** h1-b1 at k=4 has a 9-particle cluster
   with theta_dot = -0.153 rad/frame; h1-d2 at k=4 has an empty cluster; h1-d2 at k=3 collapses
   both bodies into one 768-particle cluster with theta_dot = 0.0164. A merge rule has to run on a
   fit whose k is defensible, and cannot repair a fit that has already absorbed a body.

### Decision taken from this measurement, before writing the rule

The merge rule uses D1 with each cluster's own median per-point sigma. It is the only denominator
that separates the pairs that must separate and can merge the ones that should, and it is the
noise the observation model already assigns to those points. D2 and D3 are recorded and rejected
with their numbers. The rule keeps the registered thresholds, the contact requirement, the
ambiguity band and the falsification list unchanged.

## DV: the three signals, and whether an edge threshold can be derived independently

Registered before any merge commit. The motion statistic alone was measured to be the wrong
question: it asks whether two clusters move alike, and the boundary layer of one surface does not.
The second signal is the image edge on the shared boundary. Command, dev seed 11, whole field
unless stated:

```
issue1 h1v2-unit-pairs --scenario S --seed N [--k K] [--support body] --config experiments/h1_motion_layers/config.toml
```

Edge statistic (`units::pair_edge`): mean grey-level gradient magnitude at the midpoints of
touching particle pairs, divided by the frame's median gradient magnitude. A silhouette reads
high; a line inside one surface reads about 1. Size ratio is min(n_i,n_j)/max(n_i,n_j).

### H1-A, the pair the merge is for, under every configuration measured

| configuration | clusters | n (body / split-off) | dv at midpoint | T (D1, cluster sigma) | edge ratio to body | edge ratio to background | size ratio | fallback margin |
|---|---|---|---|---|---|---|---|---|
| whole field, BIC k=2 | 2 | 568 / none | - | - | - | 2.676 | - | - |
| whole field, k=3, seed 11 | 3 | 568 / 5 | 2.078 | 8.63 ambiguous | 0.999 | 2.530 | 0.0088 | 1.04 |
| whole field, k=3, seed 13 | 2 | 571 / none | - | - | - | 2.874 | - | - |
| whole field, k=3, seed 17 | 3 | 568 / 9 (all background) | 0.610 | 0.81 merge | 3.548 | 1.066 | 0.0158 | 27.8 |
| body support, BIC k=2, seed 11 | 2 | 501 / 19 | 4.428 | 26.65 separate | 1.481 | - | 0.0379 | - |

The split-off is not stable across development seeds: 5 particles on seed 11, absent on seed 13,
9 particles of pure background on seed 17. On body support at seed 11 it is the 19 particles the DT
table records, and its fitted translation is -0.335 px/frame, near the background's zero, not half
the body's velocity: a rigid fit over a scattered silhouette band is degenerate and its rotation
comes out at -0.0146 rad/frame.

### Can tau_edge be derived on a set that excludes H1-A?

Contacting pairs, dev seed 11, every other H1 scenario, edge ratio:

| scene | pair | edge ratio | boundary pairs | size ratio |
|---|---|---|---|---|
| h1-b1 | c0-c1 | 2.850 | 68 | 0.0594 |
| h1-b1 | c0-c3 | 1.895 | 8 | 0.0356 |
| h1-b1 | c1-c2 | 2.764 | 84 | 0.0650 |
| h1-b1 | c1-c3 | 4.652 | 6 | 0.0021 |
| h1-b2 | c0-c1 | 1.635 | 6 | 0.0073 |
| h1-b2 | c0-c2 | 0.688 | 38 | 0.0472 |
| h1-b2 | c1-c2 | 1.384 | 226 | 0.1536 |
| h1-c | c0-c1 | 1.800 | 1 | 0.0367 |
| h1-c | c0-c2 | 1.193 | 14 | 0.0031 |
| h1-c | c0-c3 | 1.933 | 5 | 0.0491 |
| h1-c | c1-c2 | 1.401 | 147 | 0.0849 |
| h1-c | c1-c3 | 1.221 | 2 | 0.7486 |
| h1-c | c2-c3 | 2.779 | 103 | 0.0636 |
| h1-d1 | c0-c1 | 1.412 | 6 | 0.0037 |
| h1-d1 | c0-c2 | 2.817 | 22 | 0.0207 |
| h1-d1 | c1-c2 | 2.154 | 194 | 0.1780 |
| h1-d2 | c0-c2 | 1.954 | 76 | 0.0922 |
| h1-d2 | c0-c3 | 2.572 | 24 | 0.9183 |
| h1-d2 | c2-c3 | 1.978 | 122 | 0.1004 |
| h1-e | c0-c1 | 1.184 | 11 | 0.6648 |
| h1-e | c0-c2 | 2.012 | 19 | 0.4497 |
| h1-e | c0-c3 | 0.945 | 58 | 0.0436 |
| h1-e | c1-c2 | 1.054 | 32 | 0.2990 |
| h1-e | c1-c3 | 1.843 | 79 | 0.0290 |
| h1-e | c2-c3 | 2.073 | 183 | 0.0970 |
| test-r | c0-c3 | 2.033 | 86 | 0.0925 |
| test-r | c1-c2 | 1.200 | 7 | 0.0342 |
| test-r | c1-c3 | 2.024 | 89 | 0.0942 |
| test-r | c2-c3 | 1.077 | 11 | 0.0032 |

Minimum on this set: 0.688 (h1-b2 c0-c2), then 0.945 (h1-e c0-c3), 1.054, 1.077, 1.184, 1.193,
1.200, 1.221. The H1-A split-off reads 0.999 whole-field and 1.481 on body support.

**No threshold separates the split-off from the rest of this set.** A merge rule "edge below tau"
must have tau above 0.999 to merge the H1-A split-off, and every tau above 0.999 also merges the
h1-b2 0.688 pair and the h1-e 0.945 pair. Those pairs are unlabelled here: they look like the same
boundary-layer phenomenon, and if they are, the edge signal is consistent across scenes rather than
wrong. But consistency is not validation, and this set contains no ground-truth label for either
pair, so no tau can be derived from it and none is registered.

### The other two signals, reported and not promoted

- **Size ratio** does not separate either. The split-off's 0.0088 (whole field) and 0.0379 (body
  support) sit inside the range of pairs that must stay apart: 0.0021, 0.0031, 0.0032, 0.0037 on
  the derivation set. Smallness is not fragmentation.
- **Nearest large cluster by motion** is unreliable exactly where it is needed, as the specification
  anticipated. On the whole-field split-off the two distances are 8.63 to the body and 8.29 to the
  background, a margin of 1.04, so the assignment is a coin toss between the two. Where the margin
  is clean (h1-b1's 9-particle cluster, margin 116) the cluster is background contamination and
  merging it into a body is the wrong answer.

### What merging does to the unit's motion, measured

If the merged unit refits on the union, the boundary particles re-enter the body's motion estimate.
Body support, seed 11: the body fit moves from t = (3.982, 0.992) to (3.915, 0.980), a change of
0.068 px/frame, 1.7 per cent of the body's 4.0 px/frame, and the rotation moves from -0.001034 to
-0.001295. If the unit keeps the body's fit and only relabels membership, the change is zero by
construction. Both are recorded; the rule that ships must state which it does.

### Consequence for H1-A's claim

H1-A's motion-only result stands as it was measured: whole-field k=2, body and background, no
third cluster at the selected count; body support k=2 with a 19-particle split-off at boundary
fraction 0.474 and BIC margin favouring the split. Nothing here changes that number, and an edge
rule at Stage D would be a separate mechanism with a separate claim, not a repair of the motion
result. No merge rule is registered from this table: the edge threshold cannot be derived on an
independent set, the size signal does not separate, and the motion signal is the wrong question.

## DW: the Otsu rule, registered before the run

Registered before measurement, dev seed 11, no merge code in the tree.

**The rule, not the number.** tau_edge is Otsu's two-class split of the per-frame Sobel-magnitude
histogram, computed by the image itself. No constant is written anywhere. A contacting pair merges
when its boundary is on the weak side of tau.

**Frame scope, fixed before the run.** One tau per window: the median of the per-frame Otsu
thresholds over the scene's frames (8 frames at 160x120), and one decision per pair taken from the
boundary samples in the last frame. Per-frame decisions were rejected in advance because a
threshold that flips frame to frame is the temporal-instability risk the specification names, and
because a single window threshold has no free choice to make after the data are seen.

**Fallback order, registered in advance.** If Otsu does not put tau between the background and the
silhouette on all three scenes, the fallback is a threshold calibrated on a different scene at the
same dev seed (H1-B1 or H1-D2), applied blind to H1-A. If that also fails, the edge values are
reported descriptively and no edge rule is registered.

**Prediction registered alongside it, by the parent, before the run:** Otsu will split between
interior texture and background on H1-A rather than at the silhouette, because those two modes hold
most of the pixels and Otsu trades between-class variance against class mass.

### Check 1, Otsu tau per image: FAILS, and not in the direction predicted

| scene | tau per frame | window median | mass below / above | mean below | mean above |
|---|---|---|---|---|---|
| h1-a | 22.36 to 22.55 | 22.361 | 0.984 / 0.016 | 5.64 | 39.50 |
| h1-b1 | - | 23.949 | same structure | - | - |
| h1-d2 | - | 24.870 | same structure | - | - |

Otsu did not split between interior texture and background. It split the bulk of the image (98.4 per
cent of pixels, mean gradient 5.64) from a thin high-gradient tail (1.6 per cent, mean 39.50): the
silhouette band. The prediction is wrong in direction, and the reason is visible in the masses:
the silhouette's gradients are seven times the bulk, so between-class variance is maximised by
cutting above the silhouette, not inside the texture.

The consequence is decisive: tau 22.4 sits four times above the body/background boundary median
(8.6). Every contacting pair on all three scenes has a boundary median below tau, so a rule "merge
when the boundary is weak" would merge every pair, including body with background. Check 1 fails and
the registered fallback applies.

### Check 2, the three H1-A boundary pairs: FAILS on the absolute statistic

Whole field, k=3 forced, dev seed 11 (the only configuration that holds body, background and
split-off at once). Boundary gradient median with IQR, and the ratio to the frame median (5.72):

| pair | boundary pairs | median | IQR | mean | ratio to frame median |
|---|---|---|---|---|---|
| body / split-off | 6 | 8.25 | 2.73 to 10.36 | 6.18 | 1.080 |
| body / background | 116 | 8.75 | 5.65 to 22.21 | 15.09 | 2.636 |
| split-off / background | 12 | 7.01 | 3.23 to 9.87 | 12.73 | 2.225 |

The required ordering, split-off/body below tau below body/background, does not hold on the median:
8.25 against 8.75 is no separation at all, and only six boundary samples carry the first number. The
ordering does hold on the mean and the ratio (1.08 against 2.64), because the body/background
boundary is heavy-tailed: most of its samples are ordinary texture and a minority are silhouette.
A median test cannot see that, and the mean is the statistic the earlier tables used.

Body support is different and is not the inference path: there the split-off is the 19-particle
silhouette band, its boundary to the body has median 3.38 (IQR 3.12 to 7.21, 21 samples) against a
frame median of 5.72, and the ratio is 1.343. That is a real, weak boundary, and it is measured on a
fit that only exists because ground truth chose the particles.

### Check 3, size ratios

Whole field k=3, seed 11: split-off/body 5/568 = 0.0088, split-off/background 5/4227 = 0.0012.
Body support: 19/501 = 0.0379. On the derivation set of DV the must-keep pairs already reach
0.0021, 0.0031, 0.0032 and 0.0037, so smallness alone does not mark a fragmentation, and this check
does not separate the split-off either. Reported, not promoted.

### Check 4, no refit: verified bit-identical

Refitting the same member set reproduces the stored `t` and `theta_dot` bit for bit on every cluster
of all three scenes, whole field and body support, so a unit that holds the Stage C fit cannot drift
from it:

| scene / cluster | t before | theta before | bit-identical after refit |
|---|---|---|---|
| h1-a body | (3.983292, 0.969176) | -0.00260645 | true |
| h1-a split-off | (1.973809, 0.581122) | -0.00330321 | true |
| h1-b1 body 1 | (3.393653, 0.019946) | -0.00532127 | true |
| h1-b1 body 2 | (3.524864, 0.049241) | -0.00196474 | true |
| h1-d2 body 1 | (-2.940441, 0.043919) | 0.00283127 | true |
| h1-d2 body 2 | (-4.967450, 0.036134) | -0.00008747 | true |

The contrast is the point: if the unit refitted on the union, the body fit would move from
(3.982, 0.992) to (3.915, 0.980) on body support, 0.068 px/frame, and the rotation from -0.001034
to -0.001295. With no refit that change is zero by construction, and it is shown rather than
asserted.

### DW verdict: no edge rule is registered

Check 1 fails, and its registered fallback fails for the same reason: the same histogram shape
appears on H1-B1 and H1-D2, whose window taus are 23.9 and 24.9 against boundary medians of 6.7 to
7.9. Check 2 fails on the median, and its ratio form fails on the DV derivation set, where must-keep
pairs reach 0.688 and 0.945 against the split-off's 1.08. Check 3 does not separate. Check 4 passes.

Three of the four checks that gate the merge do not pass, so no Stage D merge code is written and no
threshold is registered; the edge statistic is recorded descriptively with its numbers. H1-A's
motion result is untouched: whole-field k=2, body and background, no third cluster at the selected
count; body support k=2 with the 19-particle split-off at boundary fraction 0.474.

## DX: strong-class fraction, registered before the run

Registered before measurement, dev seed 11, no merge code in the tree.

**Statistic.** The boundary is heavy-tailed, so the median throws the signal away. For each pair,
the fraction of boundary gradient samples strictly above the frame's Otsu tau, which is the
strong-class boundary the image chose for itself. Reported with a Wilson 95 per cent interval.

**Success criterion, on the derivation set only** (every H1 scenario except H1-A, whole field, seed
11): let V be the smallest Wilson lower bound among the must-keep pairs. Separation counts if, and
only if, V is above zero and the H1-A split-off's Wilson upper bound is below V. If the must-keep
fractions reach down to zero on the derivation set, the route ends there and no threshold is taken
from H1-A.

**Frame scope** stays as in DW: one tau per window, the median of the per-frame Otsu thresholds.

### DX result: the fraction test fails on the derivation set, so the edge route ends

Strong-class fraction (boundary samples above the frame's Otsu tau), Wilson 95 per cent interval:

| pair | count / n | fraction | Wilson 95% |
|---|---|---|---|
| h1-a body / split-off, whole field k=3 | 0 / 6 | 0.000 | 0.000 to 0.390 |
| h1-a body / background, whole field k=3 | 29 / 116 | 0.250 | 0.180 to 0.336 |
| h1-a split-off / background, whole field k=3 | 3 / 12 | 0.250 | 0.089 to 0.532 |
| h1-a body / split-off, body support | 2 / 21 | 0.095 | 0.027 to 0.289 |
| h1-e c0-c3, must keep | 0 / 58 | 0.000 | 0.000 to 0.062 |
| h1-c c0-c2, must keep | 0 / 14 | 0.000 | 0.000 to 0.215 |
| h1-e c0-c1, must keep | 0 / 11 | 0.000 | 0.000 to 0.259 |
| test-r c2-c3, must keep | 0 / 11 | 0.000 | 0.000 to 0.259 |
| h1-b1 c1-c3, must keep | 2 / 6 | 0.333 | 0.097 to 0.700 |

The derivation set reaches down to zero on nine pairs, one of them with 58 samples (h1-e c0-c3).
Under the registered criterion V is therefore zero, and the criterion says the route ends there. It
does: the H1-A split-off's 0.000 cannot be separated from a must-keep pair with the same statistic
and a larger sample. The fraction test is the third edge statistic to fail, after the absolute
median (DW check 2) and the ratio (DV derivation set), and it fails for the same underlying reason:
the boundary between a surface and its own silhouette band is not distinguishable, by any single
number, from the boundary between two surfaces on this renderer.

### Which support H1-A's registered criterion evaluates

`H1_PROTOCOL.md`, "Acceptance criteria (preregistered)", first bullet: **H1-A** requires a 50 per
cent reduction in mean fragmentation against the SLIC baseline on the **estimated-flow** test run,
mean pixel purity at least 0.8, foreground recall not more than 0.05 below the baseline, and
consistency on at least 70 per cent of test seeds. The scenario is one rigid surface, one object,
one motion mode.

Nothing in that criterion names a cluster count, a split-off group, or body support: the measure is
fragmentation on the estimated-flow run, and the test seeds 101-149 are still unexecuted. The
19-particle split-off at boundary fraction 0.474 is a ground-truth-restricted diagnostic
(`support=body`), which is evaluator-only and not the inference path. A motion NO-GO recorded on the
strength of the split-off alone is therefore stronger than the registered criterion supports, and
`H1_PROTOCOL.md` already records the criterion as unsatisfiable as written, with replacement wording
pending.

The narrower, defensible statement: on the inference path H1-A selects k=2 (body and background)
with no third cluster at dev seed 11; the body-support diagnostic shows a boundary-layer split; the
registered criterion cannot be evaluated until its wording is amended and the frozen test seeds run.

### DX recommendation, not built

No third edge statistic is tried. The recommendation to the owner is to stop repairing, keep the
motion claim as measured, and register the silhouette band as an ambiguity class under the Issue 11
mechanism, because those pixels are mixed coverage by construction and belong to neither unit. That
is a proposal for the owner to rule on; no code for it exists.

### Retraction, recorded next to the protocol quote

The parent's morning record of "H1-A motion NO-GO" is retracted, and the retraction belongs here so
no later reader revives it. What stands at commit `b7db4ec`, and nothing more: on the inference path
H1-A selects k=2, body plus background, with no third cluster at dev seed 11; the body-support
diagnostic shows the boundary-layer split (19 particles, boundary fraction 0.474); the registered
H1-A criterion cannot be evaluated as written, its replacement wording is the owner's, and test
seeds 101-149 have not been run. The prepared frozen run is in `FROZEN_RUN_PREP.md` and is not
executed.
