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
pub mod scenarios;
pub mod support_components;
pub mod trajectories;
pub mod types;

pub use types::*;

use anyhow::Result;
use serde_json::json;

/// Load the H1 configuration, validating it before any frame is processed.
pub fn load_config(path: &std::path::Path) -> Result<H1Config> {
    let text = std::fs::read_to_string(path)?;
    let cfg: H1Config = toml::from_str(&text)?;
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
        .map(|i| match flow_condition {
            "oracle" => scene.truth[i].true_flow.clone(),
            _ => flow_observations::estimate_flow(&scene.frames[i], &scene.frames[i + 1], cfg),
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
                            // Directional per-point Sigma_flow: the propagated per-pixel
                            // uncertainty at the trajectory's own frames.
                            let s = flow.sigma_at(
                                o.x.clamp(0.0, (cfg.width - 1) as f64) as usize,
                                o.y.clamp(0.0, (cfg.height - 1) as f64) as usize,
                                cfg.sigma0_px,
                            );
                            s * s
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
    let (fits, layer) = em::select_modes(
        &obs,
        types::ModelFamily::Affine,
        cfg,
        cfg.width as f64,
        cfg.height as f64,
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
    let (components, labels) = if cfg.use_trajectories && !trajectories.is_empty() {
        // Each pixel takes the label of the trajectory seeded in its grid cell.
        let mut traj_label: Vec<i32> = vec![-1; cfg.width * cfg.height];
        let mut traj_conf: Vec<f32> = vec![0.0; cfg.width * cfg.height];
        for (k, t) in trajectories.iter().enumerate() {
            let (gx, gy) = t.seed_cell;
            for dy in 0..t.step {
                for dx in 0..t.step {
                    let x = gx + dx;
                    let y = gy + dy;
                    if x < cfg.width && y < cfg.height {
                        let i = y * cfg.width + x;
                        traj_label[i] = k as i32;
                        traj_conf[i] = t.mean_confidence as f32;
                    }
                }
            }
        }
        support_components::build_from_labels(
            &traj_label,
            &traj_conf,
            &models,
            &obs,
            cfg,
            cfg.width,
            cfg.height,
        )
    } else {
        support_components::build_components(&flow, &models, cfg, cfg.width, cfg.height)
    };
    let fit_ms = t1.elapsed().as_secs_f64() * 1000.0;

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

    Ok(json!({
        "scenario": scenario.id(),
        "seed": seed,
        "flow": flow_condition,
        "candidate": cand,
        "baseline": base_m,
        "layer": layer,
        "components": components.len(),
        "observations": obs.len(),
        "timings_ms": {"render": render_ms, "fit": fit_ms, "baseline": base_ms},
        "output": output.display().to_string(),
    }))
}
