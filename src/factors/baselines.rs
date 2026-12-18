//! The comparison baselines required by handoff §6.4.
//!
//! Four baselines run against the selected solver, all on the same matrix, the
//! same weights and the same `lambda_*` unless stated:
//!
//! 1. **Measured nuisance regression** — a control, not hidden learner
//!    knowledge: when a nuisance variable (for example known camera/platform
//!    motion) is genuinely *observed*, each row is regressed on it and the
//!    fitted part is reported as `L`. This is the honest best case, and it is
//!    only available when the nuisance is measured.
//! 2. **Low-rank only** — `min 0.5||W⊙(E-L)||_F^2 + lambda_*||L||_*` by
//!    proximal gradient with the same SVT, `F = 0`.
//! 3. **Low-rank plus elementwise sparse** — the same Condat-Vu iteration as
//!    the selected solver with `K = I` and an elementwise `l1` ball on the dual
//!    (`lambda_1 = baseline_elementwise_ratio * lambda_*`).
//! 4. **No factor separation** — `L = F = 0`: the change matrix is used as it
//!    is. Its reconstruction error is 1 by construction and it has no
//!    absorption metrics; it is the reference point that shows what the other
//!    methods buy.
//!
//! The elementwise baseline is a *standard* low-rank-plus-sparse model, not a
//! tuned one: its `lambda_1` is tied to `lambda_*` by a declared ratio, and
//! that ratio is reported with every result. A tuned `lambda_1` would make the
//! comparison flattering to the baseline and is deliberately not done here.

use super::model::{FactorConfig, FactorInput, Matrix, SolverStatus, SpatialGroups};
use super::objective::{
    factor_objective_with_nuclear, group_temporal_norm, singular_value_threshold_with_cost,
    smooth_part, temporal_difference,
};
use super::pdhg::{solve_with_penalty, DualPenalty};
use serde::{Deserialize, Serialize};
use std::time::Instant;

/// An observed nuisance series: `k` measured variables over the same columns as
/// `E`. Row 0 of `values` is the first nuisance variable.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NuisanceSeries {
    pub labels: Vec<String>,
    #[serde(with = "super::model::matrix_serde")]
    pub values: Matrix,
}

/// One baseline's output.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineOutput {
    pub method: String,
    #[serde(with = "super::model::matrix_serde")]
    pub l: Matrix,
    #[serde(with = "super::model::matrix_serde")]
    pub f: Matrix,
    pub iterations: u32,
    pub seconds: f64,
    pub objective: f64,
    pub reconstruction_error: f64,
    pub solver_status: SolverStatus,
    pub note: String,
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

/// Baseline 4: no separation at all.
pub fn no_separation(
    e: &FactorInput,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
) -> BaselineOutput {
    let l = Matrix::zeros(e.rows(), e.cols());
    let f = Matrix::zeros(e.rows(), e.cols());
    BaselineOutput {
        method: "no_separation".into(),
        objective: factor_objective_with_nuclear(e, &l, &f, groups, cfg, 0.0),
        reconstruction_error: reconstruction_error(e, &l, &f),
        l,
        f,
        iterations: 0,
        seconds: 0.0,
        solver_status: SolverStatus::Converged,
        note: "L = F = 0: the change matrix is used unfactored".into(),
    }
}

