//! Synthetic matrices with evaluator-only ground truth for the §6.4 tests.
//!
//! The generator builds `E = L_true + F_true + eps` with known components, then
//! hands the learner `(E, W, groups)` and the evaluator `(L_true, F_true)`.
//! Nothing in the solver reads the truth: `SyntheticCase::input` is the only
//! thing `separate_common_factors` ever sees, and the absorption metrics are
//! computed afterwards in `bench.rs`.
//!
//! The families cover the list in §6.4: exact and near overlap of the local
//! pattern with the shared column space, a weak separation angle, rank
//! variation, group support patterns, missing observations, Gaussian and
//! outlier noise, smooth and abrupt temporal structure, multiple shared
//! factors, local effects that are not group-sparse, and rank
//! misspecification.

use super::model::{FactorConfig, FactorInput, Matrix, SpatialGroups};
use crate::rng::Rng;

/// Shape of the local temporal pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalKind {
    /// Slow ramp: small temporal innovations, so the group term barely bites.
    SmoothRamp,
    /// Step at the middle of the window.
    AbruptStep,
    /// Gaussian bump around the middle.
    Burst,
    /// Independent random values per entry: not group-sparse at all.
    DenseRandom,
}

/// What the suite expects this family to demonstrate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expectation {
    /// The solver should return a resolved decomposition that is close to truth.
    ShouldResolve,
    /// The distinction is not identifiable, so the honest output is `unresolved`.
    ShouldAbstain,
    /// The model is inappropriate; either abstain or show the degradation.
    MustReportFailure,
}

/// One synthetic scenario.
#[derive(Debug, Clone)]
pub struct SyntheticSpec {
    pub name: &'static str,
    pub family: &'static str,
    pub rows: usize,
    pub cols: usize,
    pub true_rank: usize,
    /// Row partition into spatial groups.
    pub group_rows: Vec<Vec<usize>>,
    /// Groups that carry a local change.
    pub support_groups: Vec<usize>,
    pub local_kind: LocalKind,
    /// `0` = local pattern orthogonal to `col(L)`, `1` = fully inside it.
    pub overlap: f64,
    pub local_amplitude: f64,
    pub noise_sigma: f64,
    pub outlier_fraction: f64,
    pub missing_fraction: f64,
    /// Provide the true shared temporal profile as an observed nuisance series.
    pub observed_nuisance: bool,
    /// Multiplier on `(lambda_*, lambda_g)` for this family.
    pub lambda_scale: f64,
    pub expectation: Expectation,
    pub note: &'static str,
}

/// Ground truth, evaluator-only.
#[derive(Debug, Clone)]
pub struct GroundTruth {
    pub l_true: Matrix,
    pub f_true: Matrix,
    pub rank_true: usize,
    pub col_basis: Matrix,
    pub support_groups: Vec<usize>,
}

/// One generated case.
#[derive(Debug, Clone)]
pub struct SyntheticCase {
    pub spec: SyntheticSpec,
    pub seed: u64,
    pub input: FactorInput,
    pub groups: SpatialGroups,
    pub truth: GroundTruth,
    pub nuisance: Option<super::baselines::NuisanceSeries>,
    pub cfg: FactorConfig,
}

fn orthonormal_columns(mut columns: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    let mut kept: Vec<Vec<f64>> = Vec::new();
    for mut c in columns.drain(..) {
        for k in &kept {
            let dot: f64 = c.iter().zip(k.iter()).map(|(a, b)| a * b).sum();
            for (ci, ki) in c.iter_mut().zip(k.iter()) {
                *ci -= dot * ki;
            }
        }
        let norm = c.iter().map(|v| v * v).sum::<f64>().sqrt();
        if norm > 1e-9 {
            for v in c.iter_mut() {
                *v /= norm;
            }
            kept.push(c);
        }
    }
    kept
}

