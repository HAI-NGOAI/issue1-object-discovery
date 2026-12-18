//! Deterministic H1 renderers with evaluator-only truth (spec section 7).
//!
//! Each scenario produces RGB frames plus, separately, per-object masks, per-motion-mode
//! masks and the true flow. Inference receives only `Frame` and, per condition, a flow field.

use super::types::{FlowField, Frame, FrameTruth, H1Config};
use crate::rng::Rng;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    H1A,
    H1B1,
    H1B2,
    H1C,
    H1D1,
    H1D2,
    H1E,
    /// Registered falsification probe (Test R), not a benchmark scene. Two bodies separated along
    /// x with equal and opposite velocities along y: the only arrangement a single rigid rotation
    /// can absorb exactly. Kept out of `all()` so no existing run changes.
    TestR,
}

impl Scenario {
    pub fn id(&self) -> &'static str {
        match self {
            Scenario::H1A => "h1-a",
            Scenario::H1B1 => "h1-b1",
            Scenario::H1B2 => "h1-b2",
            Scenario::H1C => "h1-c",
            Scenario::H1D1 => "h1-d1",
            Scenario::H1D2 => "h1-d2",
            Scenario::H1E => "h1-e",
            Scenario::TestR => "test-r",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "h1-a" => Scenario::H1A,
            "h1-b1" => Scenario::H1B1,
            "h1-b2" => Scenario::H1B2,
            "h1-c" => Scenario::H1C,
            "h1-d1" => Scenario::H1D1,
            "h1-d2" => Scenario::H1D2,
            "h1-e" => Scenario::H1E,
            "test-r" => Scenario::TestR,
            _ => return None,
        })
    }
    pub fn all() -> [Scenario; 7] {
        [
            Scenario::H1A,
            Scenario::H1B1,
            Scenario::H1B2,
            Scenario::H1C,
            Scenario::H1D1,
            Scenario::H1D2,
            Scenario::H1E,
        ]
    }
}

/// A rendered scene: frames for inference, truth for the evaluator.
pub struct RenderedScene {
    pub scenario: Scenario,
    pub seed: u64,
    pub frames: Vec<Frame>,
    pub truth: Vec<FrameTruth>,
}

struct Ellipse {
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    object: u16,
    mode: u16,
    /// Per-pixel velocity, pixels per frame.
    vel: [f64; 2],
    color: [u8; 3],
    texture: bool,
}

fn background(x: usize, y: usize, w: usize, h: usize) -> [u8; 3] {
    let t = (x as f64 / w as f64) * 0.6 + (y as f64 / h as f64) * 0.4;
    // Spatial structure on the background, sampled in WORLD coordinates. The background is static
    // in every scenario, so pinning the pattern to world coordinates is what makes its texture
    // move with the background as the background's own motion dictates (zero). Without this the
    // background was a smooth gradient, the estimated flow there was unconstrained noise, and the
    // estimated condition measured the noise rather than the layer formulation.
    // Frequencies 0.017-0.109 cycles/px stay well below the 0.5 cycles/px Nyquist limit, so the
    // box-downsampled pyramid does not alias them (near-Nyquist content does fail; see
    // H1_RESOLUTION_FINDING.md).
    let tau = std::f64::consts::TAU;
    let (fx, fy) = (x as f64, y as f64);
    let off = 14.0 * (tau * (fx * 0.031 + fy * 0.017)).sin()
        + 11.0 * (tau * (fx * 0.073 - fy * 0.041)).sin()
        + 9.0 * (tau * (fy * 0.109 + fx * 0.023)).sin();
    [
        (40.0 + 30.0 * t + off).clamp(0.0, 255.0) as u8,
        (55.0 + 25.0 * t + off).clamp(0.0, 255.0) as u8,
        (60.0 + 20.0 * t + off).clamp(0.0, 255.0) as u8,
    ]
}

fn texture_offset_local(lx: i64, ly: i64) -> f64 {
    // Deterministic high-frequency texture in BODY-LOCAL coordinates, so the same surface patch is
    // sampled at the same local position in every frame and the pattern travels with the body.
    // Pinning the texture to image coordinates made a moving body's interior identical between
    // frames, so the temporal gradient vanished and Lucas-Kanade correctly returned zero flow with
    // full confidence - the scene bug that invalidated every measurement before this fix.
    let a = (((lx.rem_euclid(23)) * 37 + (ly.rem_euclid(23)) * 91) % 23) as f64;
    (a - 11.0) * 1.2
}

