//! Balanced pair F1 (D-2) and the baselines that must be reported beside it.
//!
//! V1's pair F1 is dominated by a label-imbalance constant: with two objects of
//! sizes `s1`, `s2`, "merge everything" scores `2·same / (2·same + cross)`,
//! which depends only on the size ratio and reaches 1.000 whenever one object
//! has a single track. A method can therefore look good by merging everything.
//!
//! The registered metric is a separation F1, averaged over ground-truth object
//! pairs so that no pair of objects can dominate:
//!
//! ```text
//! for each unordered pair of objects (i, j):
//!   tp_ij = cross pairs (one track on i, one on j) placed in different groups
//!   fn_ij = cross pairs placed in the same group        (a false merge)
//!   fp_ij = within-object pairs of i or of j split into different groups
//!           (a false split, counted once against the pair)
//!   F1_ij = 2·tp_ij / (2·tp_ij + fp_ij + fn_ij)
//! Balanced pair F1 = mean over object pairs
//! ```
//!
//! Merge-everything scores exactly 0, over-segmentation scores below 1, and a
//! perfect partition scores 1, whatever the object sizes are.
//!
//! **Note on the master file.** Section 4.2 of `ISSUE1_MASTER_CLOSURE.md` gives
//! the formula `F1_ij = 2·tp_ij / (2·tp_ij + fp_ij + fn_ij)` but describes
//! `tp_ij` and `fp_ij` with the same set of pairs ("put in same group"), which
//! cannot both be right. The reading implemented here is the one that fixes the
//! defect the section names: the separation decision is the positive class, so
//! merging everything scores 0 instead of a size-dependent constant. V1-style
//! pair F1 and merge-everything F1 are still reported as columns so the change
//! is auditable against the v1 numbers.
//!
//! Both v1 and V2 datasets reduce to `&[(track_id, object_label)]`, which is
//! what `evaluation::grouping::track_labels` already produces.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectPairF1 {
    pub a: u32,
    pub b: u32,
    /// Cross pairs correctly placed in different groups.
    pub tp: f64,
    /// Within-object pairs incorrectly split.
    pub fp: f64,
    /// Cross pairs incorrectly placed in the same group.
    pub fn_: f64,
    pub f1: f64,
    /// All cross pairs between the two objects.
    pub cross_pairs: f64,
    /// Cross pairs that were merged.
    pub merged_pairs: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairF1Report {
    /// The registered metric: mean of `F1_ij` over object pairs.
    pub balanced_pair_f1: f64,
    pub per_object_pair: Vec<ObjectPairF1>,
    /// Merge-everything baseline, as a column (D-2: report it, do not compete).
    pub merge_everything_f1: f64,
    /// Over-segmentation baseline: every track is its own unit.
    pub over_segmentation_f1: f64,
    /// V1-style pair F1 (same-object pairs are the positive class), for
    /// comparison with the v1 numbers only.
    pub v1_pair_f1: f64,
    pub v1_merge_everything_f1: f64,
    pub tracks_scored: usize,
    pub objects: usize,
}

/// One track's label, after duplicates from per-frame sampling are collapsed by
/// majority vote. A track that spans frames appears once.
fn majority_labels(labels: &[(u64, u32)]) -> Vec<(u64, u32)> {
    let mut per_track: BTreeMap<u64, BTreeMap<u32, usize>> = BTreeMap::new();
    for (track, label) in labels {
        if *label == 0 {
            continue;
        }
        *per_track
            .entry(*track)
            .or_default()
            .entry(*label)
            .or_insert(0) += 1;
    }
    let mut out = Vec::new();
    for (track, counts) in per_track {
        let mut best: Option<(u32, usize)> = None;
        let mut tie = false;
        for (label, n) in counts {
            match best {
                Some((_, bn)) if bn > n => {}
                Some((bl, bn)) if bn == n && bl != label => tie = true,
                _ => best = Some((label, n)),
            }
        }
        if let Some((label, _)) = best {
            if !tie {
                out.push((track, label));
            }
        }
    }
    out
}

struct Scored {
    tracks: usize,
    objects: usize,
    pairs: Vec<ObjectPairF1>,
    balanced: f64,
    v1_tp: f64,
    v1_fp: f64,
    v1_fn_: f64,
}

