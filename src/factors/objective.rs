//! Objective, proximal maps and linear operators of the v1 factor solver.
//!
//! The implemented problem is exactly handoff §6.2:
//!
//! ```text
//! min_{L,F}  0.5 ||W ⊙ (E - L - F)||_F^2
//!          + lambda_* ||L||_*
//!          + lambda_g sum_{g in G} ||(D_t F)_{g,:}||_F
//!          + (lambda_0 / 2) ||F||_F^2
//! ```
//!
//! with `D_t` the first temporal difference `(D_t F)_{:,t} = F_{:,t+1} - F_{:,t}`.
//! Splitting as `min_x f(x) + g(Kx) + h(x)` with `x = (L, F)`:
//!
//! ```text
//! f(L, F) = lambda_* ||L||_*          (proximal: singular-value thresholding)
//! g(U)    = lambda_g sum_g ||U_{g,:}||_F   (dual: groupwise Frobenius projection)
//! K(L, F) = D_t F                     (adjoint: K^* Y = (0, D_t^T Y))
//! h(L, F) = 0.5 ||W ⊙ (E - L - F)||_F^2 + (lambda_0 / 2) ||F||_F^2
//! ```
//!
//! Everything here is `f64`. The SVD is the only super-linear operation; its
//! cost is measured, not assumed (see `complexity.rs`).

use super::model::{FactorConfig, FactorError, FactorInput, Matrix, SpatialGroups};
use nalgebra::{DMatrix, DVector};
use std::time::Instant;

/// Measured cost of one singular-value thresholding call.
#[derive(Debug, Clone, Copy, Default)]
pub struct SvdCost {
    pub calls: u64,
    pub seconds: f64,
    /// Nuclear norm of the *returned* matrix (`sum_i max(s_i - threshold, 0)`).
    pub nuclear_norm: f64,
    /// Number of returned singular values above `rank_tolerance * s_max`.
    pub rank: usize,
    /// Largest singular value of the input matrix.
    pub sigma_max: f64,
}

/// `(D_t F)_{:,t} = F_{:,t+1} - F_{:,t}` for `t = 0..T-2` (handoff §6.2).
///
/// The result has `T-1` columns. A matrix with fewer than two columns yields an
/// empty `M x 0` matrix rather than an error: the operator is then zero, which
/// is the honest meaning of "no temporal information".
pub fn temporal_difference(f: &Matrix) -> Matrix {
    let (m, t) = f.shape();
    if t < 2 {
        return Matrix::zeros(m, 0);
    }
    let mut out = Matrix::zeros(m, t - 1);
    for i in 0..m {
        for k in 0..t - 1 {
            out[(i, k)] = f[(i, k + 1)] - f[(i, k)];
        }
    }
    out
}

/// `K^* Y = D_t^T Y`, mapping an `M x (T-1)` innovation matrix back to `M x T`.
///
/// Column `0` receives `-Y_{:,0}`, interior columns `Y_{:,t-1} - Y_{:,t}`, and
/// the last column `Y_{:,T-2}`. This is the exact adjoint of
/// `temporal_difference` under the Frobenius inner product; the unit test
/// `<D F, Y> == <F, D^T Y>` checks it numerically.
pub fn temporal_difference_adjoint(y: &Matrix) -> Matrix {
    let (m, k) = y.shape();
    let mut out = Matrix::zeros(m, k + 1);
    if k == 0 {
        return out;
    }
    for i in 0..m {
        out[(i, 0)] = -y[(i, 0)];
        for t in 1..k {
            out[(i, t)] = y[(i, t - 1)] - y[(i, t)];
        }
        out[(i, k)] = y[(i, k - 1)];
    }
    out
}

