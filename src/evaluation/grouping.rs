//! Evaluator-side grouping metrics (V2 15.1).
//!
//! This module reads ground-truth masks, so it is evaluator-only: the learner
//! never calls it. Predicted groupings come from the relation stage; ground-truth
//! groupings come from the renderer's object masks. Both are reduced to a
//! partition of the same set of region tracks, and compared as pairs.
//!
//! Reported: pairwise precision, recall and F1, plus the false merge and false
//! split rates. Baselines (V2 14.3) run through the same scoring path.

use serde::{Deserialize, Serialize};

use crate::evaluation::scenarios::{mask_from_rle, FrameGt};
use crate::pipeline::runner::FrameView;
use crate::relations::MotionGroup;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupingScore {
    pub method: String,
    pub tracks_scored: usize,
    pub pair_precision: f64,
    pub pair_recall: f64,
    pub pair_f1: f64,
    /// Fraction of same-object track pairs the method put in different groups.
    pub false_split_rate: f64,
    /// Fraction of different-object track pairs the method put in the same group.
    pub false_merge_rate: f64,
    pub groups: usize,
    pub gt_objects: usize,
}

/// Majority ground-truth object label for each track, from the last frame it
/// appears in. `0` means background or no usable overlap.
pub fn track_labels(
    views: &[FrameView],
    gt: &[FrameGt],
    width: usize,
    height: usize,
) -> Vec<(u64, u32)> {
    let mut labels: Vec<(u64, u32)> = Vec::new();
    for v in views {
        let Some(frame_gt) = gt.iter().find(|g| g.frame == v.frame) else {
            continue;
        };
        if v.segmentation.width != width || v.segmentation.height != height {
            continue;
        }
        let n = width * height;
        let masks: Vec<(u32, Vec<u8>)> = frame_gt
            .objects
            .iter()
            .map(|o| (o.id, mask_from_rle(&o.mask_rle, n)))
            .collect();
        // One pass over the frame: count, per region, how many of its pixels fall
        // inside each ground-truth mask.
        let mut counts: Vec<Vec<(u32, usize)>> = vec![Vec::new(); v.segmentation.region_count];
        for idx in 0..n.min(v.segmentation.labels.len()) {
            let region = v.segmentation.labels[idx] as usize;
            for (oid, m) in &masks {
                if m.get(idx).copied().unwrap_or(0) != 0 {
                    let entry = &mut counts[region];
                    match entry.iter_mut().find(|(c, _)| c == oid) {
                        Some(c) => c.1 += 1,
                        None => entry.push((*oid, 1)),
                    }
                }
            }
        }
        for (track_id, region_id, _state) in &v.tracks {
            if labels.iter().any(|(t, _)| t == track_id) {
                continue;
            }
            let best = counts
                .get(*region_id as usize)
                .and_then(|c| c.iter().max_by_key(|(_, n)| *n))
                .map(|(id, _)| *id)
                .unwrap_or(0);
            labels.push((*track_id, best));
        }
    }
    labels
}

fn pairs(n: usize) -> f64 {
    (n * n.saturating_sub(1)) as f64 / 2.0
}

