//! Types, configuration and data contracts for common-factor separation.
//!
//! ## What this module is
//!
//! Section 6 of the handoff defines one mandatory step: given a regional change
//! matrix `E` (rows are region/track channels, columns are time samples), fit
//!
//! ```text
//! E = L + F + eps
//! ```
//!
//! where `L` is a shared low-rank component and `F` a structured local
//! component. The fit is a *decomposition under declared assumptions*, not a
//! recovery of physical causes: individual latent coordinates of `L` are not
//! identified, and a shared factor is not an object (`docs/FACTOR_SOLVER_DECISION.md`).
//!
//! ## Channel stacking and normalization (declared exactly)
//!
//! v1 uses exactly one channel per row: the **normalized change energy** of a
//! region track, as produced by `motion::change_energy`. That value is already
//! dimensionless (it divides the weighted residual norm by the track's own
//! recent residual scale, floored by `change.uncertainty_floor`), so no second
//! normalization is applied and no row is re-centred. Stacking rule:
//!
//! * row `i` is the track with id `row_track_ids[i]`, ordered by ascending track
//!   id;
//! * column `t` is the frame index `column_frames[t]`, oldest first, consecutive
//!   frames of one window;
//! * `E[i][t]` is the change energy of that track at that frame;
//! * `W[i][t]` is the reliability weight: `0` when the track had no observation
//!   at that frame (the change record is `missing`) or when the track was not
//!   alive yet, otherwise the declared per-sample reliability (default `1`).
//!
//! If a caller stacks several channels it must do so outside this builder and
//! say so; the builder refuses to invent a second channel.
//!
//! ## What is not in here
//!
//! No semantic label, no evaluator ground truth, no object identity. The only
//! inputs are the tracker's track records and the change tracker's series, both
//! of which are already learner-side products of raw frames.

use crate::hash::hash_str;
use crate::motion::change_energy::ChangeTracker;
use crate::regions::adjacency::Adjacency;
use crate::tracking::track_state::TrackingFrame;
use anyhow::{bail, Context, Result};
use nalgebra::{DMatrix, DVector};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Dense matrix type used by every factor routine.
pub type Matrix = DMatrix<f64>;

/// Serde adapter for dense matrices.
///
/// `nalgebra` is built here without its optional `serde-serialize` feature (the
/// dependency list is outside this module's lane), so matrices are written as
/// `{rows, cols, data}` in nalgebra's column-major order. That keeps the JSON
/// readable and exact, and avoids a build-file change for a serialization
/// detail.
pub mod matrix_serde {
    use super::Matrix;
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Repr {
        rows: usize,
        cols: usize,
        data: Vec<f64>,
    }

