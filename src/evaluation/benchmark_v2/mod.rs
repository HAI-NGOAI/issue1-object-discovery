//! Benchmark V2 — eight scenes that can actually test the Issue 1 capabilities.
//!
//! Benchmark V1 had one global translation shared by every body in every
//! synthetic scene, so motion could not separate bodies and the separation
//! capability was never tested (benchmark fault BEN-01 / D-1). V2 replaces the
//! single scene family with eight registered scenes, each built around one
//! capability and each with the ground truth that capability needs.
//!
//! Everything in this module is evaluator-side. It writes frames and ground
//! truth, and it reads ground truth back; nothing here is on the perception
//! path, and `tests/benchmark_v2_leakage.rs` fails if any inference module
//! starts referring to it.
//!
//! The registration lives in `configs/benchmark_v2_thresholds.toml` and is
//! verified against the generators by `scene_set_digest`: if a generator
//! changes, the digest changes, and a confirmatory run must refuse to start
//! until the file is re-registered.
//!
//! Ground truth is written to `ground_truth/` and the frames to `frames/`, the
//! same layout the v1 scenarios use, so `input::decoder::load_stream` reads a V2
//! dataset unchanged.

pub mod camera;
pub mod config;
pub mod geometry;
pub mod pair_f1;
pub mod render;
pub mod scenes;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::evaluation::scenarios::{FrameGt, ObjectGt};
use crate::hash::Fnv128;
use crate::input::decoder::encode_packet;
use crate::input::frame::FramePacket;
use crate::logging::artifacts::{ensure_dir, write_json};
use crate::rng::Rng;

pub use camera::{Camera, CameraState};
pub use config::{BenchmarkV2Config, BenchmarkV2Thresholds};
pub use geometry::Shape;
pub use pair_f1::{balanced_pair_f1, PairF1Report};
pub use render::{BackgroundSpec, BodyState, FrameModel, RenderParams, Texture};
pub use scenes::{plan, ParentLink, ScenePlan};

/// The eight registered scenes. The identifiers are part of the registration:
/// `configs/benchmark_v2_thresholds.toml` names them, and a dataset manifest
/// records which one it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SceneId {
    S1,
    S2,
    S3,
    S4,
    S5,
    S6,
    S7,
    S8,
}

impl SceneId {
    pub fn all() -> [SceneId; 8] {
        [
            SceneId::S1,
            SceneId::S2,
            SceneId::S3,
            SceneId::S4,
            SceneId::S5,
            SceneId::S6,
            SceneId::S7,
            SceneId::S8,
        ]
    }

