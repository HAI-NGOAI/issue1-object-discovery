//! Versioned configuration for Benchmark V2.
//!
//! Two files are registered and both are read here:
//!
//! * `configs/benchmark_v2.toml` — the scene set: geometry, motion and depth of
//!   every body in every scene. It is the input the generators are a pure
//!   function of, so a dataset is reproducible from this file plus a seed.
//! * `configs/benchmark_v2_thresholds.toml` — the acceptance thresholds, the
//!   replication seeds, the power analysis and the capability denominators.
//!   It is registered before any confirmatory run, in the same way
//!   `docs/ACCEPTANCE_THRESHOLDS.md` was registered before the v1 final split.
//!
//! Neither file is part of the perception path. Both are loaded with
//! `deny_unknown_fields`, so a typo fails instead of silently taking a default,
//! and `validate` rejects a registration that could not be executed as written.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

// ---------------------------------------------------------------------------
// Scene set
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchmarkV2Config {
    pub version: u32,
    pub scene_set_id: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub supersample: u32,
    pub noise_sigma: f32,
    /// How far a cast shadow darkens the background, 0 = no shadow.
    pub shadow_strength: f32,
    pub scene_1: SceneSeparation,
    pub scene_2: SceneIdenticalMotion,
    pub scene_3: SceneContact,
    pub scene_4: SceneArticulated,
    pub scene_5: SceneDeforming,
    pub scene_6: SceneCameraDepth,
    pub scene_7: SceneOcclusion,
    pub scene_8: SceneIllumination,
}

/// Scene 1: two separate bodies, different motion, one shared appearance.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneSeparation {
    pub frames: u32,
    pub radius_px: [f32; 2],
    pub start_a: [f32; 2],
    pub start_b: [f32; 2],
    /// Image velocity of body A, pixels per frame.
    pub velocity_a: [f32; 2],
    /// Image velocity of body B, pixels per frame. Must differ from A's.
    pub velocity_b: [f32; 2],
    /// Extra per-frame wobble added to B's path, so B's motion is not a
    /// constant-velocity translation.
    pub wobble_b_px: f32,
    pub wobble_period_frames: f32,
}

/// Scene 2: two separate bodies, identical motion, a gap that never closes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneIdenticalMotion {
    pub frames: u32,
    pub radius_px: [f32; 2],
    pub start_a: [f32; 2],
    pub start_b: [f32; 2],
    pub velocity: [f32; 2],
    /// Minimum gap between the two silhouettes that must hold on every frame.
    pub min_gap_px: f32,
}

/// Scene 3: two bodies in contact for the whole run, with independent motion.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneContact {
    pub frames: u32,
    pub radius_a_px: [f32; 2],
    pub radius_b_px: [f32; 2],
    /// How far the two silhouettes overlap, pixels. A positive value keeps them
    /// in contact; 0 would leave them tangent, which is numerically fragile.
    pub overlap_px: f32,
    /// Carrier translation shared by both bodies, pixels per frame.
    pub carrier_velocity: [f32; 2],
    /// B slides around A at this angular rate, radians per frame.
    pub slide_omega_rad_per_frame: f32,
    pub slide_phase_rad: f32,
}

/// Scene 4: one articulated body, three parts, parts move relative to each other.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneArticulated {
    pub frames: u32,
    pub torso_radii_px: [f32; 2],
    pub limb_length_px: f32,
    pub limb_radius_px: f32,
    /// Pivot offsets of the two limbs from the torso centre.
    pub limb_pivot_px: [f32; 2],
    /// Angular rate of each limb about its pivot, radians per frame.
    pub limb_omega_rad_per_frame: [f32; 2],
    pub limb_phase_rad: [f32; 2],
    pub carrier_velocity: [f32; 2],
}

