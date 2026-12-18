//! The eight registered Benchmark V2 scenes.
//!
//! Each scene is a plan: a list of per-frame `FrameModel`s plus the ground-truth
//! annotations that are not visible in a single frame (parent links, shadow
//! casters, background depth). The renderer turns a plan into frames and masks.
//!
//! The scenes exist to make a capability *testable*, and each one is built so
//! that the evidence a method needs is present and the evidence it must not
//! rely on is absent or misleading:
//!
//! | # | Scene | The evidence that decides it |
//! |---|---|---|
//! | 1 | two bodies, different motion, one appearance | motion only: appearance is identical |
//! | 2 | two bodies, identical motion, permanent gap | the gap only: motion and appearance agree |
//! | 3 | two bodies in contact, independent motion | the motion discontinuity across the contact |
//! | 4 | one articulated body, three parts | part motion vs unit membership |
//! | 5 | one deforming body | outline change without identity change |
//! | 6 | camera motion with depth layers | depth-stratified camera motion vs world motion |
//! | 7 | occluded body plus similar distractor | trajectory continuity, not proximity |
//! | 8 | illumination change plus cast shadows | brightness change is not matter |
//!
//! Every seed jitters the geometry and the motion of a scene, but never the
//! property the scene exists to test: scene 2 keeps one velocity for both
//! bodies, scene 3 keeps the bodies in contact, scene 7 keeps the gaps and the
//! distractor crossing.

use crate::rng::Rng;

use super::camera::Camera;
use super::config::BenchmarkV2Config;
use super::geometry::{Harmonic, Shape};
use super::render::{hsl_to_rgb, BodyState, FrameModel, Texture};
use super::SceneId;

/// A parent/child link inside one articulated body, for the hierarchy metric.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ParentLink {
    pub body_id: u32,
    pub parent_part: u32,
    pub child_part: u32,
}

/// A whole scene before rendering: per-frame models plus frame-invariant truth.
#[derive(Debug, Clone)]
pub struct ScenePlan {
    pub frames: Vec<FrameModel>,
    pub background_depth: f32,
    pub parent_links: Vec<ParentLink>,
    pub shadow_body_ids: Vec<u32>,
}

fn texture(phase: f32, gain: f32) -> Texture {
    Texture {
        freq: 0.9,
        phase,
        gain,
        angle: 0.35,
    }
}

fn body(
    id: u32,
    part: u32,
    kind: &str,
    shape: Shape,
    depth: f32,
    colour: [u8; 3],
    tex: Texture,
) -> BodyState {
    BodyState {
        id,
        part,
        kind: kind.to_string(),
        shape,
        depth,
        colour,
        texture: tex,
        world_velocity: [0.0, 0.0],
        camera_induced: false,
        casts_shadow: false,
        shadow_offset: [0.0, 0.0],
    }
}

/// Scene 1 — two separate bodies with different motion and one shared
/// appearance. Appearance cannot separate them, so a grouping that succeeds has
/// used motion.
fn plan_separation(cfg: &BenchmarkV2Config, seed: u64) -> ScenePlan {
    let c = &cfg.scene_1;
    let mut rng = Rng::new(seed ^ 0x51ce_0001);
    let hue = rng.range_f32(0.0, 360.0);
    let colour = hsl_to_rgb(hue, 0.7, 0.5);
    let tex = texture(0.0, 1.0);
    let radius = [
        c.radius_px[0] * rng.range_f32(0.94, 1.06),
        c.radius_px[1] * rng.range_f32(0.94, 1.06),
    ];
    let jitter = [rng.range_f32(-4.0, 4.0), rng.range_f32(-3.0, 3.0)];
    let start_a = [c.start_a[0] + jitter[0], c.start_a[1] + jitter[1]];
    let start_b = [c.start_b[0] + jitter[0], c.start_b[1] + jitter[1]];
    let vel_a = [
        c.velocity_a[0] * rng.range_f32(0.9, 1.1),
        c.velocity_a[1] * rng.range_f32(0.9, 1.1),
    ];
    let vel_b = [
        c.velocity_b[0] * rng.range_f32(0.9, 1.1),
        c.velocity_b[1] * rng.range_f32(0.9, 1.1),
    ];
    let wobble = c.wobble_b_px * rng.range_f32(0.8, 1.2);
    let period = c.wobble_period_frames.max(2.0);
    let mut frames = Vec::new();
    for t in 0..c.frames {
        let tt = t as f32;
        let a_centre = [start_a[0] + vel_a[0] * tt, start_a[1] + vel_a[1] * tt];
        let phase = 2.0 * std::f32::consts::PI * tt / period;
        let b_centre = [
            start_b[0] + vel_b[0] * tt,
            start_b[1] + vel_b[1] * tt + wobble * phase.sin(),
        ];
        let mut a = body(
            1,
            0,
            "unit",
            Shape::Ellipse {
                center: a_centre,
                radii: radius,
            },
            1.0,
            colour,
            tex,
        );
        a.world_velocity = vel_a;
        let mut b = body(
            2,
            0,
            "unit",
            Shape::Ellipse {
                center: b_centre,
                radii: radius,
            },
            1.0,
            colour,
            tex,
        );
        b.world_velocity = vel_b;
        frames.push(FrameModel {
            bodies: vec![a, b],
            camera: Camera::default(),
            illumination: 1.0,
            light_dir: [0.0, -1.0],
            contact_pairs: Vec::new(),
        });
    }
    ScenePlan {
        frames,
        background_depth: 4.0,
        parent_links: Vec::new(),
        shadow_body_ids: Vec::new(),
    }
}

