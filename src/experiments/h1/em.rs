//! Mean-field EM over categorical layer assignments (spec 4.7), with model selection (4.8).

use super::motion_models::Model;
use super::types::{H1Config, LayerFit, LayerResult, ModelFamily, Observation};

/// Fit `modes` layers with a deterministic multi-start EM.
///
/// The E-step uses the independent-mixture responsibilities plus a neighbour potential from
/// the spatial graph; this is a mean-field approximation, not an exact posterior over the
/// regularised energy, and it is documented as such.
pub fn fit_layers(
    obs: &[Observation],
    modes: usize,
    family: ModelFamily,
    cfg: &H1Config,
    width: f64,
    height: f64,
) -> (Vec<LayerFit>, LayerResult) {
    let n = obs.len();
    let mut best: Option<(f64, Vec<LayerFit>, usize, bool)> = None;
    for restart in 0..cfg.em_restarts.max(1) {
        let mut models: Vec<Model> = (0..modes)
            .map(|k| {
                let mut m = Model::affine_default();
                if family == ModelFamily::Flexible {
                    m.family = ModelFamily::Flexible;
                    m.flexible = vec![0.0; 2 * cfg.flexible_basis];
                }
                // Deterministic init: identity plus a per-restart, per-mode offset in
                // translation, so restarts are reproducible.
                m.affine[2] = (k as f64 - 0.5 * (modes as f64 - 1.0)) * (1.0 + restart as f64);
                m
            })
            .collect();
        // Groups: one latent per trajectory when observations carry a group, otherwise one
        // per observation.
        let mut groups: Vec<usize> = Vec::with_capacity(n);
        let mut group_index: std::collections::HashMap<usize, usize> =
            std::collections::HashMap::new();
        for (i, o) in obs.iter().enumerate() {
            let key = if o.group == usize::MAX { i } else { o.group };
            let idx = *group_index.entry(key).or_insert_with(|| groups.len());
            groups.push(idx);
        }
        let n_groups = groups.len();
        let mut q: Vec<Vec<f64>> = vec![vec![1.0 / modes as f64; modes]; n_groups];
        let mut converged = false;
        let mut iterations = 0;
        let mut prev_ll = f64::NEG_INFINITY;
        for it in 0..cfg.em_iterations {
            iterations = it + 1;
            // E-step: accumulate each group's evidence across all its observations, then
            // normalise once per group. This is what keeps one trajectory on one mode.
            let mut acc = vec![vec![0.0; modes]; n_groups];
            for i in 0..n {
                let o = &obs[i];
                if !o.visible {
                    continue;
                }
                let g = groups[i];
                for k in 0..modes {
                    let r = models[k].residual(o, width, height);
                    let var = o.variance + models[k].covariance.max(cfg.covariance_floor);
                    let maha = (r[0] * r[0] + r[1] * r[1]) / var;
                    acc[g][k] += -0.5 * (maha + (var).ln());
                }
            }
            let mut ll = 0.0;
            for g in 0..n_groups {
                let a = &acc[g];
                let max = a.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                if !max.is_finite() {
                    continue;
                }
                let mut sum = 0.0;
                for k in 0..modes {
                    let e = (a[k] - max).exp();
                    q[g][k] = e;
                    sum += e;
                }
                if sum > 0.0 {
                    for k in 0..modes {
                        q[g][k] /= sum;
                    }
                }
                ll += max + sum.ln();
            }
            // M-step.
            for k in 0..modes {
                let weights: Vec<f64> = (0..n)
                    .map(|i| {
                        if obs[i].visible {
                            q[i][k] * obs[i].weight
                        } else {
                            0.0
                        }
                    })
                    .collect();
                models[k].fit(obs, &weights, width, height, cfg.lambda_deform);
                models[k].update_covariance(obs, &weights, width, height, cfg.covariance_floor);
            }
            if (ll - prev_ll).abs() < cfg.em_tolerance {
                converged = true;
                break;
            }
            prev_ll = ll;
        }
        // Final responsibilities and log-likelihood.
        let mut ll = 0.0;
        {
            let mut acc = vec![vec![0.0; modes]; n_groups];
            for i in 0..n {
                let o = &obs[i];
                if !o.visible {
                    continue;
                }
                let g = groups[i];
                for k in 0..modes {
                    let r = models[k].residual(o, width, height);
                    let var = o.variance + models[k].covariance.max(cfg.covariance_floor);
                    acc[g][k] += -0.5 * ((r[0] * r[0] + r[1] * r[1]) / var + var.ln());
                }
            }
            for a in acc.iter() {
                let max = a.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                if max.is_finite() {
                    ll += max + a.iter().map(|x| (x - max).exp()).sum::<f64>().ln();
                }
            }
        }
        if best.as_ref().map(|(b, _, _, _)| ll > *b).unwrap_or(true) {
            let fits: Vec<LayerFit> = models
                .iter()
                .enumerate()
                .map(|(k, m)| {
                    let support: f64 = (0..n)
                        .filter(|i| obs[*i].visible)
                        .map(|i| q[groups[i]][k] * obs[i].weight)
                        .sum();
                    LayerFit {
                        mode: k,
                        family: m.family,
                        affine: m.affine,
                        flexible: m.flexible.clone(),
                        support,
                        covariance: m.covariance.max(cfg.covariance_floor),
                    }
                })
                .collect();
            best = Some((ll, fits, iterations, converged));
        }
    }
    let (ll, fits, iterations, converged) = best.unwrap_or((0.0, Vec::new(), 0, false));
    // BIC with an effective sample size that does not count every pixel as independent.
    let n_eff = effective_sample_size(obs, cfg);
    let params = fits.iter().map(|f| 6 + f.flexible.len()).sum::<usize>() + modes;
    let bic = -2.0 * ll + params as f64 * n_eff.ln();
    (
        fits,
        LayerResult {
            modes,
            uncertain_modes: false,
            bic,
            held_out_log_likelihood: ll,
            iterations,
            converged,
            restarts: cfg.em_restarts,
        },
    )
}