fn score(labels: &[(u64, u32)], group_of: &dyn Fn(u64) -> Option<u32>) -> Scored {
    let resolved = majority_labels(labels);
    let mut per_object: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (track, label) in &resolved {
        if let Some(g) = group_of(*track) {
            per_object.entry(*label).or_default().push(g);
        }
    }
    let objects: Vec<u32> = per_object.keys().copied().collect();
    let mut pairs = Vec::new();
    let mut v1_tp = 0.0;
    let mut v1_fp = 0.0;
    let mut v1_fn = 0.0;
    // V1-style pairwise counts over every scored track pair.
    let all: Vec<(u64, u32, u32)> = resolved
        .iter()
        .filter_map(|(t, l)| group_of(*t).map(|g| (*t, *l, g)))
        .collect();
    for i in 0..all.len() {
        for j in (i + 1)..all.len() {
            let same_gt = all[i].1 == all[j].1;
            let same_pred = all[i].2 == all[j].2;
            match (same_gt, same_pred) {
                (true, true) => v1_tp += 1.0,
                (false, true) => v1_fp += 1.0,
                (true, false) => v1_fn += 1.0,
                (false, false) => {}
            }
        }
    }
    for a in 0..objects.len() {
        for b in (a + 1)..objects.len() {
            let ga = &per_object[&objects[a]];
            let gb = &per_object[&objects[b]];
            let mut tp = 0.0;
            let mut fn_ = 0.0;
            let mut cross = 0.0;
            let mut merged = 0.0;
            for x in ga {
                for y in gb {
                    cross += 1.0;
                    if x == y {
                        fn_ += 1.0;
                        merged += 1.0;
                    } else {
                        tp += 1.0;
                    }
                }
            }
            let mut fp = 0.0;
            for group in [ga, gb] {
                for i in 0..group.len() {
                    for j in (i + 1)..group.len() {
                        if group[i] != group[j] {
                            fp += 1.0;
                        }
                    }
                }
            }
            let denom = 2.0 * tp + fp + fn_;
            let f1 = if denom > 0.0 { 2.0 * tp / denom } else { 0.0 };
            pairs.push(ObjectPairF1 {
                a: objects[a],
                b: objects[b],
                tp,
                fp,
                fn_,
                f1,
                cross_pairs: cross,
                merged_pairs: merged,
            });
        }
    }
    let balanced = if pairs.is_empty() {
        0.0
    } else {
        pairs.iter().map(|p| p.f1).sum::<f64>() / pairs.len() as f64
    };
    Scored {
        tracks: all.len(),
        objects: objects.len(),
        pairs,
        balanced,
        v1_tp,
        v1_fp,
        v1_fn_: v1_fn,
    }
}

fn v1_f1(tp: f64, fp: f64, fn_: f64) -> f64 {
    let precision = if tp + fp > 0.0 { tp / (tp + fp) } else { 0.0 };
    let recall = if tp + fn_ > 0.0 { tp / (tp + fn_) } else { 0.0 };
    if precision + recall > 0.0 {
        2.0 * precision * recall / (precision + recall)
    } else {
        0.0
    }
}

