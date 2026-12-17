//! Residual flow field.
//!
//! The residual is what the best-supported image-motion model does *not*
//! explain. It is kept as a field with per-point uncertainty, together with the
//! observed and predicted displacement, so a later stage can tell "this region
//! moved independently" from "this region had two badly tracked points".
//!
//! Deleting the raw flow after subtracting the model would destroy exactly the
//! evidence the rest of the pipeline is built on, so nothing is deleted here.

use crate::config::ResidualFlowConfig;
use crate::geometry::image_transform::ImageMotionModel;
use crate::vision::optical_flow::{FlowField, PointStatus};
use crate::vision::oversegmentation::Segmentation;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PointResidual {
    pub x: f32,
    pub y: f32,
    pub observed: [f32; 2],
    pub predicted: [f32; 2],
    pub residual: [f32; 2],
    pub magnitude: f32,
    /// Point uncertainty plus the model's own fit error, in pixels.
    pub uncertainty_px: f32,
    pub status: PointStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResidualStats {
    pub model_kind: String,
    pub model_rms_px: f32,
    pub count: usize,
    pub mean_magnitude: f32,
    pub p95_magnitude: f32,
    pub max_magnitude: f32,
    pub coherent_points: usize,
    pub coherent_fraction: f32,
    pub mean_uncertainty_px: f32,
    pub retained_points: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResidualFlowField {
    pub points: Vec<PointResidual>,
    pub stats: ResidualStats,
    /// Every tracked point is retained, including rejected ones.
    pub raw_flow_retained: bool,
}

fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f32 - 1.0) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

pub fn compute(
    field: &FlowField,
    model: &ImageMotionModel,
    model_rms: f64,
    cfg: &ResidualFlowConfig,
) -> ResidualFlowField {
    let model_uncertainty = model_rms.max(0.0) as f32;
    let mut points = Vec::with_capacity(field.points.len());
    for p in &field.points {
        let observed = p.disp();
        let predicted = match model.apply(p.x0 as f64, p.y0 as f64) {
            Some((x, y)) => [(x - p.x0 as f64) as f32, (y - p.y0 as f64) as f32],
            None => [f32::NAN, f32::NAN],
        };
        let residual = [observed[0] - predicted[0], observed[1] - predicted[1]];
        let magnitude = (residual[0] * residual[0] + residual[1] * residual[1]).sqrt();
        points.push(PointResidual {
            x: p.x0,
            y: p.y0,
            observed,
            predicted,
            residual,
            magnitude,
            uncertainty_px: (p.uncertainty_px + model_uncertainty).max(cfg.uncertainty_floor_px),
            status: p.status,
        });
    }

    let ok: Vec<&PointResidual> = points
        .iter()
        .filter(|p| p.status == PointStatus::Ok && p.magnitude.is_finite())
        .collect();
    let mut mags: Vec<f32> = ok.iter().map(|p| p.magnitude).collect();
    mags.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mean_magnitude = if mags.is_empty() {
        0.0
    } else {
        mags.iter().sum::<f32>() / mags.len() as f32
    };
    let coherent_points = ok
        .iter()
        .filter(|p| {
            p.magnitude >= cfg.coherent_magnitude_px && p.magnitude > 2.0 * p.uncertainty_px
        })
        .count();
    let mean_uncertainty = if ok.is_empty() {
        0.0
    } else {
        ok.iter().map(|p| p.uncertainty_px).sum::<f32>() / ok.len() as f32
    };

    ResidualFlowField {
        stats: ResidualStats {
            model_kind: model.kind_name().to_string(),
            model_rms_px: model_rms as f32,
            count: ok.len(),
            mean_magnitude,
            p95_magnitude: percentile(&mags, 0.95),
            max_magnitude: mags.last().copied().unwrap_or(0.0),
            coherent_points,
            coherent_fraction: if ok.is_empty() {
                0.0
            } else {
                coherent_points as f32 / ok.len() as f32
            },
            mean_uncertainty_px: mean_uncertainty,
            retained_points: points.len(),
        },
        points,
        raw_flow_retained: true,
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RegionResidual {
    pub mean: [f32; 2],
    pub mean_magnitude: f32,
    pub var: f32,
    pub valid: usize,
    pub mean_uncertainty_px: f32,
    /// The region's mean residual is both above the configured magnitude and
    /// larger than its own uncertainty.
    pub coherent: bool,
    /// Too few valid points to say anything.
    pub insufficient: bool,
}

impl RegionResidual {
    /// The honest "nothing measured" value, used when no flow was estimated.
    pub fn insufficient() -> Self {
        Self {
            mean: [0.0, 0.0],
            mean_magnitude: 0.0,
            var: 0.0,
            valid: 0,
            mean_uncertainty_px: 0.0,
            coherent: false,
            insufficient: true,
        }
    }
}

pub fn region_residual(
    rf: &ResidualFlowField,
    seg: &Segmentation,
    region: u32,
    cfg: &ResidualFlowConfig,
) -> RegionResidual {
    let mut sum = [0.0f64; 2];
    let mut n = 0usize;
    let mut mags = Vec::new();
    let mut unc_sum = 0.0f64;
    for p in &rf.points {
        if p.status != PointStatus::Ok || !p.magnitude.is_finite() {
            continue;
        }
        let x = p.x as usize;
        let y = p.y as usize;
        if x >= seg.width || y >= seg.height {
            continue;
        }
        if seg.label_at(x, y) != region {
            continue;
        }
        sum[0] += p.residual[0] as f64;
        sum[1] += p.residual[1] as f64;
        mags.push(p.magnitude);
        unc_sum += p.uncertainty_px as f64;
        n += 1;
    }
    if n == 0 {
        return RegionResidual {
            mean: [0.0, 0.0],
            mean_magnitude: 0.0,
            var: 0.0,
            valid: 0,
            mean_uncertainty_px: 0.0,
            coherent: false,
            insufficient: true,
        };
    }
    let mean = [sum[0] / n as f64, sum[1] / n as f64];
    let mean_magnitude = (mean[0] * mean[0] + mean[1] * mean[1]).sqrt() as f32;
    let var = mags
        .iter()
        .map(|m| {
            let d = *m - mean_magnitude;
            (d * d) as f64
        })
        .sum::<f64>()
        / n as f64;
    let mean_uncertainty = (unc_sum / n as f64) as f32;
    let sufficient = n >= cfg.min_valid_points as usize;
    RegionResidual {
        mean: [mean[0] as f32, mean[1] as f32],
        mean_magnitude,
        var: var as f32,
        valid: n,
        mean_uncertainty_px: mean_uncertainty,
        coherent: sufficient
            && mean_magnitude >= cfg.coherent_magnitude_px
            && mean_magnitude > 2.0 * mean_uncertainty,
        insufficient: !sufficient,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::image_transform::Affine2D;
    use crate::vision::optical_flow::FlowPoint;

    fn cfg() -> ResidualFlowConfig {
        ResidualFlowConfig {
            min_valid_points: 2,
            uncertainty_floor_px: 0.05,
            coherent_magnitude_px: 0.3,
        }
    }

    fn field(dx: f32, dy: f32, n: usize) -> FlowField {
        let mut points = Vec::new();
        for i in 0..n {
            let x0 = 10.0 + i as f32 * 4.0;
            let y0 = 12.0;
            points.push(FlowPoint {
                x0,
                y0,
                x1: x0 + dx,
                y1: y0 + dy,
                status: PointStatus::Ok,
                fb_error: 0.05,
                min_eig: 0.01,
                uncertainty_px: 0.1,
            });
        }
        let n_pts = points.len();
        FlowField {
            points,
            stats: crate::vision::optical_flow::FlowStats {
                input_points: n_pts,
                ok: n_pts,
                rejected_fb: 0,
                rejected_inconsistent: 0,
                rejected_oob: 0,
                low_texture: 0,
                ransac_outliers: 0,
                median_dx: dx,
                median_dy: dy,
                mean_fb_error: 0.05,
            },
            pyramid_levels: 3,
            width: 100,
            height: 40,
        }
    }

    #[test]
    fn matching_model_leaves_a_small_residual() {
        let f = field(2.0, 0.0, 10);
        let model = ImageMotionModel::Affine(Affine2D {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 2.0,
            ty: 0.0,
        });
        let rf = compute(&f, &model, 0.0, &cfg());
        assert!(rf.stats.mean_magnitude < 1e-6);
        assert_eq!(rf.stats.retained_points, 10);
        assert!(rf.raw_flow_retained);
    }

    #[test]
    fn independent_motion_shows_up_as_a_coherent_residual() {
        let f = field(2.0, 0.0, 10);
        let model = ImageMotionModel::Affine(Affine2D::identity());
        let rf = compute(&f, &model, 0.0, &cfg());
        assert!((rf.stats.mean_magnitude - 2.0).abs() < 1e-5);
        assert!(rf.stats.coherent_fraction > 0.9);
    }

    #[test]
    fn observed_and_predicted_are_both_retained() {
        let f = field(1.0, 1.0, 4);
        let model = ImageMotionModel::Affine(Affine2D {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 0.5,
            ty: 0.5,
        });
        let rf = compute(&f, &model, 0.2, &cfg());
        for p in &rf.points {
            assert!((p.observed[0] - 1.0).abs() < 1e-6);
            assert!((p.predicted[0] - 0.5).abs() < 1e-6);
            assert!((p.residual[0] - 0.5).abs() < 1e-6);
            assert!(p.uncertainty_px >= 0.2);
        }
    }

    #[test]
    fn region_without_points_is_marked_insufficient() {
        let f = field(1.0, 0.0, 2);
        let model = ImageMotionModel::Affine(Affine2D::identity());
        let rf = compute(&f, &model, 0.0, &cfg());
        let seg = Segmentation {
            width: 100,
            height: 40,
            labels: vec![0; 4000],
            region_count: 1,
        };
        let rr = region_residual(&rf, &seg, 0, &cfg());
        assert_eq!(rr.valid, 2);
        assert!(!rr.insufficient);
        let rr2 = region_residual(&rf, &seg, 5, &cfg());
        assert!(rr2.insufficient);
    }
}
