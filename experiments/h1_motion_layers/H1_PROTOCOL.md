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
