//! Evaluator-side metrics (spec section 10). Ground truth is read only here.

use super::types::{FrameTruth, SupportComponent};
use std::collections::HashMap;

#[derive(Debug, Clone, serde::Serialize)]
pub struct ScenarioMetrics {
    pub scenario: String,
    pub condition: String,
    pub method: String,
    pub objects: usize,
    pub components: usize,
    pub mean_fragmentation: f64,
    /// Components that overlap the object at all: the honest count of pieces an object is
    /// split into. The IoU-thresholded count above collapses to zero for a heavily
    /// over-segmented baseline, which inverts the comparison, so both are always reported.
    pub mean_covering_components: f64,
    /// Largest single component's share of the object's pixels.
    pub coverage_fraction: f64,
    /// Object-scoped precision: the share of the covering component's pixels that fall on
    /// the object. Frame-scoped precision is structurally low here because every motion
    /// layer covers background too, so it cannot distinguish a good layer from a bad one.
    pub object_precision: f64,
    /// Object-scoped recall: the share of the object covered by its largest component.
    pub object_recall: f64,
    pub median_fragmentation: f64,
    pub worst_fragmentation: usize,
    pub pixel_purity: f64,
    pub mean_iou: f64,
    pub foreground_precision: f64,
    pub foreground_recall: f64,
    pub false_merge_rate: f64,
    pub pair_precision: f64,
    pub pair_recall: f64,
    pub pair_f1: f64,
    /// Distinct motion modes covering the annotated object, and the largest one's share of
    /// the object. Together these say whether the body is split by mode assignment or by
    /// disconnected labelling.
    pub object_modes: usize,
    pub largest_mode_share: f64,
    pub mode_count: usize,
    pub gt_mode_count: usize,
    /// Ground-truth mode count for whole-frame sampling: the object's motion modes plus the
    /// static background as one further observable motion process. Inference samples the whole
    /// frame (flow_observations::from_flow covers every pixel), so this, not `gt_mode_count`, is
    /// the reference the mode count should be compared against.
    pub gt_mode_count_whole_frame: usize,
    pub mode_ari: f64,
}

