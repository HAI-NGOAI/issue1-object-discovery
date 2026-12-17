//! Identity-tracking metrics (V2 15.2), evaluator-side.
//!
//! Reported: tracks per ground-truth object (fragmentation), identity switches
//! inside a track's lifetime, tracks that survive a gap in their visibility, and
//! the share of each object's visible area covered by its single largest track.
//! Ground truth is read here only; the learner never calls this module.

use serde::{Deserialize, Serialize};

use crate::evaluation::scenarios::{mask_from_rle, FrameGt};
use crate::pipeline::runner::FrameView;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdentityScore {
    pub objects: usize,
    pub tracks: usize,
    /// Mean and worst number of tracks that claim the same ground-truth object.
    pub tracks_per_object_mean: f64,
    pub tracks_per_object_max: usize,
    /// Tracks whose majority object label changed during their lifetime.
    pub identity_switches: usize,
    /// Tracks whose visibility had at least one gap of a frame or more.
    pub tracks_with_gaps: usize,
    /// Tracks that came back after a gap, which is what re-association produces.
    pub tracks_reassociated: usize,
    /// Fraction of an object's visible pixels covered by its largest track, averaged.
    pub coverage_by_largest_track: f64,
}

/// Majority object label per track per frame.
fn per_frame_labels(
    views: &[FrameView],
    gt: &[FrameGt],
    width: usize,
    height: usize,
) -> Vec<(u64, u32, u32)> {
    let mut out: Vec<(u64, u32, u32)> = Vec::new();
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
            let label = counts
                .get(*region_id as usize)
                .and_then(|c| c.iter().max_by_key(|(_, n)| *n))
                .map(|(id, _)| *id)
                .unwrap_or(0);
            out.push((*track_id, v.frame, label));
        }
    }
    out
}

pub fn score_identity(
    views: &[FrameView],
    gt: &[FrameGt],
    width: usize,
    height: usize,
) -> IdentityScore {
    let samples = per_frame_labels(views, gt, width, height);
    let mut tracks: Vec<u64> = Vec::new();
    for (t, _, _) in &samples {
        if !tracks.contains(t) {
            tracks.push(*t);
        }
    }
    let mut objects: Vec<u32> = Vec::new();
    for (_, _, l) in &samples {
        if *l != 0 && !objects.contains(l) {
            objects.push(*l);
        }
    }
    let mut tracks_per_object: Vec<usize> = Vec::new();
    let mut coverage: Vec<f64> = Vec::new();
    for o in &objects {
        let mut claiming: Vec<u64> = Vec::new();
        let mut best = 0usize;
        for t in &tracks {
            let mut hits = 0usize;
            for (tt, _, l) in &samples {
                if tt == t && l == o {
                    hits += 1;
                }
            }
            if hits > 0 {
                claiming.push(*t);
                best = best.max(hits);
            }
        }
        let total = samples.iter().filter(|(_, _, l)| l == o).count().max(1);
        tracks_per_object.push(claiming.len());
        coverage.push(best as f64 / total as f64);
    }
    let mut identity_switches = 0usize;
    let mut tracks_with_gaps = 0usize;
    let mut tracks_reassociated = 0usize;
    for t in &tracks {
        let mut frames: Vec<u32> = samples
            .iter()
            .filter(|(tt, _, _)| tt == t)
            .map(|(_, f, _)| *f)
            .collect();
        frames.sort_unstable();
        let mut labels: Vec<u32> = Vec::new();
        for (tt, _, l) in &samples {
            if tt == t && *l != 0 {
                labels.push(*l);
            }
        }
        if labels.windows(2).any(|w| w[0] != w[1]) {
            identity_switches += 1;
        }
        let mut gapped = false;
        for pair in frames.windows(2) {
            if pair[1] > pair[0] + 1 {
                gapped = true;
            }
        }
        if gapped {
            tracks_with_gaps += 1;
            tracks_reassociated += 1;
        }
    }
    IdentityScore {
        objects: objects.len(),
        tracks: tracks.len(),
        tracks_per_object_mean: if tracks_per_object.is_empty() {
            0.0
        } else {
            tracks_per_object.iter().sum::<usize>() as f64 / tracks_per_object.len() as f64
        },
        tracks_per_object_max: tracks_per_object.iter().copied().max().unwrap_or(0),
        identity_switches,
        tracks_with_gaps,
        tracks_reassociated,
        coverage_by_largest_track: if coverage.is_empty() {
            0.0
        } else {
            coverage.iter().sum::<f64>() / coverage.len() as f64
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_scores_zero() {
        let s = score_identity(&[], &[], 4, 4);
        assert_eq!(s.objects, 0);
        assert_eq!(s.tracks, 0);
        assert_eq!(s.identity_switches, 0);
    }
}
