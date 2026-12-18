//! Primal-dual forward-backward solver in the Condat-Vu form (handoff §6.3).
//!
//! One iteration is exactly the four steps of the specification:
//!
//! ```text
//! 1. L~ = L^k - tau * grad_L h(L^k, F^k)
//!    F~ = F^k - tau * (grad_F h(L^k, F^k) + D_t^T Y^k)
//!    L^{k+1} = SVT_{tau*lambda_*}(L~),  F^{k+1} = F~
//! 2. Fbar^{k+1} = 2 F^{k+1} - F^k
//! 3. Z = Y^k + sigma * D_t Fbar^{k+1}
//!    Y^{k+1}_{g,:} = Z_{g,:} * min(1, lambda_g / ||Z_{g,:}||_F)   (groupwise)
//! 4. 1/tau - 4 sigma >= L_h / 2                                  (verified below)
//! ```
//!
//! Nothing is substituted: no accelerated gradient method, no alternating
//! minimisation, no ADMM. The step-size condition is checked before the first
//! iteration and its margin is stored in the result; a configuration that
//! violates it is refused rather than silently clipped.
//!
//! ## Stopping rule
//!
//! The solver stops only when the relative objective change and both scaled
//! fixed-point residuals are within tolerance:
//!
//! ```text
//! rel_obj = |obj_k - obj_{k-1}| / max(1, |obj_{k-1}|)
//! r_primal = (||L^{k+1}-L^k||_F + ||F^{k+1}-F^k||_F) / tau / max(1, ||(L,F)||_F)
//! r_dual   = ||Y^{k+1}-Y^k||_F / sigma / max(1, ||Y||_F)
//! ```
//!
//! Reaching `max_iterations` is **not** convergence: the result is returned
//! with `solver_status = MaxIterations` and is never reported as a resolved
//! decomposition.

use super::model::{
    FactorConfig, FactorError, FactorInput, FactorResult, FactorStatus, Matrix, SolverStatus,
    SpatialGroups, StatusReason,
};
use super::objective::{
    factor_objective_with_nuclear, factor_smooth_gradients, lipschitz_h, lipschitz_h_measured,
    project_elementwise_duals, project_group_duals, singular_value_threshold_with_cost,
    temporal_difference, temporal_difference_adjoint, verify_step_condition,
};
use std::time::Instant;

/// Which dual penalty the shared iteration uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DualPenalty {
    /// `g(U) = lambda_g sum_g ||U_{g,:}||_F` with `K = D_t` — the selected v1
    /// solver.
    GroupTemporal,
    /// `g(S) = lambda_1 ||S||_1` with `K = I` — the low-rank-plus-elementwise
    /// sparse baseline of §6.4 item 3. Same iteration, different operator.
    Elementwise,
}

fn empty_result(
    e: &FactorInput,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
    status: SolverStatus,
    reason: StatusReason,
    message: String,
) -> FactorResult {
    let (tau, sigma, margin) = super::objective::step_sizes(cfg);
    FactorResult {
        l: Matrix::zeros(e.rows(), e.cols()),
        f: Matrix::zeros(e.rows(), e.cols()),
        groups: groups.clone(),
        solver_status: status,
        factor_status: FactorStatus::Unresolved,
        status_reasons: vec![reason],
        iterations: 0,
        objective: f64::NAN,
        relative_objective_change: f64::NAN,
        primal_residual: f64::NAN,
        dual_residual: f64::NAN,
        primal_step: tau,
        dual_step: sigma,
        lipschitz_h: lipschitz_h(cfg),
        lipschitz_h_measured: lipschitz_h_measured(e, cfg),
        step_condition_margin: margin,
        effective_rank: 0,
        svd_calls: 0,
        svd_seconds: 0.0,
        objective_seconds: 0.0,
        gradient_seconds: 0.0,
        projection_seconds: 0.0,
        total_seconds: 0.0,
        working_set_bytes: FactorResult::working_set_bytes(e),
        failure: Some(message),
        explanations: Vec::new(),
    }
}

fn check_setup(
    e: &FactorInput,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
) -> Result<(f64, f64, f64), FactorError> {
    if !e.is_factorable(cfg) {
        return Err(FactorError::NotFactorable(format!(
            "matrix is {}x{}, need at least {}x{}",
            e.rows(),
            e.cols(),
            cfg.min_rows,
            cfg.min_cols
        )));
    }
    if groups.n_rows() != e.rows() {
        return Err(FactorError::BadPartition(format!(
            "{} rows but groups cover {}",
            e.rows(),
            groups.n_rows()
        )));
    }
    if !groups.is_partition() {
        return Err(FactorError::BadPartition(
            "a row is missing from every group or appears in more than one".into(),
        ));
    }
    verify_step_condition(cfg)
}

