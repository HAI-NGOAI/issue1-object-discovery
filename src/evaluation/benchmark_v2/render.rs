//! The Benchmark V2 renderer.
//!
//! One frame is a pure function of a `FrameModel`: a list of bodies, each with a
//! silhouette, a depth, a colour and an appearance pattern; a camera; an
//! illumination gain; and a light direction for cast shadows. The renderer
//! rasterises at `supersample` x and box-filters down, adds deterministic noise,
//! and returns the frame together with its ground truth.
//!
//! Three properties matter more than the picture:
//!
//! 1. **Visibility-correct masks.** A body's mask contains only the pixels where
//!    it is the nearest covering body, so an occluded body's mask shrinks to what
//!    the frame actually shows. Occlusion events are therefore readable from the
//!    ground truth alone.
//! 2. **Shadows are not bodies.** A cast shadow is drawn on the background and
//!    recorded in a separate mask. It never appears in `bodies`, so an evaluator
//!    can ask whether a predicted unit is a shadow rather than an object.
//! 3. **Depth ordering is real.** Bodies are composited nearest-first by depth,
//!    not by list order, so scene 6's depth layers and scene 7's occluder behave
//!    as the geometry says.

use crate::rng::Rng;
use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::camera::Camera;
use super::geometry::{rle_from_mask, Harmonic, Shape};
use crate::input::frame::{FramePacket, RawImage};

/// The appearance pattern a body carries. Sampled in body-local coordinates, so
/// the pattern travels with the body: a moving body looks like a moving body,
/// not like a hole in a fixed texture.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Texture {
    pub freq: f32,
    pub phase: f32,
    pub gain: f32,
    pub angle: f32,
}

impl Texture {
    /// Multiplier in roughly `[0.72, 1.17] * gain`.
    pub fn sample(&self, local: [f32; 2]) -> f32 {
        let (s, c) = self.angle.sin_cos();
        let u = local[0] * c + local[1] * s;
        let v = -local[0] * s + local[1] * c;
        let t = 0.5 + 0.5 * (self.freq * u + self.phase).sin() * (self.freq * 0.8 * v).cos();
        self.gain * (0.72 + 0.45 * t)
    }
}

