//! Versioned output schema.
//!
//! One `WindowSnapshot` per output window, plus one `RunManifest` per run. The
//! schema version is in every snapshot and in the manifest; a field whose
//! meaning changes forces a version bump. Diagnostics are first-class fields,
//! not log lines: caps, recall loss, refusals and ambiguity all travel with the
//! result.

use crate::config::Config;
use crate::graph::{CandidateEdge, GraphDiagnostics};
use crate::input::validation::ValidationReport;
use crate::logging::MachineInfo;
use crate::motion::change_energy::ChangeEnergyRecord;
use crate::motion::ego_motion::EgoMotionEstimate;
use crate::motion::residual_flow::ResidualStats;
use crate::regions::descriptor::Visibility;
use crate::regions::proposal::BBox;
use crate::tracking::occlusion::OcclusionEvidence;
use crate::tracking::track_state::{
    IdentityHypothesis, MergeEvent, SplitEvent, TrackState, TruncationReport,
};
use crate::vision::feature_points::FeatureSet;
use crate::vision::image_ops::WorkingScaleLoss;
use crate::vision::optical_flow::FlowStats;
use crate::vision::oversegmentation::{MethodComparison, SegDiagnostics};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Timings {
    pub total_ms: f64,
    pub ingest_ms: f64,
    pub working_scale_ms: f64,
    pub segmentation_ms: f64,
    pub alternative_segmentation_ms: f64,
    pub features_ms: f64,
    pub flow_ms: f64,
    pub ego_motion_ms: f64,
    pub residual_ms: f64,
    pub regions_ms: f64,
    pub tracking_ms: f64,
    pub change_ms: f64,
    pub units_ms: f64,
    pub graph_ms: f64,
    pub overlay_ms: f64,
}

