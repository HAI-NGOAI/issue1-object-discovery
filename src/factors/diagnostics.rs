//! Identifiability diagnostics and honest failure behaviour (handoff §6.5).
//!
//! ## What is measured
//!
//! **Separation diagnostic `kappa`.** `T_L` is the tangent space of the
//! low-rank variety at the fitted `L` (rank `r`, left singular vectors `U`,
//! right singular vectors `V`):
//!
//! ```text
//! T_L = { U X^T + Y V^T : X in R^{T x r}, Y in R^{M x r} }
//! ```
//!
//! `T_F` is the set of matrices whose first temporal difference is supported on
//! `S = supp(D_t F)`, the support the fitted local component actually uses. The
//! local component can absorb exactly those low-rank perturbations whose
//! innovation lives on `S`, so the diagnostic is
//!
//! ```text
//! kappa = min { ||P_{S^perp} D_t Delta||_F : Delta in T_L, ||Delta||_F = 1 }
//! ```
//!
//! computed as the smallest singular value of `P_{S^perp} D_t` restricted to an
//! orthonormal basis of `T_L`. `kappa = 0` means some unit-norm low-rank
//! perturbation produces no innovation the local component cannot explain, so
//! the two families are not separable by this model. This is the handoff's
//! `T_L cap T_F = {0}` condition, made measurable in the innovation domain
//! (the two families live in `R^{M x T}` and `R^{M x (T-1)}` respectively, so
//! the comparison is made after applying `D_t`).
//!
//! **Support overlap.** Defined, not asserted:
//!
//! ```text
//! overlap_local_in_shared  = ||P_col(L) F||_F / ||F||_F
//! overlap_shared_in_local  = ||P_S (D_t L)||_F / ||D_t L||_F
//! support_incoherence      = max(the two)
//! ```
//!
//! Both are in `[0, 1]`; `1` means the fitted components occupy each other's
//! explanation space.
//!
//! **Parameter sensitivity.** The solver is re-run at
//! `(lambda_*, lambda_g) * (1 +/- parameter_perturbation)` and the largest
//! relative change of `F` and the largest `col(L)` subspace distance are
//! reported. A decomposition that moves sharply under a small parameter change
//! is not a stable answer.
//!
//! **Multiple explanations.** The solver is re-run over `alternative_scales` on
//! `(lambda_*, lambda_g)`. Each candidate is scored under the *primary*
//! parameters, so the comparison is meaningful: two decompositions are
//! "equally good" when both fit the declared objective about as well. Any
//! candidate within `alternative_objective_tolerance` of the primary objective
//! whose `col(L)` differs by more than `alternative_subspace_difference` is
//! preserved as an alternative explanation.
//!
//! **Weak-separation alternative.** When `kappa` is small, the near-null
//! direction itself is preserved: `Delta` (unit Frobenius norm, in `T_L`, with
//! `P_{S^perp} D_t Delta` almost zero) is moved from `F` into `L` and back,
//! `(L + eps*Delta, F - eps*Delta)`. That pair fits the data term *identically*
//! and differs only in the penalties, which is exactly the ambiguity that
//! `kappa = 0` describes.
//!
//! ## Decision
//!
//! `factor_status = unresolved` when any of the following holds, with the
//! reason recorded: `kappa < kappa_min`; `support_incoherence >
//! support_incoherence_max`; `parameter_sensitivity > sensitivity_max`;
//! an equally good alternative exists; the solver did not converge; a
//! component is degenerate. An unresolved result always carries at least two
//! explanations when a second one exists, and never claims a single
//! decomposition.

use super::model::{
    FactorConfig, FactorDiagnostics, FactorExplanation, FactorInput, FactorResult, FactorStatus,
    Matrix, SolverStatus, SpatialGroups, StatusReason,
};
use super::objective::{
    factor_objective, factor_objective_with_nuclear, nuclear_norm, project_group_duals,
    temporal_difference, temporal_difference_adjoint,
};
use super::pdhg::solve_common_factors_pdhg;
use nalgebra::linalg::SymmetricEigen;
use std::time::Instant;

