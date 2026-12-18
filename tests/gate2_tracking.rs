//! Gate 2 integration: region descriptors, temporal association with split and
//! merge, change energy against the documented predictor and its no-history
//! baseline, and the sparse candidate graph with its caps.

use issue1::config::{ChangeConfig, GraphConfig, TrackingConfig};
use issue1::graph::{build as build_graph, EdgeKind, NodeSignals};
use issue1::motion::change_energy::{ChangeTracker, FeatureVector, PredictorKind};
use issue1::vision::oversegmentation::Segmentation;

fn tracking_cfg() -> TrackingConfig {
    TrackingConfig {
        max_tracks: 100,
        max_regions: 100,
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

fn change_cfg() -> ChangeConfig {
    ChangeConfig {
        history_window: 6,
        uncertainty_window: 4,
        uncertainty_floor: 0.25,
        w_vx: 1.0,
        w_vy: 1.0,
        w_area: 0.5,
        scale_vx_px: 2.0,
        scale_vy_px: 2.0,
        scale_log_area: 0.05,
    }
}

fn graph_cfg() -> GraphConfig {
    GraphConfig {
        d_loc: 3,
        q_max: 5,
        d_nonloc: 2,
        d_total: 4,
        tau_max: 2,
        min_abs_association: 0.4,
        zero_variance_eps: 1e-6,
        signature_bins: 4,
        min_series_len: 3,
    }
}

fn fv(vx: f32, vy: f32, area: f32) -> FeatureVector {
    FeatureVector {
        vx,
        vy,
        log_area: area.ln(),
    }
}

#[test]
fn change_energy_predictor_beats_the_no_history_baseline_on_a_ramp() {
    let mut tracker = ChangeTracker::new(change_cfg());
    let mut last = None;
    for i in 0..10 {
        last = Some(tracker.update(1, Some(fv(0.3 * i as f32, 0.0, 100.0))));
    }
    let r = last.unwrap();
    assert_eq!(r.predictor, PredictorKind::LinearExtrapolation);
    assert_eq!(r.beats_baseline, Some(true));
    assert!(r.raw < r.baseline_raw.unwrap());
    assert!(r.normalized.is_finite() && r.normalized >= 0.0);
    // Both the raw and the normalised residual are stored.
    assert!(r.scales.iter().all(|s| *s > 0.0));
    assert!(r.weights.iter().all(|w| *w >= 0.0));
}

#[test]
fn change_energy_reports_no_history_honestly() {
    let mut tracker = ChangeTracker::new(change_cfg());
    let r = tracker.update(9, Some(fv(1.0, 1.0, 64.0)));
    assert_eq!(r.predictor, PredictorKind::NoHistory);
    assert!(r.predicted_vector.is_none());
    assert!(r.baseline_vector.is_none());
    assert_eq!(r.raw, 0.0);
    // A missing observation is flagged, not silently zero.
    let m = tracker.update(9, None);
    assert!(m.missing);
}

#[test]
fn graph_keeps_its_caps_and_reports_recall_loss() {
    let mut nodes = Vec::new();
    for i in 0..12u64 {
        let series: Vec<f32> = (0..10)
            .map(|k| ((k as f32 + i as f32) * 0.7).sin())
            .collect();
        nodes.push(NodeSignals {
            track_id: i + 1,
            region_id: i as u32,
            series,
            residual_mean: [(i as f32 * 0.1).sin(), 0.2],
            mean_color: [0.4, 0.4, 0.5],
        });
    }
    let adjacent: Vec<(u64, u64)> = (1..12u64).map(|i| (i, i + 1)).collect();
    let (edges, diag) = build_graph(&nodes, &adjacent, &graph_cfg());
    assert_eq!(diag.nodes, 12);
    assert!(diag.local_edges <= adjacent.len());
    assert!(diag.probe_coverage_ratio > 0.0 && diag.probe_coverage_ratio <= 1.0);
    assert!(diag.recall_note.contains("Candidate recall lost"));
    assert!(diag
        .causal_note
        .contains("does not establish a causal path"));
    let mut degree = std::collections::HashMap::new();
    for e in &edges {
        *degree.entry(e.a).or_insert(0) += 1;
        *degree.entry(e.b).or_insert(0) += 1;
        assert_eq!(e.causal_status, "not_causal_evidence");
        assert_eq!(e.confidence.kind, "heuristic_score");
    }
    assert!(degree.values().all(|d| *d <= graph_cfg().d_total));
}

#[test]
fn zero_variance_series_is_not_called_correlated() {
    let nodes = vec![
        NodeSignals {
            track_id: 1,
            region_id: 0,
            series: vec![1.0; 9],
            residual_mean: [0.0, 0.0],
            mean_color: [0.5, 0.5, 0.5],
        },
        NodeSignals {
            track_id: 2,
            region_id: 1,
            series: vec![1.0; 9],
            residual_mean: [0.0, 0.0],
            mean_color: [0.5, 0.5, 0.5],
        },
    ];
    let (edges, diag) = build_graph(&nodes, &[(1, 2)], &graph_cfg());
    assert_eq!(diag.zero_variance_nodes, 2);
    assert!(edges.iter().all(|e| e.association == 0.0));
}

#[test]
fn lagged_association_is_labelled_as_a_candidate_only() {
    let mut a = vec![0.0f32; 10];
    let mut b = vec![0.0f32; 10];
    a[2] = 3.0;
    a[3] = 2.0;
    b[4] = 3.0;
    b[5] = 2.0;
    let nodes = vec![
        NodeSignals {
            track_id: 1,
            region_id: 0,
            series: a,
            residual_mean: [0.0, 0.0],
            mean_color: [0.3, 0.3, 0.3],
        },
        NodeSignals {
            track_id: 2,
            region_id: 1,
            series: b,
            residual_mean: [0.0, 0.0],
            mean_color: [0.3, 0.3, 0.3],
        },
    ];
    let (edges, _) = build_graph(&nodes, &[], &graph_cfg());
    let e = edges
        .iter()
        .find(|e| !e.local)
        .expect("a non-local candidate must exist");
    assert_eq!(e.kind, EdgeKind::PropagationCandidate);
    assert_eq!(e.best_lag, 2);
    assert!(e.confidence.note.contains("propagation candidate"));
}

#[test]
fn segmentation_energy_is_not_constant_in_the_labels() {
    use issue1::vision::image_ops::RgbImageU8;
    use issue1::vision::oversegmentation::{energy_of, segment_slic, Center};
    let mut rgb = RgbImageU8::new(48, 32);
    for y in 0..32 {
        for x in 0..48 {
            let c = if x < 16 {
                [20, 30, 200]
            } else if x < 32 {
                [200, 180, 20]
            } else {
                [20, 200, 80]
            };
            rgb.set(x, y, c);
        }
    }
    let cfg = issue1::config::OversegmentationConfig {
        method: "slic".to_string(),
        target_regions: 24,
        compactness: 14.0,
        iterations: 5,
        min_region_px: 8,
        cap_max_regions: 60,
        boundary_lambda: 0.6,
        boundary_weight_mode: "gradient".to_string(),
        boundary_beta: 0.02,
        connectivity_passes: 2,
        compare_alternative: false,
    };
    let result = segment_slic(&rgb, &cfg);
    assert!(result.diagnostics.energy.boundary_term > 0.0);
    assert!(result.diagnostics.energy.boundary_edges > 0);
    assert!(result.diagnostics.energy.boundary_edges < result.diagnostics.energy.pixel_edges);

    // Recomputing the energy on a single-label map gives zero boundary cost, so
    // the term genuinely depends on where the boundaries are.
    let n = 48 * 32;
    let uniform = vec![0u32; n];
    let centers = vec![Center {
        l: 50.0,
        a: 0.0,
        b: 0.0,
        x: 0.0,
        y: 0.0,
    }];
    let lab: Vec<[f64; 3]> = (0..n)
        .map(|i| {
            let x = i % 48;
            let y = i / 48;
            let c = rgb.pixel_f(x, y);
            let l = issue1::vision::image_ops::srgb_to_lab(c);
            [l[0] as f64, l[1] as f64, l[2] as f64]
        })
        .collect();
    let e0 = energy_of(&lab, &uniform, &centers, 48, 32, &cfg);
    assert_eq!(e0.boundary_term, 0.0);
}

#[test]
fn segmentation_is_connected_and_capped() {
    use issue1::vision::image_ops::RgbImageU8;
    use issue1::vision::oversegmentation::segment_slic;
    let mut rgb = RgbImageU8::new(64, 48);
    for y in 0..48 {
        for x in 0..64 {
            rgb.set(x, y, [((x * 4) % 256) as u8, ((y * 5) % 256) as u8, 90]);
        }
    }
    let cfg = issue1::config::OversegmentationConfig {
        method: "slic".to_string(),
        target_regions: 40,
        compactness: 12.0,
        iterations: 5,
        min_region_px: 10,
        cap_max_regions: 25,
        boundary_lambda: 0.5,
        boundary_weight_mode: "gradient".to_string(),
        boundary_beta: 0.02,
        connectivity_passes: 3,
        compare_alternative: true,
    };
    let r = segment_slic(&rgb, &cfg);
    assert!(r.segmentation.region_count <= 25);
    assert!(r.diagnostics.cap_hit);
    assert!(r.segmentation.is_connected());
    let total: usize = r.segmentation.region_areas().iter().sum();
    assert_eq!(total, 64 * 48);
    let _ = Segmentation {
        width: 1,
        height: 1,
        labels: vec![0],
        region_count: 1,
    };
    let _ = tracking_cfg();
}