/// `SVT_alpha(X) = U diag(max(s_i - alpha, 0)) V^T` (handoff §6.3, step 1).
///
/// This is the proximal map of `alpha * ||.||_*`. The measured SVD cost is
/// returned alongside so the caller can report it instead of estimating it.
pub fn singular_value_threshold_with_cost(
    x: &Matrix,
    threshold: f64,
    rank_tolerance: f64,
) -> (Matrix, SvdCost) {
    let (m, n) = x.shape();
    if m == 0 || n == 0 {
        return (x.clone(), SvdCost::default());
    }
    let start = Instant::now();
    let svd = x.clone().svd(true, true);
    let seconds = start.elapsed().as_secs_f64();
    let u = match svd.u {
        Some(u) => u,
        None => {
            return (
                x.clone(),
                SvdCost {
                    calls: 1,
                    seconds,
                    ..Default::default()
                },
            )
        }
    };
    let v_t = match svd.v_t {
        Some(v) => v,
        None => {
            return (
                x.clone(),
                SvdCost {
                    calls: 1,
                    seconds,
                    ..Default::default()
                },
            )
        }
    };
    let s = svd.singular_values;
    let sigma_max = s.iter().cloned().fold(0.0f64, f64::max);
    if threshold <= 0.0 {
        let nuclear: f64 = s.iter().sum();
        let rank = s
            .iter()
            .filter(|v| **v > rank_tolerance * sigma_max)
            .count();
        return (
            x.clone(),
            SvdCost {
                calls: 1,
                seconds,
                nuclear_norm: nuclear,
                rank,
                sigma_max,
            },
        );
    }
    let mut shrunk = DVector::zeros(s.len());
    let mut nuclear = 0.0;
    let mut rank = 0;
    for i in 0..s.len() {
        let v = (s[i] - threshold).max(0.0);
        shrunk[i] = v;
        nuclear += v;
        if v > rank_tolerance * sigma_max {
            rank += 1;
        }
    }
    let out = u * DMatrix::from_diagonal(&shrunk) * v_t;
    (
        out,
        SvdCost {
            calls: 1,
            seconds,
            nuclear_norm: nuclear,
            rank,
            sigma_max,
        },
    )
}

/// Convenience wrapper of [`singular_value_threshold_with_cost`].
pub fn singular_value_threshold(x: &Matrix, threshold: f64) -> Matrix {
    singular_value_threshold_with_cost(x, threshold, 1e-9).0
}

/// Nuclear norm `sum_i s_i(X)`, measured with the same SVD path the solver uses.
pub fn nuclear_norm(x: &Matrix) -> (f64, SvdCost) {
    let (_, cost) = singular_value_threshold_with_cost(x, 0.0, 1e-9);
    (cost.nuclear_norm, cost)
}

/// Sum over groups of `||U_{g,:}||_F` — the group-sparse temporal term.
pub fn group_temporal_norm(u: &Matrix, groups: &SpatialGroups) -> f64 {
    let mut total = 0.0;
    for g in 0..groups.n_groups() {
        let mut acc = 0.0;
        for row in groups.group_rows(g) {
            if *row >= u.nrows() {
                continue;
            }
            for t in 0..u.ncols() {
                let v = u[(*row, t)];
                acc += v * v;
            }
        }
        total += acc.sqrt();
    }
    total
}

/// `prox_{sigma g*}` for `g(U) = lambda_g sum_g ||U_{g,:}||_F`.
///
/// `g*` is the indicator of the product of Frobenius balls
/// `{||Y_{g,:}||_F <= lambda_g}`, so the proximal map is groupwise projection
/// (handoff §6.3, step 3). A group whose norm is exactly zero is left unchanged
/// (the zero-norm case), which is what the specification requires.
pub fn project_group_duals(y: &Matrix, groups: &SpatialGroups, radius: f64) -> Matrix {
    let mut out = y.clone();
    if radius <= 0.0 {
        out.fill(0.0);
        return out;
    }
    for g in 0..groups.n_groups() {
        let mut acc = 0.0;
        for row in groups.group_rows(g) {
            if *row >= y.nrows() {
                continue;
            }
            for t in 0..y.ncols() {
                let v = y[(*row, t)];
                acc += v * v;
            }
        }
        let norm = acc.sqrt();
        if norm <= 0.0 {
            continue;
        }
        let scale = (radius / norm).min(1.0);
        if scale < 1.0 {
            for row in groups.group_rows(g) {
                if *row >= y.nrows() {
                    continue;
                }
                for t in 0..y.ncols() {
                    out[(*row, t)] = y[(*row, t)] * scale;
                }
            }
        }
    }
    out
}

/// Elementwise projection used by the low-rank-plus-sparse baseline.
pub fn project_elementwise_duals(y: &Matrix, radius: f64) -> Matrix {
    let mut out = y.clone();
    let r = radius.max(0.0);
    for v in out.iter_mut() {
        *v = v.clamp(-r, r);
    }
    out
}

