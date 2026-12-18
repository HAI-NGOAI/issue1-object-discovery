//! Measured cost of the factor step (handoff §6.6).
//!
//! The handoff is explicit that the SVD cost must be measured, not asserted,
//! and that no linear-time claim may be made. This module measures:
//!
//! * the full SVD used by the primal step, at several `(M, T)` sizes, with the
//!   per-call time and the per-element throughput;
//! * the elementwise operator costs (gradients, objective, temporal difference,
//!   group projection) on the same matrix;
//! * a real solver run's per-iteration time and how much of it is SVD;
//! * the dense working set the solver allocates.
//!
//! The empirical exponent is fitted from the measured SVD times against
//! `M*T*min(M,T)`, which is the rough full-SVD scaling the handoff states. It is
//! a fitted description of this machine's measurements, not a complexity proof.

use super::model::{FactorConfig, FactorInput, Matrix, SpatialGroups};
use super::objective::{
    factor_objective_with_nuclear, factor_smooth_gradients, project_group_duals,
    singular_value_threshold_with_cost, temporal_difference, temporal_difference_adjoint,
};
use super::pdhg::solve_common_factors_pdhg;
use crate::rng::Rng;
use serde::{Deserialize, Serialize};
use std::time::Instant;

/// One measured SVD size.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SvdPoint {
    pub rows: usize,
    pub cols: usize,
    pub calls: usize,
    pub seconds_per_call: f64,
    pub microseconds_per_call: f64,
    pub nanoseconds_per_element: f64,
    /// `M*T*min(M,T)`, the rough full-SVD work the handoff names.
    pub work_units: f64,
    /// Measured seconds per work unit.
    pub seconds_per_work_unit: f64,
}

/// Per-call costs of the non-SVD operators, on one matrix size.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperatorCosts {
    pub rows: usize,
    pub cols: usize,
    pub gradient_microseconds: f64,
    pub objective_with_supplied_nuclear_microseconds: f64,
    pub temporal_difference_microseconds: f64,
    pub group_projection_microseconds: f64,
}

/// A real solver run's cost breakdown.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SolverCost {
    pub rows: usize,
    pub cols: usize,
    pub iterations: u32,
    pub total_seconds: f64,
    pub microseconds_per_iteration: f64,
    pub svd_seconds: f64,
    pub svd_share_of_iterations: f64,
    pub svd_calls: u64,
    pub microseconds_per_svd: f64,
    pub objective_seconds: f64,
    pub gradient_seconds: f64,
    pub projection_seconds: f64,
    pub working_set_bytes: u64,
    pub working_set_bytes_per_element: f64,
}

/// Everything §6.6 asks to be measured.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComplexityReport {
    pub svd: Vec<SvdPoint>,
    pub operators: Vec<OperatorCosts>,
    pub solver: Vec<SolverCost>,
    /// Least-squares slope of `log(seconds_per_call)` against
    /// `log(M*T*min(M,T))` over the measured SVD points.
    pub empirical_svd_exponent: f64,
    pub notes: Vec<String>,
}

fn random_matrix(rng: &mut Rng, m: usize, t: usize) -> Matrix {
    Matrix::from_fn(m, t, |_, _| rng.range_f64(-1.0, 1.0))
}

/// Measure the full SVD used by `singular_value_threshold_with_cost`.
pub fn measure_svd(sizes: &[(usize, usize)], reps: usize, seed: u64) -> Vec<SvdPoint> {
    let mut rng = Rng::new(seed);
    let mut points = Vec::new();
    for (m, t) in sizes {
        let x = random_matrix(&mut rng, *m, *t);
        // One warm-up call so allocator and page faults are not charged to the
        // first measurement.
        let _ = singular_value_threshold_with_cost(&x, 0.05, 1e-9);
        let start = Instant::now();
        let mut calls = 0usize;
        let mut nuclear = 0.0;
        for _ in 0..reps {
            let (_, cost) = singular_value_threshold_with_cost(&x, 0.05, 1e-9);
            nuclear += cost.nuclear_norm;
            calls += 1;
        }
        let seconds = start.elapsed().as_secs_f64();
        let per_call = seconds / calls as f64;
        let work = (*m * *t * (*m).min(*t)) as f64;
        points.push(SvdPoint {
            rows: *m,
            cols: *t,
            calls,
            seconds_per_call: per_call,
            microseconds_per_call: per_call * 1e6,
            nanoseconds_per_element: per_call * 1e9 / (*m * *t) as f64,
            work_units: work,
            seconds_per_work_unit: if work > 0.0 { per_call / work } else { 0.0 },
        });
        let _ = nuclear;
    }
    points
}