/// Compute the registered balanced pair F1 plus the baselines that must be
/// reported beside it. `labels` is `(track_id, ground_truth_object)` with `0`
/// for background; `group_of` maps a track to its predicted group.
pub fn balanced_pair_f1(
    labels: &[(u64, u32)],
    group_of: &dyn Fn(u64) -> Option<u32>,
) -> PairF1Report {
    let main = score(labels, group_of);
    let merge = score(labels, &|_| Some(0u32));
    let over = score(labels, &|t| Some(t as u32));
    PairF1Report {
        balanced_pair_f1: main.balanced,
        per_object_pair: main.pairs,
        merge_everything_f1: merge.balanced,
        over_segmentation_f1: over.balanced,
        v1_pair_f1: v1_f1(main.v1_tp, main.v1_fp, main.v1_fn_),
        v1_merge_everything_f1: v1_f1(merge.v1_tp, merge.v1_fp, merge.v1_fn_),
        tracks_scored: main.tracks,
        objects: main.objects,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_objects(n_a: u32, n_b: u32) -> Vec<(u64, u32)> {
        let mut labels = Vec::new();
        for i in 0..n_a {
            labels.push((i as u64, 1u32));
        }
        for i in 0..n_b {
            labels.push(((100 + i) as u64, 2u32));
        }
        labels
    }

    #[test]
    fn a_perfect_partition_scores_one() {
        let labels = two_objects(4, 3);
        let r = balanced_pair_f1(&labels, &|t| Some(if t < 100 { 1 } else { 2 }));
        assert!((r.balanced_pair_f1 - 1.0).abs() < 1e-9);
        assert!((r.v1_pair_f1 - 1.0).abs() < 1e-9);
        assert_eq!(r.objects, 2);
        assert_eq!(r.tracks_scored, 7);
    }

    #[test]
    fn merging_everything_scores_zero_and_so_does_the_v1_column() {
        let labels = two_objects(4, 3);
        let r = balanced_pair_f1(&labels, &|_| Some(7));
        assert_eq!(r.balanced_pair_f1, 0.0);
        assert!(r.merge_everything_f1 == 0.0);
        assert!(r.v1_merge_everything_f1 > 0.0);
    }

    #[test]
    fn the_v1_constant_depends_on_the_size_ratio_but_the_balanced_metric_does_not() {
        let balanced = two_objects(6, 6);
        let imbalanced = two_objects(6, 1);
        let a = balanced_pair_f1(&balanced, &|_| Some(0));
        let b = balanced_pair_f1(&imbalanced, &|_| Some(0));
        assert_eq!(a.balanced_pair_f1, 0.0);
        assert_eq!(b.balanced_pair_f1, 0.0);
        // V1's merge-everything score is much higher when one object has a
        // single track, which is exactly the label-imbalance constant D-2 names.
        assert!(b.v1_merge_everything_f1 > a.v1_merge_everything_f1 + 0.15);
    }

    #[test]
    fn over_segmentation_is_penalised() {
        let labels = two_objects(4, 4);
        let r = balanced_pair_f1(&labels, &|t| Some(t as u32));
        assert!(r.balanced_pair_f1 < 0.85);
        assert!(r.balanced_pair_f1 > 0.5);
        assert_eq!(r.over_segmentation_f1, r.balanced_pair_f1);
    }

    #[test]
    fn a_single_false_merge_is_charged_to_the_right_object_pair() {
        // Three objects; only object 1 and 2 are merged.
        let mut labels = two_objects(3, 3);
        for i in 0..3u32 {
            labels.push(((200 + i) as u64, 3u32));
        }
        let r = balanced_pair_f1(&labels, &|t| {
            if t >= 200 {
                Some(3)
            } else {
                Some(1)
            }
        });
        assert_eq!(r.per_object_pair.len(), 3);
        let merged = r
            .per_object_pair
            .iter()
            .find(|p| p.a == 1 && p.b == 2)
            .unwrap();
        assert_eq!(merged.merged_pairs, 9.0);
        assert_eq!(merged.f1, 0.0);
        let clean = r
            .per_object_pair
            .iter()
            .find(|p| p.a == 1 && p.b == 3)
            .unwrap();
        assert_eq!(clean.f1, 1.0);
        // Mean over three pairs: (0 + 1 + 1) / 3.
        assert!((r.balanced_pair_f1 - 2.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn duplicate_per_frame_labels_collapse_to_one_vote_per_track() {
        let labels = vec![(1u64, 1u32), (1, 1), (1, 2), (2, 1), (3, 2)];
        // Track 1 has two votes for object 1 and one for object 2: majority 1.
        let r = balanced_pair_f1(&labels, &|t| Some(t as u32));
        assert_eq!(r.tracks_scored, 3);
    }

    #[test]
    fn background_tracks_are_excluded() {
        let mut labels = two_objects(3, 3);
        labels.push((999, 0));
        let r = balanced_pair_f1(&labels, &|t| Some(t as u32));
        assert_eq!(r.tracks_scored, 6);
    }

    #[test]
    fn an_empty_partition_reports_zero_without_panicking() {
        let r = balanced_pair_f1(&[], &|_| Some(0));
        assert_eq!(r.balanced_pair_f1, 0.0);
        assert_eq!(r.tracks_scored, 0);
    }
}