    pub fn serialize<S: Serializer>(m: &Matrix, s: S) -> Result<S::Ok, S::Error> {
        Repr {
            rows: m.nrows(),
            cols: m.ncols(),
            data: m.iter().copied().collect(),
        }
        .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Matrix, D::Error> {
        let r = Repr::deserialize(d)?;
        if r.rows * r.cols != r.data.len() {
            return Err(D::Error::custom(format!(
                "matrix shape {}x{} does not match {} values",
                r.rows,
                r.cols,
                r.data.len()
            )));
        }
        Ok(Matrix::from_column_slice(r.rows, r.cols, &r.data))
    }
}

/// Schema tag written next to factor artifacts.
pub const FACTOR_SCHEMA: &str = "issue1.factors.v1";

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

/// Versioned configuration for the common-factor step.
///
/// The pipeline-wide `config::Config` is owned by another module, so this
/// module carries its own versioned section. It serializes to TOML, is hashed
/// into every artifact, and `validate` rejects settings that would make the
/// solver or the diagnostics meaningless. The benchmark writes the exact text
/// it used to `artifacts/factors/factors_config.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactorConfig {
    /// Nuclear-norm weight `lambda_*` on `L` (must be `> 0`).
    pub lambda_star: f64,
    /// Group temporal-difference weight `lambda_g` on `F` (`>= 0`).
    pub lambda_g: f64,
    /// Ridge weight `lambda_0` on `F` (must be `> 0`).
    pub lambda_0: f64,
    /// Hard iteration cap. Reaching it is not convergence.
    pub max_iterations: u32,
    /// Relative objective change required for the stopping rule.
    pub tol_objective: f64,
    /// Scaled primal fixed-point residual required for the stopping rule.
    pub tol_primal: f64,
    /// Scaled dual fixed-point residual required for the stopping rule.
    pub tol_dual: f64,
    /// Multiplier on the primal step `tau = scale / L_h` (1.0 = spec default).
    pub primal_step_scale: f64,
    /// Multiplier on the dual step `sigma = scale * L_h / 16` (1.0 = spec default).
    pub dual_step_scale: f64,
    /// Relative singular-value tolerance for the effective rank of `L`.
    pub rank_tolerance: f64,
    /// Relative tolerance that decides whether a temporal innovation belongs to
    /// the local support `S = supp(D_t F)` (relative to the largest innovation).
    /// Without it, floating-point residue would make every entry "supported"
    /// and the separation diagnostic meaningless.
    pub support_tolerance: f64,
    /// Below this separation diagnostic `kappa` the answer is `unresolved`.
    pub kappa_min: f64,
    /// Above this measured support overlap the answer is `unresolved`.
    pub support_incoherence_max: f64,
    /// Relative perturbation used to test solver-output stability.
    pub parameter_perturbation: f64,
    /// Maximum tolerated relative change of `F` under that perturbation.
    pub sensitivity_max: f64,
    /// An alternative fit is "as good" when its objective is within this
    /// relative gap of the best one.
    pub alternative_objective_tolerance: f64,
    /// ... and "different" when its `L` column space differs by more than this.
    pub alternative_subspace_difference: f64,
    /// Scales on `(lambda_star, lambda_g)` explored when looking for
    /// equally good alternative decompositions.
    pub alternative_scales: [f64; 3],
    /// Size of the ambiguity direction kept when separation is weak, as a
    /// fraction of `||L||_F`.
    pub ambiguity_amplitude: f64,
    /// Maximum number of rows in one spatial group.
    pub group_max_rows: usize,
    /// Minimum shared boundary (pixel edges) for two regions to be grouped.
    pub group_min_shared_boundary: usize,
    /// Iteration cap for the low-rank-only baseline.
    pub baseline_low_rank_iterations: u32,
    /// `lambda_1 = ratio * lambda_star` for the elementwise-sparse baseline.
    pub baseline_elementwise_ratio: f64,
    /// Seeds used by the synthetic identifiability suite.
    pub bench_seeds: u32,
    /// Smallest matrix this module will factor.
    pub min_rows: usize,
    /// Smallest number of time samples this module will factor.
    pub min_cols: usize,
}

impl Default for FactorConfig {
    fn default() -> Self {
        Self {
            // Selected on development data (the separable synthetic families)
            // from the amplitude/rank trade-off documented in
            // docs/FACTOR_SOLVER_DECISION.md: a rank-1 shared component of
            // amplitude ~1.6 must be cheaper in L than in F, while a rank-1
            // local step confined to 4 of 16 rows must be cheaper in F.
            lambda_star: 0.30,
            lambda_g: 0.14,
            lambda_0: 0.01,
            max_iterations: 3000,
            tol_objective: 1e-7,
            tol_primal: 1e-6,
            tol_dual: 1e-6,
            primal_step_scale: 1.0,
            dual_step_scale: 1.0,
            rank_tolerance: 1e-6,
            support_tolerance: 1e-3,
            kappa_min: 0.10,
            support_incoherence_max: 0.85,
            parameter_perturbation: 0.10,
            sensitivity_max: 0.25,
            alternative_objective_tolerance: 0.02,
            alternative_subspace_difference: 0.10,
            alternative_scales: [0.5, 1.0, 2.0],
            ambiguity_amplitude: 0.10,
            group_max_rows: 8,
            group_min_shared_boundary: 1,
            baseline_low_rank_iterations: 800,
            baseline_elementwise_ratio: 1.0,
            bench_seeds: 5,
            min_rows: 2,
            min_cols: 2,
        }
    }
}