/// Scene 2 — two separate bodies with identical motion and a permanent gap. The
/// scene exists to catch the false-merge direction: a method that groups by
/// motion pattern alone reports one unit where there are two physical bodies.
fn plan_identical_motion(cfg: &BenchmarkV2Config, seed: u64) -> ScenePlan {
    let c = &cfg.scene_2;
    let mut rng = Rng::new(seed ^ 0x51ce_0002);
    let hue = rng.range_f32(0.0, 360.0);
    let colour = hsl_to_rgb(hue, 0.7, 0.5);
    let tex = texture(0.0, 1.0);
    let radius = [
        c.radius_px[0] * rng.range_f32(0.95, 1.05),
        c.radius_px[1] * rng.range_f32(0.95, 1.05),
    ];
    // One translation for both bodies: the gap between them is invariant, so the
    // jitter cannot break the property the scene tests.
    let shift = [rng.range_f32(-5.0, 5.0), rng.range_f32(-4.0, 4.0)];
    let vel = [
        c.velocity[0] * rng.range_f32(0.9, 1.1),
        c.velocity[1] * rng.range_f32(0.9, 1.1),
    ];
    let start_a = [c.start_a[0] + shift[0], c.start_a[1] + shift[1]];
    let start_b = [c.start_b[0] + shift[0], c.start_b[1] + shift[1]];
    let mut frames = Vec::new();
    for t in 0..c.frames {
        let tt = t as f32;
        let mut a = body(
            1,
            0,
            "unit",
            Shape::Ellipse {
                center: [start_a[0] + vel[0] * tt, start_a[1] + vel[1] * tt],
                radii: radius,
            },
            1.0,
            colour,
            tex,
        );
        a.world_velocity = vel;
        let mut b = body(
            2,
            0,
            "unit",
            Shape::Ellipse {
                center: [start_b[0] + vel[0] * tt, start_b[1] + vel[1] * tt],
                radii: radius,
            },
            1.0,
            colour,
            tex,
        );
        b.world_velocity = vel;
        frames.push(FrameModel {
            bodies: vec![a, b],
            camera: Camera::default(),
            illumination: 1.0,
            light_dir: [0.0, -1.0],
            contact_pairs: Vec::new(),
        });
    }
    ScenePlan {
        frames,
        background_depth: 4.0,
        parent_links: Vec::new(),
        shadow_body_ids: Vec::new(),
    }
}

/// Scene 3 — two bodies in contact for the whole run, with independent motion.
/// B slides around A's perimeter, so the contact point moves and the two
/// silhouettes never separate. Contact is the only spatial relation that says
/// "same unit", and it is wrong here.
fn plan_contact(cfg: &BenchmarkV2Config, seed: u64) -> ScenePlan {
    let c = &cfg.scene_3;
    let mut rng = Rng::new(seed ^ 0x51ce_0003);
    let hue_a = rng.range_f32(0.0, 360.0);
    let colour_a = hsl_to_rgb(hue_a, 0.7, 0.5);
    let colour_b = hsl_to_rgb((hue_a + 150.0) % 360.0, 0.7, 0.5);
    let radius_a = [
        c.radius_a_px[0] * rng.range_f32(0.95, 1.05),
        c.radius_a_px[1] * rng.range_f32(0.95, 1.05),
    ];
    let radius_b = [
        c.radius_b_px[0] * rng.range_f32(0.95, 1.05),
        c.radius_b_px[1] * rng.range_f32(0.95, 1.05),
    ];
    let centre_a = [
        70.0 + rng.range_f32(-4.0, 4.0),
        60.0 + rng.range_f32(-4.0, 4.0),
    ];
    let carrier = [
        c.carrier_velocity[0] * rng.range_f32(0.9, 1.1),
        c.carrier_velocity[1] * rng.range_f32(0.9, 1.1),
    ];
    let omega = c.slide_omega_rad_per_frame * rng.range_f32(0.9, 1.1);
    let phase0 = c.slide_phase_rad + rng.range_f32(-0.3, 0.3);
    let reach_x = radius_a[0] + radius_b[0] - c.overlap_px;
    let reach_y = radius_a[1] + radius_b[1] - c.overlap_px;
    let mut frames = Vec::new();
    for t in 0..c.frames {
        let tt = t as f32;
        let theta = phase0 + omega * tt;
        let a_centre = [centre_a[0] + carrier[0] * tt, centre_a[1] + carrier[1] * tt];
        // Elliptical reach keeps the two silhouettes overlapping while the
        // contact point travels around A.
        let b_centre = [
            a_centre[0] + reach_x * theta.cos(),
            a_centre[1] + reach_y * theta.sin(),
        ];
        let mut a = body(
            1,
            0,
            "unit",
            Shape::Ellipse {
                center: a_centre,
                radii: radius_a,
            },
            1.0,
            colour_a,
            texture(0.0, 1.0),
        );
        a.world_velocity = carrier;
        let mut b = body(
            2,
            0,
            "unit",
            Shape::Ellipse {
                center: b_centre,
                radii: radius_b,
            },
            1.0,
            colour_b,
            texture(1.1, 1.0),
        );
        // B's velocity is the carrier plus the tangential slide: it is not equal
        // to A's, which is what makes contact ambiguous rather than decisive.
        b.world_velocity = [
            carrier[0] - reach_x * omega * theta.sin(),
            carrier[1] + reach_y * omega * theta.cos(),
        ];
        frames.push(FrameModel {
            bodies: vec![a, b],
            camera: Camera::default(),
            illumination: 1.0,
            light_dir: [0.0, -1.0],
            contact_pairs: vec![(1, 2)],
        });
    }
    ScenePlan {
        frames,
        background_depth: 4.0,
        parent_links: Vec::new(),
        shadow_body_ids: Vec::new(),
    }
}

