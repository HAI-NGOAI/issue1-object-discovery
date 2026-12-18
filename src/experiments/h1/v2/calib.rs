//! DK/DL: is the flow sigma miscalibrated where the flow gradient is large?
//!
//! The silhouette finding (the particles that break off a body sit on its boundary at 4 to 8 times
//! the interior rate) has two candidate causes: the likelihood, which was tested and rejected, and
//! the observation uncertainty, which is tested here. The question is whether the calibrated
//! per-point sigma still describes the error where the flow field changes fast, or whether the error
//! there is much larger than the sigma the observation carries.
//!
//! Everything in this module is a measurement. The only thing that ever enters inference is the
//! estimated field's own gradient, which is measurable at inference time; truth is used here to
//! establish the relationship, which is calibration, not leakage.

use super::super::scenarios::{self, Scenario};
use super::super::types::{FlowField, H1Config};

/// Magnitude of the flow field's spatial gradient, `sqrt(ux^2 + uy^2 + vx^2 + vy^2)`, in
/// pixels per frame per pixel, from central differences on the estimated field.
pub fn gradient_magnitude(field: &FlowField) -> Vec<f32> {
    let (w, h) = (field.width, field.height);
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let xm = if x == 0 { 0 } else { x - 1 };
            let xp = if x + 1 >= w { w - 1 } else { x + 1 };
            let ym = if y == 0 { 0 } else { y - 1 };
            let yp = if y + 1 >= h { h - 1 } else { y + 1 };
            let dx = (xp - xm).max(1) as f32;
            let dy = (yp - ym).max(1) as f32;
            let [u_xp, _] = field.at(xp, y);
            let [u_xm, _] = field.at(xm, y);
            let [_, v_xp] = field.at(xp, y);
            let [_, v_xm] = field.at(xm, y);
            let [u_yp, _] = field.at(x, yp);
            let [u_ym, _] = field.at(x, ym);
            let [_, v_yp] = field.at(x, yp);
            let [_, v_ym] = field.at(x, ym);
            let ux = (u_xp - u_xm) / dx;
            let uy = (u_yp - u_ym) / dy;
            let vx = (v_xp - v_xm) / dx;
            let vy = (v_yp - v_ym) / dy;
            out[y * w + x] = (ux * ux + uy * uy + vx * vx + vy * vy).sqrt();
        }
    }
    out
}

/// Distance in pixels from each pixel to the nearest pixel of a different object id, by a two-pass
/// chamfer transform with unit and diagonal weights. Pixels on the silhouette are 0.
pub fn boundary_distance(object_id: &[u16], w: usize, h: usize) -> Vec<f32> {
    let mut dist = vec![f32::INFINITY; w * h];
    for y in 0..h {
        for x in 0..w {
            let here = object_id[y * w + x];
            let mut edge = x == 0 || y == 0 || x + 1 >= w || y + 1 >= h;
            for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                let nx = x as i64 + dx;
                let ny = y as i64 + dy;
                if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                    continue;
                }
                if object_id[ny as usize * w + nx as usize] != here {
                    edge = true;
                }
            }
            if edge {
                dist[y * w + x] = 0.0;
            }
        }
    }
    // Forward pass.
    for y in 0..h {
        for x in 0..w {
            let mut d = dist[y * w + x];
            if x > 0 {
                d = d.min(dist[y * w + x - 1] + 1.0);
            }
            if y > 0 {
                d = d.min(dist[(y - 1) * w + x] + 1.0);
                if x > 0 {
                    d = d.min(dist[(y - 1) * w + x - 1] + 1.414);
                }
                if x + 1 < w {
                    d = d.min(dist[(y - 1) * w + x + 1] + 1.414);
                }
            }
            dist[y * w + x] = d;
        }
    }
    // Backward pass.
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let mut d = dist[y * w + x];
            if x + 1 < w {
                d = d.min(dist[y * w + x + 1] + 1.0);
            }
            if y + 1 < h {
                d = d.min(dist[(y + 1) * w + x] + 1.0);
                if x + 1 < w {
                    d = d.min(dist[(y + 1) * w + x + 1] + 1.414);
                }
                if x > 0 {
                    d = d.min(dist[(y + 1) * w + x - 1] + 1.414);
                }
            }
            dist[y * w + x] = d;
        }
    }
    dist
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CalibBin {
    pub lo: f64,
    pub hi: f64,
    pub n: usize,
    pub err_p50: f64,
    pub err_p90: f64,
    pub sigma_p50: f64,
    pub ratio_sigma_over_error: f64,
    pub within_one_sigma: f64,
}

fn quantile(v: &mut [f64], q: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let i = ((v.len() as f64 - 1.0) * q).round() as usize;
    v[i.min(v.len() - 1)]
}