/// Measure the elementwise operators on one matrix.
pub fn measure_operators(m: usize, t: usize, reps: usize, cfg: &FactorConfig) -> OperatorCosts {
    let mut rng = Rng::new(_seed());
    let e = random_matrix(&mut rng, m, t);
    let w = Matrix::from_element(m, t, 1.0);
    let ids: Vec<u64> = (0..m as u64).collect();
    let input = FactorInput::from_dense(e, w, ids, vec![None; m], (0..t as u32).collect()).unwrap();
    let groups = SpatialGroups::singleton(m);
    let l = random_matrix(&mut rng, m, t);
    let f = random_matrix(&mut rng, m, t);

    let time = |reps: usize, mut body: Box<dyn FnMut()>| -> f64 {
        let start = Instant::now();
        for _ in 0..reps {
            body();
        }
        start.elapsed().as_secs_f64() / reps as f64
    };

    let gradient = time(
        reps,
        Box::new(|| {
            let (gl, gf) = factor_smooth_gradients(&input, &l, &f, cfg);
            std::hint::black_box((&gl, &gf));
        }),
    );
    let objective = time(
        reps,
        Box::new(|| {
            std::hint::black_box(factor_objective_with_nuclear(
                &input, &l, &f, &groups, cfg, 0.0,
            ));
        }),
    );
    let difference = time(
        reps,
        Box::new(|| {
            std::hint::black_box(temporal_difference(&f));
        }),
    );
    let innovation = temporal_difference(&f);
    let dual = temporal_difference_adjoint(&innovation);
    let projection = time(
        reps,
        Box::new(|| {
            std::hint::black_box(project_group_duals(&dual, &groups, cfg.lambda_g));
        }),
    );

    OperatorCosts {
        rows: m,
        cols: t,
        gradient_microseconds: gradient * 1e6,
        objective_with_supplied_nuclear_microseconds: objective * 1e6,
        temporal_difference_microseconds: difference * 1e6,
        group_projection_microseconds: projection * 1e6,
    }
}

/// Run the selected solver on a synthetic matrix and report its cost breakdown.
pub fn measure_solver(m: usize, t: usize, cfg: &FactorConfig) -> SolverCost {
    let mut rng = Rng::new(0xc0de_5eed);
    let mut e = Matrix::zeros(m, t);
    for i in 0..m {
        for c in 0..t {
            e[(i, c)] = (c as f64 * 0.3).sin() + 0.4 * rng.range_f64(-1.0, 1.0);
        }
    }
    let w = Matrix::from_element(m, t, 1.0);
    let ids: Vec<u64> = (0..m as u64).collect();
    let input = FactorInput::from_dense(e, w, ids, vec![None; m], (0..t as u32).collect()).unwrap();
    let groups =
        SpatialGroups::from_labels(&(0..m).map(|r| r / 4).collect::<Vec<_>>(), (m + 3) / 4);
    let result = solve_common_factors_pdhg(&input, &groups, cfg);
    let iterations = result.iterations.max(1);
    SolverCost {
        rows: m,
        cols: t,
        iterations: result.iterations,
        total_seconds: result.total_seconds,
        microseconds_per_iteration: result.total_seconds / iterations as f64 * 1e6,
        svd_seconds: result.svd_seconds,
        svd_share_of_iterations: if result.total_seconds > 0.0 {
            result.svd_seconds / result.total_seconds
        } else {
            0.0
        },
        svd_calls: result.svd_calls,
        microseconds_per_svd: if result.svd_calls > 0 {
            result.svd_seconds / result.svd_calls as f64 * 1e6
        } else {
            0.0
        },
        objective_seconds: result.objective_seconds,
        gradient_seconds: result.gradient_seconds,
        projection_seconds: result.projection_seconds,
        working_set_bytes: result.working_set_bytes,
        working_set_bytes_per_element: result.working_set_bytes as f64 / (m * t) as f64,
    }
}

/// Fit `log seconds = a * log work + b` by least squares and return `a`.
fn fit_exponent(points: &[SvdPoint]) -> f64 {
    let usable: Vec<(f64, f64)> = points
        .iter()
        .filter(|p| p.seconds_per_call > 0.0 && p.work_units > 0.0)
        .map(|p| (p.work_units.ln(), p.seconds_per_call.ln()))
        .collect();
    if usable.len() < 2 {
        return f64::NAN;
    }
    let n = usable.len() as f64;
    let mean_x = usable.iter().map(|(x, _)| x).sum::<f64>() / n;
    let mean_y = usable.iter().map(|(_, y)| y).sum::<f64>() / n;
    let mut num = 0.0;
    let mut den = 0.0;
    for (x, y) in &usable {
        num += (x - mean_x) * (y - mean_y);
        den += (x - mean_x) * (x - mean_x);
    }
    if den == 0.0 {
        f64::NAN
    } else {
        num / den
    }
}