/// Scene 4 — one articulated body: a torso and two limbs swinging about pivots
/// on it. All three parts are one physical unit; their motion differs, which is
/// exactly the case a motion-only grouping splits.
fn plan_articulated(cfg: &BenchmarkV2Config, seed: u64) -> ScenePlan {
    let c = &cfg.scene_4;
    let mut rng = Rng::new(seed ^ 0x51ce_0004);
    let torso_colour = hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.55, 0.45);
    let limb_colour_1 = hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.7, 0.55);
    let limb_colour_2 = hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.7, 0.55);
    let torso_radii = [
        c.torso_radii_px[0] * rng.range_f32(0.95, 1.05),
        c.torso_radii_px[1] * rng.range_f32(0.95, 1.05),
    ];
    let start = [
        76.0 + rng.range_f32(-4.0, 4.0),
        62.0 + rng.range_f32(-4.0, 4.0),
    ];
    let carrier = [
        c.carrier_velocity[0] * rng.range_f32(0.9, 1.1),
        c.carrier_velocity[1] * rng.range_f32(0.9, 1.1),
    ];
    let mut frames = Vec::new();
    for t in 0..c.frames {
        let tt = t as f32;
        let centre = [start[0] + carrier[0] * tt, start[1] + carrier[1] * tt];
        let mut torso = body(
            1,
            1,
            "torso",
            Shape::Ellipse {
                center: centre,
                radii: torso_radii,
            },
            1.0,
            torso_colour,
            texture(0.0, 1.0),
        );
        torso.world_velocity = carrier;
        let mut bodies = vec![torso];
        for i in 0..2usize {
            let sign = if i == 0 { 1.0 } else { -1.0 };
            let pivot = [
                centre[0] + sign * c.limb_pivot_px[0],
                centre[1] + sign * c.limb_pivot_px[1],
            ];
            let theta = c.limb_phase_rad[i] + c.limb_omega_rad_per_frame[i] * tt;
            let tip = [
                pivot[0] + c.limb_length_px * theta.cos(),
                pivot[1] + c.limb_length_px * theta.sin(),
            ];
            let mut limb = body(
                1,
                2 + i as u32,
                "limb",
                Shape::Capsule {
                    a: pivot,
                    b: tip,
                    radius: c.limb_radius_px,
                },
                1.0,
                if i == 0 { limb_colour_1 } else { limb_colour_2 },
                texture(0.7 + i as f32, 1.0),
            );
            limb.world_velocity = [
                carrier[0] - c.limb_length_px * c.limb_omega_rad_per_frame[i] * theta.sin(),
                carrier[1] + c.limb_length_px * c.limb_omega_rad_per_frame[i] * theta.cos(),
            ];
            bodies.push(limb);
        }
        frames.push(FrameModel {
            bodies,
            camera: Camera::default(),
            illumination: 1.0,
            light_dir: [0.0, -1.0],
            contact_pairs: Vec::new(),
        });
    }
    ScenePlan {
        frames,
        background_depth: 4.0,
        parent_links: vec![
            ParentLink {
                body_id: 1,
                parent_part: 1,
                child_part: 2,
            },
            ParentLink {
                body_id: 1,
                parent_part: 1,
                child_part: 3,
            },
        ],
        shadow_body_ids: Vec::new(),
    }
}

