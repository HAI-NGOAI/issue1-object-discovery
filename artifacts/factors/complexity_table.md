# Measured complexity of the common-factor step

Fitted SVD exponent against `M*T*min(M,T)`: **0.768** (1.0 = linear in the stated work unit).

## Full SVD per primal step (measured)

| M | T | calls | us/call | ns/element | seconds per M*T*min(M,T) |
|---|---|---|---|---|---|
| 8 | 12 | 20 | 5.29 | 55.07 | 6.884e-9 |
| 16 | 24 | 20 | 22.70 | 59.12 | 3.695e-9 |
| 24 | 32 | 20 | 52.08 | 67.82 | 2.826e-9 |
| 32 | 48 | 20 | 112.93 | 73.52 | 2.298e-9 |
| 48 | 64 | 20 | 310.90 | 101.20 | 2.108e-9 |

## Elementwise operators (measured, microseconds per call)

| M | T | gradients | objective (nuclear supplied) | D_t | group projection |
|---|---|---|---|---|---|
| 8 | 12 | 0.26 | 0.19 | 0.06 | 0.11 |
| 16 | 24 | 0.50 | 0.82 | 0.24 | 0.33 |
| 24 | 32 | 0.88 | 1.20 | 0.44 | 0.60 |
| 32 | 48 | 1.78 | 2.39 | 0.84 | 1.40 |
| 48 | 64 | 3.21 | 4.78 | 1.64 | 2.60 |

## Whole solver runs (measured)

| M | T | iterations | total ms | us/iteration | SVD share | us/SVD | working set bytes | bytes/element |
|---|---|---|---|---|---|---|---|---|
| 8 | 12 | 79 | 0.51 | 6.5 | 0.67 | 4.38 | 7552 | 78.7 |
| 16 | 24 | 213 | 5.40 | 25.3 | 0.80 | 20.20 | 30464 | 79.3 |
| 24 | 32 | 500 | 26.25 | 52.5 | 0.82 | 43.11 | 61056 | 79.5 |
| 32 | 48 | 2664 | 327.45 | 122.9 | 0.85 | 104.73 | 122368 | 79.7 |
| 48 | 64 | 2476 | 717.57 | 289.8 | 0.87 | 253.43 | 244992 | 79.8 |

## Notes

- SVD times are measured wall-clock times of the exact decomposition the primal step calls (nalgebra SVD, both singular vectors).
- No partial or randomised SVD is used, so the full decomposition cost is always paid and always reported.
- The empirical exponent is fitted from the measured points against M*T*min(M,T); it describes this machine, it is not a complexity proof.
- The working set is the dense matrix footprint the solver allocates; peak process RSS is not attributed to the solver.