/// Component label image from the components and their pixels is not stored, so the
/// per-pixel component id comes from the labels vector produced alongside.
pub fn evaluate(
    scenario: &str,
    condition: &str,
    method: &str,
    truth: &FrameTruth,
    comp_of_pixel: &[i32],
    mode_of_pixel: &[i32],
    components: &[SupportComponent],
    tau_overlap: f64,
) -> ScenarioMetrics {
    let n = truth.object_id.len();
    let mut gt_objects: Vec<u16> = truth
        .object_id
        .iter()
        .cloned()
        .filter(|v| *v != 0)
        .collect();
    gt_objects.sort_unstable();
    gt_objects.dedup();
    let objects = gt_objects.len();

    // Per object: how many components significantly overlap it.
    let mut frag: Vec<usize> = Vec::new();
    for o in &gt_objects {
        let mut counted = 0usize;
        let mut seen: Vec<i32> = Vec::new();
        for i in 0..n {
            if truth.object_id[i] != *o {
                continue;
            }
            let c = comp_of_pixel[i];
            if c >= 0 && !seen.contains(&c) {
                seen.push(c);
            }
        }
        for c in seen {
            let mut inter = 0usize;
            let mut union = 0usize;
            for i in 0..n {
                let in_c = comp_of_pixel[i] == c;
                let in_o = truth.object_id[i] == *o;
                if in_c && in_o {
                    inter += 1;
                }
                if in_c || in_o {
                    union += 1;
                }
            }
            if union > 0 && inter as f64 / union as f64 >= tau_overlap {
                counted += 1;
            }
        }
        frag.push(counted);
    }
    // Coverage-based counts, reported alongside the IoU-thresholded count.
    let mut covering: Vec<usize> = Vec::new();
    let mut coverage: Vec<f64> = Vec::new();
    for o in &gt_objects {
        let mut obj_pixels = 0usize;
        let mut per_comp: std::collections::HashMap<i32, usize> = std::collections::HashMap::new();
        for i in 0..n {
            if truth.object_id[i] != *o {
                continue;
            }
            obj_pixels += 1;
            let c = comp_of_pixel[i];
            if c >= 0 {
                *per_comp.entry(c).or_insert(0) += 1;
            }
        }
        covering.push(per_comp.len());
        let best = per_comp.values().cloned().max().unwrap_or(0);
        coverage.push(if obj_pixels > 0 {
            best as f64 / obj_pixels as f64
        } else {
            0.0
        });
    }
    // Object-scoped precision and recall, from the largest covering component per object.
    let mut prec_sum = 0.0f64;
    let mut rec_sum = 0.0f64;
    for o in &gt_objects {
        let mut per_comp: std::collections::HashMap<i32, (usize, usize)> =
            std::collections::HashMap::new();
        let mut obj_px = 0usize;
        for i in 0..n {
            let in_obj = truth.object_id[i] == *o;
            if in_obj {
                obj_px += 1;
            }
            let c = comp_of_pixel[i];
            if c < 0 {
                continue;
            }
            let e = per_comp.entry(c).or_insert((0, 0));
            e.1 += 1;
            if in_obj {
                e.0 += 1;
            }
        }
        let best = per_comp
            .values()
            .max_by_key(|(inter, _)| *inter)
            .cloned()
            .unwrap_or((0, 1));
        prec_sum += if best.1 > 0 {
            best.0 as f64 / best.1 as f64
        } else {
            0.0
        };
        rec_sum += if obj_px > 0 {
            best.0 as f64 / obj_px as f64
        } else {
            0.0
        };
    }
    let object_precision = if gt_objects.is_empty() {
        0.0
    } else {
        prec_sum / gt_objects.len() as f64
    };
    let object_recall = if gt_objects.is_empty() {
        0.0
    } else {
        rec_sum / gt_objects.len() as f64
    };
    let mean_covering = if covering.is_empty() {
        0.0
    } else {
        covering.iter().sum::<usize>() as f64 / covering.len() as f64
    };
    let coverage_fraction = if coverage.is_empty() {
        0.0
    } else {
        coverage.iter().sum::<f64>() / coverage.len() as f64
    };
    let mean_frag = if frag.is_empty() {
        0.0
    } else {
        frag.iter().sum::<usize>() as f64 / frag.len() as f64
    };
    let mut sorted = frag.clone();
    sorted.sort_unstable();
    let median_frag = if sorted.is_empty() {
        0.0
    } else {
        sorted[sorted.len() / 2] as f64
    };
    let worst = sorted.last().cloned().unwrap_or(0);

    // Pixel purity: fraction of a component's pixels that belong to its majority object.
    let mut counts: HashMap<(i32, u16), usize> = HashMap::new();
    let mut comp_totals: HashMap<i32, usize> = HashMap::new();
    for i in 0..n {
        let c = comp_of_pixel[i];
        if c < 0 {
            continue;
        }
        *counts.entry((c, truth.object_id[i])).or_insert(0) += 1;
        *comp_totals.entry(c).or_insert(0) += 1;
    }
    let mut pure_sum = 0.0;
    let mut comp_count = 0.0;
    for (c, total) in &comp_totals {
        let mut best = 0usize;
        for ((cc, _), v) in &counts {
            if cc == c {
                best = best.max(*v);
            }
        }
        pure_sum += best as f64 / (*total).max(1) as f64;
        comp_count += 1.0;
    }
    let pixel_purity = if comp_count > 0.0 {
        pure_sum / comp_count
    } else {
        0.0
    };

    // Foreground precision/recall and mean IoU against all annotated objects together.
    let mut tp = 0usize;
    let mut fp = 0usize;
    let mut fnn = 0usize;
    for i in 0..n {
        let pred =
            comp_of_pixel[i] >= 0 && components.iter().any(|c| c.id as i32 == comp_of_pixel[i]);
        let gt = truth.object_id[i] != 0;
        match (pred, gt) {
            (true, true) => tp += 1,
            (true, false) => fp += 1,
            (false, true) => fnn += 1,
            _ => {}
        }
    }
    let fg_prec = if tp + fp > 0 {
        tp as f64 / (tp + fp) as f64
    } else {
        0.0
    };
    let fg_rec = if tp + fnn > 0 {
        tp as f64 / (tp + fnn) as f64
    } else {
        0.0
    };
    let mut iou_sum = 0.0;
    for o in &gt_objects {
        let mut inter = 0usize;
        let mut union = 0usize;
        for i in 0..n {
            let pred =
                comp_of_pixel[i] >= 0 && components.iter().any(|c| c.id as i32 == comp_of_pixel[i]);
            let in_o = truth.object_id[i] == *o;
            if pred && in_o {
                inter += 1;
            }
            if pred || in_o {
                union += 1;
            }
        }
        iou_sum += if union > 0 {
            inter as f64 / union as f64
        } else {
            0.0
        };
    }
    let mean_iou = if objects > 0 {
        iou_sum / objects as f64
    } else {
        0.0
    };

    // Pair metrics over sampled pixels with a deterministic stride.
    let stride = (n / 4000).max(1);
    let idx: Vec<usize> = (0..n).step_by(stride).collect();
    let mut p_tp = 0usize;
    let mut p_fp = 0usize;
    let mut p_fn = 0usize;
    let mut fm_num = 0usize;
    let mut fm_den = 0usize;
    for a in 0..idx.len() {
        for b in (a + 1)..idx.len() {
            let (i, j) = (idx[a], idx[b]);
            let (gi, gj) = (truth.object_id[i], truth.object_id[j]);
            if gi == 0 || gj == 0 {
                continue;
            }
            let same_gt = gi == gj;
            let same_pred = comp_of_pixel[i] >= 0 && comp_of_pixel[i] == comp_of_pixel[j];
            if same_gt && same_pred {
                p_tp += 1;
            } else if same_pred {
                p_fp += 1;
            } else if same_gt {
                p_fn += 1;
            }
            if !same_gt {
                fm_den += 1;
                if same_pred {
                    fm_num += 1;
                }
            }
        }
    }
    let pair_prec = if p_tp + p_fp > 0 {
        p_tp as f64 / (p_tp + p_fp) as f64
    } else {
        0.0
    };
    let pair_rec = if p_tp + p_fn > 0 {
        p_tp as f64 / (p_tp + p_fn) as f64
    } else {
        0.0
    };
    let pair_f1 = if pair_prec + pair_rec > 0.0 {
        2.0 * pair_prec * pair_rec / (pair_prec + pair_rec)
    } else {
        0.0
    };
    let false_merge = if fm_den > 0 {
        fm_num as f64 / fm_den as f64
    } else {
        0.0
    };

    // How many motion modes cover the object, and how dominant the largest is.
    let mut object_modes = 0usize;
    let mut largest_mode_share = 0.0f64;
    if let Some(first) = gt_objects.first() {
        let mut per_mode: std::collections::HashMap<i32, usize> = std::collections::HashMap::new();
        let mut obj_px = 0usize;
        for i in 0..n {
            if truth.object_id[i] != *first || mode_of_pixel[i] < 0 {
                continue;
            }
            obj_px += 1;
            *per_mode.entry(mode_of_pixel[i]).or_insert(0) += 1;
        }
        object_modes = per_mode.len();
        let best = per_mode.values().cloned().max().unwrap_or(0);
        largest_mode_share = if obj_px > 0 {
            best as f64 / obj_px as f64
        } else {
            0.0
        };
    }

    // Motion-mode agreement.
    let mut gt_modes: Vec<u16> = truth.mode_id.iter().cloned().filter(|v| *v != 0).collect();
    gt_modes.sort_unstable();
    gt_modes.dedup();
    let (mode_ari, _) = ari(
        &mode_of_pixel.iter().map(|m| *m as i32).collect::<Vec<_>>(),
        &truth.mode_id.iter().map(|m| *m as i32).collect::<Vec<_>>(),
        &truth
            .object_id
            .iter()
            .map(|o| *o as i32)
            .collect::<Vec<_>>(),
    );

    ScenarioMetrics {
        scenario: scenario.to_string(),
        condition: condition.to_string(),
        method: method.to_string(),
        objects,
        components: components.len(),
        mean_fragmentation: mean_frag,
        mean_covering_components: mean_covering,
        coverage_fraction,
        object_precision,
        object_recall,
        median_fragmentation: median_frag,
        worst_fragmentation: worst,
        pixel_purity,
        mean_iou,
        foreground_precision: fg_prec,
        foreground_recall: fg_rec,
        false_merge_rate: false_merge,
        pair_precision: pair_prec,
        pair_recall: pair_rec,
        pair_f1,
        object_modes,
        largest_mode_share,
        mode_count: mode_of_pixel
            .iter()
            .filter(|m| **m >= 0)
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        gt_mode_count: gt_modes.len(),
        gt_mode_count_whole_frame: gt_modes.len() + 1,
        mode_ari: mode_ari,
    }
}