/// Scene 5 — one body whose outline deforms non-rigidly while it translates.
/// The outline changes on every frame, the identity does not.
fn plan_deforming(cfg: &BenchmarkV2Config, seed: u64) -> ScenePlan {
    let c = &cfg.scene_5;
    let mut rng = Rng::new(seed ^ 0x51ce_0005);
    let colour = hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.65, 0.5);
    let radii = [
        c.radii_px[0] * rng.range_f32(0.95, 1.05),
        c.radii_px[1] * rng.range_f32(0.95, 1.05),
    ];
    let start = [
        c.start[0] + rng.range_f32(-4.0, 4.0),
        c.start[1] + rng.range_f32(-4.0, 4.0),
    ];
    let vel = [
        c.velocity[0] * rng.range_f32(0.9, 1.1),
        c.velocity[1] * rng.range_f32(0.9, 1.1),
    ];
    let omega = c.deform_omega_rad_per_frame * rng.range_f32(0.9, 1.1);
    let mut frames = Vec::new();
    for t in 0..c.frames {
        let tt = t as f32;
        let centre = [start[0] + vel[0] * tt, start[1] + vel[1] * tt];
        let harmonics = vec![
            Harmonic {
                k: 2,
                amplitude: c.harmonic_amplitudes[0],
                phase: omega * tt,
            },
            Harmonic {
                k: 3,
                amplitude: c.harmonic_amplitudes[1],
                phase: 1.3 * omega * tt + 0.7,
            },
            Harmonic {
                k: 5,
                amplitude: c.harmonic_amplitudes[2],
                phase: 0.7 * omega * tt + 1.9,
            },
        ];
        let mut b = body(
            1,
            0,
            "blob",
            Shape::Blob {
                center: centre,
                radii,
                harmonics,
            },
            1.0,
            colour,
            texture(0.0, 1.0),
        );
        b.world_velocity = vel;
        frames.push(FrameModel {
            bodies: vec![b],
            camera: Camera::default(),
            illumination: 1.0,
            light_dir: [0.0, -1.0],
            contact_pairs: Vec::new(),
        });
    }
    ScenePlan {
        frames,
        background_depth: 4.0,
        parent_links: Vec::new(),
        shadow_body_ids: Vec::new(),
    }
}

/// Scene 6 — camera motion with depth variation. Two bodies are static in the
/// world at different depths, and one really moves. Pan shifts every depth
/// equally, the dolly shifts a layer by `1 / z`, and the zoom scales the image:
/// a single global translation cannot explain the frame, and the static bodies
/// still move in the image.
fn plan_camera_depth(cfg: &BenchmarkV2Config, seed: u64) -> ScenePlan {
    let c = &cfg.scene_6;
    let mut rng = Rng::new(seed ^ 0x51ce_0006);
    let principal = [cfg.width as f32 * 0.5, cfg.height as f32 * 0.5];
    let camera = Camera {
        pan_px_per_frame: [
            c.pan_px_per_frame[0] * rng.range_f32(0.9, 1.1),
            c.pan_px_per_frame[1] * rng.range_f32(0.9, 1.1),
        ],
        dolly_px_per_frame: [
            c.dolly_px_per_frame[0] * rng.range_f32(0.9, 1.1),
            c.dolly_px_per_frame[1] * rng.range_f32(0.9, 1.1),
        ],
        zoom_per_frame: c.zoom_per_frame * rng.range_f32(0.85, 1.15),
    };
    let colour_near = hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.65, 0.5);
    let colour_far = hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.65, 0.5);
    let colour_mover = hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.65, 0.5);
    let radii = [
        c.body_radius_px[0] * rng.range_f32(0.95, 1.05),
        c.body_radius_px[1] * rng.range_f32(0.95, 1.05),
    ];
    let jitter = [rng.range_f32(-3.0, 3.0), rng.range_f32(-3.0, 3.0)];
    let mover_vel = [
        c.mover_world_velocity[0] * rng.range_f32(0.9, 1.1),
        c.mover_world_velocity[1] * rng.range_f32(0.9, 1.1),
    ];
    let mut frames = Vec::new();
    for t in 0..c.frames {
        let tt = t as f32;
        let near_world = [c.static_near[0] + jitter[0], c.static_near[1] + jitter[1]];
        let far_world = [c.static_far[0] + jitter[0], c.static_far[1] + jitter[1]];
        let mover_world = [
            c.mover[0] + jitter[0] + mover_vel[0] * tt,
            c.mover[1] + jitter[1] + mover_vel[1] * tt,
        ];
        let near_centre = camera.project(near_world, c.static_near_depth, principal, t);
        let far_centre = camera.project(far_world, c.static_far_depth, principal, t);
        let mover_centre = camera.project(mover_world, c.mover_depth, principal, t);
        // Image scale follows 1/z, so the far body is smaller. That is a second
        // depth cue, and it is recorded rather than hidden.
        let scale_near = 1.0 / c.static_near_depth;
        let scale_far = 1.0 / c.static_far_depth;
        let scale_mover = 1.0 / c.mover_depth;
        let mut near = body(
            1,
            0,
            "unit",
            Shape::Ellipse {
                center: near_centre,
                radii: [radii[0] * scale_near, radii[1] * scale_near],
            },
            c.static_near_depth,
            colour_near,
            texture(0.0, 1.0),
        );
        near.camera_induced = true;
        let mut far = body(
            2,
            0,
            "unit",
            Shape::Ellipse {
                center: far_centre,
                radii: [radii[0] * scale_far, radii[1] * scale_far],
            },
            c.static_far_depth,
            colour_far,
            texture(1.3, 1.0),
        );
        far.camera_induced = true;
        let mut mover = body(
            3,
            0,
            "unit",
            Shape::Ellipse {
                center: mover_centre,
                radii: [radii[0] * scale_mover, radii[1] * scale_mover],
            },
            c.mover_depth,
            colour_mover,
            texture(2.1, 1.0),
        );
        mover.world_velocity = mover_vel;
        mover.camera_induced = false;
        frames.push(FrameModel {
            bodies: vec![near, far, mover],
            camera,
            illumination: 1.0,
            light_dir: [0.0, -1.0],
            contact_pairs: Vec::new(),
        });
    }
    ScenePlan {
        frames,
        background_depth: c.background_depth,
        parent_links: Vec::new(),
        shadow_body_ids: Vec::new(),
    }
}

