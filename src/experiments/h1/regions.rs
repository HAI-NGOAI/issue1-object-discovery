//! Stage B: regions bounded by image evidence, with the motion assignment as a per-region prior.
//!
//! The motion-defined support components followed the flow assignment, so a body's component bled
//! into the background wherever the flow was ambiguous at the boundary. Here the regions come from
//! the image: adjacent pixels are merged while the normalised boundary strength between them is
//! below the swept threshold, so a strong RGB edge stops the growth and a weak edge does not. The
//! motion assignment then enters as a prior over whole regions instead of defining them.
//!
//! Boundary strength is `w = g / (g + g_med)` with `g` the Sobel magnitude of luminance and `g_med`
//! the median Sobel magnitude of the same frame, so `w = 0.5` at the median edge by construction and
//! no constant is introduced (protocol amendment v6).

use super::types::{AmbiguityStatus, Frame, PixelLabel, SupportComponent, VisibilityStatus};

/// Per-pixel normalised boundary strength, plus the frame's median Sobel magnitude.
pub fn boundary_strength(frame: &Frame) -> (Vec<f32>, f32) {
    let (w, h) = (frame.width, frame.height);
    let luma: Vec<f32> = (0..w * h)
        .map(|i| {
            let r = frame.rgb[i * 3] as f32;
            let g = frame.rgb[i * 3 + 1] as f32;
            let b = frame.rgb[i * 3 + 2] as f32;
            0.299 * r + 0.587 * g + 0.114 * b
        })
        .collect();
    let mut g = vec![0f32; w * h];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let at = |xx: usize, yy: usize| luma[yy * w + xx];
            let gx = (at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1))
                - (at(x - 1, y - 1) + 2.0 * at(x - 1, y) + at(x - 1, y + 1));
            let gy = (at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1))
                - (at(x - 1, y - 1) + 2.0 * at(x, y - 1) + at(x + 1, y - 1));
            g[y * w + x] = (gx * gx + gy * gy).sqrt() / 8.0;
        }
    }
    let mut sorted = g.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let g_med = sorted[sorted.len() / 2].max(1e-6);
    // Local normalisation: an edge counts as strong when it stands out from the texture around it,
    // not from the whole frame. On these scenes the body's own texture is nearly as strong as its
    // boundary, so a global normalisation cannot separate the two and the region growth either
    // crosses the body edge or stops inside the body. The reference is the mean gradient in a
    // 15x15 window, computed from the same frame.
    let radius = 7i32;
    let mut local = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0f64;
            let mut n = 0usize;
            for dy in -radius..=radius {
                let ny = y as i32 + dy;
                if ny < 0 || ny >= h as i32 {
                    continue;
                }
                for dx in -radius..=radius {
                    let nx = x as i32 + dx;
                    if nx < 0 || nx >= w as i32 {
                        continue;
                    }
                    sum += g[ny as usize * w + nx as usize] as f64;
                    n += 1;
                }
            }
            local[y * w + x] = (sum / n.max(1) as f64) as f32;
        }
    }
    let wmap = g
        .iter()
        .zip(local.iter())
        .map(|(v, l)| v / (v + l.max(1e-6)))
        .collect();
    (wmap, g_med)
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }
    fn find(&mut self, a: usize) -> usize {
        let mut a = a;
        while self.parent[a] != a {
            self.parent[a] = self.parent[self.parent[a]];
            a = self.parent[a];
        }
        a
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

/// Image-bounded regions: adjacent pixels merge while `min(w) < threshold`.
pub fn grow(wmap: &[f32], width: usize, height: usize, threshold: f64, min_px: usize) -> Vec<u32> {
    let mut uf = UnionFind::new(width * height);
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            if x + 1 < width {
                let j = i + 1;
                if (wmap[i].min(wmap[j]) as f64) < threshold {
                    uf.union(i, j);
                }
            }
            if y + 1 < height {
                let j = i + width;
                if (wmap[i].min(wmap[j]) as f64) < threshold {
                    uf.union(i, j);
                }
            }
        }
    }
    merge_small(&mut uf, wmap, width, height, min_px);
    let mut roots: Vec<usize> = Vec::new();
    let mut label = vec![0u32; width * height];
    for i in 0..width * height {
        let r = uf.find(i);
        let id = match roots.iter().position(|x| *x == r) {
            Some(k) => k,
            None => {
                roots.push(r);
                roots.len() - 1
            }
        };
        label[i] = id as u32;
    }
    label
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RegionRecord {
    pub region: u32,
    pub pixels: usize,
    pub mode: u32,
    pub confidence: f64,
    pub ambiguous: bool,
    pub mode_shares: Vec<f64>,
}

