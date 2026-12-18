//! Evaluator-side diagnostics for scenario S1.
//!
//! These numbers are diagnostics, not acceptance criteria: they describe how the
//! proposals and tracks line up with the renderer's masks. Thresholds for
//! pass/fail would have to be registered before looking at final-test data, and
//! that has not been done for this milestone.

use crate::evaluation::scenarios::{mask_from_rle, FrameGt};
use crate::pipeline::runner::FrameView;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectScore {
    pub object_id: u32,
    pub kind: String,
    pub best_region: Option<u32>,
    pub iou: f32,
    pub overlap_fraction: f32,
    pub covering_regions: usize,
    pub fragmented: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameMetrics {
    pub frame: u32,
    pub region_count: usize,
    pub track_count: usize,
    pub units: Vec<ObjectScore>,
    pub platform_iou: f32,
    pub platform_covering_regions: usize,
    pub regions_without_gt_majority: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct S1Report {
    pub frames_scored: usize,
    pub mean_unit_iou: f32,
    pub min_unit_iou: f32,
    pub mean_region_count: f32,
    pub mean_track_count: f32,
    pub pure_track_fraction: Option<f32>,
    pub tracks_evaluated: usize,
    pub per_frame: Vec<FrameMetrics>,
    pub notes: Vec<String>,
}

fn overlap_table(
    seg: &crate::vision::oversegmentation::Segmentation,
    masks: &[Vec<u8>],
) -> Vec<Vec<usize>> {
    let k = seg.region_count;
    let mut table = vec![vec![0usize; k]; masks.len()];
    for (mi, mask) in masks.iter().enumerate() {
        for i in 0..mask.len() {
            if mask[i] != 0 {
                let l = seg.labels[i] as usize;
                if l < k {
                    table[mi][l] += 1;
                }
            }
        }
    }
    table
}

pub fn score_s1(views: &[FrameView], gts: &[FrameGt], width: usize, height: usize) -> S1Report {
    let n_pixels = width * height;
    let gt_by_frame: HashMap<u32, &FrameGt> = gts.iter().map(|g| (g.frame, g)).collect();
    let mut per_frame = Vec::new();
    let mut unit_ious: Vec<f32> = Vec::new();
    let mut region_counts = Vec::new();
    let mut track_counts = Vec::new();
    // track_id -> per-frame (dominant object id, overlap fraction)
    let mut track_history: HashMap<u64, Vec<(Option<u32>, f32)>> = HashMap::new();

    for view in views {
        let gt = match gt_by_frame.get(&view.frame) {
            Some(g) => *g,
            None => continue,
        };
        let mut masks: Vec<Vec<u8>> = gt
            .objects
            .iter()
            .map(|o| mask_from_rle(&o.mask_rle, n_pixels))
            .collect();
        let platform_mask = mask_from_rle(&gt.platform.mask_rle, n_pixels);
        masks.push(platform_mask.clone());
        let table = overlap_table(&view.segmentation, &masks);
        let areas = view.segmentation.region_areas();

        let mut units = Vec::new();
        for (i, obj) in gt.objects.iter().enumerate() {
            let mut best = (None, 0.0f32, 0.0f32);
            let mut covering = 0usize;
            for r in 0..view.segmentation.region_count {
                let inter = table[i][r];
                if inter == 0 {
                    continue;
                }
                let union = obj.area + areas[r] - inter.min(obj.area + areas[r]);
                let iou = if union > 0 {
                    inter as f32 / union as f32
                } else {
                    0.0
                };
                let frac = inter as f32 / obj.area.max(1) as f32;
                if frac > 0.2 {
                    covering += 1;
                }
                if iou > best.1 {
                    best = (Some(r as u32), iou, frac);
                }
            }
            unit_ious.push(best.1);
            units.push(ObjectScore {
                object_id: obj.id,
                kind: obj.kind.clone(),
                best_region: best.0,
                iou: best.1,
                overlap_fraction: best.2,
                covering_regions: covering,
                fragmented: covering > 1,
            });
        }

        // Platform row.
        let pidx = masks.len() - 1;
        let mut pbest = 0.0f32;
        let mut pcovering = 0usize;
        for r in 0..view.segmentation.region_count {
            let inter = table[pidx][r];
            if inter == 0 {
                continue;
            }
            let union = gt.platform.area + areas[r] - inter.min(gt.platform.area + areas[r]);
            let iou = if union > 0 {
                inter as f32 / union as f32
            } else {
                0.0
            };
            if iou > pbest {
                pbest = iou;
            }
            if inter as f32 / gt.platform.area.max(1) as f32 > 0.2 {
                pcovering += 1;
            }
        }

        // Regions that are mostly not any ground-truth object.
        let mut without = 0usize;
        for r in 0..view.segmentation.region_count {
            let total: usize = (0..masks.len()).map(|m| table[m][r]).sum();
            if (total as f32) < 0.5 * areas[r].max(1) as f32 {
                without += 1;
            }
        }

        // Track purity.
        let mut region_to_obj: HashMap<u32, u32> = HashMap::new();
        for (i, obj) in gt.objects.iter().enumerate() {
            let mut best_r = None;
            let mut best_inter = 0usize;
            for r in 0..view.segmentation.region_count {
                if table[i][r] > best_inter {
                    best_inter = table[i][r];
                    best_r = Some(r as u32);
                }
            }
            if let Some(r) = best_r {
                let area = areas[r as usize].max(1);
                if best_inter as f32 / area as f32 > 0.5 {
                    region_to_obj.insert(r, obj.id);
                }
            }
        }
        for (track_id, region, _state) in &view.tracks {
            let obj = region_to_obj.get(region).copied();
            track_history.entry(*track_id).or_default().push((obj, 1.0));
        }

        region_counts.push(view.segmentation.region_count);
        track_counts.push(view.tracks.len());
        per_frame.push(FrameMetrics {
            frame: view.frame,
            region_count: view.segmentation.region_count,
            track_count: view.tracks.len(),
            units,
            platform_iou: pbest,
            platform_covering_regions: pcovering,
            regions_without_gt_majority: without as f32
                / view.segmentation.region_count.max(1) as f32,
        });
    }

    let mean = |v: &[f32]| -> f32 {
        if v.is_empty() {
            0.0
        } else {
            v.iter().sum::<f32>() / v.len() as f32
        }
    };
    let mut pure = 0usize;
    let mut evaluated = 0usize;
    for (_, hist) in track_history.iter() {
        let assigned: Vec<u32> = hist.iter().filter_map(|(o, _)| *o).collect();
        if assigned.len() < 2 {
            continue;
        }
        evaluated += 1;
        let first = assigned[0];
        if assigned.iter().all(|o| *o == first) {
            pure += 1;
        }
    }

    S1Report {
        frames_scored: per_frame.len(),
        mean_unit_iou: mean(&unit_ious),
        min_unit_iou: unit_ious.iter().cloned().fold(f32::INFINITY, f32::min),
        mean_region_count: mean(&region_counts.iter().map(|v| *v as f32).collect::<Vec<_>>()),
        mean_track_count: mean(&track_counts.iter().map(|v| *v as f32).collect::<Vec<_>>()),
        pure_track_fraction: if evaluated > 0 {
            Some(pure as f32 / evaluated as f32)
        } else {
            None
        },
        tracks_evaluated: evaluated,
        per_frame,
        notes: vec![
            "IoU is measured between each ground-truth unit mask and the single best-overlapping proposal region; proposals are not expected to match masks exactly"
                .to_string(),
            "no pass/fail threshold has been registered for these numbers; they are diagnostics for this milestone"
                .to_string(),
            "track purity is computed only where a region is majority-owned by one unit, so it measures identity stability, not discovery quality"
                .to_string(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ScenarioS1Config;
    use crate::evaluation::scenarios::ObjectGt;
    use crate::tracking::track_state::TrackState;
    use crate::vision::oversegmentation::Segmentation;

    fn square_gt(id: u32, x0: usize, x1: usize, w: usize, h: usize) -> ObjectGt {
        let mut mask = vec![0u8; w * h];
        for y in 0..h {
            for x in x0..x1 {
                mask[y * w + x] = 1;
            }
        }
        let mut rle = Vec::new();
        let mut i = 0;
        let mut area = 0;
        while i < mask.len() {
            if mask[i] != 0 {
                let s = i;
                while i < mask.len() && mask[i] != 0 {
                    i += 1;
                }
                rle.push([s as u32, (i - s) as u32]);
                area += i - s;
            } else {
                i += 1;
            }
        }
        ObjectGt {
            id,
            kind: "unit".to_string(),
            color: [255, 0, 0],
            center: [0.0, 0.0],
            radii: [1.0, 1.0],
            area,
            mask_rle: rle,
        }
    }

    #[test]
    fn perfect_partition_scores_high_iou() {
        let (w, h) = (16usize, 8usize);
        let mut labels = vec![0u32; w * h];
        for y in 0..h {
            for x in 0..w {
                labels[y * w + x] = if x < 8 { 0 } else { 1 };
            }
        }
        let seg = Segmentation {
            width: w,
            height: h,
            labels,
            region_count: 2,
        };
        let gt = FrameGt {
            frame: 0,
            timestamp_ns: 0,
            objects: vec![square_gt(1, 0, 8, w, h), square_gt(2, 8, 16, w, h)],
            platform: square_gt(0, 0, 16, w, h),
            velocity: [0.0, 0.0],
        };
        let view = FrameView {
            frame: 0,
            segmentation: seg.clone(),
            tracks: vec![(1, 0, TrackState::Active), (2, 1, TrackState::Active)],
        };
        let mut gt2 = gt.clone();
        gt2.frame = 1;
        let view2 = FrameView {
            frame: 1,
            segmentation: seg,
            tracks: vec![(1, 0, TrackState::Active), (2, 1, TrackState::Active)],
        };
        let r = score_s1(&[view, view2], &[gt, gt2], w, h);
        assert_eq!(r.frames_scored, 2);
        assert!(r.mean_unit_iou > 0.95, "{}", r.mean_unit_iou);
        assert_eq!(r.pure_track_fraction, Some(1.0));
        assert_eq!(r.per_frame[0].regions_without_gt_majority, 0.0);
    }

    #[test]
    fn merged_regions_lower_iou_and_fragment() {
        let (w, h) = (16usize, 8usize);
        let labels = vec![0u32; w * h]; // one region covering everything
        let seg = Segmentation {
            width: w,
            height: h,
            labels,
            region_count: 1,
        };
        let gt = FrameGt {
            frame: 0,
            timestamp_ns: 0,
            objects: vec![square_gt(1, 0, 8, w, h), square_gt(2, 8, 16, w, h)],
            platform: square_gt(0, 0, 16, w, h),
            velocity: [0.0, 0.0],
        };
        let view = FrameView {
            frame: 0,
            segmentation: seg,
            tracks: vec![(1, 0, TrackState::Active)],
        };
        let r = score_s1(&[view], &[gt], w, h);
        assert!(r.mean_unit_iou < 0.6, "{}", r.mean_unit_iou);
    }

    #[test]
    fn empty_input_is_handled() {
        let r = score_s1(&[], &[], 8, 8);
        assert_eq!(r.frames_scored, 0);
        assert_eq!(r.mean_unit_iou, 0.0);
    }

    #[test]
    fn scenario_config_type_is_usable() {
        // Guards against accidental removal of the config type the renderer needs.
        let _f: fn(&ScenarioS1Config) = |_c| {};
    }
}