/// Baseline 1: regression on a genuinely observed nuisance variable.
///
/// Each row is regressed on `[1, u]` with that row's weights; the fitted part is
/// `L` and the weighted residual is `F`. The reconstruction error is therefore
/// zero on observed entries by construction — that is exactly why this is a
/// control and not a competitor: it only works when the nuisance is measured.
pub fn nuisance_regression(
    e: &FactorInput,
    nuisance: &NuisanceSeries,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
) -> BaselineOutput {
    let start = Instant::now();
    let (m, t) = e.e.shape();
    let k = nuisance.values.nrows();
    if nuisance.values.ncols() != t {
        return BaselineOutput {
            method: "measured_nuisance_regression".into(),
            l: Matrix::zeros(m, t),
            f: Matrix::zeros(m, t),
            iterations: 0,
            seconds: 0.0,
            objective: f64::NAN,
            reconstruction_error: f64::NAN,
            solver_status: SolverStatus::InvalidSetup,
            note: format!(
                "nuisance series has {} columns, matrix has {t}",
                nuisance.values.ncols()
            ),
        };
    }
    let mut l = Matrix::zeros(m, t);
    let mut f = Matrix::zeros(m, t);
    for i in 0..m {
        // Weighted normal equations for [1, u_1 .. u_k].
        let p = k + 1;
        let mut a = Matrix::zeros(p, p);
        let mut b = Matrix::zeros(p, 1);
        let mut design = vec![vec![0.0; p]; t];
        for c in 0..t {
            design[c][0] = 1.0;
            for j in 0..k {
                design[c][j + 1] = nuisance.values[(j, c)];
            }
        }
        for c in 0..t {
            let w = e.w[(i, c)];
            if w == 0.0 {
                continue;
            }
            for r in 0..p {
                for s in 0..p {
                    a[(r, s)] += w * design[c][r] * design[c][s];
                }
                b[(r, 0)] += w * design[c][r] * e.e[(i, c)];
            }
        }
        // Ridge on the normal equations only for numerical safety.
        for r in 0..p {
            a[(r, r)] += 1e-10;
        }
        let beta = match a.lu().solve(&b) {
            Some(x) => x,
            None => {
                return BaselineOutput {
                    method: "measured_nuisance_regression".into(),
                    l: Matrix::zeros(m, t),
                    f: Matrix::zeros(m, t),
                    iterations: 0,
                    seconds: start.elapsed().as_secs_f64(),
                    objective: f64::NAN,
                    reconstruction_error: f64::NAN,
                    solver_status: SolverStatus::InvalidSetup,
                    note: "normal equations were singular".into(),
                }
            }
        };
        for c in 0..t {
            let mut fitted = 0.0;
            for r in 0..p {
                fitted += design[c][r] * beta[(r, 0)];
            }
            l[(i, c)] = fitted;
            f[(i, c)] = if e.w[(i, c)] > 0.0 {
                e.e[(i, c)] - fitted
            } else {
                0.0
            };
        }
    }
    let objective =
        factor_objective_with_nuclear(e, &l, &f, groups, cfg, super::objective::nuclear_norm(&l).0);
    BaselineOutput {
        method: "measured_nuisance_regression".into(),
        reconstruction_error: reconstruction_error(e, &l, &f),
        l,
        f,
        iterations: 1,
        seconds: start.elapsed().as_secs_f64(),
        objective,
        solver_status: SolverStatus::Converged,
        note: format!(
            "weighted least squares on {} observed nuisance variable(s); the residual is F, so the data term is zero on observed entries",
            k
        ),
    }
}

/// Baseline 2: low-rank only, by proximal gradient with the same SVT.
pub fn low_rank_only(
    e: &FactorInput,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
) -> BaselineOutput {
    let start = Instant::now();
    let (m, t) = e.e.shape();
    let mut l = Matrix::zeros(m, t);
    let f = Matrix::zeros(m, t);
    // Lipschitz constant of the data term in L is max W^2 <= 1.
    let lh = e.w.iter().fold(0.0f64, |acc, v| acc.max(v * v)).max(1e-12);
    let step = 0.9 / lh;
    let mut previous = factor_objective_with_nuclear(e, &l, &f, groups, cfg, 0.0);
    let mut iterations = 0;
    let mut status = SolverStatus::MaxIterations;
    let mut nuclear = 0.0;
    for k in 0..cfg.baseline_low_rank_iterations {
        iterations = k + 1;
        let mut grad = Matrix::zeros(m, t);
        for i in 0..m {
            for c in 0..t {
                let w = e.w[(i, c)];
                grad[(i, c)] = w * w * (l[(i, c)] - e.e[(i, c)]);
            }
        }
        let trial = &l - &grad * step;
        let (new_l, cost) =
            singular_value_threshold_with_cost(&trial, step * cfg.lambda_star, cfg.rank_tolerance);
        nuclear = cost.nuclear_norm;
        l = new_l;
        let objective = factor_objective_with_nuclear(e, &l, &f, groups, cfg, nuclear);
        let rel = (objective - previous).abs() / previous.abs().max(1.0);
        previous = objective;
        if rel <= cfg.tol_objective {
            status = SolverStatus::Converged;
            break;
        }
    }
    BaselineOutput {
        method: "low_rank_only".into(),
        objective: previous,
        reconstruction_error: reconstruction_error(e, &l, &f),
        l,
        f,
        iterations,
        seconds: start.elapsed().as_secs_f64(),
        solver_status: status,
        note: "proximal gradient on L with F fixed at 0; same lambda_* and the same SVT".into(),
    }
}

