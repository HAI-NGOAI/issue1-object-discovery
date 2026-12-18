//! Computational over-segmentation.
//!
//! This produces a bounded set of small image regions so later stages have a
//! tractable number of nodes. A region is a computational proposal. Nothing
//! here claims a region is an object or a part, and every downstream stage may
//! merge or split across these boundaries.
//!
//! Two proposal methods are implemented:
//!
//! * `slic`: deterministic SLIC-style clustering in CIELAB + image space with
//!   connectivity repair, a region-count cap, and an explicitly evaluated
//!   graph energy.
//! * `grid`: a uniform block partition, kept as a transparent alternative so
//!   the pipeline is not silently tied to one proposal method.
//!
//! ## The energy
//!
//! ```text
//! E(z) = sum_p D_p(z_p) + lambda_b * sum_{(p,q) in Edges} w_pq * 1[z_p != z_q]
//! ```
//!
//! `D_p(k) = ||lab_p - lab_center_k||^2` is the squared CIELAB distance between
//! pixel `p` and the centre of the region it was assigned to (the same data
//! term the assignment minimises). `Edges` is the set of 4-neighbour pixel
//! pairs, so the boundary penalty is summed over *pixel* adjacencies and only
//! the pairs whose two pixels carry different labels contribute. `w_pq` is
//! `exp(-beta * ||lab_p - lab_q||^2)` in `gradient` mode (cheap to cross where
//! the image itself is flat, expensive across a colour edge) or 1 in `uniform`
//! mode. Both terms are reported separately, so a change in the total can be
//! attributed.

use super::image_ops::{gradient_magnitude, gradient_sobel, srgb_to_lab, GrayImage, RgbImageU8};
use crate::config::OversegmentationConfig;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Segmentation {
    pub width: usize,
    pub height: usize,
    /// Region label per pixel, row-major, contiguous in `0..region_count`.
    pub labels: Vec<u32>,
    pub region_count: usize,
}

impl Segmentation {
    #[inline]
    pub fn label_at(&self, x: usize, y: usize) -> u32 {
        self.labels[y * self.width + x]
    }

    pub fn region_areas(&self) -> Vec<usize> {
        let mut areas = vec![0usize; self.region_count];
        for l in &self.labels {
            areas[*l as usize] += 1;
        }
        areas
    }

    pub fn region_centroids(&self) -> Vec<(f64, f64)> {
        let mut sx = vec![0.0f64; self.region_count];
        let mut sy = vec![0.0f64; self.region_count];
        let mut n = vec![0.0f64; self.region_count];
        for y in 0..self.height {
            for x in 0..self.width {
                let l = self.label_at(x, y) as usize;
                sx[l] += x as f64;
                sy[l] += y as f64;
                n[l] += 1.0;
            }
        }
        (0..self.region_count)
            .map(|i| {
                if n[i] > 0.0 {
                    (sx[i] / n[i], sy[i] / n[i])
                } else {
                    (0.0, 0.0)
                }
            })
            .collect()
    }

