//! Q3 diagnostic: is the estimated flow uncertainty calibrated inside a body?
//!
//! Uses the renderer's true flow, so it is evaluator-side only. Nothing here is used by the
//! inference path.

use super::flow_observations::estimate_flow;
use super::scenarios;
use super::types::{FlowField, H1Config};

#[derive(Debug, Clone, serde::Serialize)]
pub struct RegionStats {
    pub region: String,
    pub points: usize,
    pub median_r: f64,
    pub iqr_r: [f64; 2],
    pub residual_var: f64,
    pub sigma2_mean: f64,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct FlowDiagnostic {
    pub scenario: String,
    pub seed: u64,
    pub regions: Vec<RegionStats>,
    pub autocorrelation: Vec<f64>,
    pub n_x: f64,
    pub ratio_of_ratios_residual: f64,
    pub ratio_of_ratios_sigma2: f64,
    pub sigma_from_object_residual: f64,
    pub median_r_with_object_sigma: f64,
    pub note: String,
}

fn median(v: &mut Vec<f64>) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        0.5 * (v[n / 2 - 1] + v[n / 2])
    }
}

fn quantile(v: &[f64], q: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let idx = ((v.len() as f64 - 1.0) * q).round() as usize;
    v[idx.min(v.len() - 1)]
}

/// Reported uncertainty at a pixel, recovered from the estimator's confidence exactly as the
/// observation model does it.
fn sigma_at(flow: &FlowField, x: usize, y: usize, cfg: &H1Config) -> f64 {
    let conf = (flow.confidence_at(x, y) as f64).clamp(1e-9, 1.0);
    let fb2 = (-conf.ln() * 2.0 * cfg.sigma_fb_px * cfg.sigma_fb_px).max(0.0);
    // The quantity inference actually consumes: sigma0^2 + kappa * fb^2, built exactly as
    // flow_observations::from_flow builds Observation.variance. Not FlowField::sigma, which the
    // estimator does not read on the per-pixel path.
    (cfg.sigma0_px * cfg.sigma0_px + cfg.kappa * fb2).sqrt()
}

