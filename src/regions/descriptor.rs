//! Region descriptors.
//!
//! Colour statistics are weak evidence and are used only as one term in the
//! tracking cost and as a coarse index for non-local candidates. Motion
//! evidence is the residual flow statistics, which carry their own validity
//! count and uncertainty so an unmeasured region is not silently treated as a
//! static one.

use super::proposal::{BBox, RegionProposal};
use crate::config::ChangeConfig;
use crate::motion::change_energy::FeatureVector;
use crate::motion::residual_flow::RegionResidual;
use crate::vision::image_ops::RgbImageU8;
use crate::vision::oversegmentation::Segmentation;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Visible,
    /// Part of the region is behind something else, but it is still observable.
    PartiallyOccluded,
    /// The region is not observable in this frame.
    Occluded,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionDescriptor {
    pub region_id: u32,
    pub area: usize,
    pub centroid: [f64; 2],
    pub bbox: BBox,
    pub mean_rgb: [f32; 3],
    pub color_std: f32,
    pub perimeter: usize,
    /// `4*pi*area / perimeter^2`, clipped to [0, 1].
    pub compactness: f32,
    pub aspect: f32,
    pub touches_border: bool,
    pub residual_mean: [f32; 2],
    pub residual_magnitude: f32,
    pub residual_var: f32,
    pub residual_valid: usize,
    pub residual_insufficient: bool,
    pub residual_uncertainty_px: f32,
    pub residual_coherent: bool,
    /// True when this region's residual motion was taken from adjacent regions
    /// because it had too few measured points of its own.
    pub residual_interpolated: bool,
    pub visibility: Visibility,
    /// Fraction of the region that is still its own pixels after motion
    /// compensation (1.0 for a fully visible, correctly tracked region).
    pub visible_fraction: f32,
}

pub fn describe(
    proposal: &RegionProposal,
    seg: &Segmentation,
    rgb: &RgbImageU8,
    residual: RegionResidual,
    visible_fraction: f32,
) -> RegionDescriptor {
    let mut sum = [0f64; 3];
    let mut sum2 = 0f64;
    let mut n = 0usize;
    for y in proposal.bbox.y0..proposal.bbox.y1 {
        for x in proposal.bbox.x0..proposal.bbox.x1 {
            if x >= seg.width || y >= seg.height {
                continue;
            }
            if seg.label_at(x, y) != proposal.id {
                continue;
            }
            let c = rgb.pixel_f(
                x.min(rgb.width.saturating_sub(1)),
                y.min(rgb.height.saturating_sub(1)),
            );
            sum[0] += c[0] as f64;
            sum[1] += c[1] as f64;
            sum[2] += c[2] as f64;
            let luma = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
            sum2 += (luma * luma) as f64;
            n += 1;
        }
    }
    let n = n.max(1) as f64;
    let mean_rgb = [
        (sum[0] / n) as f32,
        (sum[1] / n) as f32,
        (sum[2] / n) as f32,
    ];
    let mean_luma = 0.299 * mean_rgb[0] + 0.587 * mean_rgb[1] + 0.114 * mean_rgb[2];
    let var_luma = (sum2 / n) as f32 - mean_luma * mean_luma;
    let color_std = var_luma.max(0.0).sqrt();

    let perimeter = proposal.perimeter.max(1) as f32;
    let compactness = (4.0 * std::f32::consts::PI * proposal.area as f32 / (perimeter * perimeter))
        .clamp(0.0, 1.0);
    let bw = proposal.bbox.width().max(1) as f32;
    let bh = proposal.bbox.height().max(1) as f32;
    let aspect = bw.min(bh) / bw.max(bh);

    let visibility = if visible_fraction <= 0.05 {
        Visibility::Occluded
    } else if visible_fraction < 0.85 {
        Visibility::PartiallyOccluded
    } else {
        Visibility::Visible
    };

    RegionDescriptor {
        region_id: proposal.id,
        area: proposal.area,
        centroid: proposal.centroid,
        bbox: proposal.bbox,
        mean_rgb,
        color_std,
        perimeter: proposal.perimeter,
        compactness,
        aspect,
        touches_border: proposal.touches_border,
        residual_mean: residual.mean,
        residual_magnitude: residual.mean_magnitude,
        residual_var: residual.var,
        residual_valid: residual.valid,
        residual_insufficient: residual.insufficient,
        residual_uncertainty_px: residual.mean_uncertainty_px,
        residual_coherent: residual.coherent,
        residual_interpolated: false,
        visibility,
        visible_fraction,
    }
}