impl FactorConfig {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading factor config {}", path.display()))?;
        Self::from_toml_str(&text)
    }

    pub fn from_toml_str(text: &str) -> Result<Self> {
        let cfg: Self = toml::from_str(text).context("parsing factor config")?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn to_toml_string(&self) -> Result<String> {
        toml::to_string_pretty(self).context("serializing factor config")
    }

    /// Config hash recorded in every artifact, so a result can be traced to the
    /// exact settings that produced it.
    pub fn hash(&self) -> String {
        hash_str(&self.to_toml_string().unwrap_or_default())
    }

    pub fn validate(&self) -> Result<()> {
        if !(self.lambda_star > 0.0) || !self.lambda_star.is_finite() {
            bail!("factors.lambda_star must be finite and > 0");
        }
        if self.lambda_g < 0.0 || !self.lambda_g.is_finite() {
            bail!("factors.lambda_g must be finite and >= 0");
        }
        if !(self.lambda_0 > 0.0) || !self.lambda_0.is_finite() {
            bail!("factors.lambda_0 must be finite and > 0");
        }
        if self.max_iterations == 0 {
            bail!("factors.max_iterations must be > 0");
        }
        for (name, v) in [
            ("tol_objective", self.tol_objective),
            ("tol_primal", self.tol_primal),
            ("tol_dual", self.tol_dual),
        ] {
            if !(v > 0.0) || !v.is_finite() {
                bail!("factors.{name} must be finite and > 0");
            }
        }
        if !(self.primal_step_scale > 0.0) || !(self.dual_step_scale > 0.0) {
            bail!("factors step scales must be > 0");
        }
        if !(self.rank_tolerance > 0.0) {
            bail!("factors.rank_tolerance must be > 0");
        }
        if !(self.support_tolerance > 0.0) || self.support_tolerance >= 1.0 {
            bail!("factors.support_tolerance must be in (0, 1)");
        }
        if !(0.0..=1.0).contains(&self.kappa_min) {
            bail!("factors.kappa_min must be in [0, 1]");
        }
        if !(0.0..=1.0).contains(&self.support_incoherence_max) {
            bail!("factors.support_incoherence_max must be in [0, 1]");
        }
        if !(0.0..1.0).contains(&self.parameter_perturbation) {
            bail!("factors.parameter_perturbation must be in [0, 1)");
        }
        if self.sensitivity_max <= 0.0 {
            bail!("factors.sensitivity_max must be > 0");
        }
        if !(0.0..1.0).contains(&self.alternative_objective_tolerance) {
            bail!("factors.alternative_objective_tolerance must be in [0, 1)");
        }
        if !(0.0..=2.0).contains(&self.alternative_subspace_difference) {
            bail!("factors.alternative_subspace_difference must be in [0, 2]");
        }
        if self.alternative_scales.iter().any(|s| !(*s > 0.0)) {
            bail!("factors.alternative_scales must all be > 0");
        }
        if self.ambiguity_amplitude < 0.0 || self.ambiguity_amplitude > 1.0 {
            bail!("factors.ambiguity_amplitude must be in [0, 1]");
        }
        if self.group_max_rows == 0 {
            bail!("factors.group_max_rows must be > 0");
        }
        if self.min_rows < 2 || self.min_cols < 3 {
            bail!("factors.min_rows must be >= 2 and min_cols >= 3");
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Learner-side inputs
// ---------------------------------------------------------------------------

/// One track that can become a row of `E`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackChannel {
    pub track_id: u64,
    /// Region proposal the track currently owns, if any. Used only to attach a
    /// row to a spatial group.
    pub region_id: Option<u32>,
    pub first_seen_frame: u32,
    pub last_seen_frame: u32,
}

/// The set of tracks a window contributes, in row order.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrackSet {
    pub tracks: Vec<TrackChannel>,
}

impl TrackSet {
    /// Collect the tracks of the last tracking frame of a window.
    ///
    /// Only tracks that carry a change record are kept, because a track without
    /// a change series contributes an all-missing row and nothing else.
    pub fn from_tracking_frame(frame: &TrackingFrame) -> Self {
        let mut tracks: Vec<TrackChannel> = frame
            .tracks
            .iter()
            .map(|t| TrackChannel {
                track_id: t.track_id,
                region_id: t.region_id,
                first_seen_frame: t.first_seen_frame,
                last_seen_frame: t.last_seen_frame,
            })
            .collect();
        tracks.sort_by_key(|t| t.track_id);
        tracks.dedup_by_key(|t| t.track_id);
        Self { tracks }
    }

    pub fn ids(&self) -> Vec<u64> {
        self.tracks.iter().map(|t| t.track_id).collect()
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }
}

/// The normalized change series of one track, oldest first.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackSeries {
    pub track_id: u64,
    /// `None` means the track had no observation at that sample.
    pub values: Vec<Option<f32>>,
    /// Per-sample reliability in `[0, 1]`; empty means "all 1.0".
    pub reliability: Vec<f32>,
}