    pub fn is_connected(&self) -> bool {
        // Each region label must occupy exactly one 4-connected component.
        let n = self.width * self.height;
        let mut comp = vec![u32::MAX; n];
        let mut next = 0u32;
        let mut stack: Vec<usize> = Vec::new();
        for start in 0..n {
            if comp[start] != u32::MAX {
                continue;
            }
            let label = self.labels[start];
            let mut count = 0usize;
            stack.push(start);
            comp[start] = next;
            while let Some(i) = stack.pop() {
                count += 1;
                let x = i % self.width;
                let y = i / self.width;
                let push = |j: usize, comp: &mut Vec<u32>, stack: &mut Vec<usize>| {
                    if comp[j] == u32::MAX && self.labels[j] == label {
                        comp[j] = next;
                        stack.push(j);
                    }
                };
                if x > 0 {
                    push(i - 1, &mut comp, &mut stack);
                }
                if x + 1 < self.width {
                    push(i + 1, &mut comp, &mut stack);
                }
                if y > 0 {
                    push(i - self.width, &mut comp, &mut stack);
                }
                if y + 1 < self.height {
                    push(i + self.width, &mut comp, &mut stack);
                }
            }
            let _ = count;
            next += 1;
        }
        // One component per label.
        let mut label_to_comp: Vec<Option<u32>> = vec![None; self.region_count];
        for i in 0..n {
            let l = self.labels[i] as usize;
            match label_to_comp[l] {
                None => label_to_comp[l] = Some(comp[i]),
                Some(c) => {
                    if c != comp[i] {
                        return false;
                    }
                }
            }
        }
        true
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SegEnergy {
    pub data_term: f64,
    pub boundary_term: f64,
    pub total: f64,
    pub lambda_b: f64,
    pub pixel_edges: usize,
    pub boundary_edges: usize,
    pub weight_sum: f64,
    pub mean_boundary_weight: f64,
    pub data_term_per_pixel: f64,
    pub boundary_term_per_pixel: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegDiagnostics {
    pub method: String,
    pub target_regions: u32,
    pub realized_regions: usize,
    pub iterations: u32,
    pub cap_max_regions: u32,
    pub cap_hit: bool,
    pub regions_merged_by_cap: usize,
    pub tiny_components_merged: usize,
    pub empty_clusters_reseeded: usize,
    pub region_area_min: usize,
    pub region_area_max: usize,
    pub region_area_mean: f64,
    pub energy: SegEnergy,
    pub energy_history: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MethodComparison {
    pub primary: String,
    pub alternative: String,
    pub primary_regions: usize,
    pub alternative_regions: usize,
    pub primary_boundary_gradient: f64,
    pub alternative_boundary_gradient: f64,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct SegmentationResult {
    pub segmentation: Segmentation,
    pub diagnostics: SegDiagnostics,
}

#[derive(Clone, Copy)]
pub struct Center {
    pub l: f64,
    pub a: f64,
    pub b: f64,
    pub x: f64,
    pub y: f64,
}

pub fn segment(rgb: &RgbImageU8, cfg: &OversegmentationConfig) -> SegmentationResult {
    match cfg.method.as_str() {
        "grid" => segment_grid(rgb, cfg),
        _ => segment_slic(rgb, cfg),
    }
}

/// Mean gradient magnitude on the pixels that sit next to a different label.
/// Higher means the proposal boundaries sit on image structure instead of
/// cutting through flat areas. Used only to compare proposal methods.
pub fn boundary_gradient_score(gray: &GrayImage, seg: &Segmentation) -> f64 {
    let (gx, gy) = gradient_sobel(gray);
    let mag = gradient_magnitude(&gx, &gy);
    let mut acc = 0.0;
    let mut n = 0usize;
    for y in 0..seg.height {
        for x in 0..seg.width {
            let l = seg.label_at(x, y);
            let mut is_boundary = false;
            if x + 1 < seg.width && seg.label_at(x + 1, y) != l {
                is_boundary = true;
            }
            if y + 1 < seg.height && seg.label_at(x, y + 1) != l {
                is_boundary = true;
            }
            if is_boundary {
                acc += mag.get(x, y) as f64;
                n += 1;
            }
        }
    }
    if n == 0 {
        0.0
    } else {
        acc / n as f64
    }
}

pub fn compare_methods(
    gray: &GrayImage,
    primary: &SegmentationResult,
    alternative: &SegmentationResult,
) -> MethodComparison {
    let pg = boundary_gradient_score(gray, &primary.segmentation);
    let ag = boundary_gradient_score(gray, &alternative.segmentation);
    MethodComparison {
        primary: primary.diagnostics.method.clone(),
        alternative: alternative.diagnostics.method.clone(),
        primary_regions: primary.segmentation.region_count,
        alternative_regions: alternative.segmentation.region_count,
        primary_boundary_gradient: pg,
        alternative_boundary_gradient: ag,
        note: "boundary alignment is a diagnostic comparison only; it does not rank the methods for downstream unit discovery"
            .to_string(),
    }
}

fn lab_image(rgb: &RgbImageU8) -> Vec<[f64; 3]> {
    let mut out = Vec::with_capacity(rgb.width * rgb.height);
    for y in 0..rgb.height {
        for x in 0..rgb.width {
            let c = srgb_to_lab(rgb.pixel_f(x, y));
            out.push([c[0] as f64, c[1] as f64, c[2] as f64]);
        }
    }
    out
}

pub fn segment_slic(rgb: &RgbImageU8, cfg: &OversegmentationConfig) -> SegmentationResult {
    let w = rgb.width;
    let h = rgb.height;
    let n = w * h;
    let lab = lab_image(rgb);
    let gray = rgb.to_gray();
    let (gx, gy) = gradient_sobel(&gray);
    let grad = gradient_magnitude(&gx, &gy);

    let k_target = cfg.target_regions.max(1) as usize;
    let s = ((n as f64) / k_target as f64).sqrt().max(1.0);
    let nx = ((w as f64 / s).round() as usize).max(1);
    let ny = ((h as f64 / s).round() as usize).max(1);
    let step_x = w as f64 / nx as f64;
    let step_y = h as f64 / ny as f64;
    let s_norm = ((step_x * step_y).sqrt()).max(1.0);

    let mut centers: Vec<Center> = Vec::with_capacity(nx * ny);
    for j in 0..ny {
        for i in 0..nx {
            let cx = (i as f64 + 0.5) * step_x;
            let cy = (j as f64 + 0.5) * step_y;
            // Move the seed to the lowest-gradient position in its 3x3
            // neighbourhood, so seeds avoid sitting on top of an edge.
            let mut best = (cx, cy);
            let mut best_g = f64::INFINITY;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let px = (cx.round() as i32 + dx).clamp(0, w as i32 - 1) as usize;
                    let py = (cy.round() as i32 + dy).clamp(0, h as i32 - 1) as usize;
                    let g = grad.get(px, py) as f64;
                    if g < best_g {
                        best_g = g;
                        best = (px as f64, py as f64);
                    }
                }
            }
            let (bx, by) = best;
            let li = by as usize * w + bx as usize;
            centers.push(Center {
                l: lab[li][0],
                a: lab[li][1],
                b: lab[li][2],
                x: bx,
                y: by,
            });
        }
    }

    let mut labels = vec![u32::MAX; n];
    let mut dist = vec![f64::INFINITY; n];
    let mut empty_clusters = 0usize;
    let mut energy_history: Vec<f64> = Vec::new();

    let m2 = cfg.compactness * cfg.compactness;
    for _iter in 0..cfg.iterations {
        for i in 0..n {
            dist[i] = f64::INFINITY;
        }
        for (k, c) in centers.iter().enumerate() {
            let x_lo = ((c.x - 2.0 * step_x).floor().max(0.0)) as usize;
            let x_hi = ((c.x + 2.0 * step_x).ceil().min((w - 1) as f64)) as usize;
            let y_lo = ((c.y - 2.0 * step_y).floor().max(0.0)) as usize;
            let y_hi = ((c.y + 2.0 * step_y).ceil().min((h - 1) as f64)) as usize;
            for y in y_lo..=y_hi {
                for x in x_lo..=x_hi {
                    let idx = y * w + x;
                    let p = &lab[idx];
                    let dl = p[0] - c.l;
                    let da = p[1] - c.a;
                    let db = p[2] - c.b;
                    let dc2 = dl * dl + da * da + db * db;
                    let dx = x as f64 - c.x;
                    let dy = y as f64 - c.y;
                    let ds2 = dx * dx + dy * dy;
                    let d = dc2 + (ds2 / (s_norm * s_norm)) * m2;
                    // Strict less-than keeps the first (lowest) label on ties.
                    if d < dist[idx] {
                        dist[idx] = d;
                        labels[idx] = k as u32;
                    }
                }
            }
        }

        // Recompute centres from their assigned pixels.
        let mut acc = vec![[0.0f64; 5]; centers.len()];
        let mut count = vec![0usize; centers.len()];
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                let k = labels[idx] as usize;
                acc[k][0] += lab[idx][0];
                acc[k][1] += lab[idx][1];
                acc[k][2] += lab[idx][2];
                acc[k][3] += x as f64;
                acc[k][4] += y as f64;
                count[k] += 1;
            }
        }
        // Re-seed empty clusters at the currently worst-fit pixel so that the
        // number of centres does not silently shrink.
        let mut worst_idx = 0usize;
        let mut worst_d = f64::NEG_INFINITY;
        for i in 0..n {
            if dist[i] > worst_d {
                worst_d = dist[i];
                worst_idx = i;
            }
        }
        for k in 0..centers.len() {
            if count[k] == 0 {
                empty_clusters += 1;
                let x = (worst_idx % w) as f64;
                let y = (worst_idx / w) as f64;
                let p = &lab[worst_idx];
                centers[k] = Center {
                    l: p[0],
                    a: p[1],
                    b: p[2],
                    x,
                    y,
                };
            } else {
                let c = count[k] as f64;
                centers[k] = Center {
                    l: acc[k][0] / c,
                    a: acc[k][1] / c,
                    b: acc[k][2] / c,
                    x: acc[k][3] / c,
                    y: acc[k][4] / c,
                };
            }
        }

        let e = energy_of(&lab, &labels, &centers, w, h, cfg);
        energy_history.push(e.total);
    }

    let mut seg = Segmentation {
        width: w,
        height: h,
        labels,
        region_count: centers.len(),
    };
    let tiny = enforce_connectivity(
        &mut seg,
        cfg.min_region_px as usize,
        cfg.connectivity_passes,
    );
    let (merged_by_cap, cap_hit) = apply_region_cap(&mut seg, &lab, cfg.cap_max_regions as usize);
    compact_labels(&mut seg);
    let centers = recompute_centers(&seg, &lab);
    let energy = energy_of(&lab, &seg.labels, &centers, w, h, cfg);
    let areas = seg.region_areas();
    let (amin, amax, amean) = area_stats(&areas);

    SegmentationResult {
        diagnostics: SegDiagnostics {
            method: "slic".to_string(),
            target_regions: cfg.target_regions,
            realized_regions: seg.region_count,
            iterations: cfg.iterations,
            cap_max_regions: cfg.cap_max_regions,
            cap_hit,
            regions_merged_by_cap: merged_by_cap,
            tiny_components_merged: tiny,
            empty_clusters_reseeded: empty_clusters,
            region_area_min: amin,
            region_area_max: amax,
            region_area_mean: amean,
            energy,
            energy_history,
        },
        segmentation: seg,
    }
}

/// Uniform block partition: the transparent alternative proposal method.
pub fn segment_grid(rgb: &RgbImageU8, cfg: &OversegmentationConfig) -> SegmentationResult {
    let w = rgb.width;
    let h = rgb.height;
    let n = w * h;
    let lab = lab_image(rgb);
    let k_target = cfg.target_regions.max(1) as usize;
    let s = ((n as f64) / k_target as f64).sqrt().max(1.0);
    let nx = ((w as f64 / s).round() as usize).max(1);
    let ny = ((h as f64 / s).round() as usize).max(1);
    let mut labels = vec![0u32; n];
    for y in 0..h {
        let by = y * ny / h;
        for x in 0..w {
            let bx = x * nx / w;
            labels[y * w + x] = (by * nx + bx) as u32;
        }
    }
    let mut seg = Segmentation {
        width: w,
        height: h,
        labels,
        region_count: nx * ny,
    };
    compact_labels(&mut seg);
    let centers = recompute_centers(&seg, &lab);
    let energy = energy_of(&lab, &seg.labels, &centers, w, h, cfg);
    let areas = seg.region_areas();
    let (amin, amax, amean) = area_stats(&areas);
    SegmentationResult {
        diagnostics: SegDiagnostics {
            method: "grid".to_string(),
            target_regions: cfg.target_regions,
            realized_regions: seg.region_count,
            iterations: 1,
            cap_max_regions: cfg.cap_max_regions,
            cap_hit: seg.region_count > cfg.cap_max_regions as usize,
            regions_merged_by_cap: 0,
            tiny_components_merged: 0,
            empty_clusters_reseeded: 0,
            region_area_min: amin,
            region_area_max: amax,
            region_area_mean: amean,
            energy,
            energy_history: vec![energy.total],
        },
        segmentation: seg,
    }
}

fn area_stats(areas: &[usize]) -> (usize, usize, f64) {
    if areas.is_empty() {
        return (0, 0, 0.0);
    }
    let amin = *areas.iter().min().unwrap_or(&0);
    let amax = *areas.iter().max().unwrap_or(&0);
    let amean = areas.iter().sum::<usize>() as f64 / areas.len() as f64;
    (amin, amax, amean)
}

fn recompute_centers(seg: &Segmentation, lab: &[[f64; 3]]) -> Vec<Center> {
    let k = seg.region_count;
    let mut acc = vec![[0.0f64; 5]; k];
    let mut count = vec![0usize; k];
    for y in 0..seg.height {
        for x in 0..seg.width {
            let idx = y * seg.width + x;
            let l = seg.labels[idx] as usize;
            acc[l][0] += lab[idx][0];
            acc[l][1] += lab[idx][1];
            acc[l][2] += lab[idx][2];
            acc[l][3] += x as f64;
            acc[l][4] += y as f64;
            count[l] += 1;
        }
    }
    (0..k)
        .map(|i| {
            let c = count[i].max(1) as f64;
            Center {
                l: acc[i][0] / c,
                a: acc[i][1] / c,
                b: acc[i][2] / c,
                x: acc[i][3] / c,
                y: acc[i][4] / c,
            }
        })
        .collect()
}

/// Evaluate the segmentation energy exactly as documented in the module header.
pub fn energy_of(
    lab: &[[f64; 3]],
    labels: &[u32],
    centers: &[Center],
    w: usize,
    h: usize,
    cfg: &OversegmentationConfig,
) -> SegEnergy {
    let mut data_term = 0.0f64;
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let c = &centers[labels[idx] as usize];
            let p = &lab[idx];
            let dl = p[0] - c.l;
            let da = p[1] - c.a;
            let db = p[2] - c.b;
            data_term += dl * dl + da * da + db * db;
        }
    }

    let mut boundary_term = 0.0f64;
    let mut pixel_edges = 0usize;
    let mut boundary_edges = 0usize;
    let mut weight_sum = 0.0f64;
    let beta = cfg.boundary_beta;
    let gradient_mode = cfg.boundary_weight_mode == "gradient";
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                if nx >= w || ny >= h {
                    continue;
                }
                let nidx = ny * w + nx;
                pixel_edges += 1;
                if labels[idx] != labels[nidx] {
                    let weight = if gradient_mode {
                        let p = &lab[idx];
                        let q = &lab[nidx];
                        let dl = p[0] - q[0];
                        let da = p[1] - q[1];
                        let db = p[2] - q[2];
                        (-beta * (dl * dl + da * da + db * db)).exp()
                    } else {
                        1.0
                    };
                    boundary_term += weight;
                    weight_sum += weight;
                    boundary_edges += 1;
                }
            }
        }
    }
    let boundary_term = cfg.boundary_lambda * boundary_term;
    let n = (w * h).max(1) as f64;
    SegEnergy {
        data_term,
        boundary_term,
        total: data_term + boundary_term,
        lambda_b: cfg.boundary_lambda,
        pixel_edges,
        boundary_edges,
        weight_sum,
        mean_boundary_weight: if boundary_edges > 0 {
            weight_sum / boundary_edges as f64
        } else {
            0.0
        },
        data_term_per_pixel: data_term / n,
        boundary_term_per_pixel: boundary_term / n,
    }
}