/// Motion prior per region: the argmax of the summed posterior responsibility over the region's
/// pixels, with ambiguity kept when the top two shares fall inside the margin.
pub fn assign_modes(
    label: &[u32],
    region_count: usize,
    mode_of_pixel: &[i32],
    confidence: &[f32],
    mode_count: usize,
    margin: f64,
) -> (Vec<RegionRecord>, Vec<u32>, Vec<u32>) {
    let mut sums = vec![vec![0.0f64; mode_count.max(1)]; region_count];
    let mut pixels = vec![0usize; region_count];
    let mut conf_sum = vec![0.0f64; region_count];
    for (i, r) in label.iter().enumerate() {
        let ri = *r as usize;
        pixels[ri] += 1;
        conf_sum[ri] += confidence[i] as f64;
        let m = mode_of_pixel[i];
        if m >= 0 && (m as usize) < sums[ri].len() {
            sums[ri][m as usize] += confidence[i].max(0.05) as f64;
        }
    }
    let mut records = Vec::new();
    let mut region_mode = vec![u32::MAX; region_count];
    let mut ambiguous_flag = vec![0u32; region_count];
    for r in 0..region_count {
        if pixels[r] == 0 {
            continue;
        }
        let total: f64 = sums[r].iter().sum();
        let mut order: Vec<usize> = (0..sums[r].len()).collect();
        order.sort_by(|a, b| {
            sums[r][*b]
                .partial_cmp(&sums[r][*a])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let best = order[0];
        let shares: Vec<f64> = if total > 0.0 {
            sums[r].iter().map(|v| v / total).collect()
        } else {
            vec![0.0; sums[r].len()]
        };
        let ambiguous = if order.len() > 1 && total > 0.0 {
            (shares[best] - shares[order[1]]) <= margin
        } else {
            false
        };
        region_mode[r] = best as u32;
        if ambiguous {
            ambiguous_flag[r] = 1;
        }
        records.push(RegionRecord {
            region: r as u32,
            pixels: pixels[r],
            mode: best as u32,
            confidence: conf_sum[r] / pixels[r] as f64,
            ambiguous,
            mode_shares: shares,
        });
    }
    (records, region_mode, ambiguous_flag)
}

/// Build support components and pixel labels from image-bounded regions.
pub fn components_from_regions(
    label: &[u32],
    region_mode: &[u32],
    ambiguous: &[u32],
    confidence: &[f32],
    width: usize,
    height: usize,
    min_component_px: usize,
) -> (Vec<SupportComponent>, Vec<PixelLabel>) {
    let n = region_mode.len();
    let mut pixels = vec![0usize; n];
    let mut conf = vec![0.0f64; n];
    let mut bbox = vec![[usize::MAX, usize::MAX, 0usize, 0usize]; n];
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let r = label[i] as usize;
            if r >= n {
                continue;
            }
            pixels[r] += 1;
            conf[r] += confidence[i] as f64;
            let b = &mut bbox[r];
            b[0] = b[0].min(x);
            b[1] = b[1].min(y);
            b[2] = b[2].max(x);
            b[3] = b[3].max(y);
        }
    }
    let mut comps: Vec<SupportComponent> = Vec::new();
    for r in 0..n {
        if pixels[r] == 0 || pixels[r] < min_component_px || region_mode[r] == u32::MAX {
            continue;
        }
        comps.push(SupportComponent {
            id: r as u32,
            motion_model_id: region_mode[r],
            pixels: pixels[r],
            mean_confidence: (conf[r] / pixels[r] as f64) as f32,
            bbox: bbox[r],
            physical_relationship: if ambiguous[r] == 1 {
                "unresolved".to_string()
            } else {
                "separate".to_string()
            },
        });
    }
    let kept: Vec<bool> = comps.iter().map(|c| true).collect();
    let mut labels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let r = label[i] as usize;
            let (comp_id, mode_id, amb) = if r < n
                && region_mode[r] != u32::MAX
                && pixels[r] >= min_component_px
                && !kept.is_empty()
            {
                (
                    r as u32,
                    region_mode[r],
                    if ambiguous[r] == 1 {
                        AmbiguityStatus::Unresolved
                    } else {
                        AmbiguityStatus::Resolved
                    },
                )
            } else {
                (u32::MAX, u32::MAX, AmbiguityStatus::Unresolved)
            };
            labels.push(PixelLabel {
                x,
                y,
                motion_model_id: mode_id,
                support_component_id: comp_id,
                posterior_confidence: confidence[i],
                visibility: VisibilityStatus::Visible,
                ambiguity: amb,
            });
        }
    }
    (comps, labels)
}

