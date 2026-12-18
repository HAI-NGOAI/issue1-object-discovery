# FACTOR_SOLVER_DECISION.md — common-factor separation (handoff §6)

Status: **implemented and measured; the decomposition is not identifiable on the
required synthetic families at the configured weights, and the module abstains
on every one of them.** That is a measured result, not a placeholder. The module
runs, is exercised by tests, and its failure is reported by its own diagnostics.

Module: `src/factors/` (model, objective, pdhg, baselines, diagnostics,
synthetic, complexity, bench). Nothing outside `src/factors/` was changed except
one line in `src/lib.rs` (`pub mod factors;`).

---

## 1. Objective, exactly as implemented (§6.2)

```
min_{L,F}  0.5 ||W ⊙ (E - L - F)||_F^2
          + lambda_* ||L||_*
          + lambda_g * sum_{g in G} ||(D_t F)_{g,:}||_F
          + (lambda_0 / 2) ||F||_F^2
```

* `E ∈ R^{M×T}`: rows are region tracks, columns are consecutive frames of one
  window. **One channel per row**: the normalized change energy of
  `motion::change_energy` (dimensionless, already divided by the track's own
  residual scale). No re-centring, no second channel. `W ∈ [0,1]^{M×T}` is the
  reliability mask: `0` for a frame where the track had no observation.
* `D_t` is the first temporal difference, `(D_t F)_{:,t} = F_{:,t+1} - F_{:,t}`.
  There is no learned `Φ`; the operator is fixed, as the handoff requires.
* `G` is a **disjoint partition** of the rows built from the proposal adjacency
  graph (`build_spatial_groups`: connected components over shared-boundary
  edges, chunked to `group_max_rows`, rows without a region become singletons).
  The solver refuses a group table that is not a partition or whose two views
  (`group_of_row`, `rows_of_group`) disagree.

## 2. Optimizer, exactly as implemented (§6.3)

Primal-dual forward-backward in the Condat–Vu form with
`f(L,F) = lambda_* ||L||_*`, `g(U) = lambda_g Σ_g ||U_{g,:}||_F`, `K(L,F) = D_t F`,
`h(L,F) = 0.5||W⊙(E−L−F)||² + (lambda_0/2)||F||²`:

```
grad_L h = W^2 ⊙ (L + F - E)
grad_F h = W^2 ⊙ (L + F - E) + lambda_0 F
K^* Y    = (0, D_t^T Y)

per iteration:
  L~ = L - tau * grad_L h                F~ = F - tau * (grad_F h + D_t^T Y)
  L' = SVT_{tau*lambda_*}(L~)            F' = F~
  Fbar = 2 F' - F
  Y' = prox_{sigma g*}(Y + sigma * D_t Fbar)      (groupwise Frobenius projection)
```

* `SVT_alpha(X) = U diag(max(s_i - alpha, 0)) V^T`, computed with the full SVD.
  The returned nuclear norm is read from the same singular values, so the
  objective needs no second decomposition per iteration.
* The dual proximal map is the groupwise projection
  `Y_{g,:} * min(1, lambda_g / ||Y_{g,:}||_F)`; a group whose norm is exactly
  zero is left unchanged, as specified.
* **Step-size condition is verified in code**, before the first iteration:
  `1/tau - 4 sigma >= L_h/2` with `L_h = 2 + lambda_0`. Defaults are the
  handoff's `tau = 1/L_h`, `sigma = L_h/16`, giving the margin
  `1/tau - 4 sigma - L_h/2 = L_h/4` (0.5025 at `lambda_0 = 0.01`). The margin is
  stored in every result; a configuration that violates the condition is refused
  (`SolverStatus::InvalidSetup`), never silently clipped.
* **Stopping rule**: relative objective change and both scaled fixed-point
  residuals (`r_p = (||ΔL||+||ΔF||)/tau`, `r_d = ||ΔY||/sigma`, each divided by
  the corresponding iterate norm floored at 1). Reaching `max_iterations` is
  reported as `solver_status = max_iterations` and forces
  `factor_status = unresolved`.

