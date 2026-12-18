//! Pipeline orchestration.
//!
//! Per frame: working scale, over-segmentation (plus the alternative proposal
//! for comparison), feature points, pyramidal flow against the previous frame,
//! image-motion model selection, residual flow, region descriptors, tracking,
//! change energy, and the sparse candidate graph. Per output window a versioned
//! JSON snapshot and a PNG diagnostic are written; at the end, a manifest.
//!
//! The runner takes only `FramePacket`s. It has no parameter through which
//! ground truth, labels, masks or simulator state could reach it, and the
//! manifest records exactly which paths were read.

use crate::config::Config;
use crate::geometry::camera::geometry_status;
use crate::geometry::image_transform::ImageMotionModel;
use crate::graph::{self, CandidateEdge, GraphDiagnostics, NodeSignals};
use crate::input::decoder::input_hash;
use crate::input::frame::FramePacket;
use crate::input::validation::{validate_stream, ValidationReport};
use crate::logging::artifacts::{
    ensure_dir, git_commit, machine_description, peak_rss_kb, utc_now_string, write_json, write_png,
};
use crate::logging::events::EventLog;
use crate::motion::change_energy::{ChangeEnergyRecord, ChangeTracker, PredictorKind};
use crate::motion::ego_motion::estimate_flow_model;
use crate::motion::residual_flow::{compute as compute_residual, region_residual, RegionResidual};
use crate::pipeline::overlay::{render as render_overlay, OverlayInput};
use crate::pipeline::snapshot::{
    AmbiguitySet, ArtifactRecord, ChangeSummary, FrameRecord, PredictorCounts, RegionRecord,
    RunManifest, Timings, TrackRecord, WindowSnapshot,
};
use crate::regions::adjacency;
use crate::regions::descriptor::{describe, RegionDescriptor};
use crate::regions::proposal::{build as build_proposals, RegionProposal};
use crate::tracking::track_state::{TrackState, Tracker};
use crate::vision::feature_points::{detect as detect_features, FeatureSet};
use crate::vision::image_ops::{build_working_frame, WorkingFrame};
use crate::vision::optical_flow::{dense_horn_schunck, track_points, FlowField, FlowStats};
use crate::vision::oversegmentation::{
    compare_methods, segment, segment_grid, MethodComparison, SegDiagnostics, Segmentation,
};
use anyhow::{bail, Context, Result};
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct FrameView {
    pub frame: u32,
    pub segmentation: Segmentation,
    pub tracks: Vec<(u64, u32, TrackState)>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RunSummary {
    pub frames: usize,
    pub windows: usize,
    pub total_ms: f64,
    pub input_hash: String,
    pub config_hash: String,
    pub output_dir: String,
    pub manifest_path: String,
    pub snapshot_paths: Vec<String>,
    pub overlay_paths: Vec<String>,
    pub validation_summary: String,
    pub validation_ok: bool,
    pub peak_rss_kb: Option<u64>,
    pub final_region_count: usize,
    pub final_track_count: usize,
    pub mean_flow_ok: f64,
    pub ego_model_kinds: Vec<String>,
    pub graph_edges_last_window: usize,
    pub timings: Timings,
}

#[derive(Debug, Clone, Default)]
pub struct RunArtifacts {
    pub snapshots: Vec<WindowSnapshot>,
    /// Per-frame label maps and track-to-region assignments. Kept so the
    /// evaluator can score predictions it has already written to disk; the
    /// pipeline itself never reads them back.
    pub frame_views: Vec<FrameView>,
}

fn insufficient_descriptor_residual() -> RegionResidual {
    RegionResidual::insufficient()
}

struct SnapshotParts {
    frame: FrameRecord,
    working_scale: crate::vision::image_ops::WorkingScaleLoss,
    segmentation: SegDiagnostics,
    alternative: Option<MethodComparison>,
    features: FeatureSet,
    flow: Option<FlowStats>,
    ego: Option<crate::motion::ego_motion::EgoMotionEstimate>,
    residual: Option<crate::motion::residual_flow::ResidualStats>,
    regions: Vec<RegionRecord>,
    tracks: Vec<TrackRecord>,
    splits: Vec<crate::tracking::track_state::SplitEvent>,
    merges: Vec<crate::tracking::track_state::MergeEvent>,
    truncation: crate::tracking::track_state::TruncationReport,
    new_tracks: Vec<u64>,
    occluded: Vec<u64>,
    reappeared: Vec<u64>,
    terminated: Vec<u64>,
    change: ChangeSummary,
    graph: Option<GraphDiagnostics>,
    edges: Vec<CandidateEdge>,
    ambiguity: Vec<AmbiguitySet>,
    units: Option<crate::units::UnitAnalysis>,
    timings: Timings,
    warnings: Vec<String>,
    geometry_notes: Vec<String>,
}

fn region_record(d: &RegionDescriptor) -> RegionRecord {
    RegionRecord {
        region_id: d.region_id,
        area: d.area,
        centroid: d.centroid,
        bbox: d.bbox,
        mean_rgb: d.mean_rgb,
        compactness: d.compactness,
        aspect: d.aspect,
        residual_mean: d.residual_mean,
        residual_magnitude: d.residual_magnitude,
        residual_valid: d.residual_valid,
        residual_uncertainty_px: d.residual_uncertainty_px,
        residual_insufficient: d.residual_insufficient,
        residual_coherent: d.residual_coherent,
        residual_interpolated: d.residual_interpolated,
        visibility: d.visibility,
        visible_fraction: d.visible_fraction,
    }
}

fn track_record(
    t: &crate::tracking::track_state::RegionTrackState,
    change: Option<&ChangeEnergyRecord>,
) -> TrackRecord {
    TrackRecord {
        track_id: t.track_id,
        state: t.state,
        age: t.age,
        frames_since_update: t.frames_since_update,
        first_seen_frame: t.first_seen_frame,
        last_seen_frame: t.last_seen_frame,
        region_id: t.region_id,
        parents: t.parents.clone(),
        children: t.children.clone(),
        motion_compensated_iou: t.motion_compensated_iou,
        assignment_cost: t.assignment_cost,
        identity_ambiguous: t.identity_ambiguous,
        hypotheses: t.hypotheses.clone(),
        occlusion: t.occlusion.clone(),
        visibility: t.descriptor.as_ref().map(|d| d.visibility),
        change: change.cloned(),
    }
}

fn change_summary(records: &[ChangeEnergyRecord]) -> ChangeSummary {
    let mut counts = PredictorCounts {
        linear_extrapolation: 0,
        constant_hold: 0,
        no_history: 0,
    };
    let mut sum = 0.0f32;
    let mut max = 0.0f32;
    let mut n = 0usize;
    let mut missing = 0u32;
    let mut with_baseline = 0usize;
    let mut beats = 0usize;
    for r in records {
        match r.predictor {
            PredictorKind::LinearExtrapolation => counts.linear_extrapolation += 1,
            PredictorKind::ConstantHold => counts.constant_hold += 1,
            PredictorKind::NoHistory => counts.no_history += 1,
        }
        if r.missing {
            missing += 1;
            continue;
        }
        if r.predictor != PredictorKind::NoHistory {
            sum += r.normalized;
            max = max.max(r.normalized);
            n += 1;
            if let Some(b) = r.beats_baseline {
                with_baseline += 1;
                if b {
                    beats += 1;
                }
            }
        }
    }
    ChangeSummary {
        tracks_with_change: n,
        mean_normalized: if n > 0 { sum / n as f32 } else { 0.0 },
        max_normalized: max,
        missing_observations: missing,
        predictors: counts,
        beats_baseline_fraction: if with_baseline > 0 {
            Some(beats as f32 / with_baseline as f32)
        } else {
            None
        },
    }
}

fn ambiguity_sets(tracks: &[TrackRecord]) -> Vec<AmbiguitySet> {
    let mut out = Vec::new();
    for t in tracks {
        if t.identity_ambiguous && t.hypotheses.len() >= 2 {
            out.push(AmbiguitySet {
                id: format!("identity_track_{:05}", t.track_id),
                competing: t
                    .hypotheses
                    .iter()
                    .map(|h| format!("region_{:04}", h.candidate_region))
                    .collect(),
                evidence: t
                    .hypotheses
                    .iter()
                    .map(|h| format!("{:.4}: {}", h.score, h.evidence))
                    .collect(),
                missing_observation:
                    "a localized intervention on one candidate, or a viewpoint that separates them, would decide between these"
                        .to_string(),
                resolvable_under_current_sensing: false,
            });
        }
        if t.parents.len() >= 2 {
            out.push(AmbiguitySet {
                id: format!("identity_track_{:05}", t.track_id),
                competing: t
                    .parents
                    .iter()
                    .map(|p| format!("track_{:05}", p))
                    .collect(),
                evidence: vec![format!(
                    "region {} overlaps several previous tracks; the merge is recorded without choosing one",
                    t.region_id.map(|r| r.to_string()).unwrap_or_else(|| "?".to_string())
                )],
                missing_observation:
                    "separating the contributing units requires an intervention or a frame where they are resolved again"
                        .to_string(),
                resolvable_under_current_sensing: false,
            });
        }
    }
    out
}

/// Run the pipeline over a decoded stream.
pub fn run(
    packets: &[FramePacket],
    cfg: &Config,
    config_path: &Path,
    input_path: &Path,
    out_dir: &Path,
) -> Result<(RunSummary, RunArtifacts)> {
    let started = utc_now_string();
    let t_run = Instant::now();
    if packets.is_empty() {
        bail!("no frames to process");
    }
    let validation: ValidationReport = validate_stream(packets, &cfg.input);
    if cfg.input.strict && !validation.ok() {
        let first = validation
            .errors()
            .next()
            .map(|e| format!("{}: {}", e.code, e.detail))
            .unwrap_or_else(|| "unknown".to_string());
        bail!("input validation failed (strict mode): {first}");
    }

    let snapshots_dir = out_dir.join("snapshots");
    let overlays_dir = out_dir.join("overlays");
    let logs_dir = out_dir.join("logs");
    ensure_dir(&snapshots_dir)?;
    ensure_dir(&overlays_dir)?;
    ensure_dir(&logs_dir)?;
    let mut log = EventLog::new(Some(&logs_dir.join("events.jsonl")))?;
    let jsonl_path = out_dir.join("snapshots.jsonl");
    let mut jsonl = if cfg.output.write_jsonl {
        Some(std::fs::File::create(&jsonl_path)?)
    } else {
        None
    };

    let input_hash = input_hash(packets);
    let config_hash = cfg.hash();
    let mut tracker = Tracker::new(cfg.tracking.clone());
    let mut change = ChangeTracker::new(cfg.change.clone());
    let mut prev_working: Option<WorkingFrame> = None;
    let mut prev_features: Option<FeatureSet> = None;
    let mut snapshot_paths = Vec::new();
    let mut overlay_paths = Vec::new();
    let mut artifacts: Vec<ArtifactRecord> = Vec::new();
    let mut stage_totals = Timings::default();
    let mut artifacts_out = RunArtifacts::default();
    let mut window_index = 0u32;
    let mut window_first_frame = 0u32;
    let mut flow_ok_total = 0u64;
    let mut flow_frames = 0u64;
    let mut ego_kinds: Vec<String> = Vec::new();
    let mut final_region_count = 0usize;
    let mut final_track_count = 0usize;
    let mut graph_edges_last = 0usize;

    for (i, packet) in packets.iter().enumerate() {
        let frame_index = i as u32;
        let t_frame = Instant::now();
        let mut timings = Timings::default();
        let mut warnings: Vec<String> = Vec::new();

        let t = Instant::now();
        let wf = build_working_frame(&packet.image, &cfg.working);
        timings.working_scale_ms = t.elapsed().as_secs_f64() * 1000.0;
        if wf.loss.clamped_by_min_scale {
            warnings.push(format!(
                "working scale clamped to the configured minimum ({:.2}); the frame exceeds the working cap",
                cfg.working.min_scale
            ));
        }

        let t = Instant::now();
        let seg_res = segment(&wf.rgb, &cfg.oversegmentation);
        timings.segmentation_ms = t.elapsed().as_secs_f64() * 1000.0;
        let t = Instant::now();
        let alternative = if cfg.oversegmentation.compare_alternative {
            let alt = segment_grid(&wf.rgb, &cfg.oversegmentation);
            Some(compare_methods(&wf.gray, &seg_res, &alt))
        } else {
            None
        };
        timings.alternative_segmentation_ms = t.elapsed().as_secs_f64() * 1000.0;
        if seg_res.diagnostics.cap_hit {
            warnings.push(format!(
                "region cap hit: {} regions merged to satisfy cap {}",
                seg_res.diagnostics.regions_merged_by_cap, seg_res.diagnostics.cap_max_regions
            ));
        }

        let t = Instant::now();
        let features = detect_features(&wf.gray, &cfg.features);
        timings.features_ms = t.elapsed().as_secs_f64() * 1000.0;
        if features.cap_hit {
            warnings.push(format!(
                "feature cap hit: {} candidates reduced to {}",
                features.candidates, features.kept
            ));
        }

        // ---- flow + ego-motion + residual ---------------------------------
        let mut flow: Option<FlowField> = None;
        let mut ego: Option<crate::motion::ego_motion::EgoMotionEstimate> = None;
        let mut residual_field = None;
        let mut dense_boundary_field: Option<crate::motion::residual_flow::ResidualFlowField> =
            None;
        let mut residual_stats = None;
        let mut ego_ms = 0.0;
        let mut flow_ms = 0.0;
        let mut residual_ms = 0.0;
        if let (Some(prev), Some(prev_feats)) = (prev_working.as_ref(), prev_features.as_ref()) {
            let t = Instant::now();
            let mut f = track_points(&prev.gray, &wf.gray, &prev_feats.points, &cfg.flow);
            flow_ms = t.elapsed().as_secs_f64() * 1000.0;
            // Dense regularised flow (V2 5.3). The sparse LK field above is
            // what ego-motion is estimated from; this dense field supplies the
            // per-region local motion evidence, including inside flat regions
            // where a corner detector finds nothing. Merged afterwards for the
            // residual field only.
            let mut dense = None;
            if cfg.flow.dense_step_px > 0 {
                let t2 = Instant::now();
                let d = dense_horn_schunck(&prev.gray, &wf.gray, &cfg.flow.dense);
                flow_ms += t2.elapsed().as_secs_f64() * 1000.0;
                dense = Some(d);
            }
            let t = Instant::now();
            let e = estimate_flow_model(&f, &cfg.ego_motion);
            if let Some(est) = &e {
                f.mark_ransac_outliers(&est.inlier_indices);
                ego_kinds.push(est.model_kind.clone());
            } else {
                warnings.push(
                    "no image-motion model could be estimated; residual flow equals raw flow"
                        .to_string(),
                );
            }
            ego_ms = t.elapsed().as_secs_f64() * 1000.0;

            let t = Instant::now();
            let (model, model_rms) = match &e {
                Some(est) => {
                    let rms = match (
                        est.model_kind.as_str(),
                        &est.homography_fit,
                        &est.affine_fit,
                    ) {
                        ("homography", Some(h), _) => h.rms,
                        (_, _, Some(a)) => a.rms,
                        _ => 0.0,
                    };
                    (est.model.clone(), rms)
                }
                None => (ImageMotionModel::identity_affine(), 0.0),
            };
            // Residual field over the union of feature and grid points.
            let mut combined = f.clone();
            if let Some(d) = dense.clone() {
                combined.extend_with(d);
            }
            // Note: RANSAC outlier marking was already applied to the sparse
            // field above. It must not be re-applied to the union, because the
            // inlier indices index the sparse field only and every dense point
            // would be discarded as an outlier.
            let rf = compute_residual(&combined, &model, model_rms, &cfg.residual_flow);
            // Dense residual field for the boundary-normal statistic only. The
            // sparse field still drives ego-motion, region residuals and the unit
            // stage; dense evidence is used where it helps and nowhere else.
            if cfg.flow.dense_for_boundaries {
                let dense = dense_horn_schunck(&prev.gray, &wf.gray, &cfg.flow.dense);
                dense_boundary_field = Some(compute_residual(
                    &dense,
                    &model,
                    model_rms,
                    &cfg.residual_flow,
                ));
            }
            residual_stats = Some(rf.stats.clone());
            residual_field = Some(rf);
            residual_ms = t.elapsed().as_secs_f64() * 1000.0;
            flow_ok_total += f.stats.ok as u64;
            flow_frames += 1;
            flow = Some(f);
            ego = e;
        }
        timings.flow_ms = flow_ms;
        timings.ego_motion_ms = ego_ms;
        timings.residual_ms = residual_ms;

        // ---- regions -------------------------------------------------------
        let t = Instant::now();
        let proposals: Vec<RegionProposal> = build_proposals(&seg_res.segmentation);
        // Region descriptors are independent per region; the parallel map keeps
        // the input order, so the result is deterministic regardless of thread
        // count. On a single-core machine this simply runs sequentially.
        let mut descriptors: Vec<RegionDescriptor> = proposals
            .par_iter()
            .map(|p| {
                let rr = match &residual_field {
                    Some(rf) => {
                        region_residual(rf, &seg_res.segmentation, p.id, &cfg.residual_flow)
                    }
                    None => insufficient_descriptor_residual(),
                };
                describe(p, &seg_res.segmentation, &wf.rgb, rr, 1.0)
            })
            .collect();
        // Regions with too few measured points borrow the median residual of
        // their neighbours, and the descriptor records that it was interpolated.
        {
            let adj = adjacency::build(&seg_res.segmentation);
            let mut filled = 0usize;
            for i in 0..descriptors.len() {
                if !descriptors[i].residual_insufficient {
                    continue;
                }
                let rid = descriptors[i].region_id;
                let mut vx: Vec<f32> = Vec::new();
                let mut vy: Vec<f32> = Vec::new();
                for (other, _) in adj.neighbours(rid) {
                    if let Some(o) = descriptors.get(other as usize) {
                        if !o.residual_insufficient && !o.residual_interpolated {
                            vx.push(o.residual_mean[0]);
                            vy.push(o.residual_mean[1]);
                        }
                    }
                }
                if vx.len() >= cfg.residual_flow.min_valid_points as usize {
                    vx.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    vy.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    let mx = vx[vx.len() / 2];
                    let my = vy[vy.len() / 2];
                    let d = &mut descriptors[i];
                    d.residual_mean = [mx, my];
                    d.residual_magnitude = (mx * mx + my * my).sqrt();
                    d.residual_var = 0.0;
                    d.residual_insufficient = false;
                    d.residual_interpolated = true;
                    d.residual_valid = 0;
                    filled += 1;
                }
            }
            if filled > 0 {
                warnings.push(format!(
                    "{filled} regions had no measured residual motion and borrowed it from adjacent regions (flagged residual_interpolated)"
                ));
            }
        }
        timings.regions_ms = t.elapsed().as_secs_f64() * 1000.0;

        // ---- tracking ------------------------------------------------------
        let t = Instant::now();
        let model_ref = ego
            .as_ref()
            .map(|e: &crate::motion::ego_motion::EgoMotionEstimate| &e.model);
        let track_frame = tracker.step(
            &seg_res.segmentation,
            &proposals,
            &mut descriptors,
            model_ref,
        );
        timings.tracking_ms = t.elapsed().as_secs_f64() * 1000.0;
        if track_frame.truncation.rows_truncated > 0 || track_frame.truncation.cols_truncated > 0 {
            warnings.push(format!(
                "assignment truncated: {} tracks and {} regions dropped by the configured caps",
                track_frame.truncation.rows_truncated, track_frame.truncation.cols_truncated
            ));
        }

        // ---- change energy -------------------------------------------------
        let t = Instant::now();
        let mut change_records: Vec<ChangeEnergyRecord> = Vec::new();
        let mut tracks_out: Vec<TrackRecord> = Vec::new();
        for tr in track_frame.tracks.iter() {
            let obs = match (&tr.descriptor, tr.state) {
                (Some(d), TrackState::Active)
                | (Some(d), TrackState::Split)
                | (Some(d), TrackState::Unresolved) => Some(d.feature_vector()),
                _ => None,
            };
            let rec = change.update(tr.track_id, obs);
            change_records.push(rec.clone());
            tracks_out.push(track_record(tr, Some(&rec)));
        }
        timings.change_ms = t.elapsed().as_secs_f64() * 1000.0;

        // ---- candidate unit hypotheses -------------------------------------
        let t = Instant::now();
        let units_analysis = crate::units::analyse(
            &tracks_out,
            &descriptors.iter().map(region_record).collect::<Vec<_>>(),
            &seg_res.segmentation,
            &cfg.units,
            wf.rgb.width * wf.rgb.height,
        );
        timings.units_ms = t.elapsed().as_secs_f64() * 1000.0;

        // ---- sparse candidate graph ---------------------------------------
        let t = Instant::now();
        let mut nodes: Vec<NodeSignals> = Vec::new();
        let mut region_to_track: HashMap<u32, u64> = HashMap::new();
        for tr in track_frame.tracks.iter() {
            if !matches!(
                tr.state,
                TrackState::Active | TrackState::Split | TrackState::Unresolved
            ) {
                continue;
            }
            if let Some(d) = &tr.descriptor {
                region_to_track.insert(d.region_id, tr.track_id);
                nodes.push(NodeSignals {
                    track_id: tr.track_id,
                    region_id: d.region_id,
                    series: change.normalized_series(tr.track_id),
                    residual_mean: d.residual_mean,
                    mean_color: d.mean_rgb,
                });
            }
        }
        let adj = adjacency::build(&seg_res.segmentation);
        let (local_edges, _local_dropped) = adj.local_edges_capped(cfg.graph.d_loc);
        let adjacent_pairs: Vec<(u64, u64)> = local_edges
            .iter()
            .filter_map(|e| {
                let a = *region_to_track.get(&e.a)?;
                let b = *region_to_track.get(&e.b)?;
                if a == b {
                    None
                } else {
                    Some((a, b))
                }
            })
            .collect();
        let (edges, graph_diag) = graph::build(&nodes, &adjacent_pairs, &cfg.graph);
        timings.graph_ms = t.elapsed().as_secs_f64() * 1000.0;
        graph_edges_last = edges.len();

        // ---- assemble ------------------------------------------------------
        let geometry = geometry_status(packet.camera.as_ref(), packet.depth.as_ref());
        let frame_record = FrameRecord {
            sequence: packet.sequence,
            timestamp_ns: packet.timestamp_ns,
            width: packet.image.width,
            height: packet.image.height,
            color_space: packet.image.color_space.name().to_string(),
            depth_present: packet.depth.is_some(),
            depth_metric: packet
                .depth
                .as_ref()
                .map(|d| d.is_metric())
                .unwrap_or(false),
            confirmed_actions: packet.actions.iter().filter(|a| a.confirmed).count(),
            unconfirmed_actions: packet.actions.iter().filter(|a| !a.confirmed).count(),
            calibration_present: packet.camera.is_some(),
        };

        let ego_kind_for_log = ego.as_ref().map(|e| e.model_kind.clone());
        let flow_ok_for_log = flow.as_ref().map(|f| f.stats.ok);
        let mut parts = SnapshotParts {
            frame: frame_record,
            working_scale: wf.loss.clone(),
            segmentation: seg_res.diagnostics.clone(),
            alternative,
            features: features.clone(),
            flow: flow.as_ref().map(|f| f.stats.clone()),
            ego,
            residual: residual_stats.clone(),
            regions: descriptors.iter().map(region_record).collect(),
            tracks: tracks_out.clone(),
            splits: track_frame.splits.clone(),
            merges: track_frame.merges.clone(),
            truncation: track_frame.truncation.clone(),
            new_tracks: track_frame.new_tracks.clone(),
            occluded: track_frame.occluded_tracks.clone(),
            reappeared: track_frame.reappeared_tracks.clone(),
            terminated: track_frame.terminated_tracks.clone(),
            change: change_summary(&change_records),
            graph: Some(graph_diag.clone()),
            edges: edges.clone(),
            ambiguity: ambiguity_sets(&tracks_out),
            units: Some(units_analysis.clone()),
            timings: Timings::default(),
            warnings: warnings.clone(),
            geometry_notes: geometry.reasons.clone(),
        };

        artifacts_out.frame_views.push(FrameView {
            frame: frame_index,
            segmentation: seg_res.segmentation.clone(),
            tracks: track_frame
                .tracks
                .iter()
                .filter_map(|t| t.region_id.map(|r| (t.track_id, r, t.state)))
                .collect(),
        });

        final_region_count = seg_res.segmentation.region_count;
        final_track_count = tracker.tracks().len();

        // ---- window boundary ----------------------------------------------
        let is_last = i + 1 == packets.len();
        let window_done =
            (i as u32 + 1 - window_first_frame) >= cfg.output.window_frames || is_last;
        if window_done {
            // overlay
            let t = Instant::now();
            let mut overlay_path = None;
            if cfg.output.write_overlay {
                let img = render_overlay(&OverlayInput {
                    rgb: &wf.rgb,
                    seg: &seg_res.segmentation,
                    flow: flow.as_ref(),
                    residual: residual_field.as_ref(),
                    tracks: &track_frame.tracks,
                    scale: cfg.output.overlay_scale as usize,
                    flow_scale: cfg.output.overlay_flow_scale,
                    residual_min_px: cfg.output.overlay_residual_min_px,
                });
                let path = overlays_dir.join(format!("window_{:04}.png", window_index));
                write_png(&path, img.width, img.height, &img.data)?;
                overlay_paths.push(path.display().to_string());
                overlay_path = Some(path);

                // Unit-level view: the candidate units as units, plus the verdict.
                let unit_img = crate::pipeline::overlay::render_units(
                    &crate::pipeline::overlay::UnitOverlayInput {
                        rgb: &wf.rgb,
                        seg: &seg_res.segmentation,
                        analysis: &units_analysis,
                        scale: cfg.output.overlay_scale as usize,
                        bridge_px: cfg.output.overlay_bridge_px as usize,
                    },
                );
                let unit_path = overlays_dir.join(format!("units_window_{:04}.png", window_index));
                write_png(&unit_path, unit_img.width, unit_img.height, &unit_img.data)?;
                overlay_paths.push(unit_path.display().to_string());
            }
            timings.overlay_ms = t.elapsed().as_secs_f64() * 1000.0;

            timings.total_ms = t_frame.elapsed().as_secs_f64() * 1000.0;
            parts.timings = timings.clone();
            stage_totals.accumulate(&timings);

            let boundary_residuals = match dense_boundary_field.as_ref().or(residual_field.as_ref())
            {
                Some(f) => crate::motion::residual_flow::boundary_residuals(
                    f,
                    &seg_res.segmentation,
                    &cfg.residual_flow,
                ),
                None => Vec::new(),
            };
            let snapshot = WindowSnapshot {
                factor: None,
                relations: Vec::new(),
                hierarchy: None,
                trajectories: None,
                boundary_residuals,
                schema_version: cfg.output.schema_version.clone(),
                crate_version: crate::CRATE_VERSION.to_string(),
                config_hash: config_hash.clone(),
                input_hash: input_hash.clone(),
                window_index,
                first_frame: window_first_frame,
                last_frame: frame_index,
                frame: parts.frame,
                working_scale: parts.working_scale,
                segmentation: parts.segmentation,
                segmentation_alternative: parts.alternative,
                features: parts.features,
                flow: parts.flow,
                ego_motion: parts.ego,
                residual: parts.residual,
                regions: parts.regions,
                tracks: parts.tracks,
                splits: parts.splits,
                merges: parts.merges,
                tracking_truncation: parts.truncation,
                new_tracks: parts.new_tracks,
                occluded_tracks: parts.occluded,
                reappeared_tracks: parts.reappeared,
                terminated_tracks: parts.terminated,
                change: parts.change,
                graph: parts.graph,
                graph_edges: parts.edges,
                ambiguity_sets: parts.ambiguity,
                units: parts.units,
                timings_ms: parts.timings,
                content_hash: String::new(),
                warnings: parts.warnings,
                notes: {
                    let mut n = parts.geometry_notes;
                    n.push(
                        "image-motion models are image-plane statements only; no SE(3) pose is produced"
                            .to_string(),
                    );
                    n.push(
                        "candidate graph edges are associations, not causal claims; unit and relation hypotheses are not resolved in this milestone"
                            .to_string(),
                    );
                    n
                },
            };
            let mut snapshot = snapshot;
            snapshot.content_hash = snapshot.content_hash_value();
            let path = snapshots_dir.join(format!("window_{:04}.json", window_index));
            write_json(&path, &snapshot)?;
            if let Some(f) = jsonl.as_mut() {
                use std::io::Write;
                writeln!(f, "{}", serde_json::to_string(&snapshot)?)?;
            }
            let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            artifacts.push(ArtifactRecord {
                path: path.display().to_string(),
                kind: "snapshot_json".to_string(),
                bytes,
            });
            if let Some(p) = overlay_path {
                let bytes = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                artifacts.push(ArtifactRecord {
                    path: p.display().to_string(),
                    kind: "overlay_png".to_string(),
                    bytes,
                });
            }
            // Optional diagnostic dump of the per-pixel region labels, for evaluating
            // against an external dataset's masks. Off unless the environment asks for
            // it, because it is large and nothing in the pipeline reads it.
            if std::env::var("ISSUE1_DUMP_LABELS").is_ok() {
                let seg = &seg_res.segmentation;
                let mut bytes = Vec::with_capacity(seg.labels.len() * 2);
                for l in &seg.labels {
                    bytes.extend_from_slice(&(*l as u16).to_le_bytes());
                }
                let lp = out_dir.join(format!("labels_window_{window_index:04}.bin"));
                let _ = std::fs::write(&lp, bytes);
            }
            snapshot_paths.push(path.display().to_string());
            artifacts_out.snapshots.push(snapshot);
            window_index += 1;
            window_first_frame = frame_index + 1;
        } else {
            timings.total_ms = t_frame.elapsed().as_secs_f64() * 1000.0;
            stage_totals.accumulate(&timings);
        }

        log.stage(
            frame_index,
            "frame",
            "processed",
            serde_json::json!({
                "regions": seg_res.segmentation.region_count,
                "tracks": track_frame.tracks.len(),
                "flow_ok": flow_ok_for_log,
                "ego": ego_kind_for_log,
                "graph_edges": edges.len(),
                "ms": timings.total_ms,
            }),
        );

        prev_working = Some(wf);
        prev_features = Some(features);
    }

    let total_ms = t_run.elapsed().as_secs_f64() * 1000.0;
    let finished = utc_now_string();
    // ---- reasoning stages over the run's history --------------------------
    // Relations and hierarchy need more than one window, so they run once at the
    // end over the whole track history and are attached to the final snapshot.
    // Without this they are reachable only through the check commands, which is
    // how they came to be disconnected from the pipeline.
    if cfg.output.attach_reasoning {
        let report = crate::relations::analyse(&artifacts_out.snapshots, &cfg.relations);
        let hierarchy = crate::hierarchy::analyse(&report.pairs, &cfg.hierarchy);
        // Common-factor separation over the run's change series, with spatial
        // groups taken from the real region adjacency of the last window rather
        // than singleton groups. Rows are tracks, columns are windows.
        let factor_record = build_factor_record(&artifacts_out, cfg);
        let trajectories = crate::trajectory::build(&artifacts_out.snapshots);
        let traj_summary =
            crate::trajectory::summarise(&trajectories, artifacts_out.snapshots.len());
        if let Some(last) = artifacts_out.snapshots.last_mut() {
            last.trajectories = Some(traj_summary);
            last.relations = report.pairs.clone();
            last.hierarchy = Some(hierarchy);
            last.factor = factor_record;
            last.content_hash = last.content_hash_value();
            let path = snapshots_dir.join(format!("window_{:04}.json", last.window_index));
            write_json(&path, last)?;
        }
    }

    let manifest_path = out_dir.join("run_manifest.json");
    let machine = machine_description();
    let manifest = RunManifest {
        schema_version: cfg.output.schema_version.clone(),
        crate_version: crate::CRATE_VERSION.to_string(),
        config_path: config_path.display().to_string(),
        config_hash: config_hash.clone(),
        config_effective_toml: cfg.to_toml_string().unwrap_or_default(),
        input_path: input_path.display().to_string(),
        input_hash: input_hash.clone(),
        git_commit: git_commit(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))),
        machine,
        started_at_utc: started,
        finished_at_utc: finished,
        total_ms,
        frames: packets.len(),
        windows: window_index as usize,
        stage_totals_ms: stage_totals.clone(),
        validation: validation.clone(),
        peak_rss_kb: peak_rss_kb(),
        artifacts: artifacts.clone(),
        learner_inputs: vec![format!("{} (decoded .i1f/.png frames only)", input_path.display())],
        notes: vec![
            "the learner read only the frame stream; no ground truth, mask, label or simulator state is read by this code path".to_string(),
            "every numeric bound used above is recorded in config_effective_toml".to_string(),
        ],
    };
    write_json(&manifest_path, &manifest)?;

    let summary = RunSummary {
        frames: packets.len(),
        windows: window_index as usize,
        total_ms,
        input_hash,
        config_hash,
        output_dir: out_dir.display().to_string(),
        manifest_path: manifest_path.display().to_string(),
        snapshot_paths,
        overlay_paths,
        validation_summary: validation.summary_line(),
        validation_ok: validation.ok(),
        peak_rss_kb: peak_rss_kb(),
        final_region_count,
        final_track_count,
        mean_flow_ok: if flow_frames > 0 {
            flow_ok_total as f64 / flow_frames as f64
        } else {
            0.0
        },
        ego_model_kinds: ego_kinds,
        graph_edges_last_window: graph_edges_last,
        timings: stage_totals,
    };
    Ok((summary, artifacts_out))
}