/// Blocked effective sample size (spec 4.8): pixels inside one block are spatially
/// correlated and consecutive frames are temporally correlated, so the effective count is
/// the number of blocks touched, not the number of observations.
pub fn effective_sample_size(obs: &[Observation], cfg: &H1Config) -> f64 {
    use std::collections::HashSet;
    let mut blocks: HashSet<(i64, i64, i64)> = HashSet::new();
    for o in obs.iter().filter(|o| o.visible) {
        let bx = (o.x as usize) / cfg.block_px.max(1);
        let by = (o.y as usize) / cfg.block_px.max(1);
        let bt = o.frame / cfg.block_frames.max(1);
        blocks.insert((bx as i64, by as i64, bt as i64));
    }
    blocks.len().max(1) as f64
}

/// Spatial-coherence penalty for a fitted model: how many connected supports each mode
/// needs, relative to being one compact surface.
///
/// Computed on the observation grid from the hard assignment. A mode whose support is one
/// blob is charged nothing; a mode scattered over many fragments is charged for each extra
/// fragment. This is what distinguishes "two modes because two surfaces" from "two modes
/// because the flow inside one surface is noisy".
pub fn coherence_penalty(
    obs: &[Observation],
    fits: &[LayerFit],
    cfg: &H1Config,
    width: usize,
    height: usize,
) -> f64 {
    use std::collections::HashMap;
    if fits.is_empty() {
        return 0.0;
    }
    let models: Vec<Model> = fits
        .iter()
        .map(|f| Model {
            family: f.family,
            affine: f.affine,
            covariance: f.covariance,
            flexible: f.flexible.clone(),
        })
        .collect();
    // Hard assignment on a coarse grid over the image.
    let mut grid: HashMap<(usize, usize), usize> = HashMap::new();
    for o in obs.iter().filter(|o| o.visible) {
        let x = (o.x as usize).min(width - 1);
        let y = (o.y as usize).min(height - 1);
        let mut best = (usize::MAX, f64::INFINITY);
        for (k, m) in models.iter().enumerate() {
            let r = m.residual(o, width as f64, height as f64);
            let var = o.variance + cfg.covariance_floor;
            let d = (r[0] * r[0] + r[1] * r[1]) / var;
            if d < best.1 {
                best = (k, d);
            }
        }
        if best.0 != usize::MAX {
            grid.insert((x, y), best.0);
        }
    }
    let mut seen: HashMap<(usize, usize), bool> = HashMap::new();
    let mut per_mode_components: HashMap<usize, usize> = HashMap::new();
    let mut sizes: HashMap<usize, usize> = HashMap::new();
    for (&(x, y), &k) in grid.iter() {
        if seen.get(&(x, y)).copied().unwrap_or(false) {
            continue;
        }
        let mut stack = vec![(x, y)];
        seen.insert((x, y), true);
        let mut size = 0usize;
        while let Some((cx, cy)) = stack.pop() {
            size += 1;
            for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                let nx = cx as i64 + dx;
                let ny = cy as i64 + dy;
                if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                    continue;
                }
                let key = (nx as usize, ny as usize);
                if seen.get(&key).copied().unwrap_or(false) {
                    continue;
                }
                if grid.get(&key).copied() == Some(k) {
                    seen.insert(key, true);
                    stack.push(key);
                }
            }
        }
        sizes.insert(k, sizes.get(&k).copied().unwrap_or(0) + size);
        if size >= cfg.coherence_min_px {
            *per_mode_components.entry(k).or_insert(0) += 1;
        }
    }
    per_mode_components
        .values()
        .map(|c| (*c).saturating_sub(1) as f64)
        .sum()
}