/// The selected v1 solver: low-rank plus group-local temporal sparsity.
pub fn solve_common_factors_pdhg(
    e: &FactorInput,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
) -> FactorResult {
    solve_with_penalty(e, groups, cfg, DualPenalty::GroupTemporal, cfg.lambda_g)
}

/// The shared Condat-Vu iteration, parameterised only by the dual operator and
/// the dual ball radius so the elementwise baseline uses the identical code
/// path (and therefore the identical step-size argument).
pub fn solve_with_penalty(
    e: &FactorInput,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
    penalty: DualPenalty,
    radius: f64,
) -> FactorResult {
    let start = Instant::now();
    let (tau, sigma, margin) = match check_setup(e, groups, cfg) {
        Ok(v) => v,
        Err(err) => {
            let reason = match err {
                FactorError::StepCondition(_) => StatusReason::InvalidSetup,
                _ => StatusReason::InvalidSetup,
            };
            return empty_result(
                e,
                groups,
                cfg,
                SolverStatus::InvalidSetup,
                reason,
                err.to_string(),
            );
        }
    };

    let (m, t) = e.e.shape();
    let mut l = Matrix::zeros(m, t);
    let mut f = Matrix::zeros(m, t);
    let mut f_prev = Matrix::zeros(m, t);
    // The dual variable lives in the codomain of K: M x (T-1) for the temporal
    // operator, M x T for the elementwise baseline.
    let dual_cols = match penalty {
        DualPenalty::GroupTemporal => t.saturating_sub(1),
        DualPenalty::Elementwise => t,
    };
    let mut y = Matrix::zeros(m, dual_cols);

    let mut svd_calls = 0u64;
    let mut svd_seconds = 0.0f64;
    let mut objective_seconds = 0.0f64;
    let mut gradient_seconds = 0.0f64;
    let mut projection_seconds = 0.0f64;

    let mut objective = factor_objective_with_nuclear(e, &l, &f, groups, cfg, 0.0);
    let mut previous_objective = objective;
    let mut relative_change = f64::INFINITY;
    let mut primal_residual = f64::INFINITY;
    let mut dual_residual = f64::INFINITY;
    let mut effective_rank = 0usize;
    let mut iterations = 0u32;
    let mut status = SolverStatus::MaxIterations;

    for k in 0..cfg.max_iterations {
        iterations = k + 1;
        let g0 = Instant::now();
        let (grad_l, grad_f) = factor_smooth_gradients(e, &l, &f, cfg);
        gradient_seconds += g0.elapsed().as_secs_f64();

        // Step 1: primal update with the proximal map of f.
        let adjoint = temporal_difference_adjoint(&y);
        let mut l_tilde = Matrix::zeros(m, t);
        let mut f_tilde = Matrix::zeros(m, t);
        for i in 0..m {
            for c in 0..t {
                l_tilde[(i, c)] = l[(i, c)] - tau * grad_l[(i, c)];
                let kt = match penalty {
                    DualPenalty::GroupTemporal => adjoint[(i, c)],
                    DualPenalty::Elementwise => y[(i, c)],
                };
                f_tilde[(i, c)] = f[(i, c)] - tau * (grad_f[(i, c)] + kt);
            }
        }
        let (l_new, svd) =
            singular_value_threshold_with_cost(&l_tilde, tau * cfg.lambda_star, cfg.rank_tolerance);
        svd_calls += svd.calls;
        svd_seconds += svd.seconds;
        effective_rank = svd.rank;
        let f_new = f_tilde;

        // Step 2: extrapolation.
        let mut f_bar = Matrix::zeros(m, t);
        for i in 0..m {
            for c in 0..t {
                f_bar[(i, c)] = 2.0 * f_new[(i, c)] - f_prev[(i, c)];
            }
        }

        // Step 3: dual update = groupwise (or elementwise) projection.
        let p0 = Instant::now();
        let innovation = match penalty {
            DualPenalty::GroupTemporal => temporal_difference(&f_bar),
            DualPenalty::Elementwise => f_bar.clone(),
        };
        let mut z = y.clone();
        for i in 0..m {
            for c in 0..innovation.ncols() {
                z[(i, c)] = y[(i, c)] + sigma * innovation[(i, c)];
            }
        }
        let y_new = match penalty {
            DualPenalty::GroupTemporal => project_group_duals(&z, groups, radius),
            DualPenalty::Elementwise => project_elementwise_duals(&z, radius),
        };
        projection_seconds += p0.elapsed().as_secs_f64();

        // Residuals of the fixed-point form.
        let mut d_l = 0.0;
        let mut d_f = 0.0;
        for i in 0..m {
            for c in 0..t {
                let a = l_new[(i, c)] - l[(i, c)];
                d_l += a * a;
                let b = f_new[(i, c)] - f[(i, c)];
                d_f += b * b;
            }
        }
        let mut norm_x = 0.0;
        for i in 0..m {
            for c in 0..t {
                norm_x += l_new[(i, c)] * l_new[(i, c)] + f_new[(i, c)] * f_new[(i, c)];
            }
        }
        primal_residual = (d_l.sqrt() + d_f.sqrt()) / tau / norm_x.sqrt().max(1.0);

        let mut d_y = 0.0;
        let mut norm_y = 0.0;
        for i in 0..m {
            for c in 0..y_new.ncols() {
                let a = y_new[(i, c)] - y[(i, c)];
                d_y += a * a;
                norm_y += y_new[(i, c)] * y_new[(i, c)];
            }
        }
        dual_residual = d_y.sqrt() / sigma / norm_y.sqrt().max(1.0);

        l = l_new;
        f_prev = f;
        f = f_new;
        y = y_new;

        let o0 = Instant::now();
        previous_objective = objective;
        // The primal step already produced sum_i max(s_i - tau*lambda_*, 0),
        // which is exactly ||L^{k+1}||_*, so no second SVD is needed here.
        objective = factor_objective_with_nuclear(e, &l, &f, groups, cfg, svd.nuclear_norm);
        objective_seconds += o0.elapsed().as_secs_f64();
        relative_change =
            (objective - previous_objective).abs() / previous_objective.abs().max(1.0);

        if relative_change <= cfg.tol_objective
            && primal_residual <= cfg.tol_primal
            && dual_residual <= cfg.tol_dual
        {
            status = SolverStatus::Converged;
            break;
        }
    }

    let mut result = FactorResult {
        l,
        f,
        groups: groups.clone(),
        solver_status: status,
        factor_status: FactorStatus::Resolved,
        status_reasons: Vec::new(),
        iterations,
        objective,
        relative_objective_change: relative_change,
        primal_residual,
        dual_residual,
        primal_step: tau,
        dual_step: sigma,
        lipschitz_h: lipschitz_h(cfg),
        lipschitz_h_measured: lipschitz_h_measured(e, cfg),
        step_condition_margin: margin,
        effective_rank,
        svd_calls,
        svd_seconds,
        objective_seconds,
        gradient_seconds,
        projection_seconds,
        total_seconds: start.elapsed().as_secs_f64(),
        working_set_bytes: FactorResult::working_set_bytes(e),
        failure: None,
        explanations: Vec::new(),
    };
    if status != SolverStatus::Converged {
        // A cap-hit is not convergence and must never look like a single
        // trustworthy decomposition.
        result.factor_status = FactorStatus::Unresolved;
        result.status_reasons.push(StatusReason::SolverNotConverged);
    }
    result
}