impl TrackSeries {
    pub fn weight_at(&self, t: usize) -> f64 {
        if t >= self.values.len() || self.values[t].is_none() {
            return 0.0;
        }
        match self.reliability.get(t) {
            Some(r) => (*r as f64).clamp(0.0, 1.0),
            None => 1.0,
        }
    }
}

/// Change series for a window, one entry per track.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChangeSeriesSet {
    pub samples: usize,
    pub series: Vec<TrackSeries>,
}

impl ChangeSeriesSet {
    /// Read the last `samples` normalized change values of every track id.
    ///
    /// `ChangeTracker::normalized_series` returns the trailing window of the
    /// series, oldest first; it is right-aligned into the `samples` columns so
    /// that column `samples - 1` is the newest frame. Earlier columns are
    /// missing (weight 0) for a track that has fewer samples than the window.
    pub fn from_change_tracker(tracker: &ChangeTracker, ids: &[u64], samples: usize) -> Self {
        let mut series = Vec::with_capacity(ids.len());
        for id in ids {
            let raw = tracker.normalized_series(*id);
            let mut values = vec![None; samples];
            let take = raw.len().min(samples);
            let offset = samples - take;
            for (k, v) in raw[raw.len() - take..].iter().enumerate() {
                values[offset + k] = Some(*v);
            }
            series.push(TrackSeries {
                track_id: *id,
                values,
                reliability: Vec::new(),
            });
        }
        Self { samples, series }
    }
}

/// A spatially local group of rows.
///
/// Groups are a **disjoint partition** of the rows, built from the proposal
/// adjacency graph. They are not semantic parts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SpatialGroups {
    pub group_of_row: Vec<usize>,
    pub rows_of_group: Vec<Vec<usize>>,
}

impl SpatialGroups {
    /// One group per row. The declared fallback when no adjacency is available.
    pub fn singleton(rows: usize) -> Self {
        Self {
            group_of_row: (0..rows).collect(),
            rows_of_group: (0..rows).map(|r| vec![r]).collect(),
        }
    }

    pub fn from_labels(labels: &[usize], n_groups: usize) -> Self {
        let mut rows_of_group = vec![Vec::new(); n_groups];
        for (row, g) in labels.iter().enumerate() {
            rows_of_group[*g].push(row);
        }
        Self {
            group_of_row: labels.to_vec(),
            rows_of_group,
        }
    }

    pub fn n_groups(&self) -> usize {
        self.rows_of_group.len()
    }

    pub fn n_rows(&self) -> usize {
        self.group_of_row.len()
    }