    pub fn id(&self) -> &'static str {
        match self {
            SceneId::S1 => "S1",
            SceneId::S2 => "S2",
            SceneId::S3 => "S3",
            SceneId::S4 => "S4",
            SceneId::S5 => "S5",
            SceneId::S6 => "S6",
            SceneId::S7 => "S7",
            SceneId::S8 => "S8",
        }
    }

    pub fn parse(text: &str) -> Option<SceneId> {
        SceneId::all()
            .into_iter()
            .find(|s| s.id().eq_ignore_ascii_case(text))
    }

    pub fn index(&self) -> u32 {
        match self {
            SceneId::S1 => 1,
            SceneId::S2 => 2,
            SceneId::S3 => 3,
            SceneId::S4 => 4,
            SceneId::S5 => 5,
            SceneId::S6 => 6,
            SceneId::S7 => 7,
            SceneId::S8 => 8,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            SceneId::S1 => "two separate bodies, different motion",
            SceneId::S2 => "two separate bodies, identical motion, permanent gap",
            SceneId::S3 => "two touching bodies, independent motion",
            SceneId::S4 => "one articulated body",
            SceneId::S5 => "one deforming body",
            SceneId::S6 => "camera motion with depth variation",
            SceneId::S7 => "one occluded body with a similar distractor",
            SceneId::S8 => "changing illumination and cast shadows",
        }
    }

    /// The capability this scene is registered to test.
    pub fn capability(&self) -> &'static str {
        match self {
            SceneId::S1 => "separation",
            SceneId::S2 => "false-merge resistance",
            SceneId::S3 => "contact is not membership",
            SceneId::S4 => "part-whole organisation",
            SceneId::S5 => "persistence through deformation",
            SceneId::S6 => "camera motion vs world motion",
            SceneId::S7 => "identity across occlusion",
            SceneId::S8 => "illumination change is not matter",
        }
    }

    /// What the scene can establish, in the words the document uses.
    pub fn can_test(&self) -> &'static [&'static str] {
        match self {
            SceneId::S1 => &[
                "whether two spatially separate bodies with one shared appearance are reported as two units",
                "whether grouping can use motion when appearance gives nothing",
            ],
            SceneId::S2 => &[
                "whether two bodies that move identically and never touch are merged into one unit",
                "the false-merge direction of the discovery claim",
            ],
            SceneId::S3 => &[
                "whether contact between two bodies is treated as membership",
                "whether a motion discontinuity across a contact boundary is used",
            ],
            SceneId::S4 => &[
                "whether one body with parts moving relative to each other stays one unit",
                "whether the hierarchy records the parts under the body (ground truth supplies the links; the scorer is Stage 7 work)",
            ],
            SceneId::S5 => &[
                "whether identity survives a non-rigid outline change",
                "whether a deforming body is fragmented or re-created on each shape change",
            ],
            SceneId::S6 => &[
                "whether image motion is attributed to the camera at the right depth instead of to matter",
                "whether two bodies at different depths stay separate under camera motion",
            ],
            SceneId::S7 => &[
                "whether identity across an occlusion is recovered from the pre-gap trajectory rather than from proximity",
                "whether a similar-looking distractor takes the identity (the wrong-track failure)",
            ],
            SceneId::S8 => &[
                "whether a cast shadow is reported as a body",
                "whether a global brightness change creates or destroys units",
            ],
        }
    }

    /// What the scene cannot establish, and why. This is the honest half of the
    /// capability matrix: a scene that cannot test a capability must not be
    /// counted towards it.
    pub fn cannot_test(&self) -> &'static [&'static str] {
        match self {
            SceneId::S1 => &[
                "contact or occlusion: the bodies never touch and never overlap",
                "part-whole structure: both bodies are single-part",
            ],
            SceneId::S2 => &[
                "separation by motion: the two motions are identical by design, so a method that separates them here did not use motion",
                "occlusion or contact: neither occurs",
            ],
            SceneId::S3 => &[
                "separation by gap: there is no gap at any frame",
                "occlusion: the bodies are at one depth and neither hides the other",
            ],
            SceneId::S4 => &[
                "discovery of several bodies: there is one body",
                "separation: the parts never detach",
            ],
            SceneId::S5 => &[
                "discovery: one body means merge-everything scores 1.000 by construction, which is why S5 is outside the discovery denominator (D-5)",
                "multi-body grouping or identity across a gap",
            ],
            SceneId::S6 => &[
                "metric depth: the renderer records a depth layer, but the frames carry no depth channel, so a method cannot read depth directly",
                "occlusion or contact",
            ],
            SceneId::S7 => &[
                "discovery over several bodies: the scene is designed for one target identity, and its two similar bodies plus a static occluder do not make a well-posed partition claim",
                "deformation: the bodies are rigid",
            ],
            SceneId::S8 => &[
                "discovery: with one visible body pair plus a shadow, an ARI claim would be dominated by the shadow class, so S8 is outside the discovery denominator",
                "occlusion: the shadow is drawn on the background only",
            ],
        }
    }

    pub fn capability_tags(&self) -> Vec<String> {
        vec![self.capability().to_string()]
    }
}

