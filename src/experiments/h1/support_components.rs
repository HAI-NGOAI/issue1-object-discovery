//! Spatial support components (spec section 6).
//!
//! A motion model may explain several spatially disconnected components. Sharing a motion
//! model never merges component IDs, and no physical-unit ID is produced.

use super::motion_models::Model;
use super::types::{AmbiguityStatus, PixelLabel, SupportComponent, VisibilityStatus};
use super::types::{H1Config, Observation};

/// Assign every observation to a component by 4-connectivity within one motion model.
pub fn build_components(
    flow: &super::types::FlowField,
    modes: &[Model],
    cfg: &H1Config,
    width: usize,
    height: usize,
    wmap: Option<&[f32]>,
) -> (Vec<SupportComponent>, Vec<PixelLabel>) {
    // Every pixel is assigned, not only the sampled observations: a support component is a
    // spatial object, and a grid-sampled assignment would leave the component in isolated
    // points. The dense flow field carries the evidence at every pixel.
    let mut assignment: Vec<i32> = vec![-1; width * height];
    let mut confidence: Vec<f32> = vec![0.0; width * height];
    for y in 0..height {
        for x in 0..width {
            let conf = flow.confidence_at(x, y) as f64;
            let [u, v] = flow.at(x, y);
            if conf <= 0.0 || !u.is_finite() || !v.is_finite() {
                continue;
            }
            let o = Observation {
                x: x as f64 + 0.5,
                y: y as f64 + 0.5,
                frame: 0,
                flow: [u as f64, v as f64],
                weight: conf,
                // The propagated per-pixel uncertainty, not a fixed nominal variance: a pixel in
                // a flow hole must not be as trustworthy as a measured one.
                variance: cfg.sigma_inflation
                    * cfg.sigma_inflation
                    * (cfg.sigma0_px * cfg.sigma0_px
                        + cfg.kappa * {
                            let fb2 = (-conf.clamp(1e-9, 1.0).ln()
                                * 2.0
                                * cfg.sigma_fb_px
                                * cfg.sigma_fb_px)
                                .max(0.0);
                            fb2
                        }),
                intensity: [0.0; 3],
                visible: true,
                group: usize::MAX,
            };
            let mut best = (usize::MAX, f64::INFINITY);
            for (k, m) in modes.iter().enumerate() {
                let r = m.residual(&o, width as f64, height as f64);
                let var = o.variance + cfg.covariance_floor;
                let d = (r[0] * r[0] + r[1] * r[1]) / var;
                if d < best.1 {
                    best = (k, d);
                }
            }
            if best.0 != usize::MAX {
                assignment[y * width + x] = best.0 as i32;
                confidence[y * width + x] = (1.0 / (1.0 + best.1 as f32)).clamp(0.0, 1.0);
            }
        }
    }
    // Spatial neighbour potential on the label field (protocol R8 (registration record, H1_PROTOCOL.md)). The E-step couples
    // the fitted models, but the pixel assignment is made here from the residuals, so without this
    // pass the declared spatial term would never reach the labels that the metrics read. ICM over
    // the same potential the E-step uses: a pixel prefers a label its neighbours carry, weighted by
    // (1 - w_rs) so a strong image edge removes the preference.
    if let Some(wm) = wmap {
        if cfg.lambda_spatial > 0.0 {
            let mut cost = vec![vec![f64::INFINITY; modes.len()]; width * height];
            for y in 0..height {
                for x in 0..width {
                    let i = y * width + x;
                    if assignment[i] < 0 {
                        continue;
                    }
                    let conf = flow.confidence_at(x, y) as f64;
                    let [u, v] = flow.at(x, y);
                    let o = Observation {
                        x: x as f64 + 0.5,
                        y: y as f64 + 0.5,
                        frame: 0,
                        flow: [u as f64, v as f64],
                        weight: conf,
                        variance: cfg.sigma_inflation
                            * cfg.sigma_inflation
                            * cfg.sigma0_px
                            * cfg.sigma0_px,
                        intensity: [0.0; 3],
                        visible: true,
                        group: usize::MAX,
                    };
                    for (k, m) in modes.iter().enumerate() {
                        let r = m.residual(&o, width as f64, height as f64);
                        let var = o.variance + cfg.covariance_floor;
                        cost[i][k] = (r[0] * r[0] + r[1] * r[1]) / var;
                    }
                }
            }
            for _sweep in 0..5 {
                let mut changed = 0usize;
                for y in 0..height {
                    for x in 0..width {
                        let i = y * width + x;
                        if assignment[i] < 0 {
                            continue;
                        }
                        let mut best = (assignment[i] as usize, f64::INFINITY);
                        for k in 0..modes.len() {
                            let mut score = cost[i][k];
                            for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                                let nx = x as i32 + dx;
                                let ny = y as i32 + dy;
                                if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 {
                                    continue;
                                }
                                let j = ny as usize * width + nx as usize;
                                if assignment[j] < 0 {
                                    continue;
                                }
                                let w = wm[j].min(wm[i]) as f64;
                                if assignment[j] as usize == k {
                                    score -= cfg.lambda_spatial * 0.25 * (1.0 - w);
                                }
                            }
                            if score < best.1 {
                                best = (k, score);
                            }
                        }
                        if best.0 as i32 != assignment[i] {
                            assignment[i] = best.0 as i32;
                            changed += 1;
                        }
                    }
                }
                if changed == 0 {
                    break;
                }
            }
        }
    }

    // Connected components within one motion model.
    let mut comp_of: Vec<i32> = vec![-1; width * height];
    let mut comps: Vec<SupportComponent> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            if assignment[i] < 0 || comp_of[i] >= 0 {
                continue;
            }
            let mode = assignment[i];
            let cid = comps.len() as u32;
            let mut pixels = 0usize;
            let mut conf_sum = 0.0f64;
            let mut bbox = [x, y, x, y];
            stack.clear();
            stack.push((x, y));
            comp_of[i] = cid as i32;
            while let Some((cx, cy)) = stack.pop() {
                pixels += 1;
                conf_sum += confidence[cy * width + cx] as f64;
                bbox[0] = bbox[0].min(cx);
                bbox[1] = bbox[1].min(cy);
                bbox[2] = bbox[2].max(cx);
                bbox[3] = bbox[3].max(cy);
                for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let nx = cx as i64 + dx;
                    let ny = cy as i64 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                        continue;
                    }
                    let ni = ny as usize * width + nx as usize;
                    if comp_of[ni] < 0 && assignment[ni] == mode {
                        comp_of[ni] = cid as i32;
                        stack.push((nx as usize, ny as usize));
                    }
                }
            }
            comps.push(SupportComponent {
                id: cid,
                motion_model_id: mode as u32,
                pixels,
                mean_confidence: (conf_sum / pixels.max(1) as f64) as f32,
                bbox,
                physical_relationship: "unresolved".to_string(),
            });
        }
    }
    let mut labels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let mode = assignment[i];
            labels.push(PixelLabel {
                x,
                y,
                motion_model_id: if mode >= 0 { mode as u32 } else { u32::MAX },
                support_component_id: if comp_of[i] >= 0 {
                    comp_of[i] as u32
                } else {
                    u32::MAX
                },
                posterior_confidence: confidence[i],
                visibility: if mode >= 0 {
                    VisibilityStatus::Visible
                } else {
                    VisibilityStatus::Invalid
                },
                ambiguity: AmbiguityStatus::Resolved,
            });
        }
    }
    comps.retain(|c| c.pixels >= cfg.min_component_px);
    (comps, labels)
}

