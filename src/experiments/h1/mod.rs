//! H1: probabilistic motion layers with long-term point trajectories.
//!
//! Isolated experiment (see `experiments/h1_motion_layers/H1_PROTOCOL.md`). The normal
//! pipeline, its defaults, the S1-S6 scenarios and every previous verdict are untouched:
//! nothing in this module is reachable from `pipeline::runner` or from the production CLI
//! commands.
//!
//! H1 does not implement physical-unit discovery. It reports motion models, spatial support
//! components and the uncertainty between them, and never a physical object identity.

pub mod baseline;
pub mod em;
pub mod flow_diagnostic;
pub mod flow_observations;
pub mod metrics;
pub mod motion_models;
pub mod outputs;
pub mod regions;
pub mod rig_check;
pub mod scenarios;
pub mod support_components;
pub mod trajectories;
pub mod types;
pub mod v2;

pub use types::*;

use anyhow::Result;
use serde_json::json;

/// Load the H1 configuration, validating it before any frame is processed.
pub fn load_config(path: &std::path::Path) -> Result<H1Config> {
    let text = std::fs::read_to_string(path)?;
    let mut cfg: H1Config = toml::from_str(&text)?;
    // A threshold of 0.0 in the config file means "not requested": Stage B is off unless a caller
    // passes a threshold explicitly (protocol amendment v6).
    if let Some(t) = cfg.stage_b_threshold {
        if t <= 0.0 {
            cfg.stage_b_threshold = None;
        }
    }
    validate(&cfg)?;
    Ok(cfg)
}

pub fn validate(cfg: &H1Config) -> Result<()> {
    if cfg.width == 0 || cfg.height == 0 || cfg.frames == 0 {
        anyhow::bail!("H1 config: width, height and frames must be positive");
    }
    if cfg.max_modes == 0 {
        anyhow::bail!("H1 config: max_modes must be at least 1");
    }
    if cfg.sigma0_px <= 0.0 {
        anyhow::bail!("H1 config: sigma0_px must be positive");
    }
    if cfg.block_px == 0 || cfg.block_frames == 0 {
        anyhow::bail!("H1 config: block sizes must be positive");
    }
    Ok(())
}

