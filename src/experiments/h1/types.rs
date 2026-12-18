use serde::{Deserialize, Serialize};

/// Every threshold of the experiment, loaded from the versioned H1 TOML.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct H1Config {
    pub width: usize,
    pub height: usize,
    pub frames: usize,
    pub development_seeds: Vec<u64>,
    pub test_seeds: Vec<u64>,

    /// Flow confidence model (spec 4.3).
    pub sigma0_px: f64,
    pub kappa: f64,
    pub w_min: f64,
    pub sigma_fb_px: f64,

    /// Motion models and EM (spec 4.5-4.8).
    pub max_modes: usize,
    pub min_support_points: usize,
    pub em_iterations: usize,
    pub em_tolerance: f64,
    pub em_restarts: usize,
    pub covariance_floor: f64,
    pub flexible_basis: usize,
    pub lambda_deform: f64,

    /// Spatial and temporal regularisation (spec 4.6).
    pub lambda_spatial: f64,
    /// Stage B: region-growing threshold on normalised boundary strength. None keeps the
    /// motion-defined components (protocol amendment v6).
    pub stage_b_threshold: Option<f64>,
    /// Stage B inverted construction: motion proposes the partition, an image edge is admitted as
    /// a boundary only where the two sides disagree in motion (protocol R7 (registration record, H1_PROTOCOL.md)).
    pub stage_b_motion: bool,
    /// Neighbour potential in the E-step (protocol R8 (registration record, H1_PROTOCOL.md)): the declared spatial term.
    pub use_spatial: bool,
    /// Amendment v9: a pixel takes a trajectory's mode only if its own flow is consistent with it.
    pub trajectory_consistency: bool,
    pub sigma_intensity: f64,
    pub sigma_velocity: f64,
    pub lambda_temporal: f64,
    /// Use long-term point trajectories as the unit of motion assignment (spec 5).
    pub use_trajectories: bool,
    pub max_displacement_px: f64,
    pub trajectory_step: usize,
    /// Decay of interpolated-flow confidence with distance from a measured point, pixels.
    pub dense_confidence_decay_px: f64,
    /// Scale of the confidence penalty for disagreement between neighbouring tracked points.
    pub dense_disagreement_scale_px: f64,

    /// Model selection (spec 4.8).
    pub block_px: usize,
    pub block_frames: usize,
    pub bic_margin: f64,
    /// Modes whose predictions differ by less than this on every observation are merged
    /// before support components are built. Noise inside one body can otherwise produce
    /// several statistically distinguishable but physically identical layers.
    pub mode_merge_tolerance_px: f64,
    /// Spatial-coherence penalty weight inside the mode-selection criterion. A real surface
    /// yields one or a few compact supports; flow noise inside one body yields many scattered
    /// fragments, so a mode is charged for the number of connected components it needs.
    pub lambda_coherence: f64,
    /// Components smaller than this do not count as fragments of a mode's support.
    pub coherence_min_px: usize,
    /// Correlation length of the flow residual inside a coherent region, in pixels.
    /// Measured by the Q3 diagnostic: the residual autocorrelation drops below 1/e at 3 px,
    /// identically on every development seed (see Q3_FLOW_UNCERTAINTY_DIAGNOSTIC.md). It is
    /// the number of neighbouring pixels whose error must be treated as one observation.
    pub n_x_px: f64,
    /// Multiplier on the reported flow uncertainty, measured by the Q3 diagnostic: inside a body
    /// the forward-backward sigma is optimistic by this factor (median r 2.77 against 1.0 after
    /// calibration). It is a measured calibration constant with its provenance, not a tuning knob.
    pub sigma_inflation: f64,
    /// Diagnostic override for the flow estimator's per-level iteration count. None uses the
    /// production value. Used only by h1-synth-sweep to measure convergence.
    pub flow_iterations_override: Option<u32>,
    /// Chi-square threshold for the boundary evidence test, 2 degrees of freedom, 95%.
    pub boundary_chi2: f64,
    /// Enable the boundary evidence test between adjacent modes.
    pub use_boundary_test: bool,
    /// Collapse components that converged onto the same motion. Off by default: the first
    /// implementation over-collapsed (see H1_DEV_STATUS.md), and it stays off until the
    /// collapse criterion is right.
    pub dedupe_duplicate_modes: bool,
    /// Initialise components by clustering the observed flow, instead of starting every
    /// component at the same global solution.
    pub init_from_flow: bool,

    /// Support components and ambiguity (spec 6).
    pub min_component_px: usize,
    pub ambiguity_margin: f64,

    /// Metrics (spec 10).
    pub tau_overlap: f64,
    pub pair_sample_seed: u64,
    pub pair_sample_max: usize,
}

