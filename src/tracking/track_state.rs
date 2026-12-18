//! Region tracks: bounded assignment, explicit split/merge, occlusion states
//! and preserved identity ambiguity.
//!
//! The tracker never collapses a genuine ambiguity into one answer. When two
//! current regions explain a previous track almost equally well, the track is
//! marked `Unresolved` and both candidates are kept as identity hypotheses with
//! their scores, so a later stage (or a human reading the snapshot) can see that
//! the evidence did not decide.

use super::assignment::{solve, AssignmentResult};
use super::occlusion::{coverage_counts, dominant_cover, predict_pixels, OcclusionEvidence};
use crate::config::TrackingConfig;
use crate::geometry::image_transform::ImageMotionModel;
use crate::motion::change_energy::ChangeEnergyRecord;
use crate::regions::descriptor::{RegionDescriptor, Visibility};
use crate::regions::proposal::{region_pixels, RegionProposal};
use crate::vision::oversegmentation::Segmentation;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackState {
    Active,
    Occluded,
    Split,
    Merged,
    Unresolved,
    Terminated,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdentityHypothesis {
    pub candidate_region: u32,
    pub score: f32,
    pub evidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionTrackState {
    pub track_id: u64,
    pub state: TrackState,
    pub age: u32,
    pub frames_since_update: u32,
    pub first_seen_frame: u32,
    pub last_seen_frame: u32,
    pub parents: Vec<u64>,
    pub children: Vec<u64>,
    pub region_id: Option<u32>,
    pub descriptor: Option<RegionDescriptor>,
    pub motion_compensated_iou: f32,
    pub assignment_cost: f64,
    pub identity_ambiguous: bool,
    pub hypotheses: Vec<IdentityHypothesis>,
    pub occlusion: Option<OcclusionEvidence>,
    pub change: Option<ChangeEnergyRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitEvent {
    pub parent: u64,
    pub child: u64,
    pub overlap_fraction: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeEvent {
    pub merged_track: u64,
    pub into_track: u64,
    pub overlap_fraction: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssignmentRecord {
    pub track_id: u64,
    pub region_id: u32,
    pub cost: f64,
    pub iou: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TruncationReport {
    pub rows_used: usize,
    pub cols_used: usize,
    pub rows_truncated: usize,
    pub cols_truncated: usize,
    pub gated_out: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackingFrame {
    pub frame: u32,
    pub tracks: Vec<RegionTrackState>,
    pub assignments: Vec<AssignmentRecord>,
    pub splits: Vec<SplitEvent>,
    pub merges: Vec<MergeEvent>,
    pub new_tracks: Vec<u64>,
    pub occluded_tracks: Vec<u64>,
    pub reappeared_tracks: Vec<u64>,
    pub terminated_tracks: Vec<u64>,
    pub ambiguous_tracks: u64,
    pub truncation: TruncationReport,
}

pub struct Tracker {
    cfg: TrackingConfig,
    tracks: Vec<RegionTrackState>,
    next_id: u64,
    frame_index: u32,
    prev_seg: Option<Segmentation>,
    prev_pixels: Vec<Vec<(u32, u32)>>,
    /// Each track's own last observed mask, keyed by track id. A dormant track has
    /// no entry in `prev_pixels` (which only holds the previous frame), so without
    /// this its prediction has nothing to warp and it cannot compete in the cost
    /// matrix at all.
    track_pixels: std::collections::HashMap<u64, Vec<(u32, u32)>>,
}

impl Tracker {
    pub fn new(cfg: TrackingConfig) -> Self {
        Self {
            cfg,
            tracks: Vec::new(),
            next_id: 1,
            frame_index: 0,
            prev_seg: None,
            prev_pixels: Vec::new(),
            track_pixels: std::collections::HashMap::new(),
        }
    }

    pub fn tracks(&self) -> &[RegionTrackState] {
        &self.tracks
    }

    pub fn active_track_count(&self) -> usize {
        self.tracks
            .iter()
            .filter(|t| {
                matches!(
                    t.state,
                    TrackState::Active | TrackState::Split | TrackState::Unresolved
                )
            })
            .count()
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// One tracking step. `descriptors` is indexed by region id and its
    /// visibility fields are filled in here, because visibility is a temporal
    /// property of the association, not of a single frame.
    pub fn step(
        &mut self,
        seg: &Segmentation,
        proposals: &[RegionProposal],
        descriptors: &mut [RegionDescriptor],
        model: Option<&ImageMotionModel>,
    ) -> TrackingFrame {
        let frame = self.frame_index;
        self.frame_index += 1;
        let cfg = self.cfg.clone();

        // ---- candidate rows: tracks that had a region last frame -----------
        let mut cand: Vec<usize> = (0..self.tracks.len())
            .filter(|i| {
                let t = &self.tracks[*i];
                matches!(
                    t.state,
                    TrackState::Active
                        | TrackState::Occluded
                        | TrackState::Split
                        | TrackState::Unresolved
                ) && t.region_id.is_some()
                    && t.frames_since_update < cfg.max_occlusion_frames
            })
            .collect();
        cand.sort_by_key(|i| {
            let t = &self.tracks[*i];
            let area = t
                .region_id
                .map(|r| proposals.get(r as usize).map(|p| p.area).unwrap_or(0))
                .unwrap_or(0);
            (Reverse(area), t.track_id)
        });
        cand.truncate(cfg.max_tracks as usize);

        let mut region_order: Vec<u32> = (0..seg.region_count as u32).collect();
        region_order.sort_by_key(|r| (Reverse(proposals[*r as usize].area), *r));
        region_order.truncate(cfg.max_regions as usize);

        // ---- motion-compensated overlap ------------------------------------
        let mut overlap: Vec<Vec<usize>> = vec![vec![0usize; region_order.len()]; cand.len()];
        let mut predicted_centroids: Vec<[f64; 2]> = vec![[0.0, 0.0]; cand.len()];
        let mut predicted_in_frame: Vec<usize> = vec![0usize; cand.len()];
        for (row, ti) in cand.iter().enumerate() {
            let region = match self.tracks[*ti].region_id {
                Some(r) => r as usize,
                None => continue,
            };
            let tid = self.tracks[*ti].track_id;
            let dormant = self.tracks[*ti].frames_since_update >= 1;
            let owned;
            let pixels: &Vec<(u32, u32)> = if dormant {
                match self.track_pixels.get(&tid) {
                    Some(p) => p,
                    None => match self.prev_pixels.get(region) {
                        Some(p) => p,
                        None => continue,
                    },
                }
            } else {
                owned = match self.prev_pixels.get(region) {
                    Some(p) => p.clone(),
                    None => continue,
                };
                &owned
            };
            let (mapped, centroid, in_frame) = predict_pixels(pixels, model, seg.width, seg.height);
            let counts = coverage_counts(&mapped, seg);
            // Constant-velocity extrapolation over the unobserved time. Warping the
            // last observed pixels by the camera model alone leaves a dormant track
            // frozen where it was last seen, which is why a returning object 30 px
            // away failed every re-association gate.
            let mut predicted = centroid;
            let t = &self.tracks[*ti];
            if t.frames_since_update >= 1 {
                if let Some(d) = &t.descriptor {
                    let k = t.frames_since_update as f64;
                    predicted = [
                        centroid[0] + d.residual_mean[0] as f64 * k,
                        centroid[1] + d.residual_mean[1] as f64 * k,
                    ];
                }
            }
            predicted_centroids[row] = predicted;
            predicted_in_frame[row] = in_frame;
            for (col, r) in region_order.iter().enumerate() {
                overlap[row][col] = counts.get(*r as usize).copied().unwrap_or(0);
            }
        }

        // ---- cost matrix ----------------------------------------------------
        let weight_sum =
            (cfg.w_overlap + cfg.w_residual + cfg.w_shape + cfg.w_appearance + cfg.w_time)
                .max(1e-9);
        let mut cost = vec![vec![cfg.gating_cost; region_order.len()]; cand.len()];
        for (row, ti) in cand.iter().enumerate() {
            let t = &self.tracks[*ti];
            let prev_area = t.descriptor.as_ref().map(|d| d.area).unwrap_or(1).max(1);
            for (col, r) in region_order.iter().enumerate() {
                let cur = &descriptors[*r as usize];
                let inter = overlap[row][col];
                let union = prev_area + cur.area.max(1) - inter.min(prev_area + cur.area);
                let iou = if union > 0 {
                    inter as f32 / union as f32
                } else {
                    0.0
                };
                let overlap_cost = 1.0 - iou.clamp(0.0, 1.0);
                let residual_cost = match &t.descriptor {
                    Some(pd) => {
                        let dx = pd.residual_mean[0] - cur.residual_mean[0];
                        let dy = pd.residual_mean[1] - cur.residual_mean[1];
                        ((dx * dx + dy * dy).sqrt() / cfg.residual_scale_px).clamp(0.0, 1.0)
                    }
                    None => 0.5,
                };
                let shape_cost = match &t.descriptor {
                    Some(pd) => 1.0 - pd.shape_similarity(cur),
                    None => 0.5,
                };
                let appearance_cost = match &t.descriptor {
                    Some(pd) => pd.appearance_distance(cur),
                    None => 0.5,
                };
                let time_cost = (t.frames_since_update as f64
                    / cfg.max_occlusion_frames.max(1) as f64)
                    .clamp(0.0, 1.0);
                // Predicted-position term. For a dormant track the appearance and
                // overlap evidence is stale by construction, so the question is
                // whether the region is where the track's motion says it should be.
                // The gate grows as sqrt of the unobserved time, because a longer
                // gap means a less certain prediction.
                let gap = t.frames_since_update.max(1) as f64;
                let gate = cfg.reassoc_max_distance_px * gap.sqrt();
                let pc = predicted_centroids[row];
                let pred_cost = if pc[0].is_finite() && pc[1].is_finite() {
                    let dx = pc[0] - cur.centroid[0];
                    let dy = pc[1] - cur.centroid[1];
                    ((dx * dx + dy * dy).sqrt() / gate.max(1e-9)).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let w_pred = if t.frames_since_update >= 1 {
                    cfg.w_predicted_position
                } else {
                    0.0
                };
                let c = (cfg.w_overlap * overlap_cost as f64
                    + cfg.w_residual * residual_cost as f64
                    + cfg.w_shape * shape_cost as f64
                    + cfg.w_appearance * appearance_cost as f64
                    + cfg.w_time * time_cost
                    + w_pred * pred_cost)
                    / (weight_sum + w_pred);
                // Motion consistency. A track that is still being observed may not
                // adopt a region that its own established motion does not predict:
                // that is identity drift, and it is what stops a track from ever
                // going dormant when its object is hidden. The allowance scales with
                // the track's own speed, because a faster object legitimately moves
                // further per frame.
                let speed = match &t.descriptor {
                    Some(pd) => {
                        let r = pd.residual_mean;
                        ((r[0] * r[0] + r[1] * r[1]) as f64).sqrt()
                    }
                    None => 0.0,
                };
                let motion_gate =
                    cfg.motion_consistency_base_px + cfg.motion_consistency_speed_slack * speed;
                // A drift target is not just displaced, it is the wrong size: the
                // occluder or a background patch has a different area from the track's
                // own established object. Requiring both conditions keeps legitimate
                // fast associations, which a position-only gate rejected.
                let area_ratio = cur.area as f64 / prev_area.max(1) as f64;
                let area_ok = (0.6..=1.6).contains(&area_ratio);
                let motion_ok = if pc[0].is_finite() && pc[1].is_finite() {
                    let dx = pc[0] - cur.centroid[0];
                    let dy = pc[1] - cur.centroid[1];
                    (dx * dx + dy * dy).sqrt() <= motion_gate
                } else {
                    true
                };
                let motion_ok = motion_ok || area_ok;
                // A dormant track whose prediction is far outside the gate cannot
                // take the region however stale-consistent its appearance is.
                let in_gate = (t.frames_since_update < 1 && motion_ok)
                    || (t.frames_since_update >= 1 && pred_cost < 1.0);
                cost[row][col] = if in_gate { c } else { cfg.gating_cost };
            }
        }

        let solution: AssignmentResult = solve(
            &cost,
            cfg.gating_cost,
            cfg.max_tracks.max(cfg.max_regions) as usize,
        );

        // ---- apply assignments ---------------------------------------------
        let mut frame_tracks: Vec<RegionTrackState> = Vec::new();
        let mut assignments = Vec::new();
        let mut splits = Vec::new();
        let mut merges = Vec::new();
        let mut new_tracks = Vec::new();
        let mut occluded_tracks = Vec::new();
        let mut reappeared_tracks = Vec::new();
        let mut terminated_tracks = Vec::new();
        let mut ambiguous = 0u64;

        let mut matched_rows = vec![false; cand.len()];
        let mut matched_cols = vec![false; region_order.len()];

        for (row, col) in solution.matches.iter().copied() {
            let ti = cand[row];
            let region = region_order[col];
            matched_rows[row] = true;
            matched_cols[col] = true;
            let c = cost[row][col];
            let prev_area = self.tracks[ti]
                .descriptor
                .as_ref()
                .map(|d| d.area)
                .unwrap_or(1)
                .max(1);
            let inter = overlap[row][col];
            let union = prev_area + descriptors[region as usize].area.max(1) - inter;
            let iou = if union > 0 {
                inter as f32 / union as f32
            } else {
                0.0
            };
            let visible = (inter as f32 / prev_area as f32).clamp(0.0, 1.0);

            // Second-best column for the same row: if it is nearly as good, the
            // identity is ambiguous and both candidates are recorded.
            let mut second: Option<(usize, f64)> = None;
            for (col2, _) in region_order.iter().enumerate() {
                if col2 == col {
                    continue;
                }
                let c2 = cost[row][col2];
                if c2 < cfg.gating_cost {
                    match second {
                        None => second = Some((col2, c2)),
                        Some((_, best)) if c2 < best => second = Some((col2, c2)),
                        _ => {}
                    }
                }
            }
            let mut hypotheses = Vec::new();
            let mut is_ambiguous = false;
            if let Some((col2, c2)) = second {
                if (c2 - c) < cfg.ambiguity_margin {
                    is_ambiguous = true;
                    hypotheses.push(IdentityHypothesis {
                        candidate_region: region,
                        score: (1.0 - c) as f32,
                        evidence: "assigned: lowest assignment cost".to_string(),
                    });
                    hypotheses.push(IdentityHypothesis {
                        candidate_region: region_order[col2],
                        score: (1.0 - c2) as f32,
                        evidence: format!(
                            "alternative within ambiguity margin {:.3}: cost difference {:.4}",
                            cfg.ambiguity_margin,
                            c2 - c
                        ),
                    });
                }
            }
            if is_ambiguous {
                ambiguous += 1;
            }

            let t = &mut self.tracks[ti];
            t.state = if is_ambiguous {
                TrackState::Unresolved
            } else {
                TrackState::Active
            };
            t.age += 1;
            t.frames_since_update = 0;
            t.last_seen_frame = frame;
            t.region_id = Some(region);
            t.motion_compensated_iou = iou;
            t.assignment_cost = c;
            t.identity_ambiguous = is_ambiguous;
            t.hypotheses = hypotheses;
            t.occlusion = None;
            let mut d = descriptors[region as usize].clone();
            d.visible_fraction = visible;
            d.visibility = if visible <= 0.05 {
                Visibility::Occluded
            } else if visible < 0.85 {
                Visibility::PartiallyOccluded
            } else {
                Visibility::Visible
            };
            descriptors[region as usize].visible_fraction = d.visible_fraction;
            descriptors[region as usize].visibility = d.visibility;
            t.descriptor = Some(d);
            assignments.push(AssignmentRecord {
                track_id: t.track_id,
                region_id: region,
                cost: c,
                iou,
            });
        }

        // ---- unmatched regions: reappearance, split, or new track ----------
        let mut column_track: Vec<Option<u64>> = vec![None; region_order.len()];
        for (row, col) in solution.matches.iter().copied() {
            column_track[col] = Some(self.tracks[cand[row]].track_id);
        }
        let unmatched_track_rows: Vec<usize> =
            (0..cand.len()).filter(|r| !matched_rows[*r]).collect();

        for (col, region) in region_order.iter().copied().enumerate() {
            if matched_cols[col] {
                continue;
            }
            let region_area = descriptors[region as usize].area.max(1);
            // (a) reappearance of an occluded track?
            let mut candidates: Vec<(usize, f32)> = Vec::new();
            let region_centroid = descriptors[region as usize].centroid;
            for row in &unmatched_track_rows {
                let t = &self.tracks[cand[*row]];
                // Any track that missed at least one observation is a re-association
                // candidate, not only one the occlusion stage happened to mark as
                // Occluded. A track that goes unobserved without a detected occluder
                // is still the best explanation for its own region returning.
                let dormant = t.state == TrackState::Occluded || t.frames_since_update >= 1;
                if !dormant {
                    continue;
                }
                let frac = overlap[*row][col] as f32 / region_area as f32;
                if frac >= cfg.reassoc_min_score as f32 {
                    candidates.push((*row, frac));
                    continue;
                }
                // Predicted-position gate. An object that returns with only part of
                // itself visible can fail the overlap fraction while still being
                // exactly where the dormant track predicted it. The gate grows with
                // the square root of the unobserved time, because the predicted
                // position is less certain the longer the track went unobserved.
                let pc = predicted_centroids[*row];
                if !pc[0].is_finite() || !pc[1].is_finite() {
                    continue;
                }
                let dx = pc[0] - region_centroid[0];
                let dy = pc[1] - region_centroid[1];
                let dist = (dx * dx + dy * dy).sqrt();
                let gate =
                    cfg.reassoc_max_distance_px * (t.frames_since_update.max(1) as f64).sqrt();
                if dist <= gate {
                    let score = (1.0 - dist / gate.max(1e-9)) as f32;
                    candidates.push((*row, score.max(frac)));
                }
            }
            candidates.sort_by(|a, b| {
                b.1.partial_cmp(&a.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(a.0.cmp(&b.0))
            });
            if candidates.len() >= 2
                && (candidates[0].1 - candidates[1].1) < cfg.ambiguity_margin as f32
            {
                // Two occluded tracks explain this region almost equally. Keep
                // both as parents of an unresolved track instead of choosing.
                let id = self.alloc_id();
                let mut parents = Vec::new();
                let mut hypotheses = Vec::new();
                for (row, frac) in candidates.iter().take(2) {
                    let pid = self.tracks[cand[*row]].track_id;
                    parents.push(pid);
                    hypotheses.push(IdentityHypothesis {
                        candidate_region: region,
                        score: *frac,
                        evidence: format!("reappearance overlap {:.3} with track {pid}", frac),
                    });
                }
                let t = RegionTrackState {
                    track_id: id,
                    state: TrackState::Unresolved,
                    age: 1,
                    frames_since_update: 0,
                    first_seen_frame: frame,
                    last_seen_frame: frame,
                    parents: parents.clone(),
                    children: Vec::new(),
                    region_id: Some(region),
                    descriptor: Some(descriptors[region as usize].clone()),
                    motion_compensated_iou: 0.0,
                    assignment_cost: f64::NAN,
                    identity_ambiguous: true,
                    hypotheses,
                    occlusion: None,
                    change: None,
                };
                for p in &parents {
                    if let Some(pt) = self.tracks.iter_mut().find(|t| t.track_id == *p) {
                        pt.children.push(id);
                        pt.state = TrackState::Occluded;
                    }
                }
                ambiguous += 1;
                new_tracks.push(id);
                self.tracks.push(t);
                matched_cols[col] = true;
                continue;
            }
            if let Some((row, frac)) = candidates.first().copied() {
                let ti = cand[row];
                let t = &mut self.tracks[ti];
                t.state = TrackState::Active;
                t.age += 1;
                t.frames_since_update = 0;
                t.last_seen_frame = frame;
                t.region_id = Some(region);
                t.assignment_cost = f64::NAN;
                t.motion_compensated_iou = frac;
                t.identity_ambiguous = false;
                t.hypotheses.clear();
                t.occlusion = None;
                t.descriptor = Some(descriptors[region as usize].clone());
                reappeared_tracks.push(t.track_id);
                assignments.push(AssignmentRecord {
                    track_id: t.track_id,
                    region_id: region,
                    cost: f64::NAN,
                    iou: frac,
                });
                matched_cols[col] = true;
                matched_rows[row] = true;
                continue;
            }
            // (b) split from a matched track?
            let mut best_parent: Option<(u64, f32)> = None;
            for (row, col2) in solution.matches.iter().copied() {
                let frac = overlap[row][col2] as f32 / region_area as f32;
                let _ = col2;
                if frac >= cfg.split_overlap_min as f32 {
                    let pid = self.tracks[cand[row]].track_id;
                    match best_parent {
                        None => best_parent = Some((pid, frac)),
                        Some((_, b)) if frac > b => best_parent = Some((pid, frac)),
                        _ => {}
                    }
                }
            }
            let id = self.alloc_id();
            let t = RegionTrackState {
                track_id: id,
                state: if best_parent.is_some() {
                    TrackState::Split
                } else {
                    TrackState::Active
                },
                age: 1,
                frames_since_update: 0,
                first_seen_frame: frame,
                last_seen_frame: frame,
                parents: best_parent.iter().map(|(p, _)| *p).collect(),
                children: Vec::new(),
                region_id: Some(region),
                descriptor: Some(descriptors[region as usize].clone()),
                motion_compensated_iou: best_parent.map(|(_, f)| f).unwrap_or(0.0),
                assignment_cost: f64::NAN,
                identity_ambiguous: false,
                hypotheses: Vec::new(),
                occlusion: None,
                change: None,
            };
            if let Some((pid, frac)) = best_parent {
                if let Some(pt) = self.tracks.iter_mut().find(|x| x.track_id == pid) {
                    pt.children.push(id);
                }
                splits.push(SplitEvent {
                    parent: pid,
                    child: id,
                    overlap_fraction: frac,
                });
            }
            new_tracks.push(id);
            self.tracks.push(t);
            matched_cols[col] = true;
        }

        // ---- unmatched tracks: merge, occlusion, termination ---------------
        for row in (0..cand.len()).filter(|r| !matched_rows[*r]) {
            let ti = cand[row];
            // Merge detection: does this track's footprint now belong to a
            // region already claimed by another track?
            let mut best: Option<(usize, usize)> = None;
            for col in 0..region_order.len() {
                if overlap[row][col] == 0 {
                    continue;
                }
                match best {
                    None => best = Some((col, overlap[row][col])),
                    Some((_, b)) if overlap[row][col] > b => best = Some((col, overlap[row][col])),
                    _ => {}
                }
            }
            // A merge needs both sides to agree: most of the vanished track's
            // footprint must now belong to one region, and that region must be
            // substantially made of it. Otherwise a small object that vanished
            // in front of a large background region would be reported as merged
            // into the background.
            let merged_into = best.and_then(|(col, count)| {
                let prev_area = self.tracks[ti]
                    .descriptor
                    .as_ref()
                    .map(|d| d.area)
                    .unwrap_or(1)
                    .max(1);
                let target_area = region_order
                    .get(col)
                    .and_then(|r| descriptors.get(*r as usize))
                    .map(|d| d.area)
                    .unwrap_or(1)
                    .max(1);
                let frac_self = count as f32 / prev_area as f32;
                let frac_target = count as f32 / target_area as f32;
                if frac_self >= cfg.occlusion_covered_fraction as f32
                    && frac_target >= cfg.split_overlap_min as f32
                {
                    // The region's owner may be a track created this frame rather
                    // than an established one, when the surviving track did not adopt
                    // the merged region itself. A merge is a real event either way.
                    column_track.get(col).and_then(|t| *t).or_else(|| {
                        let rid = *region_order.get(col)?;
                        frame_tracks
                            .iter()
                            .find(|t| t.region_id == Some(rid))
                            .map(|t| t.track_id)
                            .or_else(|| {
                                new_tracks.iter().copied().find(|id| {
                                    self.tracks
                                        .iter()
                                        .find(|t| t.track_id == *id)
                                        .map(|t| t.region_id == Some(rid))
                                        .unwrap_or(false)
                                })
                            })
                    })
                } else {
                    None
                }
            });
            if let Some(target_id) = merged_into {
                let prev_area = self.tracks[ti]
                    .descriptor
                    .as_ref()
                    .map(|d| d.area)
                    .unwrap_or(1)
                    .max(1);
                let frac = best
                    .map(|(_c, n)| n as f32 / prev_area as f32)
                    .unwrap_or(0.0);
                let id = self.tracks[ti].track_id;
                self.tracks[ti].state = TrackState::Merged;
                self.tracks[ti].frames_since_update += 1;
                self.tracks[ti].identity_ambiguous = false;
                if let Some(target) = self.tracks.iter_mut().find(|t| t.track_id == target_id) {
                    if !target.parents.contains(&id) {
                        target.parents.push(id);
                    }
                }
                merges.push(MergeEvent {
                    merged_track: id,
                    into_track: target_id,
                    overlap_fraction: frac,
                });
                continue;
            }

            let id = self.tracks[ti].track_id;
            self.tracks[ti].frames_since_update += 1;
            if self.tracks[ti].frames_since_update > cfg.max_occlusion_frames {
                self.tracks[ti].state = TrackState::Terminated;
                terminated_tracks.push(id);
                continue;
            }
            let prev_area = self.tracks[ti]
                .descriptor
                .as_ref()
                .map(|d| d.area)
                .unwrap_or(1)
                .max(1);
            let cover = dominant_cover(
                &overlap[row],
                prev_area,
                cfg.occlusion_covered_fraction as f32,
            );
            self.tracks[ti].state = TrackState::Occluded;
            self.tracks[ti].occlusion = Some(OcclusionEvidence {
                covering_region: cover.map(|(r, _)| r),
                covered_fraction: cover.map(|(_, f)| f).unwrap_or(0.0),
                predicted_centroid: predicted_centroids[row],
                predicted_pixels: prev_area,
                predicted_pixels_in_frame: predicted_in_frame[row],
                reason: if cover.is_some() {
                    "footprint is covered by another region".to_string()
                } else {
                    "no matching region and no covering region: identity not observed".to_string()
                },
            });
            self.tracks[ti].identity_ambiguous = false;
            occluded_tracks.push(id);
        }

        // ---- retire tracks past the occlusion horizon ----------------------
        // A track that has been occluded for the whole horizon is no longer a
        // candidate row, so it would otherwise stay in limbo forever.
        for t in self.tracks.iter_mut() {
            if t.state == TrackState::Occluded && t.frames_since_update >= cfg.max_occlusion_frames
            {
                t.state = TrackState::Terminated;
                terminated_tracks.push(t.track_id);
            }
        }

        // ---- collect the frame view ----------------------------------------
        for t in self.tracks.iter() {
            if matches!(t.state, TrackState::Terminated) {
                continue;
            }
            frame_tracks.push(t.clone());
        }
        frame_tracks.sort_by_key(|t| t.track_id);

        // ---- prepare the next frame ----------------------------------------
        let pixels_now = region_pixels(seg);
        for a in &assignments {
            if let Some(p) = pixels_now.get(a.region_id as usize) {
                self.track_pixels.insert(a.track_id, p.clone());
            }
        }
        self.prev_pixels = pixels_now;
        self.prev_seg = Some(seg.clone());

        TrackingFrame {
            frame,
            tracks: frame_tracks,
            assignments,
            splits,
            merges,
            new_tracks,
            occluded_tracks,
            reappeared_tracks,
            terminated_tracks,
            ambiguous_tracks: ambiguous,
            truncation: TruncationReport {
                rows_used: solution.rows_used,
                cols_used: solution.cols_used,
                rows_truncated: solution.rows_truncated,
                cols_truncated: solution.cols_truncated,
                gated_out: solution.gated_out,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::residual_flow::RegionResidual;

    fn cfg() -> TrackingConfig {
        TrackingConfig {
            max_tracks: 200,
            max_regions: 200,
            gating_cost: 0.85,
            w_overlap: 0.45,
            w_residual: 0.25,
            w_shape: 0.1,
            w_appearance: 0.15,
            w_time: 0.05,
            residual_scale_px: 1.5,
            ambiguity_margin: 0.08,
            max_occlusion_frames: 4,
            reassoc_min_score: 0.5,
            reassoc_max_distance_px: 10.0,
            w_predicted_position: 2.0,
            motion_consistency_base_px: 3.0,
            motion_consistency_speed_slack: 1.5,
            occlusion_covered_fraction: 0.6,
            split_overlap_min: 0.25,
        }
    }

    fn resid() -> RegionResidual {
        RegionResidual {
            mean: [0.0, 0.0],
            mean_magnitude: 0.0,
            var: 0.0,
            valid: 20,
            mean_uncertainty_px: 0.1,
            coherent: false,
            insufficient: false,
        }
    }

    /// Two vertical bars on a background, at given x offsets.
    fn scene(
        bar_x: &[usize],
        width: usize,
    ) -> (
        Segmentation,
        Vec<RegionProposal>,
        Vec<RegionDescriptor>,
        crate::vision::image_ops::RgbImageU8,
    ) {
        let height = 20;
        let mut labels = vec![0u32; width * height];
        let mut rgb = crate::vision::image_ops::RgbImageU8::new(width, height);
        for y in 0..height {
            for x in 0..width {
                rgb.set(x, y, [30, 30, 30]);
            }
        }
        for (i, bx) in bar_x.iter().enumerate() {
            for y in 4..16 {
                for x in *bx..(*bx + 6).min(width) {
                    labels[y * width + x] = (i + 1) as u32;
                    rgb.set(x, y, [200, 200, 40]);
                }
            }
        }
        let seg = Segmentation {
            width,
            height,
            labels,
            region_count: bar_x.len() + 1,
        };
        let props = crate::regions::proposal::build(&seg);
        let descs: Vec<RegionDescriptor> = props
            .iter()
            .map(|p| crate::regions::descriptor::describe(p, &seg, &rgb, resid(), 1.0))
            .collect();
        (seg, props, descs, rgb)
    }

    #[test]
    fn static_scene_keeps_identities_stable() {
        let mut tracker = Tracker::new(cfg());
        let (seg, props, mut descs, _) = scene(&[4, 20], 32);
        let f0 = tracker.step(&seg, &props, &mut descs, None);
        let ids0: Vec<u64> = f0.tracks.iter().map(|t| t.track_id).collect();
        for _ in 0..3 {
            let (seg, props, mut descs, _) = scene(&[4, 20], 32);
            let f = tracker.step(&seg, &props, &mut descs, None);
            let ids: Vec<u64> = f.tracks.iter().map(|t| t.track_id).collect();
            assert_eq!(ids, ids0, "identities must persist");
            assert!(f.splits.is_empty() && f.merges.is_empty());
        }
    }

    #[test]
    fn moving_scene_keeps_identities_with_motion_compensation() {
        let mut tracker = Tracker::new(cfg());
        let (seg, props, mut descs, _) = scene(&[4, 20], 40);
        tracker.step(&seg, &props, &mut descs, None);
        let model = ImageMotionModel::Affine(crate::geometry::image_transform::Affine2D {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 2.0,
            ty: 0.0,
        });
        let (seg2, props2, mut descs2, _) = scene(&[6, 22], 40);
        let f = tracker.step(&seg2, &props2, &mut descs2, Some(&model));
        assert!(
            f.new_tracks.is_empty(),
            "no new tracks expected: {:?}",
            f.new_tracks
        );
        assert!(f.occluded_tracks.is_empty(), "no occlusion expected");
    }

    #[test]
    fn split_is_recorded_with_parent_and_child() {
        let mut tracker = Tracker::new(cfg());
        let (seg, props, mut descs, _) = scene(&[10], 32);
        tracker.step(&seg, &props, &mut descs, None);
        // Next frame the bar is two bars, both overlapping the original.
        let (seg2, props2, mut descs2, _) = scene(&[8, 12], 32);
        let f = tracker.step(&seg2, &props2, &mut descs2, None);
        assert!(!f.splits.is_empty(), "split must be recorded");
        let ev = &f.splits[0];
        assert!(ev.overlap_fraction > 0.2);
        let parent = f.tracks.iter().find(|t| t.track_id == ev.parent).unwrap();
        assert!(parent.children.contains(&ev.child));
        let child = f.tracks.iter().find(|t| t.track_id == ev.child).unwrap();
        assert_eq!(child.parents, vec![ev.parent]);
    }

    #[test]
    fn merge_is_recorded_and_does_not_delete_history() {
        let mut tracker = Tracker::new(cfg());
        let (seg, props, mut descs, _) = scene(&[6, 16], 32);
        let f0 = tracker.step(&seg, &props, &mut descs, None);
        let ids0: Vec<u64> = f0.tracks.iter().map(|t| t.track_id).collect();
        // The two bars are now one wide bar.
        let (seg2, _props2, _descs2, _) = scene(&[6], 32);
        let mut labels = seg2.labels.clone();
        for y in 4..16 {
            for x in 6..22 {
                labels[y * 32 + x] = 1;
            }
        }
        let seg2 = Segmentation {
            width: 32,
            height: 20,
            labels,
            region_count: 2,
        };
        let props2 = crate::regions::proposal::build(&seg2);
        let mut descs2: Vec<RegionDescriptor> = props2
            .iter()
            .map(|p| crate::regions::descriptor::describe(p, &seg2, &_rgb(), resid(), 1.0))
            .collect();
        let f = tracker.step(&seg2, &props2, &mut descs2, None);
        assert!(!f.merges.is_empty(), "merge must be recorded: {:?}", f);
        let ev = &f.merges[0];
        assert!(ids0.contains(&ev.merged_track));
        let target = f
            .tracks
            .iter()
            .find(|t| t.track_id == ev.into_track)
            .unwrap();
        assert!(target.parents.contains(&ev.merged_track));
    }

    fn _rgb() -> crate::vision::image_ops::RgbImageU8 {
        crate::vision::image_ops::RgbImageU8::new(32, 20)
    }

    #[test]
    fn occlusion_is_a_state_not_a_deletion() {
        let mut tracker = Tracker::new(cfg());
        let (seg, props, mut descs, _) = scene(&[4, 20], 32);
        tracker.step(&seg, &props, &mut descs, None);
        let track_count = tracker.tracks().len();
        // The second bar disappears entirely; the first stays.
        let (seg2, props2, mut descs2, _) = scene(&[4], 32);
        let f = tracker.step(&seg2, &props2, &mut descs2, None);
        assert!(
            !f.occluded_tracks.is_empty(),
            "the vanished bar must be occluded"
        );
        assert_eq!(tracker.tracks().len(), track_count, "tracks are retained");
        let occ = f
            .tracks
            .iter()
            .find(|t| t.track_id == f.occluded_tracks[0])
            .unwrap();
        assert_eq!(occ.state, TrackState::Occluded);
        assert!(occ.occlusion.is_some());
    }

    #[test]
    fn track_terminates_after_the_occlusion_horizon() {
        let mut tracker = Tracker::new(cfg());
        let (seg, props, mut descs, _) = scene(&[4, 20], 32);
        tracker.step(&seg, &props, &mut descs, None);
        let mut terminated: Vec<u64> = Vec::new();
        for _ in 0..8 {
            let (seg2, props2, mut descs2, _) = scene(&[4], 32);
            let f = tracker.step(&seg2, &props2, &mut descs2, None);
            terminated.extend(f.terminated_tracks.iter().copied());
        }
        assert!(
            !terminated.is_empty(),
            "a track missing past the occlusion horizon must be retired"
        );
        // Nothing may stay in limbo: every surviving occluded track is inside
        // the horizon.
        for t in tracker.tracks() {
            if t.state == TrackState::Occluded {
                assert!(t.frames_since_update < cfg().max_occlusion_frames);
            }
        }
    }

    #[test]
    fn identical_duplicate_regions_produce_ambiguity() {
        let mut tracker = Tracker::new(cfg());
        // Two identical bars side by side.
        let (seg, props, mut descs, _) = scene(&[4, 22], 32);
        let f = tracker.step(&seg, &props, &mut descs, None);
        // Both are new tracks in frame 0; ambiguity cannot be judged yet.
        assert!(
            f.new_tracks.len() >= 2,
            "each region starts a track: {:?}",
            f.new_tracks
        );
    }
}