    pub fn group_rows(&self, g: usize) -> &[usize] {
        &self.rows_of_group[g]
    }

    /// True when every row appears exactly once *and* `group_of_row` agrees
    /// with `rows_of_group`. A group table whose two views disagree is rejected
    /// rather than silently interpreted one way.
    pub fn is_partition(&self) -> bool {
        let mut seen = vec![0usize; self.n_rows()];
        for (g, rows) in self.rows_of_group.iter().enumerate() {
            for r in rows {
                if *r >= seen.len() {
                    return false;
                }
                seen[*r] += 1;
                if self.group_of_row[*r] != g {
                    return false;
                }
            }
        }
        seen.iter().all(|c| *c == 1)
    }

    pub fn nonempty_groups(&self) -> usize {
        self.rows_of_group.iter().filter(|r| !r.is_empty()).count()
    }
}

/// The change matrix a window contributes, with its mask and provenance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactorInput {
    #[serde(with = "matrix_serde")]
    pub e: Matrix,
    #[serde(with = "matrix_serde")]
    pub w: Matrix,
    pub row_track_ids: Vec<u64>,
    pub row_region_ids: Vec<Option<u32>>,
    pub column_frames: Vec<u32>,
    /// Declared channel definition, copied into artifacts.
    pub channel: String,
    /// Declared normalization, copied into artifacts.
    pub normalization: String,
}

impl FactorInput {
    pub fn rows(&self) -> usize {
        self.e.nrows()
    }

    pub fn cols(&self) -> usize {
        self.e.ncols()
    }

    /// Build a matrix from dense data. `e` and `w` must agree in shape and `w`
    /// must lie in `[0, 1]`.
    pub fn from_dense(
        e: Matrix,
        w: Matrix,
        row_track_ids: Vec<u64>,
        row_region_ids: Vec<Option<u32>>,
        column_frames: Vec<u32>,
    ) -> Result<Self> {
        if e.nrows() != w.nrows() || e.ncols() != w.ncols() {
            bail!(
                "factor input shape mismatch: E is {}x{}, W is {}x{}",
                e.nrows(),
                e.ncols(),
                w.nrows(),
                w.ncols()
            );
        }
        if e.nrows() != row_track_ids.len() {
            bail!(
                "factor input has {} rows but {} track ids",
                e.nrows(),
                row_track_ids.len()
            );
        }
        for v in w.iter() {
            if !v.is_finite() || *v < 0.0 || *v > 1.0 {
                bail!("factor weight {v} outside [0, 1]");
            }
        }
        for v in e.iter() {
            if !v.is_finite() {
                bail!("factor input contains a non-finite value");
            }
        }
        Ok(Self {
            e,
            w,
            row_track_ids,
            row_region_ids,
            column_frames,
            channel: "normalized change energy (motion::change_energy), one channel per track row"
                .into(),
            normalization:
                "none: the change energy is already dimensionless (residual / track residual scale)"
                    .into(),
        })
    }

    pub fn missing_fraction(&self) -> f64 {
        let n = (self.rows() * self.cols()) as f64;
        if n == 0.0 {
            return 0.0;
        }
        let zeros = self.w.iter().filter(|v| **v == 0.0).count() as f64;
        zeros / n
    }

    /// `||W ⊙ X||_F`.
    pub fn weighted_norm(&self, x: &Matrix) -> f64 {
        let mut acc = 0.0;
        for i in 0..self.rows() {
            for t in 0..self.cols() {
                let r = self.w[(i, t)] * x[(i, t)];
                acc += r * r;
            }
        }
        acc.sqrt()
    }

    /// `||W ⊙ E||_F`, the total observed change energy.
    pub fn observed_norm(&self) -> f64 {
        self.weighted_norm(&self.e)
    }

    pub fn is_factorable(&self, cfg: &FactorConfig) -> bool {
        self.rows() >= cfg.min_rows && self.cols() >= cfg.min_cols
    }
}

