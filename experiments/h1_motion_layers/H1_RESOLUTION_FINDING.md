# Motion alone cannot separate surfaces below about 1.3 px at this resolution

Measured, not argued. Estimated condition, fixed scenes, dev seed 11, per-point flow error against
the rendered truth field:

| scenario | error median | error mean | error p90 | reported sigma median | sigma / error | within 1 sigma |
|---|---|---|---|---|---|---|
| H1-A | 1.405 | 1.580 | 2.832 | 1.833 | 1.26 | 0.647 |
| H1-B1 | 1.254 | 1.473 | 2.786 | 1.745 | 1.32 | 0.681 |
| H1-B2 | 1.223 | 1.543 | 3.145 | 1.828 | 1.29 | 0.675 |
| H1-C | 1.256 | 1.536 | 3.044 | 1.653 | 1.24 | 0.649 |
| H1-D1 | 1.132 | 1.283 | 2.547 | 1.617 | 1.41 | 0.707 |
| H1-D2 | 1.248 | 1.399 | 2.605 | 1.648 | 1.32 | 0.682 |
| H1-E | 1.268 | 1.594 | 3.251 | 1.769 | 1.22 | 0.652 |

The uncertainty is calibrated: sigma is 1.22-1.41x the measured error, and 65-71% of points fall
within one sigma against the 63% a calibrated 2D Gaussian gives. So the estimator is not
over-claiming; it is reporting the error it actually has.

**Consequence.** Two surfaces whose velocities differ by less than roughly the estimator's error
cannot be separated from motion evidence alone, and that error is 1.13-1.41 px median at 160x120
with this tracker. Every scenario in H1 v1 that asked for a 0.6-1.2 px separation was asking for
less than the estimator can resolve, and the model's refusal to split them was correct.

**What this implies for the architecture.** A motion-only channel is insufficient by measurement,
not by preference. Any pipeline that must separate two surfaces moving alike - a body and its
shadow, a body and its reflection, two touching objects, a body against a similar distractor - needs
the boundary, contact and occlusion channels. Those are necessary rather than optional, and that is
the strongest measured argument the project has for the multi-channel direction.

**Inside bodies the sigma is over-conservative in the other direction**: measured body error is 0.04
to 0.71 px median against a reported sigma of 0.59 to 1.08 px, i.e. 1.1 to 13.4 times the actual
error. A body differs from the static background by 0.6-1.6 px while carrying 0.6-1.1 px of sigma
inside it, so the separation sits at about one sigma. That is the specific mechanism by which a
moving body fails to become its own component even with oracle flow.

## T/U: the 1.6 px overshoot is not a convergence or seed-selection artefact

Both candidate repairs for the level-scaling fix's small-motion overshoot were measured on the
synthetic translation sweep (dev seed 11, magnitudes 1.6/2.5/4.0/6.0 px, directions x/y/diagonal,
ratio = recovered/applied).

**T (convergence).** `cfg.iterations` at 6, 12, 24 and 48 gives an identical table
[1.336, 1.401, 2.316, 1.014, 1.017, 1.832, 1.000, 1.000, 1.581, 1.000, 1.000, 1.380]. The
overshoot is not under-convergence; more iterations change nothing.

**U (magnitude gate).** Discarding the inter-level seed when `max(|guess|)` is within
`window_radius` (3 px) was implemented and measured: [0.527, 0.320, 1.338, 0.703, 0.398, 1.185,
0.916, 0.886, 1.400, 0.967, 0.953, 1.359]. It is worse in both regimes. At 1.6 px it recovers
0.527 instead of 1.336, i.e. worse than the pre-fix 1.044, so the seed is not the cause of the
small-motion overshoot; and at 4.0 px it falls to 0.916/0.886 because the intermediate-level seed
is what carries large motion into the finest level (a from-zero finest-level run saturates near
2.1 px, not `window_radius` = 3). Reverted.

**Variant: sub-pixel noise floor.** Rescaling only when `max(|guess|) > 0.5` px gives
[1.335, 1.401, 2.322, 1.014, 1.017, 1.839, 1.000, 1.000, 1.581, 1.000, 1.000, 1.380], i.e. a no-op:
coarse-level estimates are always above 0.5 px. Reverted.

Conclusion: within this estimator, no per-level seed policy separates the two regimes. The scaling
fix is correct for motion well above the resolution floor and overshoots motion near it
(1.6 px -> +34%, diagonals worse still). Issue 1 renders at 1.7 px per axis, which is in the
overshoot regime, so the fix cannot ship as the default until the envelope is decided.

## X/Y: rig validation, and the fix measured on real scenes

X. Body velocity recovered by the estimator on the H1 scenes (estimated condition, dev seed 11,
mean over the body mask), fix in and out. These scenes render bodies analytically from
coordinates, so the pair itself carries no resampling:

| scene | declared | pre-fix mean | fix mean |
| --- | --- | --- | --- |
| H1-A | [4.00, 1.00] | [2.580, -0.862] | [4.005, 1.004] |
| H1-B1 | [3.50, 0.00] | [3.073, 0.146] | [3.518, -0.005] |
| H1-D1 | [-3.50, 0.00] | [-2.889, 0.373] | [-3.510, 0.024] |
| H1-D2 | [-3.00, 0.00] | [-2.556, -0.746] | [-3.978, -0.002] |

D2's mask spans two bodies moving at different speeds, so its mean is not the declared value;
its median is -2.965 pre-fix and -3.051 with the fix, against -3.00 declared. On the other three
scenes the fix takes the error from 12-35% down to under 0.5%.

Y(i). Whole-pixel shifts, no interpolation: 4 px and 6 px both recover exactly (4.000000, 6.000002)
with the fix in and with it out. The rig's integer ground truth is sound.

Y(ii). Analytic pair against bilinear pair at the same displacement, on a smooth closed-form
moving texture: they agree within 0.05 px at every displacement tested (1.6, 2.5, 4.0, 6.0 and
4.24 diagonal), and both recover the applied value to within 1%. Bilinear resampling is therefore
not biased relative to analytic sampling on well-sampled content. The interpolation hypothesis is
refuted as the cause of the synthetic overshoot.

Y(iii), added because Y(ii) did not explain the sweep: the same comparison on near-Nyquist content
(0.4 cycles/px). Both pair constructions fail there together (pre-fix, 4.0 px: analytic 1.576,
bilinear 1.572), so the failure follows the content, not the resampling. With the fix in, the
near-Nyquist case degrades further (2.5 px horizontal: [3.588, 7.414]).

Conclusion: the synthetic sweep's overshoot at 1.6 px is content aliasing in the box-downsampled
pyramid, which the scaling then amplifies; it is not an artifact of the rig's bilinear ground
truth, and it does not appear on the analytically rendered H1 scenes, where the fix is the better
estimator by a wide margin. The fix ships; `h1-synth-sweep` is documented as an aliasing stress
case for high-frequency content, not as the acceptance benchmark, and Issue 1's acceptance test
(W) must be run on a scene pair, not on the bilinear sweep.