/// Smooth-part gradients of `h` (handoff §6.3):
///
/// ```text
/// grad_L h = W^2 ⊙ (L + F - E)
/// grad_F h = W^2 ⊙ (L + F - E) + lambda_0 F
/// ```
pub fn factor_smooth_gradients(
    e: &FactorInput,
    l: &Matrix,
    f: &Matrix,
    cfg: &FactorConfig,
) -> (Matrix, Matrix) {
    let (m, t) = e.e.shape();
    let mut grad_l = Matrix::zeros(m, t);
    let mut grad_f = Matrix::zeros(m, t);
    for i in 0..m {
        for k in 0..t {
            let w = e.w[(i, k)];
            let r = w * w * (l[(i, k)] + f[(i, k)] - e.e[(i, k)]);
            grad_l[(i, k)] = r;
            grad_f[(i, k)] = r + cfg.lambda_0 * f[(i, k)];
        }
    }
    (grad_l, grad_f)
}

/// `h` alone: data term plus ridge. Exposed so the finite-difference test can
/// check the gradients without the non-smooth terms.
pub fn smooth_part(e: &FactorInput, l: &Matrix, f: &Matrix, cfg: &FactorConfig) -> f64 {
    let (m, t) = e.e.shape();
    let mut data = 0.0;
    let mut ridge = 0.0;
    for i in 0..m {
        for k in 0..t {
            let r = e.w[(i, k)] * (e.e[(i, k)] - l[(i, k)] - f[(i, k)]);
            data += r * r;
            ridge += f[(i, k)] * f[(i, k)];
        }
    }
    0.5 * data + 0.5 * cfg.lambda_0 * ridge
}

/// The full objective of §6.2, with the nuclear norm measured by SVD.
pub fn factor_objective(
    e: &FactorInput,
    l: &Matrix,
    f: &Matrix,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
) -> f64 {
    let (nuclear, _) = nuclear_norm(l);
    let innovation = temporal_difference(f);
    smooth_part(e, l, f, cfg)
        + cfg.lambda_star * nuclear
        + cfg.lambda_g * group_temporal_norm(&innovation, groups)
}

/// The same objective with the nuclear norm of `L` supplied by the caller
/// (the primal step already computed it from its own SVD, so the solver does
/// not pay for a second decomposition per iteration).
pub fn factor_objective_with_nuclear(
    e: &FactorInput,
    l: &Matrix,
    f: &Matrix,
    groups: &SpatialGroups,
    cfg: &FactorConfig,
    nuclear_norm_l: f64,
) -> f64 {
    let innovation = temporal_difference(f);
    smooth_part(e, l, f, cfg)
        + cfg.lambda_star * nuclear_norm_l
        + cfg.lambda_g * group_temporal_norm(&innovation, groups)
}

/// `L_h = 2 + lambda_0`: the bound the handoff states for `grad h` when
/// `0 <= W <= 1`. Used to choose the step sizes.
pub fn lipschitz_h(cfg: &FactorConfig) -> f64 {
    2.0 + cfg.lambda_0
}

/// The tighter spectral bound on the same Hessian, computed from the actual
/// weights: with `a = max W^2` the per-entry Hessian is `[[a, a], [a, a+lambda_0]]`
/// and its largest eigenvalue is `(2a + lambda_0 + sqrt(lambda_0^2 + 4a^2)) / 2`.
/// Recorded next to the bound so a step size can be justified, not asserted.
pub fn lipschitz_h_measured(e: &FactorInput, cfg: &FactorConfig) -> f64 {
    let a = e.w.iter().fold(0.0f64, |acc, v| acc.max(v * v));
    0.5 * (2.0 * a + cfg.lambda_0 + (cfg.lambda_0 * cfg.lambda_0 + 4.0 * a * a).sqrt())
}

/// Step sizes and the verified margin of the condition `1/tau - 4 sigma >= L_h/2`.
///
/// Defaults are the handoff's conservative choice `tau = 1/L_h`,
/// `sigma = L_h/16`, which gives a margin of `L_h/4`.
pub fn step_sizes(cfg: &FactorConfig) -> (f64, f64, f64) {
    let lh = lipschitz_h(cfg);
    let tau = cfg.primal_step_scale / lh;
    let sigma = cfg.dual_step_scale * lh / 16.0;
    let margin = 1.0 / tau - 4.0 * sigma - lh / 2.0;
    (tau, sigma, margin)
}