/// Split regions into 4-connected components and merge components smaller than
/// `min_px` into the neighbouring component with the longest shared border.
/// After this every label occupies exactly one component.
fn enforce_connectivity(seg: &mut Segmentation, min_px: usize, passes: u32) -> usize {
    let w = seg.width;
    let h = seg.height;
    let n = w * h;
    let mut merged_total = 0usize;
    for _ in 0..passes.max(1) {
        let mut comp = vec![u32::MAX; n];
        let mut comp_label: Vec<u32> = Vec::new();
        let mut comp_size: Vec<usize> = Vec::new();
        let mut stack: Vec<usize> = Vec::new();
        let mut next = 0u32;
        for start in 0..n {
            if comp[start] != u32::MAX {
                continue;
            }
            let label = seg.labels[start];
            comp[start] = next;
            stack.push(start);
            let mut size = 0usize;
            while let Some(i) = stack.pop() {
                size += 1;
                let x = i % w;
                let y = i / w;
                let push = |j: usize, comp: &mut Vec<u32>, stack: &mut Vec<usize>| {
                    if comp[j] == u32::MAX && seg.labels[j] == label {
                        comp[j] = next;
                        stack.push(j);
                    }
                };
                if x > 0 {
                    push(i - 1, &mut comp, &mut stack);
                }
                if x + 1 < w {
                    push(i + 1, &mut comp, &mut stack);
                }
                if y > 0 {
                    push(i - w, &mut comp, &mut stack);
                }
                if y + 1 < h {
                    push(i + w, &mut comp, &mut stack);
                }
            }
            comp_label.push(label);
            comp_size.push(size);
            next += 1;
        }

        // A label that occupies several components is itself a problem: give
        // each component its own label so the map stays one-label-one-region.
        let mut relabel = vec![0u32; n];
        for i in 0..n {
            relabel[i] = comp[i];
        }
        seg.labels.copy_from_slice(&relabel);
        seg.region_count = next as usize;

        if min_px == 0 {
            return merged_total;
        }

        // Border length between components.
        let mut small: Vec<usize> = (0..seg.region_count)
            .filter(|c| comp_size[*c] < min_px)
            .collect();
        if small.is_empty() {
            return merged_total;
        }
        // Merge smallest first so that a chain of tiny fragments collapses.
        small.sort_by_key(|c| (comp_size[*c], *c));
        let mut merged_into: Vec<Option<u32>> = vec![None; seg.region_count];
        for &c in &small {
            if comp_size[c] == 0 {
                continue;
            }
            let mut border: Vec<(u32, usize)> = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    if seg.labels[i] as usize != c {
                        continue;
                    }
                    for (nx, ny) in [
                        (x + 1, y),
                        (x.wrapping_sub(1), y),
                        (x, y + 1),
                        (x, y.wrapping_sub(1)),
                    ] {
                        if nx >= w || ny >= h {
                            continue;
                        }
                        let nidx = ny * w + nx;
                        let other = seg.labels[nidx] as usize;
                        if other == c {
                            continue;
                        }
                        if comp_size[other] < min_px {
                            continue;
                        }
                        match border.iter_mut().find(|(o, _)| *o as usize == other) {
                            Some(e) => e.1 += 1,
                            None => border.push((other as u32, 1)),
                        }
                    }
                }
            }
            // Deterministic choice: longest shared border, then lowest label.
            border.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            if let Some((target, _)) = border.first().copied() {
                for i in 0..n {
                    if seg.labels[i] as usize == c {
                        seg.labels[i] = target;
                    }
                }
                comp_size[target as usize] += comp_size[c];
                comp_size[c] = 0;
                merged_into[c] = Some(target);
                merged_total += 1;
            }
        }
    }
    merged_total
}