/// Scene 7 — one occluded body and a similar distractor. The target crosses
/// behind the bar repeatedly; the distractor sits exactly where the target was
/// last seen when the target is hidden, and moves the same way. Proximity alone
/// gives the wrong answer; only the pre-gap trajectory does not.
fn plan_occlusion(cfg: &BenchmarkV2Config, seed: u64) -> ScenePlan {
    let c = &cfg.scene_7;
    let mut rng = Rng::new(seed ^ 0x51ce_0007);
    let hue = rng.range_f32(0.0, 360.0);
    let target_colour = hsl_to_rgb(hue, 0.7, 0.5);
    let distractor_colour = hsl_to_rgb((hue + 12.0) % 360.0, 0.7, 0.52);
    let occluder_colour = hsl_to_rgb((hue + 200.0) % 360.0, 0.12, 0.55);
    let radius = [
        c.body_radius_px[0] * rng.range_f32(0.95, 1.05),
        c.body_radius_px[1] * rng.range_f32(0.95, 1.05),
    ];
    let period = c.target_period_frames.max(4.0);
    let phase0 = rng.range_f32(0.0, 0.4);
    let amp = c.target_amplitude_px * rng.range_f32(0.96, 1.04);
    let y_target = c.target_center_y + rng.range_f32(-2.0, 2.0);
    let y_distractor = c.distractor_center_y + rng.range_f32(-2.0, 2.0);
    let distractor_vel = c.distractor_velocity_x * rng.range_f32(0.92, 1.08);
    let mut frames = Vec::new();
    for t in 0..c.frames {
        let tt = t as f32;
        let theta = 2.0 * std::f32::consts::PI * tt / period + phase0;
        // sin^3 rather than sin: the target lingers behind the bar instead of
        // sweeping through it. With a plain sine the body is fully hidden for
        // less than one frame per crossing, so no gap would ever be recorded.
        let s = theta.sin();
        let target_x = c.target_center_x + amp * s * s * s;
        let mut target = body(
            1,
            0,
            "unit",
            Shape::Ellipse {
                center: [target_x, y_target],
                radii: radius,
            },
            c.target_depth,
            target_colour,
            texture(0.0, 1.0),
        );
        target.world_velocity = [
            amp * 3.0 * s * s * theta.cos() * 2.0 * std::f32::consts::PI / period,
            0.0,
        ];
        let distractor_x = c.distractor_start_x + distractor_vel * tt;
        let mut distractor = body(
            2,
            0,
            "distractor",
            Shape::Ellipse {
                center: [distractor_x, y_distractor],
                radii: radius,
            },
            c.distractor_depth,
            distractor_colour,
            texture(2.4, 1.0),
        );
        distractor.world_velocity = [distractor_vel, 0.0];
        let occluder = body(
            3,
            0,
            "occluder",
            Shape::Capsule {
                a: [c.occluder_center_x, c.occluder_top_y],
                b: [c.occluder_center_x, c.occluder_bottom_y],
                radius: c.occluder_half_width_px,
            },
            c.occluder_depth,
            occluder_colour,
            texture(0.4, 0.8),
        );
        frames.push(FrameModel {
            bodies: vec![target, distractor, occluder],
            camera: Camera::default(),
            illumination: 1.0,
            light_dir: [0.0, -1.0],
            contact_pairs: Vec::new(),
        });
    }
    ScenePlan {
        frames,
        background_depth: 4.0,
        parent_links: Vec::new(),
        shadow_body_ids: Vec::new(),
    }
}

