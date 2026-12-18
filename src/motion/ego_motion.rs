//! Image-motion model estimation with RANSAC and explicit model selection.
//!
//! Two models are fitted to the same correspondences: a 6-parameter affine map
//! and a homography. The affine model is the default because it is the weaker
//! claim; the homography is selected only when it explains the data
//! substantially better, keeps at least as many inliers, is well conditioned,
//! and was fitted from points with real spatial spread.
//!
//! Everything produced here is an **image-plane** statement. The module returns
//! the `Se3Status` guard from `geometry::pose_3d` alongside the model, and that
//! guard never reports an available pose for these models.

use crate::config::EgoMotionConfig;
use crate::geometry::image_transform::{Affine2D, Homography2D, ImageMotionModel};
use crate::geometry::pose_2d::{
    fit_affine_lsq, fit_homography_dlt, point_spread, residual_affine, residual_homography,
    PointPair,
};
use crate::geometry::pose_3d::{se3_from_image_motion, Se3Status};
use crate::rng::Rng;
use crate::vision::optical_flow::FlowField;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ModelFit {
    pub rms: f64,
    pub mean_abs: f64,
    pub p95: f64,
    pub inliers: usize,
    pub total: usize,
    pub inlier_ratio: f64,
    pub condition: f64,
    pub iterations: u32,
    pub spread_px: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EgoMotionEstimate {
    pub model: ImageMotionModel,
    pub model_kind: String,
    pub affine_fit: Option<ModelFit>,
    pub homography_fit: Option<ModelFit>,
    pub selection_reason: String,
    pub inlier_indices: Vec<usize>,
    /// Always true in this milestone; the field exists so a consumer cannot
    /// mistake the estimate for a metric pose.
    pub image_plane_only: bool,
    pub se3: Se3Status,
    pub pure_rotation_candidate: bool,
    pub parallax_evidence: bool,
    pub image_rotation_deg: f64,
    pub scale_change: f64,
    pub translation_px: [f64; 2],
    pub linear_part_is_rotation: bool,
    pub shear: f64,
}

fn residuals_stats(res: &[f64]) -> (f64, f64, f64) {
    if res.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let n = res.len() as f64;
    let rms = (res.iter().map(|r| r * r).sum::<f64>() / n).sqrt();
    let mean_abs = res.iter().sum::<f64>() / n;
    let mut sorted = res.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((sorted.len() as f64) * 0.95).floor() as usize;
    let p95 = sorted[idx.min(sorted.len() - 1)];
    (rms, mean_abs, p95)
}

fn fit_stats(
    pairs: &[PointPair],
    residuals: &[f64],
    inlier_count: usize,
    condition: f64,
    iterations: u32,
) -> ModelFit {
    let (rms, mean_abs, p95) = residuals_stats(residuals);
    ModelFit {
        rms,
        mean_abs,
        p95,
        inliers: inlier_count,
        total: pairs.len(),
        inlier_ratio: if pairs.is_empty() {
            0.0
        } else {
            inlier_count as f64 / pairs.len() as f64
        },
        condition,
        iterations,
        spread_px: point_spread(&pairs.iter().map(|p| p.0).collect::<Vec<_>>()),
    }
}

fn ransac_affine(
    pairs: &[PointPair],
    cfg: &EgoMotionConfig,
    rng: &mut Rng,
) -> Option<(Affine2D, Vec<usize>, ModelFit)> {
    let n = pairs.len();
    if n < 3 {
        return None;
    }
    let mut best: Option<(Affine2D, Vec<usize>)> = None;
    let mut sample = Vec::with_capacity(3);
    let mut iterations = 0u32;
    for _ in 0..cfg.ransac_iterations {
        iterations += 1;
        rng.sample_indices(n, 3, &mut sample);
        let subset: Vec<PointPair> = sample.iter().map(|i| pairs[*i]).collect();
        let model = match fit_affine_lsq(&subset) {
            Some(m) => m,
            None => continue,
        };
        let inliers: Vec<usize> = (0..n)
            .filter(|i| residual_affine(&model, pairs[*i].0, pairs[*i].1) < cfg.inlier_threshold_px)
            .collect();
        let better = match &best {
            None => true,
            Some((_, b)) => inliers.len() > b.len(),
        };
        if better {
            best = Some((model, inliers.clone()));
            if inliers.len() as f64 >= 0.98 * n as f64 {
                break;
            }
        }
    }
    let (mut model, mut inliers) = best?;
    for _ in 0..cfg.refine_passes {
        let subset: Vec<PointPair> = inliers.iter().map(|i| pairs[*i]).collect();
        if subset.len() < 3 {
            break;
        }
        let refined = fit_affine_lsq(&subset)?;
        let new_inliers: Vec<usize> = (0..n)
            .filter(|i| {
                residual_affine(&refined, pairs[*i].0, pairs[*i].1) < cfg.inlier_threshold_px
            })
            .collect();
        if new_inliers.len() < 3 {
            break;
        }
        model = refined;
        inliers = new_inliers;
    }
    let res: Vec<f64> = pairs
        .iter()
        .map(|p| residual_affine(&model, p.0, p.1))
        .collect();
    let stats = fit_stats(pairs, &res, inliers.len(), 0.0, iterations);
    Some((model, inliers, stats))
}

fn ransac_homography(
    pairs: &[PointPair],
    cfg: &EgoMotionConfig,
    rng: &mut Rng,
) -> Option<(Homography2D, Vec<usize>, ModelFit)> {
    let n = pairs.len();
    if n < 4 {
        return None;
    }
    let mut best: Option<(Homography2D, Vec<usize>, f64)> = None;
    let mut sample = Vec::with_capacity(4);
    let mut iterations = 0u32;
    for _ in 0..cfg.ransac_iterations {
        iterations += 1;
        rng.sample_indices(n, 4, &mut sample);
        let subset: Vec<PointPair> = sample.iter().map(|i| pairs[*i]).collect();
        let (model, cond) = match fit_homography_dlt(&subset) {
            Some(v) => v,
            None => continue,
        };
        if !cond.is_finite() {
            continue;
        }
        let inliers: Vec<usize> = (0..n)
            .filter(|i| {
                residual_homography(&model, pairs[*i].0, pairs[*i].1) < cfg.inlier_threshold_px
            })
            .collect();
        let better = match &best {
            None => true,
            Some((_, b, _)) => inliers.len() > b.len(),
        };
        if better {
            best = Some((model, inliers.clone(), cond));
            if inliers.len() as f64 >= 0.98 * n as f64 {
                break;
            }
        }
    }
    let (mut model, mut inliers, mut cond) = best?;
    for _ in 0..cfg.refine_passes {
        let subset: Vec<PointPair> = inliers.iter().map(|i| pairs[*i]).collect();
        if subset.len() < 4 {
            break;
        }
        let (refined, c) = match fit_homography_dlt(&subset) {
            Some(v) => v,
            None => break,
        };
        let new_inliers: Vec<usize> = (0..n)
            .filter(|i| {
                residual_homography(&refined, pairs[*i].0, pairs[*i].1) < cfg.inlier_threshold_px
            })
            .collect();
        if new_inliers.len() < 4 {
            break;
        }
        model = refined;
        inliers = new_inliers;
        cond = c;
    }
    let res: Vec<f64> = pairs
        .iter()
        .map(|p| residual_homography(&model, p.0, p.1))
        .collect();
    let stats = fit_stats(pairs, &res, inliers.len(), cond, iterations);
    Some((model, inliers, stats))
}

pub fn estimate_flow_model(field: &FlowField, cfg: &EgoMotionConfig) -> Option<EgoMotionEstimate> {
    let usable: Vec<usize> = field
        .points
        .iter()
        .enumerate()
        .filter(|(_, p)| p.is_ok())
        .map(|(i, _)| i)
        .collect();
    if usable.len() < cfg.min_inliers as usize {
        return None;
    }
    let pairs: Vec<PointPair> = usable
        .iter()
        .map(|i| {
            let p = &field.points[*i];
            ([p.x0 as f64, p.y0 as f64], [p.x1 as f64, p.y1 as f64])
        })
        .collect();

    let mut rng = Rng::new(cfg.seed);
    let affine = ransac_affine(&pairs, cfg, &mut rng);
    let homography = ransac_homography(&pairs, cfg, &mut rng);

    let affine_ok = affine
        .as_ref()
        .map(|(_, inl, _)| inl.len() >= cfg.min_inliers as usize)
        .unwrap_or(false);

    let (model, inlier_pairs, fit_affine, fit_hom, reason) = match (affine, homography) {
        (None, None) => return None,
        (Some((a, ai, af)), None) => {
            if !affine_ok {
                return None;
            }
            (
                ImageMotionModel::Affine(a),
                ai,
                Some(af),
                None,
                "only the affine model produced a usable fit".to_string(),
            )
        }
        (None, Some((h, hi, hf))) => (
            ImageMotionModel::Homography(h),
            hi,
            None,
            Some(hf),
            "only the homography model produced a usable fit".to_string(),
        ),
        (Some((a, ai, af)), Some((h, hi, hf))) => {
            if !affine_ok {
                return None;
            }
            let ratio = if af.rms > 1e-9 { hf.rms / af.rms } else { 1.0 };
            let better_rms = ratio <= cfg.homography_rms_improvement;
            let more_inliers = hf.inliers >= af.inliers;
            let conditioned = hf.condition <= cfg.homography_max_condition;
            let spread_ok = hf.spread_px >= cfg.min_spread_px;
            if better_rms && more_inliers && conditioned && spread_ok {
                (
                    ImageMotionModel::Homography(h),
                    hi,
                    Some(af),
                    Some(hf),
                    format!(
                        "homography selected: rms ratio {ratio:.3} <= {:.3}, inliers {} >= {}, condition {:.3e} <= {:.3e}, spread {:.2} >= {:.2} px",
                        cfg.homography_rms_improvement,
                        hf.inliers,
                        af.inliers,
                        hf.condition,
                        cfg.homography_max_condition,
                        hf.spread_px,
                        cfg.min_spread_px
                    ),
                )
            } else {
                let mut why = Vec::new();
                if !better_rms {
                    why.push(format!(
                        "rms ratio {ratio:.3} above {:.3}",
                        cfg.homography_rms_improvement
                    ));
                }
                if !more_inliers {
                    why.push(format!(
                        "fewer inliers ({}) than affine ({})",
                        hf.inliers, af.inliers
                    ));
                }
                if !conditioned {
                    why.push(format!("ill-conditioned ({:.3e})", hf.condition));
                }
                if !spread_ok {
                    why.push(format!("insufficient spread ({:.2} px)", hf.spread_px));
                }
                (
                    ImageMotionModel::Affine(a),
                    ai,
                    Some(af),
                    Some(hf),
                    format!("affine retained: {}", why.join("; ")),
                )
            }
        }
    };

    // Map pair-local inlier positions back to flow-field indices.
    let inlier_indices: Vec<usize> = inlier_pairs.iter().map(|k| usable[*k]).collect();

    // Describe the model by its local Jacobian and displacement at the image
    // centre. The principal point is where a camera's own rotation projects, so
    // "displacement at the centre" is the quantity that separates a rotation of
    // the camera from a rotation of something in the scene. It is still only an
    // image-plane description.
    let cx = field.width as f64 * 0.5;
    let cy = field.height as f64 * 0.5;
    let p0 = model.apply(cx, cy).unwrap_or((cx, cy));
    let px = model.apply(cx + 1.0, cy).unwrap_or((cx + 1.0, cy));
    let py = model.apply(cx, cy + 1.0).unwrap_or((cx, cy + 1.0));
    let (a, c) = (px.0 - p0.0, px.1 - p0.1);
    let (b, d) = (py.0 - p0.0, py.1 - p0.1);
    let local = Affine2D {
        a,
        b,
        c,
        d,
        tx: p0.0 - (a * cx + b * cy),
        ty: p0.1 - (c * cx + d * cy),
    };
    let rotation_deg = local.rotation_deg();
    let scale_change = local.scale();
    let shear = local.shear();
    let is_rot = local.linear_part_is_rotation(0.02);
    let translation = [p0.0 - cx, p0.1 - cy];

    let pure_rotation_candidate = is_rot
        && (scale_change - 1.0).abs() <= 0.02
        && translation[0].hypot(translation[1]) <= cfg.pure_rotation_translation_px
        && (rotation_deg.abs() > 0.05 || (scale_change - 1.0).abs() > 1e-4);

    let parallax_evidence = match (&fit_affine, &fit_hom, &model) {
        (Some(af), Some(hf), ImageMotionModel::Homography(_)) => hf.rms < af.rms,
        _ => false,
    };

    Some(EgoMotionEstimate {
        model_kind: model.kind_name().to_string(),
        se3: se3_from_image_motion(model.kind_name()),
        model,
        affine_fit: fit_affine,
        homography_fit: fit_hom,
        selection_reason: reason,
        inlier_indices,
        image_plane_only: true,
        pure_rotation_candidate,
        parallax_evidence,
        image_rotation_deg: rotation_deg,
        scale_change,
        translation_px: translation,
        linear_part_is_rotation: is_rot,
        shear,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FlowConfig;
    use crate::vision::feature_points::FeaturePoint;
    use crate::vision::image_ops::GrayImage;
    use crate::vision::optical_flow::{track_points, FlowField, FlowPoint, PointStatus};

    fn ego_cfg() -> EgoMotionConfig {
        EgoMotionConfig {
            ransac_iterations: 300,
            inlier_threshold_px: 0.5,
            min_inliers: 12,
            refine_passes: 2,
            homography_rms_improvement: 0.7,
            homography_max_condition: 1e7,
            min_spread_px: 10.0,
            seed: 99,
            pure_rotation_translation_px: 0.3,
        }
    }

    fn synthetic_field(n: usize, transform: impl Fn(f64, f64) -> (f64, f64)) -> FlowField {
        let mut points = Vec::new();
        let mut idx = 0usize;
        for i in 0..n {
            for j in 0..n {
                let x0 = 10.0 + i as f32 * 6.0;
                let y0 = 10.0 + j as f32 * 6.0;
                let (x1, y1) = transform(x0 as f64, y0 as f64);
                points.push(FlowPoint {
                    x0,
                    y0,
                    x1: x1 as f32,
                    y1: y1 as f32,
                    status: PointStatus::Ok,
                    fb_error: 0.01,
                    min_eig: 0.01,
                    uncertainty_px: 0.1,
                });
                idx += 1;
            }
        }
        let _ = idx;
        let stats = crate::vision::optical_flow::FlowStats {
            input_points: points.len(),
            ok: points.len(),
            rejected_fb: 0,
            rejected_inconsistent: 0,
            rejected_oob: 0,
            low_texture: 0,
            ransac_outliers: 0,
            median_dx: 0.0,
            median_dy: 0.0,
            mean_fb_error: 0.0,
        };
        FlowField {
            points,
            stats,
            pyramid_levels: 1,
            width: 200,
            height: 200,
        }
    }

    #[test]
    fn recovers_a_pure_translation_as_affine() {
        let field = synthetic_field(6, |x, y| (x + 2.0, y - 1.5));
        let e = estimate_flow_model(&field, &ego_cfg()).expect("estimate");
        assert_eq!(e.model_kind, "affine");
        assert!((e.translation_px[0] - 2.0).abs() < 1e-6);
        assert!((e.translation_px[1] + 1.5).abs() < 1e-6);
        assert!(e.image_plane_only);
        assert!(!e.se3.is_available());
    }

    #[test]
    fn rejects_outliers_and_keeps_the_true_model() {
        let mut field = synthetic_field(6, |x, y| (x + 3.0, y + 0.5));
        // Corrupt a fifth of the points.
        let n = field.points.len();
        for k in 0..n / 5 {
            let i = k * 5;
            field.points[i].x1 += 6.0;
            field.points[i].y1 -= 4.0;
        }
        let e = estimate_flow_model(&field, &ego_cfg()).expect("estimate");
        assert!(
            (e.translation_px[0] - 3.0).abs() < 0.05,
            "{:?}",
            e.translation_px
        );
        assert!(e.affine_fit.unwrap().inlier_ratio > 0.75);
        assert!(!e.se3.is_available());
    }

    #[test]
    fn pure_rotation_is_flagged_and_never_becomes_se3() {
        let ang = 0.02f64; // radians
        let (c, s) = (ang.cos(), ang.sin());
        let cx = 100.0;
        let cy = 100.0;
        let field = synthetic_field(6, move |x, y| {
            let dx = x - cx;
            let dy = y - cy;
            (cx + c * dx - s * dy, cy + s * dx + c * dy)
        });
        let e = estimate_flow_model(&field, &ego_cfg()).expect("estimate");
        assert!(e.linear_part_is_rotation, "{}", e.selection_reason);
        assert!((e.image_rotation_deg - ang.to_degrees()).abs() < 0.2);
        assert!(!e.se3.is_available());
        assert!(e.pure_rotation_candidate);
    }

    #[test]
    fn too_few_points_yields_no_estimate() {
        let mut field = synthetic_field(2, |x, y| (x, y));
        field.points.truncate(6);
        assert!(estimate_flow_model(&field, &ego_cfg()).is_none());
    }

    #[test]
    fn homography_is_not_selected_for_pure_translation() {
        let field = synthetic_field(6, |x, y| (x + 1.25, y + 0.75));
        let e = estimate_flow_model(&field, &ego_cfg()).expect("estimate");
        assert_eq!(e.model_kind, "affine");
        assert!(!e.parallax_evidence);
    }

    #[test]
    fn real_optical_flow_feeds_the_estimator() {
        // Translation of a textured pattern: the estimator must find it from
        // actual LK output, not only from synthetic correspondences.
        let big = {
            let mut g = GrayImage::new(160, 160);
            for y in 0..160 {
                for x in 0..160 {
                    let v = 0.5
                        + 0.3 * ((x as f32 * 0.4).sin() * (y as f32 * 0.31).cos())
                        + 0.15 * ((x as f32 * 0.13 + y as f32 * 0.21).sin());
                    g.set(x, y, v.clamp(0.0, 1.0));
                }
            }
            g
        };
        let mut a = GrayImage::new(120, 120);
        let mut b = GrayImage::new(120, 120);
        for y in 0..120 {
            for x in 0..120 {
                a.set(x, y, big.get(x + 10, y + 10));
                b.set(x, y, big.get(x + 12, y + 11));
            }
        }
        let fcfg = FlowConfig {
            pyramid_levels: 3,
            window_radius: 3,
            iterations: 12,
            min_eigenvalue: 1e-6,
            fb_error_max_px: 0.5,
            max_displacement_px: 20.0,
            consistency_cell_px: 16,
            consistency_mad_k: 4.0,
            consistency_min_neighbors: 3,
            dense_step_px: 0,
            dense_for_boundaries: false,
            dense: crate::config::DenseFlowConfig {
                method: "horn_schunck".to_string(),
                alpha: 12.0,
                iterations: 20,
                pyramid_levels: 3,
                step_px: 2,
                uncertainty_scale_px: 0.35,
                uncertainty_floor_px: 0.2,
                uncertainty_cap_px: 3.0,
            },
        };
        let fcfg2 = crate::config::FeaturesConfig {
            max_features: 200,
            min_eigenvalue: 1e-5,
            min_distance_px: 4,
            window_radius: 1,
            grid_cells: 6,
        };
        let pts: Vec<FeaturePoint> = crate::vision::feature_points::detect(&a, &fcfg2).points;
        let field = track_points(&a, &b, &pts, &fcfg);
        let e = estimate_flow_model(&field, &ego_cfg()).expect("estimate");
        assert!(
            (e.translation_px[0] + 2.0).abs() < 0.3,
            "{:?}",
            e.translation_px
        );
        assert!(
            (e.translation_px[1] + 1.0).abs() < 0.3,
            "{:?}",
            e.translation_px
        );
    }
}
