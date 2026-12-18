//! Versioned configuration.
//!
//! Every threshold, bound and weight used anywhere in the pipeline lives here
//! and is loaded from a TOML file. Code modules must not carry their own
//! numeric thresholds; if a value needs a default it belongs in
//! `configs/default.toml`. `Config::validate` enforces the invariants that the
//! code relies on, so a malformed configuration fails before any frame is
//! processed instead of silently changing behaviour.

use crate::hash::hash_str;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    pub input: InputConfig,
    pub working: WorkingConfig,
    pub oversegmentation: OversegmentationConfig,
    pub features: FeaturesConfig,
    pub flow: FlowConfig,
    pub ego_motion: EgoMotionConfig,
    pub residual_flow: ResidualFlowConfig,
    pub tracking: TrackingConfig,
    pub change: ChangeConfig,
    pub graph: GraphConfig,
    pub units: UnitsConfig,
    pub relations: RelationsConfig,
    pub hierarchy: HierarchyConfig,
    pub output: OutputConfig,
    pub scenario_s1: ScenarioS1Config,
    pub scenario_s2: ScenarioMultiConfig,
    pub scenario_s3: ScenarioMultiConfig,
    pub scenario_s4: ScenarioMultiConfig,
    pub scenario_s5: ScenarioMultiConfig,
    pub scenario_s6: ScenarioMultiConfig,
}