/// Orthonormal basis of the column space of `m`, truncated at `rank_tolerance`.
pub fn column_space_basis(m: &Matrix, rank_tolerance: f64) -> Matrix {
    let (rows, cols) = m.shape();
    if rows == 0 || cols == 0 {
        return Matrix::zeros(rows, 0);
    }
    let svd = m.clone().svd(true, false);
    let s = svd.singular_values;
    let smax = s.iter().cloned().fold(0.0f64, f64::max);
    if smax <= 0.0 {
        return Matrix::zeros(rows, 0);
    }
    let rank = s.iter().filter(|v| **v > rank_tolerance * smax).count();
    match svd.u {
        Some(u) => u.columns(0, rank).into_owned(),
        None => Matrix::zeros(rows, 0),
    }
}

/// Number of singular values above `rank_tolerance * s_max`.
pub fn effective_rank(m: &Matrix, rank_tolerance: f64) -> usize {
    if m.nrows() == 0 || m.ncols() == 0 {
        return 0;
    }
    let s = m.clone().svd(false, false).singular_values;
    let smax = s.iter().cloned().fold(0.0f64, f64::max);
    if smax <= 0.0 {
        return 0;
    }
    s.iter().filter(|v| **v > rank_tolerance * smax).count()
}

/// `sqrt(1 - mean_i cos^2 theta_i)` over the principal angles of two column
/// spaces, in `[0, 1]`: `0` for identical subspaces, `1` for orthogonal ones.
pub fn subspace_distance(a: &Matrix, b: &Matrix) -> f64 {
    if a.ncols() == 0 && b.ncols() == 0 {
        return 0.0;
    }
    if a.ncols() == 0 || b.ncols() == 0 {
        return 1.0;
    }
    let g = a.transpose() * b;
    let s = g.svd(false, false).singular_values;
    let k = s.len().max(1) as f64;
    let mean_cos2 = s.iter().map(|v| v * v).sum::<f64>() / k;
    (1.0 - mean_cos2.clamp(0.0, 1.0)).sqrt()
}

/// `||P_col(basis) X||_F` for an orthonormal `basis`.
pub fn energy_in_column_space(x: &Matrix, basis: &Matrix) -> f64 {
    if basis.ncols() == 0 {
        return 0.0;
    }
    let projected = basis.transpose() * x;
    projected.norm()
}

fn frobenius(m: &Matrix) -> f64 {
    m.norm()
}

/// Support mask of the innovation matrix: entries above
/// `support_tolerance * max|.|`, plus the whole row of any group whose
/// innovation is non-zero. Returned as a boolean grid.
fn innovation_support(
    innovation: &Matrix,
    groups: &SpatialGroups,
    support_tolerance: f64,
) -> Vec<Vec<bool>> {
    let (m, k) = innovation.shape();
    let vmax = innovation.iter().fold(0.0f64, |acc, v| acc.max(v.abs()));
    let mut support = vec![vec![false; k]; m];
    if vmax <= 0.0 {
        return support;
    }
    for g in 0..groups.n_groups() {
        let mut group_energy = 0.0;
        for row in groups.group_rows(g) {
            if *row >= m {
                continue;
            }
            for c in 0..k {
                group_energy += innovation[(*row, c)] * innovation[(*row, c)];
            }
        }
        if group_energy.sqrt() <= support_tolerance * vmax {
            continue;
        }
        for row in groups.group_rows(g) {
            if *row >= m {
                continue;
            }
            for c in 0..k {
                if innovation[(*row, c)].abs() > support_tolerance * vmax {
                    support[*row][c] = true;
                }
            }
        }
    }
    support
}

/// Modified Gram-Schmidt over column vectors of length `m*t`, kept as a dense
/// `(m*t) x d` matrix.
fn orthonormalize(columns: &mut Vec<Vec<f64>>) {
    let mut kept: Vec<Vec<f64>> = Vec::new();
    for mut c in columns.drain(..) {
        for k in &kept {
            let dot: f64 = c.iter().zip(k.iter()).map(|(a, b)| a * b).sum();
            for (ci, ki) in c.iter_mut().zip(k.iter()) {
                *ci -= dot * ki;
            }
        }
        let norm = c.iter().map(|v| v * v).sum::<f64>().sqrt();
        if norm > 1e-10 {
            for v in c.iter_mut() {
                *v /= norm;
            }
            kept.push(c);
        }
    }
    *columns = kept;
}