No other algorithm is used anywhere: no FISTA, no ADMM, no alternating
minimisation. The low-rank-plus-elementwise-sparse baseline runs the *same*
iteration with `K = I` and an elementwise `l1` ball, so the step-size argument is
shared.

## 3. Identifiability and honest failure behaviour (§6.5)

Measured diagnostics, each with a stated definition (module docs of
`factors::diagnostics`):

* `kappa` — smallest singular value of `P_{S^⊥} D_t` restricted to an
  orthonormal basis of the low-rank tangent space at `L`, with
  `S = supp(D_t F)`. This is `T_L ∩ T_F = {0}` made measurable in the innovation
  domain. `kappa = 0` means a unit-norm low-rank perturbation exists whose
  temporal innovation the local support explains completely.
* `support_incoherence` = `max(||P_col(L) F||_F/||F||_F,
  ||P_S(D_t L)||_F/||D_t L||_F)`.
* `parameter_sensitivity` — largest relative change of `F` under
  `(lambda_*, lambda_g) * (1 ± 0.10)`.
* alternatives — the solver is re-run over `alternative_scales` on
  `(lambda_*, lambda_g)` and each candidate is scored **under the primary
  parameters**, so "equally good" is comparable. A candidate within
  `alternative_objective_tolerance` of the primary objective whose `col(L)`
  differs by more than `alternative_subspace_difference` is preserved. When
  separation is weak, the near-null direction itself is preserved as an explicit
  swap (`L + εΔ, F − εΔ`: identical data fit, different penalties), and a
  residual-absorbed-into-`F` split is always available as a second explanation.

`factor_status = unresolved` when any of: `kappa < kappa_min`,
`support_incoherence > support_incoherence_max`, `parameter_sensitivity >
sensitivity_max`, an equally good alternative exists, the solver did not
converge, or a component is degenerate. An unresolved result carries several
explanations and never presents a single decomposition as the answer.

## 4. Measured results (this machine, release build)

**Suite: 18 synthetic families x 5 seeds = 90 cases. This is not a dev/val/final split and no
split applies: the families are generated, and every case runs all five methods.**

`artifacts/factors/` — 18 scenarios × 5 seeds = **90 cases**, every case run
through all five methods.

* **All 90 cases are `unresolved`.** The diagnostics abstain everywhere; there
  is no case in which the solver claims a single identifiable decomposition.
* Under the pass rule registered in `bench.rs` before the run: **30 pass / 60
  fail**.
  * `overlap` (exact, near, weak angle): 15/15 pass — the correct answer is
    "unresolved" and that is what came out.
  * `model_mismatch` (dense local effects): 5/5 pass — abstains.
  * `rank_misspecification`: 10/10 pass — abstains.
  * `noise`: 5/10 — abstains, but `faL` reaches 0.46 on the outlier family.
  * `separable`, `rank`, `temporal`, `group_support`, `missing`: 0/55 — the
    solver abstains where the suite expected a resolved decomposition.
* Why: `faF` (share of the true shared component's innovation that lands on the
  local support) is **1.000 in every case**. The fitted `F` spans the whole
  innovation grid, so the local component absorbs the shared change, `kappa` is
  0 by construction, and `L` is driven to rank 0 (`degenerate_components`).