/// Scene 5: one body whose outline deforms non-rigidly while it translates.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneDeforming {
    pub frames: u32,
    pub start: [f32; 2],
    pub radii_px: [f32; 2],
    pub velocity: [f32; 2],
    /// Outline harmonic amplitudes (k = 2, 3, 5).
    pub harmonic_amplitudes: [f32; 3],
    /// Angular rate of the deformation, radians per frame.
    pub deform_omega_rad_per_frame: f32,
}

/// Scene 6: camera motion with depth variation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneCameraDepth {
    pub frames: u32,
    pub pan_px_per_frame: [f32; 2],
    pub dolly_px_per_frame: [f32; 2],
    pub zoom_per_frame: f32,
    /// Depth of the background plane.
    pub background_depth: f32,
    /// Static body at this world position and depth: it never moves in the
    /// world, so all of its image motion is camera-induced.
    pub static_near: [f32; 2],
    pub static_near_depth: f32,
    pub static_far: [f32; 2],
    pub static_far_depth: f32,
    /// The one body with its own world motion.
    pub mover: [f32; 2],
    pub mover_depth: f32,
    pub mover_world_velocity: [f32; 2],
    pub body_radius_px: [f32; 2],
}

/// Scene 7: one occluded body, a similar distractor, at least three gaps.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneOcclusion {
    pub frames: u32,
    pub body_radius_px: [f32; 2],
    /// Oscillation of the target about the occluder centre.
    pub target_center_x: f32,
    pub target_center_y: f32,
    pub target_amplitude_px: f32,
    pub target_period_frames: f32,
    pub target_depth: f32,
    /// Static occluding bar.
    pub occluder_center_x: f32,
    pub occluder_half_width_px: f32,
    pub occluder_top_y: f32,
    pub occluder_bottom_y: f32,
    pub occluder_depth: f32,
    /// Similar-looking body crossing the occluder in the same depth layer.
    pub distractor_start_x: f32,
    pub distractor_center_y: f32,
    pub distractor_velocity_x: f32,
    pub distractor_depth: f32,
    /// A gap shorter than this is not counted as an identity event.
    pub min_gap_frames: u32,
}

/// Scene 8: changing illumination and cast shadows.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneIllumination {
    pub frames: u32,
    pub radius_a_px: [f32; 2],
    pub radius_b_px: [f32; 2],
    pub start_a: [f32; 2],
    pub start_b: [f32; 2],
    pub velocity_a: [f32; 2],
    pub velocity_b: [f32; 2],
    /// Shadow length in pixels; the shadow offset is this times the light
    /// direction.
    pub shadow_length_px: f32,
    pub light_phase_rad: f32,
    pub light_omega_rad_per_frame: f32,
    /// Global illumination gain at the start and end of the run.
    pub illumination_start: f32,
    pub illumination_end: f32,
}