/// One drawn part of a body. Parts of the same physical unit share `id`; `part`
/// distinguishes them. A body with one part has `part == 0`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BodyState {
    /// Physical unit id. Parts of one body repeat it.
    pub id: u32,
    /// Part index within the unit. `0` for a single-part body.
    pub part: u32,
    /// `unit`, `torso`, `limb`, `blob`, `occluder` or `distractor`.
    pub kind: String,
    pub shape: Shape,
    /// Depth layer, 1.0 = nearest.
    pub depth: f32,
    pub colour: [u8; 3],
    pub texture: Texture,
    /// Velocity in the world, pixels per frame. Zero for a body that is static
    /// in the world; its image motion is then entirely camera-induced.
    pub world_velocity: [f32; 2],
    pub camera_induced: bool,
    pub casts_shadow: bool,
    /// Image-space offset of the cast shadow from the silhouette.
    pub shadow_offset: [f32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlobSpec {
    pub center: [f32; 2],
    pub radius: f32,
    pub colour: [u8; 3],
    pub alpha: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundSpec {
    pub colour_a: [u8; 3],
    pub colour_b: [u8; 3],
    pub blobs: Vec<BlobSpec>,
    /// Fine texture amplitude, 0 disables it.
    pub grain: f32,
}

impl BackgroundSpec {
    pub fn from_seed(rng: &mut Rng, width: u32, height: u32) -> Self {
        let base = rng.range_f32(0.0, 360.0);
        let mut blobs = Vec::new();
        for _ in 0..6 {
            blobs.push(BlobSpec {
                center: [
                    rng.range_f32(0.0, width as f32),
                    rng.range_f32(0.0, height as f32),
                ],
                radius: rng.range_f32(10.0, 26.0),
                colour: hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.3, rng.range_f32(0.15, 0.35)),
                alpha: rng.range_f32(0.15, 0.35),
            });
        }
        Self {
            colour_a: hsl_to_rgb((base + 200.0) % 360.0, 0.20, 0.18),
            colour_b: hsl_to_rgb((base + 245.0) % 360.0, 0.25, 0.32),
            blobs,
            grain: 0.08,
        }
    }

    fn colour_at(&self, p: [f32; 2], width: f32, height: f32) -> [f32; 3] {
        let tx = (p[0] / width).clamp(0.0, 1.0);
        let ty = (p[1] / height).clamp(0.0, 1.0);
        let t = 0.6 * tx + 0.4 * ty;
        let mut c = [
            self.colour_a[0] as f32 / 255.0 * (1.0 - t) + self.colour_b[0] as f32 / 255.0 * t,
            self.colour_a[1] as f32 / 255.0 * (1.0 - t) + self.colour_b[1] as f32 / 255.0 * t,
            self.colour_a[2] as f32 / 255.0 * (1.0 - t) + self.colour_b[2] as f32 / 255.0 * t,
        ];
        for b in &self.blobs {
            let d = ((p[0] - b.center[0]).powi(2) + (p[1] - b.center[1]).powi(2)).sqrt();
            let falloff = (1.0 - d / b.radius.max(1.0)).clamp(0.0, 1.0) * b.alpha;
            if falloff > 0.0 {
                for k in 0..3 {
                    c[k] = c[k] * (1.0 - falloff) + b.colour[k] as f32 / 255.0 * falloff;
                }
            }
        }
        if self.grain > 0.0 {
            let g = 0.5 + 0.5 * (p[0] * 0.37).sin() * (p[1] * 0.29).cos();
            let gain = 1.0 - self.grain * 0.5 + self.grain * g;
            for k in 0..3 {
                c[k] = (c[k] * gain).clamp(0.0, 1.0);
            }
        }
        c
    }
}

pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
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

/// Everything the renderer needs for one frame.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameModel {
    pub bodies: Vec<BodyState>,
    pub camera: Camera,
    pub illumination: f32,
    pub light_dir: [f32; 2],
    /// Body pairs that touch in this frame. The contact area is measured from
    /// the silhouettes, not taken from the scene code's word for it.
    pub contact_pairs: Vec<(u32, u32)>,
}

#[derive(Debug, Clone, Copy)]
pub struct RenderParams {
    pub width: u32,
    pub height: u32,
    pub supersample: u32,
    pub fps: u32,
    pub noise_sigma: f32,
    pub shadow_strength: f32,
}

/// Nearest covering body at image point `p`, by depth. Returns the index into
/// `bodies`.
fn nearest_body(bodies: &[BodyState], p: [f32; 2]) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, b) in bodies.iter().enumerate() {
        if !b.shape.contains(p) {
            continue;
        }
        match best {
            Some((_, d)) if d <= b.depth => {}
            _ => best = Some((i, b.depth)),
        }
    }
    best.map(|(i, _)| i)
}

