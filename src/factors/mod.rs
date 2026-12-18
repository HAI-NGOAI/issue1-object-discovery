//! Common-factor separation (handoff §6): `E = L + F + eps`.
//!
//! This module implements §6 in full and nothing else:
//!
//! | § | what | where |
//! |---|---|---|
//! | 6.1 | data model, channel stacking and normalization | [`model::build_change_matrix`] |
//! | 6.2 | the exact objective | [`objective::factor_objective`] |
//! | 6.3 | primal-dual forward-backward (Condat-Vu), SVT, extrapolation, groupwise dual projection, verified step condition | [`pdhg::solve_common_factors_pdhg`] |
//! | 6.4 | the five methods and the synthetic identifiability suite | [`baselines`], [`synthetic`], [`bench`] |
//! | 6.5 | identifiability diagnostics and honest failure behaviour | [`diagnostics::diagnose_factor_identifiability`] |
//! | 6.6 | measured complexity (SVD included) | [`complexity`] |
//!
//! ## The required functions, with their exact signatures
//!
//! ```rust
//! use issue1::factors::*;
//! # let _ = (
//! build_change_matrix as fn(&TrackSet, &ChangeSeriesSet, &FactorConfig) -> FactorInput,
//! build_spatial_groups as fn(&RegionAdjacencyGraph, usize, &[Option<u32>], &FactorConfig) -> SpatialGroups,
//! factor_objective as fn(&FactorInput, &Matrix, &Matrix, &SpatialGroups, &FactorConfig) -> f64,
//! factor_smooth_gradients as fn(&FactorInput, &Matrix, &Matrix, &FactorConfig) -> (Matrix, Matrix),
//! temporal_difference as fn(&Matrix) -> Matrix,
//! temporal_difference_adjoint as fn(&Matrix) -> Matrix,
//! singular_value_threshold as fn(&Matrix, f64) -> Matrix,
//! project_group_duals as fn(&Matrix, &SpatialGroups, f64) -> Matrix,
//! solve_common_factors_pdhg as fn(&FactorInput, &SpatialGroups, &FactorConfig) -> FactorResult,
//! diagnose_factor_identifiability as fn(&FactorInput, &FactorResult, &FactorConfig) -> FactorDiagnostics,
//! );
//! ```
//!
//! `build_spatial_groups` takes the row count and the per-row region id in
//! addition to the adjacency graph: the handoff's groups are over *region rows*,
//! and the mapping from rows to regions is not derivable from the graph alone.
//!
//! ## Honesty boundary
//!
//! * The decomposition is not a physical explanation. A shared factor is not an
//!   object, and individual latent coordinates of `L` are not identified.
//! * A result whose separation diagnostics are weak, whose output moves under a
//!   small parameter change, or for which several decompositions fit equally
//!   well is returned with `factor_status = unresolved` and several preserved
//!   explanations. There is no code path that turns such a case into a single
//!   confident answer.
//! * No linear-time claim is made: the SVD is full, per iteration, and its cost
//!   is measured in [`complexity`].

pub mod absolute;
pub mod baselines;
pub mod bench;
pub mod complexity;
pub mod diagnostics;
pub mod model;
pub mod objective;
pub mod pdhg;
pub mod synthetic;

pub use baselines::{
    false_absorption_into_f, false_absorption_into_l, low_rank_only,
    low_rank_plus_elementwise_sparse, no_separation, nuisance_regression, BaselineOutput,
    NuisanceSeries,
};
pub use bench::{run_and_write, run_case, run_suite, write_artifacts, CaseResult, SuiteReport};
pub use complexity::ComplexityReport;
pub use diagnostics::{
    column_space_basis, diagnose_factor_identifiability, effective_rank, subspace_distance,
};
pub use model::{
    build_change_matrix, build_spatial_groups, ChangeSeriesSet, FactorConfig, FactorDiagnostics,
    FactorError, FactorExplanation, FactorInput, FactorResult, FactorStatus, Matrix,
    RegionAdjacencyGraph, SolverStatus, SpatialGroups, StatusReason, TrackChannel, TrackSeries,
    TrackSet, FACTOR_SCHEMA,
};
pub use objective::{
    factor_objective, factor_smooth_gradients, group_temporal_norm, lipschitz_h,
    project_elementwise_duals, project_group_duals, singular_value_threshold, step_sizes,
    temporal_difference, temporal_difference_adjoint, verify_step_condition,
};
pub use pdhg::{
    separate_common_factors, solve_common_factors_pdhg, solve_with_penalty, DualPenalty,
};
pub use synthetic::{generate, standard_suite, Expectation, SyntheticCase, SyntheticSpec};
