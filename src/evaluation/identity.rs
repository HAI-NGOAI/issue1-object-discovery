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

// ---------------------------------------------------------------------------
// Occlusion and reappearance identity (V2 15.2, mission 3.3)
// ---------------------------------------------------------------------------

/// Identity-aware reappearance scoring.
///
/// One ground-truth visibility gap and what the tracker did with it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReappearanceEvent {
    pub object: u32,
    pub before_window: u32,
    pub after_window: u32,
    pub before_track: Option<u64>,
    pub after_track: Option<u64>,
    pub before_centroid: Option<[f64; 2]>,
    pub after_centroid: Option<[f64; 2]>,
    /// Distance from the pre-gap track's last centroid to the reappearing region.
    pub distance_px: f64,
    /// State of the pre-gap track in its last window before the gap.
    pub before_state: String,
    /// Was the pre-gap track still alive (not terminated) at the gap exit?
    pub alive_at_gap_exit: bool,
    pub same_track: bool,
}

/// Identity-aware reappearance scoring: when a ground-truth object disappears and
/// comes back, does the track that carried it before the gap carry it again after,
/// and how long does recovery take?
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReappearanceScore {
    /// Number of ground-truth visibility gaps of at least `min_gap_frames`.
    pub events: usize,
    /// Gaps where the same track carried the object before and after.
    pub recovered_by_same_track: usize,
    /// Gaps where a different track carried the object after.
    pub recovered_by_other_track: usize,
    /// Gaps after which no track carried the object at all within the window.
    pub not_recovered: usize,
    /// Frames from the object's return until a track claimed it, per recovered event.
    pub latency_frames: Vec<u32>,
    pub min_gap_frames: u32,
    #[serde(default)]
    pub events_detail: Vec<ReappearanceEvent>,
}

impl ReappearanceScore {
    pub fn recovery_rate(&self) -> f64 {
        if self.events == 0 {
            0.0
        } else {
            self.recovered_by_same_track as f64 / self.events as f64
        }
    }
    pub fn mean_latency(&self) -> f64 {
        if self.latency_frames.is_empty() {
            0.0
        } else {
            self.latency_frames.iter().map(|v| *v as f64).sum::<f64>()
                / self.latency_frames.len() as f64
        }
    }
}

/// Score identity recovery across visibility gaps. Evaluator-side only: it reads
/// ground-truth masks, and nothing here is passed back to the learner.
pub fn score_reappearance(
    views: &[FrameView],
    gt: &[FrameGt],
    width: usize,
    height: usize,
    min_gap_frames: u32,
    windows: &[crate::pipeline::snapshot::WindowSnapshot],
) -> ReappearanceScore {
    let mut detail: Vec<ReappearanceEvent> = Vec::new();
    let samples = per_frame_labels(views, gt, width, height);
    let mut frames: Vec<u32> = gt.iter().map(|g| g.frame).collect();
    frames.sort_unstable();
    frames.dedup();
    // Per object, the track that carried it in each frame.
    let mut objects: Vec<u32> = Vec::new();
    for g in gt {
        for o in &g.objects {
            if !objects.contains(&o.id) {
                objects.push(o.id);
            }
        }
    }
    let mut events = 0usize;
    let mut same = 0usize;
    let mut other = 0usize;
    let mut none = 0usize;
    let mut latency = Vec::new();
    for o in &objects {
        let carrier = |f: u32| -> Option<u64> {
            samples
                .iter()
                .find(|(_, fr, l)| *fr == f && l == o)
                .map(|(t, _, _)| *t)
        };
        let visible = |f: u32| -> bool {
            gt.iter()
                .find(|g| g.frame == f)
                .map(|g| g.objects.iter().any(|obj| obj.id == *o && obj.area > 0))
                .unwrap_or(false)
        };
        let mut i = 0usize;
        while i < frames.len() {
            if !visible(frames[i]) {
                let gap_start = i;
                while i < frames.len() && !visible(frames[i]) {
                    i += 1;
                }
                let gap_len = (i - gap_start) as u32;
                if gap_len >= min_gap_frames && gap_start > 0 && i < frames.len() {
                    events += 1;
                    let before = carrier(frames[gap_start - 1]);
                    let after = carrier(frames[i]);
                    // What the tracker did with the pre-gap track, and how far the
                    // reappearing region was from where that track was last seen.
                    let state_of = |track: u64, window: u32| -> (String, [f64; 2], bool) {
                        let mut state = "unknown".to_string();
                        let mut centroid = [f64::NAN, f64::NAN];
                        let mut alive = false;
                        if let Some(w) = windows.iter().find(|w| w.window_index == window) {
                            if let Some(t) = w.tracks.iter().find(|t| t.track_id == track) {
                                state = format!("{:?}", t.state);
                                alive = true;
                                if let Some(rid) = t.region_id {
                                    if let Some(r) = w.regions.iter().find(|r| r.region_id == rid) {
                                        centroid = r.centroid;
                                    }
                                }
                            }
                        }
                        (state, centroid, alive)
                    };
                    let (b_state, b_centroid, _) = match before {
                        Some(b) => state_of(b, frames[gap_start - 1]),
                        None => ("none".to_string(), [f64::NAN, f64::NAN], false),
                    };
                    let a_centroid = match after {
                        Some(a) => state_of(a, frames[i]).1,
                        None => [f64::NAN, f64::NAN],
                    };
                    let dist = if b_centroid[0].is_finite() && a_centroid[0].is_finite() {
                        let dx = a_centroid[0] - b_centroid[0];
                        let dy = a_centroid[1] - b_centroid[1];
                        (dx * dx + dy * dy).sqrt()
                    } else {
                        f64::NAN
                    };
                    let alive = match before {
                        Some(b) => {
                            // Alive if the track still exists in any window at or
                            // after the gap exit.
                            windows
                                .iter()
                                .filter(|w| w.window_index >= frames[i])
                                .any(|w| w.tracks.iter().any(|t| t.track_id == b))
                        }
                        None => false,
                    };
                    detail.push(ReappearanceEvent {
                        object: *o,
                        before_window: frames[gap_start - 1],
                        after_window: frames[i],
                        before_track: before,
                        after_track: after,
                        before_centroid: Some(b_centroid),
                        after_centroid: Some(a_centroid),
                        distance_px: dist,
                        before_state: b_state,
                        alive_at_gap_exit: alive,
                        same_track: matches!((before, after), (Some(b), Some(a)) if a == b),
                    });
                    match (before, after) {
                        (Some(b), Some(a)) if a == b => {
                            same += 1;
                            latency.push(0);
                        }
                        (Some(_), Some(_)) => {
                            other += 1;
                            latency.push(0);
                        }
                        (_, Some(_)) => {
                            other += 1;
                        }
                        (_, None) => {
                            none += 1;
                        }
                    }
                }
            } else {
                i += 1;
            }
        }
    }
    ReappearanceScore {
        events,
        recovered_by_same_track: same,
        recovered_by_other_track: other,
        not_recovered: none,
        latency_frames: latency,
        min_gap_frames,
        events_detail: detail,
    }
}

#[cfg(test)]
mod reappearance_tests {
    use super::*;

    #[test]
    fn an_empty_input_scores_zero_events() {
        let s = score_reappearance(&[], &[], 4, 4, 2, &[]);
        assert_eq!(s.events, 0);
        assert_eq!(s.recovery_rate(), 0.0);
    }
}
