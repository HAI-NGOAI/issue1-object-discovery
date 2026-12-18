//! Scenario S1: two physically separate units carried by a shared platform.
//!
//! The renderer draws a procedural background, a moving platform, and two
//! ellipses resting on it with a visible gap between them. Both units and the
//! platform share one velocity, so image motion alone cannot separate "two
//! objects on one carrier" from "one rigid object". That ambiguity is the point
//! of S1, and the learner is expected to keep it open.
//!
//! Ground truth (object masks, ids, velocities) is written to a separate
//! `ground_truth/` directory that the learner never opens.

use crate::config::ScenarioS1Config;
use crate::input::decoder::encode_packet;
use crate::input::frame::{FramePacket, RawImage};
use crate::logging::artifacts::ensure_dir;
use crate::rng::Rng;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitSpec {
    pub id: u32,
    pub color: [u8; 3],
    /// Offset from the platform centre, in working pixels.
    pub offset: [f32; 2],
    pub radii: [f32; 2],
    pub jitter_amplitude: f32,
    pub jitter_phase: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformSpec {
    pub color: [u8; 3],
    pub half_size: [f32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundSpec {
    pub color_a: [u8; 3],
    pub color_b: [u8; 3],
    pub blobs: Vec<Blob>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Blob {
    pub center: [f32; 2],
    pub radius: f32,
    pub color: [u8; 3],
    pub alpha: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct S1SceneSpec {
    pub start_origin: [f32; 2],
    pub velocity: [f32; 2],
    pub platform: PlatformSpec,
    pub units: Vec<UnitSpec>,
    pub background: BackgroundSpec,
    pub noise_sigma: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectGt {
    pub id: u32,
    pub kind: String,
    pub color: [u8; 3],
    pub center: [f32; 2],
    pub radii: [f32; 2],
    pub area: usize,
    /// Run-length encoded mask at working resolution: `[start_index, length]`
    /// pairs of covered pixels in row-major order.
    pub mask_rle: Vec<[u32; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameGt {
    pub frame: u32,
    pub timestamp_ns: u64,
    pub objects: Vec<ObjectGt>,
    pub platform: ObjectGt,
    pub velocity: [f32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct S1Manifest {
    pub scenario: String,
    /// Which condition produced these frames. A differential artifact used to be
    /// byte-identical to its shared twin in the manifest, which made the two
    /// conditions indistinguishable from the artifact alone.
    #[serde(default)]
    pub condition: String,
    pub seed: u64,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub fps: u32,
    pub supersample: u32,
    pub object_count: u32,
    pub scene: S1SceneSpec,
    pub frames_dir: String,
    pub ground_truth_path: String,
    pub notes: Vec<String>,
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h % 360.0) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [
        (((r1 + m) * 255.0).clamp(0.0, 255.0)) as u8,
        (((g1 + m) * 255.0).clamp(0.0, 255.0)) as u8,
        (((b1 + m) * 255.0).clamp(0.0, 255.0)) as u8,
    ]
}

fn build_scene(cfg: &ScenarioS1Config) -> S1SceneSpec {
    let mut rng = Rng::new(cfg.seed);
    let base_hue = rng.range_f32(0.0, 360.0);
    let mut units = Vec::new();
    let mut cursor = 0.0f32;
    for i in 0..cfg.object_count {
        let rx = rng.range_f32(cfg.object_radius_px[0], cfg.object_radius_px[1]);
        let ry = rx * rng.range_f32(0.85, 1.05);
        let gap = rng.range_f32(cfg.gap_px[0], cfg.gap_px[1]);
        if i > 0 {
            cursor += gap;
        }
        cursor += rx;
        let hue = (base_hue + 120.0 * (i as f32 + 1.0)) % 360.0;
        let color = hsl_to_rgb(hue, rng.range_f32(0.65, 0.9), rng.range_f32(0.45, 0.6));
        units.push(UnitSpec {
            id: i + 1,
            color,
            offset: [cursor, rng.range_f32(-1.0, 1.0)],
            radii: [rx, ry],
            jitter_amplitude: cfg.independent_jitter_px,
            jitter_phase: rng.range_f32(0.0, std::f32::consts::TAU),
        });
        cursor += rx;
    }
    // Centre the group on the origin.
    let centre = cursor * 0.5;
    for u in units.iter_mut() {
        u.offset[0] -= centre;
    }
    let platform_half = [
        centre + units.iter().map(|u| u.radii[0]).fold(0.0f32, f32::max) + 6.0,
        units.iter().map(|u| u.radii[1]).fold(0.0f32, f32::max) + 5.0,
    ];
    let platform_color = hsl_to_rgb((base_hue + 40.0) % 360.0, 0.35, 0.32);
    let bg_a = hsl_to_rgb((base_hue + 200.0) % 360.0, 0.2, 0.18);
    let bg_b = hsl_to_rgb((base_hue + 240.0) % 360.0, 0.25, 0.3);
    let mut blobs = Vec::new();
    for _ in 0..5 {
        blobs.push(Blob {
            center: [
                rng.range_f32(0.0, cfg.width as f32),
                rng.range_f32(0.0, cfg.height as f32),
            ],
            radius: rng.range_f32(10.0, 30.0),
            color: hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.3, rng.range_f32(0.15, 0.35)),
            alpha: rng.range_f32(0.15, 0.35),
        });
    }
    let half_w = platform_half[0];
    let travel = cfg.platform_velocity_px_per_frame[0] * (cfg.frames.saturating_sub(1)) as f32;
    let mut vx = cfg.platform_velocity_px_per_frame[0];
    let min_x = half_w + 3.0;
    let max_x = cfg.width as f32 - half_w - 3.0;
    if max_x > min_x {
        let room = max_x - min_x;
        if travel.abs() > room {
            vx = room * travel.signum() / (cfg.frames.saturating_sub(1)).max(1) as f32;
        }
    }
    S1SceneSpec {
        start_origin: [min_x.max(1.0), cfg.height as f32 * 0.55],
        velocity: [vx, cfg.platform_velocity_px_per_frame[1]],
        platform: PlatformSpec {
            color: platform_color,
            half_size: platform_half,
        },
        units,
        background: BackgroundSpec {
            color_a: bg_a,
            color_b: bg_b,
            blobs,
        },
        noise_sigma: cfg.noise_sigma,
    }
}

struct ShapeHit {
    inside_platform: bool,
    unit_index: Option<usize>,
}

/// Per-unit extra displacement for the differential-motion condition, in pixels.
///
/// Without this, S1's differential run rendered exactly the same frames as its shared
/// run: the scene's units are carried by the platform with no motion of their own, so a
/// grouping decision had nothing to read and every method scored at chance.
fn s1_unit_offsets(cfg: &ScenarioS1Config, t: u32) -> Vec<[f32; 2]> {
    if !cfg.differential_motion {
        return Vec::new();
    }
    let period = cfg.frames.max(2) as f32;
    (0..cfg.object_count as usize)
        .map(|i| {
            let phase = 2.0 * std::f32::consts::PI * t as f32 / period;
            let amp = 3.0 + 2.0 * i as f32;
            let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
            [dir * amp * phase.sin(), 0.5 * amp * phase.cos()]
        })
        .collect()
}

fn hit_test_with_offsets(
    scene: &S1SceneSpec,
    origin: [f32; 2],
    x: f32,
    y: f32,
    extra: &[[f32; 2]],
) -> ShapeHit {
    let px = x - origin[0];
    let py = y - origin[1];
    let inside_platform =
        px.abs() <= scene.platform.half_size[0] && py.abs() <= scene.platform.half_size[1];
    let mut unit_index = None;
    for (i, u) in scene.units.iter().enumerate() {
        let e = extra.get(i).copied().unwrap_or([0.0, 0.0]);
        let dx = (x - (origin[0] + u.offset[0] + e[0])) / u.radii[0].max(0.5);
        let dy = (y - (origin[1] + u.offset[1] + e[1])) / u.radii[1].max(0.5);
        if dx * dx + dy * dy <= 1.0 {
            unit_index = Some(i);
        }
    }
    ShapeHit {
        inside_platform,
        unit_index,
    }
}

fn hit_test(scene: &S1SceneSpec, origin: [f32; 2], x: f32, y: f32) -> ShapeHit {
    let px = x - origin[0];
    let py = y - origin[1];
    let inside_platform =
        px.abs() <= scene.platform.half_size[0] && py.abs() <= scene.platform.half_size[1];
    let mut unit_index = None;
    for (i, u) in scene.units.iter().enumerate() {
        let dx = (x - (origin[0] + u.offset[0])) / u.radii[0].max(0.5);
        let dy = (y - (origin[1] + u.offset[1])) / u.radii[1].max(0.5);
        if dx * dx + dy * dy <= 1.0 {
            unit_index = Some(i);
        }
    }
    ShapeHit {
        inside_platform,
        unit_index,
    }
}

fn background_color(bg: &BackgroundSpec, x: f32, y: f32, w: f32, h: f32) -> [f32; 3] {
    let tx = (x / w).clamp(0.0, 1.0);
    let ty = (y / h).clamp(0.0, 1.0);
    let t = 0.6 * tx + 0.4 * ty;
    let mut c = [
        bg.color_a[0] as f32 / 255.0 * (1.0 - t) + bg.color_b[0] as f32 / 255.0 * t,
        bg.color_a[1] as f32 / 255.0 * (1.0 - t) + bg.color_b[1] as f32 / 255.0 * t,
        bg.color_a[2] as f32 / 255.0 * (1.0 - t) + bg.color_b[2] as f32 / 255.0 * t,
    ];
    for b in &bg.blobs {
        let d = ((x - b.center[0]).powi(2) + (y - b.center[1]).powi(2)).sqrt();
        let falloff = (1.0 - d / b.radius.max(1.0)).clamp(0.0, 1.0) * b.alpha;
        if falloff > 0.0 {
            for k in 0..3 {
                c[k] = c[k] * (1.0 - falloff) + b.color[k] as f32 / 255.0 * falloff;
            }
        }
    }
    c
}

fn origin_at(scene: &S1SceneSpec, frame: u32) -> [f32; 2] {
    let t = frame as f32;
    [
        scene.start_origin[0] + scene.velocity[0] * t,
        scene.start_origin[1] + scene.velocity[1] * t,
    ]
}

fn unit_offset_at(u: &UnitSpec, frame: u32) -> [f32; 2] {
    if u.jitter_amplitude <= 0.0 {
        return u.offset;
    }
    let phase = u.jitter_phase + frame as f32 * 0.7;
    [
        u.offset[0] + u.jitter_amplitude * phase.sin(),
        u.offset[1] + u.jitter_amplitude * 0.5 * (phase * 1.3).cos(),
    ]
}

fn rle_from_mask(mask: &[u8]) -> (Vec<[u32; 2]>, usize) {
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut area = 0usize;
    while i < mask.len() {
        if mask[i] != 0 {
            let start = i;
            while i < mask.len() && mask[i] != 0 {
                i += 1;
            }
            out.push([start as u32, (i - start) as u32]);
            area += i - start;
        } else {
            i += 1;
        }
    }
    (out, area)
}

/// Decode an RLE mask back into a 0/1 buffer.
pub fn mask_from_rle(rle: &[[u32; 2]], len: usize) -> Vec<u8> {
    let mut mask = vec![0u8; len];
    for [start, length] in rle {
        let s = *start as usize;
        let e = (s + *length as usize).min(len);
        for slot in mask.iter_mut().take(e).skip(s) {
            *slot = 1;
        }
    }
    mask
}

pub fn render_s1(cfg: &ScenarioS1Config) -> (Vec<FramePacket>, Vec<FrameGt>, S1SceneSpec) {
    let scene = build_scene(cfg);
    let ss = cfg.supersample.max(1) as usize;
    let w = cfg.width as usize;
    let h = cfg.height as usize;
    let mut rng = Rng::new(cfg.seed ^ 0x5eed_1234);
    let mut frames = Vec::new();
    let mut gts = Vec::new();

    for f in 0..cfg.frames {
        let origin = origin_at(&scene, f);
        let extra = s1_unit_offsets(cfg, f);
        let mut big = vec![0f32; w * ss * h * ss * 3];
        for by in 0..h * ss {
            for bx in 0..w * ss {
                let x = (bx as f32 + 0.5) / ss as f32;
                let y = (by as f32 + 0.5) / ss as f32;
                let hit = hit_test_with_offsets(&scene, origin, x, y, &extra);
                let mut c = background_color(&scene.background, x, y, w as f32, h as f32);
                if hit.inside_platform {
                    c = [
                        scene.platform.color[0] as f32 / 255.0,
                        scene.platform.color[1] as f32 / 255.0,
                        scene.platform.color[2] as f32 / 255.0,
                    ];
                }
                if let Some(ui) = hit.unit_index {
                    let u = &scene.units[ui];
                    c = [
                        u.color[0] as f32 / 255.0,
                        u.color[1] as f32 / 255.0,
                        u.color[2] as f32 / 255.0,
                    ];
                }
                if scene.noise_sigma > 0.0 {
                    let n = rng.normal() * scene.noise_sigma;
                    for k in 0..3 {
                        c[k] = (c[k] + n).clamp(0.0, 1.0);
                    }
                }
                let o = (by * w * ss + bx) * 3;
                big[o] = c[0];
                big[o + 1] = c[1];
                big[o + 2] = c[2];
            }
        }
        // Box down-sample from the supersampled render.
        let mut data = vec![0u8; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0f32; 3];
                for dy in 0..ss {
                    for dx in 0..ss {
                        let o = ((y * ss + dy) * w * ss + (x * ss + dx)) * 3;
                        acc[0] += big[o];
                        acc[1] += big[o + 1];
                        acc[2] += big[o + 2];
                    }
                }
                let n = (ss * ss) as f32;
                let o = (y * w + x) * 3;
                data[o] = ((acc[0] / n).clamp(0.0, 1.0) * 255.0).round() as u8;
                data[o + 1] = ((acc[1] / n).clamp(0.0, 1.0) * 255.0).round() as u8;
                data[o + 2] = ((acc[2] / n).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        let timestamp_ns = (f as u64) * 1_000_000_000 / cfg.fps.max(1) as u64;
        frames.push(FramePacket::new(
            f as u64,
            timestamp_ns,
            RawImage::from_rgb8(cfg.width, cfg.height, data),
        ));

        // Ground truth at working resolution.
        let mut objects = Vec::new();
        for (i, u) in scene.units.iter().enumerate() {
            let off = unit_offset_at(u, f);
            let e = extra.get(i).copied().unwrap_or([0.0, 0.0]);
            let cx = origin[0] + off[0] + e[0];
            let cy = origin[1] + off[1] + e[1];
            let mut mask = vec![0u8; w * h];
            for y in 0..h {
                for x in 0..w {
                    let dx = (x as f32 + 0.5 - cx) / u.radii[0].max(0.5);
                    let dy = (y as f32 + 0.5 - cy) / u.radii[1].max(0.5);
                    if dx * dx + dy * dy <= 1.0 {
                        mask[y * w + x] = 1;
                    }
                }
            }
            let (rle, area) = rle_from_mask(&mask);
            objects.push(ObjectGt {
                id: u.id,
                kind: "unit".to_string(),
                color: u.color,
                center: [cx, cy],
                radii: u.radii,
                area,
                mask_rle: rle,
            });
            let _ = i;
        }
        let mut pmask = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                let px = x as f32 + 0.5 - origin[0];
                let py = y as f32 + 0.5 - origin[1];
                if px.abs() <= scene.platform.half_size[0]
                    && py.abs() <= scene.platform.half_size[1]
                {
                    pmask[y * w + x] = 1;
                }
            }
        }
        let (prle, parea) = rle_from_mask(&pmask);
        gts.push(FrameGt {
            frame: f,
            timestamp_ns,
            objects,
            platform: ObjectGt {
                id: 0,
                kind: "platform".to_string(),
                color: scene.platform.color,
                center: origin,
                radii: scene.platform.half_size,
                area: parea,
                mask_rle: prle,
            },
            velocity: scene.velocity,
        });
    }
    (frames, gts, scene)
}

/// Write frames and ground truth into separate directories and return the
/// manifest. The learner only ever receives `frames/`.
pub fn write_s1_dataset(dir: &Path, cfg: &ScenarioS1Config) -> Result<S1Manifest> {
    let frames_dir = dir.join("frames");
    let gt_dir = dir.join("ground_truth");
    ensure_dir(&frames_dir)?;
    ensure_dir(&gt_dir)?;
    let (frames, gts, scene) = render_s1(cfg);
    for (i, p) in frames.iter().enumerate() {
        let path = frames_dir.join(format!("frame_{:04}.i1f", i));
        std::fs::write(&path, encode_packet(p))
            .with_context(|| format!("writing {}", path.display()))?;
    }
    let gt_path = gt_dir.join("gt.json");
    crate::logging::artifacts::write_json(&gt_path, &gts)?;
    let manifest = S1Manifest {
        scenario: "S1".to_string(),
        condition: if cfg.differential_motion {
            "differential".to_string()
        } else {
            "shared".to_string()
        },
        seed: cfg.seed,
        width: cfg.width,
        height: cfg.height,
        frames: cfg.frames,
        fps: cfg.fps,
        supersample: cfg.supersample,
        object_count: cfg.object_count,
        scene: scene.clone(),
        frames_dir: frames_dir.display().to_string(),
        ground_truth_path: gt_path.display().to_string(),
        notes: vec![
            "S1: two separate units carried by one platform with a shared velocity".to_string(),
            "ground truth lives in ground_truth/ and is never read by the learner".to_string(),
            "the learner receives raw RGB frames only".to_string(),
        ],
    };
    crate::logging::artifacts::write_json(&dir.join("manifest.json"), &manifest)?;
    Ok(manifest)
}

/// Load ground truth written by `write_s1_dataset`.
pub fn load_gt(dir: &Path) -> Result<Vec<FrameGt>> {
    let path = dir.join("ground_truth").join("gt.json");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    Ok(serde_json::from_str(&text)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> ScenarioS1Config {
        ScenarioS1Config {
            seed: 3,
            width: 128,
            height: 96,
            frames: 6,
            fps: 30,
            object_count: 2,
            supersample: 2,
            platform_velocity_px_per_frame: [1.5, 0.0],
            independent_jitter_px: 0.0,
            object_radius_px: [10.0, 13.0],
            gap_px: [6.0, 9.0],
            noise_sigma: 0.005,
            background_mode: "gradient_blobs".to_string(),
            depth_mode: "none".to_string(),
            differential_motion: false,
            body_velocity_px_per_frame: [[0.6, 0.1], [-0.5, 0.3], [0.2, -0.5]],
        }
    }

    #[test]
    fn renders_the_requested_number_of_frames() {
        let (frames, gts, scene) = render_s1(&cfg());
        assert_eq!(frames.len(), 6);
        assert_eq!(gts.len(), 6);
        assert_eq!(scene.units.len(), 2);
        for p in &frames {
            assert_eq!(p.image.width, 128);
            assert_eq!(p.image.height, 96);
            assert_eq!(p.image.pixels.len(), 128 * 96 * 3);
        }
    }

    #[test]
    fn units_are_separated_and_move_together() {
        let (_, gts, _) = render_s1(&cfg());
        let f0 = &gts[0];
        assert_eq!(f0.objects.len(), 2);
        let a = &f0.objects[0];
        let b = &f0.objects[1];
        let gap = (b.center[0] - a.center[0]).abs() - (a.radii[0] + b.radii[0]);
        assert!(gap > 1.0, "units must not touch: gap {gap}");
        // Both move by the same velocity.
        let f1 = &gts[1];
        let da = f1.objects[0].center[0] - a.center[0];
        let db = f1.objects[1].center[0] - b.center[0];
        assert!((da - db).abs() < 1e-4);
        assert!(da > 0.5);
    }

    #[test]
    fn masks_are_consistent_with_areas() {
        let (_, gts, _) = render_s1(&cfg());
        for gt in &gts {
            for o in &gt.objects {
                let mask = mask_from_rle(&o.mask_rle, 128 * 96);
                let count = mask.iter().filter(|v| **v != 0).count();
                assert_eq!(count, o.area);
                assert!(o.area > 100);
            }
        }
    }

    #[test]
    fn units_are_drawn_on_top_of_the_platform() {
        let (frames, gts, _) = render_s1(&cfg());
        let gt = &gts[0];
        let o = &gt.objects[0];
        let mask = mask_from_rle(&o.mask_rle, 128 * 96);
        let cx = o.center[0].round() as usize;
        let cy = o.center[1].round() as usize;
        let idx = cy * 128 + cx;
        assert_ne!(mask[idx], 0, "the unit centre must be inside its own mask");
        let px = frames[0].image.pixels[idx * 3];
        let py = frames[0].image.pixels[idx * 3 + 1];
        let pz = frames[0].image.pixels[idx * 3 + 2];
        let diff = (px as i32 - o.color[0] as i32).abs()
            + (py as i32 - o.color[1] as i32).abs()
            + (pz as i32 - o.color[2] as i32).abs();
        assert!(diff < 60, "unit colour should be visible, diff {diff}");
    }

    #[test]
    fn rendering_is_deterministic_for_a_seed() {
        let (a, ga, _) = render_s1(&cfg());
        let (b, gb, _) = render_s1(&cfg());
        assert_eq!(a[0].image.pixels.as_ref(), b[0].image.pixels.as_ref());
        assert_eq!(ga[0].objects[0].mask_rle, gb[0].objects[0].mask_rle);
        let mut other = cfg();
        other.seed = 99;
        let (c, _, _) = render_s1(&other);
        assert_ne!(a[0].image.pixels.as_ref(), c[0].image.pixels.as_ref());
    }

    #[test]
    fn dataset_writes_frames_and_separate_ground_truth() {
        let dir = std::env::temp_dir().join("issue1-s1-dataset");
        let _ = std::fs::remove_dir_all(&dir);
        let manifest = write_s1_dataset(&dir, &cfg()).unwrap();
        assert!(Path::new(&manifest.frames_dir).exists());
        assert!(Path::new(&manifest.ground_truth_path).exists());
        let frames = std::fs::read_dir(&manifest.frames_dir).unwrap().count();
        assert_eq!(frames, 6);
        let gt = load_gt(&dir).unwrap();
        assert_eq!(gt.len(), 6);
    }
}

// ---------------------------------------------------------------------------
// S2 (articulated) and S3 (contact)
// ---------------------------------------------------------------------------

use crate::config::ScenarioMultiConfig;

/// One drawn body in a multi-body scene, in working-scale coordinates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiBody {
    pub id: u32,
    /// `torso`, `limb` or `unit`.
    pub kind: String,
    pub color: [u8; 3],
    pub center: [f32; 2],
    pub radii: [f32; 2],
}

/// Extra per-body displacement for the differential-motion control condition.
/// Zero in the base condition, so the base scene is untouched.
fn differential_offset(cfg: &ScenarioMultiConfig, body_index: usize, t: u32) -> [f32; 2] {
    if !cfg.differential_motion {
        return [0.0, 0.0];
    }
    let v = cfg.body_velocity_px_per_frame[body_index.min(2)];
    [v[0] * t as f32, v[1] * t as f32]
}

/// Bodies of scenario S2 at frame `t`: a torso plus two limbs that rotate about
/// pivots on the torso, so the limbs' motion differs from the torso's while they
/// stay attached to it.
pub fn s2_bodies(cfg: &ScenarioMultiConfig, t: u32) -> Vec<MultiBody> {
    let ox = 70.0 + cfg.translation_px_per_frame[0] * t as f32;
    let oy = 62.0 + cfg.translation_px_per_frame[1] * t as f32;
    let mut out = Vec::new();
    let torso_off = differential_offset(cfg, 0, t);
    out.push(MultiBody {
        id: 1,
        kind: "torso".to_string(),
        color: [70, 130, 210],
        center: [ox + torso_off[0], oy + torso_off[1]],
        radii: cfg.body_radius_px,
    });
    for i in 0..2 {
        let sign = if i == 0 { 1.0 } else { -1.0 };
        let pivot = [
            ox + sign * cfg.limb_pivot_px[0],
            oy + sign * cfg.limb_pivot_px[1],
        ];
        let angle = cfg.limb_omega_rad_per_frame[i] * t as f32;
        let arm = cfg.limb_radius_px[0];
        let limb_off = differential_offset(cfg, 1 + i as usize, t);
        let center = [
            pivot[0] + angle.cos() * arm * sign + limb_off[0] - torso_off[0],
            pivot[1] + angle.sin() * arm + limb_off[1] - torso_off[1],
        ];
        out.push(MultiBody {
            id: 2 + i as u32,
            kind: "limb".to_string(),
            color: if i == 0 {
                [230, 190, 60]
            } else {
                [70, 200, 120]
            },
            center,
            radii: cfg.limb_radius_px,
        });
    }
    out
}

/// Bodies of scenario S3 at frame `t`: two separate units touching each other and
/// moving with one velocity.
pub fn s3_bodies(cfg: &ScenarioMultiConfig, t: u32) -> Vec<MultiBody> {
    let ox = 78.0 + cfg.translation_px_per_frame[0] * t as f32;
    let oy = 62.0 + cfg.translation_px_per_frame[1] * t as f32;
    let dx = cfg.body_radius_px[0] + cfg.gap_px * 0.5;
    let off_a = differential_offset(cfg, 0, t);
    let off_b = differential_offset(cfg, 1, t);
    vec![
        MultiBody {
            id: 1,
            kind: "unit".to_string(),
            color: [60, 180, 220],
            center: [ox - dx + off_a[0], oy + off_a[1]],
            radii: cfg.body_radius_px,
        },
        MultiBody {
            id: 2,
            kind: "unit".to_string(),
            color: [220, 90, 120],
            center: [ox + dx + off_b[0], oy + off_b[1]],
            radii: cfg.body_radius_px,
        },
    ]
}

fn render_multi_bodies(
    cfg: &ScenarioMultiConfig,
    scenario: &str,
    bodies_at: impl Fn(&ScenarioMultiConfig, u32) -> Vec<MultiBody>,
) -> (Vec<FramePacket>, Vec<FrameGt>) {
    let mut rng = Rng::new(cfg.seed ^ 0xa11ce);
    let ss = cfg.supersample.max(1) as usize;
    let w = cfg.width as usize;
    let h = cfg.height as usize;
    // Background: gradient plus static blobs, drawn once from the seed.
    let bg_a = hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.2, 0.2);
    let bg_b = hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.25, 0.3);
    let mut blobs = Vec::new();
    for _ in 0..5 {
        blobs.push(Blob {
            center: [rng.range_f32(0.0, w as f32), rng.range_f32(0.0, h as f32)],
            radius: rng.range_f32(10.0, 28.0),
            color: hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.3, rng.range_f32(0.15, 0.35)),
            alpha: rng.range_f32(0.15, 0.35),
        });
    }
    let background = BackgroundSpec {
        color_a: bg_a,
        color_b: bg_b,
        blobs,
    };
    let mut frames = Vec::new();
    let mut gts = Vec::new();
    for f in 0..cfg.frames {
        let bodies = bodies_at(cfg, f);
        let mut big = vec![0f32; w * ss * h * ss * 3];
        for by in 0..h * ss {
            for bx in 0..w * ss {
                let x = (bx as f32 + 0.5) / ss as f32;
                let y = (by as f32 + 0.5) / ss as f32;
                let mut c = background_color(&background, x, y, w as f32, h as f32);
                // Background texture: one fixed pattern for the whole frame.
                let bg_tex = 0.5 + 0.5 * ((x * 0.55).sin() * (y * 0.47).cos());
                for k in 0..3 {
                    c[k] = (c[k] * (0.85 + 0.30 * bg_tex)).clamp(0.0, 1.0);
                }
                for b in &bodies {
                    let dx = (x - b.center[0]) / b.radii[0].max(0.5);
                    let dy = (y - b.center[1]) / b.radii[1].max(0.5);
                    if dx * dx + dy * dy <= 1.0 {
                        // Each body carries its own stripe pattern, with a
                        // frequency and phase taken from its id. Inside one body
                        // the pattern is self-similar, across a boundary it is
                        // not, which is the appearance evidence a region merge can
                        // use. Bodies stay flat in colour, so the pattern is the
                        // only inside/outside cue added here.
                        let id = b.id as f32;
                        let freq = 0.9 + 0.35 * id;
                        let phase = 1.7 * id;
                        let tex = 0.5 + 0.5 * ((x * freq + phase).sin() * (y * (freq * 0.8)).cos());
                        let gain = 0.72 + 0.45 * tex;
                        c = [
                            (b.color[0] as f32 / 255.0 * gain).clamp(0.0, 1.0),
                            (b.color[1] as f32 / 255.0 * gain).clamp(0.0, 1.0),
                            (b.color[2] as f32 / 255.0 * gain).clamp(0.0, 1.0),
                        ];
                    }
                }
                if cfg.noise_sigma > 0.0 {
                    let n = rng.normal() * cfg.noise_sigma;
                    for k in 0..3 {
                        c[k] = (c[k] + n).clamp(0.0, 1.0);
                    }
                }
                let o = (by * w * ss + bx) * 3;
                big[o] = c[0];
                big[o + 1] = c[1];
                big[o + 2] = c[2];
            }
        }
        let mut data = vec![0u8; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0f32; 3];
                for dy in 0..ss {
                    for dx in 0..ss {
                        let o = ((y * ss + dy) * w * ss + (x * ss + dx)) * 3;
                        acc[0] += big[o];
                        acc[1] += big[o + 1];
                        acc[2] += big[o + 2];
                    }
                }
                let n = (ss * ss) as f32;
                let o = (y * w + x) * 3;
                data[o] = ((acc[0] / n).clamp(0.0, 1.0) * 255.0).round() as u8;
                data[o + 1] = ((acc[1] / n).clamp(0.0, 1.0) * 255.0).round() as u8;
                data[o + 2] = ((acc[2] / n).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        let timestamp_ns = (f as u64) * 1_000_000_000 / cfg.fps.max(1) as u64;
        frames.push(FramePacket::new(
            f as u64,
            timestamp_ns,
            RawImage::from_rgb8(cfg.width, cfg.height, data),
        ));
        // Ground-truth masks are built in draw order and each body's mask has the
        // pixels of every body drawn after it removed, so the mask is what is
        // actually visible. Without this an occluded body's mask would claim
        // pixels the frame does not show, which overstates what the evaluator can
        // fairly credit.
        let mut masks: Vec<Vec<u8>> = Vec::new();
        for b in &bodies {
            let mut mask = vec![0u8; w * h];
            for y in 0..h {
                for x in 0..w {
                    let dx = (x as f32 + 0.5 - b.center[0]) / b.radii[0].max(0.5);
                    let dy = (y as f32 + 0.5 - b.center[1]) / b.radii[1].max(0.5);
                    if dx * dx + dy * dy <= 1.0 {
                        mask[y * w + x] = 1;
                    }
                }
            }
            masks.push(mask);
        }
        // Remove every pixel covered by a body drawn later.
        for i in 0..masks.len() {
            for j in (i + 1)..masks.len() {
                for k in 0..masks[i].len() {
                    if masks[j][k] != 0 {
                        masks[i][k] = 0;
                    }
                }
            }
        }
        let mut objects: Vec<ObjectGt> = Vec::new();
        for (i, b) in bodies.iter().enumerate() {
            let (rle, area) = rle_from_mask(&masks[i]);
            objects.push(ObjectGt {
                id: b.id,
                kind: b.kind.clone(),
                color: b.color,
                center: b.center,
                radii: b.radii,
                area,
                mask_rle: rle,
            });
        }
        gts.push(FrameGt {
            frame: f,
            timestamp_ns,
            objects,
            platform: ObjectGt {
                id: 0,
                kind: "platform".to_string(),
                color: [0, 0, 0],
                center: [0.0, 0.0],
                radii: [0.0, 0.0],
                area: 0,
                mask_rle: Vec::new(),
            },
            velocity: cfg.translation_px_per_frame,
        });
    }
    let _ = scenario;
    (frames, gts)
}

/// Bodies of scenario S5 at frame `t`: one deformable unit whose two axes change
/// with different phases, so its shape is not constant but its centre motion is.
pub fn s5_bodies(cfg: &ScenarioMultiConfig, t: u32) -> Vec<MultiBody> {
    let ox = 80.0 + cfg.translation_px_per_frame[0] * t as f32;
    let oy = 60.0 + cfg.translation_px_per_frame[1] * t as f32;
    let phase = cfg.limb_omega_rad_per_frame[0] * t as f32;
    let r = cfg.body_radius_px;
    let off = differential_offset(cfg, 0, t);
    vec![MultiBody {
        id: 1,
        kind: "unit".to_string(),
        color: [180, 120, 60],
        center: [ox + off[0], oy + off[1]],
        radii: [
            (r[0] * (1.0 + 0.35 * phase.sin())).max(3.0),
            (r[1] * (1.0 + 0.35 * (phase * 0.7).cos())).max(3.0),
        ],
    }]
}

/// Bodies of scenario S6 at frame `t`: three disjoint units that all share one
/// external displacement. Nothing connects them; the shared motion is a nuisance
/// field, and treating it as a direct relation between the units is the failure
/// this scenario exists to catch.
pub fn s6_bodies(cfg: &ScenarioMultiConfig, t: u32) -> Vec<MultiBody> {
    let dx = cfg.translation_px_per_frame[0] * t as f32;
    let dy = cfg.translation_px_per_frame[1] * t as f32;
    let r = [cfg.body_radius_px[0] * 0.7, cfg.body_radius_px[1] * 0.7];
    let o1 = differential_offset(cfg, 0, t);
    let o2 = differential_offset(cfg, 1, t);
    let o3 = differential_offset(cfg, 2, t);
    vec![
        MultiBody {
            id: 1,
            kind: "unit".to_string(),
            color: [90, 200, 120],
            center: [40.0 + dx + o1[0], 40.0 + dy + o1[1]],
            radii: r,
        },
        MultiBody {
            id: 2,
            kind: "unit".to_string(),
            color: [200, 180, 60],
            center: [110.0 + dx + o2[0], 46.0 + dy + o2[1]],
            radii: r,
        },
        MultiBody {
            id: 3,
            kind: "unit".to_string(),
            color: [140, 90, 220],
            center: [76.0 + dx + o3[0], 96.0 + dy + o3[1]],
            radii: r,
        },
    ]
}

/// Bodies of scenario S4 at frame `t`: one unit travelling left to right behind a
/// static occluder, which is drawn last so it hides the unit while they overlap.
/// The ground-truth masks are visibility-correct, so the unit's mask shrinks to
/// the visible part while it is behind the occluder.
pub fn s4_bodies(cfg: &ScenarioMultiConfig, t: u32) -> Vec<MultiBody> {
    let w = cfg.width as f32;
    let h = cfg.height as f32;
    let span = w - 2.0 * cfg.body_radius_px[0] - 8.0;
    let phase = (t as f32 + 1.0) / (cfg.frames.max(1) as f32 + 1.0);
    let cx = 4.0 + cfg.body_radius_px[0] + span * phase;
    let r = [cfg.body_radius_px[0] * 0.8, cfg.body_radius_px[1] * 0.8];
    // Differential condition: the unit gets vertical motion of its own, so its
    // trajectory differs from the static occluder and from the background. Without
    // this the differential run rendered the same frames as the shared run.
    let own = if cfg.differential_motion {
        let phase2 = 2.0 * std::f32::consts::PI * t as f32 / cfg.frames.max(2) as f32;
        [0.0, 6.0 * phase2.sin()]
    } else {
        [0.0, 0.0]
    };
    vec![
        MultiBody {
            id: 1,
            kind: "unit".to_string(),
            color: [70, 160, 220],
            center: [
                cx,
                h * 0.5 + cfg.translation_px_per_frame[1] * t as f32 + own[1],
            ],
            radii: r,
        },
        MultiBody {
            id: 2,
            kind: "occluder".to_string(),
            color: [200, 200, 190],
            center: [w * 0.5, h * 0.5],
            // Wide enough that the unit is fully hidden for several frames: with a
            // 2 px/frame traverse and an 8 px bar the object was never invisible for
            // a whole frame, so the scenario did not test occlusion at all.
            radii: [16.0, h * 0.42],
        },
    ]
}

pub fn render_s4(cfg: &ScenarioMultiConfig) -> (Vec<FramePacket>, Vec<FrameGt>) {
    render_multi_bodies(cfg, "S4", s4_bodies)
}

pub fn render_s5(cfg: &ScenarioMultiConfig) -> (Vec<FramePacket>, Vec<FrameGt>) {
    render_multi_bodies(cfg, "S5", s5_bodies)
}

pub fn render_s6(cfg: &ScenarioMultiConfig) -> (Vec<FramePacket>, Vec<FrameGt>) {
    render_multi_bodies(cfg, "S6", s6_bodies)
}

pub fn render_s2(cfg: &ScenarioMultiConfig) -> (Vec<FramePacket>, Vec<FrameGt>) {
    render_multi_bodies(cfg, "S2", s2_bodies)
}

pub fn render_s3(cfg: &ScenarioMultiConfig) -> (Vec<FramePacket>, Vec<FrameGt>) {
    render_multi_bodies(cfg, "S3", s3_bodies)
}

/// Write a multi-body dataset: frames in `frames/`, ground truth in
/// `ground_truth/`.
pub fn write_multi_dataset(
    dir: &Path,
    scenario: &str,
    cfg: &ScenarioMultiConfig,
) -> Result<S1Manifest> {
    let frames_dir = dir.join("frames");
    let gt_dir = dir.join("ground_truth");
    ensure_dir(&frames_dir)?;
    ensure_dir(&gt_dir)?;
    let (frames, gts) = match scenario.to_ascii_lowercase().as_str() {
        "s3" => render_s3(cfg),
        "s4" => render_s4(cfg),
        "s5" => render_s5(cfg),
        "s6" => render_s6(cfg),
        _ => render_s2(cfg),
    };
    for (i, p) in frames.iter().enumerate() {
        let path = frames_dir.join(format!("frame_{:04}.i1f", i));
        std::fs::write(&path, encode_packet(p))
            .with_context(|| format!("writing {}", path.display()))?;
    }
    let gt_path = gt_dir.join("gt.json");
    crate::logging::artifacts::write_json(&gt_path, &gts)?;
    let manifest = S1Manifest {
        scenario: scenario.to_uppercase(),
        condition: if cfg.differential_motion {
            "differential".to_string()
        } else {
            "shared".to_string()
        },
        seed: cfg.seed,
        width: cfg.width,
        height: cfg.height,
        frames: cfg.frames,
        fps: cfg.fps,
        supersample: cfg.supersample,
        object_count: gts.first().map(|g| g.objects.len() as u32).unwrap_or(0),
        scene: S1SceneSpec {
            start_origin: [0.0, 0.0],
            velocity: cfg.translation_px_per_frame,
            platform: PlatformSpec {
                color: [0, 0, 0],
                half_size: [0.0, 0.0],
            },
            units: Vec::new(),
            background: BackgroundSpec {
                color_a: [0, 0, 0],
                color_b: [0, 0, 0],
                blobs: Vec::new(),
            },
            noise_sigma: cfg.noise_sigma,
        },
        frames_dir: frames_dir.display().to_string(),
        ground_truth_path: gt_path.display().to_string(),
        notes: vec![format!(
            "{scenario}: bodies defined by the renderer for this scenario; ground truth stays in ground_truth/"
        )],
    };
    crate::logging::artifacts::write_json(&dir.join("manifest.json"), &manifest)?;
    Ok(manifest)
}

#[cfg(test)]
mod multi_tests {
    use super::*;

    fn cfg() -> ScenarioMultiConfig {
        ScenarioMultiConfig {
            seed: 5,
            width: 128,
            height: 96,
            frames: 5,
            fps: 30,
            supersample: 2,
            body_radius_px: [15.0, 13.0],
            limb_radius_px: [10.0, 5.0],
            limb_omega_rad_per_frame: [0.12, -0.1],
            limb_pivot_px: [8.0, 6.0],
            translation_px_per_frame: [1.0, 0.0],
            gap_px: 0.0,
            noise_sigma: 0.005,
            background_mode: "gradient_blobs".to_string(),
            depth_mode: "none".to_string(),
            differential_motion: false,
            body_velocity_px_per_frame: [[0.6, 0.1], [-0.5, 0.3], [0.2, -0.5]],
        }
    }

    #[test]
    fn s2_limbs_move_differently_from_the_torso() {
        let (frames, gts) = render_s2(&cfg());
        assert_eq!(frames.len(), 5);
        let f0 = &gts[0].objects;
        let f1 = &gts[1].objects;
        assert_eq!(f0.len(), 3, "torso plus two limbs");
        let torso_move = [
            f1[0].center[0] - f0[0].center[0],
            f1[0].center[1] - f0[0].center[1],
        ];
        let limb_move = [
            f1[1].center[0] - f0[1].center[0],
            f1[1].center[1] - f0[1].center[1],
        ];
        assert!((torso_move[0] - 1.0).abs() < 1e-4);
        assert!(
            (limb_move[1] - torso_move[1]).abs() > 0.2,
            "limb must move differently"
        );
        // The limbs stay attached: the gap to the torso centre stays bounded.
        for f in gts.iter() {
            let d = ((f.objects[1].center[0] - f.objects[0].center[0]).powi(2)
                + (f.objects[1].center[1] - f.objects[0].center[1]).powi(2))
            .sqrt();
            assert!(d < 30.0, "limb must stay near the torso: {d}");
        }
    }

    #[test]
    fn s3_units_touch_and_move_together() {
        let (_, gts) = render_s3(&cfg());
        let f0 = &gts[0].objects;
        assert_eq!(f0.len(), 2);
        let gap = (f0[1].center[0] - f0[0].center[0]).abs() - (f0[0].radii[0] + f0[1].radii[0]);
        assert!(gap.abs() < 0.6, "units must touch: gap {gap}");
        let f1 = &gts[1].objects;
        for i in 0..2 {
            assert!((f1[i].center[0] - f0[i].center[0] - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn multi_render_is_deterministic() {
        let (a, ga) = render_s2(&cfg());
        let (b, gb) = render_s2(&cfg());
        assert_eq!(a[0].image.pixels.as_ref(), b[0].image.pixels.as_ref());
        assert_eq!(ga[0].objects[0].mask_rle, gb[0].objects[0].mask_rle);
    }
}
// ---------------------------------------------------------------------------
// Explicit scenario identity
// ---------------------------------------------------------------------------

/// The six mandatory scenario families, as a closed type.
///
/// Every dispatch path goes through this type, so a scenario cannot silently be
/// rendered with another scenario's parameters or checked by another scenario's
/// logic. There is no generic fallback: an unknown identifier is an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scenario {
    S1,
    S2,
    S3,
    S4,
    S5,
    S6,
}

impl Scenario {
    pub fn all() -> [Scenario; 6] {
        [
            Scenario::S1,
            Scenario::S2,
            Scenario::S3,
            Scenario::S4,
            Scenario::S5,
            Scenario::S6,
        ]
    }

    pub fn id(&self) -> &'static str {
        match self {
            Scenario::S1 => "s1",
            Scenario::S2 => "s2",
            Scenario::S3 => "s3",
            Scenario::S4 => "s4",
            Scenario::S5 => "s5",
            Scenario::S6 => "s6",
        }
    }

    pub fn parse(text: &str) -> Option<Scenario> {
        Scenario::all()
            .into_iter()
            .find(|s| s.id().eq_ignore_ascii_case(text))
    }

    /// What physical structure this scenario is built to test.
    pub fn expected_structure(&self) -> &'static str {
        match self {
            Scenario::S1 => "two separate units moving together: must not merge",
            Scenario::S2 => "one articulated unit with differently moving parts: must not fragment",
            Scenario::S3 => "two distinct units in contact: must not weld",
            Scenario::S4 => "one unit occluded and reappearing: identity must be recovered",
            Scenario::S5 => "one deformable unit: must not split into independent entities",
            Scenario::S6 => "several units under one external cause: must not become one object",
        }
    }

    /// The multi-body configuration this scenario uses. S1 has its own renderer
    /// and no multi-body configuration.
    pub fn multi_config<'a>(
        &self,
        cfg: &'a crate::config::Config,
    ) -> Option<&'a ScenarioMultiConfig> {
        match self {
            Scenario::S1 => None,
            Scenario::S2 => Some(&cfg.scenario_s2),
            Scenario::S3 => Some(&cfg.scenario_s3),
            Scenario::S4 => Some(&cfg.scenario_s4),
            Scenario::S5 => Some(&cfg.scenario_s5),
            Scenario::S6 => Some(&cfg.scenario_s6),
        }
    }

    /// Render this scenario. S1 uses the unit renderer; the rest use the
    /// multi-body renderer with their own configuration.
    pub fn render(&self, cfg: &crate::config::Config) -> Result<(Vec<FramePacket>, Vec<FrameGt>)> {
        match self {
            Scenario::S1 => {
                let (frames, gt, _scene) = render_s1(&cfg.scenario_s1);
                Ok((frames, gt))
            }
            Scenario::S2 => Ok(render_s2(&cfg.scenario_s2)),
            Scenario::S3 => Ok(render_s3(&cfg.scenario_s3)),
            Scenario::S4 => Ok(render_s4(&cfg.scenario_s4)),
            Scenario::S5 => Ok(render_s5(&cfg.scenario_s5)),
            Scenario::S6 => Ok(render_s6(&cfg.scenario_s6)),
        }
    }
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;

    fn cfg() -> crate::config::Config {
        crate::config::Config::load(std::path::Path::new("configs/default.toml"))
            .expect("default config loads")
    }

    #[test]
    fn every_scenario_identifier_round_trips() {
        for s in Scenario::all() {
            assert_eq!(Scenario::parse(s.id()), Some(s));
            assert_eq!(Scenario::parse(&s.id().to_uppercase()), Some(s));
        }
        assert_eq!(Scenario::parse("s7"), None);
        assert_eq!(Scenario::parse(""), None);
        assert_eq!(Scenario::all().len(), 6);
    }

    #[test]
    fn every_scenario_renders_its_own_scene() {
        let cfg = cfg();
        let mut seeds = Vec::new();
        for s in Scenario::all() {
            let (frames, gt) = s.render(&cfg).expect("scenario renders");
            assert!(!frames.is_empty(), "{} rendered no frames", s.id());
            assert_eq!(gt.len(), frames.len(), "{} ground truth length", s.id());
            if s != Scenario::S1 {
                let multi = s
                    .multi_config(&cfg)
                    .unwrap_or_else(|| panic!("{} has no multi config", s.id()));
                seeds.push((s.id(), multi.seed));
            }
        }
        // No two scenarios may share a generator configuration: S5 and S6 used to
        // fall through to S2's parameters.
        for i in 0..seeds.len() {
            for j in (i + 1)..seeds.len() {
                assert_ne!(
                    seeds[i].1, seeds[j].1,
                    "{} and {} share seed {}",
                    seeds[i].0, seeds[j].0, seeds[i].1
                );
            }
        }
    }

    #[test]
    fn scenarios_differ_in_their_ground_truth_structure() {
        let cfg = cfg();
        let counts: Vec<usize> = Scenario::all()
            .iter()
            .map(|s| {
                let (_frames, gt) = s.render(&cfg).expect("renders");
                gt.first().map(|g| g.objects.len()).unwrap_or(0)
            })
            .collect();
        // S2 has torso plus two limbs, S3 two units, S4 unit plus occluder,
        // S5 one unit, S6 three units. They must not all be the same shape.
        assert!(
            counts.iter().any(|c| *c != counts[0]),
            "all scenarios rendered the same object count: {counts:?}"
        );
    }
}