pub fn render(scenario: Scenario, seed: u64, cfg: &H1Config) -> RenderedScene {
    let (w, h) = (cfg.width, cfg.height);
    let mut rng = Rng::new(seed ^ 0x4831_5eed);
    let mut bodies: Vec<Ellipse> = Vec::new();
    let base = [
        [70u8, 160, 220],
        [220, 150, 60],
        [140, 200, 90],
        [200, 90, 190],
    ];
    match scenario {
        Scenario::H1A => {
            // One rigid body, heterogeneous appearance: texture plus a flat patch.
            bodies.push(Ellipse {
                cx: 50.0,
                cy: 60.0,
                rx: 30.0,
                ry: 22.0,
                object: 1,
                mode: 1,
                vel: [4.0, 1.0],
                color: base[0],
                texture: true,
            });
        }
        Scenario::H1B1 => {
            bodies.push(Ellipse {
                cx: 40.0,
                cy: 60.0,
                rx: 18.0,
                ry: 16.0,
                object: 1,
                mode: 1,
                vel: [3.5, 0.0],
                color: base[0],
                texture: true,
            });
            bodies.push(Ellipse {
                cx: 110.0,
                cy: 60.0,
                rx: 18.0,
                ry: 16.0,
                object: 2,
                mode: 1,
                vel: [3.5, 0.0],
                color: base[1],
                texture: true,
            });
        }
        Scenario::H1B2 => {
            // Same motion, same colour, touching: no reliable visual boundary.
            bodies.push(Ellipse {
                cx: 66.0,
                cy: 60.0,
                rx: 20.0,
                ry: 18.0,
                object: 1,
                mode: 1,
                vel: [3.0, 0.0],
                color: base[0],
                texture: false,
            });
            bodies.push(Ellipse {
                cx: 106.0,
                cy: 60.0,
                rx: 20.0,
                ry: 18.0,
                object: 2,
                mode: 1,
                vel: [3.0, 0.0],
                color: base[0],
                texture: false,
            });
        }
        Scenario::H1C => {
            // One object, three modes: torso plus two limbs moving differently.
            bodies.push(Ellipse {
                cx: 80.0,
                cy: 60.0,
                rx: 26.0,
                ry: 34.0,
                object: 1,
                mode: 1,
                vel: [3.0, 0.0],
                color: base[0],
                texture: true,
            });
            bodies.push(Ellipse {
                cx: 56.0,
                cy: 60.0,
                rx: 10.0,
                ry: 26.0,
                object: 1,
                mode: 2,
                vel: [3.0, 3.0],
                color: base[1],
                texture: true,
            });
            bodies.push(Ellipse {
                cx: 104.0,
                cy: 60.0,
                rx: 10.0,
                ry: 26.0,
                object: 1,
                mode: 3,
                vel: [3.0, -3.0],
                color: base[2],
                texture: true,
            });
        }
        Scenario::H1D1 => {
            // Static planar scene, camera translating: everything moves together.
            bodies.push(Ellipse {
                cx: 50.0,
                cy: 45.0,
                rx: 22.0,
                ry: 18.0,
                object: 1,
                mode: 1,
                vel: [-3.5, 0.0],
                color: base[0],
                texture: true,
            });
            bodies.push(Ellipse {
                cx: 110.0,
                cy: 80.0,
                rx: 24.0,
                ry: 16.0,
                object: 2,
                mode: 1,
                vel: [-3.5, 0.0],
                color: base[1],
                texture: true,
            });
        }
        Scenario::H1D2 => {
            // Static scene, two depths under lateral camera motion: parallax.
            bodies.push(Ellipse {
                cx: 50.0,
                cy: 45.0,
                rx: 22.0,
                ry: 18.0,
                object: 1,
                mode: 1,
                vel: [-3.0, 0.0],
                color: base[0],
                texture: true,
            });
            bodies.push(Ellipse {
                cx: 110.0,
                cy: 80.0,
                rx: 24.0,
                ry: 16.0,
                object: 2,
                mode: 2,
                vel: [-5.0, 0.0],
                color: base[1],
                texture: true,
            });
        }
        Scenario::TestR => {
            // Registered before running (parent CX-DE). Separation (60, 0); velocity difference
            // (0, -6) is perpendicular to it, so a single rotation about the pair's centre
            // (theta = -0.1 rad/frame, t = 0) reproduces both velocities exactly. Required
            // outcome: two clusters or unresolved, never one confident cluster.
            bodies.push(Ellipse {
                cx: 50.0,
                cy: 60.0,
                rx: 20.0,
                ry: 18.0,
                object: 1,
                mode: 1,
                vel: [0.0, 3.0],
                color: base[0],
                texture: true,
            });
            bodies.push(Ellipse {
                cx: 110.0,
                cy: 60.0,
                rx: 20.0,
                ry: 18.0,
                object: 2,
                mode: 2,
                vel: [0.0, -3.0],
                color: base[1],
                texture: true,
            });
        }
        Scenario::H1E => {
            // One body, continuous deformation: the velocity varies smoothly with x.
            bodies.push(Ellipse {
                cx: 80.0,
                cy: 60.0,
                rx: 40.0,
                ry: 24.0,
                object: 1,
                mode: 1,
                vel: [3.0, 0.0],
                color: base[3],
                texture: true,
            });
        }
    }

    let mut frames = Vec::new();
    let mut truth = Vec::new();
    for f in 0..cfg.frames {
        let mut rgb = vec![0u8; w * h * 3];
        let mut object_id = vec![0u16; w * h];
        let mut mode_id = vec![0u16; w * h];
        let mut u = vec![0f32; w * h];
        let mut v = vec![0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut c = background(x, y, w, h);
                for b in &bodies {
                    let t = f as f64;
                    let mut cx = b.cx + b.vel[0] * t;
                    let cy = b.cy + b.vel[1] * t;
                    if scenario == Scenario::H1E {
                        // Smooth deformation: horizontal stretch growing with time.
                        cx = b.cx + 3.0 * t;
                    }
                    let dx = (x as f64 + 0.5 - cx) / b.rx;
                    let dy = (y as f64 + 0.5 - cy) / b.ry;
                    if dx * dx + dy * dy <= 1.0 {
                        let mut off = 0.0;
                        if b.texture {
                            let lx = (x as f64 + 0.5 - cx).round() as i64;
                            let ly = (y as f64 + 0.5 - cy).round() as i64;
                            off = texture_offset_local(lx, ly);
                        } else if dx > -0.2 && dx < 0.2 {
                            off = -14.0; // flat patch: low texture inside the body
                        }
                        c = [
                            (b.color[0] as f64 + off).clamp(0.0, 255.0) as u8,
                            (b.color[1] as f64 + off).clamp(0.0, 255.0) as u8,
                            (b.color[2] as f64 + off).clamp(0.0, 255.0) as u8,
                        ];
                        let i = y * w + x;
                        object_id[i] = b.object;
                        mode_id[i] = b.mode;
                        if scenario == Scenario::H1E {
                            // The renderer translates the body rigidly by 0.6 px per frame; the
                            // truth must declare what is rendered, not a deformation that is not
                            // produced. A genuine deformation renderer is required before H1-E can
                            // test the flexible family at all.
                            u[i] = 3.0;
                            v[i] = 0.0;
                        } else {
                            u[i] = b.vel[0] as f32;
                            v[i] = b.vel[1] as f32;
                        }
                    }
                }
                // Sensor noise.
                for k in 0..3 {
                    let n = rng.normal() * 1.5;
                    let val = c[k] as f64 + n as f64;
                    rgb[(y * w + x) * 3 + k] = val.clamp(0.0, 255.0) as u8;
                }
            }
        }
        let confidence = vec![1.0f32; w * h];
        frames.push(Frame {
            index: f,
            width: w,
            height: h,
            rgb,
        });
        truth.push(FrameTruth {
            frame: f,
            object_id,
            mode_id,
            true_flow: FlowField {
                sigma: Vec::new(),
                width: w,
                height: h,
                u,
                v,
                confidence,
            },
        });
    }
    RenderedScene {
        scenario,
        seed,
        frames,
        truth,
    }
}
