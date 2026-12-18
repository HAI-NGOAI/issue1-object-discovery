//! Long-term point trajectories (spec section 5).
//!
//! Seeds on a deterministic grid, propagated by bilinear flow sampling, with validity from
//! image bounds, forward-backward consistency and a maximum displacement. A failed observation
//! is marked missing, never propagated as zero motion.
//!
//! The trajectory is the unit of motion assignment in the temporal condition: one latent
//! assignment per trajectory across all the frames it survives, which is what makes the
//! temporal term a constraint rather than a post-hoc smoothing.

use super::types::{FlowField, Frame, H1Config};

#[derive(Debug, Clone)]
pub struct TrajectoryObservation {
    pub frame: usize,
    pub x: f64,
    pub y: f64,
    pub flow: [f64; 2],
    pub weight: f64,
    pub intensity: [f64; 3],
    pub valid: bool,
}

#[derive(Debug, Clone)]
pub struct Trajectory {
    pub id: usize,
    pub observations: Vec<TrajectoryObservation>,
    pub valid_count: usize,
    pub missing_count: usize,
    pub mean_flow: [f64; 2],
    pub mean_position: [f64; 2],
    pub mean_confidence: f64,
    pub mean_fb_error: f64,
    /// Grid cell the trajectory started in, used to map pixels to trajectories.
    pub seed_cell: (usize, usize),
    pub step: usize,
}

fn sample_bilinear(flow: &FlowField, x: f64, y: f64) -> Option<[f64; 2]> {
    if x < 0.0 || y < 0.0 || x >= flow.width as f64 - 1.0 || y >= flow.height as f64 - 1.0 {
        return None;
    }
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let fx = x - x0 as f64;
    let fy = y - y0 as f64;
    let at = |xx: usize, yy: usize| flow.at(xx, yy);
    let c00 = at(x0, y0);
    let c10 = at(x0 + 1, y0);
    let c01 = at(x0, y0 + 1);
    let c11 = at(x0 + 1, y0 + 1);
    let mut out = [0.0f64; 2];
    for k in 0..2 {
        let a = c00[k] as f64 * (1.0 - fx) + c10[k] as f64 * fx;
        let b = c01[k] as f64 * (1.0 - fx) + c11[k] as f64 * fx;
        out[k] = a * (1.0 - fy) + b * fy;
    }
    if out[0].is_finite() && out[1].is_finite() {
        Some(out)
    } else {
        None
    }
}

/// Build trajectories over a sequence. `flows[i]` is the flow from frame i to frame i+1.
pub fn build(
    frames: &[Frame],
    flows: &[FlowField],
    step: usize,
    cfg: &H1Config,
) -> Vec<Trajectory> {
    let mut out = Vec::new();
    if frames.is_empty() || flows.is_empty() {
        return out;
    }
    let (w, h) = (frames[0].width, frames[0].height);
    let mut id = 0usize;
    for gy in (step / 2..h).step_by(step) {
        for gx in (step / 2..w).step_by(step) {
            let mut x = gx as f64 + 0.5;
            let mut y = gy as f64 + 0.5;
            let mut obs = Vec::new();
            let mut valid = 0usize;
            let mut missing = 0usize;
            let mut flow_sum = [0.0f64; 2];
            let mut pos_sum = [0.0f64; 2];
            let mut conf_sum = 0.0f64;
            let mut fb_sum = 0.0f64;
            for f in 0..frames.len() {
                let frame = &frames[f];
                let i = (y as usize).min(h - 1) * w + (x as usize).min(w - 1);
                let intensity = [
                    frame.rgb[i * 3] as f64 / 255.0,
                    frame.rgb[i * 3 + 1] as f64 / 255.0,
                    frame.rgb[i * 3 + 2] as f64 / 255.0,
                ];
                if f >= flows.len() {
                    obs.push(TrajectoryObservation {
                        frame: f,
                        x,
                        y,
                        flow: [0.0, 0.0],
                        weight: 0.0,
                        intensity,
                        valid: false,
                    });
                    missing += 1;
                    continue;
                }
                let flow = &flows[f];
                let cx = x.round() as usize;
                let cy = y.round() as usize;
                let conf = if cx < w && cy < h {
                    flow.confidence_at(cx, cy) as f64
                } else {
                    0.0
                };
                let Some(disp) = sample_bilinear(flow, x, y) else {
                    obs.push(TrajectoryObservation {
                        frame: f,
                        x,
                        y,
                        flow: [0.0, 0.0],
                        weight: 0.0,
                        intensity,
                        valid: false,
                    });
                    missing += 1;
                    continue;
                };
                let mag = (disp[0] * disp[0] + disp[1] * disp[1]).sqrt();
                let ok = conf > 0.0 && mag <= cfg.max_displacement_px;
                obs.push(TrajectoryObservation {
                    frame: f,
                    x,
                    y,
                    flow: disp,
                    weight: conf,
                    intensity,
                    valid: ok,
                });
                if ok {
                    valid += 1;
                    flow_sum[0] += disp[0];
                    flow_sum[1] += disp[1];
                    pos_sum[0] += x;
                    pos_sum[1] += y;
                    conf_sum += conf;
                    fb_sum += (1.0 - conf).max(0.0);
                    x += disp[0];
                    y += disp[1];
                } else {
                    missing += 1;
                }
            }
            if valid == 0 {
                continue;
            }
            let n = valid as f64;
            out.push(Trajectory {
                id,
                observations: obs,
                valid_count: valid,
                missing_count: missing,
                mean_flow: [flow_sum[0] / n, flow_sum[1] / n],
                mean_position: [pos_sum[0] / n, pos_sum[1] / n],
                mean_confidence: conf_sum / n,
                mean_fb_error: fb_sum / n,
                seed_cell: (gx, gy),
                step,
            });
            id += 1;
        }
    }
    out
}