/// ARI between predicted mode ids and ground-truth mode ids over foreground pixels.
pub fn ari(pred: &[i32], gt: &[i32], object: &[i32]) -> (f64, f64) {
    let mut joint: HashMap<(i32, i32), usize> = HashMap::new();
    let mut a: HashMap<i32, usize> = HashMap::new();
    let mut b: HashMap<i32, usize> = HashMap::new();
    let mut n = 0usize;
    for i in 0..gt.len() {
        if object[i] == 0 || pred[i] < 0 {
            continue;
        }
        n += 1;
        *joint.entry((pred[i], gt[i])).or_insert(0) += 1;
        *a.entry(pred[i]).or_insert(0) += 1;
        *b.entry(gt[i]).or_insert(0) += 1;
    }
    if n < 2 {
        return (0.0, 0.0);
    }
    let c2 = |x: usize| (x as f64) * (x as f64 - 1.0) / 2.0;
    let sj: f64 = joint.values().map(|v| c2(*v)).sum();
    let sa: f64 = a.values().map(|v| c2(*v)).sum();
    let sb: f64 = b.values().map(|v| c2(*v)).sum();
    let tot = c2(n);
    let exp = if tot > 0.0 { sa * sb / tot } else { 0.0 };
    let maxi = 0.5 * (sa + sb);
    let ari = if (maxi - exp).abs() > 1e-12 {
        (sj - exp) / (maxi - exp)
    } else {
        0.0
    };
    (ari, 0.0)
}
