
# Issue 1 — Master Closure Task File

**Repository:** `HAI-NGOAI/issue1-object-discovery`
**Pause commit:** `9e8faa7` (tree clean)
**H1 protocol frozen at:** `fb72307`
**Document version:** v2 (full mathematics)
**Purpose:** Everything an agent needs to close Issue 1. Self-contained. Read entire document before touching code.

---

## 0. Document metadata

| Field | Value |
|---|---|
| Target | Close all issues in `issue1-issue-register-199e9e6a.md` |
| Constraint level | Hard (see §1) |
| Critical path | Stage 0 → 2 → 3 → 4 → 5 → 8 → 9 |
| Parallel stages | 1, 3.3–3.4 (identity), 4 (build), 6.1, 7 |
| Owner decisions required | 9 (see §15) |
| Historical preservation | Mandatory (see §16) |

---

## 1. Hard constraints (never violate)

### 1.1 System constraints

- **Rust**, CPU-first. No GPU farm.
- **No pretrained models** — no DINO, SAM2, CLIP, or any other learned backbone.
- **No semantic labels**, no object-name databases.
- **No object-specific inference rules** (no "if it's a ball, do X").
- **No ground-truth leakage into inference** — ground truth read only inside `src/evaluation/`.
- **Abstention and uncertainty are first-class outputs** — never invent answers when evidence is insufficient.
- **No algorithm marriage** — any mechanism can be replaced if a designed test falsifies it.

### 1.2 Methodology rule (governs every capability)

> A capability is solved only when it passes a test **designed to distinguish it from alternative explanations**. Failure of a designed test means the mechanism failed, not that the metric was wrong. "The algorithm runs" is never proof of success.

### 1.3 Four meanings of "solution" (do not conflate)

| Level | Status | What it means |
|---|---|---|
| **Diagnosis** | Complete | We know why things fail |
| **Engineering fixes** | Solvable | Code/measurement defects with a known answer |
| **Candidate mechanism** | Unproven | Particle → Motion → Physical Clusters direction |
| **Research resolution** (Assembly, Factor) | Not found | Must be tested, not assumed |

### 1.4 Architectural direction (committed, not yet implemented)

```
Sensory Evidence (RGB, flow, ego-motion, boundaries, confidence, occlusion)
   ↓
Local Matter Elements / Particles
   ↓
Motion Hypotheses (models that may explain particles — not objects)
   ↓
Physical Units / Clusters (grouped particles forming a physical unit)
   ↓
Hierarchy and Physical Relations (part-whole, contact, occlusion, shared motion, factors)
   ↓
Belief and Uncertainty (competing hypotheses, confidence, continuous identity, unresolved)
```

**Key principle:** discover physical units from local parts with continuous motion history; then use motion models to confirm or deny relations between parts — not the reverse. Motion layers are *intermediate evidence*, never the definition of an object.

---

## 2. Issue register summary (all IDs)

### 2.1 Capability verdicts (A)

| ID | Capability | Verdict |
|---|---|---|
| A-1 | Temporal tracking | NO-GO (count wrong — see §6.1) |
| A-2 | Occlusion identity | NO-GO (n=1 event) |
| A-3 | Physical-unit discovery | NO-GO (11 of 12 cells could not test it) |
| A-4 | Hierarchical organisation | Unmeasured |
| A-5 | Shared-factor recovery | NO-GO (rejects true positive) |
| A-6 | Overall Issue 1 | NO-GO |

### 2.2 System defects (B)

B-1 to B-43. Stale rows flagged in §6.6. Live defects addressed in:
- B-22 → §11.1 (assembly)
- B-23 → §11.2 (boundary coverage)
- B-24 → §11.3 (boundary statistic)
- B-25 → §11.4 (selection objective)
- B-26 → §8.3 (dormancy)
- B-27 → §8.4 (drift ambiguity set)
- B-28 → §12.3 (delay regularization)
- B-29 → §12.1 (ground-truth control)
- B-30 → §12.4 (withholding flag)
- B-32 → §9.3 (S5)
- B-33 → §13.1 (hierarchy metric)
- B-37 → §14.3 (tolerance convention)
- B-40 residual → §14.2
- B-41 → §11.1
- B-42 → §12.2
- B-43 → §9.4 (replication)

### 2.3 H1 findings (C)

C-1 to C-16e. All addressed in §5 (Stage 0), §7 (Stage 2), §8 (Stage 3).

### 2.4 Benchmark faults (D)

D-1 to D-8. Addressed in §9 (Stage 4) and §15 (decisions).

### 2.5 Measurement faults (E)

E-1 to E-14. Addressed in §6 (Stage 1) and §7 (Stage 2).

### 2.6 Documentation contradictions (F)

F-1 to F-7. Addressed in §6.5.

---

## 3. Critical path and parallelization

```
                     ┌─→ Stage 1 (docs, parallel, no claim changes)
                     │
Stage 0 ──→ Stage 2 ─┼─→ Stage 3 ──→ Stage 4 ──→ Stage 5 ──→ Stage 8 ──→ Stage 9
                     │   (identity │  (benchmark)  (assembly)   (integrate)  (accept)
                     │    parallel)│       │
                     │            │       └──→ Stage 5 gates
                     └─→ Stage 6.1 (B-29 control) ──→ Stage 6 (factor)
                     │
                     └─→ Stage 7 (hierarchy + calibration)
```

**Do not skip Stage 0.** Every H1 number depends on it.
**Do not start Stage 5 before Stage 4.** Otherwise re-running on scenes that cannot test it.
**Do not start Stage 6 before B-29.** Otherwise the factor verdict cannot be attributed.
**Do not integrate (Stage 8) before Stage 5 validation.**

---

# STAGE 0 — EM mathematical corrections

**Goal:** make the mixture model statistically coherent. After Stage 0, H1 numbers mean something for the first time.

**Prerequisites:** none.
**Parallel with:** Stage 1.
**Issues:** C-1, C-2, C-3(a), E-5.

---

## 0.1 C-1: Mixture likelihood coherence

### 0.1.1 The defect

The current code in `em.rs` computes:

```
ll += max + Σ_k ln exp(a_k - max)
```

where `a_k = log p(y | θ_k)` and `max = max_k a_k`.

This gives `ℓ = log Σ_k exp(a_k)` with **no** normalization. For M identical components (`a_k = a` for all k):

```
ℓ = a + ln M
```

Each added component that duplicates an existing one adds `ln M` per group. With 4800 observation groups, `ln 2 ≈ 0.693` times 4800 ≈ 3327 in likelihood for a duplicate. The BIC penalty for one extra mode is `7 · ln(300) ≈ 40`. **A duplicate mode costs 40 and buys 3327.** Every mode-count conclusion in H1 is an artifact.

### 0.1.2 Choose exactly one formulation

**Option A — Fixed uniform mixture weights**

```
α_k = 1/M  for all k = 1..M
```

Group likelihood:

```
ℓ_g = log [ (1/M) Σ_{k=1}^{M} exp(ℓ_gk) ]
     = logsumexp_k(ℓ_gk) - ln M
```

Parameters in BIC:

```
p_M = 7M     (verify 7 is actual parameter count for the implemented affine+deformation family)
```

Mixture weights are **not** counted in BIC (they are not free parameters).

**Option B — Learned mixture weights**

```
ℓ_g = logsumexp_k(log α_k + ℓ_gk)
```

EM updates:

```
E-step:  q_gk = softmax_k(log α_k + ℓ_gk)
M-step:  α_k = (1/G) Σ_g q_gk
```

Do **not** subtract `ln M` in Option B (the `log α_k` term already encodes the weighting).

Parameters in BIC:

```
p_M = 7M + (M-1)    (M-1 independent mixture weights)
```

**BIC formula (both options):**

```
BIC = -2·ℓ + p_M · ln N_eff
```

**Document:**
- `N_eff` calculation (see §7.3 for spatial correlation length `N_x`).
- Known limitations of ordinary BIC for mixture models:
  - Regularity conditions can fail at the parameter-space boundary (components at the edge of the support).
  - BIC may under-fit misspecified components.
  - BIC assumes i.i.d. observations — spatial correlation inflates apparent sample size (use `N_eff`, not `N`).

### 0.1.3 Formal proof: identical components gain nothing

**For a properly normalized mixture:**

If `θ_k = θ` for all `k`, and `α_k = 1/M`:

```
p(y_g | Θ) = Σ_k (1/M) p(y_g | θ)
           = (1/M) · M · p(y_g | θ)
           = p(y_g | θ)
```

The mixture likelihood equals the single-component likelihood **exactly**. No bonus.

**Contrast with the current code:**

Current code computes `ℓ = log Σ_k p(y_g | θ)` with no `(1/M)` factor:

```
ℓ_buggy = log (M · p(y_g | θ)) = log p(y_g | θ) + ln M
```

The `ln M` bonus is the missing normalization term.

### 0.1.4 Tests (mandatory)

**Test T0-1 — No duplicate bonus:**

```rust
#[test]
fn identical_components_no_free_bonus() {
    // Construct dataset where all observations are identical.
    // Fit with M=1 and M=2 (identical components).
    // Assert: ll(M=2) <= ll(M=1) + numerical_tolerance (1e-6).
    // Before the fix: ll(M=2) ≈ ll(M=1) + N_groups · ln 2.
}
```

**Test T0-2 — Normalized mixture equals single-component when components identical:**

```rust
#[test]
fn identical_mixture_equals_single() {
    // Construct a mixture where θ_1 = θ_2 = θ_3 = θ.
    // Assert: |ll_mixture - ll_single| < 1e-6.
}
```

**Test T0-3 — BIC penalizes redundant parameters:**

```rust
#[test]
fn bic_penalizes_redundant_parameters() {
    // For identical components (same ll), BIC(M=2) > BIC(M=1).
    // Because p_M increases by 7 (Option A) or 8 (Option B).
}
```

**Test T0-4 — Held-out predictive performance unchanged by duplication:**

```rust
#[test]
fn held_out_ll_not_improved_by_duplication() {
    // Train M=1 and M=2 (identical init) on train split.
    // Evaluate held-out ll.
    // Assert: held_out_ll(M=2) ≈ held_out_ll(M=1) within tolerance.
    // A duplicate component adds no predictive information.
}
```

**Do NOT assert** that unpenalized likelihood of identical components must be strictly lower. For a correctly normalized mixture, they can be equal. **Test the selection criterion (BIC), not the raw likelihood.**

### 0.1.5 Acceptance

- All four tests pass.
- `ll(M=2) ≈ ll(M=1)` within `1e-6` for identical components.
- `BIC(M=2) > BIC(M=1)` for identical components.
- Held-out predictive performance unchanged under duplication.

---

## 0.2 C-3(a): Group bookkeeping

### 0.2.1 The defect (three parts)

**Defect 1 — wrong group count:**

```rust
let n_groups = groups.len();   // = n_obs, not n_distinct_groups
```

`groups` has one entry per observation. With `n_obs` observations and `G` distinct groups (where `G < n_obs`), `n_groups` should be `G`, not `n_obs`.

**Defect 2 — unused rows contribute free `ln M`:**

`q` is allocated as `n_obs × M` (not `G × M`). Log-likelihood is summed over `n_obs` rows. Every unused row contributes `ln M` to `ll`. This is the second free bonus.

**Defect 3 — M-step uses wrong index:**

```rust
q[i][k]   // wrong — uses observation index i
```

Should be:

```rust
q[groups[i]][k]   // right — uses group index
```

Every observation that is not the first of its group gets stale uniform responsibility.

### 0.2.2 The fix — explicit group mapping

**Step 1 — Build dense group mapping:**

```rust
use std::collections::BTreeMap;

let unique_groups: BTreeSet<usize> = groups.iter().copied().collect();
let group_map: BTreeMap<usize, usize> = unique_groups
    .iter()
    .enumerate()
    .map(|(dense_idx, &orig_id)| (orig_id, dense_idx))
    .collect();

let n_groups = unique_groups.len();
let dense_groups: Vec<usize> = groups.iter().map(|&g| group_map[&g]).collect();
```

**Do not assume group IDs are contiguous.** Example: `groups = [10, 10, 20]` has 2 distinct groups (`10` and `20`), but `q[groups[i]]` would try to index rows 10 and 20 — must remap to 0 and 1.

**Step 2 — Validate before use:**

```rust
assert_eq!(n_groups, unique_groups.len());
assert!(dense_groups.iter().all(|&g| g < n_groups));
assert_eq!(q.len(), n_groups);   // not n_obs
```

**Step 3 — Group likelihood:**

For a group `g` with observations `{i : dense_groups[i] == g}`:

```
s_gk = log α_k + Σ_{i: g_i = g} log p(y_i | θ_k)      (Option B)
     = Σ_{i: g_i = g} log p(y_i | θ_k)                (Option A, then subtract ln M)

q_gk = softmax_k(s_gk)  =  exp(s_gk) / Σ_j exp(s_gj)

ℓ = Σ_{g=1}^{G} logsumexp_k(s_gk)     (Option B)
  = Σ_{g=1}^{G} [logsumexp_k(s_gk) - ln M]   (Option A)
```

**Step 4 — M-step:**

```rust
for i in 0..n_obs {
    let g = dense_groups[i];
    let weight = q[g][k];   // CORRECT: group responsibility
    // accumulate weighted observation into θ_k
}
```

### 0.2.3 Alternative semantics

**If the existing semantics require independent per-observation assignments** (not shared latent motion identity within a group), do **not** impose a shared trajectory label. Implement the correct statistical model for that case rather than forcing the group formulation.

The two semantics are:

| Semantics | Model |
|---|---|
| **Shared label per group** | All observations in a group share a motion mode. `s_gk = log α_k + Σ_{i∈g} log p(y_i \| θ_k)`. `q` has `G` rows. |
| **Independent per observation** | Each observation independently assigned. `s_ik = log α_k + log p(y_i \| θ_k)`. `q` has `n_obs` rows. |

**Document which one you implement.** Do not mix them.

### 0.2.4 Tests (mandatory)

**Test T0-5 — Non-contiguous group IDs:**

```rust
#[test]
fn non_contiguous_group_ids_handled() {
    let groups = vec![10, 10, 20, 20, 20, 30];
    let (n_groups, dense) = build_group_mapping(&groups);
    assert_eq!(n_groups, 3);
    assert_eq!(dense, vec![0, 0, 1, 1, 1, 2]);
}
```

**Test T0-6 — Repeated observations within group:**

```rust
#[test]
fn repeated_observations_in_group_share_responsibility() {
    // groups = [0, 0, 1, 1], modes = 2
    // Assert: q[0][k] is the same for observations 0 and 1
    // Assert: q[1][k] is the same for observations 2 and 3
}
```

**Test T0-7 — Group count is distinct groups, not observations:**

```rust
#[test]
fn n_groups_is_distinct_count() {
    let groups = vec![0, 0, 0, 1, 1];
    assert_eq!(distinct_group_count(&groups), 2);
    assert_ne!(distinct_group_count(&groups), groups.len());
}
```

**Test T0-8 — Total likelihood sums over distinct groups only:**

```rust
#[test]
fn ll_sums_over_distinct_groups_only() {
    // With 5 observations in 2 groups, ll should equal
    // ll(group 0) + ll(group 1), not
    // ll(obs 0) + ll(obs 1) + ... + ll(obs 4).
}
```

**Test T0-9 — Deterministic mapping:**

```rust
#[test]
fn group_mapping_deterministic() {
    let groups = vec![10, 10, 20, 20];
    let m1 = build_group_mapping(&groups);
    let m2 = build_group_mapping(&groups);
    assert_eq!(m1, m2);
}
```

### 0.2.5 Acceptance

- All five tests pass.
- `n_groups` equals distinct group count, not observation count.
- Total likelihood sums over distinct groups only.
- M-step uses group responsibility for every observation.
- Deterministic mapping.

---

## 0.3 C-2: Initialization

### 0.3.1 The defect

Current sort key:

```rust
points[a].flow[0].hypot(a as f64).powi(2) + points[a].flow[1].powi(2)
```

This is `flow_u² + a² + flow_v²` where `a` is the array index. The index dominates (indices run to ~4800, flow to ~2). The "seeds at flow quantiles" are actually at raster order.

### 0.3.2 The fix — correct sort key

```rust
points[a].flow[0].powi(2) + points[a].flow[1].powi(2)
```

This is `||flow||² = u² + v²`.

### 0.3.3 Do NOT claim magnitude quantiles establish good initialization