/// Convenience: decode a directory and run.
pub fn run_dir(
    cfg: &Config,
    config_path: &Path,
    input: &Path,
    out: &Path,
) -> Result<(RunSummary, RunArtifacts)> {
    let packets = crate::input::decoder::load_stream(input)
        .with_context(|| format!("decoding {}", input.display()))?;
    run(&packets, cfg, config_path, input, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::input::frame::RawImage;

    fn small_config() -> Config {
        let mut cfg =
            Config::from_toml_str(include_str!("../../configs/dev.toml")).expect("dev config");
        cfg.working.max_width = 64;
        cfg.working.max_height = 48;
        cfg.oversegmentation.target_regions = 30;
        cfg.oversegmentation.cap_max_regions = 60;
        cfg.oversegmentation.min_region_px = 8;
        cfg.features.max_features = 80;
        cfg.output.window_frames = 2;
        cfg.output.overlay_scale = 2;
        cfg
    }

    fn moving_square_frames(n: usize) -> Vec<FramePacket> {
        let (w, h) = (64u32, 48u32);
        let mut out = Vec::new();
        for k in 0..n {
            let mut data = vec![0u8; (w * h * 3) as usize];
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let mut c = [30u8, 30u8, 40u8];
                    if (x / 4 + y / 4) % 2 == 0 {
                        c = [40, 40, 52];
                    }
                    let ox = 10 + k * 2;
                    if x >= ox && x < ox + 14 && y >= 14 && y < 32 {
                        c = [220, 180, 40];
                    }
                    let o = (y * w as usize + x) * 3;
                    data[o] = c[0];
                    data[o + 1] = c[1];
                    data[o + 2] = c[2];
                }
            }
            out.push(FramePacket::new(
                k as u64,
                k as u64 * 33_000_000,
                RawImage::from_rgb8(w, h, data),
            ));
        }
        out
    }

    #[test]
    fn pipeline_runs_and_writes_snapshot_and_overlay() {
        let dir = std::env::temp_dir().join("issue1-runner-test");
        let _ = std::fs::remove_dir_all(&dir);
        ensure_dir(&dir).unwrap();
        let cfg = small_config();
        let packets = moving_square_frames(5);
        let (summary, artifacts) = run(
            &packets,
            &cfg,
            Path::new("configs/dev.toml"),
            Path::new("frames"),
            &dir,
        )
        .unwrap();
        assert_eq!(summary.frames, 5);
        assert!(summary.windows >= 3);
        assert_eq!(artifacts.snapshots.len(), summary.windows);
        assert!(summary.final_region_count > 0);
        for p in &summary.snapshot_paths {
            assert!(Path::new(p).exists(), "{p}");
        }
        assert!(!summary.overlay_paths.is_empty());
        assert!(Path::new(&summary.manifest_path).exists());
        let last = artifacts.snapshots.last().unwrap();
        assert!(last.ego_motion.is_some());
        assert!(last.flow.is_some());
        assert!(!last.regions.is_empty());
        assert!(last.graph.is_some());
    }

    #[test]
    fn strict_validation_blocks_a_broken_stream() {
        let dir = std::env::temp_dir().join("issue1-runner-strict");
        let _ = std::fs::remove_dir_all(&dir);
        ensure_dir(&dir).unwrap();
        let cfg = small_config();
        let mut packets = moving_square_frames(3);
        packets[2].timestamp_ns = packets[1].timestamp_ns;
        let err = run(&packets, &cfg, Path::new("c.toml"), Path::new("f"), &dir);
        assert!(err.is_err());
        let msg = format!("{}", err.err().unwrap());
        assert!(msg.contains("timestamp_reversal"), "{msg}");
    }

    #[test]
    fn run_is_deterministic_for_the_same_input() {
        let dir_a = std::env::temp_dir().join("issue1-runner-det-a");
        let dir_b = std::env::temp_dir().join("issue1-runner-det-b");
        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);
        ensure_dir(&dir_a).unwrap();
        ensure_dir(&dir_b).unwrap();
        let cfg = small_config();
        let packets = moving_square_frames(4);
        let (a, _) = run(&packets, &cfg, Path::new("c"), Path::new("f"), &dir_a).unwrap();
        let (b, _) = run(&packets, &cfg, Path::new("c"), Path::new("f"), &dir_b).unwrap();
        assert_eq!(a.input_hash, b.input_hash);
        assert_eq!(a.snapshot_paths.len(), b.snapshot_paths.len());
        // Timings are the only field that legitimately differs between runs, so
        // the reproducibility check is the content hash.
        let ea: Vec<&str> = a.snapshot_paths.iter().map(|s| s.as_str()).collect();
        let eb: Vec<&str> = b.snapshot_paths.iter().map(|s| s.as_str()).collect();
        for (pa, pb) in ea.iter().zip(eb.iter()) {
            let ja: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(pa).unwrap()).unwrap();
            let jb: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(pb).unwrap()).unwrap();
            assert_eq!(
                ja["content_hash"].as_str().unwrap(),
                jb["content_hash"].as_str().unwrap(),
                "snapshot content must be reproducible"
            );
            assert_ne!(ja["content_hash"].as_str().unwrap(), "");
        }
    }
}

