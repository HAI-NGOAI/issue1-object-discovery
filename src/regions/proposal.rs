//! Region proposals derived from a segmentation.
//!
//! Geometry only: area, centroid, bounding box, boundary length and whether the
//! region touches the frame edge (which makes its shape descriptor unreliable).

use crate::vision::oversegmentation::Segmentation;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BBox {
    pub x0: usize,
    pub y0: usize,
    /// Exclusive upper bounds.
    pub x1: usize,
    pub y1: usize,
}

impl BBox {
    pub fn width(&self) -> usize {
        self.x1.saturating_sub(self.x0)
    }
    pub fn height(&self) -> usize {
        self.y1.saturating_sub(self.y0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionProposal {
    pub id: u32,
    pub area: usize,
    pub centroid: [f64; 2],
    pub bbox: BBox,
    /// Number of 4-neighbour pixel edges on the region boundary, including the
    /// frame border.
    pub perimeter: usize,
    pub touches_border: bool,
}

/// Pixels belonging to each region, in raster order.
pub fn region_pixels(seg: &Segmentation) -> Vec<Vec<(u32, u32)>> {
    let mut out = vec![Vec::new(); seg.region_count];
    for y in 0..seg.height {
        for x in 0..seg.width {
            let l = seg.label_at(x, y) as usize;
            out[l].push((x as u32, y as u32));
        }
    }
    out
}

pub fn build(seg: &Segmentation) -> Vec<RegionProposal> {
    let k = seg.region_count;
    let mut area = vec![0usize; k];
    let mut sx = vec![0f64; k];
    let mut sy = vec![0f64; k];
    let mut bbox = vec![
        BBox {
            x0: usize::MAX,
            y0: usize::MAX,
            x1: 0,
            y1: 0,
        };
        k
    ];
    let mut perimeter = vec![0usize; k];
    let mut border = vec![false; k];
    for y in 0..seg.height {
        for x in 0..seg.width {
            let l = seg.label_at(x, y) as usize;
            area[l] += 1;
            sx[l] += x as f64;
            sy[l] += y as f64;
            let b = &mut bbox[l];
            b.x0 = b.x0.min(x);
            b.y0 = b.y0.min(y);
            b.x1 = b.x1.max(x + 1);
            b.y1 = b.y1.max(y + 1);
            // Boundary length: count every 4-neighbour direction that leaves
            // the region, either off the frame or into a different label. This
            // is symmetric between adjacent regions, unlike counting only the
            // right/down neighbours.
            for (nx, ny) in [
                (x as isize - 1, y as isize),
                (x as isize + 1, y as isize),
                (x as isize, y as isize - 1),
                (x as isize, y as isize + 1),
            ] {
                if nx < 0 || ny < 0 || nx >= seg.width as isize || ny >= seg.height as isize {
                    perimeter[l] += 1;
                    border[l] = true;
                } else if seg.label_at(nx as usize, ny as usize) != l as u32 {
                    perimeter[l] += 1;
                }
            }
        }
    }
    (0..k)
        .map(|i| RegionProposal {
            id: i as u32,
            area: area[i],
            centroid: if area[i] > 0 {
                [sx[i] / area[i] as f64, sy[i] / area[i] as f64]
            } else {
                [0.0, 0.0]
            },
            bbox: bbox[i],
            perimeter: perimeter[i],
            touches_border: border[i],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_regions_have_expected_geometry() {
        let w = 8;
        let h = 4;
        let mut labels = vec![0u32; w * h];
        for y in 0..h {
            for x in 0..w {
                if x >= 4 {
                    labels[y * w + x] = 1;
                }
            }
        }
        let seg = Segmentation {
            width: w,
            height: h,
            labels,
            region_count: 2,
        };
        let props = build(&seg);
        assert_eq!(props.len(), 2);
        assert_eq!(props[0].area, 16);
        assert_eq!(props[1].area, 16);
        assert!((props[0].centroid[0] - 1.5).abs() < 1e-9);
        assert!((props[1].centroid[0] - 5.5).abs() < 1e-9);
        assert_eq!(props[0].bbox.x0, 0);
        assert_eq!(props[0].bbox.x1, 4);
        assert!(props[0].touches_border);
        // Vertical interface of 4 pixels plus frame border contributes.
        assert!(props[0].perimeter >= 4);
    }

    #[test]
    fn pixels_cover_the_frame_exactly() {
        let w = 6;
        let h = 5;
        let mut labels = vec![0u32; w * h];
        for (i, l) in labels.iter_mut().enumerate() {
            *l = (i % 3) as u32;
        }
        let seg = Segmentation {
            width: w,
            height: h,
            labels,
            region_count: 3,
        };
        let px = region_pixels(&seg);
        assert_eq!(px.iter().map(|p| p.len()).sum::<usize>(), w * h);
    }
}
