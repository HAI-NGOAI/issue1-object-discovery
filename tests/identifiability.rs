//! Identifiability and honesty guards.
//!
//! These tests exist to fail if a future change starts asserting more than the
//! evidence supports: a 2-D model becoming a pose, an uncalibrated score being
//! called a probability, a correlation becoming a causal edge, or an ambiguity
//! being collapsed into a single answer.

use issue1::config::EgoMotionConfig;
use issue1::geometry::image_transform::{Affine2D, ImageMotionModel};
use issue1::geometry::pose_3d::{
    se3_from_calibrated_depth, se3_from_image_motion, NotAvailableReason, Se3Status,
};
use issue1::motion::ego_motion::estimate_flow_model;
use issue1::vision::optical_flow::{FlowField, FlowPoint, FlowStats, PointStatus};

fn ego_cfg() -> EgoMotionConfig {
    EgoMotionConfig {
        ransac_iterations: 200,
        inlier_threshold_px: 0.5,
        min_inliers: 10,
        refine_passes: 2,
        homography_rms_improvement: 0.7,
        homography_max_condition: 1e7,
        min_spread_px: 10.0,
        seed: 4242,
        pure_rotation_translation_px: 0.35,
    }
}

fn field_from(transform: impl Fn(f64, f64) -> (f64, f64)) -> FlowField {
    let mut points = Vec::new();
    for i in 0..7 {
        for j in 0..7 {
            let x0 = 8.0 + i as f32 * 7.0;
            let y0 = 8.0 + j as f32 * 7.0;
            let (x1, y1) = transform(x0 as f64, y0 as f64);
            points.push(FlowPoint {
                x0,
                y0,
                x1: x1 as f32,
                y1: y1 as f32,
                status: PointStatus::Ok,
                fb_error: 0.01,
                min_eig: 0.02,
                uncertainty_px: 0.1,
            });
        }
    }
    let n = points.len();
    FlowField {
        points,
        stats: FlowStats {
            input_points: n,
            ok: n,
            rejected_fb: 0,
            rejected_inconsistent: 0,
            rejected_oob: 0,
            low_texture: 0,
            ransac_outliers: 0,
            median_dx: 0.0,
            median_dy: 0.0,
            mean_fb_error: 0.0,
        },
        pyramid_levels: 1,
        width: 80,
        height: 80,
    }
}

#[test]
fn a_homography_is_never_reported_as_a_pose() {
    // A genuine projective motion, which a homography explains better than an
    // affine map. Even so, no pose may be produced.
    let h = issue1::geometry::image_transform::Homography2D::from_row_major([
        1.02, 0.01, 1.5, -0.01, 0.99, -0.5, 0.0008, 0.0002, 1.0,
    ]);
    let field = field_from(|x, y| h.apply(x, y).unwrap());
    let e = estimate_flow_model(&field, &ego_cfg()).expect("a model must be found");
    assert!(e.image_plane_only);
    assert!(!e.se3.is_available());
    match &e.se3 {
        Se3Status::NotAvailable { reason, .. } => {
            assert_eq!(*reason, NotAvailableReason::ImagePlaneModelOnly)
        }
        _ => panic!("an image-plane model must never yield a pose"),
    }
    // The affine model is also never promoted.
    let affine_field = field_from(|x, y| (x + 1.0, y - 0.5));
    let e2 = estimate_flow_model(&affine_field, &ego_cfg()).unwrap();
    assert!(!e2.se3.is_available());
}

#[test]
fn the_calibrated_path_reports_the_capability_gap() {
    match se3_from_image_motion("affine") {
        Se3Status::NotAvailable { reason, .. } => {
            assert_eq!(reason, NotAvailableReason::ImagePlaneModelOnly)
        }
        _ => panic!(),
    }
    match se3_from_calibrated_depth(true, true, true) {
        Se3Status::NotAvailable { reason, .. } => {
            assert_eq!(reason, NotAvailableReason::NotImplementedInThisMilestone)
        }
        _ => panic!("metric 3-D pose estimation is out of scope and must say so"),
    }
    match se3_from_calibrated_depth(true, false, true) {
        Se3Status::NotAvailable { reason, .. } => {
            assert_eq!(reason, NotAvailableReason::NoCalibratedDepth)
        }
        _ => panic!(),
    }
}

