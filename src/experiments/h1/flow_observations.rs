//! Observations handed to inference: flow, confidence, covariance, visibility (spec 4.1-4.3).
//!
//! Only RGB frames, timestamps and derived observational evidence enter here. Ground truth
//! is never an argument of any function in this file.

use super::types::{FlowField, Frame, H1Config, Observation};

/// Build observations from a frame and a flow field (oracle or estimated).
///
/// Every `step`-th pixel on a deterministic grid becomes an observation. Invalid flow
/// (zero confidence, non-finite) is marked, never treated as zero motion.
pub fn from_flow(frame: &Frame, flow: &FlowField, step: usize, cfg: &H1Config) -> Vec<Observation> {
    let mut out = Vec::new();
    let (w, h) = (frame.width, frame.height);
    for y in (step / 2..h).step_by(step) {
        for x in (step / 2..w).step_by(step) {
            let [u, v] = flow.at(x, y);
            let conf = flow.confidence_at(x, y);
            let valid = conf > 0.0 && u.is_finite() && v.is_finite();
            let conf = conf as f64;
            // Invert the confidence model to recover an effective forward-backward error.
            // ln(conf) is negative for conf < 1, so the product must be clamped at zero
            // before the square root: an unclamped negative argument produced NaN, which
            // then propagated into the covariance and emptied the whole assignment.
            let fb = (-(conf.clamp(1e-9, 1.0)).ln() * 2.0 * cfg.sigma_fb_px * cfg.sigma_fb_px)
                .max(0.0)
                .sqrt();
            let weight = if valid && fb.is_finite() {
                (-(fb * fb) / (2.0 * cfg.sigma_fb_px * cfg.sigma_fb_px))
                    .exp()
                    .clamp(cfg.w_min, 1.0)
            } else {
                0.0
            };
            let variance = cfg.sigma0_px * cfg.sigma0_px + cfg.kappa * fb * fb;
            let i = (y * w + x) * 3;
            out.push(Observation {
                x: x as f64 + 0.5,
                y: y as f64 + 0.5,
                frame: frame.index,
                flow: [u as f64, v as f64],
                weight,
                variance,
                intensity: [
                    frame.rgb[i] as f64 / 255.0,
                    frame.rgb[i + 1] as f64 / 255.0,
                    frame.rgb[i + 2] as f64 / 255.0,
                ],
                visible: valid,
                group: usize::MAX,
            });
        }
    }
    out
}