`||(1, 0)|| = ||(-1, 0)||` but opposite directions. Magnitude-based seeding cannot distinguish these.

### 0.3.4 Direction-aware initialization (if magnitude-only fails)

**Option 1 — 2D flow space k-means++:**

```rust
fn init_kmeans_plus_plus(flows: &[Vec2], k: usize) -> Vec<Vec2> {
    // 1. First center: uniform random from flows
    // 2. For each subsequent center:
    //    - For each flow, compute squared distance to nearest existing center
    //    - Sample with probability proportional to that distance²
    // 3. Return centers
}
```

This handles:
- `(1, 0)` vs `(-1, 0)` → distinct distances
- Two clusters with similar magnitudes but different directions → distinct

**Do not use scene identities, ground-truth masks, or object labels during initialization.**

### 0.3.5 Tests (mandatory)

**Test T0-10 — Flow-magnitude quantiles:**

```rust
#[test]
fn seeds_at_flow_quantiles() {
    // Synthetic flows with ||f|| uniform in [0, 1], n = 1000.
    // modes = 4.
    // Assert each seed's ||f|| within ±0.1 of quantile
    // (2k+1)/(2·4) = 0.125, 0.375, 0.625, 0.875.
}
```

**Test T0-11 — Opposite directions with equal magnitude:**

```rust
#[test]
fn opposite_directions_equal_magnitude() {
    // Flows: [(1, 0), (-1, 0), (0, 1), (0, -1)]
    // modes = 2 (or 4).
    // Assert: (1, 0) and (-1, 0) do NOT get the same seed.
    // Assert: (0, 1) and (0, -1) do NOT get the same seed.
}
```

**Test T0-12 — Similar magnitudes, distinct directions:**

```rust
#[test]
fn similar_magnitude_distinct_direction() {
    // Flows: [(1, 0), (0.9, 0.4), (0, 1), (-0.4, 0.9)]
    // modes = 2 (or 4).
    // Assert: distinct seeds assigned to distinct directions.
}
```

**Test T0-13 — Input permutation invariance:**

```rust
#[test]
fn input_permutation_invariant() {
    // Given flows in order A vs permuted order B.
    // Assert: seed set is the same up to documented tie-breaking.
    // Do not require exact same order.
}
```

**Test T0-14 — Non-finite observations:**

```rust
#[test]
fn non_finite_observations_handled() {
    // Flows include (NaN, 1.0), (1.0, NaN), (inf, 0).
    // Assert: initialization does not panic.
    // Assert: non-finite observations are filtered before seeding.
}
```

### 0.3.6 Acceptance

- Sort key is `u² + v²` (not `u² + a² + v²`).
- All five tests pass.
- If magnitude-only fails directional cases, k-means++ on 2D flow space is used.
- No scene identities, no ground-truth masks, no object labels in initialization.

---

## 0.4 E-5: Mode-count reporting

### 0.4.1 The defect

`mode_count` = number of distinct non-negative labels = M (the declared number of components). A duplicate mode is invisible.

### 0.4.2 The fix — three separate counts

```rust
#[derive(Debug, Clone)]
pub struct ModeCounts {
    pub modes_declared: usize,              // M — requested components
    pub modes_effective: usize,             // components with support weight > threshold
    pub modes_predictively_distinct: usize, // distinguishable predictions
    pub parameter_distance_diagnostic: usize, // diagnostic only
}
```

**Definitions:**

| Field | Definition | Formula |
|---|---|---|
| `modes_declared` | Number of fitted components | M |
| `modes_effective` | Components with actual support | `#{k : support(k) > τ_support}` |
| `modes_predictively_distinct` | Motion patterns with measurably different predictions | see below |
| `parameter_distance_diagnostic` | Components with parameter distance > τ_param | diagnostic only |

**For `modes_predictively_distinct`:**

```rust
fn count_predictively_distinct(modes: &[Affine], grid: &[Vec2], tau: f64) -> usize {
    let mut clusters = Vec::new();
    for mode in modes {
        if !clusters.iter().any(|c| predictively_close(mode, c, grid, tau)) {
            clusters.push(mode);
        }
    }
    clusters.len()
}

fn predictively_close(m1: &Affine, m2: &Affine, grid: &[Vec2], tau: f64) -> bool {
    // Evaluate both modes on a fixed common grid.
    // Compute discrepancy weighted by uncertainty covariance.
    for x in grid {
        let d = (m1.apply(x) - m2.apply(x)).norm();
        if d > tau { return false; }
    }
    true
}
```

**Important:** parameter-distance tolerance (`τ_param = 1e-2`) may exist as a **diagnostic only**. It must **never** alter the selected model or merge supports.

### 0.4.3 Tests (mandatory)

**Test T0-15 — Duplicate modes counted as one distinct:**

```rust
#[test]
fn duplicate_modes_counted_as_one() {
    // Two modes with identical affine and cov.
    // Assert: modes_declared == 2, modes_predictively_distinct == 1.
}
```

**Test T0-16 — Genuine two-mode scene reports two distinct:**

```rust
#[test]
fn genuine_two_mode_scene() {
    // Synthetic two-motion scene, oracle flow.
    // Assert: modes_declared == 2, modes_predictively_distinct == 2.
}
```

**Test T0-17 — Diagnostic never alters model:**

```rust
#[test]
fn diagnostic_does_not_alter_model() {
    // With parameter_distance_diagnostic < modes_declared,
    // selected model is unchanged.
}
```

### 0.4.4 Acceptance

- Three counts reported separately.
- Diagnostic exists but does not alter selected model or merge supports.
- Both tests pass.

---

## 0.5 Oracle convention (mandatory before H1-A evaluation)

### 0.5.1 The two conventions

**Convention A — Background in inference sample:**

If background pixels are in the motion-mode sample set:
- H1-A oracle expected reference is **M = 2** (moving body + static background as separate observable motion processes).

**Convention B — Foreground-only inference:**

If inference uses foreground-only points:
- H1-A oracle expected reference is **M = 1** (moving body only).
- Document that background is excluded.

### 0.5.2 The rule

**Do not use an undefined "M = 1 or 2" acceptance rule.** Declare the convention before evaluating H1-A.

### 0.5.3 Test

```rust
#[test]
fn oracle_convention_documented() {
    // Assert: convention A or B is documented in config/README.
    // Assert: oracle H1-A expected M matches the convention.
}
```

---

## 0.6 Stage 0 verification (dev seed 11 only)

### 0.6.1 Run set (dev seed 11)

- **H1-A estimated** — moving body + estimated flow
- **H1-A oracle** — moving body + oracle flow
- **H1-B1** — two separated objects with shared motion
- **H1-C** — articulated body
- **H1-D1** — parallax with camera motion

### 0.6.2 Oracle regression test (the canary)

If oracle flips from 2 to 1: **STOP.** Diagnose:
- Covariance (check `cov` vs measured residual spread)
- Effective sample size `N_eff`
- Selection criterion (BIC vs held-out likelihood)
- Mode initialization (check seeds vs flow quantiles)

**Do not revert mathematically correct normalization to recover a desired number.**

### 0.6.3 H1-B1 regression diagnostics

H1-B1 false-merge measurements are **regression diagnostics**, not assumed outcomes. Report:
- `modes_declared`, `modes_effective`, `modes_predictively_distinct`
- False-merge rate
- Pair F1

### 0.6.4 Covariance requirement

**Do not require covariance to exceed an arbitrary numeric threshold.** Require:
- Positive-definite covariance (`cov` has eigenvalues > 0).
- Report its relation to measured residual spread (see §7.1).

### 0.6.5 Deliverables

- Exact diff (commit hash).
- All new tests passing.
- Command output (dev seed 11).
- Fitted parameter tables.
- Likelihood decomposition (per group, per component).
- BIC decomposition.
- Updated development-only diagnostics.
- Oracle convention documentation.

**Stage 0 is complete only when implementation's probability model, group indexing, initialization, and mode metrics are independently verified.** A favorable mode count alone is not proof of success.

---

## 0.7 Expected numbers on H1-A (before vs after)

| M | BIC before | BIC after (Option A expected) |
|---|---|---|
| 1 | 1633.75 | 1633.75 |
| 2 | −4787.84 | ≈ +1911 (6654 recovered from `ln 2`, +45.6 weight penalty) |
| 3 | −8527.66 | ≈ +2109 |
| 4 | −11169.51 | ≈ +2275 |
| **Selected** | **4** | **1 or 2** |