impl BenchmarkV2Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading scene set {}", path.display()))?;
        Self::from_toml_str(&text).with_context(|| format!("parsing scene set {}", path.display()))
    }

    pub fn from_toml_str(text: &str) -> Result<Self> {
        let cfg: BenchmarkV2Config = toml::from_str(text)?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn to_toml_string(&self) -> Result<String> {
        Ok(toml::to_string_pretty(self)?)
    }

    /// Stable identity of the scene set, recorded in every manifest.
    pub fn digest(&self) -> String {
        match serde_json::to_string(self) {
            Ok(s) => crate::hash::hash_str(&s),
            Err(_) => "fnv1a128:serialisation-error".to_string(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.version == 0 {
            bail!("benchmark v2 config version must be >= 1");
        }
        if self.width == 0 || self.height == 0 || self.fps == 0 {
            bail!("width, height and fps must be > 0");
        }
        if self.supersample == 0 {
            bail!("supersample must be >= 1");
        }
        for (name, frames) in self.frame_counts() {
            if frames < 8 {
                bail!("{name}: {frames} frames is too few for a temporal benchmark (min 8)");
            }
        }
        if self.scene_1.velocity_a == self.scene_1.velocity_b {
            bail!(
                "scene 1 must contain two bodies with different motion; velocity_a == velocity_b"
            );
        }
        if self.scene_2.velocity != self.scene_2.velocity {
            bail!("scene 2 velocity is NaN");
        }
        if self.scene_2.min_gap_px <= 0.0 {
            bail!("scene 2 needs a positive min_gap_px: the gap is the only separating evidence");
        }
        if self.scene_3.overlap_px < 0.0 {
            bail!("scene 3 overlap_px must be >= 0 so the bodies stay in contact");
        }
        if self.scene_4.limb_length_px <= self.scene_4.torso_radii_px[0] {
            bail!("scene 4 limbs must reach outside the torso to be visible as parts");
        }
        if self.scene_5.harmonic_amplitudes.iter().any(|a| *a <= 0.0) {
            bail!("scene 5 needs positive harmonic amplitudes to deform");
        }
        if self.scene_6.static_near_depth <= 0.0
            || self.scene_6.static_far_depth <= 0.0
            || self.scene_6.mover_depth <= 0.0
            || self.scene_6.background_depth <= 0.0
        {
            bail!("scene 6 depths must be > 0");
        }
        if (self.scene_6.static_near_depth - self.scene_6.static_far_depth).abs() < 0.5 {
            bail!("scene 6 needs a real depth difference between the two static bodies");
        }
        if self.scene_6.mover_world_velocity == [0.0, 0.0] {
            bail!("scene 6 needs one body that really moves in the world");
        }
        if self.scene_7.occluder_half_width_px <= self.scene_7.body_radius_px[0] {
            bail!("scene 7 occluder must be wider than the body to hide it fully");
        }
        if self.scene_7.min_gap_frames == 0 {
            bail!("scene 7 min_gap_frames must be >= 1");
        }
        if self.scene_8.shadow_length_px <= 0.0 {
            bail!("scene 8 must cast a shadow");
        }
        if self.shadow_strength < 0.0 || self.shadow_strength > 0.95 {
            bail!("shadow_strength must be in [0, 0.95]");
        }
        Ok(())
    }

    pub fn frame_counts(&self) -> Vec<(&'static str, u32)> {
        vec![
            ("scene_1", self.scene_1.frames),
            ("scene_2", self.scene_2.frames),
            ("scene_3", self.scene_3.frames),
            ("scene_4", self.scene_4.frames),
            ("scene_5", self.scene_5.frames),
            ("scene_6", self.scene_6.frames),
            ("scene_7", self.scene_7.frames),
            ("scene_8", self.scene_8.frames),
        ]
    }
}

// ---------------------------------------------------------------------------
// Registered thresholds
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchmarkV2Thresholds {
    pub version: u32,
    pub registration_id: String,
    pub registered_at: String,
    pub registered_before_any_run: bool,
    pub scene_set_id: String,
    /// FNV-1a digest of the generated scene set at the registered dev seeds.
    /// A run refuses to proceed when the generators no longer produce it.
    pub scene_set_digest: String,
    pub historical: Historical,
    pub seeds: Seeds,
    pub power: Power,
    pub denominators: Denominators,
    pub thresholds: BTreeMap<String, SceneThreshold>,
    pub capability_rules: BTreeMap<String, CapabilityRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Historical {
    pub v1_thresholds_doc: String,
    pub v1_final_split_seeds: Vec<u64>,
    pub rule: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seeds {
    /// Development seeds: the minimum three per scene (D-6).
    pub dev: Vec<u64>,
    /// Validation seeds: used only to confirm a choice made on dev.
    pub val: Vec<u64>,
    /// Confirmatory seeds: the number fixed by the power analysis.
    pub confirmatory: Vec<u64>,
    pub confirmatory_n: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Power {
    pub alpha: f64,
    pub power: f64,
    pub delta_pair_f1: f64,
    pub sigma_pair_f1: f64,
    pub z_alpha_two_sided: f64,
    pub z_power: f64,
    /// `n = (z_alpha + z_power)^2 * sigma^2 / delta^2`, unrounded.
    pub n_required: f64,
    pub n_registered: usize,
    pub multiplicity: String,
    pub report: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Denominators {
    /// Scenes whose multi-body partition is well posed and can carry the
    /// discovery claim.
    pub discovery: Vec<String>,
    /// Scenes deliberately outside the discovery denominator, with the reason.
    pub excluded: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneThreshold {
    pub capability: String,
    pub metric: String,
    /// `at_least` or `at_most`. Registered with the number so the direction of a
    /// criterion cannot be flipped after a result is known.
    pub direction: String,
    pub threshold: f64,
    /// Metric that must hold at the same time; empty when one metric decides.
    pub also_required: Vec<String>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityRule {
    pub rule: String,
    pub scenes: Vec<String>,
    pub note: String,
}

impl BenchmarkV2Thresholds {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading thresholds {}", path.display()))?;
        Self::from_toml_str(&text).with_context(|| format!("parsing thresholds {}", path.display()))
    }

    pub fn from_toml_str(text: &str) -> Result<Self> {
        let t: BenchmarkV2Thresholds = toml::from_str(text)?;
        t.validate()?;
        Ok(t)
    }

    pub fn validate(&self) -> Result<()> {
        if self.version == 0 {
            bail!("thresholds version must be >= 1");
        }
        if !self.registered_before_any_run {
            bail!("a threshold file that was not registered before the run cannot gate a verdict");
        }
        if !self.scene_set_digest.starts_with("fnv1a128:") {
            bail!("scene_set_digest must be an fnv1a128 digest of the generated scene set");
        }
        // D-6: three seeds is the development minimum.
        if self.seeds.dev.len() < 3 {
            bail!(
                "dev needs at least 3 seeds (D-6); found {}",
                self.seeds.dev.len()
            );
        }
        if self.seeds.confirmatory.len() != self.seeds.confirmatory_n {
            bail!(
                "confirmatory seed list has {} entries but confirmatory_n is {}",
                self.seeds.confirmatory.len(),
                self.seeds.confirmatory_n
            );
        }
        if self.seeds.confirmatory_n < self.power.n_required.ceil() as usize {
            bail!(
                "confirmatory_n {} is below the power requirement {}",
                self.seeds.confirmatory_n,
                self.power.n_required.ceil()
            );
        }
        if self.power.alpha <= 0.0 || self.power.alpha >= 1.0 {
            bail!("power.alpha must be in (0, 1)");
        }
        if self.power.power <= 0.0 || self.power.power >= 1.0 {
            bail!("power.power must be in (0, 1)");
        }
        if self.power.delta_pair_f1 <= 0.0 || self.power.sigma_pair_f1 <= 0.0 {
            bail!("power.delta_pair_f1 and sigma_pair_f1 must be > 0");
        }
        // The registered seeds must not touch the v1 splits: the v1 final split
        // stays on record as executed once (section 16 of the master file).
        for seed in self
            .seeds
            .dev
            .iter()
            .chain(self.seeds.val.iter())
            .chain(self.seeds.confirmatory.iter())
        {
            if self.historical.v1_final_split_seeds.contains(seed) {
                bail!("seed {seed} belongs to the v1 final split and cannot be reused in v2");
            }
        }
        // D-5: S5 stays for tracking and identity but leaves the discovery
        // denominator, which is S1-S4 and S6, 5 of 5.
        let expected = ["S1", "S2", "S3", "S4", "S6"];
        if self.denominators.discovery != expected {
            bail!(
                "discovery denominator must be exactly {:?} (D-5: S5 stays for tracking and identity, 5 of 5 discovery scenes); found {:?}",
                expected,
                self.denominators.discovery
            );
        }
        for scene in expected {
            if self.denominators.excluded.contains_key(scene) {
                bail!("{scene} is both in the discovery denominator and excluded from it");
            }
        }
        for scene in ["S1", "S2", "S3", "S4", "S5", "S6", "S7", "S8"] {
            if !self.thresholds.contains_key(scene) {
                bail!("no threshold registered for {scene}");
            }
        }
        for (scene, th) in &self.thresholds {
            if th.metric.trim().is_empty() {
                bail!("{scene} has an empty metric name");
            }
            if !th.threshold.is_finite() {
                bail!("{scene} threshold is not finite");
            }
            if th.direction != "at_least" && th.direction != "at_most" {
                bail!(
                    "{scene} direction must be \"at_least\" or \"at_most\", found {:?}",
                    th.direction
                );
            }
            if th.capability.trim().is_empty() {
                bail!("{scene} names no capability");
            }
        }
        if self.capability_rules.is_empty() {
            bail!("no capability rules registered");
        }
        for (name, rule) in &self.capability_rules {
            if rule.scenes.is_empty() {
                bail!("capability rule {name} lists no scenes");
            }
            for scene in &rule.scenes {
                if !self.thresholds.contains_key(scene) {
                    bail!("capability rule {name} names {scene}, which has no threshold");
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_path(rel: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
    }

    #[test]
    fn registered_scene_set_parses_and_validates() {
        let cfg = BenchmarkV2Config::load(&repo_path("configs/benchmark_v2.toml")).unwrap();
        assert_eq!(cfg.scene_set_id, "issue1-benchmark-v2/v1");
        assert!(cfg.digest().starts_with("fnv1a128:"));
        assert_eq!(cfg.frame_counts().len(), 8);
    }

    #[test]
    fn registered_thresholds_parse_and_validate() {
        let th = BenchmarkV2Thresholds::load(&repo_path("configs/benchmark_v2_thresholds.toml"))
            .unwrap();
        assert!(th.registered_before_any_run);
        assert_eq!(
            th.denominators.discovery,
            vec!["S1", "S2", "S3", "S4", "S6"]
        );
        assert_eq!(th.seeds.confirmatory_n, th.seeds.confirmatory.len());
        assert!(th.seeds.confirmatory_n >= 24);
    }

    #[test]
    fn a_scene_set_with_identical_velocities_is_rejected() {
        let mut cfg = BenchmarkV2Config::load(&repo_path("configs/benchmark_v2.toml")).unwrap();
        cfg.scene_1.velocity_b = cfg.scene_1.velocity_a;
        let err = cfg.validate().unwrap_err().to_string();
        assert!(err.contains("scene 1"), "{err}");
    }

    #[test]
    fn a_discovery_denominator_that_keeps_s5_is_rejected() {
        let mut th =
            BenchmarkV2Thresholds::load(&repo_path("configs/benchmark_v2_thresholds.toml"))
                .unwrap();
        th.denominators.discovery.push("S5".to_string());
        th.denominators.excluded.remove("S5");
        let err = th.validate().unwrap_err().to_string();
        assert!(err.contains("D-5"), "{err}");
    }

    #[test]
    fn a_threshold_file_that_is_not_preregistered_is_rejected() {
        let mut th =
            BenchmarkV2Thresholds::load(&repo_path("configs/benchmark_v2_thresholds.toml"))
                .unwrap();
        th.registered_before_any_run = false;
        assert!(th.validate().is_err());
    }

    #[test]
    fn too_few_confirmatory_seeds_are_rejected() {
        let mut th =
            BenchmarkV2Thresholds::load(&repo_path("configs/benchmark_v2_thresholds.toml"))
                .unwrap();
        th.seeds.confirmatory.truncate(3);
        th.seeds.confirmatory_n = 3;
        let err = th.validate().unwrap_err().to_string();
        assert!(err.contains("power requirement"), "{err}");
    }

    #[test]
    fn reusing_a_v1_final_seed_is_rejected() {
        let mut th =
            BenchmarkV2Thresholds::load(&repo_path("configs/benchmark_v2_thresholds.toml"))
                .unwrap();
        th.seeds.dev.push(207);
        let err = th.validate().unwrap_err().to_string();
        assert!(err.contains("v1 final split"), "{err}");
    }
}