/// Run one scenario, one flow condition, one seed, and score it against the truth.
///
/// Inference receives frames and a flow field only; the truth is read by the evaluator in
/// this same function and never passed to any inference call.
pub fn run_one(
    scenario: scenarios::Scenario,
    flow_condition: &str,
    seed: u64,
    cfg: &H1Config,
    output: &std::path::Path,
) -> Result<serde_json::Value> {
    let t0 = std::time::Instant::now();
    let scene = scenarios::render(scenario, seed, cfg);
    let render_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let last = scene.frames.len().saturating_sub(1);
    // Flow per consecutive frame pair, in the requested condition.
    let flows: Vec<types::FlowField> = (0..scene.frames.len().saturating_sub(1))
        .map(|i| {
            let est = flow_observations::estimate_flow(&scene.frames[i], &scene.frames[i + 1], cfg);
            match flow_condition {
                "oracle" => {
                    // Controlled comparison (protocol amendment v4). The scenes set confidence
                    // to 1.0 on the truth field, which gives every oracle observation variance
                    // sigma0^2 and weight 1.0 while the estimated condition carries its measured
                    // confidence. That made the two conditions differ in the observation model as
                    // well as in the flow values. Using the estimated confidence with the truth
                    // flow values leaves the flow as the only difference.
                    let mut f = scene.truth[i].true_flow.clone();
                    f.confidence = est.confidence.clone();
                    f
                }
                _ => est,
            }
        })
        .collect();
    let flow = flows.last().cloned().unwrap_or(types::FlowField {
        sigma: Vec::new(),
        width: cfg.width,
        height: cfg.height,
        u: vec![0.0; cfg.width * cfg.height],
        v: vec![0.0; cfg.width * cfg.height],
        confidence: vec![0.0; cfg.width * cfg.height],
    });
    // Observations: per-pixel on the last frame, or one per long-term trajectory.
    let trajectories = if cfg.use_trajectories {
        trajectories::build(&scene.frames, &flows, cfg.trajectory_step, cfg)
    } else {
        Vec::new()
    };
    let mut obs = flow_observations::from_flow(&scene.frames[last], &flow, 2, cfg);
    if cfg.use_trajectories && !trajectories.is_empty() {
        // One label per trajectory, fitted on the trajectory's per-frame observations: the
        // motion evidence keeps its full contrast instead of being averaged, and identity
        // stays temporally consistent because the group shares one latent.
        // Per-frame fitting with one label per trajectory is the intended form, but the
        // pixel-to-observation mapping in `build_from_labels` indexes observations by
        // trajectory id, which is wrong once there is one observation per frame. That
        // version measured worse (108 covering components, precision 0.32) and is reverted
        // until the mapping is fixed; the mean-flow form is kept.
        obs = trajectories
            .iter()
            .enumerate()
            .map(|(k, t)| types::Observation {
                x: t.mean_position[0],
                y: t.mean_position[1],
                frame: last,
                flow: t.mean_flow,
                weight: t.mean_confidence,
                // Aggregate of the trajectory's per-frame observation variances, not
                // mean(1 - confidence) treated as a pixel error. Averaging variances keeps the
                // trajectory's own measurement noise in the same units as a single observation.
                variance: {
                    let vars: Vec<f64> = t
                        .observations
                        .iter()
                        .filter(|o| o.valid)
                        .map(|o| {
                            // The same observation variance the per-pixel path builds in
                            // flow_observations::from_flow: sigma0^2 + kappa * fb^2, with the
                            // forward-backward error recovered from the confidence. The
                            // diagnostic now measures this exact quantity.
                            let c = (o.weight as f64).clamp(1e-9, 1.0);
                            let fb2 = (-c.ln() * 2.0 * cfg.sigma_fb_px * cfg.sigma_fb_px).max(0.0);
                            cfg.sigma0_px * cfg.sigma0_px + cfg.kappa * fb2
                        })
                        .collect();
                    let base = if vars.is_empty() {
                        cfg.sigma0_px * cfg.sigma0_px
                    } else {
                        vars.iter().sum::<f64>() / vars.len() as f64
                    };
                    base
                },
                intensity: [0.0; 3],
                visible: t.mean_confidence > 0.0,
                group: k,
            })
            .collect();
    }

    let t1 = std::time::Instant::now();
    let wmap_for_em = if cfg.use_spatial && cfg.lambda_spatial > 0.0 {
        let (wm, _) = regions::boundary_strength(&scene.frames[last]);
        Some(wm)
    } else {
        None
    };
    let (fits, layer) = em::select_modes(
        &obs,
        types::ModelFamily::Affine,
        cfg,
        cfg.width as f64,
        cfg.height as f64,
        wmap_for_em.as_deref(),
    );
    let fits = em::merge_similar_modes(
        &fits,
        &obs,
        cfg.mode_merge_tolerance_px,
        cfg.width as f64,
        cfg.height as f64,
    );
    let mut layer = layer;
    // Distinct parameter vectors are printed on every run, so identical components can never
    // hide behind a mode count again.
    for f in &fits {
        println!(
            "h1 mode {}: affine=[{:.4},{:.4},{:.4},{:.4},{:.4},{:.4}] cov={:.4} support={:.1}",
            f.mode,
            f.affine[0],
            f.affine[1],
            f.affine[2],
            f.affine[3],
            f.affine[4],
            f.affine[5],
            f.covariance,
            f.support
        );
    }
    let mut distinct = 0usize;
    for i in 0..fits.len() {
        let mut dup = false;
        for j in 0..i {
            if (0..6).all(|c| (fits[i].affine[c] - fits[j].affine[c]).abs() < 1e-3) {
                dup = true;
                break;
            }
        }
        if !dup {
            distinct += 1;
        }
    }
    println!(
        "h1 distinct parameter vectors: {} of {}",
        distinct,
        fits.len()
    );
    let fits = if cfg.use_boundary_test {
        let (merged, stats) =
            em::boundary_test_merge(&fits, &obs, cfg, cfg.width as f64, cfg.height as f64);
        layer.boundary_statistics = stats;
        merged
    } else {
        fits
    };
    layer.modes = fits.len();
    let models: Vec<motion_models::Model> = fits
        .iter()
        .map(|f| motion_models::Model {
            family: f.family,
            affine: f.affine,
            covariance: f.covariance,
            support: f.support,
            flexible: f.flexible.clone(),
        })
        .collect();
    // CM (outside review): labels come from the per-pixel assignment, not from trajectory
    // ownership. Trajectories still feed the EM fit above - their evidence improves the modes -
    // but a seed cell no longer owns the pixels in it. The trajectory-consistency rule stays in
    // build_from_labels, unused on this path, because removing it is not part of this change.
    println!("h1 label source: build_components(per-pixel obs)");
    let (components, labels) = support_components::build_components(
        &flow,
        &models,
        cfg,
        cfg.width,
        cfg.height,
        wmap_for_em.as_deref(),
    );
    let fit_ms = t1.elapsed().as_secs_f64() * 1000.0;

    // Stage B (protocol amendment v6): regions bounded by image evidence, with the motion
    // assignment as a per-region prior. Off unless a threshold is given, so the motion-defined
    // components stay available for comparison.
    let mut stage_b_regions: Option<Vec<regions::RegionRecord>> = None;
    let (components, labels) = if cfg.stage_b_threshold.is_some() || cfg.stage_b_motion {
        let mut conf = vec![0f32; cfg.width * cfg.height];
        let mut mode_of = vec![-1i32; cfg.width * cfg.height];
        for l in &labels {
            let i = l.y * cfg.width + l.x;
            conf[i] = l.posterior_confidence;
            mode_of[i] = if l.motion_model_id == u32::MAX {
                -1
            } else {
                l.motion_model_id as i32
            };
        }
        let (wmap, _g_med) = regions::boundary_strength(&scene.frames[last]);
        let min_px = std::env::var("H1_STAGE_B_MINPX")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(cfg.min_component_px);
        let rlabel = if cfg.stage_b_motion {
            // v7: motion proposes the partition; an image edge is admitted as a boundary only
            // where the two sides already disagree in motion, at the registered 95% chi-square
            // separation in observation sigmas.
            regions::grow_motion_gated(
                &flow,
                &wmap,
                &mode_of,
                cfg.width,
                cfg.height,
                cfg.boundary_chi2.sqrt(),
                0.5,
                min_px,
            )
        } else {
            regions::grow(
                &wmap,
                cfg.width,
                cfg.height,
                cfg.stage_b_threshold.unwrap_or(0.5),
                min_px,
            )
        };
        let region_count = rlabel
            .iter()
            .copied()
            .max()
            .map(|m| m as usize + 1)
            .unwrap_or(0);
        let (recs, region_mode, amb) = regions::assign_modes(
            &rlabel,
            region_count,
            &mode_of,
            &conf,
            models.len(),
            cfg.ambiguity_margin,
        );
        stage_b_regions = Some(recs);
        regions::components_from_regions(
            &rlabel,
            &region_mode,
            &amb,
            &conf,
            cfg.width,
            cfg.height,
            cfg.min_component_px,
        )
    } else {
        (components, labels)
    };

    // P5: the three outputs, kept separate (spec 6). Motion modes, support components and the
    // evaluator-side physical-unit aggregation are reported side by side so that a mode count is
    // never read as a physical-object count.
    // AT: reconcile each support component against the truth, so a merge can be located rather
    // than counted. Evaluator-side only; inference never sees this.
    let mut component_truth: Vec<serde_json::Value> = Vec::new();
    for c in &components {
        let mut n = 0usize;
        let mut su = 0.0;
        let mut sv = 0.0;
        let mut cx = 0.0;
        let mut cy = 0.0;
        let mut object_ids: Vec<u16> = Vec::new();
        for l in &labels {
            if l.support_component_id != c.id {
                continue;
            }
            let i = l.y * cfg.width + l.x;
            let [tu, tv] = scene.truth[last].true_flow.at(l.x, l.y);
            su += tu as f64;
            sv += tv as f64;
            cx += l.x as f64 + 0.5;
            cy += l.y as f64 + 0.5;
            let oid = scene.truth[last].object_id[i];
            if !object_ids.contains(&oid) {
                object_ids.push(oid);
            }
            n += 1;
        }
        if n == 0 {
            continue;
        }
        let centroid = [cx / n as f64, cy / n as f64];
        let model = models
            .get(c.motion_model_id as usize)
            .map(|m| {
                let probe = types::Observation {
                    x: centroid[0],
                    y: centroid[1],
                    frame: last,
                    flow: [0.0, 0.0],
                    weight: 1.0,
                    variance: 1.0,
                    intensity: [0.0; 3],
                    visible: true,
                    group: usize::MAX,
                };
                m.predict(&probe, cfg.width as f64, cfg.height as f64)
            })
            .unwrap_or([f64::NAN, f64::NAN]);
        component_truth.push(serde_json::json!({
            "component": c.id,
            "mode": c.motion_model_id,
            "pixels": c.pixels,
            "label_pixels": n,
            "truth_flow_mean": [su / n as f64, sv / n as f64],
            "mode_flow_at_centroid": model,
            "centroid": centroid,
            "truth_objects": object_ids,
        }));
    }

    let reference_object_count = {
        let mut ids: Vec<u16> = scene.truth[last].object_id.clone();
        ids.sort_unstable();
        ids.dedup();
        ids.len()
    };
    let (out_modes, out_components, out_units) = outputs::build(
        &models,
        &components,
        &labels,
        cfg.width,
        cfg.height,
        reference_object_count,
    );
    // AY: unit-level assignment accuracy. Counts say how many units there are; this says whether
    // each unit is one surface and whether each surface is one unit, which is the physical claim.
    let unit_of_component = &out_units.unit_of_component;
    let unit_of = |comp: u32| -> u32 {
        unit_of_component
            .iter()
            .find(|(c, _)| *c == comp)
            .map(|(_, u)| *u)
            .unwrap_or(u32::MAX)
    };
    let mut unit_pixels: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    let mut unit_obj: std::collections::HashMap<(u32, u16), usize> =
        std::collections::HashMap::new();
    let mut obj_pixels: std::collections::HashMap<u16, usize> = std::collections::HashMap::new();
    let mut obj_unit: std::collections::HashMap<(u16, u32), usize> =
        std::collections::HashMap::new();
    for l in &labels {
        if l.support_component_id == u32::MAX {
            continue;
        }
        let u = unit_of(l.support_component_id);
        if u == u32::MAX {
            continue;
        }
        let oid = scene.truth[last].object_id[l.y * cfg.width + l.x];
        *unit_pixels.entry(u).or_insert(0) += 1;
        *unit_obj.entry((u, oid)).or_insert(0) += 1;
        *obj_pixels.entry(oid).or_insert(0) += 1;
        *obj_unit.entry((oid, u)).or_insert(0) += 1;
    }
    let mut unit_assignment: Vec<serde_json::Value> = Vec::new();
    for (u, total) in &unit_pixels {
        let (maj_obj, maj_n) = unit_obj
            .iter()
            .filter(|((uu, _), _)| uu == u)
            .map(|((_, o), n)| (*o, *n))
            .max_by_key(|(_, n)| *n)
            .unwrap_or((0, 0));
        unit_assignment.push(serde_json::json!({
            "unit": u,
            "pixels": total,
            "purity": if *total > 0 { maj_n as f64 / *total as f64 } else { 0.0 },
            "majority_truth_object": maj_obj,
            "truth_objects": unit_obj.iter().filter(|((uu,_),_)| uu==u).map(|((_,o),n)| (*o,*n)).collect::<std::collections::BTreeMap<u16,usize>>(),
        }));
    }
    let mut object_assignment: Vec<serde_json::Value> = Vec::new();
    for (o, total) in &obj_pixels {
        let (maj_unit, maj_n) = obj_unit
            .iter()
            .filter(|((oo, _), _)| oo == o)
            .map(|((_, u), n)| (*u, *n))
            .max_by_key(|(_, n)| *n)
            .unwrap_or((u32::MAX, 0));
        // Units holding at least 1% of the object's pixels, so single-pixel artefacts are not
        // reported as fragmentation.
        let units_1pct = obj_unit
            .iter()
            .filter(|((oo, _), n)| oo == o && **n as f64 >= 0.01 * *total as f64)
            .count();
        object_assignment.push(serde_json::json!({
            "truth_object": o,
            "pixels": total,
            "dominant_unit_share": if *total > 0 { maj_n as f64 / *total as f64 } else { 0.0 },
            "dominant_unit": maj_unit,
            "units_covering_1pct": units_1pct,
        }));
    }

    let mut comp_of_pixel: Vec<i32> = vec![-1; cfg.width * cfg.height];
    let mut mode_of_pixel: Vec<i32> = vec![-1; cfg.width * cfg.height];
    for l in &labels {
        let i = l.y * cfg.width + l.x;
        comp_of_pixel[i] = if l.support_component_id == u32::MAX {
            -1
        } else {
            l.support_component_id as i32
        };
        mode_of_pixel[i] = if l.motion_model_id == u32::MAX {
            -1
        } else {
            l.motion_model_id as i32
        };
    }

    // AV: for every mode, the disconnected support pieces it spans, their sizes, and the truth
    // object each piece sits on. This measures whether a connectedness constraint could tell the
    // gradient-absorption case (one mode spanning two bodies) from the legitimate case (one mode
    // spanning background pieces that bodies cut apart), before anything is enforced.
    let mut mode_pieces: Vec<serde_json::Value> = Vec::new();
    for (mi, m) in models.iter().enumerate() {
        let mine: Vec<bool> = (0..cfg.width * cfg.height)
            .map(|i| mode_of_pixel[i] == mi as i32)
            .collect();
        let mut seen = vec![false; cfg.width * cfg.height];
        let mut pieces: Vec<(usize, u16)> = Vec::new();
        for start in 0..cfg.width * cfg.height {
            if !mine[start] || seen[start] {
                continue;
            }
            let mut stack = vec![start];
            seen[start] = true;
            let mut size = 0usize;
            let mut obj_counts: std::collections::HashMap<u16, usize> =
                std::collections::HashMap::new();
            while let Some(i) = stack.pop() {
                size += 1;
                let oid = scene.truth[last].object_id[i];
                *obj_counts.entry(oid).or_insert(0) += 1;
                let (x, y) = (i % cfg.width, i / cfg.width);
                for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= cfg.width as i32 || ny >= cfg.height as i32 {
                        continue;
                    }
                    let j = ny as usize * cfg.width + nx as usize;
                    if mine[j] && !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
            let dominant = obj_counts
                .iter()
                .max_by_key(|(_, c)| **c)
                .map(|(o, _)| *o)
                .unwrap_or(0);
            pieces.push((size, dominant));
        }
        pieces.sort_by(|a, b| b.0.cmp(&a.0));
        let total: usize = pieces.iter().map(|p| p.0).sum();
        let largest = pieces.first().map(|p| p.0).unwrap_or(0);
        let distinct_objects: Vec<u16> = {
            let mut v: Vec<u16> = pieces.iter().map(|p| p.1).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        mode_pieces.push(serde_json::json!({
            "mode": mi,
            "support_pixels": total,
            "pieces": pieces.len(),
            "largest_piece": largest,
            "largest_piece_share": if total > 0 { largest as f64 / total as f64 } else { 0.0 },
            "piece_sizes": pieces.iter().take(8).map(|p| p.0).collect::<Vec<usize>>(),
            "piece_truth_objects": pieces.iter().take(8).map(|p| p.1).collect::<Vec<u16>>(),
            "distinct_truth_objects": distinct_objects,
            "support_mass": m.support,
        }));
    }

    let truth = &scene.truth[last];
    let cand = metrics::evaluate(
        scenario.id(),
        flow_condition,
        "h1_candidate",
        truth,
        &comp_of_pixel,
        &mode_of_pixel,
        &components,
        cfg.tau_overlap,
    );

    // Baseline: the repository's SLIC regions as components.
    let t2 = std::time::Instant::now();
    let base = baseline::run(&scene.frames[last], &flow, cfg);
    let base_ms = t2.elapsed().as_secs_f64() * 1000.0;
    let base_components: Vec<types::SupportComponent> = (0..base.components)
        .map(|id| types::SupportComponent {
            id: id as u32,
            motion_model_id: 0,
            pixels: 0,
            mean_confidence: 0.0,
            bbox: [0, 0, 0, 0],
            physical_relationship: "unresolved".to_string(),
        })
        .collect();
    let base_modes: Vec<i32> = vec![0; cfg.width * cfg.height];
    let base_m = metrics::evaluate(
        scenario.id(),
        flow_condition,
        "slic_baseline",
        truth,
        &base.comp_of_pixel,
        &base_modes,
        &base_components,
        cfg.tau_overlap,
    );

    // BV: pixel-level trace of the unit-assignment discrepancy. Gated by H1_TRACE so the normal
    // run is unchanged. For sampled pixels it reports the truth object, the flow evidence, the cost
    // of every mode, the final label, the component, the unit, and whether the label equals the
    // cost argmin (i.e. whether the ICM or something later moved it).
    let mut trace: Vec<serde_json::Value> = Vec::new();
    if std::env::var("H1_TRACE").is_ok() {
        let mut comp_to_unit: std::collections::HashMap<u32, u32> =
            std::collections::HashMap::new();
        for (c, u) in &out_units.unit_of_component {
            comp_to_unit.insert(*c, *u);
        }
        let mut label_of = vec![(u32::MAX, u32::MAX); cfg.width * cfg.height];
        let mut conf_of = vec![0f32; cfg.width * cfg.height];
        for l in &labels {
            label_of[l.y * cfg.width + l.x] = (l.motion_model_id, l.support_component_id);
            conf_of[l.y * cfg.width + l.x] = l.posterior_confidence;
        }
        let mut sampled = 0usize;
        for y in 0..cfg.height {
            for x in 0..cfg.width {
                if sampled >= 24 {
                    break;
                }
                let i = y * cfg.width + x;
                let (mode_lbl, comp) = label_of[i];
                if comp == u32::MAX {
                    continue;
                }
                let unit = comp_to_unit.get(&comp).copied().unwrap_or(u32::MAX);
                // Only pixels where the pixel's truth object differs from its unit's majority.
                let oid = scene.truth[last].object_id[i];
                let unit_majority = unit_assignment
                    .iter()
                    .find(|u| u["unit"] == serde_json::json!(unit))
                    .map(|u| u["majority_truth_object"].as_u64().unwrap_or(999) as u16);
                if unit_majority != Some(oid) {
                    let [u_, v_] = flow.at(x, y);
                    let conf = flow.confidence_at(x, y) as f64;
                    let mut costs: Vec<f64> = Vec::new();
                    for m in models.iter() {
                        let probe = types::Observation {
                            x: x as f64 + 0.5,
                            y: y as f64 + 0.5,
                            frame: last,
                            flow: [u_ as f64, v_ as f64],
                            weight: conf,
                            variance: cfg.sigma_inflation
                                * cfg.sigma_inflation
                                * cfg.sigma0_px
                                * cfg.sigma0_px,
                            intensity: [0.0; 3],
                            visible: true,
                            group: usize::MAX,
                        };
                        let r = m.residual(&probe, cfg.width as f64, cfg.height as f64);
                        let var = probe.variance + cfg.covariance_floor;
                        costs.push((r[0] * r[0] + r[1] * r[1]) / var);
                    }
                    trace.push(serde_json::json!({
                        "x": x, "y": y,
                        "truth_object": oid,
                        "unit": unit,
                        "unit_majority_object": unit_majority,
                        "label_mode": mode_lbl,
                        "flow": [u_, v_],
                        "confidence": conf,
                        "costs": costs,
                        "cost_argmin": costs
                            .iter()
                            .enumerate()
                            .min_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                            .map(|(k, _)| k as u32),
                        "flow_sigma": flow.sigma.get(i).copied().unwrap_or(f32::NAN),
                    }));
                    sampled += 1;
                }
            }
        }
    }

    Ok(json!({
        "scenario": scenario.id(),
        "seed": seed,
        "flow": flow_condition,
        "candidate": cand,
        "baseline": base_m,
        "layer": layer,
        "components": components.len(),
        "component_truth": component_truth,
        "mode_pieces": mode_pieces,
        "trace": trace,
        "stage_b_regions": stage_b_regions,
        "unit_assignment": unit_assignment,
        "object_assignment": object_assignment,
        "outputs": {
            "motion_modes": out_modes,
            "support_components": out_components,
            "physical_units": out_units,
        },
        "observations": obs.len(),
        "timings_ms": {"render": render_ms, "fit": fit_ms, "baseline": base_ms},
        "output": output.display().to_string(),
    }))
}