* This is the model's preference, not a solver defect: on the `rank_1` case the
  solver's objective is **0.826**, while the ground-truth split `(L_true,
  F_true)` scores **1.539** under the same declared parameters. The solver
  optimises the declared objective; the objective prefers to put the shared
  structure into `F`.
* The penalty trade-off explains it. For a shared component of amplitude `A`
  with temporal frequency `ω` and a local step whose innovation is one column:
  * shared in `L`: `lambda_* · A√(MT)`; shared in `F`: `lambda_g · A√(MT)·ω/√2`;
  * step in `L`: `2 lambda_* A` (rank 1 over the supported rows); step in `F`:
    `2 lambda_g A`.
  `L` is preferred for the shared component only when `lambda_g > √2 lambda_*/ω`,
  and `F` is preferred for the step only when `lambda_g < lambda_*`. For
  `ω < √2` the two conditions cannot both hold, so **at least one absorption is
  unavoidable** at any parameter setting: the v1 objective cannot separate a
  smooth shared component from a compact local step. The measured suite shows
  the `F`-absorbing side of that impossibility.

Consequence, stated plainly: §6 is implemented to the letter and is honest, but
**the selected objective does not deliver separation on these families**. What
would be needed is a penalty that charges a *compact* local change for its
support in time as well as in space (for example a temporal-group total-variation
term on `F`, or a low-rank term restricted to a shared row set), which the
handoff's v1 objective does not include. That is a proposal for the next
milestone, not a change made here.

## 5. Baselines (§6.4)

**Same suite as §4: 18 families x 5 seeds, every case run through every method.**

| method | what it is | measured behaviour |
|---|---|---|
| measured nuisance regression | weighted LS of each row on an observed nuisance series; residual is `F` | data term exactly 0 on observed entries; `faL ≈ 1.0` — it removes the shared component *and* most of the local change when the two are collinear, which is why it is a control, not a competitor |
| low-rank only | proximal gradient on `L`, `F = 0`, same `lambda_*` and SVT | `faL = 1.0` everywhere (it absorbs the local change into `L`), 5–63 iterations |
| low-rank + elementwise sparse | the shared iteration with `K = I`, `lambda_1 = lambda_*` | 264–1159 iterations, `faL ≈ 1.0`, `faF = 1.0` |
| **selected PDHG (group-local)** | §6.2/§6.3 | abstains everywhere; `faF = 1.0` |
| no separation | `L = F = 0` | reconstruction error 1.0 by construction |

## 6. Complexity, measured (§6.6)

**Timings only, on this machine in a release build; no split, no seeds. These are not benchmark
results and carry no threshold.**

Full SVD per primal step (nalgebra, both singular vectors), measured wall clock:

| M×T | µs / SVD | ns / element | SVD share of iteration time |
|---|---|---|---|
| 8×12 | 9.8 | 102 | 0.67 |
| 16×24 | 39.8 | 104 | 0.77 |
| 24×32 | 94.9 | 124 | 0.81 |
| 32×48 | 210.5 | 137 | 0.83 |
| 48×64 | 533.1 | 174 | 0.85 |

* Whole solver runs: 10 µs/iteration at 8×12 (79 iterations) up to 571 µs at
  48×64 (2476 iterations); 0.8 ms to 1.4 s total.
* Fitted exponent of SVD time against `M·T·min(M,T)`: **0.76** (below 1 because
  fixed per-call overhead dominates the smallest sizes). This is a fitted
  description of these measurements, not a complexity proof.
* Dense working set: 7.5 KB at 8×12 to 245 KB at 48×64 (about 80 bytes per
  element: `L`, `F`, `F_prev`, `F_bar`, both gradients, `E`, `W`, plus the two
  innovation buffers). Peak process RSS is not attributed to the solver.
* No linear-time claim is made. The model `E = L + F + ε` has no runtime bound
  of its own; the measured SVD dominates every iteration.

## 7. Parameters

`FactorConfig` is a versioned, validated TOML section carried by this module
(the pipeline-wide `Config` is owned by another module). Every artifact records
its hash; `artifacts/factors/factors_config.toml` is the exact file used.

Selected on development data (the separable synthetic families) before the
suite was run: `lambda_* = 0.30`, `lambda_g = 0.14`, `lambda_0 = 0.01`. The
choice came from the amplitude/rank trade-off of §4: `lambda_*` must be large
enough that a rank-1 local step is not free in `L`, `lambda_g` large enough that
smooth shared structure is not free in `F`. The trade-off analysis in §4 shows
that no choice satisfies both, and the suite was then run unchanged. The pass
rule and the thresholds were fixed in `bench.rs` before the run and are printed
in the generated table.

## 8. What is not claimed

* Not that the decomposition is the physical decomposition.
* Not that individual latent coordinates are identified.
* Not that a shared factor is an object.
* Not that the solver is linear-time.
* Not that these synthetic families establish anything about real scenes.
* Not that the suite passes: 60 of 90 cases fail the registered rule, and §4
  says why.