/// Build support components when each pixel already carries a label (the trajectory
/// condition): pixels of one label whose motion model agrees form one component.
pub fn build_from_labels(
    label: &[i32],
    confidence: &[f32],
    modes: &[Model],
    obs: &[Observation],
    cfg: &H1Config,
    width: usize,
    height: usize,
    flow: &super::types::FlowField,
) -> (Vec<SupportComponent>, Vec<PixelLabel>) {
    let mut mode_of: Vec<i32> = vec![-1; width * height];
    for i in 0..width * height {
        let k = label[i];
        if k < 0 {
            continue;
        }
        if let Some(o) = obs.get(k as usize) {
            let mut best = (usize::MAX, f64::INFINITY);
            for (mi, m) in modes.iter().enumerate() {
                let r = m.residual(o, width as f64, height as f64);
                let var = o.variance + cfg.covariance_floor;
                let d = (r[0] * r[0] + r[1] * r[1]) / var;
                if d < best.1 {
                    best = (mi, d);
                }
            }
            if best.0 != usize::MAX {
                // Amendment v9: a pixel may take a trajectory's mode only if the pixel's own flow
                // is consistent with that mode's prediction under the experiment's existing
                // chi-square evidence standard. Otherwise the pixel keeps its own assignment, so a
                // trajectory crossing a boundary cannot carry its label across it.
                let (x, y) = (i % width, i / width);
                let conf_p = flow.confidence_at(x, y) as f64;
                let [pu, pv] = flow.at(x, y);
                let mut accepted = true;
                if cfg.trajectory_consistency {
                    let m = &modes[best.0];
                    let probe = Observation {
                        x: x as f64 + 0.5,
                        y: y as f64 + 0.5,
                        frame: 0,
                        flow: [pu as f64, pv as f64],
                        weight: conf_p,
                        variance: cfg.sigma_inflation
                            * cfg.sigma_inflation
                            * cfg.sigma0_px
                            * cfg.sigma0_px,
                        intensity: [0.0; 3],
                        visible: true,
                        group: usize::MAX,
                    };
                    let r = m.residual(&probe, width as f64, height as f64);
                    let var = probe.variance + cfg.covariance_floor;
                    let d2 = (r[0] * r[0] + r[1] * r[1]) / var;
                    accepted = d2 <= cfg.boundary_chi2;
                }
                if accepted {
                    mode_of[i] = best.0 as i32;
                } else {
                    // Own per-pixel assignment, same variance and the same test.
                    let probe = Observation {
                        x: x as f64 + 0.5,
                        y: y as f64 + 0.5,
                        frame: 0,
                        flow: [pu as f64, pv as f64],
                        weight: conf_p,
                        variance: cfg.sigma_inflation
                            * cfg.sigma_inflation
                            * cfg.sigma0_px
                            * cfg.sigma0_px,
                        intensity: [0.0; 3],
                        visible: true,
                        group: usize::MAX,
                    };
                    let mut own = (usize::MAX, f64::INFINITY);
                    for (mi, m) in modes.iter().enumerate() {
                        let r = m.residual(&probe, width as f64, height as f64);
                        let var = probe.variance + cfg.covariance_floor;
                        let d = (r[0] * r[0] + r[1] * r[1]) / var;
                        if d < own.1 {
                            own = (mi, d);
                        }
                    }
                    if own.0 != usize::MAX {
                        mode_of[i] = own.0 as i32;
                    }
                }
            }
        }
    }
    // Connected components within one mode over the label image.
    let mut comp_of: Vec<i32> = vec![-1; width * height];
    let mut comps: Vec<SupportComponent> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            if mode_of[i] < 0 || comp_of[i] >= 0 {
                continue;
            }
            let mode = mode_of[i];
            let cid = comps.len() as u32;
            let mut pixels = 0usize;
            let mut conf_sum = 0.0f64;
            let mut bbox = [x, y, x, y];
            stack.clear();
            stack.push((x, y));
            comp_of[i] = cid as i32;
            while let Some((cx, cy)) = stack.pop() {
                pixels += 1;
                conf_sum += confidence[cy * width + cx] as f64;
                bbox[0] = bbox[0].min(cx);
                bbox[1] = bbox[1].min(cy);
                bbox[2] = bbox[2].max(cx);
                bbox[3] = bbox[3].max(cy);
                for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let nx = cx as i64 + dx;
                    let ny = cy as i64 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                        continue;
                    }
                    let ni = ny as usize * width + nx as usize;
                    if comp_of[ni] < 0 && mode_of[ni] == mode {
                        comp_of[ni] = cid as i32;
                        stack.push((nx as usize, ny as usize));
                    }
                }
            }
            comps.push(SupportComponent {
                id: cid,
                motion_model_id: mode as u32,
                pixels,
                mean_confidence: (conf_sum / pixels.max(1) as f64) as f32,
                bbox,
                physical_relationship: "unresolved".to_string(),
            });
        }
    }
    let mut labels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            labels.push(PixelLabel {
                x,
                y,
                motion_model_id: if mode_of[i] >= 0 {
                    mode_of[i] as u32
                } else {
                    u32::MAX
                },
                support_component_id: if comp_of[i] >= 0 {
                    comp_of[i] as u32
                } else {
                    u32::MAX
                },
                posterior_confidence: confidence[i],
                visibility: if mode_of[i] >= 0 {
                    VisibilityStatus::Visible
                } else {
                    VisibilityStatus::Invalid
                },
                ambiguity: AmbiguityStatus::Resolved,
            });
        }
    }
    comps.retain(|c| c.pixels >= cfg.min_component_px);
    (comps, labels)
}