impl Default for H1Config {
    fn default() -> Self {
        Self {
            width: 160,
            height: 120,
            frames: 8,
            development_seeds: vec![11, 13, 17, 19, 23, 29, 31, 37],
            test_seeds: vec![101, 103, 107, 109, 113, 127, 131, 137, 139, 149],
            sigma0_px: 0.5,
            kappa: 1.0,
            w_min: 0.05,
            sigma_fb_px: 1.0,
            max_modes: 4,
            min_support_points: 40,
            em_iterations: 40,
            em_tolerance: 1e-4,
            em_restarts: 3,
            covariance_floor: 0.25,
            flexible_basis: 2,
            lambda_deform: 0.1,
            lambda_spatial: 1.0,
            stage_b_threshold: None,
            stage_b_motion: false,
            use_spatial: false,
            trajectory_consistency: false,
            sigma_intensity: 0.15,
            sigma_velocity: 1.0,
            lambda_temporal: 0.5,
            use_trajectories: false,
            max_displacement_px: 12.0,
            trajectory_step: 2,
            dense_confidence_decay_px: 3.0,
            dense_disagreement_scale_px: 0.5,
            block_px: 8,
            block_frames: 4,
            bic_margin: 2.0,
            mode_merge_tolerance_px: 0.0,
            lambda_coherence: 1.0,
            coherence_min_px: 8,
            n_x_px: 3.0,
            sigma_inflation: 2.8,
            flow_iterations_override: None,
            boundary_chi2: 5.991,
            use_boundary_test: false,
            dedupe_duplicate_modes: false,
            init_from_flow: true,
            min_component_px: 30,
            ambiguity_margin: 0.15,
            tau_overlap: 0.2,
            pair_sample_seed: 7,
            pair_sample_max: 20000,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Rgb(pub [u8; 3]);

/// One rendered frame with evaluator-side truth kept in a separate structure.
#[derive(Debug, Clone)]
pub struct Frame {
    pub index: usize,
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// Flow field, dense, one vector per pixel.
#[derive(Debug, Clone)]
pub struct FlowField {
    pub width: usize,
    pub height: usize,
    pub u: Vec<f32>,
    pub v: Vec<f32>,
    /// Confidence in [0,1] per pixel; zero means invalid.
    pub confidence: Vec<f32>,
    /// Per-pixel propagated flow uncertainty in pixels. At a tracked point it is the estimator's
    /// own uncertainty (round-trip residual combined with the local system's conditioning); at an
    /// interpolated pixel it grows with the distance from the nearest tracked point and with the
    /// disagreement between the tracked points around it. This replaces a single scalar inflation
    /// with a directional, per-point Sigma_flow(x).
    pub sigma: Vec<f32>,
}

impl FlowField {
    /// Propagated flow uncertainty at a pixel, in pixels. Falls back to the nominal value when a
    /// field was built without one (for example a ground-truth flow field).
    pub fn sigma_at(&self, x: usize, y: usize, fallback: f64) -> f64 {
        let i = y * self.width + x;
        match self.sigma.get(i) {
            Some(s) if s.is_finite() && *s > 0.0 => *s as f64,
            _ => fallback,
        }
    }

    pub fn at(&self, x: usize, y: usize) -> [f32; 2] {
        let i = y * self.width + x;
        [self.u[i], self.v[i]]
    }
    pub fn confidence_at(&self, x: usize, y: usize) -> f32 {
        self.confidence[y * self.width + x]
    }
}

/// Evaluator-only truth. Never passed to inference.
#[derive(Debug, Clone)]
pub struct FrameTruth {
    pub frame: usize,
    /// Physical object id per pixel, 0 = background.
    pub object_id: Vec<u16>,
    /// Motion-mode id per pixel, 0 = background.
    pub mode_id: Vec<u16>,
    pub true_flow: FlowField,
}

/// An observation handed to inference: pixels, positions, flow, confidence, covariance.
#[derive(Debug, Clone)]
pub struct Observation {
    pub x: f64,
    pub y: f64,
    pub frame: usize,
    pub flow: [f64; 2],
    pub weight: f64,
    pub variance: f64,
    pub intensity: [f64; 3],
    pub visible: bool,
    /// Trajectory this observation belongs to, or `usize::MAX` when each observation is
    /// its own unit. Observations of one trajectory share a single latent assignment.
    pub group: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelFamily {
    Affine,
    Flexible,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerFit {
    pub mode: usize,
    pub family: ModelFamily,
    /// Affine coefficients [a00,a01,a02,a10,a11,a12].
    pub affine: [f64; 6],
    pub flexible: Vec<f64>,
    pub support: f64,
    pub covariance: f64,
}

/// The three mode counts, kept separate on purpose. `modes_declared` is what was fitted;
/// `modes_effective` counts components that actually hold support; `modes_predictively_distinct`
/// counts motion patterns whose predictions differ on a fixed common grid.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModeCounts {
    pub modes_declared: usize,
    pub modes_effective: usize,
    pub modes_predictively_distinct: usize,
    /// Diagnostic only. Never alters the selected model and never merges supports.
    pub parameter_distance_diagnostic: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerResult {
    pub modes: usize,
    pub uncertain_modes: bool,
    pub bic: f64,
    /// In-sample mixture log-likelihood (log-sum-exp over components, including log alpha_k).
    pub log_likelihood: f64,
    pub held_out_log_likelihood: f64,
    pub iterations: usize,
    pub converged: bool,
    pub restarts: usize,
    /// Three separate mode counts (Stage 0 item 5 / E-5). A declared count alone hides
    /// duplicates.
    pub mode_counts: ModeCounts,
    /// Mahalanobis statistics of the boundary evidence test, one per adjacent mode pair.
    #[serde(default)]
    pub boundary_statistics: Vec<f64>,
}

/// Per-pixel output. One visible surface assignment per opaque pixel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PixelLabel {
    pub x: usize,
    pub y: usize,
    pub motion_model_id: u32,
    pub support_component_id: u32,
    pub posterior_confidence: f32,
    pub visibility: VisibilityStatus,
    pub ambiguity: AmbiguityStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisibilityStatus {
    Visible,
    Occluded,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AmbiguityStatus {
    Resolved,
    Unresolved,
}

/// A spatially connected support with one motion model. Not a physical unit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupportComponent {
    pub id: u32,
    pub motion_model_id: u32,
    pub pixels: usize,
    pub mean_confidence: f32,
    pub bbox: [usize; 4],
    pub physical_relationship: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct H1FrameResult {
    pub frame: usize,
    pub layer: LayerResult,
    pub components: Vec<SupportComponent>,
    pub labels: Vec<PixelLabel>,
}