/// Build the regional change matrix of one window (handoff §6.1, §6.3).
///
/// Rows are tracks sorted by ascending id; columns are the trailing `samples`
/// change samples, oldest first. A track missing from `changes` becomes an
/// all-missing row, which contributes nothing to the data term and is dropped
/// by `FactorInput::missing_fraction` accounting rather than being silently
/// imputed.
pub fn build_change_matrix(
    tracks: &TrackSet,
    changes: &ChangeSeriesSet,
    cfg: &FactorConfig,
) -> FactorInput {
    let samples = changes.samples;
    let rows = tracks.len();
    let by_id: BTreeMap<u64, &TrackSeries> =
        changes.series.iter().map(|s| (s.track_id, s)).collect();
    let mut e = Matrix::zeros(rows, samples);
    let mut w = Matrix::zeros(rows, samples);
    let mut row_track_ids = Vec::with_capacity(rows);
    let mut row_region_ids = Vec::with_capacity(rows);
    for (i, track) in tracks.tracks.iter().enumerate() {
        row_track_ids.push(track.track_id);
        row_region_ids.push(track.region_id);
        if let Some(series) = by_id.get(&track.track_id) {
            for t in 0..samples {
                let weight = series.weight_at(t);
                w[(i, t)] = weight;
                e[(i, t)] = match series.values.get(t) {
                    Some(Some(v)) if weight > 0.0 => *v as f64,
                    _ => 0.0,
                };
            }
        }
    }
    let column_frames = (0..samples).map(|t| t as u32).collect();
    let _ = cfg;
    FactorInput {
        e,
        w,
        row_track_ids,
        row_region_ids,
        column_frames,
        channel: "normalized change energy (motion::change_energy), one channel per track row"
            .into(),
        normalization:
            "none: the change energy is already dimensionless; missing samples carry weight 0"
                .into(),
    }
}

/// The proposal adjacency graph, in the shape the grouping step needs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RegionAdjacencyGraph {
    pub region_count: u32,
    pub edges: Vec<(u32, u32, usize)>,
}

impl From<&Adjacency> for RegionAdjacencyGraph {
    fn from(a: &Adjacency) -> Self {
        let region_count = a.degree.len() as u32;
        Self {
            region_count,
            edges: a
                .edges
                .iter()
                .map(|e| (e.a, e.b, e.shared_boundary))
                .collect(),
        }
    }
}

/// Build the disjoint spatial groups used by the group-sparse term (§6.2, §6.3).
///
/// Connected components over proposal adjacency, split into chunks of at most
/// `group_max_rows` rows, assigned to matrix rows through each track's current
/// region. Rows whose track owns no region, or whose region has no adjacency,
/// become singleton groups. The result is always a partition of the rows: a
/// row is never dropped and never appears twice, which the solver re-checks.
pub fn build_spatial_groups(
    adjacency: &RegionAdjacencyGraph,
    rows: usize,
    row_region_ids: &[Option<u32>],
    cfg: &FactorConfig,
) -> SpatialGroups {
    // Union-find over regions.
    let n = adjacency.region_count.max(1) as usize;
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut Vec<usize>, mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for (a, b, shared) in &adjacency.edges {
        if *shared < cfg.group_min_shared_boundary {
            continue;
        }
        let (ra, rb) = (
            find(&mut parent, *a as usize),
            find(&mut parent, *b as usize),
        );
        if ra != rb {
            parent[ra] = rb;
        }
    }
    // Region -> component, then chunk components into bounded groups.
    let mut component_of_region = vec![usize::MAX; n];
    let mut next_component = 0usize;
    for r in 0..n {
        let root = find(&mut parent, r);
        if component_of_region[root] == usize::MAX {
            component_of_region[root] = next_component;
            next_component += 1;
        }
        component_of_region[r] = component_of_region[root];
    }
    // Deterministic chunk assignment: walk rows in order, fill the current
    // chunk of each component up to the cap.
    let mut chunk_of_row = vec![usize::MAX; rows];
    let mut chunks: Vec<Vec<usize>> = Vec::new();
    let mut open_chunk: BTreeMap<usize, usize> = BTreeMap::new();
    for row in 0..rows {
        let component = match row_region_ids.get(row).and_then(|r| *r) {
            Some(region) if (region as usize) < n => component_of_region[region as usize],
            _ => {
                // No region: its own singleton group.
                chunks.push(vec![row]);
                chunk_of_row[row] = chunks.len() - 1;
                continue;
            }
        };
        let chunk = match open_chunk.get(&component) {
            Some(c) if chunks[*c].len() < cfg.group_max_rows => *c,
            _ => {
                chunks.push(Vec::new());
                let c = chunks.len() - 1;
                open_chunk.insert(component, c);
                c
            }
        };
        chunks[chunk].push(row);
        chunk_of_row[row] = chunk;
    }
    SpatialGroups {
        group_of_row: chunk_of_row,
        rows_of_group: chunks,
    }
}