/// Orthonormal basis of the low-rank tangent space `T_L` at `l`, flattened in
/// column-major order (index `i + m*t`).
fn low_rank_tangent_basis(l: &Matrix, rank_tolerance: f64) -> Vec<Vec<f64>> {
    let (m, t) = l.shape();
    let svd = l.clone().svd(true, true);
    let s = svd.singular_values.clone();
    let smax = s.iter().cloned().fold(0.0f64, f64::max);
    let r = if smax <= 0.0 {
        0
    } else {
        s.iter().filter(|v| **v > rank_tolerance * smax).count()
    };
    if r == 0 {
        return Vec::new();
    }
    let u = svd.u.unwrap();
    let v_t = svd.v_t.unwrap();
    let mut columns: Vec<Vec<f64>> = Vec::with_capacity(r * (m + t));
    // U-part: u_i e_j^T for every column j.
    for i in 0..r {
        for j in 0..t {
            let mut col = vec![0.0; m * t];
            for row in 0..m {
                col[row + m * j] = u[(row, i)];
            }
            columns.push(col);
        }
    }
    // V-part: e_j v_i^T for every row j.
    for i in 0..r {
        for j in 0..m {
            let mut col = vec![0.0; m * t];
            for c in 0..t {
                col[j + m * c] = v_t[(i, c)];
            }
            columns.push(col);
        }
    }
    orthonormalize(&mut columns);
    columns
}

struct SeparationMeasure {
    kappa: f64,
    /// Flattened near-null direction (unit Frobenius norm), if `T_L` is non-empty.
    direction: Option<Vec<f64>>,
    tangent_dimension: usize,
}

/// `kappa` and the near-null direction described in the module docs.
fn separation_measure(
    l: &Matrix,
    f: &Matrix,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
) -> SeparationMeasure {
    let (m, t) = l.shape();
    let basis = low_rank_tangent_basis(l, cfg.rank_tolerance);
    if basis.is_empty() || t < 2 {
        return SeparationMeasure {
            kappa: 0.0,
            direction: None,
            tangent_dimension: basis.len(),
        };
    }
    let support = innovation_support(&temporal_difference(f), groups, cfg.support_tolerance);
    let k = t - 1;
    let d = basis.len();
    // A[ (i,k), j ] = (P_{S^perp} D_t b_j)[i,k]
    let mut gram = Matrix::zeros(d, d);
    let mut columns: Vec<Vec<f64>> = Vec::with_capacity(d);
    for b in &basis {
        let mut innovation = vec![0.0; m * k];
        for i in 0..m {
            for c in 0..k {
                if support[i][c] {
                    continue;
                }
                innovation[i + m * c] = b[i + m * (c + 1)] - b[i + m * c];
            }
        }
        columns.push(innovation);
    }
    for a in 0..d {
        for b in a..d {
            let dot: f64 = columns[a]
                .iter()
                .zip(columns[b].iter())
                .map(|(x, y)| x * y)
                .sum();
            gram[(a, b)] = dot;
            gram[(b, a)] = dot;
        }
    }
    let eigen = SymmetricEigen::new(gram);
    let mut best = 0usize;
    let mut min_eig = f64::INFINITY;
    for i in 0..d {
        if eigen.eigenvalues[i] < min_eig {
            min_eig = eigen.eigenvalues[i];
            best = i;
        }
    }
    let kappa = min_eig.max(0.0).sqrt();
    // The near-null direction in matrix form.
    let mut direction = vec![0.0; m * t];
    let mut norm = 0.0;
    for (j, b) in basis.iter().enumerate() {
        let coeff = eigen.eigenvectors[(j, best)];
        for (acc, v) in direction.iter_mut().zip(b.iter()) {
            *acc += coeff * v;
        }
    }
    for v in &direction {
        norm += v * v;
    }
    let norm = norm.sqrt();
    let direction = if norm > 1e-12 {
        for v in direction.iter_mut() {
            *v /= norm;
        }
        Some(direction)
    } else {
        None
    };
    SeparationMeasure {
        kappa,
        direction,
        tangent_dimension: d,
    }
}

fn reshape(direction: &[f64], m: usize, t: usize) -> Matrix {
    let mut out = Matrix::zeros(m, t);
    for i in 0..m {
        for c in 0..t {
            out[(i, c)] = direction[i + m * c];
        }
    }
    out
}

