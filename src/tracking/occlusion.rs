//! Occlusion bookkeeping.
//!
//! A track that is not matched this frame is not automatically dead. If its
//! motion-compensated footprint lands on another region, the evidence is
//! "something is in front of it", which is different from "it stopped
//! existing". Reappearance later is then an association decision that may stay
//! ambiguous.

use crate::geometry::image_transform::ImageMotionModel;
use crate::vision::oversegmentation::Segmentation;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcclusionEvidence {
    pub covering_region: Option<u32>,
    pub covered_fraction: f32,
    pub predicted_centroid: [f64; 2],
    pub predicted_pixels: usize,
    pub predicted_pixels_in_frame: usize,
    pub reason: String,
}

/// Where a previous region's pixels land under the estimated image motion.
pub fn predict_pixels(
    pixels: &[(u32, u32)],
    model: Option<&ImageMotionModel>,
    width: usize,
    height: usize,
) -> (Vec<(u32, u32)>, [f64; 2], usize) {
    let mut out = Vec::with_capacity(pixels.len());
    let mut sx = 0.0;
    let mut sy = 0.0;
    let mut in_frame = 0usize;
    for (x, y) in pixels {
        let (px, py) = match model {
            Some(m) => m
                .apply(*x as f64, *y as f64)
                .unwrap_or((*x as f64, *y as f64)),
            None => (*x as f64, *y as f64),
        };
        if !px.is_finite() || !py.is_finite() {
            continue;
        }
        let ix = px.round();
        let iy = py.round();
        if ix < 0.0 || iy < 0.0 || ix >= width as f64 || iy >= height as f64 {
            continue;
        }
        out.push((ix as u32, iy as u32));
        sx += px;
        sy += py;
        in_frame += 1;
    }
    let n = out.len().max(1) as f64;
    (out, [sx / n, sy / n], in_frame)
}

/// How many predicted pixels fall into each current region.
pub fn coverage_counts(predicted: &[(u32, u32)], seg: &Segmentation) -> Vec<usize> {
    let mut counts = vec![0usize; seg.region_count];
    for (x, y) in predicted {
        if (*x as usize) < seg.width && (*y as usize) < seg.height {
            let l = seg.label_at(*x as usize, *y as usize) as usize;
            if l < counts.len() {
                counts[l] += 1;
            }
        }
    }
    counts
}

/// The region that covers most of a predicted footprint, if it covers at least
/// `threshold` of it.
pub fn dominant_cover(counts: &[usize], total: usize, threshold: f32) -> Option<(u32, f32)> {
    if total == 0 {
        return None;
    }
    let mut best = (0usize, 0usize);
    for (i, c) in counts.iter().enumerate() {
        if *c > best.1 {
            best = (i, *c);
        }
    }
    let frac = best.1 as f32 / total as f32;
    if frac >= threshold {
        Some((best.0 as u32, frac))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::image_transform::Affine2D;

    fn seg_three_columns() -> Segmentation {
        let w = 12;
        let h = 4;
        let mut labels = vec![0u32; w * h];
        for y in 0..h {
            for x in 0..w {
                labels[y * w + x] = (x / 4) as u32;
            }
        }
        Segmentation {
            width: w,
            height: h,
            labels,
            region_count: 3,
        }
    }

    #[test]
    fn predicted_pixels_shift_with_the_model() {
        let pixels: Vec<(u32, u32)> = (0..4).map(|y| (1, y)).collect();
        let model = ImageMotionModel::Affine(Affine2D {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 5.0,
            ty: 0.0,
        });
        let (mapped, centroid, in_frame) = predict_pixels(&pixels, Some(&model), 12, 4);
        assert_eq!(in_frame, 4);
        assert!(mapped.iter().all(|(x, _)| *x == 6));
        assert!((centroid[0] - 6.0).abs() < 1e-9);
    }

    #[test]
    fn pixels_leaving_the_frame_are_dropped() {
        let pixels: Vec<(u32, u32)> = (0..4).map(|y| (10, y)).collect();
        let model = ImageMotionModel::Affine(Affine2D {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 20.0,
            ty: 0.0,
        });
        let (mapped, _, in_frame) = predict_pixels(&pixels, Some(&model), 12, 4);
        assert_eq!(in_frame, 0);
        assert!(mapped.is_empty());
    }

    #[test]
    fn coverage_counts_and_dominant_cover() {
        let seg = seg_three_columns();
        let pixels: Vec<(u32, u32)> = (0..4).flat_map(|y| (0..4).map(move |x| (x, y))).collect();
        let counts = coverage_counts(&pixels, &seg);
        assert_eq!(counts[0], 16);
        assert_eq!(counts[1], 0);
        let cover = dominant_cover(&counts, pixels.len(), 0.6).unwrap();
        assert_eq!(cover.0, 0);
        assert!((cover.1 - 1.0).abs() < 1e-9);
        assert!(dominant_cover(&counts, 16, 1.01).is_none());
    }
}