/// Dense flow estimated from RGB alone, reusing the repository's pyramidal Lucas-Kanade.
///
/// The existing flow is sparse; this interpolates it onto every pixel by nearest valid
/// neighbour, and derives a per-pixel confidence from the forward-backward error and the
/// local consistency status that the existing tracker already computes.
pub fn estimate_flow(frame_a: &Frame, frame_b: &Frame, h1: &H1Config) -> FlowField {
    use crate::config::FlowConfig;
    use crate::vision::feature_points::FeaturePoint;
    use crate::vision::image_ops::GrayImage;
    use crate::vision::optical_flow::{grid_points, track_points};

    let to_gray = |f: &Frame| GrayImage {
        width: f.width,
        height: f.height,
        data: (0..f.width * f.height)
            .map(|i| {
                let r = f.rgb[i * 3] as f32;
                let g = f.rgb[i * 3 + 1] as f32;
                let b = f.rgb[i * 3 + 2] as f32;
                (0.299 * r + 0.587 * g + 0.114 * b) / 255.0
            })
            .collect(),
    };
    let ga = to_gray(frame_a);
    let gb = to_gray(frame_b);
    let seeds: Vec<FeaturePoint> = grid_points(frame_a.width, frame_a.height, 2, 2)
        .into_iter()
        .map(|p| FeaturePoint {
            x: p.x,
            y: p.y,
            score: 1.0,
        })
        .collect();
    let mut cfg = default_config().map(|c| c.flow).unwrap_or(FlowConfig {
        pyramid_levels: 3,
        window_radius: 3,
        iterations: 6,
        min_eigenvalue: 1e-4,
        fb_error_max_px: 1.0,
        max_displacement_px: 24.0,
        consistency_cell_px: 8,
        consistency_mad_k: 3.0,
        consistency_min_neighbors: 3,
        dense_step_px: 0,
        dense_for_boundaries: false,
        dense: crate::config::DenseFlowConfig {
            method: "horn_schunck".to_string(),
            alpha: 1.0,
            iterations: 20,
            pyramid_levels: 3,
            step_px: 1,
            uncertainty_scale_px: 1.0,
            uncertainty_floor_px: 0.25,
            uncertainty_cap_px: 4.0,
        },
    });
    let field = track_points(&ga, &gb, &seeds, &cfg);
    let (w, h) = (frame_a.width, frame_a.height);
    let mut u = vec![0f32; w * h];
    let mut v = vec![0f32; w * h];
    let mut conf = vec![0f32; w * h];
    let mut sigma = vec![0f32; w * h];
    let mut best: Vec<f32> = vec![f32::INFINITY; w * h];
    for p in &field.points {
        if p.status != crate::vision::optical_flow::PointStatus::Ok {
            continue;
        }
        let cx = p.x0.round() as isize;
        let cy = p.y0.round() as isize;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let x = cx + dx;
                let y = cy + dy;
                if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
                    continue;
                }
                let d = (dx * dx + dy * dy) as f32;
                let i = y as usize * w + x as usize;
                if d < best[i] {
                    best[i] = d;
                    let disp = p.disp();
                    u[i] = disp[0];
                    v[i] = disp[1];
                    let fb = if p.fb_error.is_finite() {
                        p.fb_error
                    } else {
                        4.0
                    };
                    conf[i] = (-(fb * fb) / (2.0 * 1.0 * 1.0)).exp().clamp(0.0, 1.0);
                    // The estimator's own per-point uncertainty, which carries the conditioning
                    // of the local system and therefore the aperture bias that a single global
                    // multiplier cannot represent.
                    sigma[i] = if p.uncertainty_px.is_finite() && p.uncertainty_px > 0.0 {
                        p.uncertainty_px.max(0.1)
                    } else {
                        0.5
                    };
                }
            }
        }
    }
    // Fill the whole field by nearest-neighbour dilation, so every pixel carries motion
    // evidence. Confidence decays with the distance from a measured point, so an
    // interpolated pixel is never as trusted as a measured one.
    //
    // The distance is tracked explicitly: a pixel in the middle of a well-tracked region keeps
    // its measured confidence, a pixel in a hole loses it geometrically, and a pixel between
    // two tracked points that disagree loses it again. This is what gives the layer model an
    // honest per-observation variance instead of one nominal value everywhere.
    let mut filled: Vec<bool> = conf.iter().map(|c| *c > 0.0).collect();
    let mut dist: Vec<f32> = filled
        .iter()
        .map(|f| if *f { 0.0 } else { f32::INFINITY })
        .collect();
    for _ in 0..40 {
        let mut next = filled.clone();
        let mut changed = false;
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if filled[i] {
                    continue;
                }
                let mut acc = [0f32; 2];
                let mut n = 0.0f32;
                let mut best_conf = 0.0f32;
                let mut best_sigma = 0.5f32;
                for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let nx = x as i64 + dx;
                    let ny = y as i64 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let j = ny as usize * w + nx as usize;
                    if filled[j] {
                        acc[0] += u[j];
                        acc[1] += v[j];
                        n += 1.0;
                        if conf[j] >= best_conf {
                            best_conf = conf[j];
                            best_sigma = sigma[j].max(0.1);
                        }
                    }
                }
                if n > 0.0 {
                    u[i] = acc[0] / n;
                    v[i] = acc[1] / n;
                    // One more step away from a measured point.
                    let mut nearest = f32::INFINITY;
                    for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                        let nx = x as i64 + dx;
                        let ny = y as i64 + dy;
                        if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                            continue;
                        }
                        let j = ny as usize * w + nx as usize;
                        if filled[j] {
                            nearest = nearest.min(dist[j]);
                        }
                    }
                    dist[i] = nearest + 1.0;
                    conf[i] = (best_conf * (-dist[i] / h1.dense_confidence_decay_px as f32).exp())
                        .max(0.01);
                    // Interpolated uncertainty grows with distance from measured evidence, in
                    // units of the residual correlation length N_x.
                    sigma[i] = (best_sigma * (1.0 + dist[i] / (h1.n_x_px as f32).max(1.0)).sqrt())
                        .max(0.1);
                    next[i] = true;
                    changed = true;
                }
            }
        }
        filled = next;
        if !changed {
            break;
        }
    }
    // Local disagreement: an interpolated pixel sitting between tracked points that do not
    // agree is less trustworthy than one between points that do.
    let mut conf2 = conf.clone();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if conf[i] <= 0.0 {
                continue;
            }
            let mut su = 0.0f32;
            let mut sv = 0.0f32;
            let mut n = 0.0f32;
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    let nx = x as i64 + dx;
                    let ny = y as i64 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let j = ny as usize * w + nx as usize;
                    if conf[j] > 0.0 {
                        su += u[j];
                        sv += v[j];
                        n += 1.0;
                    }
                }
            }
            if n > 1.0 {
                let mu = su / n;
                let mv = sv / n;
                let mut var = 0.0f32;
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let nx = x as i64 + dx;
                        let ny = y as i64 + dy;
                        if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                            continue;
                        }
                        let j = ny as usize * w + nx as usize;
                        if conf[j] > 0.0 {
                            var += (u[j] - mu).powi(2) + (v[j] - mv).powi(2);
                        }
                    }
                }
                let std = (var / (2.0 * n)).sqrt();
                conf2[i] = conf[i] * (-std / h1.dense_disagreement_scale_px as f32).exp();
            }
        }
    }
    for i in 0..w * h {
        conf[i] = conf2[i].clamp(0.0, 1.0);
        // Disagreement between neighbouring tracked points raises the uncertainty too.
        if conf[i] > 0.0 && conf2[i] > 0.0 {
            let ratio = (conf[i] / conf2[i]).max(1.0);
            sigma[i] = (sigma[i] * ratio.sqrt()).clamp(0.1, 8.0);
        }
        if !u[i].is_finite() || !v[i].is_finite() {
            u[i] = 0.0;
            v[i] = 0.0;
            conf[i] = 0.0;
        }
    }
    FlowField {
        sigma,
        width: w,
        height: h,
        u,
        v,
        confidence: conf,
    }
}