/// Scene 8 — changing illumination and cast shadows. Both bodies cast a shadow
/// that swings as the light moves, so a dark patch travels across the
/// background at a speed that belongs to neither body. Brightness change is not
/// matter, and a shadow is not a body.
fn plan_illumination(cfg: &BenchmarkV2Config, seed: u64) -> ScenePlan {
    let c = &cfg.scene_8;
    let mut rng = Rng::new(seed ^ 0x51ce_0008);
    let colour_a = hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.6, 0.5);
    let colour_b = hsl_to_rgb(rng.range_f32(0.0, 360.0), 0.6, 0.5);
    let radius_a = [
        c.radius_a_px[0] * rng.range_f32(0.95, 1.05),
        c.radius_a_px[1] * rng.range_f32(0.95, 1.05),
    ];
    let radius_b = [
        c.radius_b_px[0] * rng.range_f32(0.95, 1.05),
        c.radius_b_px[1] * rng.range_f32(0.95, 1.05),
    ];
    let shift = [rng.range_f32(-4.0, 4.0), rng.range_f32(-3.0, 3.0)];
    let vel_a = [
        c.velocity_a[0] * rng.range_f32(0.9, 1.1),
        c.velocity_a[1] * rng.range_f32(0.9, 1.1),
    ];
    let vel_b = [
        c.velocity_b[0] * rng.range_f32(0.9, 1.1),
        c.velocity_b[1] * rng.range_f32(0.9, 1.1),
    ];
    let shadow_len = c.shadow_length_px * rng.range_f32(0.9, 1.1);
    let mut frames = Vec::new();
    let n = c.frames.max(2) as f32;
    for t in 0..c.frames {
        let tt = t as f32;
        let light_angle = c.light_phase_rad + c.light_omega_rad_per_frame * tt;
        let light_dir = [light_angle.cos(), light_angle.sin()];
        let shadow_offset = [shadow_len * light_dir[0], shadow_len * light_dir[1]];
        let illumination =
            c.illumination_start + (c.illumination_end - c.illumination_start) * tt / (n - 1.0);
        let mut a = body(
            1,
            0,
            "unit",
            Shape::Ellipse {
                center: [
                    c.start_a[0] + shift[0] + vel_a[0] * tt,
                    c.start_a[1] + shift[1] + vel_a[1] * tt,
                ],
                radii: radius_a,
            },
            1.0,
            colour_a,
            texture(0.0, 1.0),
        );
        a.world_velocity = vel_a;
        a.casts_shadow = true;
        a.shadow_offset = shadow_offset;
        let mut b = body(
            2,
            0,
            "unit",
            Shape::Ellipse {
                center: [
                    c.start_b[0] + shift[0] + vel_b[0] * tt,
                    c.start_b[1] + shift[1] + vel_b[1] * tt,
                ],
                radii: radius_b,
            },
            1.0,
            colour_b,
            texture(1.7, 1.0),
        );
        b.world_velocity = vel_b;
        b.casts_shadow = true;
        b.shadow_offset = shadow_offset;
        frames.push(FrameModel {
            bodies: vec![a, b],
            camera: Camera::default(),
            illumination,
            light_dir,
            contact_pairs: Vec::new(),
        });
    }
    ScenePlan {
        frames,
        background_depth: 4.0,
        parent_links: Vec::new(),
        shadow_body_ids: vec![1, 2],
    }
}