/// Build the common-factor record for the run's change series.
///
/// Rows are tracks, columns are windows, and the entry is the track's normalised
/// change energy in that window with weight 0 where there is no record. Spatial
/// groups come from the region adjacency of the last window, so the groupwise dual
/// projection acts on real neighbouring regions instead of singletons.
fn build_factor_record(
    artifacts: &RunArtifacts,
    cfg: &Config,
) -> Option<crate::pipeline::snapshot::FactorRecord> {
    let windows = &artifacts.snapshots;
    if windows.is_empty() {
        return None;
    }
    let mut track_ids: Vec<u64> = Vec::new();
    for w in windows {
        for t in &w.tracks {
            if !track_ids.contains(&t.track_id) {
                track_ids.push(t.track_id);
            }
        }
    }
    if track_ids.len() < 2 {
        return None;
    }
    let rows = track_ids.len();
    let cols = windows.len();
    let mut e = nalgebra::DMatrix::<f64>::zeros(rows, cols);
    let mut wt = nalgebra::DMatrix::<f64>::zeros(rows, cols);
    let mut region_ids: Vec<Option<u32>> = vec![None; rows];
    for (j, w) in windows.iter().enumerate() {
        for t in &w.tracks {
            let Some(i) = track_ids.iter().position(|id| *id == t.track_id) else {
                continue;
            };
            region_ids[i] = t.region_id.or(region_ids[i]);
            if let Some(c) = &t.change {
                if !c.missing {
                    e[(i, j)] = c.normalized as f64;
                    wt[(i, j)] = 1.0;
                }
            }
        }
    }
    let input = crate::factors::FactorInput::from_dense(
        e,
        wt,
        track_ids,
        region_ids.clone(),
        windows.iter().map(|w| w.window_index).collect(),
    )
    .ok()?;
    let groups = match artifacts.frame_views.last() {
        Some(view) => {
            let adjacency = crate::regions::adjacency::build(&view.segmentation);
            let graph = crate::factors::RegionAdjacencyGraph::from(&adjacency);
            let fcfg = crate::factors::FactorConfig::default();
            crate::factors::build_spatial_groups(&graph, input.rows(), &region_ids, &fcfg)
        }
        None => crate::factors::SpatialGroups::singleton(input.rows()),
    };
    let fcfg = crate::factors::FactorConfig::default();
    let result = crate::factors::solve_common_factors_pdhg(&input, &groups, &fcfg);
    let energy_f: f64 = result.f.iter().map(|v| v * v).sum();
    let energy_l: f64 = result.l.iter().map(|v| v * v).sum();
    let total = (energy_f + energy_l).max(1e-12);
    let _ = cfg;
    Some(crate::pipeline::snapshot::FactorRecord {
        factor_status: format!("{:?}", result.factor_status),
        status_reasons: result
            .status_reasons
            .iter()
            .map(|r| format!("{:?}", r))
            .collect(),
        solver_status: format!("{:?}", result.solver_status),
        rows: input.rows(),
        columns: input.cols(),
        iterations: result.iterations,
        objective: result.objective,
        share_absorbed_by_f: energy_f / total,
        share_absorbed_by_l: energy_l / total,
        effective_rank_l: 0.0,
        kappa: f64::NAN,
        support_incoherence: f64::NAN,
        parameter_sensitivity: f64::NAN,
        interpretation: "the shared/local split is a decomposition, not an object; diagnostics are run by factor-run, not by the pipeline, so kappa and support incoherence are not reported here".to_string(),
    })
}