/// The full §6.6 measurement.
pub fn measure(cfg: &FactorConfig) -> ComplexityReport {
    let sizes = [(8usize, 12usize), (16, 24), (24, 32), (32, 48), (48, 64)];
    let svd = measure_svd(&sizes, 20, 20261217);
    let operators = sizes
        .iter()
        .map(|(m, t)| measure_operators(*m, *t, 20, cfg))
        .collect();
    let solver = sizes
        .iter()
        .map(|(m, t)| measure_solver(*m, *t, cfg))
        .collect();
    let empirical_svd_exponent = fit_exponent(&svd);
    ComplexityReport {
        svd,
        operators,
        solver,
        empirical_svd_exponent,
        notes: vec![
            "SVD times are measured wall-clock times of the exact decomposition the primal step calls (nalgebra SVD, both singular vectors)."
                .into(),
            "No partial or randomised SVD is used, so the full decomposition cost is always paid and always reported.".into(),
            "The empirical exponent is fitted from the measured points against M*T*min(M,T); it describes this machine, it is not a complexity proof.".into(),
            "The working set is the dense matrix footprint the solver allocates; peak process RSS is not attributed to the solver.".into(),
        ],
    }
}

/// Markdown rendering of the measured cost tables.
pub fn markdown(report: &ComplexityReport) -> String {
    let mut out = String::new();
    out.push_str("# Measured complexity of the common-factor step\n\n");
    out.push_str(&format!(
        "Fitted SVD exponent against `M*T*min(M,T)`: **{:.3}** (1.0 = linear in the stated work unit).\n\n",
        report.empirical_svd_exponent
    ));
    out.push_str("## Full SVD per primal step (measured)\n\n");
    out.push_str("| M | T | calls | us/call | ns/element | seconds per M*T*min(M,T) |\n");
    out.push_str("|---|---|---|---|---|---|\n");
    for p in &report.svd {
        out.push_str(&format!(
            "| {} | {} | {} | {:.2} | {:.2} | {:.3e} |\n",
            p.rows,
            p.cols,
            p.calls,
            p.microseconds_per_call,
            p.nanoseconds_per_element,
            p.seconds_per_work_unit
        ));
    }
    out.push_str("\n## Elementwise operators (measured, microseconds per call)\n\n");
    out.push_str("| M | T | gradients | objective (nuclear supplied) | D_t | group projection |\n");
    out.push_str("|---|---|---|---|---|---|\n");
    for o in &report.operators {
        out.push_str(&format!(
            "| {} | {} | {:.2} | {:.2} | {:.2} | {:.2} |\n",
            o.rows,
            o.cols,
            o.gradient_microseconds,
            o.objective_with_supplied_nuclear_microseconds,
            o.temporal_difference_microseconds,
            o.group_projection_microseconds
        ));
    }
    out.push_str("\n## Whole solver runs (measured)\n\n");
    out.push_str("| M | T | iterations | total ms | us/iteration | SVD share | us/SVD | working set bytes | bytes/element |\n");
    out.push_str("|---|---|---|---|---|---|---|---|---|\n");
    for s in &report.solver {
        out.push_str(&format!(
            "| {} | {} | {} | {:.2} | {:.1} | {:.2} | {:.2} | {} | {:.1} |\n",
            s.rows,
            s.cols,
            s.iterations,
            s.total_seconds * 1e3,
            s.microseconds_per_iteration,
            s.svd_share_of_iterations,
            s.microseconds_per_svd,
            s.working_set_bytes,
            s.working_set_bytes_per_element
        ));
    }
    out.push_str("\n## Notes\n\n");
    for n in &report.notes {
        out.push_str(&format!("- {n}\n"));
    }
    out
}

/// Helper kept private: a deterministic seed for the operator measurement.
fn _seed() -> u64 {
    0x0bad_c0de
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svd_cost_is_measured_and_grows_with_size() {
        let cfg = FactorConfig::default();
        let points = measure_svd(&[(8, 12), (32, 48)], 5, 3);
        assert_eq!(points.len(), 2);
        assert!(points[0].calls == 5);
        assert!(points[0].microseconds_per_call > 0.0);
        assert!(points[1].microseconds_per_call > points[0].microseconds_per_call);
        let report = measure(&cfg);
        assert!(report.empirical_svd_exponent.is_finite());
        assert!(!markdown(&report).is_empty());
    }
}