#[test]
fn model_selection_reports_both_fits_and_a_reason() {
    let field = field_from(|x, y| (x + 2.0, y + 1.0));
    let e = estimate_flow_model(&field, &ego_cfg()).unwrap();
    assert_eq!(e.model_kind, "affine");
    assert!(e.affine_fit.is_some());
    assert!(!e.selection_reason.is_empty());
    // Selection is a stated decision, not a silent default.
    assert!(
        e.selection_reason.contains("affine retained")
            || e.selection_reason.contains("only the affine"),
        "{}",
        e.selection_reason
    );
    assert!(!e.inlier_indices.is_empty());
}

#[test]
fn a_degenerate_field_yields_no_model_rather_than_a_guess() {
    let mut field = field_from(|x, y| (x, y));
    field.points.truncate(5);
    assert!(estimate_flow_model(&field, &ego_cfg()).is_none());
}

#[test]
fn identity_ambiguity_is_preserved_in_the_tracker() {
    use issue1::motion::residual_flow::RegionResidual;
    use issue1::regions::descriptor::describe;
    use issue1::regions::proposal::build as build_props;
    use issue1::tracking::track_state::{TrackState, Tracker};
    use issue1::vision::image_ops::RgbImageU8;
    use issue1::vision::oversegmentation::Segmentation;

    // Two identical regions side by side; after one frame both are plausible
    // continuations of the previous left region if the motion model is wrong.
    let (w, h) = (40usize, 20usize);
    let mut labels = vec![0u32; w * h];
    let mut rgb = RgbImageU8::new(w, h);
    for y in 0..h {
        for x in 0..w {
            rgb.set(x, y, [30, 30, 30]);
        }
    }
    for (i, x0) in [6usize, 24usize].iter().enumerate() {
        for y in 5..15 {
            for x in *x0..(*x0 + 6) {
                labels[y * w + x] = (i + 1) as u32;
                rgb.set(x, y, [200, 200, 40]);
            }
        }
    }
    let seg = Segmentation {
        width: w,
        height: h,
        labels,
        region_count: 3,
    };
    let props = build_props(&seg);
    let resid = RegionResidual {
        mean: [0.0, 0.0],
        mean_magnitude: 0.0,
        var: 0.0,
        valid: 20,
        mean_uncertainty_px: 0.1,
        coherent: false,
        insufficient: false,
    };
    let mut descs: Vec<_> = props
        .iter()
        .map(|p| describe(p, &seg, &rgb, resid, 1.0))
        .collect();
    let mut tracker = Tracker::new(issue1::config::TrackingConfig {
        max_tracks: 50,
        max_regions: 50,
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
    });
    let f0 = tracker.step(&seg, &props, &mut descs, None);
    assert_eq!(f0.tracks.len(), 3);
    // Same scene again: identities continue, no duplicates.
    let f1 = tracker.step(&seg, &props, &mut descs, None);
    assert_eq!(f1.tracks.len(), 3);
    assert!(f1.new_tracks.is_empty());
    assert!(f1
        .tracks
        .iter()
        .all(|t| t.state == TrackState::Active || t.state == TrackState::Unresolved));
    // Ambiguous tracks must carry their competing hypotheses, not a silent pick.
    for t in f1.tracks.iter().filter(|t| t.identity_ambiguous) {
        assert!(t.hypotheses.len() >= 2);
    }
}

#[test]
fn homography_selection_requires_all_conditions() {
    // A pure translation is equally well explained by both models; the affine
    // model must be kept because the homography adds nothing.
    let field = field_from(|x, y| (x + 0.75, y + 0.25));
    let e = estimate_flow_model(&field, &ego_cfg()).unwrap();
    assert_eq!(e.model_kind, "affine");
    let aff = e.affine_fit.unwrap();
    assert!(aff.rms < 1e-6);
    let _ = Affine2D::identity();
    let _ = ImageMotionModel::identity_affine();
}
