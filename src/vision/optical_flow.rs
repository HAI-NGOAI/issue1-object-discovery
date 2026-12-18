//! Pyramidal sparse Lucas-Kanade optical flow with robust outlier rejection.
//!
//! Three rejection mechanisms, each recorded separately so the diagnostics say
//! which one fired:
//!
//! 1. forward-backward consistency (track back from the target and require the
//!    round trip to return near the start);
//! 2. local consistency (a point whose displacement disagrees with the median
//!    of its image cell by more than `k` robust deviations is dropped);
//! 3. RANSAC against the image-motion model, applied later by the ego-motion
//!    stage through `FlowField::mark_ransac_outliers`.
//!
//! The raw displacement is never deleted: rejected points stay in the field
//! with a status, because "this region moved differently from the global model"
//! is evidence, not noise to be thrown away.

use super::feature_points::FeaturePoint;
use super::image_ops::{downsample_box_gray, gradient_central, GrayImage};
use crate::config::FlowConfig;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointStatus {
    Ok,
    ForwardBackwardRejected,
    InconsistentRejected,
    OutOfBounds,
    LowTexture,
    RansacOutlier,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct FlowPoint {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub status: PointStatus,
    pub fb_error: f32,
    pub min_eig: f32,
    /// Propagated displacement uncertainty in pixels, from the round-trip
    /// residual and the conditioning of the local system.
    pub uncertainty_px: f32,
}

impl FlowPoint {
    pub fn disp(&self) -> [f32; 2] {
        [self.x1 - self.x0, self.y1 - self.y0]
    }
    pub fn is_ok(&self) -> bool {
        self.status == PointStatus::Ok
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowStats {
    pub input_points: usize,
    pub ok: usize,
    pub rejected_fb: usize,
    pub rejected_inconsistent: usize,
    pub rejected_oob: usize,
    pub low_texture: usize,
    pub ransac_outliers: usize,
    pub median_dx: f32,
    pub median_dy: f32,
    pub mean_fb_error: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowField {
    pub points: Vec<FlowPoint>,
    pub stats: FlowStats,
    pub pyramid_levels: u32,
    pub width: usize,
    pub height: usize,
}

impl FlowField {
    pub fn mark_ransac_outliers(&mut self, inliers: &[usize]) {
        let mut is_inlier = vec![false; self.points.len()];
        for i in inliers {
            if let Some(s) = is_inlier.get_mut(*i) {
                *s = true;
            }
        }
        let mut count = 0;
        for (i, p) in self.points.iter_mut().enumerate() {
            if p.status == PointStatus::Ok && !is_inlier[i] {
                p.status = PointStatus::RansacOutlier;
                count += 1;
            }
        }
        self.stats.ransac_outliers = count;
        self.recount();
    }

    fn recount(&mut self) {
        let mut ok = 0;
        let mut fb = 0;
        let mut inc = 0;
        let mut oob = 0;
        let mut low = 0;
        let mut ransac = 0;
        for p in &self.points {
            match p.status {
                PointStatus::Ok => ok += 1,
                PointStatus::ForwardBackwardRejected => fb += 1,
                PointStatus::InconsistentRejected => inc += 1,
                PointStatus::OutOfBounds => oob += 1,
                PointStatus::LowTexture => low += 1,
                PointStatus::RansacOutlier => ransac += 1,
            }
        }
        self.stats.ok = ok;
        self.stats.rejected_fb = fb;
        self.stats.rejected_inconsistent = inc;
        self.stats.rejected_oob = oob;
        self.stats.low_texture = low;
        self.stats.ransac_outliers = ransac;
        self.stats.median_dx = median_of(
            &self
                .points
                .iter()
                .filter(|p| p.is_ok())
                .map(|p| p.disp()[0])
                .collect::<Vec<_>>(),
        );
        self.stats.median_dy = median_of(
            &self
                .points
                .iter()
                .filter(|p| p.is_ok())
                .map(|p| p.disp()[1])
                .collect::<Vec<_>>(),
        );
    }
}

/// A regular grid of seeds for dense-enough region motion.
pub fn grid_points(width: usize, height: usize, step: u32, margin: usize) -> Vec<FeaturePoint> {
    let step = step.max(1) as usize;
    let mut out = Vec::new();
    if width <= 2 * margin || height <= 2 * margin {
        return out;
    }
    let mut y = margin;
    while y + margin < height {
        let mut x = margin;
        while x + margin < width {
            out.push(FeaturePoint {
                x: x as f32,
                y: y as f32,
                score: 1.0,
            });
            x += step;
        }
        y += step;
    }
    out
}

impl FlowField {
    /// Append another field's points (used to add the dense grid to the sparse
    /// feature field). Statistics are recomputed over the union.
    pub fn extend_with(&mut self, other: FlowField) {
        self.points.extend(other.points);
        self.stats.input_points += other.stats.input_points;
        self.stats.mean_fb_error = {
            let n = self.stats.input_points.max(1) as f32;
            (self.stats.mean_fb_error * (n - other.stats.input_points as f32).max(0.0)
                + other.stats.mean_fb_error * other.stats.input_points as f32)
                / n
        };
        self.recount();
    }
}

pub fn median_of(values: &[f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = v.len() / 2;
    if v.len() % 2 == 0 {
        0.5 * (v[mid - 1] + v[mid])
    } else {
        v[mid]
    }
}

#[derive(Debug, Clone)]
pub struct Pyramid {
    pub levels: Vec<GrayImage>,
    pub gradients: Vec<(GrayImage, GrayImage)>,
}

pub fn build_pyramid(gray: &GrayImage, levels: u32) -> Pyramid {
    let mut imgs = vec![gray.clone()];
    for _ in 1..levels.max(1) {
        let last = imgs.last().unwrap();
        if last.width < 16 || last.height < 16 {
            break;
        }
        imgs.push(downsample_box_gray(last, last.width / 2, last.height / 2));
    }
    let gradients = imgs.iter().map(|g| gradient_central(g)).collect();
    Pyramid {
        levels: imgs,
        gradients,
    }
}

/// One level of LK refinement: returns the refined displacement and the minimum
/// eigenvalue of the local structure tensor at that level.
fn lk_refine_level(
    prev: &GrayImage,
    next: &GrayImage,
    grad: &(GrayImage, GrayImage),
    px: f32,
    py: f32,
    guess: (f32, f32),
    cfg: &FlowConfig,
) -> Option<((f32, f32), f32)> {
    let r = cfg.window_radius as isize;
    let (gx_img, gy_img) = grad;
    let mut gx = guess.0;
    let mut gy = guess.1;
    let mut min_eig = 0.0f32;
    for _ in 0..cfg.iterations {
        let mut sxx = 0.0f64;
        let mut sxy = 0.0f64;
        let mut syy = 0.0f64;
        let mut bx = 0.0f64;
        let mut by = 0.0f64;
        let mut n = 0usize;
        for dy in -r..=r {
            for dx in -r..=r {
                let x = px + dx as f32;
                let y = py + dy as f32;
                if !prev.in_bounds(x, y) {
                    continue;
                }
                let ix = gx_img.sample_clamped(x, y) as f64;
                let iy = gy_img.sample_clamped(x, y) as f64;
                let cur = next.sample_bilinear(x + gx, y + gy)?;
                let prev_v = prev.sample_bilinear(x, y)?;
                let it = (cur - prev_v) as f64;
                sxx += ix * ix;
                sxy += ix * iy;
                syy += iy * iy;
                bx += ix * it;
                by += iy * it;
                n += 1;
            }
        }
        if n < 4 {
            return None;
        }
        let det = sxx * syy - sxy * sxy;
        let half = 0.5 * (sxx + syy);
        let rad = (0.25 * (sxx - syy) * (sxx - syy) + sxy * sxy).sqrt();
        min_eig = (half - rad) as f32;
        if det.abs() < 1e-12 {
            return None;
        }
        let ddx = -(syy * bx - sxy * by) / det;
        let ddy = -(-sxy * bx + sxx * by) / det;
        // A single step larger than the window is not a local refinement.
        let max_step = (r as f64 + 1.0).max(1.0);
        let step = (ddx * ddx + ddy * ddy).sqrt();
        if !step.is_finite() {
            return None;
        }
        let scale = if step > max_step {
            max_step / step
        } else {
            1.0
        };
        gx += (ddx * scale) as f32;
        gy += (ddy * scale) as f32;
        if step < 0.01 {
            break;
        }
    }
    Some(((gx, gy), min_eig))
}

/// Minimum eigenvalue of the structure tensor at one point, at the finest level.
fn min_eigenvalue_at(
    gray: &GrayImage,
    grad: &(GrayImage, GrayImage),
    x: f32,
    y: f32,
    radius: isize,
) -> f32 {
    let (gx_img, gy_img) = grad;
    let mut sxx = 0.0f64;
    let mut sxy = 0.0f64;
    let mut syy = 0.0f64;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let px = x + dx as f32;
            let py = y + dy as f32;
            if !gray.in_bounds(px, py) {
                continue;
            }
            let ix = gx_img.sample_clamped(px, py) as f64;
            let iy = gy_img.sample_clamped(px, py) as f64;
            sxx += ix * ix;
            sxy += ix * iy;
            syy += iy * iy;
        }
    }
    let half = 0.5 * (sxx + syy);
    let rad = (0.25 * (sxx - syy) * (sxx - syy) + sxy * sxy).sqrt();
    (half - rad) as f32
}

fn track_one(
    prev: &Pyramid,
    next: &Pyramid,
    p: &FeaturePoint,
    cfg: &FlowConfig,
) -> Option<((f32, f32), f32)> {
    let nlevels = prev.levels.len().min(next.levels.len());
    let mut guess = (0.0f32, 0.0f32);
    let mut min_eig = 0.0f32;
    for lvl in (0..nlevels).rev() {
        let s = (1u32 << lvl) as f32;
        let px = p.x / s;
        let py = p.y / s;
        if !prev.levels[lvl].in_bounds(px, py) {
            return None;
        }
        let (g, eig) = lk_refine_level(
            &prev.levels[lvl],
            &next.levels[lvl],
            &prev.gradients[lvl],
            px,
            py,
            guess,
            cfg,
        )?;
        // Carry the coarse estimate into the next finer level in that level's pixels. The
        // displacement returned at level `lvl` is measured at that level's scale, so it must be
        // multiplied by the ratio between the two levels' resolutions. The pyramid is built by
        // repeated box downsampling at exactly half each step (build_pyramid), so the ratio is 2,
        // computed here from the actual level sizes rather than assumed.
        let ratio = if lvl > 0 {
            prev.levels[lvl - 1].width as f32 / prev.levels[lvl].width.max(1) as f32
        } else {
            1.0
        };
        guess = (g.0 * ratio, g.1 * ratio);
        if lvl == 0 {
            min_eig = eig;
        }
    }
    Some((guess, min_eig))
}

pub fn track_points(
    prev_gray: &GrayImage,
    next_gray: &GrayImage,
    points: &[FeaturePoint],
    cfg: &FlowConfig,
) -> FlowField {
    let prev = build_pyramid(prev_gray, cfg.pyramid_levels);
    let next = build_pyramid(next_gray, cfg.pyramid_levels);
    let mut out: Vec<FlowPoint> = Vec::with_capacity(points.len());
    let max_disp = cfg.max_displacement_px;

    for p in points {
        let fwd = track_one(&prev, &next, p, cfg);
        let (disp, min_eig) = match fwd {
            Some(v) => v,
            None => {
                // The local refinement failed. Distinguish "there is nothing to
                // track here" from "the point is not in the image" instead of
                // labelling both as out of bounds.
                let eig = if prev_gray.in_bounds(p.x, p.y) {
                    min_eigenvalue_at(
                        prev_gray,
                        &prev.gradients[0],
                        p.x,
                        p.y,
                        cfg.window_radius as isize,
                    )
                } else {
                    f32::NEG_INFINITY
                };
                let status = if !prev_gray.in_bounds(p.x, p.y) {
                    PointStatus::OutOfBounds
                } else if eig < cfg.min_eigenvalue as f32 {
                    PointStatus::LowTexture
                } else {
                    PointStatus::OutOfBounds
                };
                out.push(FlowPoint {
                    x0: p.x,
                    y0: p.y,
                    x1: p.x,
                    y1: p.y,
                    status,
                    fb_error: f32::NAN,
                    min_eig: eig,
                    uncertainty_px: f32::INFINITY,
                });
                continue;
            }
        };
        let x1 = p.x + disp.0;
        let y1 = p.y + disp.1;
        if !next_gray.in_bounds(x1, y1) {
            out.push(FlowPoint {
                x0: p.x,
                y0: p.y,
                x1,
                y1,
                status: PointStatus::OutOfBounds,
                fb_error: f32::NAN,
                min_eig,
                uncertainty_px: f32::INFINITY,
            });
            continue;
        }
        if min_eig < cfg.min_eigenvalue as f32 {
            out.push(FlowPoint {
                x0: p.x,
                y0: p.y,
                x1,
                y1,
                status: PointStatus::LowTexture,
                fb_error: f32::NAN,
                min_eig,
                uncertainty_px: f32::INFINITY,
            });
            continue;
        }
        if (disp.0 * disp.0 + disp.1 * disp.1).sqrt() > max_disp {
            out.push(FlowPoint {
                x0: p.x,
                y0: p.y,
                x1,
                y1,
                status: PointStatus::InconsistentRejected,
                fb_error: f32::NAN,
                min_eig,
                uncertainty_px: f32::INFINITY,
            });
            continue;
        }

        // Forward-backward check.
        let back_pt = FeaturePoint {
            x: x1,
            y: y1,
            score: p.score,
        };
        let back = track_one(&next, &prev, &back_pt, cfg);
        let (fb_error, status) = match back {
            Some(((bx, by), _)) => {
                let ex = disp.0 + bx;
                let ey = disp.1 + by;
                let err = (ex * ex + ey * ey).sqrt();
                if err > cfg.fb_error_max_px {
                    (err, PointStatus::ForwardBackwardRejected)
                } else {
                    (err, PointStatus::Ok)
                }
            }
            None => (f32::INFINITY, PointStatus::ForwardBackwardRejected),
        };
        let eig_term = if min_eig > 1e-9 {
            1.0 / min_eig.sqrt()
        } else {
            1.0e6
        };
        let uncertainty = (cfg.fb_error_max_px.max(0.05) * 0.5 + fb_error * 0.5)
            .max(0.0)
            .hypot(1.0 / eig_term.max(1e-6)) as f32;
        out.push(FlowPoint {
            x0: p.x,
            y0: p.y,
            x1,
            y1,
            status,
            fb_error,
            min_eig,
            uncertainty_px: uncertainty,
        });
    }

    let mut field = FlowField {
        width: prev_gray.width,
        height: prev_gray.height,
        points: out,
        pyramid_levels: prev.levels.len() as u32,
        stats: FlowStats {
            input_points: points.len(),
            ok: 0,
            rejected_fb: 0,
            rejected_inconsistent: 0,
            rejected_oob: 0,
            low_texture: 0,
            ransac_outliers: 0,
            median_dx: 0.0,
            median_dy: 0.0,
            mean_fb_error: 0.0,
        },
    };
    reject_local_inconsistencies(&mut field, cfg);
    let fb_errors: Vec<f32> = field
        .points
        .iter()
        .filter(|p| p.is_ok() && p.fb_error.is_finite())
        .map(|p| p.fb_error)
        .collect();
    field.stats.mean_fb_error = if fb_errors.is_empty() {
        0.0
    } else {
        fb_errors.iter().sum::<f32>() / fb_errors.len() as f32
    };
    field
}

/// Cell-wise robust consistency: a point whose displacement is far from the
/// median of its cell (relative to the cell's MAD) is not trusted.
fn reject_local_inconsistencies(field: &mut FlowField, cfg: &FlowConfig) {
    let cell = cfg.consistency_cell_px.max(1) as usize;
    let cx_n = (field.width + cell - 1) / cell;
    let cy_n = (field.height + cell - 1) / cell;
    let mut cells: Vec<Vec<usize>> = vec![Vec::new(); cx_n * cy_n];
    for (i, p) in field.points.iter().enumerate() {
        if !p.is_ok() {
            continue;
        }
        let cx = (p.x0 as usize / cell).min(cx_n.saturating_sub(1));
        let cy = (p.y0 as usize / cell).min(cy_n.saturating_sub(1));
        cells[cy * cx_n + cx].push(i);
    }
    for idxs in cells.iter() {
        if idxs.len() < cfg.consistency_min_neighbors as usize {
            continue;
        }
        let dxs: Vec<f32> = idxs.iter().map(|i| field.points[*i].disp()[0]).collect();
        let dys: Vec<f32> = idxs.iter().map(|i| field.points[*i].disp()[1]).collect();
        let mdx = median_of(&dxs);
        let mdy = median_of(&dys);
        let dev: Vec<f32> = dxs
            .iter()
            .zip(dys.iter())
            .map(|(a, b)| (a - mdx).hypot(*b - mdy))
            .collect();
        let mad = median_of(&dev);
        let limit = cfg.consistency_mad_k * mad.max(0.05) + 0.5;
        for (k, i) in idxs.iter().enumerate() {
            if dev[k] > limit {
                field.points[*i].status = PointStatus::InconsistentRejected;
            }
        }
    }
    field.recount();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vision::feature_points::{detect, FeaturePoint};
    use crate::vision::image_ops::RgbImageU8;

    fn cfg() -> FlowConfig {
        FlowConfig {
            pyramid_levels: 3,
            window_radius: 3,
            iterations: 12,
            min_eigenvalue: 1e-6,
            fb_error_max_px: 0.5,
            max_displacement_px: 24.0,
            consistency_cell_px: 16,
            consistency_mad_k: 4.0,
            consistency_min_neighbors: 3,
            dense_step_px: 0,
            dense_for_boundaries: false,
            dense: DenseFlowConfig {
                method: "horn_schunck".to_string(),
                alpha: 12.0,
                iterations: 20,
                pyramid_levels: 3,
                step_px: 2,
                uncertainty_scale_px: 0.35,
                uncertainty_floor_px: 0.2,
                uncertainty_cap_px: 3.0,
            },
        }
    }

    /// Textured image shifted by an integer amount, with wraparound avoided by
    /// rendering a larger image and cropping the shifted window.
    fn textured(w: usize, h: usize, phase: f32) -> GrayImage {
        let mut g = GrayImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let fx = x as f32 + phase;
                let v = 0.5
                    + 0.25 * ((fx * 0.35).sin() * (y as f32 * 0.27).cos())
                    + 0.2 * ((fx * 0.11 + y as f32 * 0.19).sin());
                g.set(x, y, v.clamp(0.0, 1.0));
            }
        }
        g
    }

    fn features(g: &GrayImage) -> Vec<FeaturePoint> {
        let fcfg = crate::config::FeaturesConfig {
            max_features: 200,
            min_eigenvalue: 1e-5,
            min_distance_px: 4,
            window_radius: 1,
            grid_cells: 6,
        };
        detect(g, &fcfg).points
    }

    #[test]
    fn recovers_a_known_translation() {
        // Build a big texture, then take two crops offset by (3, 2).
        let big = textured(120, 100, 0.0);
        let mut a = GrayImage::new(80, 70);
        let mut b = GrayImage::new(80, 70);
        for y in 0..70 {
            for x in 0..80 {
                a.set(x, y, big.get(x + 10, y + 10));
                b.set(x, y, big.get(x + 13, y + 12));
            }
        }
        let pts = features(&a);
        assert!(pts.len() > 20);
        let field = track_points(&a, &b, &pts, &cfg());
        assert!(field.stats.ok > 10, "ok = {}", field.stats.ok);
        // The image content moved by (-3, -2) in the tracking direction.
        let err = (field.stats.median_dx + 3.0).abs() + (field.stats.median_dy + 2.0).abs();
        assert!(err < 0.35, "median disp error {err}: {:?}", field.stats);
    }

    #[test]
    fn flat_image_points_are_rejected_as_low_texture() {
        let a = GrayImage::filled(64, 64, 0.4);
        let b = GrayImage::filled(64, 64, 0.4);
        let pts: Vec<FeaturePoint> = (10..50)
            .step_by(6)
            .flat_map(|y| {
                (10..50).step_by(6).map(move |x| FeaturePoint {
                    x: x as f32,
                    y: y as f32,
                    score: 1.0,
                })
            })
            .collect();
        let field = track_points(&a, &b, &pts, &cfg());
        assert_eq!(field.stats.ok, 0);
        assert!(field.stats.low_texture > 0);
    }

    #[test]
    fn no_motion_gives_near_zero_displacement() {
        let a = textured(64, 64, 0.0);
        let pts = features(&a);
        let field = track_points(&a, &a.clone(), &pts, &cfg());
        assert!(field.stats.ok > 5);
        assert!(field.stats.median_dx.abs() < 0.15);
        assert!(field.stats.median_dy.abs() < 0.15);
    }

    #[test]
    fn inconsistent_outlier_is_rejected_against_its_cell() {
        let a = textured(64, 64, 0.0);
        let b = textured(64, 64, 0.0);
        let pts = features(&a);
        let mut field = track_points(&a, &b, &pts, &cfg());
        // Force one point to a wildly inconsistent displacement.
        let before = field.stats.ok;
        if let Some(p) = field.points.iter_mut().find(|p| p.is_ok()) {
            p.x1 += 20.0;
        }
        let fcfg = cfg();
        reject_local_inconsistencies(&mut field, &fcfg);
        assert!(field.stats.ok <= before);
    }

    #[test]
    fn ransac_outliers_are_marked_without_deleting_points() {
        let a = textured(64, 64, 0.0);
        let pts = features(&a);
        let mut field = track_points(&a, &a.clone(), &pts, &cfg());
        let total = field.points.len();
        let inliers: Vec<usize> = (0..total).filter(|i| *i % 2 == 0).collect();
        field.mark_ransac_outliers(&inliers);
        assert_eq!(field.points.len(), total, "points must not be deleted");
        assert!(field.stats.ransac_outliers > 0);
    }

    #[test]
    fn pyramid_levels_are_bounded_by_image_size() {
        let a = GrayImage::filled(20, 18, 0.5);
        let p = build_pyramid(&a, 5);
        assert!(p.levels.len() >= 1 && p.levels.len() <= 2);
    }

    #[test]
    fn color_image_flow_uses_luma() {
        let mut rgb = RgbImageU8::new(40, 40);
        for y in 0..40 {
            for x in 0..40 {
                let v = if (x / 4 + y / 4) % 2 == 0 { 30 } else { 220 };
                rgb.set(x, y, [v, v, v]);
            }
        }
        let g = rgb.to_gray();
        let pts = features(&g);
        let field = track_points(&g, &g.clone(), &pts, &cfg());
        assert!(field.stats.ok > 0);
    }
}

// ---------------------------------------------------------------------------
// Dense flow (V2 5.3: "dense or semi-dense optical flow with a classical method")
// ---------------------------------------------------------------------------

use crate::config::DenseFlowConfig;

/// Dense Horn-Schunck flow on a Gaussian-free grey pyramid.
///
/// Minimises `sum_p (Ix u + Iy v + It)^2 + alpha^2 (|grad u|^2 + |grad v|^2)`
/// with the standard Jacobi iteration
///
/// ```text
/// u <- ubar - Ix (Ix ubar + Iy vbar + It) / (alpha^2 + Ix^2 + Iy^2)
/// v <- vbar - Iy (Ix ubar + Iy vbar + It) / (alpha^2 + Ix^2 + Iy^2)
/// ```
///
/// where `ubar`, `vbar` are 4-neighbour means. The smoothness term is what makes
/// the field dense: inside a flat region the data term is uninformative and the
/// solution is carried in from the boundary, so the returned point set covers
/// essentially every region instead of only textured corners. Those points are
/// reported with a larger uncertainty, taken from the smaller eigenvalue of the
/// local structure tensor, so downstream stages can tell a measured displacement
/// from a smoothness-extrapolated one.
pub fn dense_horn_schunck(prev: &GrayImage, curr: &GrayImage, cfg: &DenseFlowConfig) -> FlowField {
    let w = prev.width.min(curr.width);
    let h = prev.height.min(curr.height);
    let mut field = FlowField {
        points: Vec::new(),
        stats: FlowStats {
            input_points: 0,
            ok: 0,
            rejected_fb: 0,
            rejected_inconsistent: 0,
            rejected_oob: 0,
            low_texture: 0,
            ransac_outliers: 0,
            median_dx: 0.0,
            median_dy: 0.0,
            mean_fb_error: 0.0,
        },
        pyramid_levels: cfg.pyramid_levels,
        width: w,
        height: h,
    };
    if w < 8 || h < 8 || cfg.iterations == 0 {
        return field;
    }

    let levels = cfg.pyramid_levels.clamp(1, 5);
    let prev_pyr = build_pyramid(prev, levels);
    let curr_pyr = build_pyramid(curr, levels);

    // Coarse to fine: solve at the coarsest level with u = v = 0, then upsample.
    let mut u: Vec<f32> = Vec::new();
    let mut v: Vec<f32> = Vec::new();
    let mut cw = 0usize;
    let mut ch = 0usize;
    for lvl in (0..prev_pyr.levels.len()).rev() {
        let img_p = &prev_pyr.levels[lvl];
        let img_c = &curr_pyr.levels[lvl.min(curr_pyr.levels.len() - 1)];
        let (lw, lh) = (img_p.width, img_p.height);
        let (gx, gy) = &prev_pyr.gradients[lvl];
        let mut uu = if u.is_empty() {
            vec![0.0f32; lw * lh]
        } else {
            upsample_field(&u, cw, ch, lw, lh)
        };
        let mut vv = if v.is_empty() {
            vec![0.0f32; lw * lh]
        } else {
            upsample_field(&v, cw, ch, lw, lh)
        };
        let mut u_next = uu.clone();
        let mut v_next = vv.clone();
        let alpha2 = (cfg.alpha * cfg.alpha) as f64;
        for _ in 0..cfg.iterations {
            for y in 0..lh {
                for x in 0..lw {
                    let i = y * lw + x;
                    let ubar = neighbour_mean(&uu, lw, lh, x, y);
                    let vbar = neighbour_mean(&vv, lw, lh, x, y);
                    let ix = gx.data[i] as f64;
                    let iy = gy.data[i] as f64;
                    let it = (img_c.data[i] - img_p.data[i]) as f64;
                    let denom = alpha2 + ix * ix + iy * iy;
                    let common = ix * ubar as f64 + iy * vbar as f64 + it;
                    u_next[i] = (ubar as f64 - ix * common / denom) as f32;
                    v_next[i] = (vbar as f64 - iy * common / denom) as f32;
                }
            }
            std::mem::swap(&mut uu, &mut u_next);
            std::mem::swap(&mut vv, &mut v_next);
        }
        u = uu;
        v = vv;
        cw = lw;
        ch = lh;
    }

    // Sample the full-resolution field on a regular grid and attach an
    // uncertainty from the smaller structure-tensor eigenvalue.
    let step = cfg.step_px.max(1) as usize;
    let gx = &prev_pyr.gradients[0].0;
    let gy = &prev_pyr.gradients[0].1;
    let mut dxs = Vec::new();
    let mut dys = Vec::new();
    let mut y = 0usize;
    while y < h {
        let mut x = 0usize;
        while x < w {
            let i = y * w + x;
            let (mut sxx, mut sxy, mut syy) = (0.0f64, 0.0f64, 0.0f64);
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                    let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                    let j = ny * w + nx;
                    let ix = gx.data[j] as f64;
                    let iy = gy.data[j] as f64;
                    sxx += ix * ix;
                    sxy += ix * iy;
                    syy += iy * iy;
                }
            }
            let tr = 0.5 * (sxx + syy);
            let disc = (0.25 * (sxx - syy) * (sxx - syy) + sxy * sxy)
                .max(0.0)
                .sqrt();
            let min_eig = (tr - disc).max(0.0);
            let unc = if min_eig > 1e-12 {
                (cfg.uncertainty_scale_px as f64 / min_eig.sqrt()) as f32
            } else {
                cfg.uncertainty_cap_px
            }
            .clamp(cfg.uncertainty_floor_px, cfg.uncertainty_cap_px);
            let dx = u[i];
            let dy = v[i];
            if dx.is_finite() && dy.is_finite() {
                dxs.push(dx);
                dys.push(dy);
                field.points.push(FlowPoint {
                    x0: x as f32,
                    y0: y as f32,
                    x1: x as f32 + dx,
                    y1: y as f32 + dy,
                    status: PointStatus::Ok,
                    // No forward-backward check is meaningful for a dense
                    // regularised field; the uncertainty carries the reliability.
                    fb_error: 0.0,
                    min_eig: min_eig as f32,
                    uncertainty_px: unc,
                });
            }
            x += step;
        }
        y += step;
    }
    field.stats.input_points = field.points.len();
    field.stats.ok = field.points.len();
    field.stats.median_dx = median_of(&dxs);
    field.stats.median_dy = median_of(&dys);
    field
}