pub fn plan(scene: SceneId, cfg: &BenchmarkV2Config, seed: u64) -> ScenePlan {
    match scene {
        SceneId::S1 => plan_separation(cfg, seed),
        SceneId::S2 => plan_identical_motion(cfg, seed),
        SceneId::S3 => plan_contact(cfg, seed),
        SceneId::S4 => plan_articulated(cfg, seed),
        SceneId::S5 => plan_deforming(cfg, seed),
        SceneId::S6 => plan_camera_depth(cfg, seed),
        SceneId::S7 => plan_occlusion(cfg, seed),
        SceneId::S8 => plan_illumination(cfg, seed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluation::benchmark_v2::config::BenchmarkV2Config;
    use std::path::PathBuf;

    fn cfg() -> BenchmarkV2Config {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("configs/benchmark_v2.toml");
        BenchmarkV2Config::load(&path).unwrap()
    }

    #[test]
    fn every_scene_produces_one_model_per_frame() {
        let cfg = cfg();
        for scene in SceneId::all() {
            let plan = plan(scene, &cfg, 1001);
            let expected = match scene {
                SceneId::S1 => cfg.scene_1.frames,
                SceneId::S2 => cfg.scene_2.frames,
                SceneId::S3 => cfg.scene_3.frames,
                SceneId::S4 => cfg.scene_4.frames,
                SceneId::S5 => cfg.scene_5.frames,
                SceneId::S6 => cfg.scene_6.frames,
                SceneId::S7 => cfg.scene_7.frames,
                SceneId::S8 => cfg.scene_8.frames,
            };
            assert_eq!(plan.frames.len(), expected as usize, "{scene:?}");
            assert!(!plan.frames[0].bodies.is_empty());
        }
    }

    #[test]
    fn scene_1_has_two_bodies_with_different_motion_and_one_appearance() {
        let cfg = cfg();
        let plan = plan(SceneId::S1, &cfg, 1001);
        let f0 = &plan.frames[0];
        let f1 = &plan.frames[1];
        assert_eq!(f0.bodies.len(), 2);
        assert_eq!(f0.bodies[0].colour, f0.bodies[1].colour);
        assert_eq!(f0.bodies[0].texture, f0.bodies[1].texture);
        let d0 = [
            f1.bodies[0].shape.center()[0] - f0.bodies[0].shape.center()[0],
            f1.bodies[0].shape.center()[1] - f0.bodies[0].shape.center()[1],
        ];
        let d1 = [
            f1.bodies[1].shape.center()[0] - f0.bodies[1].shape.center()[0],
            f1.bodies[1].shape.center()[1] - f0.bodies[1].shape.center()[1],
        ];
        assert!((d0[0] - d1[0]).abs() > 0.3 || (d0[1] - d1[1]).abs() > 0.1);
    }

    #[test]
    fn scene_2_moves_both_bodies_identically_and_keeps_the_gap() {
        let cfg = cfg();
        let plan = plan(SceneId::S2, &cfg, 1001);
        let mut gaps = Vec::new();
        for pair in plan.frames.windows(2) {
            let (a0, b0) = (&pair[0].bodies[0], &pair[0].bodies[1]);
            let (a1, b1) = (&pair[1].bodies[0], &pair[1].bodies[1]);
            let da = [
                a1.shape.center()[0] - a0.shape.center()[0],
                a1.shape.center()[1] - a0.shape.center()[1],
            ];
            let db = [
                b1.shape.center()[0] - b0.shape.center()[0],
                b1.shape.center()[1] - b0.shape.center()[1],
            ];
            assert!((da[0] - db[0]).abs() < 1e-4);
            assert!((da[1] - db[1]).abs() < 1e-4);
        }
        for f in &plan.frames {
            let a = &f.bodies[0];
            let b = &f.bodies[1];
            let gap = (b.shape.center()[0] - a.shape.center()[0]).abs()
                - (a.shape.bounds().1[0] - a.shape.center()[0])
                - (b.shape.center()[0] - b.shape.bounds().0[0]);
            gaps.push(gap);
        }
        let min = gaps.iter().cloned().fold(f32::INFINITY, f32::min);
        assert!(min >= cfg.scene_2.min_gap_px - 1.0, "min gap {min}");
    }

    #[test]
    fn scene_3_keeps_the_bodies_in_contact_and_moving_differently() {
        let cfg = cfg();
        let plan = plan(SceneId::S3, &cfg, 1001);
        for pair in plan.frames.windows(2) {
            let (a0, b0) = (&pair[0].bodies[0], &pair[0].bodies[1]);
            let (a1, b1) = (&pair[1].bodies[0], &pair[1].bodies[1]);
            let va = [
                a1.shape.center()[0] - a0.shape.center()[0],
                a1.shape.center()[1] - a0.shape.center()[1],
            ];
            let vb = [
                b1.shape.center()[0] - b0.shape.center()[0],
                b1.shape.center()[1] - b0.shape.center()[1],
            ];
            assert!(
                (va[0] - vb[0]).abs() > 1e-3 || (va[1] - vb[1]).abs() > 1e-3,
                "scene 3 bodies must move differently"
            );
        }
        // The silhouettes must still overlap on every frame: that is contact.
        for f in &plan.frames {
            let a = &f.bodies[0];
            let b = &f.bodies[1];
            let ra = a.shape.bounds().1[0] - a.shape.center()[0];
            let rb = b.shape.bounds().1[0] - b.shape.center()[0];
            let d = (b.shape.center()[0] - a.shape.center()[0]).abs();
            assert!(d <= ra + rb, "scene 3 bodies separated: d {d} r {ra} {rb}");
        }
    }

    #[test]
    fn scene_4_has_one_body_in_three_parts_with_parent_links() {
        let cfg = cfg();
        let plan = plan(SceneId::S4, &cfg, 1001);
        let f = &plan.frames[0];
        assert_eq!(f.bodies.len(), 3);
        assert!(f.bodies.iter().all(|b| b.id == 1));
        let parts: Vec<u32> = f.bodies.iter().map(|b| b.part).collect();
        assert_eq!(parts, vec![1, 2, 3]);
        assert_eq!(plan.parent_links.len(), 2);
    }

    #[test]
    fn scene_5_deforms_the_outline_over_time() {
        let cfg = cfg();
        let plan = plan(SceneId::S5, &cfg, 1001);
        let count = |frame: usize| -> usize {
            let shape = &plan.frames[frame].bodies[0].shape;
            let (lo, hi) = shape.bounds();
            let mut n = 0usize;
            let mut y = lo[1];
            while y <= hi[1] {
                let mut x = lo[0];
                while x <= hi[0] {
                    if shape.contains([x, y]) {
                        n += 1;
                    }
                    x += 0.5;
                }
                y += 0.5;
            }
            n
        };
        let a0 = count(0);
        let a1 = count(3);
        assert!(a0 > 500 && a1 > 500, "outline lost: {a0} vs {a1}");
        // The area is nearly preserved by radial harmonics, so compare the
        // silhouettes instead: the outline itself must move.
        let s0 = &plan.frames[0].bodies[0].shape;
        let s1 = &plan.frames[3].bodies[0].shape;
        let (lo, hi) = s0.bounds();
        let mut xor = 0usize;
        let mut y = lo[1];
        while y <= hi[1] {
            let mut x = lo[0];
            while x <= hi[0] {
                if s0.contains([x, y]) != s1.contains([x, y]) {
                    xor += 1;
                }
                x += 0.5;
            }
            y += 0.5;
        }
        let rel = xor as f32 / a0 as f32;
        assert!(rel > 0.03, "outline must change: xor {xor} of {a0} ({rel})");
    }

    #[test]
    fn scene_6_separates_camera_motion_from_world_motion() {
        let cfg = cfg();
        let plan = plan(SceneId::S6, &cfg, 1001);
        let f0 = &plan.frames[0];
        let f1 = &plan.frames[1];
        assert_eq!(f0.bodies.len(), 3);
        let static_bodies: Vec<usize> = f0
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, b)| b.camera_induced)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(static_bodies.len(), 2);
        // The two static bodies move in the image at different speeds because
        // they sit at different depths.
        let d_near = f1.bodies[0].shape.center()[0] - f0.bodies[0].shape.center()[0];
        let d_far = f1.bodies[1].shape.center()[0] - f0.bodies[1].shape.center()[0];
        assert!((d_near - d_far).abs() > 0.2, "near {d_near} far {d_far}");
        // The mover's image motion differs from both.
        let d_mover = f1.bodies[2].shape.center()[0] - f0.bodies[2].shape.center()[0];
        assert!((d_mover - d_near).abs() > 0.2);
    }

    #[test]
    fn scene_7_has_at_least_three_gaps_and_a_distractor_near_the_exit() {
        let cfg = cfg();
        let plan = plan(SceneId::S7, &cfg, 1001);
        let r = plan.frames[0].bodies[0].shape.bounds().1[0]
            - plan.frames[0].bodies[0].shape.center()[0];
        let bar = cfg.scene_7.occluder_half_width_px;
        let centre = cfg.scene_7.occluder_center_x;
        let hidden: Vec<bool> = plan
            .frames
            .iter()
            .map(|f| {
                let x = f.bodies[0].shape.center()[0];
                (x - centre).abs() < bar + r
            })
            .collect();
        let mut gaps = 0usize;
        let mut i = 0usize;
        let mut gap_of = vec![false; hidden.len()];
        while i < hidden.len() {
            if hidden[i] {
                let start = i;
                while i < hidden.len() && hidden[i] {
                    i += 1;
                }
                if start > 0 && i < hidden.len() && (i - start) as u32 >= 2 {
                    gaps += 1;
                    for slot in gap_of.iter_mut().take(i).skip(start) {
                        *slot = true;
                    }
                }
            } else {
                i += 1;
            }
        }
        assert!(gaps >= 3, "only {gaps} gaps");
        // The distractor must pass the target's last-seen position while the
        // target is hidden, moving the same way, otherwise the scene is not an
        // identity trap.
        let mut trap = false;
        for t in 1..plan.frames.len() {
            if !gap_of[t] {
                continue;
            }
            let last = plan.frames[t - 1].bodies[0].shape.center();
            let before = plan.frames[t.saturating_sub(2)].bodies[0].shape.center();
            let dir = [last[0] - before[0], last[1] - before[1]];
            let d = &plan.frames[t].bodies[1];
            let dv = d.world_velocity;
            let horizontal = ((d.shape.center()[0] - last[0]).powi(2)
                + (d.shape.center()[1] - last[1]).powi(2))
            .sqrt();
            if horizontal < 20.0 && dir[0] * dv[0] + dir[1] * dv[1] > 0.0 {
                trap = true;
            }
        }
        assert!(trap, "the distractor never sits near the target's exit");
    }

    #[test]
    fn scene_8_changes_illumination_and_casts_moving_shadows() {
        let cfg = cfg();
        let plan = plan(SceneId::S8, &cfg, 1001);
        let first = plan.frames.first().unwrap();
        let last = plan.frames.last().unwrap();
        assert!((first.illumination - last.illumination).abs() > 0.1);
        assert!(first.bodies.iter().all(|b| b.casts_shadow));
        let s0 = first.bodies[0].shadow_offset;
        let s1 = plan.frames[3].bodies[0].shadow_offset;
        assert!((s0[0] - s1[0]).abs() > 0.5 || (s0[1] - s1[1]).abs() > 0.5);
    }

    #[test]
    fn plans_are_deterministic_per_seed_and_differ_between_seeds() {
        let cfg = cfg();
        let a = plan(SceneId::S1, &cfg, 1001);
        let b = plan(SceneId::S1, &cfg, 1001);
        let c = plan(SceneId::S1, &cfg, 1002);
        assert_eq!(
            a.frames[0].bodies[0].shape.center(),
            b.frames[0].bodies[0].shape.center()
        );
        assert_ne!(a.frames[0].bodies[0].colour, c.frames[0].bodies[0].colour);
    }
}