On **oracle flow**, the two modes are genuinely different (object vs background; 96% dominant support). Oracle must **not** regress.

---

# STAGE 1 — Measurement and documentation integrity

**Goal:** every verdict computed from artifacts, every table labeled with split and seeds, all contradictions resolved.

**Parallel with:** Stage 0.
**Issues:** A-1, D-4, E-3, E-4, E-6, E-7, E-8, E-13, E-14, F-1 to F-7, stale rows.

---

## 1.1 A-1 / E-13: Correct the tracking count

### 1.1.1 The correct number

Final split, implemented grouping vs merge-everything pair F1:

| Scene | impl (shared / differential) | merge-everything (shared / differential) |
|---|---|---|
| S1 | 0.459 / 0.381 | 0.632 / 0.667 |
| S2 | 0.544 / 0.628 | 0.819 / 0.871 |
| S3 | 0.297 / 0.340 | 0.647 / 0.654 |
| S4 | 0.798 / **0.901** | 0.808 / **0.758** |
| S5 | 0.453 / 0.401 | 1.000 / 1.000 |
| S6 | 0.263 / 0.373 | 0.472 / 0.538 |

**Correct count: 1 of 6** (S4 differential: 0.901 vs 0.758), not 0 of 6.

### 1.1.2 The fix

```rust
#[test]
fn tracking_count_from_artifact() {
    let artifact = load_benchmark("artifacts/final/benchmark.json");
    let count = count_beating_merge_everything(&artifact);
    assert_eq!(count, 1);
    // Derive verdict string from this count, not from typed text.
}

fn derive_verdict(count: usize, threshold: usize) -> Verdict {
    if count >= threshold { Verdict::GO } else { Verdict::NoGo }
}
```

**Compute the verdict from the artifact, never type it in prose.**

---

## 1.2 D-4: Span table for all six scenes

Currently asserted for S1 only. Produce full table:

```rust
#[test]
fn span_table_all_scenes() {
    for scene in [S1, S2, S3, S4, S5, S6] {
        for condition in [Shared, Differential] {
            let span = load_artifact(&format!("artifacts/{}/span_{}_{}.json", ...));
            // Report: trajectory count, mean span, gaps
        }
    }
}
```

---

## 1.3 E-3: Correct the pair-F1 explanation

### 1.3.1 The defect

`docs/KNOWN_LIMITATIONS.md` and `src/evaluation/grouping.rs` header comment both say pair F1 is dominated by background pairs. The code excludes background pairs:

```rust
if li == 0 || lj == 0 { continue; }
```

Background pairs are **not** in the number. The inflation comes from **label imbalance between objects** (one object vs one object: cross-object pairs dominate).

### 1.3.2 The fix

Correct both documents:

> Pair F1 is **not** dominated by background pairs (background pairs are excluded in `score_partition`). The inflation comes from **label imbalance between objects**: with two objects of sizes `s_1`, `s_2`, same-object pairs = `s_1(s_1-1)/2 + s_2(s_2-1)/2`, cross-object pairs = `s_1 · s_2`. Merge-everything scores `2·same / (2·same + cross)`, which depends only on the size ratio.

---

## 1.4 E-14 / F-4: Label every table

Every table in every document carries its split and seed set. Format:

```
| Scene | Value | Split: final | Seeds: 207–261 | Condition: shared |
```

`REPAIR_STATUS.md` gives S4 shared 0.684 / differential 0.447 vs final split 0.452 / 0.757. Label explicitly, or delete if superseded.

---

## 1.5 F-1 to F-7: Documentation contradictions

| ID | Contradiction | Resolution |
|---|---|---|
| **F-1** | `DATA_PROTOCOL.md` says only S1 rendered | Rewrite against post-repair tree (all six scenarios, three splits, `configs/split_{dev,val,final}.toml` present) |
| **F-2** | `PARAMETER_CALIBRATION.md` says nothing calibrated | State which of steps 1–6 done: step 5 done (thresholds registered before final), steps 1–4 not (pilot set, ranges, sensitivity, frozen val config) |
| **F-3** | `REQUIREMENTS_TRACEABILITY.md` row 14.1 S4 says "pass" | Rewrite against reappearance scorer (NO-GO, `docs/VERDICTS.md`) |
| **F-4** | `REPAIR_STATUS.md` ARI numbers | Label with split, or delete |
| **F-5** | Traceability row 4 says no relations/hierarchy in snapshot | Rewrite against current struct (`snapshot.rs:219, 222, 228`; `runner.rs:841`) |
| **F-6** | "Discovery does not beat baseline on S3" | Correct to "beats on S3 and S4 differential, not other four" |
| **F-7** | Hierarchy three statuses; test counts; formatting; baselines | One canonical status per capability; label pre/post-repair counts |

---

## 1.6 Stale rows in B.1

Rewrite every row marked "stale" against the current tree:

| Row | Stale because | Actual state |
|---|---|---|
| B-2 | "No S2 scenario exists" | S2 exists (`configs/default.toml` `[scenario_s2]`) |
| B-3 | "No S3 scenario" | S3 exists |
| B-9 | "No factor solver exists" | Solver exists (`src/factors/`, PDHG, wired `runner.rs:833, 841`) |
| B-14 | "No beam search exists" | `hierarchy::beam_greedy_search` exists |
| B-15 | "No SVD in pipeline" | Full SVD per primal step, 9.8 µs–533 µs |
| B-16 | "No final test set exists" | Final split exists, executed once; parameters still uncalibrated |

Also correct: B-1 (platform merge), B-4 (illumination), B-8 (superpixel boundaries), B-12 (ambiguity), B-13 (non-local caps).

---

## 1.7 E-4 / E-6 / E-7 / E-8

| ID | Fix |
|---|---|
| **E-4** | Report both `track ARI` (over ~150 tracks) and `pixel ARI` (over pixels); name them explicitly; never compare |
| **E-6** | `object_modes` per object, not first only |
| **E-7** | `pixel_purity` against foreground labels only (or report both) |
| **E-8** | Keep DAVIS precision caveat attached whenever 1.000 is quoted |

---

# STAGE 2 — Observation model and uncertainty

**Goal:** honest observation sigma; calibrated variance in every assignment; covariance floor tied to measured noise.

**Prerequisites:** Stage 0.
**Issues:** C-11, C-8, C-16a, C-16b, C-3(b), C-4.
**Owner decision needed:** C-11 is a model change (see §15).

---

## 2.1 C-11: Calibrated sigma

### 2.1.1 The defect

Lucas-Kanade forward-backward error:

```
fb_error(x) = ||v_forward(x) - (-v_backward(x + v_forward(x)))||
```

This measures tracking consistency, not bias. Inside a textured rigid body, tracking is consistent but flow is biased (aperture problem).

### 2.1.2 The diagnostic (Q3)

From `Q3_FLOW_UNCERTAINTY_DIAGNOSTIC.md`:

```
r(x) = ||v_hat(x) - v_true(x)|| / σ(x)
```

| Region | median r | Interpretation |
|---|---|---|
| Interior (object) | 2.77 | σ is ~2.8× too small |
| Boundary | 1.22 | σ is close to correct |
| Background | 0.74 | σ is slightly too large |

Residual autocorrelation inside body:

| Offset (px) | Autocorrelation |
|---|---|
| 1 | 0.64 |
| 2 | 0.44 |
| 3 | 0.28 |
| 4 | 0.16 |
| 5 | 0.08 |
| 6 | 0.04 |
| 7 | 0.02 |
| 8 | −0.01 |

`N_x = 3 px` (first offset below 1/e).

Variance ratio (object/background):
- Reported σ²: 0.14
- True residual variance: 0.71

Calibrating σ to the object's own residual std (1.64 px) brings median r to 1.01.

### 2.1.3 The fix — directional uncertainty

**Do not use a single scalar multiplier (2.8×).** Model directional uncertainty per point:

```
Σ_flow(x, t) = [σ_u²(x,t),         ρ(x,t)·σ_u(x,t)·σ_v(x,t)]
               [ρ(x,t)·σ_u·σ_v,    σ_v²(x,t)             ]
```

where:
- `σ_u(x,t)`, `σ_v(x,t)` are per-axis variances
- `ρ(x,t) ∈ [-1, 1]` is the correlation coefficient

**Spatial/temporal correlation:**