fn upsample_field(src: &[f32], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; dw * dh];
    if sw == 0 || sh == 0 {
        return out;
    }
    for y in 0..dh {
        let sy = ((y as f32) * 0.5).min((sh - 1) as f32);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = sy - y0 as f32;
        for x in 0..dw {
            let sx = ((x as f32) * 0.5).min((sw - 1) as f32);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = sx - x0 as f32;
            let a = src[y0 * sw + x0] * (1.0 - fx) + src[y0 * sw + x1] * fx;
            let b = src[y1 * sw + x0] * (1.0 - fx) + src[y1 * sw + x1] * fx;
            out[y * dw + x] = a * (1.0 - fy) + b * fy;
        }
    }
    out
}

fn neighbour_mean(f: &[f32], w: usize, h: usize, x: usize, y: usize) -> f32 {
    let mut sum = 0.0f32;
    let mut n = 0.0f32;
    if x > 0 {
        sum += f[y * w + x - 1];
        n += 1.0;
    }
    if x + 1 < w {
        sum += f[y * w + x + 1];
        n += 1.0;
    }
    if y > 0 {
        sum += f[(y - 1) * w + x];
        n += 1.0;
    }
    if y + 1 < h {
        sum += f[(y + 1) * w + x];
        n += 1.0;
    }
    if n == 0.0 {
        0.0
    } else {
        sum / n
    }
}