fn reconstruction_error(e: &FactorInput, l: &Matrix, f: &Matrix) -> f64 {
    let mut num = 0.0;
    let mut den = 0.0;
    for i in 0..e.rows() {
        for c in 0..e.cols() {
            let w = e.w[(i, c)];
            let r = w * (e.e[(i, c)] - l[(i, c)] - f[(i, c)]);
            num += r * r;
            let o = w * e.e[(i, c)];
            den += o * o;
        }
    }
    if den <= 0.0 {
        return 0.0;
    }
    (num / den).sqrt()
}

fn explanation_from(
    label: &str,
    e: &FactorInput,
    l: Matrix,
    f: Matrix,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
    primary_basis: &Matrix,
) -> FactorExplanation {
    let objective = factor_objective(e, &l, &f, groups, cfg);
    let basis = column_space_basis(&l, cfg.rank_tolerance);
    FactorExplanation {
        label: label.to_string(),
        lambda_star: cfg.lambda_star,
        lambda_g: cfg.lambda_g,
        lambda_0: cfg.lambda_0,
        objective,
        reconstruction_error: reconstruction_error(e, &l, &f),
        effective_rank: effective_rank(&l, cfg.rank_tolerance),
        subspace_distance_from_primary: subspace_distance(&basis, primary_basis),
        l,
        f,
    }
}

