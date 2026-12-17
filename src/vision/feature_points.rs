//! Feature points for sparse motion estimation.
//!
//! Shi-Tomasi (minimum eigenvalue of the windowed structure tensor) on the
//! working-scale gray image, with a spatial-spread cap. Deterministic: the
//! candidate list is sorted by a total order and the non-maximum suppression
//! runs in that order.

use super::image_ops::{gradient_sobel, GrayImage};
use crate::config::FeaturesConfig;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct FeaturePoint {
    pub x: f32,
    pub y: f32,
    /// Minimum eigenvalue of the windowed structure tensor.
    pub score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeatureSet {
    pub points: Vec<FeaturePoint>,
    pub candidates: usize,
    pub kept: usize,
    pub cap_hit: bool,
    pub per_cell_cap: usize,
    pub cells_x: usize,
    pub cells_y: usize,
}

pub fn detect(gray: &GrayImage, cfg: &FeaturesConfig) -> FeatureSet {
    let w = gray.width;
    let h = gray.height;
    let r = cfg.window_radius as isize;
    let (gx, gy) = gradient_sobel(gray);
    let border = (r + 1) as usize;

    let mut candidates: Vec<FeaturePoint> = Vec::new();
    for y in border..h.saturating_sub(border) {
        for x in border..w.saturating_sub(border) {
            let mut sxx = 0.0f32;
            let mut sxy = 0.0f32;
            let mut syy = 0.0f32;
            for dy in -r..=r {
                for dx in -r..=r {
                    let xx = (x as isize + dx) as usize;
                    let yy = (y as isize + dy) as usize;
                    let ix = gx.get(xx, yy);
                    let iy = gy.get(xx, yy);
                    sxx += ix * ix;
                    sxy += ix * iy;
                    syy += iy * iy;
                }
            }
            let half = 0.5 * (sxx + syy);
            let rad = (0.25 * (sxx - syy) * (sxx - syy) + sxy * sxy).sqrt();
            let min_eig = half - rad;
            if min_eig as f64 >= cfg.min_eigenvalue {
                candidates.push(FeaturePoint {
                    x: x as f32,
                    y: y as f32,
                    score: min_eig,
                });
            }
        }
    }

    let candidate_count = candidates.len();
    // Total order: score desc, then y asc, then x asc.
    candidates.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal))
            .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });

    let cells = cfg.grid_cells.max(1) as usize;
    let per_cell_cap = ((cfg.max_features as usize) + cells * cells - 1) / (cells * cells);
    let min_d2 = (cfg.min_distance_px * cfg.min_distance_px) as f32;
    let mut cell_counts = vec![0usize; cells * cells];
    let mut kept: Vec<FeaturePoint> = Vec::new();
    let mut cap_hit = false;

    let cell_of = |p: &FeaturePoint| -> usize {
        let cx = ((p.x as usize) * cells / w.max(1)).min(cells - 1);
        let cy = ((p.y as usize) * cells / h.max(1)).min(cells - 1);
        cy * cells + cx
    };

    for pass in 0..2 {
        for p in candidates.iter() {
            if kept.len() >= cfg.max_features as usize {
                cap_hit = true;
                break;
            }
            if kept.iter().any(|q| {
                let dx = q.x - p.x;
                let dy = q.y - p.y;
                dx * dx + dy * dy < min_d2
            }) {
                continue;
            }
            if pass == 0 {
                let c = cell_of(p);
                if cell_counts[c] >= per_cell_cap {
                    continue;
                }
                cell_counts[c] += 1;
            }
            kept.push(*p);
        }
        if kept.len() >= cfg.max_features as usize || kept.len() >= candidates.len() {
            break;
        }
    }

    if kept.len() > cfg.max_features as usize {
        kept.truncate(cfg.max_features as usize);
        cap_hit = true;
    }
    // Final canonical order for downstream determinism: y then x.
    kept.sort_by(|a, b| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });

    FeatureSet {
        kept: kept.len(),
        points: kept,
        candidates: candidate_count,
        cap_hit,
        per_cell_cap,
        cells_x: cells,
        cells_y: cells,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> FeaturesConfig {
        FeaturesConfig {
            max_features: 100,
            min_eigenvalue: 1e-4,
            min_distance_px: 3,
            window_radius: 1,
            grid_cells: 4,
        }
    }

    fn checkerboard(w: usize, h: usize, cell: usize) -> GrayImage {
        let mut g = GrayImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let v = if ((x / cell) + (y / cell)) % 2 == 0 {
                    0.1
                } else {
                    0.9
                };
                g.set(x, y, v);
            }
        }
        g
    }

    #[test]
    fn flat_image_has_no_features() {
        let g = GrayImage::filled(32, 32, 0.5);
        let f = detect(&g, &cfg());
        assert_eq!(f.points.len(), 0);
    }

    #[test]
    fn corners_are_found_and_respect_min_distance() {
        let g = checkerboard(48, 48, 8);
        let f = detect(&g, &cfg());
        assert!(f.points.len() >= 8, "found {}", f.points.len());
        for i in 0..f.points.len() {
            for j in (i + 1)..f.points.len() {
                let dx = f.points[i].x - f.points[j].x;
                let dy = f.points[i].y - f.points[j].y;
                assert!(
                    dx * dx + dy * dy >= 9.0,
                    "points closer than min_distance: {} {}",
                    i,
                    j
                );
            }
        }
    }

    #[test]
    fn max_features_cap_is_reported() {
        let g = checkerboard(64, 64, 4);
        let mut c = cfg();
        c.max_features = 5;
        let f = detect(&g, &c);
        assert!(f.points.len() <= 5);
        assert!(f.cap_hit);
    }

    #[test]
    fn detection_is_deterministic() {
        let g = checkerboard(40, 40, 5);
        let a = detect(&g, &cfg());
        let b = detect(&g, &cfg());
        assert_eq!(a.points.len(), b.points.len());
        for (p, q) in a.points.iter().zip(b.points.iter()) {
            assert_eq!(p.x, q.x);
            assert_eq!(p.y, q.y);
        }
    }
}