/// Bin the flow residual against a covariate, using the same residual and sigma definitions as the
/// Q3 calibration diagnostic so the numbers are comparable with the 1.22-1.41x global figure.
pub fn calibration_by(
    est: &FlowField,
    truth: &FlowField,
    covariate: &[f32],
    edges: &[f64],
    sigma_at: &dyn Fn(usize, usize) -> f64,
) -> Vec<CalibBin> {
    let (w, h) = (est.width, est.height);
    let nb = edges.len() + 1;
    let mut errs: Vec<Vec<f64>> = vec![Vec::new(); nb];
    let mut sigs: Vec<Vec<f64>> = vec![Vec::new(); nb];
    let mut within: Vec<usize> = vec![0; nb];
    for y in 0..h {
        for x in 0..w {
            if est.confidence_at(x, y) <= 0.0 {
                continue;
            }
            let [u, v] = est.at(x, y);
            let [tu, tv] = truth.at(x, y);
            if !u.is_finite() || !v.is_finite() || !tu.is_finite() || !tv.is_finite() {
                continue;
            }
            let e = ((u as f64 - tu as f64).powi(2) + (v as f64 - tv as f64).powi(2)).sqrt();
            let s = sigma_at(x, y);
            if !s.is_finite() || s <= 0.0 {
                continue;
            }
            let g = covariate[y * w + x] as f64;
            let mut b = nb - 1;
            for (i, edge) in edges.iter().enumerate() {
                if g < *edge {
                    b = i;
                    break;
                }
            }
            errs[b].push(e);
            sigs[b].push(s);
            if e <= s {
                within[b] += 1;
            }
        }
    }
    (0..nb)
        .map(|b| {
            let lo = if b == 0 { 0.0 } else { edges[b - 1] };
            let hi = if b >= edges.len() {
                f64::INFINITY
            } else {
                edges[b]
            };
            let n = errs[b].len();
            let e50 = quantile(&mut errs[b], 0.5);
            let e90 = quantile(&mut errs[b], 0.9);
            let s50 = quantile(&mut sigs[b], 0.5);
            CalibBin {
                lo,
                hi,
                n,
                err_p50: e50,
                err_p90: e90,
                sigma_p50: s50,
                ratio_sigma_over_error: if e50 > 0.0 { s50 / e50 } else { f64::NAN },
                within_one_sigma: if n > 0 {
                    within[b] as f64 / n as f64
                } else {
                    f64::NAN
                },
            }
        })
        .collect()
}

/// Registered sigma correction (DL). Multiplier on the observation sigma as a function of the local
/// flow gradient magnitude only, so it is measurable at inference and carries no truth.
///
/// Form: `m(G) = m_min + (m_max - m_min) * G^p / (G50^p + G^p)`, a two-parameter sigmoid in log G
/// with the asymptotes also fitted. Registered on dev seed 11, pooled over H1-A, H1-B1, H1-D2 and
/// Test R, weighted by bin count, against the measured median residual per gradient bin. The
/// weighted RMS of the fit is 0.103 in units of the multiplier.
pub const SIGMA_CORR_P: f64 = 1.32;
pub const SIGMA_CORR_G50: f64 = 0.860;
pub const SIGMA_CORR_MIN: f64 = 0.1009;
pub const SIGMA_CORR_MAX: f64 = 3.7335;

pub fn sigma_multiplier(gradient: f64) -> f64 {
    let g = gradient.max(0.0);
    let a = g.powf(SIGMA_CORR_P);
    let b = SIGMA_CORR_G50.powf(SIGMA_CORR_P);
    SIGMA_CORR_MIN + (SIGMA_CORR_MAX - SIGMA_CORR_MIN) * a / (b + a)
}

/// Render, estimate, and produce both calibration tables for one scenario.
pub fn run(
    scenario: Scenario,
    seed: u64,
    cfg: &H1Config,
    grad_edges: &[f64],
    dist_edges: &[f64],
    corrected: bool,
) -> (Vec<CalibBin>, Vec<CalibBin>) {
    let scene = scenarios::render(scenario, seed, cfg);
    let est =
        super::super::flow_observations::estimate_flow(&scene.frames[0], &scene.frames[1], cfg);
    let truth = &scene.truth[0].true_flow;
    let g = gradient_magnitude(&est);
    let d = boundary_distance(&scene.truth[0].object_id, cfg.width, cfg.height);
    let sigma_fn = |x: usize, y: usize| -> f64 {
        let i = y * est.width + x;
        let base = est.sigma.get(i).copied().unwrap_or(0.5) as f64;
        if corrected {
            base * sigma_multiplier(g[i] as f64)
        } else {
            base
        }
    };
    let by_grad = calibration_by(&est, truth, &g, grad_edges, &sigma_fn);
    let by_dist = calibration_by(&est, truth, &d, dist_edges, &sigma_fn);
    (by_grad, by_dist)
}
