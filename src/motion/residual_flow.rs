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
        // RansacOutlier points are *included*: a point that tracks well but
        // disagrees with the global image-motion model is exactly the local motion
        // evidence a region residual exists to carry. Excluding them discarded the
        // independently moving structure and left every region reading ~0.
        let usable = matches!(p.status, PointStatus::Ok | PointStatus::RansacOutlier);
        if !usable || !p.magnitude.is_finite() {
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
            boundary_min_samples: 4,
            boundary_offset_px: 3.0,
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

// ---------------------------------------------------------------------------
// Boundary-normal residual differences (merge evidence)
// ---------------------------------------------------------------------------

/// Residual motion either side of the boundary two adjacent regions share, and
/// the component of their difference normal to that boundary.
///
/// Comparing per-region mean residuals cannot tell "same unit" from "different
/// units": inside a rigid unit every region has the same mean, and two units
/// moving together also have nearly the same mean. What separates them is the
/// motion difference *across the boundary they share*, projected on that
/// boundary's normal: no relative motion across the boundary is evidence for one
/// unit, relative motion across it is evidence for a unit boundary.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BoundaryResidual {
    pub a: u32,
    pub b: u32,
    /// Unit normal of the shared boundary, pointing from `a` towards `b`.
    pub normal: [f32; 2],
    pub mean_a: [f32; 2],
    pub mean_b: [f32; 2],
    /// `(mean_b - mean_a) . normal`, positive when `b` moves towards `a`.
    pub across_normal: f32,
    /// Combined uncertainty of the two side estimates, in pixels.
    pub uncertainty_px: f32,
    pub samples_a: usize,
    pub samples_b: usize,
}

/// Dense residual lookup: nearest measured point within `radius` pixels.
struct ResidualMap<'a> {
    width: usize,
    height: usize,
    field: &'a ResidualFlowField,
    grid: Vec<Vec<usize>>,
    cell: f32,
}

impl<'a> ResidualMap<'a> {
    fn build(field: &'a ResidualFlowField, width: usize, height: usize, cell: f32) -> Self {
        let cols = ((width as f32 / cell).ceil() as usize).max(1);
        let rows = ((height as f32 / cell).ceil() as usize).max(1);
        let mut grid = vec![Vec::new(); cols * rows];
        for (i, p) in field.points.iter().enumerate() {
            if p.status != PointStatus::Ok || !p.magnitude.is_finite() {
                continue;
            }
            let cx = ((p.x as f32 / cell).floor() as isize).clamp(0, cols as isize - 1) as usize;
            let cy = ((p.y as f32 / cell).floor() as isize).clamp(0, rows as isize - 1) as usize;
            grid[cy * cols + cx].push(i);
        }
        Self {
            width,
            height,
            field,
            grid,
            cell,
        }
    }

    fn at(&self, x: usize, y: usize, radius: f32) -> Option<(&'a PointResidual, f32)> {
        let cols = ((self.width as f32 / self.cell).ceil() as usize).max(1);
        let rows = ((self.height as f32 / self.cell).ceil() as usize).max(1);
        let cx = ((x as f32 / self.cell).floor() as isize).clamp(0, cols as isize - 1) as usize;
        let cy = ((y as f32 / self.cell).floor() as isize).clamp(0, rows as isize - 1) as usize;
        let mut best: Option<(&PointResidual, f32)> = None;
        let span = (radius / self.cell).ceil() as isize + 1;
        for gy in (cy as isize - span).max(0)..=(cy as isize + span).min(rows as isize - 1) {
            for gx in (cx as isize - span).max(0)..=(cx as isize + span).min(cols as isize - 1) {
                for idx in &self.grid[gy as usize * cols + gx as usize] {
                    let p = &self.field.points[*idx];
                    let dx = p.x - x as f32;
                    let dy = p.y - y as f32;
                    let d = (dx * dx + dy * dy).sqrt();
                    if d <= radius && best.as_ref().map(|b| d < b.1).unwrap_or(true) {
                        best = Some((p, d));
                    }
                }
            }
        }
        best
    }
}

