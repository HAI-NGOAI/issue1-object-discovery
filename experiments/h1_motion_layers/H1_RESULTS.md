# H1 results

Development seeds only (11, 13, 17, 19, 23, 29, 31, 37). **The test seeds were not run.** The
preregistered criterion for H1-A fails on the development split, and running the test seeds could
only confirm a failure the protocol already implies; the seeds stay unused so the test split
remains clean for any future, differently-designed attempt.

Configuration: the frozen `H1_PROTOCOL.md` at commit fb72307, `experiments/h1_motion_layers/config.toml`,
candidate = motion layers + long-term trajectories + spatial support components. Numbers are from
seed 11; where seeds vary the range is given.

## The central finding: oracle versus estimated flow

| Scenario | flow | modes | GT modes | covering components | coverage | pair F1 | object precision | object recall | false-merge rate |
|---|---|---|---|---|---|---|---|---|---|
| H1-A | oracle | 2 | 1 | 2 | 0.94 | 0.95 | 0.79 | 0.94 | 0.000 |
| H1-A | estimated | 4 | 1 | 14 | 0.62 | 0.67 | 0.40 | 0.62 | 0.000 |
| H1-B1 | oracle | 2 | 1 | 2 | 0.96 | 0.98 | 0.75 | 0.96 | 0.000 |
| H1-B1 | estimated | 4 | 1 | 4 | 0.50 | 0.66 | 0.99 | 0.50 | 0.000 |
| H1-B2 | oracle | 2 | 1 | 2 | 0.95 | 0.64 | 0.41 | 0.95 | 0.905 |
| H1-B2 | estimated | 4 | 1 | 6.5 | 0.62 | 0.56 | 0.40 | 0.62 | 0.349 |
| H1-C | oracle | 2 | 3 | 2 | 0.97 | 0.97 | 0.89 | 0.97 | 0.000 |
| H1-C | estimated | 4 | 3 | 12 | 0.50 | 0.63 | 1.00 | 0.50 | 0.000 |
| H1-D1 | oracle | 3 | 1 | 3.5 | 0.95 | 0.93 | 0.82 | 0.95 | 0.002 |
| H1-D1 | estimated | 4 | 1 | 3 | 0.62 | 0.63 | 0.98 | 0.62 | 0.137 |
| H1-D2 | oracle | 2 | 2 | 2.5 | 0.92 | 0.90 | 0.51 | 0.92 | 0.003 |
| H1-D2 | estimated | 4 | 2 | 14 | 0.58 | 0.64 | 0.39 | 0.58 | 0.000 |
| H1-E | oracle | 2 | 1 | 2 | 0.89 | 0.88 | 0.97 | 0.89 | 0.000 |
| H1-E | estimated | 4 | 1 | 13 | 0.44 | 0.56 | 0.38 | 0.44 | 0.000 |

Mode ARI against ground-truth motion modes: H1-C 0.03 (oracle) / 0.09 (estimated) with 3 true
modes; H1-D2 0.00 / 0.06 with 2 true modes; every other scenario has one true mode, so ARI is not
informative there.

Baseline comparison, pair F1 (SLIC over-segmentation as components, same frames and same flow):
H1-A 0.12, H1-B1 0.28, H1-B2 0.28, H1-C 0.20, H1-D1 0.21, H1-D2 0.22, H1-E 0.19. The candidate
beats the baseline on pair F1 in every scenario and both conditions, and it is still not enough for
the H1-A criterion, which is about fragmentation and coverage rather than pairs.

## Mode count: three noise-model variants, none of which moved it

| variant | H1-A estimated modes | covering components | coverage | pair F1 | object precision | object recall |
|---|---|---|---|---|---|---|
| uniform variance (floor 0.25) | 4 | 33 | 0.56 | 0.52 | 0.62 | 0.56 |
| per-mode covariance from residuals | 4 | 35 | 0.54 | 0.48 | 0.98 | 0.54 |
| propagated dense uncertainty | 4 | 39 | 0.44 | 0.37 | 0.51 | 0.44 |

Truth is 1 mode. The count never moved, and honest uncertainty made coverage worse, because fewer
pixels carry enough weight to hold a coherent support.

## Trajectory term: a measured trade, not a free win

H1-A estimated, with the propagated-uncertainty noise model:

| | covering components | coverage | pair F1 | object precision | object recall |
|---|---|---|---|---|---|
| without trajectories | 39 | 0.44 | 0.37 | 0.51 | 0.44 |
| with trajectories | 14 | 0.62 | 0.67 | 0.40 | 0.62 |

It buys recall with precision through boundary bleed: trajectories along a body boundary average
body and background flow, are assigned to the body, and drag a band of background in.

## What H1-B1 establishes

The false-merge criterion is met in both conditions: false-merge rate 0.000 on the two separated
objects that share one motion model, and the separated supports stay separate (2 and 4 covering
components). This is the real risk of a motion-layer formulation and the candidate does not
exhibit it. Combined with H1-A, the finding is that the model **under-assembles rather than
over-merges**, and the fault is in the motion evidence, not in the merge criterion.

## Negative results, all measured

1. **Post-hoc mode merge at 0.35 px**: 1 covering component, coverage 1.00, pair F1 1.00, object
   precision 0.11 — collapsed the object's mode into the background's. Rejected.
2. **Spatial-coherence penalty inside selection**: no change at all (4 modes). Per-candidate scores
   show BIC buys 2600-3300 per mode while the penalty is 8-28, two orders of magnitude apart.
3. **Per-frame trajectory fitting**: 108 covering components, coverage 0.44, pair F1 0.34, object
   precision 0.32, because the pixel-to-observation mapping indexed observations by trajectory id.
   Reverted.
4. **Propagated dense uncertainty**: mode count unchanged, coverage 0.56 -> 0.44.

## Not measured

* Ambiguity sets at disocclusion and the calibration metrics (Brier, ECE, risk-coverage): the
  implementation emits no ambiguity status, so H1-B2's criterion cannot be evaluated. It is
  reported as not demonstrated, not as passed.
* The flexible-versus-affine held-out comparison on H1-E: the flexible family is implemented but
  the comparison was not run, so H1-E's criterion is not demonstrated either.
* Trajectory quality metrics, runtime and memory tables, and the section-15 visual diagnostics.