```
R(δ) = E[residual(x) · residual(x + δ)] / E[residual(x)²]
N_x = min { δ : R(δ) < 1/e }
```

`N_x` is the correlation length (measured ~3 px in H1-A).

**Effective sample size:**

```
N_eff = N / N_x
```

**Recalibration:**

The σ multiplier is derived from residual spread measured **within a coherent region** (not forward-backward error). The diagnostic value (2.8× in H1-A) is a specific finding on existing data, **not a universal constant**.

**Do not use ground-truth masks to set uncertainty during inference.** Ground truth may be used only to evaluate calibration in experiments. The actual model uses RGB-available evidence:
- Temporal consistency (multiple frame error)
- Local estimator properties (aperture problem indicators)
- Model residuals

### 2.1.4 Tests

```rust
#[test]
fn sigma_calibrated_within_coherent_region() {
    // Compute r(x) = ||v_hat - v_true|| / σ(x) inside a coherent region.
    // Assert: median(r) ∈ [0.9, 1.1] after recalibration.
    // Before: median(r) ≈ 2.77.
}

#[test]
fn sigma_directional_not_isotropic() {
    // On an edge with vertical orientation:
    // Assert: σ_u (along edge) > σ_v (across edge).
    // The aperture problem is axis-dependent.
}

#[test]
fn n_x_measured_and_used() {
    // Assert: N_x = 3 px (or documented value) used in N_eff.
    // Assert: N_eff = N / N_x.
}

#[test]
fn no_ground_truth_in_inference() {
    // Assert: Σ_flow derived without access to ground-truth masks.
    // Only RGB-derived evidence used.
}
```

### 2.1.5 Acceptance

- σ calibrated such that median `r` ∈ [0.9, 1.1] inside coherent regions.
- Directional uncertainty modeled (not isotropic).
- `N_x` measured and used in `N_eff`.
- No ground-truth masks used in inference.

---

## 2.2 C-8 / C-16b: Carry variance into `build_components`

### 2.2.1 The defect

`build_components` sets every pixel `variance: sigma0²` (0.25) and compares against `var = variance + covariance_floor` (0.5), discarding flow confidence entirely. The uncertainty work only reaches EM fit weights, not the assignment.

### 2.2.2 The fix

```rust
// BEFORE
let obs = Observation {
    flow: flow[i],
    variance: cfg.sigma0_px * cfg.sigma0_px,  // constant 0.25
    ...
};

// AFTER
let obs = Observation {
    flow: flow[i],
    variance: calibrated_variance(flow[i], &sigma_flow, &correlation),
    ...
};
```

Where `calibrated_variance` derives from `Σ_flow(x, t)` (the directional uncertainty matrix).

**Re-measure every coverage number in H1.**

### 2.2.3 Tests

```rust
#[test]
fn build_components_uses_calibrated_variance() {
    // Assert: variance field is not constant 0.25.
    // Assert: high-uncertainty pixels have higher variance.
}

#[test]
fn coverage_recomputed_after_fix() {
    // Assert: coverage numbers reflect calibrated variance.
    // Before: coverage was based on uniform 0.5 threshold.
}
```

---

## 2.3 C-16a: Trajectory observation variance

### 2.3.1 The defect

`trajectories::build` stores `1 - conf` as "fb_error" (dimensionless, 0–1). `mod.rs` treats it as px in:

```rust
variance = sigma0² + kappa · mean_fb_error²
```

### 2.3.2 The fix

Derive the px error the way `from_flow` does, then average:

```rust
// In trajectories::build:
let mut px_error_sum = 0.0;
for frame in trajectory_frames {
    let px_error = derive_px_error_from_flow(frame.flow, frame.confidence);
    px_error_sum += px_error;
}
let mean_px_error = px_error_sum / trajectory_frames.len();
```

### 2.3.3 Tests

```rust
#[test]
fn trajectory_variance_in_px_not_dimensionless() {
    // Assert: mean_fb_error has units of px (not [0, 1]).
    // Assert: variance is consistent with per-pixel variance.
}
```

---

## 2.4 C-3(b): Covariance floor

### 2.4.1 The defect

Covariance is pinned at floor 0.25 in every mode. `sigma0² + kappa·fb² ≥ 0.25`. A between-mode residual of a few tenths of a pixel gives responsibility ratios 1.01–1.16. Near-uniform weights return the global fit for every component. Fixed point is self-consistent and attracting.

### 2.4.2 The fix

**Replace the constant 0.25 floor with one tied to the measured residual spread** (1.64 px interior from C-11).

**Option A — Hard E-step (first iterations):**

```rust
for iteration in 0..max_iterations {
    if iteration < hard_steps {
        q[g][k] = if argmax_k(s_gk) == k { 1.0 } else { 0.0 };
    } else {
        q[g][k] = softmax_k(s_gk);
    }
    // M-step
}
```

**Option B — Deterministic annealing on variance:**

```rust
for iteration in 0..max_iterations {
    let temperature = annealing_schedule(iteration);
    // In E-step: effective variance = temperature · covariance
    q[g][k] = softmax_k(s_gk / temperature);
    // Decrease temperature over iterations
}
```

**Either option:** The fixed-point collapse is broken because components are pushed apart.

### 2.4.3 Tests

```rust
#[test]
fn covariance_not_pinned_at_constant() {
    // Assert: cov varies across modes (not all 0.250).
    // Assert: cov tied to measured residual spread.
}

#[test]
fn hard_e_step_breaks_collapse() {
    // With hard E-step for first iterations,
    // assert: modes are not identical at convergence.
}

#[test]
fn annealing_breaks_collapse() {
    // With deterministic annealing,
    // assert: modes are not identical at convergence.
}
```

---

## 2.5 C-4: Re-enable boundary test (after Stage 2)

### 2.5.1 The boundary statistic

For adjacent mode pair `(k, l)` with shared boundary `∂S_kl`:

```
T_kl = Σ_{x ∈ ∂S_kl} δ(x)ᵀ Σ_δ(x)⁻¹ δ(x)

δ(x) = φ_k(x) - φ_l(x)
Σ_δ(x) = Σ_k + Σ_l + N_x · Σ_flow(x)
```

Merge if `T_kl < χ²_{1-α, dof}`; keep separate otherwise.

### 2.5.2 Acceptance

- Boundary test re-enabled with calibrated σ.
- Test statistic computed with `N_x`-inflated variance.
- No arbitrary covariance threshold; positive-definite cov required.

---

# STAGE 3 — Persistent trajectories and identity

**Goal:** trajectory term becomes a net win (precision preserved); occlusion identity uses competing hypotheses.

**Prerequisites:** Stage 2 (for C-9/C-10); no dependency for 3.3–3.4 (parallel).
**Issues:** C-9, C-10, B-26, B-27, A-2, D-3, D-7.

---

## 3.1 C-9: Per-frame trajectory fitting

### 3.1.1 The defect (two parts)

**Part 1 — Bookkeeping (Stage 0 fixes this):**

`n_groups` and `q[i]` bookkeeping gave every non-first observation in a group stale uniform weight.

**Part 2 — Label indexing:**

`build_from_labels` takes per-pixel labels that are indices into `obs`. In per-frame form, `obs` holds one obs per trajectory per frame, so `obs.get(k)` returns the wrong trajectory's observation.

### 3.1.2 The fix — three-tier model

**Do not force that every trajectory carries one motion mode for its whole life.**

| Tier | What | Fixed? |
|---|---|---|
| **Point/part identity** | What we're tracking | Fixed across time |
| **Motion mode** | What explains it at a given moment | Can change per frame |
| **Physical unit membership** | What it belongs to | Fixed (or changes on merge/split) |

**Per-frame fitting:**

For each trajectory `τ_j` with per-frame observations `y_j(1), ..., y_j(T)`:

```
At each frame t:
  k_j(t) ∈ {1, ..., M}   is the motion mode assignment for trajectory j at frame t
  
Identity constraint:
  j is the same point/part across all t
  
Unit membership:
  u_j = the physical unit τ_j belongs to
```

**Fitting:**

```
For each frame t:
  For each trajectory j:
    Assign motion mode k_j(t) by max likelihood given θ_k
  
For each mode k:
  Refit θ_k using all per-frame observations
```

**Falsification:** "per-frame is worse" is not evidence until the bookkeeping is correct (Stage 0).

### 3.1.3 Tests