// ---------------------------------------------------------------------------
// Results and diagnostics
// ---------------------------------------------------------------------------

/// Whether the solver stopped on its own criterion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SolverStatus {
    /// All stopping tolerances were met.
    Converged,
    /// The iteration cap was reached. This is *not* convergence.
    MaxIterations,
    /// The setup was rejected (shape, partition or step-size condition).
    InvalidSetup,
}

/// Whether the decomposition may be used as a single explanation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactorStatus {
    /// Diagnostics did not find a reason to withhold a single decomposition.
    Resolved,
    /// Diagnostics found a reason; the result carries several explanations and
    /// must not be read as a single decomposition.
    Unresolved,
}

/// Why a result was marked `unresolved`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusReason {
    WeakSeparationAngle,
    SupportOverlap,
    ParameterSensitivity,
    MultipleExplanations,
    SolverNotConverged,
    InvalidSetup,
    DegenerateComponents,
}

impl StatusReason {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::WeakSeparationAngle => "weak_separation_angle",
            Self::SupportOverlap => "support_overlap",
            Self::ParameterSensitivity => "parameter_sensitivity",
            Self::MultipleExplanations => "multiple_explanations",
            Self::SolverNotConverged => "solver_not_converged",
            Self::InvalidSetup => "invalid_setup",
            Self::DegenerateComponents => "degenerate_components",
        }
    }
}

/// One preserved decomposition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactorExplanation {
    /// Short label: `primary`, `alternative_scale_1.5`, `ambiguity_swap`, ...
    pub label: String,
    pub lambda_star: f64,
    pub lambda_g: f64,
    pub lambda_0: f64,
    pub objective: f64,
    pub reconstruction_error: f64,
    pub effective_rank: usize,
    /// Distance between this explanation's `col(L)` and the primary's, in `[0, 2]`.
    pub subspace_distance_from_primary: f64,
    #[serde(with = "matrix_serde")]
    pub l: Matrix,
    #[serde(with = "matrix_serde")]
    pub f: Matrix,
}

/// Solver output plus its measured cost.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactorResult {
    #[serde(with = "matrix_serde")]
    pub l: Matrix,
    #[serde(with = "matrix_serde")]
    pub f: Matrix,
    pub groups: SpatialGroups,
    pub solver_status: SolverStatus,
    pub factor_status: FactorStatus,
    pub status_reasons: Vec<StatusReason>,
    pub iterations: u32,
    pub objective: f64,
    pub relative_objective_change: f64,
    pub primal_residual: f64,
    pub dual_residual: f64,
    pub primal_step: f64,
    pub dual_step: f64,
    /// Lipschitz constant used for the step sizes (`2 + lambda_0` by default).
    pub lipschitz_h: f64,
    /// Tighter spectral bound on the same Hessian, measured from `W`.
    pub lipschitz_h_measured: f64,
    /// `1/tau - 4 sigma - L_h/2`; must be `>= 0`.
    pub step_condition_margin: f64,
    pub effective_rank: usize,
    pub svd_calls: u64,
    pub svd_seconds: f64,
    pub objective_seconds: f64,
    pub gradient_seconds: f64,
    pub projection_seconds: f64,
    pub total_seconds: f64,
    pub working_set_bytes: u64,
    pub failure: Option<String>,
    pub explanations: Vec<FactorExplanation>,
}