/// One physical unit in one frame. `id` is the unit, `parts` lists the parts
/// that were drawn for it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V2BodyGt {
    pub id: u32,
    pub kind: String,
    pub colour: [u8; 3],
    /// Visible centroid (area-weighted), or the model centre when fully hidden.
    pub center: [f32; 2],
    /// Half-extent of the union silhouette bounds.
    pub radii: [f32; 2],
    /// Depth layer, 1.0 = nearest.
    pub depth: f32,
    /// Velocity in the world, pixels per frame.
    pub world_velocity: [f32; 2],
    /// Measured image velocity, from the visible centroid difference to the next
    /// frame. Filled in once the whole sequence is rendered.
    pub image_velocity: [f32; 2],
    /// True when the body is static in the world, so its image motion is
    /// camera-induced.
    pub camera_induced: bool,
    /// Visible pixel count. Zero means the body is fully hidden in this frame.
    pub area: usize,
    pub visible: bool,
    /// Visibility-correct mask, RLE `[start, length]` at working resolution.
    pub mask_rle: Vec<[u32; 2]>,
    pub parts: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V2PartGt {
    pub body_id: u32,
    pub part: u32,
    pub kind: String,
    pub center: [f32; 2],
    pub area: usize,
    pub mask_rle: Vec<[u32; 2]>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ContactGt {
    pub a: u32,
    pub b: u32,
    /// Pixels inside both silhouettes: positive means touching.
    pub area_px: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V2FrameGt {
    pub frame: u32,
    pub timestamp_ns: u64,
    pub bodies: Vec<V2BodyGt>,
    pub parts: Vec<V2PartGt>,
    /// Shadow pixels that no body covers. A shadow is never a body.
    pub shadow_mask_rle: Vec<[u32; 2]>,
    pub shadow_area: usize,
    pub illumination: f32,
    pub camera: CameraState,
    pub contacts: Vec<ContactGt>,
}

/// A visibility gap of one body, with what else was nearby when it came back.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GapEventGt {
    pub body_id: u32,
    pub start_frame: u32,
    /// Last hidden frame.
    pub end_frame: u32,
    pub length_frames: u32,
    pub exit_center: [f32; 2],
    pub entry_center: [f32; 2],
    /// The nearest other body at the exit frame, if any. This is the identity
    /// trap: a body sitting where the target was last seen.
    pub closest_other_at_exit: Option<ClosestBody>,
    /// The nearest other body at the entry frame, if any.
    pub closest_other_at_entry: Option<ClosestBody>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClosestBody {
    pub id: u32,
    pub distance_px: f32,
    /// True when that body was moving in roughly the same direction as the
    /// target did before the gap: the identity trap.
    pub same_direction: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V2SequenceGt {
    pub scene: String,
    pub title: String,
    pub scene_index: u32,
    pub seed: u64,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub fps: u32,
    pub capability_tags: Vec<String>,
    pub frame_gt: Vec<V2FrameGt>,
    pub gap_events: Vec<GapEventGt>,
    pub parent_links: Vec<ParentLink>,
    pub shadow_body_ids: Vec<u32>,
    pub background_depth: f32,
    pub notes: Vec<String>,
}

impl V2SequenceGt {
    /// The v1 ground-truth shape, so the existing evaluator scorers
    /// (`score_identity`, `score_reappearance`, `score_partition`) run on a V2
    /// dataset without a second implementation. V2 has no platform body, so the
    /// platform record is empty.
    pub fn as_v1_frames(&self) -> Vec<FrameGt> {
        self.frame_gt
            .iter()
            .map(|f| FrameGt {
                frame: f.frame,
                timestamp_ns: f.timestamp_ns,
                objects: f
                    .bodies
                    .iter()
                    .map(|b| ObjectGt {
                        id: b.id,
                        kind: b.kind.clone(),
                        color: b.colour,
                        center: b.center,
                        radii: b.radii,
                        area: b.area,
                        mask_rle: b.mask_rle.clone(),
                    })
                    .collect(),
                platform: ObjectGt {
                    id: 0,
                    kind: "platform".to_string(),
                    color: [0, 0, 0],
                    center: [0.0, 0.0],
                    radii: [0.0, 0.0],
                    area: 0,
                    mask_rle: Vec::new(),
                },
                velocity: [0.0, 0.0],
            })
            .collect()
    }

    pub fn gaps_of(&self, body_id: u32) -> Vec<&GapEventGt> {
        self.gap_events
            .iter()
            .filter(|g| g.body_id == body_id)
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneManifestV2 {
    pub scene: String,
    pub title: String,
    pub scene_index: u32,
    pub seed: u64,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub fps: u32,
    pub supersample: u32,
    pub noise_sigma: f32,
    pub scene_set_id: String,
    /// Digest of the scene-set configuration this dataset was rendered from.
    pub scene_set_digest: String,
    pub generator: String,
    pub capability_tags: Vec<String>,
    pub can_test: Vec<String>,
    pub cannot_test: Vec<String>,
    pub frames_dir: String,
    pub ground_truth_path: String,
    pub notes: Vec<String>,
}

pub struct RenderedScene {
    pub packets: Vec<FramePacket>,
    pub gt: V2SequenceGt,
    pub background: BackgroundSpec,
    pub params: RenderParams,
}

fn params_for(cfg: &BenchmarkV2Config) -> RenderParams {
    RenderParams {
        width: cfg.width,
        height: cfg.height,
        supersample: cfg.supersample,
        fps: cfg.fps,
        noise_sigma: cfg.noise_sigma,
        shadow_strength: cfg.shadow_strength,
    }
}

fn frames_of(cfg: &BenchmarkV2Config, scene: SceneId) -> u32 {
    match scene {
        SceneId::S1 => cfg.scene_1.frames,
        SceneId::S2 => cfg.scene_2.frames,
        SceneId::S3 => cfg.scene_3.frames,
        SceneId::S4 => cfg.scene_4.frames,
        SceneId::S5 => cfg.scene_5.frames,
        SceneId::S6 => cfg.scene_6.frames,
        SceneId::S7 => cfg.scene_7.frames,
        SceneId::S8 => cfg.scene_8.frames,
    }
}

fn min_gap_frames(cfg: &BenchmarkV2Config, scene: SceneId) -> u32 {
    match scene {
        SceneId::S7 => cfg.scene_7.min_gap_frames.max(1),
        _ => 1,
    }
}

/// Render a whole scene for one seed. Pure in `(scene, cfg, seed)`.
pub fn render_scene(scene: SceneId, cfg: &BenchmarkV2Config, seed: u64) -> Result<RenderedScene> {
    cfg.validate()?;
    let plan = plan(scene, cfg, seed);
    let params = params_for(cfg);
    // The background is drawn once per sequence from a seed-derived generator, so
    // it is static in the world and identical across frames.
    let mut bg_rng = Rng::new(seed ^ 0x0b60_0000_0000);
    let background = BackgroundSpec::from_seed(&mut bg_rng, cfg.width, cfg.height);
    let mut rng = Rng::new(seed ^ 0x5eed_2222);
    let mut packets = Vec::with_capacity(plan.frames.len());
    let mut frame_gt = Vec::with_capacity(plan.frames.len());
    for (t, model) in plan.frames.iter().enumerate() {
        let (packet, gt) = render::render_frame(
            model,
            &params,
            &background,
            plan.background_depth,
            t as u32,
            &mut rng,
        )?;
        packets.push(packet);
        frame_gt.push(gt);
    }
    fill_image_velocity(&mut frame_gt);
    let gaps = gap_events(&frame_gt, min_gap_frames(cfg, scene));
    let gt = V2SequenceGt {
        scene: scene.id().to_string(),
        title: scene.title().to_string(),
        scene_index: scene.index(),
        seed,
        width: cfg.width,
        height: cfg.height,
        frames: frame_gt.len() as u32,
        fps: cfg.fps,
        capability_tags: scene.capability_tags(),
        frame_gt,
        gap_events: gaps,
        parent_links: plan.parent_links,
        shadow_body_ids: plan.shadow_body_ids,
        background_depth: plan.background_depth,
        notes: vec![
            format!("{}: {}", scene.id(), scene.title()),
            "ground truth is visibility-correct: a body's mask holds only pixels where it is the nearest covering body".to_string(),
            "cast shadows are recorded in shadow_mask_rle and never appear in bodies".to_string(),
            "image_velocity is measured from the visible centroid, so it is what a tracker could see".to_string(),
        ],
    };
    Ok(RenderedScene {
        packets,
        gt,
        background,
        params,
    })
}

/// Measure each body's image velocity from its visible centroid. Occluded frames
/// carry zero: there is no measurement to make.
fn fill_image_velocity(frames: &mut [V2FrameGt]) {
    let n = frames.len();
    if n == 0 {
        return;
    }
    let ids: Vec<u32> = frames[0].bodies.iter().map(|b| b.id).collect();
    for id in ids {
        for t in 0..n {
            let next = if t + 1 < n { Some(t + 1) } else { None };
            let (cur_visible, cur_centre) = frames[t]
                .bodies
                .iter()
                .find(|b| b.id == id)
                .map(|b| (b.visible, b.center))
                .unwrap_or((false, [0.0, 0.0]));
            let mut velocity = [0.0f32, 0.0];
            if let Some(tn) = next {
                if let Some(b) = frames[tn].bodies.iter().find(|b| b.id == id) {
                    if cur_visible && b.visible {
                        velocity = [b.center[0] - cur_centre[0], b.center[1] - cur_centre[1]];
                    }
                }
            } else if t > 0 {
                if let Some(b) = frames[t - 1].bodies.iter().find(|b| b.id == id) {
                    if cur_visible && b.visible {
                        velocity = [cur_centre[0] - b.center[0], cur_centre[1] - b.center[1]];
                    }
                }
            }
            if let Some(b) = frames[t].bodies.iter_mut().find(|b| b.id == id) {
                b.image_velocity = velocity;
            }
        }
    }
}

/// Every run of hidden frames of at least `min_frames`, with the nearest other
/// body at the moment the body comes back. A gap that starts on the first frame
/// has no exit and is not an identity event.
fn gap_events(frames: &[V2FrameGt], min_frames: u32) -> Vec<GapEventGt> {
    let mut out = Vec::new();
    if frames.is_empty() {
        return out;
    }
    let ids: Vec<u32> = frames[0].bodies.iter().map(|b| b.id).collect();
    for id in ids {
        let visible = |t: usize| -> bool {
            frames[t]
                .bodies
                .iter()
                .find(|b| b.id == id)
                .map(|b| b.visible)
                .unwrap_or(false)
        };
        let centre = |t: usize| -> [f32; 2] {
            frames[t]
                .bodies
                .iter()
                .find(|b| b.id == id)
                .map(|b| b.center)
                .unwrap_or([0.0, 0.0])
        };
        let mut i = 0usize;
        while i < frames.len() {
            if visible(i) {
                i += 1;
                continue;
            }
            let start = i;
            while i < frames.len() && !visible(i) {
                i += 1;
            }
            let length = (i - start) as u32;
            if length < min_frames || start == 0 || i >= frames.len() {
                continue;
            }
            let exit_center = centre(start - 1);
            let entry_center = centre(i);
            // Direction the body was travelling when it disappeared.
            let before = if start >= 2 {
                centre(start - 2)
            } else {
                exit_center
            };
            let dir = [exit_center[0] - before[0], exit_center[1] - before[1]];
            let nearest = |frame: usize, from: [f32; 2]| -> Option<ClosestBody> {
                let mut closest: Option<ClosestBody> = None;
                for other in frames[frame]
                    .bodies
                    .iter()
                    .filter(|b| b.id != id && b.visible)
                {
                    let dx = other.center[0] - from[0];
                    let dy = other.center[1] - from[1];
                    let distance = (dx * dx + dy * dy).sqrt();
                    let same_direction =
                        dir[0] * other.image_velocity[0] + dir[1] * other.image_velocity[1] > 0.0;
                    let better = match &closest {
                        Some(c) => distance < c.distance_px,
                        None => true,
                    };
                    if better {
                        closest = Some(ClosestBody {
                            id: other.id,
                            distance_px: distance,
                            same_direction,
                        });
                    }
                }
                closest
            };
            out.push(GapEventGt {
                body_id: id,
                start_frame: start as u32,
                end_frame: (i - 1) as u32,
                length_frames: length,
                exit_center,
                entry_center,
                closest_other_at_exit: nearest(start - 1, exit_center),
                closest_other_at_entry: nearest(i, entry_center),
            });
        }
    }
    out
}

/// Write frames, ground truth and a manifest into `dir`.
pub fn write_scene(
    dir: &Path,
    scene: SceneId,
    cfg: &BenchmarkV2Config,
    seed: u64,
) -> Result<SceneManifestV2> {
    let rendered = render_scene(scene, cfg, seed)?;
    let frames_dir = dir.join("frames");
    let gt_dir = dir.join("ground_truth");
    ensure_dir(&frames_dir)?;
    ensure_dir(&gt_dir)?;
    for (i, p) in rendered.packets.iter().enumerate() {
        let path = frames_dir.join(format!("frame_{:04}.i1f", i));
        std::fs::write(&path, encode_packet(p))
            .with_context(|| format!("writing {}", path.display()))?;
    }
    let gt_path = gt_dir.join("gt.json");
    write_json(&gt_path, &rendered.gt)?;
    let manifest = SceneManifestV2 {
        scene: scene.id().to_string(),
        title: scene.title().to_string(),
        scene_index: scene.index(),
        seed,
        width: cfg.width,
        height: cfg.height,
        frames: rendered.gt.frames,
        fps: cfg.fps,
        supersample: cfg.supersample,
        noise_sigma: cfg.noise_sigma,
        scene_set_id: cfg.scene_set_id.clone(),
        scene_set_digest: cfg.digest(),
        generator: "issue1-benchmark-v2".to_string(),
        capability_tags: scene.capability_tags(),
        can_test: scene.can_test().iter().map(|s| s.to_string()).collect(),
        cannot_test: scene.cannot_test().iter().map(|s| s.to_string()).collect(),
        frames_dir: frames_dir.display().to_string(),
        ground_truth_path: gt_path.display().to_string(),
        notes: rendered.gt.notes.clone(),
    };
    write_json(&dir.join("manifest.json"), &manifest)?;
    Ok(manifest)
}

/// Load the ground truth written by `write_scene`.
pub fn load_scene_gt(dir: &Path) -> Result<V2SequenceGt> {
    let path = dir.join("ground_truth").join("gt.json");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    Ok(serde_json::from_str(&text)?)
}

/// Digest of the generated scene set over `seeds`, in scene order. This is what
/// `scene_set_digest` in the registered threshold file pins: change a generator
/// and the digest changes.
pub fn scene_set_digest(cfg: &BenchmarkV2Config, seeds: &[u64]) -> Result<String> {
    let mut h = Fnv128::new();
    h.write_tagged(0, cfg.scene_set_id.as_bytes());
    h.write_tagged(1, cfg.digest().as_bytes());
    for scene in SceneId::all() {
        for seed in seeds {
            let rendered = render_scene(scene, cfg, *seed)?;
            h.write_tagged(2, scene.id().as_bytes());
            h.write_u64(*seed);
            for p in &rendered.packets {
                h.write_tagged(3, &encode_packet(p));
            }
            h.write_tagged(4, serde_json::to_string(&rendered.gt)?.as_bytes());
        }
    }
    Ok(h.hex())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn cfg() -> BenchmarkV2Config {
        BenchmarkV2Config::load(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("configs/benchmark_v2.toml"),
        )
        .unwrap()
    }

    #[test]
    fn rendering_a_scene_is_deterministic() {
        let cfg = cfg();
        let a = render_scene(SceneId::S3, &cfg, 1001).unwrap();
        let b = render_scene(SceneId::S3, &cfg, 1001).unwrap();
        assert_eq!(encode_packet(&a.packets[0]), encode_packet(&b.packets[0]));
        assert_eq!(
            a.gt.frame_gt[0].bodies[0].mask_rle,
            b.gt.frame_gt[0].bodies[0].mask_rle
        );
    }

    #[test]
    fn different_seeds_render_different_frames() {
        let cfg = cfg();
        let a = render_scene(SceneId::S1, &cfg, 1001).unwrap();
        let b = render_scene(SceneId::S1, &cfg, 1002).unwrap();
        assert_ne!(encode_packet(&a.packets[0]), encode_packet(&b.packets[0]));
    }

    #[test]
    fn scene_7_reports_at_least_three_gaps_of_two_frames() {
        let cfg = cfg();
        let r = render_scene(SceneId::S7, &cfg, 1001).unwrap();
        let gaps: Vec<_> =
            r.gt.gaps_of(1)
                .into_iter()
                .filter(|g| g.length_frames >= 2)
                .collect();
        assert!(gaps.len() >= 3, "gaps: {}", gaps.len());
        // D-7: at least once, the similar distractor must sit where the target
        // was last seen, moving the same way. That is the identity trap.
        assert!(gaps.iter().any(|g| g
            .closest_other_at_exit
            .as_ref()
            .map(|c| c.distance_px < 20.0 && c.same_direction)
            .unwrap_or(false)));
    }

    #[test]
    fn scene_8_records_shadow_pixels_that_are_not_bodies() {
        let cfg = cfg();
        let r = render_scene(SceneId::S8, &cfg, 1001).unwrap();
        let with_shadow = r.gt.frame_gt.iter().filter(|f| f.shadow_area > 0).count();
        assert!(with_shadow > r.gt.frame_gt.len() / 2);
        // No body mask may contain a shadow-only pixel.
        let w = cfg.width as usize;
        let h = cfg.height as usize;
        for f in &r.gt.frame_gt {
            let mut body = vec![0u8; w * h];
            for b in &f.bodies {
                for [s, l] in &b.mask_rle {
                    for k in (*s as usize)..((*s + *l) as usize) {
                        body[k] = 1;
                    }
                }
            }
            for [s, l] in &f.shadow_mask_rle {
                for k in (*s as usize)..((*s + *l) as usize) {
                    assert_eq!(body[k], 0, "shadow pixel inside a body mask");
                }
            }
        }
    }

    #[test]
    fn scene_6_flags_the_static_bodies_as_camera_induced() {
        let cfg = cfg();
        let r = render_scene(SceneId::S6, &cfg, 1001).unwrap();
        let mid = &r.gt.frame_gt[5];
        let static_ids: Vec<u32> = mid
            .bodies
            .iter()
            .filter(|b| b.camera_induced)
            .map(|b| b.id)
            .collect();
        assert_eq!(static_ids, vec![1, 2]);
        let mover = mid.bodies.iter().find(|b| b.id == 3).unwrap();
        assert!(!mover.camera_induced);
        assert_ne!(mover.world_velocity, [0.0, 0.0]);
        // The two static bodies really do move in the image, at different rates.
        let v1 = mid
            .bodies
            .iter()
            .find(|b| b.id == 1)
            .unwrap()
            .image_velocity[0];
        let v2 = mid
            .bodies
            .iter()
            .find(|b| b.id == 2)
            .unwrap()
            .image_velocity[0];
        assert!(v1.abs() > 1.0 && v2.abs() > 1.0);
        assert!((v1 - v2).abs() > 0.3, "near {v1} far {v2}");
    }

    #[test]
    fn scene_3_measures_contact_on_every_frame() {
        let cfg = cfg();
        let r = render_scene(SceneId::S3, &cfg, 1001).unwrap();
        for f in &r.gt.frame_gt {
            let c = f.contacts.first().expect("contact pair recorded");
            assert!(c.area_px > 0, "frame {} lost contact", f.frame);
        }
    }

    #[test]
    fn dataset_layout_matches_the_v1_loader_contract() {
        let cfg = cfg();
        let dir = std::env::temp_dir().join("issue1-benchmark-v2-layout");
        let _ = std::fs::remove_dir_all(&dir);
        let manifest = write_scene(&dir, SceneId::S2, &cfg, 1001).unwrap();
        assert!(Path::new(&manifest.frames_dir).exists());
        assert!(Path::new(&manifest.ground_truth_path).exists());
        let frames = std::fs::read_dir(&manifest.frames_dir).unwrap().count();
        assert_eq!(frames, cfg.scene_2.frames as usize);
        let gt = load_scene_gt(&dir).unwrap();
        assert_eq!(gt.frame_gt.len(), cfg.scene_2.frames as usize);
        assert_eq!(gt.as_v1_frames().len(), cfg.scene_2.frames as usize);
        // The frames must be readable by the pipeline's own decoder.
        let packets = crate::input::decoder::load_stream(Path::new(&manifest.frames_dir)).unwrap();
        assert_eq!(packets.len(), cfg.scene_2.frames as usize);
    }

    #[test]
    fn the_scene_set_digest_is_stable_for_the_same_inputs() {
        let cfg = cfg();
        let a = scene_set_digest(&cfg, &[1001]).unwrap();
        let b = scene_set_digest(&cfg, &[1001]).unwrap();
        assert_eq!(a, b);
        let c = scene_set_digest(&cfg, &[1002]).unwrap();
        assert_ne!(a, c);
    }
}