pub fn run(seed: u64, cfg: &H1Config) -> FlowDiagnostic {
    let scene = scenarios::render(scenarios::Scenario::H1A, seed, cfg);
    let est = estimate_flow(&scene.frames[0], &scene.frames[1], cfg);
    let truth = &scene.truth[0].true_flow;
    let obj = &scene.truth[0].object_id;
    let (w, h) = (cfg.width, cfg.height);

    let is_object = |x: usize, y: usize| obj[y * w + x] != 0;
    let is_boundary = |x: usize, y: usize| {
        if !is_object(x, y) {
            return false;
        }
        for dy in -2i64..=2 {
            for dx in -2i64..=2 {
                let nx = x as i64 + dx;
                let ny = y as i64 + dy;
                if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                    continue;
                }
                if !is_object(nx as usize, ny as usize) {
                    return true;
                }
            }
        }
        false
    };

    let mut buckets: Vec<(String, Vec<f64>, Vec<f64>, Vec<f64>)> = vec![
        ("object_interior".into(), Vec::new(), Vec::new(), Vec::new()),
        ("object_boundary".into(), Vec::new(), Vec::new(), Vec::new()),
        ("background".into(), Vec::new(), Vec::new(), Vec::new()),
    ];
    let mut resid = vec![0.0f64; w * h];
    let mut resid_valid = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let c = est.confidence_at(x, y) as f64;
            if c <= 0.0 {
                continue;
            }
            let [eu, ev] = est.at(x, y);
            let [tu, tv] = truth.at(x, y);
            let du = eu as f64 - tu as f64;
            let dv = ev as f64 - tv as f64;
            let mag = (du * du + dv * dv).sqrt();
            let sigma = sigma_at(&est, x, y, cfg);
            let r = if sigma > 1e-9 {
                mag / sigma
            } else {
                f64::INFINITY
            };
            resid[y * w + x] = mag;
            resid_valid[y * w + x] = true;
            let idx = if is_boundary(x, y) {
                1
            } else if is_object(x, y) {
                0
            } else {
                2
            };
            buckets[idx].1.push(r);
            buckets[idx].2.push(mag * mag);
            buckets[idx].3.push(sigma * sigma);
        }
    }

    let mut regions = Vec::new();
    for (name, mut rs, mags, sig2) in buckets {
        let mut sorted = rs.clone();
        let med = median(&mut sorted);
        let iqr = [quantile(&sorted, 0.25), quantile(&sorted, 0.75)];
        let rv = if mags.is_empty() {
            f64::NAN
        } else {
            mags.iter().sum::<f64>() / mags.len() as f64
        };
        let s2 = if sig2.is_empty() {
            f64::NAN
        } else {
            sig2.iter().sum::<f64>() / sig2.len() as f64
        };
        regions.push(RegionStats {
            region: name,
            points: rs.len(),
            median_r: med,
            iqr_r: iqr,
            residual_var: rv,
            sigma2_mean: s2,
        });
        rs.clear();
    }

    // Autocorrelation of the residual inside the object, offsets 1..8 px along x.
    let mut autocorr = Vec::new();
    let mut base_num = 0.0;
    let mut base_den = 0.0;
    let mut mean = 0.0;
    let mut count = 0.0;
    for y in 0..h {
        for x in 0..w {
            if resid_valid[y * w + x] && is_object(x, y) {
                mean += resid[y * w + x];
                count += 1.0;
            }
        }
    }
    if count > 0.0 {
        mean /= count;
    }
    for y in 0..h {
        for x in 0..w {
            if resid_valid[y * w + x] && is_object(x, y) {
                base_den += (resid[y * w + x] - mean).powi(2);
            }
        }
    }
    for off in 1..=8usize {
        let mut num = 0.0;
        for y in 0..h {
            for x in 0..(w.saturating_sub(off)) {
                if resid_valid[y * w + x]
                    && resid_valid[y * w + x + off]
                    && is_object(x, y)
                    && is_object(x + off, y)
                {
                    num += (resid[y * w + x] - mean) * (resid[y * w + x + off] - mean);
                }
            }
        }
        autocorr.push(if base_den > 1e-12 {
            num / base_den
        } else {
            0.0
        });
    }
    let mut base_num_unused = 0.0;
    base_num_unused += 0.0;
    let _ = base_num_unused;
    base_num += 0.0;
    // N_x: first offset where the autocorrelation falls below 1/e.
    let mut n_x = f64::NAN;
    for (i, a) in autocorr.iter().enumerate() {
        if *a < std::f64::consts::E.recip() {
            n_x = (i + 1) as f64;
            break;
        }
    }
    if n_x.is_nan() {
        n_x = 8.0;
    }

    let obj_rv = regions
        .iter()
        .find(|r| r.region == "object_interior")
        .map(|r| r.residual_var)
        .unwrap_or(f64::NAN);
    let bg_rv = regions
        .iter()
        .find(|r| r.region == "background")
        .map(|r| r.residual_var)
        .unwrap_or(f64::NAN);
    let obj_s2 = regions
        .iter()
        .find(|r| r.region == "object_interior")
        .map(|r| r.sigma2_mean)
        .unwrap_or(f64::NAN);
    let bg_s2 = regions
        .iter()
        .find(|r| r.region == "background")
        .map(|r| r.sigma2_mean)
        .unwrap_or(f64::NAN);
    let ratio_resid = if bg_rv > 0.0 {
        obj_rv / bg_rv
    } else {
        f64::NAN
    };
    let ratio_sigma2 = if bg_s2 > 0.0 {
        obj_s2 / bg_s2
    } else {
        f64::NAN
    };

    // What median r would be if sigma were the object's own residual standard deviation.
    let sigma_obj = obj_rv.sqrt();
    let mut r_obj_sigma: Vec<f64> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if resid_valid[y * w + x] && is_object(x, y) && !is_boundary(x, y) {
                r_obj_sigma.push(resid[y * w + x] / sigma_obj.max(1e-9));
            }
        }
    }
    let mut sorted = r_obj_sigma.clone();
    let med_obj_sigma = median(&mut sorted);

    FlowDiagnostic {
        scenario: "h1-a".to_string(),
        seed,
        regions,
        autocorrelation: autocorr,
        n_x,
        ratio_of_ratios_residual: ratio_resid,
        ratio_of_ratios_sigma2: ratio_sigma2,
        sigma_from_object_residual: sigma_obj,
        median_r_with_object_sigma: med_obj_sigma,
        note: "evaluator-side diagnostic; true flow from the renderer, never passed to inference"
            .to_string(),
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ModeSeparation {
    pub mode: u16,
    pub points: usize,
    pub mean_flow: [f64; 2],
    /// Standard deviation of the flow within this ground-truth mode, pixels.
    pub std_px: f64,
    /// Mean reported observation uncertainty within this mode, pixels.
    pub sigma_px: f64,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SeparationReport {
    pub scenario: String,
    pub seed: u64,
    pub modes: Vec<ModeSeparation>,
    /// Pairwise separation between ground-truth motion modes: (mode_a, mode_b, distance_px,
    /// distance_over_combined_sigma, distance_over_combined_std).
    pub pairs: Vec<(u16, u16, f64, f64, f64)>,
    /// Number of distinct motion modes chosen on the inference side by BIC over a Gaussian
    /// mixture on the flow vectors. No forced cluster count anywhere.
    pub inference_bic_modes: usize,
    pub inference_bic: Vec<f64>,
}

/// Separation between the ground-truth motion modes, evaluator side only.
///
/// The previous version forced exactly two clusters on the inference-side flow field, which splits
/// a one-motion scene into two halves of noise and produced a meaningless separation. This version
/// takes the modes from the evaluator's ground truth, reports each mode's mean flow, its own
/// standard deviation and its reported uncertainty, and gives every pair's separation against both
/// the uncertainty and the spread the data actually exhibits.
pub fn separation(scenario: scenarios::Scenario, seed: u64, cfg: &H1Config) -> SeparationReport {
    let scene = scenarios::render(scenario, seed, cfg);
    let est = estimate_flow(&scene.frames[0], &scene.frames[1], cfg);
    let truth = &scene.truth[0];
    let (w, h) = (cfg.width, cfg.height);

    let mut modes: std::collections::BTreeMap<u16, (Vec<f64>, Vec<f64>, Vec<f64>)> =
        std::collections::BTreeMap::new();
    for y in 0..h {
        for x in 0..w {
            let c = est.confidence_at(x, y) as f64;
            if c <= 0.0 {
                continue;
            }
            let [u, v] = est.at(x, y);
            if !u.is_finite() || !v.is_finite() {
                continue;
            }
            let m = truth.mode_id[y * w + x];
            let e = modes.entry(m).or_default();
            e.0.push(u as f64);
            e.1.push(v as f64);
            e.2.push(sigma_at(&est, x, y, cfg));
        }
    }
    let mut out_modes = Vec::new();
    for (m, (us, vs, ss)) in modes.iter() {
        let n = us.len();
        if n == 0 {
            continue;
        }
        let mu = us.iter().sum::<f64>() / n as f64;
        let mv = vs.iter().sum::<f64>() / n as f64;
        let var = us
            .iter()
            .zip(vs.iter())
            .map(|(u, v)| (u - mu).powi(2) + (v - mv).powi(2))
            .sum::<f64>()
            / n as f64;
        out_modes.push(ModeSeparation {
            mode: *m,
            points: n,
            mean_flow: [mu, mv],
            std_px: var.sqrt(),
            sigma_px: ss.iter().sum::<f64>() / n as f64,
        });
    }
    let mut pairs = Vec::new();
    for i in 0..out_modes.len() {
        for j in (i + 1)..out_modes.len() {
            let a = &out_modes[i];
            let b = &out_modes[j];
            let d = ((a.mean_flow[0] - b.mean_flow[0]).powi(2)
                + (a.mean_flow[1] - b.mean_flow[1]).powi(2))
            .sqrt();
            let comb_sigma = (a.sigma_px * a.sigma_px + b.sigma_px * b.sigma_px).sqrt();
            let comb_std = (a.std_px * a.std_px + b.std_px * b.std_px).sqrt();
            pairs.push((
                a.mode,
                b.mode,
                d,
                if comb_sigma > 0.0 {
                    d / comb_sigma
                } else {
                    f64::INFINITY
                },
                if comb_std > 0.0 {
                    d / comb_std
                } else {
                    f64::INFINITY
                },
            ));
        }
    }

    // Inference side: BIC over a 2-D Gaussian mixture on the flow vectors, k = 1..4. No forced
    // cluster count.
    let mut pts: Vec<[f64; 2]> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if est.confidence_at(x, y) <= 0.0 {
                continue;
            }
            let [u, v] = est.at(x, y);
            if u.is_finite() && v.is_finite() {
                pts.push([u as f64, v as f64]);
            }
        }
    }
    let mut bics = Vec::new();
    for k in 1..=4usize {
        bics.push(gmm_bic(&pts, k));
    }
    let best = bics
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i + 1)
        .unwrap_or(1);

    SeparationReport {
        scenario: format!("{scenario:?}").to_lowercase(),
        seed,
        modes: out_modes,
        pairs,
        inference_bic_modes: best,
        inference_bic: bics,
    }
}