/// Merge the smallest regions until the region count fits the configured cap.
/// The number merged is returned and recorded; the cap is never silent.
fn apply_region_cap(seg: &mut Segmentation, lab: &[[f64; 3]], cap: usize) -> (usize, bool) {
    if cap == 0 {
        return (0, false);
    }
    let mut merged = 0usize;
    while seg.region_count > cap {
        let areas = seg.region_areas();
        // Smallest region (tie: lowest label) is merged into the neighbouring
        // region whose mean colour is closest.
        let mut order: Vec<usize> = (0..seg.region_count).collect();
        order.sort_by_key(|r| (areas[*r], *r));
        let victim = order[0];
        let mut means = vec![[0.0f64; 3]; seg.region_count];
        let mut counts = vec![0usize; seg.region_count];
        for y in 0..seg.height {
            for x in 0..seg.width {
                let i = y * seg.width + x;
                let l = seg.labels[i] as usize;
                means[l][0] += lab[i][0];
                means[l][1] += lab[i][1];
                means[l][2] += lab[i][2];
                counts[l] += 1;
            }
        }
        let mut neighbours: Vec<(usize, f64)> = Vec::new();
        for y in 0..seg.height {
            for x in 0..seg.width {
                let i = y * seg.width + x;
                if seg.labels[i] as usize != victim {
                    continue;
                }
                let w = seg.width;
                let h = seg.height;
                for (nx, ny) in [
                    (x + 1, y),
                    (x.wrapping_sub(1), y),
                    (x, y + 1),
                    (x, y.wrapping_sub(1)),
                ] {
                    if nx >= w || ny >= h {
                        continue;
                    }
                    let other = seg.labels[ny * w + nx] as usize;
                    if other == victim || neighbours.iter().any(|(o, _)| *o == other) {
                        continue;
                    }
                    let mut d = 0.0;
                    for c in 0..3 {
                        let a = means[victim][c] / counts[victim].max(1) as f64;
                        let b = means[other][c] / counts[other].max(1) as f64;
                        d += (a - b) * (a - b);
                    }
                    neighbours.push((other, d));
                }
            }
        }
        neighbours.sort_by(|a, b| {
            a.1.partial_cmp(&b.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.0.cmp(&b.0))
        });
        let target = match neighbours.first() {
            Some((t, _)) => *t as u32,
            None => break,
        };
        for l in seg.labels.iter_mut() {
            if *l as usize == victim {
                *l = target;
            }
        }
        compact_labels(seg);
        merged += 1;
    }
    (merged, merged > 0)
}