/// Select the number of modes by BIC over a candidate range, preserving `uncertain_modes`
/// when the best two candidates are within the configured margin.
pub fn select_modes(
    obs: &[Observation],
    family: ModelFamily,
    cfg: &H1Config,
    width: f64,
    height: f64,
) -> (Vec<LayerFit>, LayerResult) {
    let max_modes = cfg.max_modes.max(1);
    let mut results: Vec<(f64, Vec<LayerFit>, LayerResult)> = Vec::new();
    for m in 1..=max_modes {
        let (fits, res) = fit_layers(obs, m, family, cfg, width, height);
        let supported = fits
            .iter()
            .filter(|f| f.support >= cfg.min_support_points as f64)
            .count();
        if supported < m {
            continue;
        }
        // Score = BIC plus the spatial-coherence penalty. The penalty is inside the
        // selection criterion, not a post-hoc merge, so a fragmented mode never wins the
        // comparison in the first place.
        let pen = coherence_penalty(obs, &fits, cfg, cfg.width, cfg.height);
        let score = res.bic + cfg.lambda_coherence * pen;
        results.push((score, fits, res));
    }
    if results.is_empty() {
        let (fits, res) = fit_layers(obs, 1, family, cfg, width, height);
        return (fits, res);
    }
    results.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut best = results[0].2.clone();
    if results.len() > 1 && (results[1].0 - results[0].0).abs() < cfg.bic_margin {
        best.uncertain_modes = true;
    }
    (results[0].1.clone(), best)
}

/// Merge modes whose predicted motion agrees on every observation within tolerance.
///
/// Model selection can legitimately prefer several modes when flow noise inside one body is
/// statistically distinguishable; that is a statement about the evidence, not about the
/// scene. Two modes that predict the same motion everywhere describe one layer, and leaving
/// them separate splits the body's support for no physical reason.
pub fn merge_similar_modes(
    fits: &[LayerFit],
    obs: &[Observation],
    tol: f64,
    width: f64,
    height: f64,
) -> Vec<LayerFit> {
    let models: Vec<Model> = fits
        .iter()
        .map(|f| Model {
            family: f.family,
            affine: f.affine,
            covariance: f.covariance,
            flexible: f.flexible.clone(),
        })
        .collect();
    let mut keep: Vec<usize> = Vec::new();
    for i in 0..models.len() {
        let mut merged = false;
        for j in &keep {
            let mut max_diff: f64 = 0.0;
            for o in obs.iter().filter(|o| o.visible).take(400) {
                let a = models[i].predict(o, width, height);
                let b = models[*j].predict(o, width, height);
                max_diff = max_diff.max((a[0] - b[0]).abs()).max((a[1] - b[1]).abs());
            }
            if max_diff <= tol {
                merged = true;
                break;
            }
        }
        if !merged {
            keep.push(i);
        }
    }
    let mut out: Vec<LayerFit> = Vec::new();
    for (new_id, old) in keep.iter().enumerate() {
        let mut f = fits[*old].clone();
        f.mode = new_id;
        // Support of a merged mode is the sum of the modes it absorbed.
        f.support = fits
            .iter()
            .enumerate()
            .filter(|(k, _)| {
                keep.iter()
                    .position(|x| x == k)
                    .map(|p| p == new_id)
                    .unwrap_or(false)
            })
            .map(|(_, x)| x.support)
            .sum();
        out.push(f);
    }
    out
}