/// Parameters shared by the multi-body scenarios S2 (articulated) and S3
/// (contact). The *structure* of each scenario is fixed by its renderer; these
/// values vary its geometry, colours and speed.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioMultiConfig {
    pub seed: u64,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub fps: u32,
    pub supersample: u32,
    /// Half-size of the main body (S2 torso) or of each contacting unit (S3).
    pub body_radius_px: [f32; 2],
    /// Half-size of a limb (S2 only).
    pub limb_radius_px: [f32; 2],
    /// Angular speed of each limb about its pivot, radians per frame (S2 only).
    pub limb_omega_rad_per_frame: [f32; 2],
    /// Pivot offset of each limb from the torso centre (S2 only).
    pub limb_pivot_px: [f32; 2],
    /// Translation of the whole structure, pixels per frame.
    pub translation_px_per_frame: [f32; 2],
    /// Visible gap between the two units (S3 only).
    pub gap_px: f32,
    pub noise_sigma: f32,
    pub background_mode: String,
    pub depth_mode: String,
    /// Control variant: when true every body gets its own velocity relative to
    /// the background and to the other bodies. The base condition keeps the
    /// shared motion the scenario is built around, so the two conditions differ
    /// only in the motion, not in the scene or the ground truth.
    pub differential_motion: bool,
    /// Per-body velocity for the differential condition, pixels per frame.
    pub body_velocity_px_per_frame: [[f32; 2]; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputConfig {
    pub strict: bool,
    pub max_width: u32,
    pub max_height: u32,
    pub min_timestamp_step_ns: u64,
    pub max_timestamp_gap_ns: u64,
    pub max_invalid_depth_fraction: f32,
    pub require_monotonic_timestamps: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkingConfig {
    pub max_width: u32,
    pub max_height: u32,
    pub min_scale: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OversegmentationConfig {
    pub method: String,
    pub target_regions: u32,
    pub compactness: f64,
    pub iterations: u32,
    pub min_region_px: u32,
    pub cap_max_regions: u32,
    pub boundary_lambda: f64,
    pub boundary_weight_mode: String,
    pub boundary_beta: f64,
    pub connectivity_passes: u32,
    pub compare_alternative: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeaturesConfig {
    pub max_features: u32,
    pub min_eigenvalue: f64,
    pub min_distance_px: u32,
    pub window_radius: u32,
    pub grid_cells: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowConfig {
    pub pyramid_levels: u32,
    pub window_radius: u32,
    pub iterations: u32,
    pub min_eigenvalue: f64,
    pub fb_error_max_px: f32,
    pub max_displacement_px: f32,
    pub consistency_cell_px: u32,
    pub consistency_mad_k: f32,
    pub consistency_min_neighbors: u32,
    /// Spacing of the additional dense tracking grid, in working-scale pixels.
    /// 0 disables it. These points exist so that most regions carry motion
    /// evidence instead of only the few regions a corner detector likes.
    pub dense_step_px: u32,
    /// Compute the dense field for the boundary-normal residual statistic only.
    /// The sparse field still drives ego-motion, region residuals and the unit
    /// stage; dense evidence is used where it helps and nowhere else.
    pub dense_for_boundaries: bool,
    /// Dense regularised flow (V2 5.3). Supplements the sparse LK field so that
    /// flat regions still carry a motion measurement.
    pub dense: DenseFlowConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DenseFlowConfig {
    /// `horn_schunck` is the only implemented dense method.
    pub method: String,
    /// Smoothness weight of the Horn-Schunck functional.
    pub alpha: f32,
    pub iterations: u32,
    pub pyramid_levels: u32,
    /// Grid spacing of the returned point set, in working-scale pixels.
    pub step_px: u32,
    pub uncertainty_scale_px: f32,
    pub uncertainty_floor_px: f32,
    pub uncertainty_cap_px: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelationsConfig {
    /// Fraction of the pair series used to fit; the rest is held out.
    pub fit_fraction: f64,
    /// Minimum aligned frames for a pair to be compared.
    pub min_frames: u32,
    /// Largest number of motion groups compared pairwise.
    pub max_groups: u32,
    /// Residual-motion tolerance recorded for reference; grouping itself uses
    /// k-means with a BIC-chosen group count.
    pub group_tolerance_px: f32,
    pub kmeans_iterations: u32,
    /// Relative score margin inside which two relation families are both kept.
    pub ambiguity_margin_relative: f64,
    /// Absolute score margin, applied when the best held-out loss is near zero
    /// and a relative margin would keep nothing in play.
    pub ambiguity_margin_absolute: f64,
    /// Description-length penalty per fitted parameter, relative to held-out size.
    pub structure_penalty_per_param: f64,
    /// Weight of member-shape stability in the contact and deformable families.
    pub shape_weight: f64,
    /// Two adjacent regions share the same motion when the median difference of
    /// their residual vectors, divided by their combined uncertainty, is at or
    /// below this z. This is the merge evidence the pair-offset series cannot
    /// supply, since independent constant-velocity dynamics predicts a constant
    /// offset just as well as a coupling does.
    pub residual_agreement_z: f32,
    /// Appearance gate for a merge candidate: adjacent regions whose mean colours
    /// differ by more than this in RGB distance are not merged even when the
    /// motion evidence supports it. Colour can veto a merge, never create one.
    pub merge_colour_max_distance: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HierarchyConfig {
    pub beam_width: u32,
    pub beam_iterations: u32,
    pub max_merges: u32,
    pub max_family_candidates: u32,
    pub structure_bits_per_unit: f64,
    pub structure_bits_per_edge: f64,
    pub bits_per_parameter: f64,
    pub dynamics_bits_per_family: f64,
    /// Parameters each unit needs for its own motion state, charged per component.
    pub dynamics_params_per_unit: f64,
    pub ambiguity_margin: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EgoMotionConfig {
    pub ransac_iterations: u32,
    pub inlier_threshold_px: f64,
    pub min_inliers: u32,
    pub refine_passes: u32,
    pub homography_rms_improvement: f64,
    pub homography_max_condition: f64,
    pub min_spread_px: f64,
    pub seed: u64,
    pub pure_rotation_translation_px: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResidualFlowConfig {
    pub min_valid_points: u32,
    pub uncertainty_floor_px: f32,
    pub coherent_magnitude_px: f32,
    /// Minimum boundary pixels on each side before a boundary-normal residual
    /// difference is reported for an adjacent region pair.
    pub boundary_min_samples: u32,
    /// How far to either side of the boundary the two residual estimates are
    /// sampled, in pixels. Sampling the boundary pixel itself resolves both sides
    /// to nearly the same field point on a smoothed dense field, which reports a
    /// difference of zero no matter how the two regions actually move.
    pub boundary_offset_px: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackingConfig {
    pub max_tracks: u32,
    pub max_regions: u32,
    pub gating_cost: f64,
    pub w_overlap: f64,
    pub w_residual: f64,
    pub w_shape: f64,
    pub w_appearance: f64,
    pub w_time: f64,
    pub residual_scale_px: f32,
    pub ambiguity_margin: f64,
    pub max_occlusion_frames: u32,
    pub reassoc_min_score: f64,
    /// Maximum predicted-centroid distance, in pixels, at which a dormant track may
    /// be re-associated with a reappearing region. The effective gate grows as
    /// `reassoc_max_distance_px * sqrt(windows_since_update)`, because a track that
    /// has been unobserved for several windows has a proportionally less certain
    /// predicted position. Without this a reappearing object whose visible part is
    /// small fails the overlap test and is adopted by a new track.
    pub reassoc_max_distance_px: f64,
    /// Weight of the predicted-position term in the assignment cost, applied to
    /// tracks that missed at least one observation. It is the only evidence that is
    /// not stale for a dormant track.
    pub w_predicted_position: f64,
    /// Motion-consistency gate for a track that is currently observed. A region whose
    /// centroid is further from the track's own camera-compensated prediction than
    /// `base + slack * own_speed` is not that track's object: the object is hidden and
    /// the region is background. Rejecting the adoption is what lets the track go
    /// dormant instead of drifting, which is what S4 exposed.
    pub motion_consistency_base_px: f64,
    pub motion_consistency_speed_slack: f64,
    pub occlusion_covered_fraction: f64,
    pub split_overlap_min: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeConfig {
    pub history_window: u32,
    pub uncertainty_window: u32,
    pub uncertainty_floor: f32,
    pub w_vx: f32,
    pub w_vy: f32,
    pub w_area: f32,
    pub scale_vx_px: f32,
    pub scale_vy_px: f32,
    pub scale_log_area: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphConfig {
    pub d_loc: u32,
    pub q_max: u32,
    pub d_nonloc: u32,
    pub d_total: u32,
    pub tau_max: u32,
    pub min_abs_association: f32,
    pub zero_variance_eps: f32,
    pub signature_bins: u32,
    pub min_series_len: u32,
}

/// Candidate-unit hypotheses: grouping tracks by motion evidence, then comparing
/// partitions and relations under an explicit description-length score.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitsConfig {
    /// Tracks whose mean residual motion differs by less than this share one
    /// motion cohort.
    pub motion_tolerance_px: f32,
    /// A cohort is only analysed if its tracks are explained by the image-motion
    /// model to within this residual magnitude.
    pub model_consistent_tolerance_px: f32,
    /// A cohort must cover at least this fraction of the frame to be analysed.
    pub min_cohort_area_fraction: f32,
    /// Largest number of units considered inside one cohort.
    pub max_units: u32,
    pub kmeans_iterations: u32,
    pub kmeans_seed: u64,
    /// Colour deviations are divided by this before entering the residual sum of
    /// squares, so colour and motion are on comparable scales.
    pub colour_scale: f32,
    /// Passes of spatial smoothing over the colour partition.
    pub grow_passes: u32,
    /// Relative description-length margin inside which two hypotheses are
    /// treated as indistinguishable.
    pub ambiguity_margin_relative: f64,
    /// Relative motion between members above this counts as observed relative
    /// motion, which is what makes a rigidity claim testable at all.
    pub relative_motion_observed_px: f32,
    pub residual_floor: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputConfig {
    pub schema_version: String,
    pub window_frames: u32,
    pub write_overlay: bool,
    pub overlay_scale: u32,
    pub overlay_flow_scale: f32,
    pub overlay_residual_min_px: f32,
    /// Gaps up to this many working-scale pixels between parts of one unit are
    /// bridged before its contour is traced, so a unit that is partly hidden
    /// behind another unit still draws as one outline.
    pub overlay_bridge_px: u32,
    pub write_jsonl: bool,
    /// Attach the reasoning stages (relations, hierarchy, common-factor) to the
    /// last snapshot of every run. Without this they are reachable only through
    /// the separate check commands, which is how they came to be disconnected from
    /// the pipeline in the first place.
    pub attach_reasoning: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioS1Config {
    pub seed: u64,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub fps: u32,
    pub object_count: u32,
    pub supersample: u32,
    pub platform_velocity_px_per_frame: [f32; 2],
    pub independent_jitter_px: f32,
    pub object_radius_px: [f32; 2],
    pub gap_px: [f32; 2],
    pub noise_sigma: f32,
    pub background_mode: String,
    pub depth_mode: String,
    /// Control variant: when true every body gets its own velocity relative to
    /// the background and to the other bodies. The base condition keeps the
    /// shared motion the scenario is built around, so the two conditions differ
    /// only in the motion, not in the scene or the ground truth.
    pub differential_motion: bool,
    /// Per-body velocity for the differential condition, pixels per frame.
    pub body_velocity_px_per_frame: [[f32; 2]; 3],
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading config {}", path.display()))?;
        Self::from_toml_str(&text).with_context(|| format!("parsing config {}", path.display()))
    }

    pub fn from_toml_str(text: &str) -> Result<Self> {
        let cfg: Config = toml::from_str(text)?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn to_toml_string(&self) -> Result<String> {
        Ok(toml::to_string_pretty(self)?)
    }

    /// Stable identity of the effective configuration, recorded in manifests.
    pub fn hash(&self) -> String {
        match serde_json::to_string(self) {
            Ok(s) => hash_str(&s),
            Err(_) => "fnv1a128:serialisation-error".to_string(),
        }
    }

    /// Invariants the pipeline relies on. Anything that would make a stage
    /// silently degenerate is rejected here.
    pub fn validate(&self) -> Result<()> {
        if self.version == 0 {
            bail!("config.version must be >= 1");
        }
        if self.input.max_width == 0 || self.input.max_height == 0 {
            bail!("input.max_width/height must be > 0");
        }
        if self.input.max_timestamp_gap_ns == 0 {
            bail!("input.max_timestamp_gap_ns must be > 0");
        }
        if !(0.0..=1.0).contains(&self.input.max_invalid_depth_fraction) {
            bail!("input.max_invalid_depth_fraction must be within [0, 1]");
        }
        if self.working.max_width < 32 || self.working.max_height < 32 {
            bail!("working.max_width/height must be >= 32");
        }
        if !(self.working.min_scale > 0.0 && self.working.min_scale <= 1.0) {
            bail!("working.min_scale must be within (0, 1]");
        }
        let os = &self.oversegmentation;
        if !matches!(os.method.as_str(), "slic" | "grid") {
            bail!("oversegmentation.method must be \"slic\" or \"grid\"");
        }
        if os.target_regions == 0 {
            bail!("oversegmentation.target_regions must be > 0");
        }
        if os.cap_max_regions < os.target_regions {
            bail!("oversegmentation.cap_max_regions must be >= target_regions");
        }
        if os.iterations == 0 {
            bail!("oversegmentation.iterations must be > 0");
        }
        if os.min_region_px == 0 {
            bail!("oversegmentation.min_region_px must be > 0");
        }
        if os.boundary_lambda < 0.0 {
            bail!("oversegmentation.boundary_lambda must be >= 0");
        }
        if !matches!(os.boundary_weight_mode.as_str(), "gradient" | "uniform") {
            bail!("oversegmentation.boundary_weight_mode must be \"gradient\" or \"uniform\"");
        }
        if os.boundary_beta < 0.0 {
            bail!("oversegmentation.boundary_beta must be >= 0");
        }
        if self.features.max_features == 0 {
            bail!("features.max_features must be > 0");
        }
        if self.features.min_eigenvalue <= 0.0 {
            bail!("features.min_eigenvalue must be > 0");
        }
        if self.features.window_radius == 0 {
            bail!("features.window_radius must be > 0");
        }
        if self.features.grid_cells == 0 {
            bail!("features.grid_cells must be > 0");
        }
        if self.flow.pyramid_levels == 0 || self.flow.pyramid_levels > 6 {
            bail!("flow.pyramid_levels must be within 1..=6");
        }
        if self.flow.iterations == 0 {
            bail!("flow.iterations must be > 0");
        }
        if self.flow.window_radius == 0 {
            bail!("flow.window_radius must be > 0");
        }
        if self.flow.min_eigenvalue <= 0.0 {
            bail!("flow.min_eigenvalue must be > 0");
        }
        if self.flow.fb_error_max_px <= 0.0 || self.flow.max_displacement_px <= 0.0 {
            bail!("flow.fb_error_max_px and flow.max_displacement_px must be > 0");
        }
        if self.flow.dense.method != "horn_schunck" {
            bail!("flow.dense.method must be \"horn_schunck\" (the implemented dense method)");
        }
        if self.flow.dense.alpha <= 0.0 {
            bail!("flow.dense.alpha must be > 0");
        }
        if self.flow.dense.iterations == 0 || self.flow.dense.pyramid_levels == 0 {
            bail!("flow.dense.iterations and flow.dense.pyramid_levels must be > 0");
        }
        if self.flow.dense.step_px == 0 {
            bail!("flow.dense.step_px must be > 0");
        }
        if !(self.flow.dense.uncertainty_floor_px > 0.0)
            || self.flow.dense.uncertainty_cap_px < self.flow.dense.uncertainty_floor_px
        {
            bail!("flow.dense uncertainty bounds must satisfy 0 < floor <= cap");
        }
        if self.flow.consistency_cell_px == 0 {
            bail!("flow.consistency_cell_px must be > 0");
        }
        let em = &self.ego_motion;
        if em.ransac_iterations == 0 {
            bail!("ego_motion.ransac_iterations must be > 0");
        }
        if em.inlier_threshold_px <= 0.0 {
            bail!("ego_motion.inlier_threshold_px must be > 0");
        }
        if em.min_inliers < 4 {
            bail!("ego_motion.min_inliers must be >= 4");
        }
        if !(em.homography_rms_improvement > 0.0 && em.homography_rms_improvement <= 1.0) {
            bail!("ego_motion.homography_rms_improvement must be within (0, 1]");
        }
        if em.homography_max_condition <= 0.0 {
            bail!("ego_motion.homography_max_condition must be > 0");
        }
        if self.tracking.max_tracks == 0 || self.tracking.max_regions == 0 {
            bail!("tracking.max_tracks and tracking.max_regions must be > 0");
        }
        if !(self.tracking.gating_cost > 0.0 && self.tracking.gating_cost <= 1.0) {
            bail!("tracking.gating_cost must be within (0, 1]");
        }
        let t = &self.tracking;
        for (name, v) in [
            ("w_overlap", t.w_overlap),
            ("w_residual", t.w_residual),
            ("w_shape", t.w_shape),
            ("w_appearance", t.w_appearance),
            ("w_time", t.w_time),
        ] {
            if v < 0.0 {
                bail!("tracking.{name} must be >= 0");
            }
        }
        let wsum = t.w_overlap + t.w_residual + t.w_shape + t.w_appearance + t.w_time;
        if wsum <= 0.0 {
            bail!("tracking assignment weights must not all be zero");
        }
        if t.residual_scale_px <= 0.0 {
            bail!("tracking.residual_scale_px must be > 0");
        }
        if !(0.0..=1.0).contains(&t.ambiguity_margin) {
            bail!("tracking.ambiguity_margin must be within [0, 1]");
        }
        if !(0.0..=1.0).contains(&t.occlusion_covered_fraction) {
            bail!("tracking.occlusion_covered_fraction must be within [0, 1]");
        }
        if !(0.0..=1.0).contains(&t.split_overlap_min) {
            bail!("tracking.split_overlap_min must be within [0, 1]");
        }
        let c = &self.change;
        if c.history_window < 3 {
            bail!("change.history_window must be >= 3");
        }
        if c.uncertainty_window < 2 {
            bail!("change.uncertainty_window must be >= 2");
        }
        if c.uncertainty_floor <= 0.0 {
            bail!("change.uncertainty_floor must be > 0");
        }
        for (name, v) in [
            ("scale_vx_px", c.scale_vx_px),
            ("scale_vy_px", c.scale_vy_px),
            ("scale_log_area", c.scale_log_area),
        ] {
            if v <= 0.0 {
                bail!("change.{name} must be > 0");
            }
        }
        for (name, v) in [("w_vx", c.w_vx), ("w_vy", c.w_vy), ("w_area", c.w_area)] {
            if v < 0.0 {
                bail!("change.{name} must be >= 0");
            }
        }
        let g = &self.graph;
        if g.q_max == 0 {
            bail!("graph.q_max must be > 0");
        }
        if g.d_total < g.d_loc {
            bail!("graph.d_total must be >= graph.d_loc");
        }
        if g.d_total > g.d_loc + g.d_nonloc {
            bail!("graph.d_total must be <= d_loc + d_nonloc");
        }
        if g.signature_bins == 0 {
            bail!("graph.signature_bins must be > 0");
        }
        if g.min_series_len < 2 {
            bail!("graph.min_series_len must be >= 2");
        }
        if g.zero_variance_eps <= 0.0 {
            bail!("graph.zero_variance_eps must be > 0");
        }
        let u = &self.units;
        if u.motion_tolerance_px <= 0.0 {
            bail!("units.motion_tolerance_px must be > 0");
        }
        if u.model_consistent_tolerance_px <= 0.0 {
            bail!("units.model_consistent_tolerance_px must be > 0");
        }
        if !(0.0..=1.0).contains(&u.min_cohort_area_fraction) {
            bail!("units.min_cohort_area_fraction must be within [0, 1]");
        }
        if u.max_units < 2 {
            bail!("units.max_units must be >= 2");
        }
        if u.kmeans_iterations == 0 {
            bail!("units.kmeans_iterations must be > 0");
        }
        if u.colour_scale <= 0.0 {
            bail!("units.colour_scale must be > 0");
        }
        if u.grow_passes == 0 {
            bail!("units.grow_passes must be > 0");
        }
        if !(0.0..1.0).contains(&u.ambiguity_margin_relative) {
            bail!("units.ambiguity_margin_relative must be within [0, 1)");
        }
        if u.relative_motion_observed_px <= 0.0 {
            bail!("units.relative_motion_observed_px must be > 0");
        }
        if u.residual_floor <= 0.0 {
            bail!("units.residual_floor must be > 0");
        }
        if self.output.schema_version.is_empty() {
            bail!("output.schema_version must not be empty");
        }
        if self.output.window_frames == 0 {
            bail!("output.window_frames must be > 0");
        }
        if self.output.overlay_scale == 0 {
            bail!("output.overlay_scale must be > 0");
        }
        if self.output.overlay_flow_scale <= 0.0 {
            bail!("output.overlay_flow_scale must be > 0");
        }
        if self.output.overlay_residual_min_px < 0.0 {
            bail!("output.overlay_residual_min_px must be >= 0");
        }
        if self.output.overlay_bridge_px == 0 {
            bail!("output.overlay_bridge_px must be > 0");
        }
        let s = &self.scenario_s1;
        if s.frames < 2 {
            bail!("scenario_s1.frames must be >= 2");
        }
        if s.supersample == 0 {
            bail!("scenario_s1.supersample must be > 0");
        }
        if s.width < 64 || s.height < 48 {
            bail!("scenario_s1 width/height too small for the scenario");
        }
        if s.object_count == 0 {
            bail!("scenario_s1.object_count must be > 0");
        }
        if !matches!(s.background_mode.as_str(), "gradient_blobs") {
            bail!("scenario_s1.background_mode must be \"gradient_blobs\"");
        }
        if !matches!(s.depth_mode.as_str(), "none" | "planar") {
            bail!("scenario_s1.depth_mode must be \"none\" or \"planar\"");
        }
        for (name, m) in [
            ("scenario_s2", &self.scenario_s2),
            ("scenario_s3", &self.scenario_s3),
            ("scenario_s4", &self.scenario_s4),
            ("scenario_s5", &self.scenario_s5),
            ("scenario_s6", &self.scenario_s6),
        ] {
            if m.frames < 2 {
                bail!("{name}.frames must be >= 2");
            }
            if m.supersample == 0 {
                bail!("{name}.supersample must be > 0");
            }
            if m.width < 64 || m.height < 48 {
                bail!("{name} width/height too small for the scenario");
            }
            if m.body_radius_px[0] <= 1.0 || m.body_radius_px[1] <= 1.0 {
                bail!("{name}.body_radius_px must be > 1");
            }
            if !matches!(m.background_mode.as_str(), "gradient_blobs") {
                bail!("{name}.background_mode must be \"gradient_blobs\"");
            }
            if !matches!(m.depth_mode.as_str(), "none" | "planar") {
                bail!("{name}.depth_mode must be \"none\" or \"planar\"");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_text() -> String {
        include_str!("../configs/default.toml").to_string()
    }

    #[test]
    fn default_config_parses_and_validates() {
        let cfg = Config::from_toml_str(&default_text()).expect("default config must parse");
        assert!(cfg.version >= 1);
        assert!(cfg.output.schema_version.starts_with("issue1.snapshot"));
    }

    #[test]
    fn dev_and_benchmark_configs_parse() {
        Config::from_toml_str(include_str!("../configs/dev.toml")).unwrap();
        Config::from_toml_str(include_str!("../configs/benchmark.toml")).unwrap();
    }

    #[test]
    fn unknown_field_is_rejected() {
        let mut text = default_text();
        text.push_str("\n[unexpected]\nx = 1\n");
        assert!(Config::from_toml_str(&text).is_err());
    }

    #[test]
    fn invalid_invariants_are_rejected() {
        let mut cfg = Config::from_toml_str(&default_text()).unwrap();
        cfg.graph.d_total = cfg.graph.d_loc + cfg.graph.d_nonloc + 5;
        assert!(cfg.validate().is_err());

        let mut cfg = Config::from_toml_str(&default_text()).unwrap();
        cfg.tracking.gating_cost = 0.0;
        assert!(cfg.validate().is_err());

        let mut cfg = Config::from_toml_str(&default_text()).unwrap();
        cfg.oversegmentation.cap_max_regions = 1;
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn config_hash_is_stable_and_sensitive() {
        let cfg = Config::from_toml_str(&default_text()).unwrap();
        let h1 = cfg.hash();
        let h2 = Config::from_toml_str(&default_text()).unwrap().hash();
        assert_eq!(h1, h2);
        let mut other = cfg.clone();
        other.tracking.gating_cost += 0.01;
        assert_ne!(h1, other.hash());
    }
}