impl Timings {
    pub fn accumulate(&mut self, other: &Timings) {
        self.total_ms += other.total_ms;
        self.ingest_ms += other.ingest_ms;
        self.working_scale_ms += other.working_scale_ms;
        self.segmentation_ms += other.segmentation_ms;
        self.alternative_segmentation_ms += other.alternative_segmentation_ms;
        self.features_ms += other.features_ms;
        self.flow_ms += other.flow_ms;
        self.ego_motion_ms += other.ego_motion_ms;
        self.residual_ms += other.residual_ms;
        self.regions_ms += other.regions_ms;
        self.tracking_ms += other.tracking_ms;
        self.change_ms += other.change_ms;
        self.units_ms += other.units_ms;
        self.graph_ms += other.graph_ms;
        self.overlay_ms += other.overlay_ms;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameRecord {
    pub sequence: u64,
    pub timestamp_ns: u64,
    pub width: u32,
    pub height: u32,
    pub color_space: String,
    pub depth_present: bool,
    pub depth_metric: bool,
    pub confirmed_actions: usize,
    pub unconfirmed_actions: usize,
    pub calibration_present: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionRecord {
    pub region_id: u32,
    pub area: usize,
    pub centroid: [f64; 2],
    pub bbox: BBox,
    pub mean_rgb: [f32; 3],
    pub compactness: f32,
    pub aspect: f32,
    pub residual_mean: [f32; 2],
    pub residual_magnitude: f32,
    pub residual_valid: usize,
    pub residual_uncertainty_px: f32,
    pub residual_insufficient: bool,
    pub residual_coherent: bool,
    pub residual_interpolated: bool,
    pub visibility: Visibility,
    pub visible_fraction: f32,
}

/// Compact, snapshot-sized view of a factor-solve result. The full matrices and
/// the whole diagnostics record are written next to the run by the factor CLI;
/// this is what belongs in the per-window snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactorRecord {
    pub factor_status: String,
    pub status_reasons: Vec<String>,
    pub solver_status: String,
    pub rows: usize,
    pub columns: usize,
    pub iterations: u32,
    pub objective: f64,
    /// Share of the total change energy the shared component `F` absorbed:
    /// `||F||_F^2 / ||E||_F^2`. Not the synthetic-suite faF, which needs a known
    /// ground-truth local component that the pipeline does not have.
    pub share_absorbed_by_f: f64,
    /// The same share for the local component `L`.
    pub share_absorbed_by_l: f64,
    pub effective_rank_l: f64,
    pub kappa: f64,
    pub support_incoherence: f64,
    pub parameter_sensitivity: f64,
    /// Plain statement of what the numbers mean for this window.
    pub interpretation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackRecord {
    pub track_id: u64,
    pub state: TrackState,
    pub age: u32,
    pub frames_since_update: u32,
    pub first_seen_frame: u32,
    pub last_seen_frame: u32,
    pub region_id: Option<u32>,
    pub parents: Vec<u64>,
    pub children: Vec<u64>,
    pub motion_compensated_iou: f32,
    pub assignment_cost: f64,
    pub identity_ambiguous: bool,
    pub hypotheses: Vec<IdentityHypothesis>,
    pub occlusion: Option<OcclusionEvidence>,
    pub visibility: Option<Visibility>,
    pub change: Option<ChangeEnergyRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmbiguitySet {
    pub id: String,
    pub competing: Vec<String>,
    pub evidence: Vec<String>,
    pub missing_observation: String,
    pub resolvable_under_current_sensing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PredictorCounts {
    pub linear_extrapolation: u32,
    pub constant_hold: u32,
    pub no_history: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeSummary {
    pub tracks_with_change: usize,
    pub mean_normalized: f32,
    pub max_normalized: f32,
    pub missing_observations: u32,
    pub predictors: PredictorCounts,
    pub beats_baseline_fraction: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowSnapshot {
    pub schema_version: String,
    pub crate_version: String,
    pub config_hash: String,
    pub input_hash: String,
    pub window_index: u32,
    pub first_frame: u32,
    pub last_frame: u32,
    pub frame: FrameRecord,
    pub working_scale: WorkingScaleLoss,
    pub segmentation: SegDiagnostics,
    pub segmentation_alternative: Option<MethodComparison>,
    pub features: FeatureSet,
    pub flow: Option<FlowStats>,
    pub ego_motion: Option<EgoMotionEstimate>,
    pub residual: Option<ResidualStats>,
    pub regions: Vec<RegionRecord>,
    /// Residual motion either side of every shared region boundary, normal to it.
    /// This is the evidence that can tell inside-object from across-boundary.
    #[serde(default)]
    pub boundary_residuals: Vec<crate::motion::residual_flow::BoundaryResidual>,
    pub tracks: Vec<TrackRecord>,
    pub splits: Vec<SplitEvent>,
    pub merges: Vec<MergeEvent>,
    pub tracking_truncation: TruncationReport,
    pub new_tracks: Vec<u64>,
    pub occluded_tracks: Vec<u64>,
    pub reappeared_tracks: Vec<u64>,
    pub terminated_tracks: Vec<u64>,
    pub change: ChangeSummary,
    pub graph: Option<GraphDiagnostics>,
    pub graph_edges: Vec<CandidateEdge>,
    pub ambiguity_sets: Vec<AmbiguitySet>,
    /// Candidate unit hypotheses and the verdict for this window. Absent when
    /// the analysis could not run at all.
    pub units: Option<crate::units::UnitAnalysis>,
    /// Long-term trajectory summary over the run's history (mission 4.1-4.3). The
    /// full per-sample trajectories are not stored per snapshot; this records what
    /// the representation contains so a reader can see it was built.
    #[serde(default)]
    pub trajectories: Option<crate::trajectory::TrajectorySummary>,
    /// Relation hypotheses over the run's track history. Computed once at the end
    /// of the run, because a relation needs more than one window of evidence, and
    /// attached to the final snapshot.
    #[serde(default)]
    pub relations: Vec<crate::relations::PairComparison>,
    /// Hierarchy hypotheses, MDL scores and ambiguity sets over the same history.
    #[serde(default)]
    pub hierarchy: Option<crate::hierarchy::HierarchyReport>,
    /// Common-factor separation (V2 6). `None` when the factor solver was not
    /// run for this window. When present, the record carries the solver's own
    /// status verbatim, including `unresolved`, plus the diagnostics that made
    /// it unresolved. The factor estimate is a decomposition, not an object.
    #[serde(default)]
    pub factor: Option<FactorRecord>,
    pub timings_ms: Timings,
    /// Hash of the snapshot content with measured timings and this field
    /// itself zeroed. Two runs on the same input and configuration must produce
    /// the same value; it is the reproducibility check, because wall-clock
    /// timings legitimately differ.
    pub content_hash: String,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
}

impl WindowSnapshot {
    pub fn content_hash_value(&self) -> String {
        let mut copy = self.clone();
        copy.timings_ms = Timings::default();
        copy.content_hash = String::new();
        match serde_json::to_string(&copy) {
            Ok(text) => crate::hash::hash_str(&text),
            Err(_) => "fnv1a128:serialisation-error".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactRecord {
    pub path: String,
    pub kind: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunManifest {
    pub schema_version: String,
    pub crate_version: String,
    pub config_path: String,
    pub config_hash: String,
    pub config_effective_toml: String,
    pub input_path: String,
    pub input_hash: String,
    pub git_commit: String,
    pub machine: MachineInfo,
    pub started_at_utc: String,
    pub finished_at_utc: String,
    pub total_ms: f64,
    pub frames: usize,
    pub windows: usize,
    pub stage_totals_ms: Timings,
    pub validation: ValidationReport,
    pub peak_rss_kb: Option<u64>,
    pub artifacts: Vec<ArtifactRecord>,
    /// Exactly which paths the learner read. The evaluator's ground truth is
    /// never in this list.
    pub learner_inputs: Vec<String>,
    pub notes: Vec<String>,
}

impl RunManifest {
    pub fn schema_version(cfg: &Config) -> String {
        cfg.output.schema_version.clone()
    }
}