/// Baseline 3: low-rank plus elementwise sparse, through the shared iteration.
pub fn low_rank_plus_elementwise_sparse(
    e: &FactorInput,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
) -> BaselineOutput {
    let start = Instant::now();
    let lambda_1 = cfg.baseline_elementwise_ratio * cfg.lambda_star;
    let result = solve_with_penalty(e, groups, cfg, DualPenalty::Elementwise, lambda_1);
    let recon = reconstruction_error(e, &result.l, &result.f);
    BaselineOutput {
        method: "low_rank_plus_elementwise_sparse".into(),
        l: result.l,
        f: result.f,
        iterations: result.iterations,
        seconds: start.elapsed().as_secs_f64(),
        objective: result.objective,
        reconstruction_error: recon,
        solver_status: result.solver_status,
        note: format!(
            "same Condat-Vu iteration with K = I and an elementwise l1 ball of radius lambda_1 = {lambda_1:.4} (ratio {:.2} x lambda_*)",
            cfg.baseline_elementwise_ratio
        ),
    }
}

/// Absorption of the true local component into `L` (only computable when ground
/// truth exists): `||P_col(L) F_true||_F / ||F_true||_F`.
pub fn false_absorption_into_l(l: &Matrix, f_true: &Matrix, rank_tolerance: f64) -> f64 {
    let basis = super::diagnostics::column_space_basis(l, rank_tolerance);
    let denom = f_true.norm();
    if denom <= 0.0 {
        return 0.0;
    }
    (super::diagnostics::energy_in_column_space(f_true, &basis) / denom).clamp(0.0, 1.0)
}

/// Absorption of the true shared component into `F`: the share of `D_t L_true`'s
/// innovation energy that lands on the local component's support,
/// `||P_S(D_t L_true)||_F / ||D_t L_true||_F`.
pub fn false_absorption_into_f(f: &Matrix, l_true: &Matrix, support_tolerance: f64) -> f64 {
    let innovation_f = temporal_difference(f);
    let innovation_l = temporal_difference(l_true);
    let denom = innovation_l.norm();
    if denom <= 0.0 {
        return 0.0;
    }
    let vmax = innovation_f.iter().fold(0.0f64, |acc, v| acc.max(v.abs()));
    if vmax <= 0.0 {
        return 0.0;
    }
    let mut inside = 0.0;
    for i in 0..innovation_l.nrows() {
        for c in 0..innovation_l.ncols() {
            if innovation_f[(i, c)].abs() > support_tolerance * vmax {
                let v = innovation_l[(i, c)];
                inside += v * v;
            }
        }
    }
    (inside.sqrt() / denom).clamp(0.0, 1.0)
}

/// Group-sparsity of a fitted component, for the report: the number of groups
/// whose temporal innovation is non-zero.
pub fn active_groups(f: &Matrix, groups: &SpatialGroups, tolerance: f64) -> usize {
    let innovation = temporal_difference(f);
    let mut count = 0;
    for g in 0..groups.n_groups() {
        let mut energy = 0.0;
        for row in groups.group_rows(g) {
            if *row >= innovation.nrows() {
                continue;
            }
            for c in 0..innovation.ncols() {
                energy += innovation[(*row, c)] * innovation[(*row, c)];
            }
        }
        if energy.sqrt() > tolerance {
            count += 1;
        }
    }
    count
}