/// Residual difference across every shared boundary, normal to it.
pub fn boundary_residuals(
    field: &ResidualFlowField,
    seg: &Segmentation,
    cfg: &ResidualFlowConfig,
) -> Vec<BoundaryResidual> {
    let (w, h) = (seg.width, seg.height);
    let map = ResidualMap::build(field, w, h, 2.0);
    // Accumulate per unordered region pair.
    let mut acc: std::collections::HashMap<
        (u32, u32),
        (f32, f32, f32, f32, f32, f32, usize, usize),
    > = std::collections::HashMap::new();
    for y in 0..h {
        for x in 0..w {
            let a = seg.label_at(x, y);
            // Right and down neighbours only, so each boundary is visited once.
            for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                if nx >= w || ny >= h {
                    continue;
                }
                let b = seg.label_at(nx, ny);
                if a == b {
                    continue;
                }
                // Boundary normal from the pixel step that crossed the boundary.
                let mut n = [nx as f32 - x as f32, ny as f32 - y as f32];
                let len = (n[0] * n[0] + n[1] * n[1]).sqrt().max(1e-6);
                n = [n[0] / len, n[1] / len];
                // Sample each side `boundary_offset_px` away from the boundary,
                // inside its own region. Sampling the boundary pixel itself makes
                // both sides resolve to the same smoothed field point and reports
                // a difference of zero however the regions move.
                let off = cfg.boundary_offset_px;
                let sx = (x as f32 - n[0] * off).round();
                let sy = (y as f32 - n[1] * off).round();
                let tx = (nx as f32 + n[0] * off).round();
                let ty = (ny as f32 + n[1] * off).round();
                if sx < 0.0 || sy < 0.0 || tx < 0.0 || ty < 0.0 {
                    continue;
                }
                let (sx, sy, tx, ty) = (sx as usize, sy as usize, tx as usize, ty as usize);
                if sx >= w || sy >= h || tx >= w || ty >= h {
                    continue;
                }
                let (ra, rb) = match (map.at(sx, sy, 2.0), map.at(tx, ty, 2.0)) {
                    (Some((pa, _)), Some((pb, _))) => (pa, pb),
                    _ => continue,
                };
                let key = if a < b { (a, b) } else { (b, a) };
                let sign = if a < b { 1.0 } else { -1.0 };
                let entry = acc
                    .entry(key)
                    .or_insert((0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0));
                // (sum_nx, sum_ny, sum_a_x, sum_a_y, sum_b_x, sum_b_y, n_a, n_b)
                entry.0 += n[0] * sign;
                entry.1 += n[1] * sign;
                let (first, second) = if a < b { (ra, rb) } else { (rb, ra) };
                entry.2 += first.residual[0];
                entry.3 += first.residual[1];
                entry.4 += second.residual[0];
                entry.5 += second.residual[1];
                entry.6 += 1;
                entry.7 += 1;
            }
        }
    }
    let mut out = Vec::new();
    for ((a, b), (snx, sny, sax, say, sbx, sby, na, nb)) in acc {
        if na < cfg.boundary_min_samples as usize || nb < cfg.boundary_min_samples as usize {
            continue;
        }
        let na_f = na as f32;
        let nb_f = nb as f32;
        let normal = {
            let len = (snx * snx + sny * sny).sqrt().max(1e-6);
            [snx / len, sny / len]
        };
        let mean_a = [sax / na_f, say / na_f];
        let mean_b = [sbx / nb_f, sby / nb_f];
        let across = (mean_b[0] - mean_a[0]) * normal[0] + (mean_b[1] - mean_a[1]) * normal[1];
        // Uncertainty of the difference of two means, floored so a zero-variance
        // boundary is not treated as infinitely certain.
        let unc_a = cfg.uncertainty_floor_px / na_f.sqrt();
        let unc_b = cfg.uncertainty_floor_px / nb_f.sqrt();
        out.push(BoundaryResidual {
            a,
            b,
            normal,
            mean_a,
            mean_b,
            across_normal: across,
            uncertainty_px: (unc_a * unc_a + unc_b * unc_b).sqrt(),
            samples_a: na,
            samples_b: nb,
        });
    }
    out.sort_by(|x, y| (x.a, x.b).cmp(&(y.a, y.b)));
    out
}

#[cfg(test)]
mod boundary_tests {
    use super::*;
    use crate::vision::oversegmentation::Segmentation;

    fn cfg() -> ResidualFlowConfig {
        ResidualFlowConfig {
            min_valid_points: 2,
            uncertainty_floor_px: 0.05,
            coherent_magnitude_px: 0.35,
            boundary_min_samples: 4,
            boundary_offset_px: 3.0,
        }
    }

    /// Two regions side by side, region 0 moving +1 px and region 1 moving 0 px.
    /// The statistic must report the step across the boundary, normal to it.
    #[test]
    fn a_motion_step_across_a_boundary_is_measured() {
        let (w, h) = (40usize, 20usize);
        let mut seg = Segmentation {
            width: w,
            height: h,
            labels: vec![0u32; w * h],
            region_count: 2,
        };
        for y in 0..h {
            for x in 0..w {
                seg.labels[y * w + x] = if x < w / 2 { 0 } else { 1 };
            }
        }
        let mut field = ResidualFlowField {
            points: Vec::new(),
            stats: ResidualStats {
                model_kind: "test".to_string(),
                model_rms_px: 0.0,
                count: 0,
                mean_magnitude: 0.0,
                p95_magnitude: 0.0,
                max_magnitude: 0.0,
                coherent_points: 0,
                coherent_fraction: 0.0,
                mean_uncertainty_px: 0.05,
                retained_points: 0,
            },
            raw_flow_retained: true,
        };
        for y in 0..h {
            for x in 0..w {
                let vx = if x < w / 2 { 1.0f32 } else { 0.0 };
                field.points.push(PointResidual {
                    x: x as f32,
                    y: y as f32,
                    observed: [vx, 0.0],
                    predicted: [0.0, 0.0],
                    residual: [vx, 0.0],
                    magnitude: vx.abs(),
                    uncertainty_px: 0.05,
                    status: PointStatus::Ok,
                });
            }
        }
        let out = boundary_residuals(&field, &seg, &cfg());
        assert_eq!(out.len(), 1, "one boundary expected, got {}", out.len());
        let b = out[0];
        assert_eq!((b.a, b.b), (0, 1));
        // Region 0 moves +1 px, region 1 is static, so the difference across the
        // boundary is about 1 px whatever the normal's sign.
        assert!(
            b.across_normal.abs() > 0.5,
            "expected a measured step, got {}",
            b.across_normal
        );
    }
}