```rust
#[test]
fn per_frame_fitting_with_correct_bookkeeping() {
    // With Stage 0 bookkeeping fixed:
    // Assert: per-frame fitting is not worse than whole-trajectory fitting.
    // Assert: precision and recall both preserved (not a precision-for-recall trade).
}

#[test]
fn motion_mode_can_change_within_trajectory() {
    // Articulated body: trajectory identity is preserved across mode change.
    // Assert: identity does not split at mode change.
}
```

---

## 3.2 C-10: Boundary bleed

### 3.2.1 The defect

Trajectory flow is a mean over frames. A trajectory running along the body boundary averages body and background flow, gets an intermediate value, and drags background in.

### 3.2.2 The fix

After C-9, re-measure precision and recall. The per-frame form preserves contrast.

### 3.2.3 Acceptance

The trajectory term must be a **net win**: precision preserved, recall improved.

**Test:**

```rust
#[test]
fn trajectory_term_is_net_win() {
    // Assert: precision(trajectory) >= precision(no trajectory) - ε
    // Assert: recall(trajectory) > recall(no trajectory)
    // Not a precision-for-recall trade.
}
```

---

## 3.3 B-26: Dormancy by evidence loss

### 3.3.1 The defect

Dormancy triggered by **absence of assignment**, which never happens because the track adopts background regions while the object is hidden.

### 3.3.2 The fix

Dormancy triggered by **residual disagreement with the assigned regions**.

**Definition:**

```rust
fn should_go_dormant(track: &Track, assigned_region: &Region) -> bool {
    let residual_disagreement = compute_residual_disagreement(track, assigned_region);
    residual_disagreement > dormancy_threshold
}
```

**Motion + size gating** was necessary but not sufficient. Appearance gates were measured and reverted:
- Gate 0.5: changed no number (drift distance measured 0.284).
- Gate 0.15: changed six numbers, fixed nothing.

**Do not add appearance gates.**

### 3.3.3 Tests

```rust
#[test]
fn dormancy_triggered_by_evidence_loss() {
    // Assert: track goes dormant when residual disagreement exceeds threshold.
    // Assert: track does NOT adopt background during occlusion.
}

#[test]
fn no_appearance_gate_regression() {
    // Assert: gate 0.5 and 0.15 behavior is NOT reintroduced.
}
```

---

## 3.4 B-27: Drift ambiguity set

### 3.4.1 The fix

Keep the drift patch and the returning object as **competing continuations**; score the set; do not commit.

**MHT formulation:**

At each time `t`, maintain hypothesis set `H = {h_1, ..., h_N}`:

```
Each hypothesis h:
  - Assigns each track to active or dormant
  - Score: log P(observation | h) + log P(h)
```

**Buffer-and-recover:**

```
For each dormant track:
  - Keep for W frames (buffer window)
  - On detection in buffer window:
    - Generate competing continuations
    - Score each: likelihood(data | continuation)
    - Do not commit until evidence accumulates
```

**Ambiguity set:**

```
H_amb = { h | score(h) ≤ score(h*) + δ }
```

**Where `h* = argmax_h score(h)`.**

### 3.4.2 Owner decision required