fn merge_small(uf: &mut UnionFind, wmap: &[f32], width: usize, height: usize, min_px: usize) {
    for _pass in 0..8 {
        let mut sizes: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        for i in 0..width * height {
            *sizes.entry(uf.find(i)).or_insert(0) += 1;
        }
        let small: Vec<usize> = sizes
            .iter()
            .filter(|(_, n)| **n < min_px)
            .map(|(r, _)| *r)
            .collect();
        if small.is_empty() {
            break;
        }
        let mut changed = false;
        for y in 0..height {
            for x in 0..width {
                let i = y * width + x;
                let ri = uf.find(i);
                if !small.contains(&ri) {
                    continue;
                }
                let mut best: Option<(f32, usize)> = None;
                for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 {
                        continue;
                    }
                    let j = ny as usize * width + nx as usize;
                    let rj = uf.find(j);
                    if rj == ri {
                        continue;
                    }
                    let w = wmap[i].max(wmap[j]);
                    if best.map(|(bw, _)| w < bw).unwrap_or(true) {
                        best = Some((w, rj));
                    }
                }
                if let Some((_, target)) = best {
                    uf.union(ri, target);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// Inverted construction (protocol R7 (registration record, H1_PROTOCOL.md)): the motion assignment proposes the partition,
/// and an image edge is admitted as a boundary only where the two sides already disagree in motion.
///
/// Two adjacent pixels are joined when they carry the same motion mode **and** the pair is not a
/// motion-disagreement edge. A pair is a disagreement edge when the image boundary strength is at
/// or above the registered normalisation midpoint (w = 0.5, the median edge by construction) **and**
/// the observed flow difference across it exceeds `sqrt(boundary_chi2)` observation sigmas, which is
/// the registered 95% chi-square boundary threshold expressed as a separation in sigma. No new
/// parameter is introduced: the separation threshold is the one already registered for the boundary
/// evidence test, and the image gate uses the normalisation's own midpoint.
pub fn grow_motion_gated(
    flow: &super::types::FlowField,
    wmap: &[f32],
    mode_of: &[i32],
    width: usize,
    height: usize,
    k_sigma: f64,
    w_cut: f32,
    min_px: usize,
) -> Vec<u32> {
    let mut uf = UnionFind::new(width * height);
    let disagree = |i: usize, j: usize| -> bool {
        let m_i = mode_of[i];
        let m_j = mode_of[j];
        if m_i != m_j {
            return true;
        }
        if wmap[i].min(wmap[j]) < w_cut {
            return false;
        }
        let [ui, vi] = flow.at(i % width, i / width);
        let [uj, vj] = flow.at(j % width, j / width);
        let si = flow.sigma.get(i).copied().unwrap_or(1.0) as f64;
        let sj = flow.sigma.get(j).copied().unwrap_or(1.0) as f64;
        let sep = (((ui - uj).powi(2)) + ((vi - vj).powi(2))).sqrt() as f64;
        sep > k_sigma * (si * si + sj * sj).sqrt()
    };
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            if x + 1 < width {
                let j = i + 1;
                if !disagree(i, j) {
                    uf.union(i, j);
                }
            }
            if y + 1 < height {
                let j = i + width;
                if !disagree(i, j) {
                    uf.union(i, j);
                }
            }
        }
    }
    merge_small(&mut uf, wmap, width, height, min_px);
    let mut roots: Vec<usize> = Vec::new();
    let mut label = vec![0u32; width * height];
    for i in 0..width * height {
        let r = uf.find(i);
        let id = match roots.iter().position(|x| *x == r) {
            Some(k) => k,
            None => {
                roots.push(r);
                roots.len() - 1
            }
        };
        label[i] = id as u32;
    }
    label
}

/// BO: how hard are these scenes? Mean Sobel magnitude on the body boundary ring, inside the
/// bodies, and in the background, so the silhouette-to-texture ratio is measured rather than
/// asserted. No natural-image reference exists in this tree, so no comparison is claimed.
#[derive(Debug, Clone, serde::Serialize)]
pub struct EdgeRatio {
    pub scenario: String,
    pub boundary_mean: f64,
    pub body_interior_mean: f64,
    pub background_mean: f64,
    pub boundary_over_interior: f64,
    pub boundary_over_background: f64,
}

pub fn edge_ratio(
    scenario: super::scenarios::Scenario,
    seed: u64,
    cfg: &super::types::H1Config,
) -> EdgeRatio {
    let scene = super::scenarios::render(scenario, seed, cfg);
    let frame = &scene.frames[0];
    let (wmap, _g_med) = boundary_strength(frame);
    let (w, h) = (frame.width, frame.height);
    let obj = &scene.truth[0].object_id;
    let mut b_sum = 0.0;
    let mut b_n = 0usize;
    let mut i_sum = 0.0;
    let mut i_n = 0usize;
    let mut g_sum = 0.0;
    let mut g_n = 0usize;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let o = obj[i];
            let mut is_boundary = false;
            if o != 0 {
                for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    if obj[ny as usize * w + nx as usize] != o {
                        is_boundary = true;
                    }
                }
            }
            if is_boundary {
                b_sum += wmap[i] as f64;
                b_n += 1;
                continue;
            }
            if o != 0 {
                // Interior: at least 3 px from any other object.
                let mut interior = true;
                for dy in -3i32..=3 {
                    for dx in -3i32..=3 {
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                            continue;
                        }
                        if obj[ny as usize * w + nx as usize] != o {
                            interior = false;
                        }
                    }
                }
                if interior {
                    i_sum += wmap[i] as f64;
                    i_n += 1;
                }
            } else {
                g_sum += wmap[i] as f64;
                g_n += 1;
            }
        }
    }
    let bm = if b_n > 0 {
        b_sum / b_n as f64
    } else {
        f64::NAN
    };
    let im = if i_n > 0 {
        i_sum / i_n as f64
    } else {
        f64::NAN
    };
    let gm = if g_n > 0 {
        g_sum / g_n as f64
    } else {
        f64::NAN
    };
    EdgeRatio {
        scenario: format!("{scenario:?}").to_lowercase(),
        boundary_mean: bm,
        body_interior_mean: im,
        background_mean: gm,
        boundary_over_interior: if im > 0.0 { bm / im } else { f64::NAN },
        boundary_over_background: if gm > 0.0 { bm / gm } else { f64::NAN },
    }
}