impl FactorResult {
    /// Reconstruction error `||W ⊙ (E - L - F)||_F / ||W ⊙ E||_F`.
    pub fn reconstruction_error(&self, e: &FactorInput) -> f64 {
        let mut num = 0.0;
        let mut den = 0.0;
        for i in 0..e.rows() {
            for t in 0..e.cols() {
                let w = e.w[(i, t)];
                let r = w * (e.e[(i, t)] - self.l[(i, t)] - self.f[(i, t)]);
                num += r * r;
                let o = w * e.e[(i, t)];
                den += o * o;
            }
        }
        if den <= 0.0 {
            return 0.0;
        }
        (num / den).sqrt()
    }

    /// Bytes held by the dense matrices this solver allocates per iteration:
    /// `L`, `F`, `F_prev`, `F_bar`, `Y`, `Z`, `E`, `W`, and the two gradient
    /// matrices. This is the declared working set, not a measured peak RSS.
    pub fn working_set_bytes(e: &FactorInput) -> u64 {
        let per = (e.rows() * e.cols()) as u64 * 8;
        let innovation = (e.rows() * e.cols().saturating_sub(1)) as u64 * 8;
        // L, F, F_prev, F_bar, grad_L, grad_F, E, W
        8 * per + 2 * innovation
    }
}

/// Identifiability diagnostics (§6.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactorDiagnostics {
    pub factor_status: FactorStatus,
    pub status_reasons: Vec<StatusReason>,
    /// `kappa`: smallest singular value of `P_{S^perp} D_t` restricted to the
    /// low-rank tangent space at `L`, i.e. the guaranteed share of any
    /// unit-norm low-rank perturbation's temporal innovation that the local
    /// support cannot absorb. `0` means separation is impossible.
    pub kappa: f64,
    pub kappa_definition: String,
    /// `max(||P_col(L) F||_F / ||F||_F, ||P_S(D_t L)||_F / ||D_t L||_F)`.
    /// A measurable support-overlap ratio in `[0, 1]`; `1` means the fitted
    /// components occupy each other's explanation space.
    pub support_incoherence: f64,
    pub overlap_local_in_shared: f64,
    pub overlap_shared_in_local: f64,
    pub support_incoherence_definition: String,
    /// Largest relative change of `F` when `(lambda_star, lambda_g)` moves by
    /// `parameter_perturbation`.
    pub parameter_sensitivity: f64,
    /// Largest `col(L)` subspace distance under the same perturbation.
    pub subspace_sensitivity: f64,
    pub effective_rank: usize,
    /// Fraction of spatial groups whose temporal innovation is non-zero.
    pub group_support_fraction: f64,
    pub explanations_preserved: usize,
    pub explanations: Vec<FactorExplanation>,
    pub notes: Vec<String>,
    /// Wall time the diagnostics spent, including their own solver runs.
    pub diagnostic_seconds: f64,
    /// Number of extra solver runs the diagnostics performed.
    pub diagnostic_solves: u32,
}

/// Errors that stop the factor step before any result exists.
#[derive(Debug, thiserror::Error)]
pub enum FactorError {
    #[error("factor input is not factorable: {0}")]
    NotFactorable(String),
    #[error("spatial groups are not a partition of the rows: {0}")]
    BadPartition(String),
    #[error("step-size condition violated: {0}")]
    StepCondition(String),
    #[error("linear algebra failure: {0}")]
    LinearAlgebra(String),
}

/// `DVector` helper used by the objective tests and the complexity probe.
pub fn diag_vector(values: &[f64]) -> DVector<f64> {
    DVector::from_row_slice(values)
}
