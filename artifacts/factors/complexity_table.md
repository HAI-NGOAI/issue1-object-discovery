# Measured complexity of the common-factor step

Fitted SVD exponent against `M*T*min(M,T)`: **0.768** (1.0 = linear in the stated work unit).

## Full SVD per primal step (measured)

| M | T | calls | us/call | ns/element | seconds per M*T*min(M,T) |
|---|---|---|---|---|---|
| 8 | 12 | 20 | 4.95 | 51.54 | 6.443e-9 |
| 16 | 24 | 20 | 21.30 | 55.46 | 3.466e-9 |
| 24 | 32 | 20 | 49.26 | 64.14 | 2.673e-9 |
| 32 | 48 | 20 | 104.84 | 68.25 | 2.133e-9 |
| 48 | 64 | 20 | 291.58 | 94.92 | 1.977e-9 |

## Elementwise operators (measured, microseconds per call)

| M | T | gradients | objective (nuclear supplied) | D_t | group projection |
|---|---|---|---|---|---|
| 8 | 12 | 0.24 | 0.15 | 0.05 | 0.11 |
| 16 | 24 | 0.45 | 0.59 | 0.20 | 0.33 |
| 24 | 32 | 0.83 | 0.88 | 0.31 | 0.58 |
| 32 | 48 | 1.68 | 1.78 | 0.55 | 1.32 |
| 48 | 64 | 3.11 | 4.00 | 1.04 | 2.50 |

## Whole solver runs (measured)

| M | T | iterations | total ms | us/iteration | SVD share | us/SVD | working set bytes | bytes/element |
|---|---|---|---|---|---|---|---|---|
| 8 | 12 | 79 | 0.45 | 5.8 | 0.70 | 4.02 | 7552 | 78.7 |
| 16 | 24 | 213 | 5.11 | 24.0 | 0.80 | 19.07 | 30464 | 79.3 |
| 24 | 32 | 500 | 24.65 | 49.3 | 0.83 | 40.69 | 61056 | 79.5 |
| 32 | 48 | 2664 | 307.19 | 115.3 | 0.86 | 98.76 | 122368 | 79.7 |
| 48 | 64 | 2476 | 685.87 | 277.0 | 0.87 | 241.35 | 244992 | 79.8 |

## Notes

- SVD times are measured wall-clock times of the exact decomposition the primal step calls (nalgebra SVD, both singular vectors).
- No partial or randomised SVD is used, so the full decomposition cost is always paid and always reported.
- The empirical exponent is fitted from the measured points against M*T*min(M,T); it describes this machine, it is not a complexity proof.
- The working set is the dense matrix footprint the solver allocates; peak process RSS is not attributed to the solver.