/// Deterministic generation from the spec and the seed.
pub fn generate(spec: &SyntheticSpec, base_cfg: &FactorConfig, seed: u64) -> SyntheticCase {
    let mut rng = Rng::new(seed ^ 0x5eed_0000);
    let (m, t) = (spec.rows, spec.cols);

    // Shared component: orthonormal row profile U, orthonormal smooth temporal
    // profiles V, distinct amplitudes.
    let mut u_cols = Vec::with_capacity(spec.true_rank);
    for _ in 0..spec.true_rank {
        u_cols.push(
            (0..m)
                .map(|_| rng.range_f64(-1.0, 1.0))
                .collect::<Vec<f64>>(),
        );
    }
    let u_cols = orthonormal_columns(u_cols);
    let mut v_cols = Vec::with_capacity(spec.true_rank);
    for i in 0..spec.true_rank {
        let omega = 0.25 + 0.5 * i as f64 + rng.range_f64(-0.05, 0.05);
        let phase = rng.range_f64(0.0, 6.28);
        v_cols.push(
            (0..t)
                .map(|c| (omega * c as f64 + phase).sin())
                .collect::<Vec<f64>>(),
        );
    }
    let v_cols = orthonormal_columns(v_cols);
    let rank_used = u_cols.len().min(v_cols.len()).max(1);
    let amplitudes: Vec<f64> = (0..rank_used).map(|i| 1.6 / (1.0 + i as f64)).collect();

    let mut l_true = Matrix::zeros(m, t);
    for i in 0..rank_used {
        for r in 0..m {
            for c in 0..t {
                l_true[(r, c)] += amplitudes[i] * u_cols[i][r] * v_cols[i][c];
            }
        }
    }

    // Local component.
    let mut f_struct = Matrix::zeros(m, t);
    let amplitude = spec.local_amplitude;
    match spec.local_kind {
        LocalKind::DenseRandom => {
            for r in 0..m {
                for c in 0..t {
                    f_struct[(r, c)] = amplitude * 0.35 * rng.range_f64(-1.0, 1.0);
                }
            }
        }
        kind => {
            let pattern: Vec<f64> = match kind {
                LocalKind::SmoothRamp => (0..t)
                    .map(|c| amplitude * (c as f64 / (t as f64 - 1.0)))
                    .collect(),
                LocalKind::AbruptStep => (0..t)
                    .map(|c| if c >= t / 2 { amplitude } else { 0.0 })
                    .collect(),
                LocalKind::Burst => {
                    let mid = t as f64 / 2.0;
                    let width = (t as f64 / 8.0).max(1.0);
                    (0..t)
                        .map(|c| amplitude * (-((c as f64 - mid) / width).powi(2) / 2.0).exp())
                        .collect()
                }
                LocalKind::DenseRandom => unreachable!(),
            };
            // The local response is structured but not identical in every
            // region: a per-row amplitude jitter of +/-40%. Without it the local
            // component is exactly rank 1 and the comparison would test a
            // degenerate case rather than a structured local effect.
            for g in &spec.support_groups {
                for r in &spec.group_rows[*g] {
                    let jitter = 0.6 + 0.8 * rng.next_f64();
                    for c in 0..t {
                        f_struct[(*r, c)] += jitter * pattern[c];
                    }
                }
            }
        }
    }

    // Mix the local pattern into the shared column space: overlap = 1 gives an
    // exact overlap (unseparable), 0.9-0.99 a near overlap / weak angle.
    let mut f_true = f_struct.clone();
    if spec.overlap > 0.0 {
        let mut projected = Matrix::zeros(m, t);
        for i in 0..rank_used {
            for r in 0..m {
                let uir = u_cols[i][r];
                if uir == 0.0 {
                    continue;
                }
                for c in 0..t {
                    let mut dot = 0.0;
                    for rr in 0..m {
                        dot += u_cols[i][rr] * f_struct[(rr, c)];
                    }
                    projected[(r, c)] += uir * dot;
                }
            }
        }
        for r in 0..m {
            for c in 0..t {
                f_true[(r, c)] =
                    (1.0 - spec.overlap) * f_struct[(r, c)] + spec.overlap * projected[(r, c)];
            }
        }
    }

    // Observation, noise and outliers.
    let mut e = &l_true + &f_true;
    if spec.noise_sigma > 0.0 {
        for v in e.iter_mut() {
            *v += spec.noise_sigma * rng.normal() as f64;
        }
    }
    if spec.outlier_fraction > 0.0 {
        let count = ((m * t) as f64 * spec.outlier_fraction).round() as usize;
        let mut indices = Vec::new();
        rng.sample_indices(m * t, count, &mut indices);
        for idx in indices {
            let r = idx % m;
            let c = idx / m;
            e[(r, c)] += 6.0 * spec.local_amplitude * if rng.next_f64() < 0.5 { -1.0 } else { 1.0 };
        }
    }
    let mut w = Matrix::from_element(m, t, 1.0);
    if spec.missing_fraction > 0.0 {
        let count = ((m * t) as f64 * spec.missing_fraction).round() as usize;
        let mut indices = Vec::new();
        rng.sample_indices(m * t, count, &mut indices);
        for idx in indices {
            let r = idx % m;
            let c = idx / m;
            w[(r, c)] = 0.0;
            e[(r, c)] = 0.0;
        }
    }

    let labels: Vec<usize> = {
        let mut labels = vec![0usize; m];
        for (g, rows) in spec.group_rows.iter().enumerate() {
            for r in rows {
                labels[*r] = g;
            }
        }
        labels
    };
    let groups = SpatialGroups::from_labels(&labels, spec.group_rows.len());

    let mut col_basis = Matrix::zeros(m, rank_used);
    for i in 0..rank_used {
        for r in 0..m {
            col_basis[(r, i)] = u_cols[i][r];
        }
    }

    let input = FactorInput::from_dense(
        e,
        w,
        (0..m as u64).collect(),
        (0..m).map(|r| Some(labels[r] as u32)).collect(),
        (0..t as u32).collect(),
    )
    .expect("synthetic input is well formed");

    let nuisance = if spec.observed_nuisance {
        Some(super::baselines::NuisanceSeries {
            labels: (0..rank_used)
                .map(|i| format!("shared_profile_{i}"))
                .collect(),
            values: Matrix::from_fn(rank_used, t, |i, c| v_cols[i][c]),
        })
    } else {
        None
    };

    let mut cfg = base_cfg.clone();
    cfg.lambda_star = (base_cfg.lambda_star * spec.lambda_scale).max(1e-9);
    cfg.lambda_g = (base_cfg.lambda_g * spec.lambda_scale).max(0.0);

    SyntheticCase {
        spec: spec.clone(),
        seed,
        input,
        groups,
        truth: GroundTruth {
            l_true,
            f_true,
            rank_true: rank_used,
            col_basis,
            support_groups: spec.support_groups.clone(),
        },
        nuisance,
        cfg,
    }
}