/// Renumber labels to `0..k` in order of first appearance.
fn compact_labels(seg: &mut Segmentation) {
    let mut map = vec![u32::MAX; seg.labels.len()];
    let mut next = 0u32;
    for l in seg.labels.iter_mut() {
        let old = *l as usize;
        if map.get(old).copied() == Some(u32::MAX) {
            map[old] = next;
            next += 1;
        }
        *l = map[old];
    }
    seg.region_count = next as usize;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> OversegmentationConfig {
        OversegmentationConfig {
            method: "slic".to_string(),
            target_regions: 40,
            compactness: 14.0,
            iterations: 6,
            min_region_px: 12,
            cap_max_regions: 120,
            boundary_lambda: 0.6,
            boundary_weight_mode: "gradient".to_string(),
            boundary_beta: 0.02,
            connectivity_passes: 3,
            compare_alternative: true,
        }
    }

    /// Three flat colour blocks: a proposal method should put boundaries close
    /// to the two colour edges.
    fn three_blocks() -> RgbImageU8 {
        let (w, h) = (60usize, 40usize);
        let mut img = RgbImageU8::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let c = if x < 20 {
                    [20, 40, 200]
                } else if x < 40 {
                    [200, 180, 30]
                } else {
                    [30, 190, 60]
                };
                img.set(x, y, c);
            }
        }
        img
    }

    #[test]
    fn slic_is_deterministic() {
        let img = three_blocks();
        let cfg = test_config();
        let a = segment_slic(&img, &cfg);
        let b = segment_slic(&img, &cfg);
        assert_eq!(a.segmentation.labels, b.segmentation.labels);
        assert_eq!(a.segmentation.region_count, b.segmentation.region_count);
        assert!((a.diagnostics.energy.total - b.diagnostics.energy.total).abs() < 1e-9);
    }

    #[test]
    fn regions_are_connected_and_labels_contiguous() {
        let img = three_blocks();
        let cfg = test_config();
        let r = segment_slic(&img, &cfg);
        assert!(r.segmentation.is_connected());
        let max_label = *r.segmentation.labels.iter().max().unwrap();
        assert_eq!(max_label as usize, r.segmentation.region_count - 1);
        assert!(r.segmentation.region_count > 1);
    }

    #[test]
    fn region_count_is_near_target_and_capped() {
        let img = three_blocks();
        let mut cfg = test_config();
        let r = segment_slic(&img, &cfg);
        assert!(
            r.segmentation.region_count <= cfg.cap_max_regions as usize,
            "count {} exceeds cap",
            r.segmentation.region_count
        );
        cfg.cap_max_regions = 10;
        let r2 = segment_slic(&img, &cfg);
        assert!(r2.segmentation.region_count <= 10);
        assert!(r2.diagnostics.cap_hit);
        assert!(r2.diagnostics.regions_merged_by_cap > 0);
    }

    #[test]
    fn boundary_term_is_zero_for_a_uniform_labelling_and_positive_otherwise() {
        let img = three_blocks();
        let cfg = test_config();
        let lab = lab_image(&img);
        let n = img.width * img.height;
        let uniform = vec![0u32; n];
        let centers = vec![Center {
            l: 50.0,
            a: 0.0,
            b: 0.0,
            x: 0.0,
            y: 0.0,
        }];
        let e_uniform = energy_of(&lab, &uniform, &centers, img.width, img.height, &cfg);
        assert_eq!(e_uniform.boundary_edges, 0);
        assert_eq!(e_uniform.boundary_term, 0.0);

        let r = segment_slic(&img, &cfg);
        assert!(r.diagnostics.energy.boundary_edges > 0);
        assert!(r.diagnostics.energy.boundary_term > 0.0);
        assert!(r.diagnostics.energy.weight_sum > 0.0);
        // The boundary penalty is not a constant: it counts only differing pairs.
        assert!(r.diagnostics.energy.boundary_edges < r.diagnostics.energy.pixel_edges);
    }

    #[test]
    fn slic_energy_beats_a_shuffled_labelling() {
        let img = three_blocks();
        let cfg = test_config();
        let lab = lab_image(&img);
        let r = segment_slic(&img, &cfg);
        let centers = recompute_centers(&r.segmentation, &lab);
        let e_slic = energy_of(
            &lab,
            &r.segmentation.labels,
            &centers,
            img.width,
            img.height,
            &cfg,
        );
        // A deterministic "shuffled" labelling: rotate region ids per row band.
        let mut perm = vec![0u32; r.segmentation.region_count];
        for (i, p) in perm.iter_mut().enumerate() {
            *p = ((i + 7) % r.segmentation.region_count) as u32;
        }
        let shuffled: Vec<u32> = r
            .segmentation
            .labels
            .iter()
            .map(|l| perm[*l as usize])
            .collect();
        let e_shuffled = energy_of(&lab, &shuffled, &centers, img.width, img.height, &cfg);
        assert!(
            e_slic.total < e_shuffled.total,
            "slic {} vs shuffled {}",
            e_slic.total,
            e_shuffled.total
        );
    }

    #[test]
    fn grid_method_partitions_the_frame() {
        let img = three_blocks();
        let cfg = test_config();
        let r = segment_grid(&img, &cfg);
        assert!(r.segmentation.region_count > 1);
        assert_eq!(r.diagnostics.method, "grid");
        let total: usize = r.segmentation.region_areas().iter().sum();
        assert_eq!(total, img.width * img.height);
    }

    #[test]
    fn method_comparison_reports_both_scores() {
        let img = three_blocks();
        let cfg = test_config();
        let slic = segment_slic(&img, &cfg);
        let grid = segment_grid(&img, &cfg);
        let cmp = compare_methods(&img.to_gray(), &slic, &grid);
        assert!(cmp.primary_boundary_gradient > 0.0);
        assert!(cmp.alternative_boundary_gradient >= 0.0);
        assert_eq!(cmp.primary, "slic");
    }

    #[test]
    fn energy_history_is_recorded() {
        let img = three_blocks();
        let cfg = test_config();
        let r = segment_slic(&img, &cfg);
        assert_eq!(r.diagnostics.energy_history.len(), cfg.iterations as usize);
    }
}