/// BIC for a 2-D Gaussian mixture with `k` full-covariance components, fitted by a deterministic
/// 20-iteration EM from a farthest-first initialisation.
fn gmm_bic(points: &[[f64; 2]], k: usize) -> f64 {
    let n = points.len();
    if n == 0 || k == 0 {
        return f64::INFINITY;
    }
    let mut means: Vec<[f64; 2]> = Vec::new();
    let mut mean = [0.0, 0.0];
    for p in points {
        mean[0] += p[0];
        mean[1] += p[1];
    }
    mean[0] /= n as f64;
    mean[1] /= n as f64;
    let mut far = (0usize, -1.0f64);
    for (i, p) in points.iter().enumerate() {
        let d = (p[0] - mean[0]).powi(2) + (p[1] - mean[1]).powi(2);
        if d > far.1 {
            far = (i, d);
        }
    }
    means.push(points[far.0]);
    while means.len() < k {
        let mut far = (0usize, -1.0f64);
        for (i, p) in points.iter().enumerate() {
            let nearest = means
                .iter()
                .map(|m| (p[0] - m[0]).powi(2) + (p[1] - m[1]).powi(2))
                .fold(f64::INFINITY, f64::min);
            if nearest > far.1 {
                far = (i, nearest);
            }
        }
        means.push(points[far.0]);
    }
    let mut vars = vec![1.0f64; k];
    let mut weights = vec![1.0 / k as f64; k];
    let mut ll = 0.0;
    for _ in 0..20 {
        let mut resp = vec![vec![0.0f64; k]; n];
        for i in 0..n {
            let mut acc = vec![0.0f64; k];
            for j in 0..k {
                let d = (points[i][0] - means[j][0]).powi(2) + (points[i][1] - means[j][1]).powi(2);
                acc[j] = weights[j].ln() - (d / (2.0 * vars[j])) - vars[j].ln();
            }
            let max = acc.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let mut sum = 0.0;
            for j in 0..k {
                resp[i][j] = (acc[j] - max).exp();
                sum += resp[i][j];
            }
            if sum > 0.0 {
                for j in 0..k {
                    resp[i][j] /= sum;
                }
            }
            ll += max + sum.ln();
        }
        for j in 0..k {
            let mut wsum = 0.0;
            let mut m = [0.0, 0.0];
            for i in 0..n {
                wsum += resp[i][j];
                m[0] += resp[i][j] * points[i][0];
                m[1] += resp[i][j] * points[i][1];
            }
            if wsum > 1e-9 {
                weights[j] = wsum / n as f64;
                means[j] = [m[0] / wsum, m[1] / wsum];
                let mut v = 0.0;
                for i in 0..n {
                    v += resp[i][j]
                        * ((points[i][0] - means[j][0]).powi(2)
                            + (points[i][1] - means[j][1]).powi(2));
                }
                vars[j] = (v / wsum / 2.0).max(1e-4);
            }
        }
    }
    let params = (k as f64) * 5.0 - 1.0;
    -2.0 * ll + params * (n as f64).ln()
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct MotionCheck {
    pub scenario: String,
    pub seed: u64,
    /// Centroid of the body mask in frame 0 and frame 1, and their difference.
    pub mask_centroid_0: [f64; 2],
    pub mask_centroid_1: [f64; 2],
    pub mask_displacement: [f64; 2],
    /// The velocity the renderer declares in its own ground truth.
    pub declared_velocity: [f64; 2],
    /// Tracker on a synthetic pure translation of frame 0 by the declared velocity.
    pub synthetic_recovered: [f64; 2],
    /// Tracker on the real frame pair, inside the body mask.
    pub real_mean_flow: [f64; 2],
    pub real_median_flow: [f64; 2],
    pub body_pixels: usize,
    pub body_pixels_with_confidence: usize,
    /// Background flow, which must be near zero with a small spread: the background is static in
    /// every scenario, so anything else is the estimator reading noise off untextured content.
    pub background_mean_flow: [f64; 2],
    pub background_std_px: f64,
    pub background_pixels: usize,
}

/// Renderer honesty and tracker sanity, measured without any layer code.
pub fn motion_check(scenario: scenarios::Scenario, seed: u64, cfg: &H1Config) -> MotionCheck {
    let scene = scenarios::render(scenario, seed, cfg);
    let (w, h) = (cfg.width, cfg.height);
    let t0 = &scene.truth[0];
    let t1 = &scene.truth[1];

    let centroid = |obj: &[u16]| -> [f64; 2] {
        let mut sx = 0.0;
        let mut sy = 0.0;
        let mut n = 0.0;
        for y in 0..h {
            for x in 0..w {
                if obj[y * w + x] != 0 {
                    sx += x as f64 + 0.5;
                    sy += y as f64 + 0.5;
                    n += 1.0;
                }
            }
        }
        if n > 0.0 {
            [sx / n, sy / n]
        } else {
            [f64::NAN, f64::NAN]
        }
    };
    let c0 = centroid(&t0.object_id);
    let c1 = centroid(&t1.object_id);
    let declared = {
        let mut best = [0.0, 0.0];
        let mut found = false;
        for y in 0..h {
            for x in 0..w {
                if t0.object_id[y * w + x] != 0 {
                    let [u, v] = t0.true_flow.at(x, y);
                    best = [u as f64, v as f64];
                    found = true;
                    break;
                }
            }
            if found {
                break;
            }
        }
        best
    };

    // Synthetic pure translation of frame 0 by the declared velocity, bilinear.
    let mut shifted = scene.frames[0].clone();
    // Read from a copy: shifting in place would read already-written pixels.
    let src_rgb = scene.frames[0].rgb.clone();
    for y in 0..h {
        for x in 0..w {
            let sx = x as f64 - declared[0];
            let sy = y as f64 - declared[1];
            let x0 = sx.floor() as i64;
            let y0 = sy.floor() as i64;
            let fx = sx - x0 as f64;
            let fy = sy - y0 as f64;
            for k in 0..3 {
                let mut acc = 0.0;
                for (dx, dy, wgt) in [
                    (0i64, 0i64, (1.0 - fx) * (1.0 - fy)),
                    (1, 0, fx * (1.0 - fy)),
                    (0, 1, (1.0 - fx) * fy),
                    (1, 1, fx * fy),
                ] {
                    let nx = (x0 + dx).clamp(0, w as i64 - 1) as usize;
                    let ny = (y0 + dy).clamp(0, h as i64 - 1) as usize;
                    acc += wgt * src_rgb[(ny * w + nx) * 3 + k] as f64;
                }
                shifted.rgb[(y * w + x) * 3 + k] = acc.clamp(0.0, 255.0) as u8;
            }
        }
    }
    let syn = estimate_flow(&scene.frames[0], &shifted, cfg);

    let real = estimate_flow(&scene.frames[0], &scene.frames[1], cfg);
    let mut body_pixels = 0usize;
    let mut with_conf = 0usize;
    let mut flows: Vec<[f64; 2]> = Vec::new();
    let mut syn_flows: Vec<[f64; 2]> = Vec::new();
    let mut bg_flows: Vec<[f64; 2]> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if t0.object_id[y * w + x] == 0 {
                if real.confidence_at(x, y) > 0.0 {
                    let [u, v] = real.at(x, y);
                    if u.is_finite() && v.is_finite() {
                        bg_flows.push([u as f64, v as f64]);
                    }
                }
                continue;
            }
            body_pixels += 1;
            let c = real.confidence_at(x, y);
            if c > 0.0 {
                with_conf += 1;
                let [u, v] = real.at(x, y);
                flows.push([u as f64, v as f64]);
            }
            if syn.confidence_at(x, y) > 0.0 {
                let [u, v] = syn.at(x, y);
                syn_flows.push([u as f64, v as f64]);
            }
        }
    }
    let mean = |f: &[[f64; 2]]| -> [f64; 2] {
        if f.is_empty() {
            return [f64::NAN, f64::NAN];
        }
        let n = f.len() as f64;
        [
            f.iter().map(|a| a[0]).sum::<f64>() / n,
            f.iter().map(|a| a[1]).sum::<f64>() / n,
        ]
    };
    let median = |f: &[[f64; 2]]| -> [f64; 2] {
        if f.is_empty() {
            return [f64::NAN, f64::NAN];
        }
        let mut us: Vec<f64> = f.iter().map(|a| a[0]).collect();
        let mut vs: Vec<f64> = f.iter().map(|a| a[1]).collect();
        us.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        vs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        [us[us.len() / 2], vs[vs.len() / 2]]
    };

    let bg_mean = mean(&bg_flows);
    let bg_std = if bg_flows.len() < 2 {
        f64::NAN
    } else {
        let n = bg_flows.len() as f64;
        (bg_flows
            .iter()
            .map(|f| (f[0] - bg_mean[0]).powi(2) + (f[1] - bg_mean[1]).powi(2))
            .sum::<f64>()
            / n)
            .sqrt()
    };

    MotionCheck {
        scenario: format!("{scenario:?}").to_lowercase(),
        seed,
        mask_centroid_0: c0,
        mask_centroid_1: c1,
        mask_displacement: [c1[0] - c0[0], c1[1] - c0[1]],
        declared_velocity: declared,
        synthetic_recovered: mean(&syn_flows),
        real_mean_flow: mean(&flows),
        real_median_flow: median(&flows),
        body_pixels,
        body_pixels_with_confidence: with_conf,
        background_mean_flow: bg_mean,
        background_std_px: bg_std,
        background_pixels: bg_flows.len(),
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct UncertaintyCalibration {
    pub scenario: String,
    pub seed: u64,
    pub points: usize,
    pub error_mean: f64,
    pub error_median: f64,
    pub error_std: f64,
    pub error_p90: f64,
    /// Mean of the uncertainty each observation actually carries in the estimated condition.
    pub sigma_mean: f64,
    pub sigma_median: f64,
    /// Reported sigma divided by the measured error.
    pub ratio_sigma_over_error: f64,
    /// Fraction of points whose error is within one reported sigma.
    pub within_one_sigma: f64,
    /// Error and sigma restricted to the body pixels, which is where the layer decision is made.
    pub body_error_median: f64,
    pub body_sigma_median: f64,
    pub body_ratio: f64,
}

/// D: calibrate the observation uncertainty against measured error, estimated condition.
pub fn uncertainty_calibration(
    scenario: scenarios::Scenario,
    seed: u64,
    cfg: &H1Config,
) -> UncertaintyCalibration {
    let scene = scenarios::render(scenario, seed, cfg);
    let est = estimate_flow(&scene.frames[0], &scene.frames[1], cfg);
    let truth = &scene.truth[0];
    let (w, h) = (cfg.width, cfg.height);
    let mut errs: Vec<f64> = Vec::new();
    let mut sigs: Vec<f64> = Vec::new();
    let mut body_errs: Vec<f64> = Vec::new();
    let mut body_sigs: Vec<f64> = Vec::new();
    let mut within = 0.0;
    for y in 0..h {
        for x in 0..w {
            let c = est.confidence_at(x, y) as f64;
            if c <= 0.0 {
                continue;
            }
            let [u, v] = est.at(x, y);
            let [tu, tv] = truth.true_flow.at(x, y);
            if !u.is_finite() || !v.is_finite() || !tu.is_finite() || !tv.is_finite() {
                continue;
            }
            let e = ((u as f64 - tu as f64).powi(2) + (v as f64 - tv as f64).powi(2)).sqrt();
            let s = sigma_at(&est, x, y, cfg);
            errs.push(e);
            sigs.push(s);
            if e <= s {
                within += 1.0;
            }
            if truth.object_id[y * w + x] != 0 {
                body_errs.push(e);
                body_sigs.push(s);
            }
        }
    }
    let stat = |v: &mut Vec<f64>, q: f64| -> f64 {
        if v.is_empty() {
            return f64::NAN;
        }
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let i = ((v.len() as f64 - 1.0) * q).round() as usize;
        v[i.min(v.len() - 1)]
    };
    let n = errs.len().max(1) as f64;
    let mean = errs.iter().sum::<f64>() / n;
    let var = errs.iter().map(|e| (e - mean).powi(2)).sum::<f64>() / n;
    let sigma_mean = sigs.iter().sum::<f64>() / n;
    let mut e_med = errs.clone();
    let mut s_med = sigs.clone();
    let mut be = body_errs.clone();
    let mut bs = body_sigs.clone();
    UncertaintyCalibration {
        scenario: format!("{scenario:?}").to_lowercase(),
        seed,
        points: errs.len(),
        error_mean: mean,
        error_median: stat(&mut e_med, 0.5),
        error_std: var.sqrt(),
        error_p90: stat(&mut errs, 0.9),
        sigma_mean,
        sigma_median: stat(&mut s_med, 0.5),
        ratio_sigma_over_error: if mean > 0.0 {
            sigma_mean / mean
        } else {
            f64::NAN
        },
        within_one_sigma: within / n,
        body_error_median: stat(&mut be, 0.5),
        body_sigma_median: stat(&mut bs, 0.5),
        body_ratio: {
            let bm = if body_errs.is_empty() {
                0.0
            } else {
                body_errs.iter().sum::<f64>() / body_errs.len() as f64
            };
            let sm = if body_sigs.is_empty() {
                0.0
            } else {
                body_sigs.iter().sum::<f64>() / body_sigs.len() as f64
            };
            if bm > 0.0 {
                sm / bm
            } else {
                f64::NAN
            }
        },
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SynthSweepRow {
    pub applied: [f64; 2],
    pub recovered_mean: [f64; 2],
    pub recovered_median: [f64; 2],
    pub points: usize,
    pub ratio: f64,
}

/// H: the tracker's magnitude dependence, on synthetic ground truth only.
///
/// Frame 0 is translated by exactly the applied displacement with bilinear interpolation and the
/// tracker is run on the pair. No scene content, no ground-truth flow, no layer code.
pub fn synth_sweep(seed: u64, cfg: &H1Config) -> Vec<SynthSweepRow> {
    let scene = scenarios::render(scenarios::Scenario::H1A, seed, cfg);
    let (w, h) = (cfg.width, cfg.height);
    let src = scene.frames[0].rgb.clone();
    let mut rows = Vec::new();
    let magnitudes = [1.6f64, 2.5, 4.0, 6.0];
    let directions = [[1.0f64, 0.0], [0.0, 1.0], [0.7071, 0.7071]];
    for m in magnitudes {
        for d in directions {
            let applied = [m * d[0], m * d[1]];
            let mut shifted = scene.frames[0].clone();
            for y in 0..h {
                for x in 0..w {
                    let sx = x as f64 - applied[0];
                    let sy = y as f64 - applied[1];
                    let x0 = sx.floor() as i64;
                    let y0 = sy.floor() as i64;
                    let fx = sx - x0 as f64;
                    let fy = sy - y0 as f64;
                    for k in 0..3 {
                        let mut acc = 0.0;
                        for (dx, dy, wgt) in [
                            (0i64, 0i64, (1.0 - fx) * (1.0 - fy)),
                            (1, 0, fx * (1.0 - fy)),
                            (0, 1, (1.0 - fx) * fy),
                            (1, 1, fx * fy),
                        ] {
                            let nx = (x0 + dx).clamp(0, w as i64 - 1) as usize;
                            let ny = (y0 + dy).clamp(0, h as i64 - 1) as usize;
                            acc += wgt * src[(ny * w + nx) * 3 + k] as f64;
                        }
                        shifted.rgb[(y * w + x) * 3 + k] = acc.clamp(0.0, 255.0) as u8;
                    }
                }
            }
            let est = estimate_flow(&scene.frames[0], &shifted, cfg);
            let mut flows: Vec<[f64; 2]> = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    if est.confidence_at(x, y) > 0.0 {
                        let [u, v] = est.at(x, y);
                        if u.is_finite() && v.is_finite() {
                            flows.push([u as f64, v as f64]);
                        }
                    }
                }
            }
            let n = flows.len().max(1) as f64;
            let mean = [
                flows.iter().map(|f| f[0]).sum::<f64>() / n,
                flows.iter().map(|f| f[1]).sum::<f64>() / n,
            ];
            let mut us: Vec<f64> = flows.iter().map(|f| f[0]).collect();
            let mut vs: Vec<f64> = flows.iter().map(|f| f[1]).collect();
            us.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            vs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let median = [
                *us.get(us.len() / 2).unwrap_or(&0.0),
                *vs.get(vs.len() / 2).unwrap_or(&0.0),
            ];
            let applied_mag = (applied[0].powi(2) + applied[1].powi(2)).sqrt();
            let rec_mag = (mean[0].powi(2) + mean[1].powi(2)).sqrt();
            rows.push(SynthSweepRow {
                applied,
                recovered_mean: mean,
                recovered_median: median,
                points: flows.len(),
                ratio: if applied_mag > 0.0 {
                    rec_mag / applied_mag
                } else {
                    f64::NAN
                },
            });
        }
    }
    rows
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ObsStats {
    pub scenario: String,
    pub condition: String,
    pub observations: usize,
    pub valid: usize,
    pub zero_weight: usize,
    pub variance_mean: f64,
    pub variance_median: f64,
    pub variance_min: f64,
    pub variance_max: f64,
    pub weight_mean: f64,
    pub weight_median: f64,
    pub weight_min: f64,
    pub weight_max: f64,
    pub boundary_pixels: usize,
    /// Mean |flow step| between a boundary pixel and its neighbour across the boundary.
    pub boundary_step_px: f64,
    /// Fraction of boundary pixels whose flow is within 1 px of the truth.
    pub boundary_within_1px: f64,
}

/// AG/AI: the observation model each condition hands inference, and how the flow field behaves at
/// the body boundary in each condition. Ground truth is read only by the evaluator.
pub fn obs_stats(
    scenario: scenarios::Scenario,
    seed: u64,
    cfg: &H1Config,
    condition: &str,
) -> ObsStats {
    use super::flow_observations::{estimate_flow, from_flow};
    let scene = scenarios::render(scenario, seed, cfg);
    let (w, h) = (cfg.width, cfg.height);
    let i = scene.frames.len().saturating_sub(2);
    let est = estimate_flow(&scene.frames[i], &scene.frames[i + 1], cfg);
    let flow = if condition == "oracle" {
        let mut f = scene.truth[i].true_flow.clone();
        f.confidence = est.confidence.clone();
        f
    } else {
        est.clone()
    };
    let obs = from_flow(&scene.frames[i], &flow, 2, cfg);
    let mut vars: Vec<f64> = obs.iter().map(|o| o.variance).collect();
    let mut wts: Vec<f64> = obs.iter().map(|o| o.weight).collect();
    vars.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    wts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med = |v: &[f64]| -> f64 {
        if v.is_empty() {
            f64::NAN
        } else {
            v[v.len() / 2]
        }
    };
    let mean = |v: &[f64]| -> f64 {
        if v.is_empty() {
            f64::NAN
        } else {
            v.iter().sum::<f64>() / v.len() as f64
        }
    };

    // Boundary: pixels whose 4-neighbourhood crosses an object boundary.
    let truth = &scene.truth[i];
    let mut boundary = 0usize;
    let mut step_sum = 0.0;
    let mut within = 0usize;
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let id = truth.object_id[y * w + x];
            let mut is_boundary = false;
            for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                let nx = (x as i32 + dx) as usize;
                let ny = (y as i32 + dy) as usize;
                if truth.object_id[ny * w + nx] != id {
                    is_boundary = true;
                    let [u0, v0] = flow.at(x, y);
                    let [u1, v1] = flow.at(nx, ny);
                    step_sum += (((u0 - u1).powi(2)) + ((v0 - v1).powi(2))).sqrt() as f64;
                }
            }
            if is_boundary {
                boundary += 1;
                let [u, v] = flow.at(x, y);
                let [tu, tv] = truth.true_flow.at(x, y);
                if (((u - tu).powi(2)) + ((v - tv).powi(2))).sqrt() as f64 <= 1.0 {
                    within += 1;
                }
            }
        }
    }

    ObsStats {
        scenario: format!("{scenario:?}").to_lowercase(),
        condition: condition.to_string(),
        observations: obs.len(),
        valid: obs.iter().filter(|o| o.visible).count(),
        zero_weight: obs.iter().filter(|o| o.weight <= 0.0).count(),
        variance_mean: mean(&vars),
        variance_median: med(&vars),
        variance_min: vars.first().copied().unwrap_or(f64::NAN),
        variance_max: vars.last().copied().unwrap_or(f64::NAN),
        weight_mean: mean(&wts),
        weight_median: med(&wts),
        weight_min: wts.first().copied().unwrap_or(f64::NAN),
        weight_max: wts.last().copied().unwrap_or(f64::NAN),
        boundary_pixels: boundary,
        boundary_step_px: if boundary > 0 {
            step_sum / boundary as f64
        } else {
            f64::NAN
        },
        boundary_within_1px: if boundary > 0 {
            within as f64 / boundary as f64
        } else {
            f64::NAN
        },
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct OwlCheck {
    pub scenario: String,
    pub condition: String,
    /// Looming, the divergence of the flow field.
    pub body_looming_mean_abs: f64,
    pub body_looming_max_abs: f64,
    /// Perceived rotation, the curl of the flow field.
    pub body_omega_mean_abs: f64,
    pub body_omega_max_abs: f64,
    /// Fraction of body pixels with L^2 + omega^2 above 1e-6.
    pub body_fraction_nonzero: f64,
    pub body_pixels: usize,
    pub background_looming_mean_abs: f64,
    pub background_omega_mean_abs: f64,
    /// Body pixels at least 2 px from any object boundary, where a spatial derivative does not
    /// straddle the silhouette.
    pub interior_pixels: usize,
    pub interior_fraction_nonzero: f64,
    pub interior_looming_max_abs: f64,
    pub interior_omega_max_abs: f64,
}

/// CR: does the flow field inside the bodies carry any looming or rotation at all?
///
/// Looming `L` is the divergence of the flow field and perceived rotation `omega` is its curl,
/// both by central differences on the dense field (stencil: +-1 px in x and y, one-sided at the
/// frame border). If a body translates rigidly with no scale change and no rotation, both are zero
/// everywhere inside it and OWL's `t_hat` is 0/0 there.
pub fn owl_check(
    scenario: scenarios::Scenario,
    seed: u64,
    cfg: &H1Config,
    condition: &str,
) -> OwlCheck {
    use super::flow_observations::estimate_flow;
    let scene = scenarios::render(scenario, seed, cfg);
    let (w, h) = (cfg.width, cfg.height);
    let i = scene.frames.len().saturating_sub(2);
    let flow = if condition == "oracle" {
        scene.truth[i].true_flow.clone()
    } else {
        estimate_flow(&scene.frames[i], &scene.frames[i + 1], cfg)
    };
    let obj = &scene.truth[i].object_id;
    let mut body = (0usize, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0usize);
    let mut bg = (0usize, 0.0f64, 0.0f64);
    let mut interior = (0usize, 0usize, 0.0f64, 0.0f64);
    for y in 0..h {
        for x in 0..w {
            let xm = if x > 0 { x - 1 } else { x };
            let xp = if x + 1 < w { x + 1 } else { x };
            let ym = if y > 0 { y - 1 } else { y };
            let yp = if y + 1 < h { y + 1 } else { y };
            let [u_xm, v_xm] = flow.at(xm, y);
            let [u_xp, v_xp] = flow.at(xp, y);
            let [u_ym, v_ym] = flow.at(x, ym);
            let [u_yp, v_yp] = flow.at(x, yp);
            let dx = (xp - xm).max(1) as f32;
            let dy = (yp - ym).max(1) as f32;
            let du_dx = (u_xp - u_xm) / dx;
            let dv_dx = (v_xp - v_xm) / dx;
            let du_dy = (u_yp - u_ym) / dy;
            let dv_dy = (v_yp - v_ym) / dy;
            let looming = (du_dx + dv_dy) as f64;
            let omega = (0.5 * (dv_dx - du_dy)) as f64;
            if obj[y * w + x] != 0 {
                // Interior: the whole 5x5 neighbourhood is the same object, so the derivative
                // does not cross the silhouette.
                let mut deep = true;
                for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                            deep = false;
                            continue;
                        }
                        if obj[ny as usize * w + nx as usize] != obj[y * w + x] {
                            deep = false;
                        }
                    }
                }
                if deep {
                    interior.0 += 1;
                    if looming * looming + omega * omega > 1e-6 {
                        interior.1 += 1;
                    }
                    interior.2 = interior.2.max(looming.abs());
                    interior.3 = interior.3.max(omega.abs());
                }
                body.0 += 1;
                body.1 += looming.abs();
                body.2 = body.2.max(looming.abs());
                body.3 += omega.abs();
                body.4 = body.4.max(omega.abs());
                if looming * looming + omega * omega > 1e-6 {
                    body.5 += 1;
                }
            } else {
                bg.0 += 1;
                bg.1 += looming.abs();
                bg.2 += omega.abs();
            }
        }
    }
    OwlCheck {
        scenario: format!("{scenario:?}").to_lowercase(),
        condition: condition.to_string(),
        body_looming_mean_abs: if body.0 > 0 {
            body.1 / body.0 as f64
        } else {
            f64::NAN
        },
        body_looming_max_abs: body.2,
        body_omega_mean_abs: if body.0 > 0 {
            body.3 / body.0 as f64
        } else {
            f64::NAN
        },
        body_omega_max_abs: body.4,
        body_fraction_nonzero: if body.0 > 0 {
            body.5 as f64 / body.0 as f64
        } else {
            f64::NAN
        },
        body_pixels: body.0,
        background_looming_mean_abs: if bg.0 > 0 {
            bg.1 / bg.0 as f64
        } else {
            f64::NAN
        },
        background_omega_mean_abs: if bg.0 > 0 {
            bg.2 / bg.0 as f64
        } else {
            f64::NAN
        },
        interior_pixels: interior.0,
        interior_fraction_nonzero: if interior.0 > 0 {
            interior.1 as f64 / interior.0 as f64
        } else {
            f64::NAN
        },
        interior_looming_max_abs: interior.2,
        interior_omega_max_abs: interior.3,
    }
}