fn group_partition(rows: usize, group_size: usize) -> Vec<Vec<usize>> {
    let mut groups = Vec::new();
    let mut start = 0;
    while start < rows {
        let end = (start + group_size).min(rows);
        groups.push((start..end).collect());
        start = end;
    }
    groups
}

fn base_spec(name: &'static str, family: &'static str, note: &'static str) -> SyntheticSpec {
    let rows = 16usize;
    SyntheticSpec {
        name,
        family,
        rows,
        cols: 24,
        true_rank: 1,
        group_rows: group_partition(rows, 4),
        support_groups: vec![2],
        local_kind: LocalKind::AbruptStep,
        overlap: 0.0,
        local_amplitude: 1.2,
        noise_sigma: 0.05,
        outlier_fraction: 0.0,
        missing_fraction: 0.0,
        observed_nuisance: true,
        lambda_scale: 1.0,
        expectation: Expectation::ShouldResolve,
        note,
    }
}

/// The §6.4 test families, one spec each. `bench.rs` repeats every spec over
/// `cfg.bench_seeds` seeds.
pub fn standard_suite() -> Vec<SyntheticSpec> {
    let mut suite = Vec::new();

    suite.push(SyntheticSpec {
        name: "strong_separation",
        ..base_spec(
            "strong_separation",
            "separable",
            "rank-1 shared profile, a step confined to one spatial group, orthogonal to the shared column space",
        )
    });

    suite.push(SyntheticSpec {
        name: "exact_overlap",
        overlap: 1.0,
        expectation: Expectation::ShouldAbstain,
        ..base_spec(
            "exact_overlap",
            "overlap",
            "the local pattern is exactly inside col(L): the two families are not distinguishable",
        )
    });

    suite.push(SyntheticSpec {
        name: "near_overlap",
        overlap: 0.97,
        expectation: Expectation::ShouldAbstain,
        ..base_spec(
            "near_overlap",
            "overlap",
            "97% of the local pattern lies in col(L): near overlap, weak separation angle",
        )
    });

    suite.push(SyntheticSpec {
        name: "weak_separation_angle",
        overlap: 0.88,
        local_amplitude: 0.6,
        expectation: Expectation::ShouldAbstain,
        ..base_spec(
            "weak_separation_angle",
            "overlap",
            "small local amplitude and 88% overlap: the residual angle is small compared with the noise",
        )
    });

    suite.push(SyntheticSpec {
        name: "rank_1",
        ..base_spec("rank_1", "rank", "true shared rank 1")
    });
    suite.push(SyntheticSpec {
        name: "rank_3",
        true_rank: 3,
        ..base_spec("rank_3", "rank", "true shared rank 3")
    });
    suite.push(SyntheticSpec {
        name: "rank_5",
        true_rank: 5,
        ..base_spec("rank_5", "rank", "true shared rank 5")
    });

    suite.push(SyntheticSpec {
        name: "group_support_contiguous",
        support_groups: vec![1, 2],
        ..base_spec(
            "group_support_contiguous",
            "group_support",
            "two adjacent spatial groups carry the local change",
        )
    });
    suite.push(SyntheticSpec {
        name: "group_support_scattered",
        support_groups: vec![0, 2, 3],
        ..base_spec(
            "group_support_scattered",
            "group_support",
            "three non-adjacent groups carry the local change",
        )
    });

    suite.push(SyntheticSpec {
        name: "missing_observations",
        missing_fraction: 0.30,
        ..base_spec(
            "missing_observations",
            "missing",
            "30% of entries have weight 0 (no observation)",
        )
    });

    suite.push(SyntheticSpec {
        name: "gaussian_noise",
        noise_sigma: 0.15,
        ..base_spec(
            "gaussian_noise",
            "noise",
            "Gaussian noise sigma 0.15 on every entry",
        )
    });
    suite.push(SyntheticSpec {
        name: "outlier_noise",
        outlier_fraction: 0.05,
        expectation: Expectation::MustReportFailure,
        ..base_spec(
            "outlier_noise",
            "noise",
            "5% of entries carry large outliers; the objective has no robust term",
        )
    });

    suite.push(SyntheticSpec {
        name: "temporal_smoothness",
        local_kind: LocalKind::SmoothRamp,
        ..base_spec(
            "temporal_smoothness",
            "temporal",
            "a slow ramp: small temporal innovations, so the group term is weak",
        )
    });
    suite.push(SyntheticSpec {
        name: "abrupt_changes",
        local_kind: LocalKind::AbruptStep,
        ..base_spec(
            "abrupt_changes",
            "temporal",
            "a step change at the middle of the window",
        )
    });

    suite.push(SyntheticSpec {
        name: "multiple_shared_factors",
        true_rank: 3,
        support_groups: vec![3],
        ..base_spec(
            "multiple_shared_factors",
            "rank",
            "three shared temporal profiles (multiple shared factors), local change in one group",
        )
    });

    suite.push(SyntheticSpec {
        name: "dense_local_effects",
        local_kind: LocalKind::DenseRandom,
        overlap: 0.3,
        expectation: Expectation::MustReportFailure,
        ..base_spec(
            "dense_local_effects",
            "model_mismatch",
            "the local effect is dense random, not group-sparse: the selected model is inappropriate",
        )
    });

    suite.push(SyntheticSpec {
        name: "rank_misspecification_low",
        true_rank: 1,
        lambda_scale: 0.25,
        expectation: Expectation::MustReportFailure,
        ..base_spec(
            "rank_misspecification_low",
            "rank_misspecification",
            "true rank 1 but lambda_* scaled to 0.25, so more rank than truth is admissible",
        )
    });
    suite.push(SyntheticSpec {
        name: "rank_misspecification_high",
        true_rank: 3,
        lambda_scale: 4.0,
        expectation: Expectation::MustReportFailure,
        ..base_spec(
            "rank_misspecification_high",
            "rank_misspecification",
            "true rank 3 but lambda_* scaled to 4.0, so the shared component is over-shrunk",
        )
    });

    suite
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_is_deterministic_for_a_seed() {
        let cfg = FactorConfig::default();
        let spec = standard_suite().remove(0);
        let a = generate(&spec, &cfg, 3);
        let b = generate(&spec, &cfg, 3);
        assert_eq!(a.input.e, b.input.e);
        assert_eq!(a.truth.l_true, b.truth.l_true);
    }

    #[test]
    fn different_seeds_produce_different_matrices() {
        let cfg = FactorConfig::default();
        let spec = standard_suite().remove(0);
        let a = generate(&spec, &cfg, 1);
        let b = generate(&spec, &cfg, 2);
        assert_ne!(a.input.e, b.input.e);
    }

    #[test]
    fn overlap_one_puts_the_local_pattern_inside_the_shared_column_space() {
        let cfg = FactorConfig::default();
        let spec = standard_suite()
            .into_iter()
            .find(|s| s.name == "exact_overlap")
            .unwrap();
        let case = generate(&spec, &cfg, 5);
        let basis = super::super::diagnostics::column_space_basis(&case.truth.l_true, 1e-9);
        let inside = super::super::diagnostics::energy_in_column_space(&case.truth.f_true, &basis);
        let outside = (case.truth.f_true.norm().powi(2) - inside.powi(2))
            .max(0.0)
            .sqrt();
        assert!(outside < 1e-8, "outside energy {outside}");
    }

    #[test]
    fn missing_entries_carry_zero_weight_and_zero_value() {
        let cfg = FactorConfig::default();
        let spec = standard_suite()
            .into_iter()
            .find(|s| s.name == "missing_observations")
            .unwrap();
        let case = generate(&spec, &cfg, 7);
        let mut zeros = 0;
        for i in 0..case.input.rows() {
            for c in 0..case.input.cols() {
                if case.input.w[(i, c)] == 0.0 {
                    zeros += 1;
                    assert_eq!(case.input.e[(i, c)], 0.0);
                }
            }
        }
        assert!(zeros > 50, "{zeros}");
        assert!(case.input.missing_fraction() > 0.2);
    }

    #[test]
    fn groups_are_a_partition_of_the_rows() {
        let cfg = FactorConfig::default();
        for spec in standard_suite() {
            let case = generate(&spec, &cfg, 11);
            assert!(case.groups.is_partition(), "{}", spec.name);
            assert_eq!(case.groups.n_rows(), spec.rows);
        }
    }
}