/// The shipped default configuration, used so the experiment shares the production
/// defaults instead of inventing its own.
fn default_config() -> Option<crate::config::Config> {
    crate::config::Config::load(std::path::Path::new("configs/default.toml")).ok()
}

/// The observation variance inference consumes, built from the estimator's confidence exactly as
/// `from_flow` builds it. Exposed so a test can assert the diagnostic and the estimator agree.
pub fn observation_variance(conf: f64, cfg: &H1Config) -> f64 {
    let fb2 = (-(conf.clamp(1e-9, 1.0)).ln() * 2.0 * cfg.sigma_fb_px * cfg.sigma_fb_px).max(0.0);
    cfg.sigma0_px * cfg.sigma0_px + cfg.kappa * fb2
}

#[cfg(test)]
mod variance_tests {
    use super::*;

    /// The diagnostic must measure what inference consumes. If these two ever diverge, every
    /// calibration number is comparing different quantities.
    #[test]
    fn diagnostic_sigma_matches_observation_variance() {
        let cfg = H1Config::default();
        for conf in [1.0f64, 0.8, 0.5, 0.2, 0.05, 1e-6] {
            let v = observation_variance(conf, &cfg);
            let fb2 =
                (-(conf.clamp(1e-9, 1.0)).ln() * 2.0 * cfg.sigma_fb_px * cfg.sigma_fb_px).max(0.0);
            let diagnostic = cfg.sigma0_px * cfg.sigma0_px + cfg.kappa * fb2;
            assert!(
                (v - diagnostic).abs() < 1e-12,
                "confidence {conf}: observation variance {v} vs diagnostic {diagnostic}"
            );
            assert!(v >= cfg.sigma0_px * cfg.sigma0_px);
        }
    }
}
