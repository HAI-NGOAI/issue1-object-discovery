# Measured complexity of the common-factor step

Fitted SVD exponent against `M*T*min(M,T)`: **0.755** (1.0 = linear in the stated work unit).

## Full SVD per primal step (measured)

| M | T | calls | us/call | ns/element | seconds per M*T*min(M,T) |
|---|---|---|---|---|---|
| 8 | 12 | 20 | 4.89 | 50.96 | 6.370e-9 |
| 16 | 24 | 20 | 20.86 | 54.32 | 3.395e-9 |
| 24 | 32 | 20 | 48.67 | 63.38 | 2.641e-9 |
| 32 | 48 | 20 | 102.48 | 66.72 | 2.085e-9 |
| 48 | 64 | 20 | 263.92 | 85.91 | 1.790e-9 |

## Elementwise operators (measured, microseconds per call)

| M | T | gradients | objective (nuclear supplied) | D_t | group projection |
|---|---|---|---|---|---|
| 8 | 12 | 0.22 | 0.14 | 0.04 | 0.10 |
| 16 | 24 | 0.44 | 0.52 | 0.20 | 0.31 |
| 24 | 32 | 0.81 | 0.86 | 0.31 | 0.56 |
| 32 | 48 | 2.32 | 1.72 | 0.54 | 1.28 |
| 48 | 64 | 2.94 | 3.35 | 0.99 | 2.41 |

## Whole solver runs (measured)

| M | T | iterations | total ms | us/iteration | SVD share | us/SVD | working set bytes | bytes/element |
|---|---|---|---|---|---|---|---|---|
| 8 | 12 | 79 | 0.44 | 5.6 | 0.70 | 3.94 | 7552 | 78.7 |
| 16 | 24 | 213 | 4.85 | 22.8 | 0.80 | 18.17 | 30464 | 79.3 |
| 24 | 32 | 500 | 24.15 | 48.3 | 0.83 | 39.84 | 61056 | 79.5 |
| 32 | 48 | 2664 | 305.77 | 114.8 | 0.86 | 98.39 | 122368 | 79.7 |
| 48 | 64 | 2476 | 685.06 | 276.7 | 0.87 | 242.00 | 244992 | 79.8 |

## Notes

- SVD times are measured wall-clock times of the exact decomposition the primal step calls (nalgebra SVD, both singular vectors).
- No partial or randomised SVD is used, so the full decomposition cost is always paid and always reported.
- The empirical exponent is fitted from the measured points against M*T*min(M,T); it describes this machine, it is not a complexity proof.
- The working set is the dense matrix footprint the solver allocates; peak process RSS is not attributed to the solver.
