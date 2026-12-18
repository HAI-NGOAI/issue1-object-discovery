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
    flow.sigma_at(
        x,
        y,
        (cfg.sigma0_px * cfg.sigma0_px + cfg.kappa * fb2).sqrt(),
    )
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