What counts as a competing continuation and when the set may be collapsed is a design decision with a measurable consequence (A-2's rate). See §15.

### 3.4.3 Reference pattern

Multi-hypothesis tracking with dormant tracks and buffer-and-recover. Published basis exists for:
- Occluder-occluded relationship modeling
- Dormant-track reactivation

### 3.4.4 Tests

```rust
#[test]
fn ambiguity_set_retained() {
    // Assert: at least 2 hypotheses retained when ambiguity exists.
    // Assert: not forced to single commitment prematurely.
}

#[test]
fn competing_continuations_scored() {
    // Assert: each continuation has a likelihood score.
    // Assert: score is comparable across hypotheses.
}
```

---

## 3.5 A-2 / D-3 / D-7: Identity test design

| Fault | Fix |
|---|---|
| **D-3** — n=1 gap | ≥ 3 gaps per scene, multiple seeds, report rate with CI |
| **D-7** — no distractor | Add a similar-motion, similar-colour distractor crossing the occluder |
| **F-3** — surviving track is background | Reappearance scorer must fail on wrong-track recovery (already true after B-39) |

### 3.5.1 Statistical power

For same-track recovery rate `p` with `n` independent gaps:

```
CI half-width = z_{1-α/2} · √(p(1-p)/n)
```

With `p = 0.5`, `n = 3`: CI half-width ≈ 0.57 → too wide.
With `p = 0.5`, `n = 10`: CI half-width ≈ 0.31 → acceptable.
**Target `n ≥ 10` gaps per scene.**

### 3.5.2 Falsification

With ≥ 3 gaps and a distractor, same-track recovery is below 0.5.

---

# STAGE 4 — Benchmark V2

**Goal:** a scene set that can test what it claims to test, with statistical power.

**Prerequisites:** none for building; gates Stage 5.
**Issues:** D-1, D-2, D-5, D-6, B-4, B-32.
**Owner decisions:** D-1, D-5, D-8.

---

## 4.1 D-1: The scene that can actually test separation

### 4.1.1 The defect

In the shared condition, S1, S3, S5, S6 have identical motion between parts; S2's parts are attached; S4 has one moving object. **No scene contains two spatially separate bodies that move independently.**

### 4.1.2 The fix

Add one scene (or condition) with two independently moving bodies and similar appearance. **Register before running.**

### 4.1.3 User correction: benchmark V2 must be wider than D-1

**Include all eight:**

| # | Test | What it establishes |
|---|---|---|
| 1 | Two separate bodies, different motion | Separation capability |
| 2 | Two separate bodies, identical motion, gap between them | Do not confuse motion patterns with bodies |
| 3 | Two touching bodies, independent | Contact ≠ one unit |
| 4 | One articulated body | Part-whole organization |
| 5 | One deforming body | Persistence through deformation |
| 6 | Camera motion with depth variation | Separate camera motion from matter motion |
| 7 | Occluded body with similar distractor | Preserve identity |
| 8 | Illumination change + shadows | Do not invent a body from brightness change |

**B-4 (shadows/illumination) must not be dropped.**

---

## 4.2 D-2: Balanced pair F1

### 4.2.1 The defect

Merge-everything's pair F1 is a label-imbalance constant (0.45–1.00).

### 4.2.2 The fix

**Balanced pair F1:**

For each pair of ground-truth objects `(i, j)`:

```
F1_ij = 2·tp_ij / (2·tp_ij + fp_ij + fn_ij)
```

where:
- `tp_ij` = number of pairs of tracks, one on object i, one on object j, put in same group
- `fp_ij` = number of such pairs predicted together but gt says separate
- `fn_ij` = predicted separate but gt says together

**Balanced F1:**

```
Balanced F1 = (1 / N_pairs) Σ_{i < j} F1_ij
```

**Trivial baseline:**

```
Merge-everything F1 = 2·tp_all / (2·tp_all + fp_all + fn_all)
```

**Report as a column, not a competitor.**

---

## 4.3 D-5 / B-32: S5

One object → merge-everything scores 1.000 by construction.

**Fix:** add a second body, **or** drop S5 from the discovery denominator. Owner decision.

---

## 4.4 D-6: Replication

### 4.4.1 The defect

One seed per cell; "no change" cannot distinguish no effect from noise.

### 4.4.2 The fix

**User correction: 3 seeds is a minimum, not sufficient.**

**Statistical power calculation:**

For a test with effect size `δ`, significance `α`, power `1 - β`:

```
n = (z_{1-α/2} + z_{1-β})² · σ² / δ²
```

For pair F1 with target `δ = 0.1` and `σ = 0.15`:

```
n = (1.96 + 1.28)² · 0.15² / 0.1²
  = 10.5 · 0.0225 / 0.01
  = 23.6
```

So **10+ seeds** if variance is smaller, **20+** if variance is as estimated.

**Report median and range (not just mean).**

---

# STAGE 5 — Physical-unit discovery / Assembly

**Goal:** test Particle → Motion → Physical Clusters, with alternatives enumerated. **Genuine research.**

**Prerequisites:** Stage 4 (benchmark V2 must exist); Stage 3 (trajectory term must be a net win).
**Issues:** A-3, B-22, B-23, B-24, B-25, B-41.

---

## 5.1 B-22: The assembly stage

### 5.1.1 The structural defect

The pipeline produces ~150 tracks for 2–3 bodies; no stage assembles fragments. Pairwise track grouping is at chance. Best boundary-graph ARI is 0.345. Selection by evidence agreement picks a worse-than-best hypothesis on S1 (0.405 selected vs 0.688 available).

### 5.1.2 The direction

**Motion layers as proposals; physical units as constrained layer groups.**

**H1 diagnosis was incomplete:** H1-C oracle finds 2 modes where 3 move differently (mode ARI 0.03), and H1-D1 oracle finds 3 modes where the truth is 1. The layer model **also** errs with perfect flow.

**Two failure paths:**

- **(a) Evidence error** — estimated flow inaccurate, uncertainty uncalibrated.
- **(b) Interpretation error** — even with correct evidence, model picks wrong mode count or confuses articulated motion with independent modes.

**Stage 2 addresses (a) only. Stage 5 must address both.**

---

## 5.2 B-23: Boundary evidence coverage

Sparse residual field measures 12 of 140 regions by default. Dense flow raises to 140/140 but the cohort selector then finds nothing analysable, so dense flow is off (`flow.dense_step_px = 0`).

**Fix:** enable dense flow with a cohort rule that survives it, or interpolate boundary evidence with explicit confidence.

---

## 5.3 B-24: Boundary statistic as one channel

After aggregation, group counts reach the right order but ARI ≤ 0.345, and scale `k` trades scenes against each other.

**Fix:** combine channels with per-channel reliability, not a single scalar.

---

## 5.4 B-25: Selection objective

Selection criterion ranks by evidence agreement, which does not align with identity.

**Fix:** select on a validated criterion, or report the hypothesis set instead of one pick.

---

## 5.5 Multi-signal evidence (user correction)

**Do not** use motion similarity alone, proximity alone, or colour alone.

**Evaluate multiple relatively independent evidence channels:**

| Channel | Definition |
|---|---|
| **C1 — Motion consistency** | Time-averaged residual motion agreement between particles |
| **C2 — Surface continuity** | Appearance/boundary continuity across time |
| **C3 — Visual boundary of separation** | Discontinuity measure at shared boundary |
| **C4 — Contact and occlusion** | Whether particles touch or occlude each other |
| **C5 — Kinematic compatibility** | Whether internal motion fits one articulated/deformable model |
| **C6 — Independence probability** | Posterior probability of independent motion |

**Combined evidence:**

```
E(i, j) = Σ_c w_c · e_c(i, j)
```

where `w_c` are reliability weights (learned from ground truth or documented).

**Then build multiple organization hypotheses and compare them**, rather than outputting a single forced partition.

**Critical:** two separate bodies moving identically may be **indistinguishable from passive observation alone**. Do not claim to have discovered the physical relationship without additional evidence or intervention.

---

## 5.6 Assembly falsification criteria

**Assembly fails if:** on the D-1 scene with balanced metrics and replication, the assembly mechanism does not beat the balanced trivial baseline.

**Next candidate if failed:** constraint-based grouping over **layer groups** (contact, occlusion order, boundary discontinuity), not over raw track pairs.

**If assembly succeeds on synthetic but fails on DAVIS** (precision 1.000, recall 0.06–0.08 — the no-merge signature): add an appearance channel as **one signal among many**, not as the merge criterion.

**If still failed:** re-examine representation — long-term trajectories as the primary proposal, not motion layers. Or a different factorization entirely.

---

## 5.7 Reference: GenMatter (CVPR 2026)

**Study as mathematical/architectural reference; do not use as library.**

GenMatter proposes:
- **Particles**: local matter parts (with position, velocity, trajectory, uncertainty)
- **Clusters**: groups of particles forming independently-moving physical entities

The model allows **internal motion differences** within one cluster (articulated, deformable) while preserving cluster membership.

**Do not use its pretrained backbones** (DINO, SAM2, depth, flow). **Do not use its parallel GPU inference.** Build a CPU-first simplified version using classical visual evidence.

**Known GenMatter limitations:**
- Material tracking through full occlusion remains weak
- Fixed particle count limits adaptation to objects entering/leaving

---

# STAGE 6 — Factor separation

**Goal:** test whether the factor model can separate shared external cause from common carrier, with the objective change, on a validated entity set. **Genuine research.**

**Prerequisites:** B-29 control must be in place.
**Issues:** A-5, B-42, B-28, B-29, B-30, B-11.

---

## 6.1 B-29: Ground-truth-entity control (run FIRST)

Run the factor model on **ground-truth entities** as a control. One day's work. **Separates A-3's failure from A-5's**; without it, the factor verdict cannot be attributed.

---

## 6.2 A-5 / B-42: Objective change

### 6.2.1 The defect

The v1 objective cannot separate a smooth shared component from a compact local step:

```
Separation requires:
  λ_g > √2 · λ_* / ω    for shared part
  λ_g < λ_*              for step

Impossible for ω < √2.
```

All 90 synthetic cases return `unresolved` with `faF = 1.000`.

### 6.2.2 The candidate

**Option A — Temporal-support penalty on F:**

```
P(F) = Σ_t ||F(:, t) - F(:, t-1)||_1
```

**Option B — Low-rank shared row set:**

```
Z = (Z_shared; Z_local)
```

with different penalties.

**This is a new term in the registered objective**, not a bug fix. The decision document itself calls it "a proposal for the next milestone."

### 6.2.3 User correction

This is a **hypothesis**, not a proven fix. Compare against:
- The current model
- Temporal-support penalty
- Low-rank shared-factor model
- Interventions or environment changes

---

## 6.3 B-28: Delay regularization

Free per-entity delays fit noise (gain spread 0.55–1.6, delay spread 0–6 windows even on Rejected verdicts).

**Fix:** constrain delays (shared delay + per-entity gain). Require the delay to be identifiable by a held-out improvement that survives a permutation test.

---

## 6.4 B-30: Remove withholding flag

After B-28, remove `ABSOLUTE_MODEL_VALIDATED = false`. Until then, report "withheld" in the verdict table rather than NO-GO.

---

## 6.5 B-11: Causal claims

No intervention module exists (requirement 7 not implemented). Any causal claim must be recorded as **"cause vs carriage not tested"**, not "supported." If no interventions distinguish external cause from carrier platform, the result must be `unresolved` or `cause-vs-carriage not tested`, not a claim of causal discovery.

---

## 6.6 Factor falsification criteria

**Falsified if:**
- After the objective change, S6 differential is still Rejected, **or**
- Carriage becomes Supported, **or**
- Ground-truth-entity control shows the model still fails on correct entities

**Next candidate:** replace the absolute-response model with a different formulation (e.g., invariance across environments: the same physical relation changes in a known way when the platform changes and does not when an external cause changes — a **test**, not a fit).

**What is genuinely unknown:** whether passive identification is achievable with the current scenes. The register's numbers (S6 Rejected, carriage Supported, spread on Rejected verdicts) suggest it is not achievable at v1 — but the objective change may shift it.

---

# STAGE 7 — Hierarchy and calibrated uncertainty

**Goal:** hierarchy is measured, abstention quality is measured, uncapped reference exists, H1 emits ambiguity status.

**Issues:** A-4, B-33, E-12, B-13, B-12, E-10, E-11.

---

## 7.1 A-4 / B-33: Parent/child scorer

**Write the metric:** parent links against ground-truth part/whole structure, precision and recall.

```rust
#[derive(Debug)]
pub struct HierarchyMetrics {
    pub precision: f64,
    pub recall: f64,
    pub f1: f64,
}

fn score_hierarchy(hypothesis: &Hierarchy, ground_truth: &Hierarchy) -> HierarchyMetrics {
    let predicted_parents: HashSet<(NodeId, NodeId)> = hypothesis.parent_links();
    let true_parents: HashSet<(NodeId, NodeId)> = ground_truth.parent_links();
    
    let tp = predicted_parents.intersection(&true_parents).count();
    let fp = predicted_parents.len() - tp;
    let fn_ = true_parents.len() - tp;
    
    let precision = tp as f64 / (tp + fp) as f64;
    let recall = tp as f64 / (tp + fn_) as f64;
    let f1 = 2.0 * precision * recall / (precision + recall);
    
    HierarchyMetrics { precision, recall, f1 }
}
```

**Only then** report GO/NO-GO/unmeasured. Calling an unmeasured capability NO-GO is the same error as calling it GO.

---

## 7.2 E-12: Calibration and trajectory-quality metrics

**Implement:**

- **Brier score:** `(1/N) Σ (p_i - y_i)²`
- **Expected calibration error:** `Σ_b (n_b/N) |accuracy_b - confidence_b|`
- **Risk-coverage curve:** `Risk(τ) = E[loss | confidence ≥ τ]`, `Coverage(τ) = P(confidence ≥ τ)`
- **Selective risk:** `Risk(τ)` at coverage 0.5, 0.7, 0.9
- **Abstention rate:** `P(abstain)`
- **Trajectory-quality block:** mean/median length, valid observations per trajectory, forward-backward error, fragmentation, drift

**Cheap once an ambiguity status exists (B-12).**

---

## 7.3 B-13: Uncapped graph reference

One uncapped run per scene as a reference; report the ratio of capped to uncapped.

---

## 7.4 B-12: H1 ambiguity status

The H1 path emits no ambiguity status, so H1-B2 cannot be evaluated. Emit it.

---

## 7.5 E-10 / E-11: H1 evaluation gaps

| ID | Fix |
|---|---|
| **E-10** | H1-B2 abstention criterion cannot be evaluated without ambiguity status; emit it, re-evaluate |
| **E-11** | H1-E flexible-vs-affine comparison never run; run it on H1-E only, oracle and estimated |

---

# STAGE 8 — End-to-End integration

**Goal:** validated discovery mechanism integrated into the production pipeline; old colour-cohort path retired.

**Prerequisites:** Stage 5 (assembly) must have passed its designed test.
**Issues:** B-40 residual, integration gap, B-37.

---

## 8.1 Integration (not optional)

### 8.1.1 The defect

`discovery::discover` is benchmark/CLI only; `units::analyse` (colour-based cohort logic) is still the pipeline path.

### 8.1.2 The fix (after Stage 5 validation)

- Integrate the validated discovery mechanism into the production pipeline.
- **Retire** the old colour-cohort dependence as the unit-discovery solution.
- Run end-to-end tests from RGB to physical units.
- Verify tracking, hierarchy, and causality have not regressed.

---

## 8.2 B-40 residual

- The fallback to `SpatialGroups::singleton` is silent; make it loud (log or counter).
- `docs/REQUIREMENTS_TRACEABILITY.md` row 4 still describes pre-repair state.

---

## 8.3 B-37: Tolerance convention

`src/geometry/tolerance.rs` exists, but nothing enforces use. Add a clippy-style grep test that rejects literal tolerance comparisons outside the helper.

---

# STAGE 9 — Final acceptance

**Goal:** independent test, code review, performance, memory, final verdict.

**Prerequisites:** Stage 8 complete.

---

## 9.1 Independent test

Run the full benchmark V2 (Stage 4) with the integrated pipeline (Stage 8). Report:
- All capability verdicts (A-1 to A-5)
- All thresholds vs measured numbers
- Abstention quality (E-12)
- Replication (D-6)
- Every result computed from artifacts, not prose

---

## 9.2 Code review

- Review every stage's diff
- Verify tests cover every defect fixed
- Verify no ground-truth leakage
- Verify no pretrained models, no semantic labels, no object-specific rules

---

## 9.3 Performance and memory

- CPU time per frame (p50, p95) at the target resolution
- Peak RSS
- Compare against the Stage-0 baselines

---

## 9.4 Final verdict

**Two separate outcomes:**

**Research Closure** — every capability has diagnosis, designed test, and decision. Some may be NO-GO (research candidate failed). **This is a legitimate endpoint.**

**Issue 1 Resolution** — every required capability either:
- Passed its registered test (GO), **or**
- Is explicitly identified as non-identifiable given available evidence, with a working abstention mechanism, **or**
- Failed a designed test after the best available candidate was tried, and the failure is documented with the next candidate or a reason the problem is open

**Do not mark Issue 1 Complete if a core capability (assembly, identity, factor separation) remains failed while the goal requires it.** In that case, the honest verdict is **Research Closure: NO-GO on capability X**, with the recommended next direction.

---

# 15. Owner decision points

These are not bugs. Each changes what is measured or changes a criterion after a result is known. **The agent must stop and ask before making these calls.**

| ID | Decision | Why owner input needed |
|---|---|---|
| **D-1** | New scene (two independently moving bodies) | v1 final split stays executed once; v2 needs its own registered thresholds |
| **D-8** | H1 test seeds (101–149) | Spend on repaired implementation, or write v2 protocol with new seeds? |
| **C-13** | H1-A fragmentation criterion (scores baseline at 0 by construction) | Amending a registered criterion after a result — recorded protocol change needed |
| **C-11** | Model change (forward-backward σ → region-residual σ) | Changes every H1 number; frozen protocol does not permit it |
| **C-5** | Dedupe criterion | What counts as a duplicate is a modelling decision; two-attempt rule applied inconsistently (F-7) |
| **A-5** | Objective term (temporal-support penalty on F) | New term in the registered objective; decision document calls it "a proposal for the next milestone" |
| **B-27** | What counts as a competing continuation; when the set may be collapsed | Design decision with measurable consequence (A-2's rate) |
| **D-3 / D-6** | Replication — how many seeds; whether re-running final split breaks "executed once" | Statistician vs owner may differ; owner decides which is recorded |
| **D-5** | S5 stays or dropped from discovery denominator | Scene design decision |

---

# 16. Historical preservation rules

- Old H1 mode-count measurements are marked **"superseded by corrected implementation (commit X)"**. Old results are **not** rewritten.
- The historical run is **not** rewritten as if it used corrected code.
- The H1 test seeds (`101, 103, ..., 149`) remain **frozen** until owner decides (D-8).
- The v1 final split (S1 207, S2 221, S3 231, S4 241, S5 251, S6 261) stays on record as executed once.
- The H1 protocol (`fb72307`) remains frozen. Stage 2's C-11 model change is a **v2 protocol decision**, documented separately.
- **Every table carries its split and seeds.**

---

# 17. Definition of completion

**Research Closure** — every capability has diagnosis, designed test, decision, and a recorded result. Some may be NO-GO (research candidate failed). **This is a legitimate endpoint.**

**Issue 1 Resolution** — every required capability either:
- Passed its registered test (GO), **or**
- Is explicitly identified as non-identifiable given available evidence, with a working abstention mechanism, **or**
- Failed a designed test after the best available candidate was tried, and the failure is documented with the next candidate or a reason the problem is open

**Do not mark Issue 1 Complete** if a core capability (assembly, identity, factor separation) remains failed while the goal requires it. In that case, the honest verdict is **Research Closure: NO-GO on capability X**, with the recommended next direction.

---

# 18. Deliverables checklist

After all stages, the repository must contain:

- [ ] All Stage 0–9 changes, in separate commits with clear messages
- [ ] All new tests, passing
- [ ] H1 corrected numbers, labeled "superseded by corrected implementation"
- [ ] Benchmark V2 (eight scenes) with registered thresholds
- [ ] Every verdict computed from artifacts
- [ ] Every table labeled with split and seeds
- [ ] All documentation contradictions resolved
- [ ] All stale rows corrected
- [ ] Hierarchy metric implemented and reported
- [ ] Calibration metrics (Brier, ECE, risk-coverage, selective risk, abstention rate) reported
- [ ] Uncapped graph reference (B-13) reported
- [ ] Assembly mechanism: either passed D-1 test, or failed with next candidate documented
- [ ] Factor separation: either passed with ground-truth control, or "cause vs carriage not tested"
- [ ] Integration: validated mechanism in production pipeline; colour-cohort retired
- [ ] End-to-end test from RGB to physical units
- [ ] Performance and memory report
- [ ] Final verdict: GO, NO-GO, or unresolved per capability
- [ ] Historical results preserved, not rewritten
- [ ] H1 test seeds either spent with v2 protocol decision, or still frozen with explicit note

---

# 19. The single next action

**Stage 0**, as one commit, with all corrections in §0.1–§0.6, on dev seed 11 only, test seeds frozen.

The **oracle regression test is the canary**: if oracle flips from 2 to 1, **stop** and diagnose before proceeding. Do not revert mathematically correct normalization to recover a desired number.

Everything else in this document is gated on Stage 0 landing first. Any number measured before Stage 0 is measured against an EM that pays for duplicate components — **it means nothing**.

---