/// Score one predicted partition against the ground-truth partition.
pub fn score_partition(
    method: &str,
    labels: &[(u64, u32)],
    group_of: &dyn Fn(u64) -> Option<u32>,
) -> GroupingScore {
    let mut tp = 0.0;
    let mut fp = 0.0;
    let mut fn_ = 0.0;
    let mut same_gt = 0.0;
    let mut diff_gt = 0.0;
    let mut same_pred = 0.0;
    let mut diff_pred = 0.0;
    let mut scored = 0usize;
    for i in 0..labels.len() {
        for j in (i + 1)..labels.len() {
            let (ti, li) = labels[i];
            let (tj, lj) = labels[j];
            let (Some(gi), Some(gj)) = (group_of(ti), group_of(tj)) else {
                continue;
            };
            // Pairs involving an unlabelled track (background or no usable mask
            // overlap) are excluded rather than treated as a distinct object:
            // counting them as "different objects" would charge every background
            // region as a false merge.
            if li == 0 || lj == 0 {
                continue;
            }
            scored += 1;
            let gt_same = li == lj;
            let pred_same = gi == gj;
            if gt_same {
                same_gt += 1.0;
            } else {
                diff_gt += 1.0;
            }
            if pred_same {
                same_pred += 1.0;
            } else {
                diff_pred += 1.0;
            }
            match (gt_same, pred_same) {
                (true, true) => tp += 1.0,
                (false, true) => fp += 1.0,
                (true, false) => fn_ += 1.0,
                (false, false) => {}
            }
        }
    }
    let precision = if tp + fp > 0.0 { tp / (tp + fp) } else { 0.0 };
    let recall = if tp + fn_ > 0.0 { tp / (tp + fn_) } else { 0.0 };
    let f1 = if precision + recall > 0.0 {
        2.0 * precision * recall / (precision + recall)
    } else {
        0.0
    };
    GroupingScore {
        method: method.to_string(),
        tracks_scored: scored,
        pair_precision: precision,
        pair_recall: recall,
        pair_f1: f1,
        false_split_rate: if same_gt > 0.0 { fn_ / same_gt } else { 0.0 },
        false_merge_rate: if diff_gt > 0.0 { fp / diff_gt } else { 0.0 },
        groups: 0,
        gt_objects: 0,
    }
}

/// Baselines that share the same raw input and the same scoring path (V2 14.3).
pub fn baselines(
    groups: &[MotionGroup],
    labels: &[(u64, u32)],
) -> Vec<GroupingScore> {
    let mut out = Vec::new();
    // Over-segmentation only: every track is its own unit.
    let over = score_partition("over_segmentation_only", labels, &|t| Some(t as u32));
    out.push(over);
    // Relation-stage grouping (the implemented method).
    let pred: Vec<(u64, u32)> = groups
        .iter()
        .flat_map(|g| g.track_ids.iter().map(move |t| (*t, g.group_id)))
        .collect();
    let mut method = score_partition("motion_grouping_with_relations", labels, &|t| {
        pred.iter().find(|(id, _)| *id == t).map(|(_, g)| *g)
    });
    method.groups = groups.len();
    out.push(method);
    // Everything in one group: the trivial merge-everything baseline.
    let mut single = score_partition("single_group", labels, &|t| {
        if pred.iter().any(|(id, _)| *id == t) {
            Some(0)
        } else {
            None
        }
    });
    single.groups = 1;
    out.push(single);
    let _ = pairs;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfect_partition_scores_one() {
        let labels = vec![(1u64, 10u32), (2, 10), (3, 20), (4, 20)];
        let score = score_partition("perfect", &labels, &|t| match t {
            1 | 2 => Some(0),
            _ => Some(1),
        });
        assert!((score.pair_precision - 1.0).abs() < 1e-9);
        assert!((score.pair_recall - 1.0).abs() < 1e-9);
        assert!(score.false_merge_rate < 1e-9);
        assert!(score.false_split_rate < 1e-9);
        assert_eq!(score.tracks_scored, 6);
    }

    #[test]
    fn merging_two_objects_is_counted_as_a_false_merge() {
        let labels = vec![(1u64, 10u32), (2, 10), (3, 20), (4, 20)];
        let score = score_partition("merge", &labels, &|_| Some(0));
        assert!(score.false_merge_rate > 0.0);
        assert!((score.pair_recall - 1.0).abs() < 1e-9);
        assert!(score.pair_precision < 1.0);
    }

    #[test]
    fn splitting_one_object_is_counted_as_a_false_split() {
        let labels = vec![(1u64, 10u32), (2, 10), (3, 20), (4, 20)];
        let score = score_partition("split", &labels, &|t| Some(t as u32));
        assert!(score.false_split_rate > 0.0);
        assert!(score.false_merge_rate < 1e-9);
    }
}