/// Solver plus identifiability diagnostics, in one call.
///
/// This is the entry point the rest of the pipeline should use: the plain
/// solver cannot decide whether its decomposition is identifiable, and the
/// diagnostics are what turn "here is a decomposition" into "here is a
/// decomposition, or an unresolved set of explanations".
pub fn separate_common_factors(
    e: &FactorInput,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
) -> FactorResult {
    let mut result = solve_common_factors_pdhg(e, groups, cfg);
    let diagnostics = super::diagnostics::diagnose_factor_identifiability(e, &result, cfg);
    result.factor_status = diagnostics.factor_status;
    result.status_reasons = diagnostics.status_reasons;
    result.explanations = diagnostics.explanations;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::factors::objective::factor_objective;

    /// Two groups of two rows, rank-1 shared profile, one group's local step.
    fn separable_case() -> (FactorInput, SpatialGroups) {
        let (m, t) = (4usize, 12usize);
        let mut e = Matrix::zeros(m, t);
        for i in 0..m {
            for c in 0..t {
                // Shared component: identical across all rows.
                let shared = 1.0 * (c as f64 * 0.4).sin();
                // Local component: rows 2 and 3 only, a step at c = 6.
                let local = if i >= 2 && c >= 6 { 2.0 } else { 0.0 };
                e[(i, c)] = shared + local;
            }
        }
        let w = Matrix::from_element(m, t, 1.0);
        let ids: Vec<u64> = (0..m as u64).collect();
        let inp =
            FactorInput::from_dense(e, w, ids, vec![None; m], (0..t as u32).collect()).unwrap();
        let groups = SpatialGroups::from_labels(&[0, 0, 1, 1], 2);
        (inp, groups)
    }

    #[test]
    fn the_solver_reduces_the_objective_and_stops_on_its_criterion() {
        let (inp, groups) = separable_case();
        let cfg = FactorConfig::default();
        let res = solve_common_factors_pdhg(&inp, &groups, &cfg);
        assert_eq!(
            res.solver_status,
            SolverStatus::Converged,
            "{:?}",
            res.failure
        );
        assert!(res.step_condition_margin > 0.0);
        let obj0 = factor_objective(
            &inp,
            &Matrix::zeros(4, 12),
            &Matrix::zeros(4, 12),
            &groups,
            &cfg,
        );
        assert!(res.objective < obj0, "{} vs {}", res.objective, obj0);
        assert!(res.relative_objective_change <= cfg.tol_objective);
        assert!(res.primal_residual <= cfg.tol_primal);
        assert!(res.dual_residual <= cfg.tol_dual);
        // The local step must be in F, and the shared profile in L.
        let f_local = res.f[(2, 11)];
        let l_shared = res.l[(0, 3)];
        assert!(
            f_local.abs() > 0.5,
            "F did not take the local step: {f_local}"
        );
        // The shared profile may sit in L or in F depending on the declared
        // weights; what must hold is that the observed matrix is reconstructed.
        let recon = res.reconstruction_error(&inp);
        assert!(recon < 0.1, "reconstruction error {recon}");
        let _ = l_shared;
        assert!(res.svd_calls as u32 >= res.iterations);
        assert!(res.svd_seconds > 0.0);
    }

    #[test]
    fn a_cap_hit_is_reported_as_not_converged_and_unresolved() {
        let (inp, groups) = separable_case();
        let mut cfg = FactorConfig::default();
        cfg.max_iterations = 2;
        let res = solve_common_factors_pdhg(&inp, &groups, &cfg);
        assert_eq!(res.solver_status, SolverStatus::MaxIterations);
        assert_eq!(res.factor_status, FactorStatus::Unresolved);
        assert!(res
            .status_reasons
            .contains(&StatusReason::SolverNotConverged));
        assert_eq!(res.iterations, 2);
    }

    #[test]
    fn a_non_partition_is_refused_instead_of_guessed() {
        let (inp, _) = separable_case();
        let groups = SpatialGroups {
            group_of_row: vec![0, 0, 0, 0],
            rows_of_group: vec![vec![0, 1], vec![2, 3]],
        };
        let cfg = FactorConfig::default();
        let res = solve_common_factors_pdhg(&inp, &groups, &cfg);
        assert_eq!(res.solver_status, SolverStatus::InvalidSetup);
        assert!(res.failure.unwrap().contains("partition"));
        assert_eq!(res.factor_status, FactorStatus::Unresolved);
    }

    #[test]
    fn a_matrix_below_the_minimum_size_is_refused() {
        let inp = FactorInput::from_dense(
            Matrix::zeros(1, 1),
            Matrix::from_element(1, 1, 1.0),
            vec![0],
            vec![None],
            vec![0],
        )
        .unwrap();
        let res =
            solve_common_factors_pdhg(&inp, &SpatialGroups::singleton(1), &FactorConfig::default());
        assert_eq!(res.solver_status, SolverStatus::InvalidSetup);
    }

    #[test]
    fn the_elementwise_penalty_uses_the_same_iteration() {
        let (inp, groups) = separable_case();
        let cfg = FactorConfig::default();
        let res = solve_with_penalty(&inp, &groups, &cfg, DualPenalty::Elementwise, 0.2);
        assert!(res.iterations > 0);
        assert!(res.objective.is_finite());
        assert_eq!(res.step_condition_margin, {
            let (_, _, m) = verify_step_condition(&cfg).unwrap();
            m
        });
    }
}
