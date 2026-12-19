# Measured complexity of the common-factor step

Fitted SVD exponent against `M*T*min(M,T)`: **0.757** (1.0 = linear in the stated work unit).

## Full SVD per primal step (measured)

| M | T | calls | us/call | ns/element | seconds per M*T*min(M,T) |
|---|---|---|---|---|---|
| 8 | 12 | 20 | 4.83 | 50.36 | 6.295e-9 |
| 16 | 24 | 20 | 20.63 | 53.71 | 3.357e-9 |
| 24 | 32 | 20 | 48.14 | 62.69 | 2.612e-9 |
| 32 | 48 | 20 | 103.37 | 67.30 | 2.103e-9 |
| 48 | 64 | 20 | 262.33 | 85.39 | 1.779e-9 |

## Elementwise operators (measured, microseconds per call)

| M | T | gradients | objective (nuclear supplied) | D_t | group projection |
|---|---|---|---|---|---|
| 8 | 12 | 0.21 | 0.14 | 0.04 | 0.10 |
| 16 | 24 | 0.44 | 0.52 | 0.19 | 0.31 |
| 24 | 32 | 0.80 | 0.85 | 0.30 | 0.55 |
| 32 | 48 | 1.63 | 1.74 | 0.56 | 1.28 |
| 48 | 64 | 2.95 | 3.36 | 0.99 | 2.41 |

## Whole solver runs (measured)

| M | T | iterations | total ms | us/iteration | SVD share | us/SVD | working set bytes | bytes/element |
|---|---|---|---|---|---|---|---|---|
| 8 | 12 | 79 | 0.46 | 5.8 | 0.71 | 4.15 | 7552 | 78.7 |
| 16 | 24 | 213 | 4.87 | 22.9 | 0.80 | 18.23 | 30464 | 79.3 |
| 24 | 32 | 500 | 24.17 | 48.3 | 0.83 | 39.94 | 61056 | 79.5 |
| 32 | 48 | 2664 | 298.15 | 111.9 | 0.86 | 95.75 | 122368 | 79.7 |
| 48 | 64 | 2476 | 663.59 | 268.0 | 0.88 | 234.99 | 244992 | 79.8 |

## Notes

- SVD times are measured wall-clock times of the exact decomposition the primal step calls (nalgebra SVD, both singular vectors).
- No partial or randomised SVD is used, so the full decomposition cost is always paid and always reported.
- The empirical exponent is fitted from the measured points against M*T*min(M,T); it describes this machine, it is not a complexity proof.
- The working set is the dense matrix footprint the solver allocates; peak process RSS is not attributed to the solver.