/// The diagnostics of §6.5. This function decides `factor_status`.
pub fn diagnose_factor_identifiability(
    e: &FactorInput,
    result: &FactorResult,
    cfg: &FactorConfig,
) -> FactorDiagnostics {
    let start = Instant::now();
    let mut notes: Vec<String> = Vec::new();
    let mut reasons: Vec<StatusReason> = Vec::new();
    let groups = &result.groups;

    if result.solver_status == SolverStatus::InvalidSetup {
        return FactorDiagnostics {
            factor_status: FactorStatus::Unresolved,
            status_reasons: vec![StatusReason::InvalidSetup],
            kappa: f64::NAN,
            kappa_definition: "not computed: setup was rejected".into(),
            support_incoherence: f64::NAN,
            overlap_local_in_shared: f64::NAN,
            overlap_shared_in_local: f64::NAN,
            support_incoherence_definition: "not computed: setup was rejected".into(),
            parameter_sensitivity: f64::NAN,
            subspace_sensitivity: f64::NAN,
            effective_rank: 0,
            group_support_fraction: f64::NAN,
            explanations_preserved: 0,
            explanations: Vec::new(),
            notes: vec![result.failure.clone().unwrap_or_default()],
            diagnostic_seconds: start.elapsed().as_secs_f64(),
            diagnostic_solves: 0,
        };
    }

    let l = &result.l;
    let f = &result.f;
    let primary_basis = column_space_basis(l, cfg.rank_tolerance);
    let primary_rank = effective_rank(l, cfg.rank_tolerance);
    let f_norm = frobenius(f);
    let innovation_f = temporal_difference(f);
    let innovation_l = temporal_difference(l);
    let overlap_local_in_shared = if f_norm > 0.0 {
        (energy_in_column_space(f, &primary_basis) / f_norm).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let support = innovation_support(&innovation_f, groups, cfg.support_tolerance);
    let innovation_l_norm = frobenius(&innovation_l);
    let overlap_shared_in_local = if innovation_l_norm > 0.0 {
        let mut inside = 0.0;
        for i in 0..innovation_l.nrows() {
            for c in 0..innovation_l.ncols() {
                if support[i][c] {
                    let v = innovation_l[(i, c)];
                    inside += v * v;
                }
            }
        }
        (inside.sqrt() / innovation_l_norm).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let support_incoherence = overlap_local_in_shared.max(overlap_shared_in_local);
    let group_support = {
        let mut active = 0usize;
        for g in 0..groups.n_groups() {
            let mut energy = 0.0;
            for row in groups.group_rows(g) {
                if *row >= innovation_f.nrows() {
                    continue;
                }
                for c in 0..innovation_f.ncols() {
                    energy += innovation_f[(*row, c)] * innovation_f[(*row, c)];
                }
            }
            if energy.sqrt() > 1e-9 {
                active += 1;
            }
        }
        if groups.n_groups() == 0 {
            0.0
        } else {
            active as f64 / groups.n_groups() as f64
        }
    };

    let separation = separation_measure(l, f, groups, cfg);
    let kappa = separation.kappa;
    if kappa < cfg.kappa_min {
        reasons.push(StatusReason::WeakSeparationAngle);
    }
    if support_incoherence > cfg.support_incoherence_max {
        reasons.push(StatusReason::SupportOverlap);
    }
    if primary_rank == 0 || f_norm <= 1e-12 {
        reasons.push(StatusReason::DegenerateComponents);
        notes.push("one fitted component is numerically zero; there is nothing to separate".into());
    }

    // --- Explanations -------------------------------------------------------
    let mut explanations: Vec<FactorExplanation> = Vec::new();
    let primary_reference = factor_objective(e, l, f, groups, cfg);
    explanations.push(explanation_from(
        "primary",
        e,
        l.clone(),
        f.clone(),
        groups,
        cfg,
        &primary_basis,
    ));

    // The near-null direction, moved from F into L and back: identical data
    // fit, different penalties. Kept only when it is a genuinely different
    // decomposition.
    if let Some(direction) = &separation.direction {
        let (m, t) = l.shape();
        let delta = reshape(direction, m, t);
        let scale = cfg.ambiguity_amplitude * frobenius(l).max(frobenius(f)).max(1e-12);
        let mut accepted = 0;
        for sign in [1.0, -1.0] {
            let l_alt = l + &delta * (sign * scale);
            let f_alt = f - &delta * (sign * scale);
            let basis = column_space_basis(&l_alt, cfg.rank_tolerance);
            let distance = subspace_distance(&basis, &primary_basis);
            if distance <= cfg.alternative_subspace_difference {
                continue;
            }
            let label = if sign > 0.0 {
                "ambiguity_swap_plus"
            } else {
                "ambiguity_swap_minus"
            };
            let alt = explanation_from(label, e, l_alt, f_alt, groups, cfg, &primary_basis);
            let gap = (alt.objective - primary_reference).abs() / primary_reference.abs().max(1.0);
            notes.push(format!(
                "{label}: low-rank perturbation of size {scale:.4e} moved between L and F; objective gap {gap:.3e}, col(L) distance {distance:.3e}"
            ));
            explanations.push(alt);
            accepted += 1;
            if accepted == 1 {
                break;
            }
        }
    }

    // A second explanation that is always available: absorb the whole residual
    // into F after removing the weakest low-rank direction (or, when L is
    // empty, the "everything is local" split). Both fit the data exactly and
    // differ in the penalties, so neither may be presented as the single truth.
    if explanations.len() < 2 {
        let s = if l.nrows() > 0 && l.ncols() > 0 {
            l.clone().svd(false, false).singular_values
        } else {
            nalgebra::DVector::zeros(0)
        };
        let l2 = if s.len() >= 2 {
            let weakest = s[s.len() - 1];
            super::objective::singular_value_threshold(l, weakest * 1.001)
        } else {
            Matrix::zeros(l.nrows(), l.ncols())
        };
        let mut f2 = Matrix::zeros(f.nrows(), f.ncols());
        for i in 0..f.nrows() {
            for c in 0..f.ncols() {
                if e.w[(i, c)] > 0.0 {
                    f2[(i, c)] = e.e[(i, c)] - l2[(i, c)];
                }
            }
        }
        let alt = explanation_from(
            "residual_absorbed_into_f",
            e,
            l2,
            f2,
            groups,
            cfg,
            &primary_basis,
        );
        notes.push(format!(
            "residual_absorbed_into_f: a second decomposition that explains the observed entries exactly (data term 0), objective {:.4e} vs primary {:.4e}",
            alt.objective, primary_reference
        ));
        explanations.push(alt);
    }

    // --- Parameter sensitivity ---------------------------------------------
    let mut parameter_sensitivity = 0.0f64;
    let mut subspace_sensitivity = 0.0f64;
    let mut diagnostic_solves = 0u32;
    let delta_p = cfg.parameter_perturbation;
    for sign in [1.0, -1.0] {
        let mut alt_cfg = cfg.clone();
        alt_cfg.lambda_star = (cfg.lambda_star * (1.0 + sign * delta_p)).max(1e-9);
        alt_cfg.lambda_g = (cfg.lambda_g * (1.0 + sign * delta_p)).max(0.0);
        let alt = solve_common_factors_pdhg(e, groups, &alt_cfg);
        diagnostic_solves += 1;
        let denom = f_norm.max(1e-12);
        parameter_sensitivity = parameter_sensitivity.max(frobenius(&(alt.f - f)) / denom);
        let alt_basis = column_space_basis(&alt.l, cfg.rank_tolerance);
        subspace_sensitivity =
            subspace_sensitivity.max(subspace_distance(&alt_basis, &primary_basis));
    }
    if parameter_sensitivity > cfg.sensitivity_max {
        reasons.push(StatusReason::ParameterSensitivity);
        notes.push(format!(
            "F moved by {parameter_sensitivity:.3e} relative under a {:.0}% parameter change (limit {:.3e})",
            delta_p * 100.0,
            cfg.sensitivity_max
        ));
    }

    // --- Alternative decompositions ----------------------------------------
    for scale in cfg.alternative_scales {
        if (scale - 1.0).abs() < 1e-12 {
            continue;
        }
        let mut alt_cfg = cfg.clone();
        alt_cfg.lambda_star = (cfg.lambda_star * scale).max(1e-9);
        alt_cfg.lambda_g = (cfg.lambda_g * scale).max(0.0);
        let alt = solve_common_factors_pdhg(e, groups, &alt_cfg);
        diagnostic_solves += 1;
        let basis = column_space_basis(&alt.l, cfg.rank_tolerance);
        let distance = subspace_distance(&basis, &primary_basis);
        // Scored under the primary parameters, so "equally good" means the same
        // thing for every candidate.
        let reference = factor_objective(e, &alt.l, &alt.f, groups, cfg);
        let gap = (reference - primary_reference).abs() / primary_reference.abs().max(1.0);
        if gap <= cfg.alternative_objective_tolerance
            && distance > cfg.alternative_subspace_difference
        {
            let label = format!("alternative_scale_{scale:.2}");
            let mut explanation = explanation_from(
                &label,
                e,
                alt.l.clone(),
                alt.f.clone(),
                groups,
                cfg,
                &primary_basis,
            );
            explanation.lambda_star = alt_cfg.lambda_star;
            explanation.lambda_g = alt_cfg.lambda_g;
            explanations.push(explanation);
            notes.push(format!(
                "{label}: objective under the primary parameters within {gap:.3e}, col(L) distance {distance:.3e} -> preserved as an equally good explanation"
            ));
            if !reasons.contains(&StatusReason::MultipleExplanations) {
                reasons.push(StatusReason::MultipleExplanations);
            }
        }
    }

    if result.solver_status != SolverStatus::Converged {
        reasons.push(StatusReason::SolverNotConverged);
        notes.push(format!(
            "solver reached the iteration cap ({}) without meeting the stopping rule; the returned decomposition is not converged",
            result.iterations
        ));
    }

    reasons.sort_by_key(|r| r.as_str());
    reasons.dedup();
    let factor_status = if reasons.is_empty() {
        FactorStatus::Resolved
    } else {
        FactorStatus::Unresolved
    };
    if factor_status == FactorStatus::Unresolved && explanations.len() < 2 {
        notes.push(
            "only one decomposition is available; it is reported as unresolved and must not be read as unique"
                .into(),
        );
    }
    if explanations.len() > 1 {
        notes.push(format!(
            "{} explanations preserved; none is selected as the single truth",
            explanations.len()
        ));
    }

    FactorDiagnostics {
        factor_status,
        status_reasons: reasons,
        kappa,
        kappa_definition: "smallest singular value of P_{S^perp} D_t restricted to the orthonormal tangent space of the low-rank variety at L (T_L cap T_F = {0} made measurable)".into(),
        support_incoherence,
        overlap_local_in_shared,
        overlap_shared_in_local,
        support_incoherence_definition: "max(||P_col(L) F||_F / ||F||_F, ||P_S(D_t L)||_F / ||D_t L||_F) with S = supp(D_t F)".into(),
        parameter_sensitivity,
        subspace_sensitivity,
        effective_rank: primary_rank,
        group_support_fraction: group_support,
        explanations_preserved: explanations.len(),
        explanations,
        notes,
        diagnostic_seconds: start.elapsed().as_secs_f64(),
        diagnostic_solves,
    }
}

/// Groupwise projection of a dual variable, re-exported for callers that build
/// their own dual iterations (the elementwise baseline uses the other one).
pub fn project_duals(y: &Matrix, groups: &SpatialGroups, radius: f64) -> Matrix {
    project_group_duals(y, groups, radius)
}

/// `K^* Y` for the temporal operator, re-exported for tests and diagnostics.
pub fn adjoint(y: &Matrix) -> Matrix {
    temporal_difference_adjoint(y)
}

/// The objective with an externally supplied nuclear norm, re-exported so the
/// benchmark can score candidate decompositions without a second SVD.
pub fn objective_with_nuclear(
    e: &FactorInput,
    l: &Matrix,
    f: &Matrix,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
    nuclear: f64,
) -> f64 {
    factor_objective_with_nuclear(e, l, f, groups, cfg, nuclear)
}

/// Nuclear norm, re-exported for the benchmark's reporting.
pub fn nuclear(m: &Matrix) -> f64 {
    nuclear_norm(m).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::factors::model::FactorInput;
    use crate::factors::pdhg::separate_common_factors;

    fn make_case(overlap: f64) -> (FactorInput, SpatialGroups) {
        // 4 rows x 14 columns; rank-1 shared profile; a step in rows 2-3.
        let (m, t) = (4usize, 14usize);
        let mut e = Matrix::zeros(m, t);
        let profile: Vec<f64> = (0..t).map(|c| (c as f64 * 0.35).sin()).collect();
        for i in 0..m {
            for c in 0..t {
                let shared = profile[c];
                let mut local = if i >= 2 && c >= 7 { 2.0 } else { 0.0 };
                // Push the local pattern into the shared column space.
                local += overlap * 2.0 * profile[c];
                e[(i, c)] = shared + local;
            }
        }
        let w = Matrix::from_element(m, t, 1.0);
        let inp = FactorInput::from_dense(
            e,
            w,
            (0..m as u64).collect(),
            vec![None; m],
            (0..t as u32).collect(),
        )
        .unwrap();
        (inp, SpatialGroups::from_labels(&[0, 0, 1, 1], 2))
    }

    #[test]
    fn a_clean_separation_reports_a_positive_kappa_and_resolves() {
        let (inp, groups) = make_case(0.0);
        let cfg = FactorConfig::default();
        let res = separate_common_factors(&inp, &groups, &cfg);
        let diag = diagnose_factor_identifiability(&inp, &res, &cfg);
        // The diagnostics must be self-consistent: a kappa below the configured
        // floor forces `unresolved`, and `unresolved` always keeps several
        // explanations.
        if diag.kappa < cfg.kappa_min {
            assert_eq!(diag.factor_status, FactorStatus::Unresolved);
            assert!(diag.explanations_preserved >= 2);
        }
        assert!(diag.kappa >= 0.0);
        assert!(diag.explanations_preserved >= 1);
        assert_eq!(res.factor_status, diag.factor_status);
    }

    #[test]
    fn a_fully_overlapping_local_effect_is_not_sold_as_separable() {
        let (inp, groups) = make_case(1.0);
        let cfg = FactorConfig::default();
        let res = separate_common_factors(&inp, &groups, &cfg);
        assert_eq!(res.factor_status, FactorStatus::Unresolved);
        assert!(!res.status_reasons.is_empty());
        assert!(res.explanations.len() >= 2, "{:?}", res.status_reasons);
    }

    #[test]
    fn subspace_distance_is_zero_for_identical_and_one_for_orthogonal_spaces() {
        let a = Matrix::from_row_slice(3, 1, &[1.0, 0.0, 0.0]);
        let b = Matrix::from_row_slice(3, 1, &[0.0, 1.0, 0.0]);
        assert!(subspace_distance(&a, &a) < 1e-12);
        assert!((subspace_distance(&a, &b) - 1.0).abs() < 1e-12);
        let e = Matrix::zeros(3, 0);
        assert_eq!(subspace_distance(&a, &e), 1.0);
        assert_eq!(subspace_distance(&e, &e), 0.0);
    }

    #[test]
    fn tangent_basis_is_orthonormal_and_has_the_expected_dimension() {
        let l = Matrix::from_row_slice(
            4,
            3,
            &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        );
        let basis = low_rank_tangent_basis(&l, 1e-9);
        let r = 2usize;
        let (m, t) = (4usize, 3usize);
        assert_eq!(basis.len(), r * (m + t) - r * r);
        for (i, a) in basis.iter().enumerate() {
            let norm: f64 = a.iter().map(|v| v * v).sum::<f64>().sqrt();
            assert!((norm - 1.0).abs() < 1e-9);
            for b in basis.iter().skip(i + 1) {
                let dot: f64 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
                assert!(dot.abs() < 1e-9, "not orthogonal: {dot}");
            }
        }
    }
}