/// Refuse to run when the step-size condition does not hold. The solver calls
/// this before the first iteration and stores the margin in its result.
pub fn verify_step_condition(cfg: &FactorConfig) -> Result<(f64, f64, f64), FactorError> {
    let (tau, sigma, margin) = step_sizes(cfg);
    if !(tau.is_finite() && sigma.is_finite()) || tau <= 0.0 || sigma <= 0.0 {
        return Err(FactorError::StepCondition(format!(
            "non-positive or non-finite steps: tau={tau}, sigma={sigma}"
        )));
    }
    if margin < 0.0 {
        return Err(FactorError::StepCondition(format!(
            "1/tau - 4 sigma - L_h/2 = {margin} < 0 (tau={tau}, sigma={sigma}, L_h={})",
            lipschitz_h(cfg)
        )));
    }
    Ok((tau, sigma, margin))
}

/// `||K||^2` bound for the first-difference operator used by the step condition.
pub const K_NORM_SQUARED: f64 = 4.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    fn mat(rows: usize, cols: usize, values: &[f64]) -> Matrix {
        Matrix::from_row_slice(rows, cols, values)
    }

    fn input(e: Matrix, w: Matrix) -> FactorInput {
        let rows = e.nrows();
        FactorInput::from_dense(
            e,
            w,
            (0..rows as u64).collect(),
            vec![None; rows],
            (0..).take(1).collect(),
        )
        .unwrap()
    }

    #[test]
    fn temporal_difference_and_adjoint_are_exact_adjoints() {
        let mut rng = Rng::new(11);
        let (m, t) = (5usize, 7usize);
        let f = Matrix::from_fn(m, t, |_, _| rng.range_f64(-1.0, 1.0));
        let y = Matrix::from_fn(m, t - 1, |_, _| rng.range_f64(-1.0, 1.0));
        let df = temporal_difference(&f);
        let dty = temporal_difference_adjoint(&y);
        assert_eq!(df.shape(), (m, t - 1));
        assert_eq!(dty.shape(), (m, t));
        let lhs: f64 = df.iter().zip(y.iter()).map(|(a, b)| a * b).sum();
        let rhs: f64 = f.iter().zip(dty.iter()).map(|(a, b)| a * b).sum();
        assert!((lhs - rhs).abs() < 1e-12, "{lhs} vs {rhs}");
    }

    #[test]
    fn temporal_difference_of_a_constant_series_is_zero() {
        let f = Matrix::from_element(4, 6, 2.5);
        let d = temporal_difference(&f);
        assert!(d.iter().all(|v| v.abs() < 1e-15));
        assert_eq!(temporal_difference(&Matrix::zeros(3, 1)).shape(), (3, 0));
    }

    #[test]
    fn svt_shrinks_singular_values_and_reports_the_nuclear_norm() {
        let x = mat(3, 3, &[3.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.2]);
        let (out, cost) = singular_value_threshold_with_cost(&x, 0.5, 1e-9);
        assert!(
            (cost.nuclear_norm - 3.0).abs() < 1e-9,
            "{}",
            cost.nuclear_norm
        );
        assert!((out[(0, 0)] - 2.5).abs() < 1e-9);
        assert!((out[(1, 1)] - 0.5).abs() < 1e-9);
        assert!(out[(2, 2)].abs() < 1e-12);
        assert_eq!(cost.rank, 2);
        assert_eq!(cost.calls, 1);
    }

    #[test]
    fn group_projection_respects_the_ball_and_leaves_zero_rows_alone() {
        // Two groups: rows 0-1 and row 2.
        let groups = SpatialGroups::from_labels(&[0, 0, 1], 2);
        let y = mat(3, 2, &[3.0, 0.0, 4.0, 0.0, 0.0, 0.0]);
        let out = project_group_duals(&y, &groups, 1.0);
        // Group 0 has norm 5 -> scaled by 1/5.
        assert!((out[(0, 0)] - 0.6).abs() < 1e-12);
        assert!((out[(1, 0)] - 0.8).abs() < 1e-12);
        // Group 1 is exactly zero and must stay exactly zero.
        assert_eq!(out[(2, 0)], 0.0);
        assert_eq!(out[(2, 1)], 0.0);
        // A group already inside the ball is untouched.
        let inside = mat(3, 2, &[0.1, 0.0, 0.1, 0.0, 0.0, 0.0]);
        let out2 = project_group_duals(&inside, &groups, 1.0);
        assert_eq!(inside, out2);
    }

    #[test]
    fn gradients_match_finite_differences_of_the_smooth_part() {
        let mut rng = Rng::new(7);
        let (m, t) = (4usize, 5usize);
        let e = Matrix::from_fn(m, t, |_, _| rng.range_f64(-1.0, 1.0));
        let w = Matrix::from_fn(m, t, |_, _| {
            if rng.next_f64() < 0.2 {
                0.0
            } else {
                rng.range_f64(0.4, 1.0)
            }
        });
        let l = Matrix::from_fn(m, t, |_, _| rng.range_f64(-0.5, 0.5));
        let f = Matrix::from_fn(m, t, |_, _| rng.range_f64(-0.5, 0.5));
        let cfg = FactorConfig::default();
        let inp = input(e, w);
        let (gl, gf) = factor_smooth_gradients(&inp, &l, &f, &cfg);
        let h = 1e-6;
        for i in 0..m {
            for k in 0..t {
                let mut lp = l.clone();
                lp[(i, k)] += h;
                let d_l = (smooth_part(&inp, &lp, &f, &cfg) - smooth_part(&inp, &l, &f, &cfg)) / h;
                assert!(
                    (d_l - gl[(i, k)]).abs() < 1e-5,
                    "grad_L mismatch at {i},{k}: {d_l} vs {}",
                    gl[(i, k)]
                );
                let mut fp = f.clone();
                fp[(i, k)] += h;
                let d_f = (smooth_part(&inp, &l, &fp, &cfg) - smooth_part(&inp, &l, &f, &cfg)) / h;
                assert!(
                    (d_f - gf[(i, k)]).abs() < 1e-5,
                    "grad_F mismatch at {i},{k}: {d_f} vs {}",
                    gf[(i, k)]
                );
            }
        }
    }

    #[test]
    fn objective_matches_a_hand_computed_value() {
        // E = [[1, 0], [0, 1]], W = 1, L = 0, F = 0, groups singleton.
        let e = mat(2, 2, &[1.0, 0.0, 0.0, 1.0]);
        let w = Matrix::from_element(2, 2, 1.0);
        let inp = input(e, w);
        let groups = SpatialGroups::singleton(2);
        let cfg = FactorConfig::default();
        let l = Matrix::zeros(2, 2);
        let f = Matrix::zeros(2, 2);
        // data term = 0.5 * (1 + 1) = 1, all penalties zero.
        assert!((factor_objective(&inp, &l, &f, &groups, &cfg) - 1.0).abs() < 1e-12);

        // F = E: data 0, group term = lambda_g * (|1| + |1|) for the two
        // singleton groups over the innovation of [[1,0],[0,1]]:
        // D_t F = [[-1],[-1]] -> group norms 1 and 1.
        let f = mat(2, 2, &[1.0, 0.0, 0.0, 1.0]);
        let expected = 0.0 + 0.0 + cfg.lambda_g * 2.0 + 0.5 * cfg.lambda_0 * 2.0;
        let got = factor_objective(&inp, &l, &f, &groups, &cfg);
        assert!((got - expected).abs() < 1e-12, "{got} vs {expected}");
    }

    #[test]
    fn step_condition_holds_for_the_default_configuration() {
        let cfg = FactorConfig::default();
        let (tau, sigma, margin) = verify_step_condition(&cfg).unwrap();
        assert!((tau - 1.0 / (2.0 + cfg.lambda_0)).abs() < 1e-12);
        assert!((sigma - (2.0 + cfg.lambda_0) / 16.0).abs() < 1e-12);
        assert!(margin > 0.0, "margin {margin}");
        assert!((margin - (2.0 + cfg.lambda_0) / 4.0).abs() < 1e-12);
    }

    #[test]
    fn an_invalid_step_scale_is_rejected_rather_than_silently_clipped() {
        let mut cfg = FactorConfig::default();
        cfg.dual_step_scale = 4.0;
        assert!(verify_step_condition(&cfg).is_err());
    }

    #[test]
    fn measured_lipschitz_bound_is_not_larger_than_the_stated_bound() {
        let cfg = FactorConfig::default();
        let inp = input(
            mat(2, 3, &[0.1, 0.2, 0.3, 0.4, 0.5, 0.6]),
            Matrix::from_element(2, 3, 1.0),
        );
        let measured = lipschitz_h_measured(&inp, &cfg);
        assert!(measured <= lipschitz_h(&cfg) + 1e-12);
        assert!(measured > 1.0);
    }
}