/// Render one frame and its ground truth. The ground-truth masks are built from
/// the same nearest-body rule as the pixels, at working resolution.
pub fn render_frame(
    model: &FrameModel,
    params: &RenderParams,
    background: &BackgroundSpec,
    background_depth: f32,
    frame: u32,
    rng: &mut Rng,
) -> Result<(FramePacket, super::V2FrameGt)> {
    let w = params.width as usize;
    let h = params.height as usize;
    let ss = params.supersample.max(1) as usize;
    let principal = [w as f32 * 0.5, h as f32 * 0.5];

    // Painter's order is by depth, nearest first, so the nearest-wins test does
    // not depend on the order the scene listed its bodies in.
    let mut order: Vec<usize> = (0..model.bodies.len()).collect();
    order.sort_by(|a, b| {
        model.bodies[*a]
            .depth
            .partial_cmp(&model.bodies[*b].depth)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(b))
    });
    let sorted: Vec<&BodyState> = order.iter().map(|i| &model.bodies[*i]).collect();

    let mut big = vec![0f32; w * ss * h * ss * 3];
    for by in 0..h * ss {
        for bx in 0..w * ss {
            let x = (bx as f32 + 0.5) / ss as f32;
            let y = (by as f32 + 0.5) / ss as f32;
            let p = [x, y];
            // The background is a plane at `background_depth`; sample it in world
            // coordinates so a camera move moves the texture.
            let world = model
                .camera
                .unproject(p, background_depth, principal, frame);
            let mut c = background.colour_at(world, w as f32, h as f32);
            // Shadows fall on the background plane only.
            let mut shadow = 1.0f32;
            for b in &sorted {
                if !b.casts_shadow {
                    continue;
                }
                let s = b.shape.translated(b.shadow_offset);
                if s.contains(p) {
                    shadow = shadow.min(1.0 - params.shadow_strength);
                }
            }
            for k in 0..3 {
                c[k] *= shadow;
            }
            if let Some(i) = nearest_body(&model.bodies, p) {
                let b = &model.bodies[i];
                let local = [p[0] - b.shape.center()[0], p[1] - b.shape.center()[1]];
                let tex = b.texture.sample(local);
                let n = b.shape.normal(p);
                let lambert =
                    (n[0] * model.light_dir[0] + n[1] * model.light_dir[1]).clamp(0.0, 1.0);
                let shade = 0.82 + 0.18 * lambert;
                let gain = tex * shade * model.illumination;
                for k in 0..3 {
                    c[k] = (b.colour[k] as f32 / 255.0 * gain).clamp(0.0, 1.0);
                }
            } else {
                for k in 0..3 {
                    c[k] = (c[k] * model.illumination).clamp(0.0, 1.0);
                }
            }
            if params.noise_sigma > 0.0 {
                let n = rng.normal() * params.noise_sigma;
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

    let timestamp_ns = (frame as u64) * 1_000_000_000 / params.fps.max(1) as u64;
    let packet = FramePacket::new(
        frame as u64,
        timestamp_ns,
        RawImage::from_rgb8(params.width, params.height, data),
    );

    // Ground truth at working resolution.
    let mut part_masks: Vec<Vec<u8>> = vec![vec![0u8; w * h]; model.bodies.len()];
    let mut shadow_mask = vec![0u8; w * h];
    let mut contact_area: std::collections::BTreeMap<(u32, u32), usize> =
        std::collections::BTreeMap::new();
    for y in 0..h {
        for x in 0..w {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let idx = y * w + x;
            if let Some(i) = nearest_body(&model.bodies, p) {
                part_masks[i][idx] = 1;
            } else {
                for b in &model.bodies {
                    if b.casts_shadow && b.shape.translated(b.shadow_offset).contains(p) {
                        shadow_mask[idx] = 1;
                        break;
                    }
                }
            }
            for (a, b) in &model.contact_pairs {
                let sa = model.bodies.iter().find(|s| s.id == *a);
                let sb = model.bodies.iter().find(|s| s.id == *b);
                if let (Some(sa), Some(sb)) = (sa, sb) {
                    if sa.shape.contains(p) && sb.shape.contains(p) {
                        *contact_area.entry((*a, *b)).or_insert(0) += 1;
                    }
                }
            }
        }
    }

    let mut bodies: Vec<super::V2BodyGt> = Vec::new();
    let mut parts: Vec<super::V2PartGt> = Vec::new();
    let mut ids: Vec<u32> = Vec::new();
    for b in &model.bodies {
        if !ids.contains(&b.id) {
            ids.push(b.id);
        }
    }
    for id in ids {
        let mut mask = vec![0u8; w * h];
        let mut part_ids: Vec<u32> = Vec::new();
        let mut centres: Vec<[f32; 2]> = Vec::new();
        let mut kind = String::new();
        let mut colour = [0u8; 3];
        let mut depth = f32::INFINITY;
        let mut world_velocity = [0.0f32; 2];
        let mut camera_induced = true;
        for (i, b) in model.bodies.iter().enumerate() {
            if b.id != id {
                continue;
            }
            part_ids.push(b.part);
            centres.push(b.shape.center());
            kind = b.kind.clone();
            colour = b.colour;
            depth = depth.min(b.depth);
            world_velocity = b.world_velocity;
            camera_induced = camera_induced && b.camera_induced;
            for k in 0..mask.len() {
                if part_masks[i][k] != 0 {
                    mask[k] = 1;
                }
            }
            let (rle, area) = rle_from_mask(&part_masks[i]);
            parts.push(super::V2PartGt {
                body_id: id,
                part: b.part,
                kind: b.kind.clone(),
                center: b.shape.center(),
                area,
                mask_rle: rle,
            });
        }
        let (rle, area) = rle_from_mask(&mask);
        // Visible centroid: the centre a tracker could actually measure. Falls
        // back to the model centre when the body is fully hidden.
        let centre = if area > 0 {
            let mut sx = 0.0f64;
            let mut sy = 0.0f64;
            for k in 0..mask.len() {
                if mask[k] != 0 {
                    sx += (k % w) as f64 + 0.5;
                    sy += (k / w) as f64 + 0.5;
                }
            }
            [(sx / area as f64) as f32, (sy / area as f64) as f32]
        } else {
            let mut sx = 0.0;
            let mut sy = 0.0;
            for c in &centres {
                sx += c[0];
                sy += c[1];
            }
            [
                sx / centres.len().max(1) as f32,
                sy / centres.len().max(1) as f32,
            ]
        };
        let (lo, hi) = model
            .bodies
            .iter()
            .find(|b| b.id == id)
            .map(|b| b.shape.bounds())
            .unwrap_or(([0.0, 0.0], [0.0, 0.0]));
        bodies.push(super::V2BodyGt {
            id,
            kind,
            colour,
            center: centre,
            radii: [(hi[0] - lo[0]) * 0.5, (hi[1] - lo[1]) * 0.5],
            depth,
            world_velocity,
            image_velocity: [0.0, 0.0],
            camera_induced,
            area,
            visible: area > 0,
            mask_rle: rle,
            parts: part_ids,
        });
    }
    bodies.sort_by_key(|b| b.id);
    parts.sort_by_key(|p| (p.body_id, p.part));

    let (shadow_rle, shadow_area) = rle_from_mask(&shadow_mask);
    let contacts: Vec<super::ContactGt> = model
        .contact_pairs
        .iter()
        .map(|(a, b)| super::ContactGt {
            a: *a,
            b: *b,
            area_px: *contact_area.get(&(*a, *b)).unwrap_or(&0),
        })
        .collect();

    let gt = super::V2FrameGt {
        frame,
        timestamp_ns,
        bodies,
        parts,
        shadow_mask_rle: shadow_rle,
        shadow_area,
        illumination: model.illumination,
        camera: model.camera.state_at(frame),
        contacts,
    };
    Ok((packet, gt))
}

/// Harmonic helper used by the deforming scene.
pub fn harmonic(k: u32, amplitude: f32, phase: f32) -> Harmonic {
    Harmonic {
        k,
        amplitude,
        phase,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluation::benchmark_v2::geometry::Shape;
    use crate::input::decoder::encode_packet;

    fn params() -> RenderParams {
        RenderParams {
            width: 64,
            height: 48,
            supersample: 2,
            fps: 30,
            noise_sigma: 0.0,
            shadow_strength: 0.5,
        }
    }

    fn unit(id: u32, center: [f32; 2], depth: f32) -> BodyState {
        BodyState {
            id,
            part: 0,
            kind: "unit".to_string(),
            shape: Shape::Ellipse {
                center,
                radii: [6.0, 6.0],
            },
            depth,
            colour: [200, 100, 60],
            texture: Texture {
                freq: 0.9,
                phase: 0.0,
                gain: 1.0,
                angle: 0.0,
            },
            world_velocity: [0.0, 0.0],
            camera_induced: false,
            casts_shadow: false,
            shadow_offset: [0.0, 0.0],
        }
    }

    fn background() -> BackgroundSpec {
        BackgroundSpec {
            colour_a: [20, 20, 30],
            colour_b: [40, 50, 60],
            blobs: Vec::new(),
            grain: 0.0,
        }
    }

    #[test]
    fn a_hidden_body_has_an_empty_mask() {
        let near = unit(1, [32.0, 24.0], 1.0);
        let far = unit(2, [32.0, 24.0], 2.0);
        let model = FrameModel {
            bodies: vec![far, near],
            camera: Camera::default(),
            illumination: 1.0,
            light_dir: [0.0, -1.0],
            contact_pairs: vec![],
        };
        let mut rng = Rng::new(1);
        let (_, gt) = render_frame(&model, &params(), &background(), 4.0, 0, &mut rng).unwrap();
        let far_gt = gt.bodies.iter().find(|b| b.id == 2).unwrap();
        let near_gt = gt.bodies.iter().find(|b| b.id == 1).unwrap();
        assert_eq!(far_gt.area, 0);
        assert!(!far_gt.visible);
        assert!(near_gt.area > 50);
    }

    #[test]
    fn masks_do_not_overlap() {
        let model = FrameModel {
            bodies: vec![unit(1, [26.0, 24.0], 1.0), unit(2, [38.0, 24.0], 2.0)],
            camera: Camera::default(),
            illumination: 1.0,
            light_dir: [0.0, -1.0],
            contact_pairs: vec![],
        };
        let mut rng = Rng::new(2);
        let (_, gt) = render_frame(&model, &params(), &background(), 4.0, 0, &mut rng).unwrap();
        let a = &gt.bodies.iter().find(|b| b.id == 1).unwrap().mask_rle;
        let b = &gt.bodies.iter().find(|b| b.id == 2).unwrap().mask_rle;
        let n = 64 * 48;
        let mut ma = vec![0u8; n];
        let mut mb = vec![0u8; n];
        for [s, l] in a {
            for k in (*s as usize)..((*s + *l) as usize) {
                ma[k] = 1;
            }
        }
        for [s, l] in b {
            for k in (*s as usize)..((*s + *l) as usize) {
                mb[k] = 1;
            }
        }
        assert!(ma.iter().zip(mb.iter()).all(|(x, y)| !(x == &1 && y == &1)));
    }

    #[test]
    fn a_shadow_is_recorded_separately_and_is_not_a_body() {
        let mut b = unit(1, [24.0, 24.0], 1.0);
        b.casts_shadow = true;
        b.shadow_offset = [16.0, 0.0];
        let model = FrameModel {
            bodies: vec![b],
            camera: Camera::default(),
            illumination: 1.0,
            light_dir: [-1.0, 0.0],
            contact_pairs: vec![],
        };
        let mut rng = Rng::new(3);
        let (_, gt) = render_frame(
            &model,
            &RenderParams {
                shadow_strength: 0.6,
                ..params()
            },
            &background(),
            4.0,
            0,
            &mut rng,
        )
        .unwrap();
        assert_eq!(gt.bodies.len(), 1);
        assert!(gt.shadow_area > 20, "shadow area {}", gt.shadow_area);
        assert!(!gt.bodies[0].mask_rle.is_empty());
    }

    #[test]
    fn rendering_is_deterministic() {
        let model = FrameModel {
            bodies: vec![unit(1, [26.0, 24.0], 1.0)],
            camera: Camera::default(),
            illumination: 1.0,
            light_dir: [0.0, -1.0],
            contact_pairs: vec![],
        };
        let mut a = Rng::new(9);
        let mut b = Rng::new(9);
        let (fa, ga) = render_frame(&model, &params(), &background(), 4.0, 0, &mut a).unwrap();
        let (fb, gb) = render_frame(&model, &params(), &background(), 4.0, 0, &mut b).unwrap();
        assert_eq!(fa.image.pixels.as_ref(), fb.image.pixels.as_ref());
        assert_eq!(ga.bodies[0].mask_rle, gb.bodies[0].mask_rle);
        let encoded = encode_packet(&fa);
        assert!(!encoded.is_empty());
    }
}