impl RegionDescriptor {
    /// The change-energy feature vector: residual mean motion and log area.
    pub fn feature_vector(&self) -> FeatureVector {
        FeatureVector {
            vx: self.residual_mean[0],
            vy: self.residual_mean[1],
            log_area: (self.area.max(1) as f32).ln(),
        }
    }

    /// Colour distance in [0, 1].
    pub fn appearance_distance(&self, other: &RegionDescriptor) -> f32 {
        let d = ((self.mean_rgb[0] - other.mean_rgb[0]).powi(2)
            + (self.mean_rgb[1] - other.mean_rgb[1]).powi(2)
            + (self.mean_rgb[2] - other.mean_rgb[2]).powi(2))
        .sqrt();
        (d / (3.0f32).sqrt()).clamp(0.0, 1.0)
    }

    /// Shape similarity in [0, 1] from compactness and aspect ratio.
    pub fn shape_similarity(&self, other: &RegionDescriptor) -> f32 {
        let dc = (self.compactness - other.compactness).abs();
        let da = (self.aspect - other.aspect).abs();
        (1.0 - 0.5 * dc - 0.5 * da).clamp(0.0, 1.0)
    }

    pub fn area_ratio(&self, other: &RegionDescriptor) -> f32 {
        let a = self.area.max(1) as f32;
        let b = other.area.max(1) as f32;
        a.min(b) / a.max(b)
    }

    pub fn scale_check(&self, cfg: &ChangeConfig) -> bool {
        self.residual_valid > 0 && cfg.scale_vx_px > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regions::proposal::build;

    fn seg_two_halves() -> (Segmentation, RgbImageU8) {
        let w = 8;
        let h = 4;
        let mut labels = vec![0u32; w * h];
        let mut rgb = RgbImageU8::new(w, h);
        for y in 0..h {
            for x in 0..w {
                if x >= 4 {
                    labels[y * w + x] = 1;
                    rgb.set(x, y, [200, 30, 30]);
                } else {
                    rgb.set(x, y, [20, 20, 200]);
                }
            }
        }
        (
            Segmentation {
                width: w,
                height: h,
                labels,
                region_count: 2,
            },
            rgb,
        )
    }

    fn residual(mean: [f32; 2], mag: f32) -> RegionResidual {
        RegionResidual {
            mean,
            mean_magnitude: mag,
            var: 0.01,
            valid: 10,
            mean_uncertainty_px: 0.1,
            coherent: mag > 0.3,
            insufficient: false,
        }
    }

    #[test]
    fn descriptors_separate_two_colours() {
        let (seg, rgb) = seg_two_halves();
        let props = build(&seg);
        let d0 = describe(&props[0], &seg, &rgb, residual([0.0, 0.0], 0.0), 1.0);
        let d1 = describe(&props[1], &seg, &rgb, residual([0.0, 0.0], 0.0), 1.0);
        assert!(d0.appearance_distance(&d1) > 0.4);
        assert!(d0.mean_rgb[2] > 0.7 && d0.mean_rgb[0] < 0.2);
    }

    #[test]
    fn visible_fraction_drives_visibility_state() {
        let (seg, rgb) = seg_two_halves();
        let props = build(&seg);
        let vis = describe(&props[0], &seg, &rgb, residual([0.0, 0.0], 0.0), 1.0);
        assert_eq!(vis.visibility, Visibility::Visible);
        let part = describe(&props[0], &seg, &rgb, residual([0.0, 0.0], 0.0), 0.4);
        assert_eq!(part.visibility, Visibility::PartiallyOccluded);
        let occ = describe(&props[0], &seg, &rgb, residual([0.0, 0.0], 0.0), 0.0);
        assert_eq!(occ.visibility, Visibility::Occluded);
    }

    #[test]
    fn feature_vector_uses_residual_and_log_area() {
        let (seg, rgb) = seg_two_halves();
        let props = build(&seg);
        let d = describe(&props[0], &seg, &rgb, residual([1.5, -0.5], 1.58), 1.0);
        let f = d.feature_vector();
        assert!((f.vx - 1.5).abs() < 1e-6);
        assert!((f.vy + 0.5).abs() < 1e-6);
        assert!((f.log_area - (16f32).ln()).abs() < 1e-5);
    }

    #[test]
    fn shape_similarity_is_one_for_identical_shapes() {
        let (seg, rgb) = seg_two_halves();
        let props = build(&seg);
        let a = describe(&props[0], &seg, &rgb, residual([0.0, 0.0], 0.0), 1.0);
        let b = describe(&props[1], &seg, &rgb, residual([0.0, 0.0], 0.0), 1.0);
        assert!((a.shape_similarity(&b) - 1.0).abs() < 1e-6);
        assert!((a.area_ratio(&b) - 1.0).abs() < 1e-6);
    }
}