/// The group term of a component, exposed for the report.
pub fn group_term(f: &Matrix, groups: &SpatialGroups, cfg: &FactorConfig) -> f64 {
    cfg.lambda_g * group_temporal_norm(&temporal_difference(f), groups)
}

/// The smooth part of the objective at a candidate decomposition.
pub fn data_and_ridge(e: &FactorInput, l: &Matrix, f: &Matrix, cfg: &FactorConfig) -> f64 {
    smooth_part(e, l, f, cfg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::factors::model::FactorInput;

    fn case() -> (FactorInput, SpatialGroups, NuisanceSeries) {
        let (m, t) = (4usize, 16usize);
        let u: Vec<f64> = (0..t).map(|c| (c as f64 * 0.3).sin()).collect();
        let mut e = Matrix::zeros(m, t);
        for i in 0..m {
            for c in 0..t {
                let shared = u[c] * (1.0 + 0.2 * i as f64);
                let local = if i == 3 && c > 8 { 1.5 } else { 0.0 };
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
        let nuisance = NuisanceSeries {
            labels: vec!["platform_motion".into()],
            values: Matrix::from_row_slice(1, t, &u),
        };
        (inp, SpatialGroups::from_labels(&[0, 0, 1, 1], 2), nuisance)
    }

    #[test]
    fn measured_nuisance_regression_removes_the_observed_component() {
        let (inp, groups, nuisance) = case();
        let cfg = FactorConfig::default();
        let out = nuisance_regression(&inp, &nuisance, &groups, &cfg);
        assert_eq!(out.solver_status, SolverStatus::Converged);
        assert!(out.reconstruction_error < 1e-9);
        // On a row without a local change the observed nuisance is removed
        // exactly; on the row with the local step the step survives in F
        // (attenuated, because the regression also absorbs part of it into the
        // nuisance fit: this is a control, not an oracle).
        assert!(out.f[(0, 15)].abs() < 1e-6, "{}", out.f[(0, 15)]);
        // The local-change row keeps a residual the quiet rows do not have.
        let local: f64 = (0..16).map(|c| out.f[(3, c)].abs()).sum();
        let quiet: f64 = (0..16).map(|c| out.f[(0, c)].abs()).sum();
        assert!(local > quiet + 0.5, "local {local} quiet {quiet}");
    }

    #[test]
    fn no_separation_has_reconstruction_error_one() {
        let (inp, groups, _) = case();
        let out = no_separation(&inp, &groups, &FactorConfig::default());
        assert!((out.reconstruction_error - 1.0).abs() < 1e-12);
    }

    #[test]
    fn low_rank_only_fits_the_shared_part_and_leaves_the_local_step_in_the_residual() {
        let (inp, groups, _) = case();
        let out = low_rank_only(&inp, &groups, &FactorConfig::default());
        assert!(
            out.reconstruction_error < 0.6,
            "{}",
            out.reconstruction_error
        );
        assert!(out.f.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn absorption_metrics_are_bounded_and_meaningful() {
        let (inp, groups, _) = case();
        let cfg = FactorConfig::default();
        let out = low_rank_plus_elementwise_sparse(&inp, &groups, &cfg);
        let f_true = {
            let mut m = Matrix::zeros(4, 16);
            for c in 9..16 {
                m[(3, c)] = 1.5;
            }
            m
        };
        let a = false_absorption_into_l(&out.l, &f_true, cfg.rank_tolerance);
        assert!((0.0..=1.0).contains(&a));
        let b = false_absorption_into_f(&out.f, &inp.e, 1e-9);
        assert!((0.0..=1.0).contains(&b));
        assert!(active_groups(&out.f, &groups, 1e-9) >= 1);
    }
}
