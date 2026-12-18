# Measured complexity of the common-factor step

Fitted SVD exponent against `M*T*min(M,T)`: **0.765** (1.0 = linear in the stated work unit).

## Full SVD per primal step (measured)

| M | T | calls | us/call | ns/element | seconds per M*T*min(M,T) |
|---|---|---|---|---|---|
| 8 | 12 | 20 | 5.09 | 53.04 | 6.630e-9 |
| 16 | 24 | 20 | 21.23 | 55.29 | 3.455e-9 |
| 24 | 32 | 20 | 50.33 | 65.54 | 2.731e-9 |
| 32 | 48 | 20 | 109.60 | 71.36 | 2.230e-9 |
| 48 | 64 | 20 | 287.28 | 93.52 | 1.948e-9 |

## Elementwise operators (measured, microseconds per call)

| M | T | gradients | objective (nuclear supplied) | D_t | group projection |
|---|---|---|---|---|---|
| 8 | 12 | 0.23 | 0.16 | 0.05 | 0.11 |
| 16 | 24 | 0.47 | 0.62 | 0.23 | 0.32 |
| 24 | 32 | 0.86 | 1.18 | 0.42 | 0.59 |
| 32 | 48 | 1.71 | 2.37 | 1.11 | 1.35 |
| 48 | 64 | 3.23 | 4.69 | 1.61 | 2.54 |

## Whole solver runs (measured)

| M | T | iterations | total ms | us/iteration | SVD share | us/SVD | working set bytes | bytes/element |
|---|---|---|---|---|---|---|---|---|
| 8 | 12 | 79 | 0.48 | 6.1 | 0.68 | 4.17 | 7552 | 78.7 |
| 16 | 24 | 213 | 5.28 | 24.8 | 0.79 | 19.63 | 30464 | 79.3 |
| 24 | 32 | 500 | 26.02 | 52.0 | 0.82 | 42.62 | 61056 | 79.5 |
| 32 | 48 | 2664 | 329.25 | 123.6 | 0.85 | 104.91 | 122368 | 79.7 |
| 48 | 64 | 2476 | 712.82 | 287.9 | 0.87 | 250.26 | 244992 | 79.8 |

## Notes

- SVD times are measured wall-clock times of the exact decomposition the primal step calls (nalgebra SVD, both singular vectors).
- No partial or randomised SVD is used, so the full decomposition cost is always paid and always reported.
- The empirical exponent is fitted from the measured points against M*T*min(M,T); it describes this machine, it is not a complexity proof.
- The working set is the dense matrix footprint the solver allocates; peak process RSS is not attributed to the solver.
