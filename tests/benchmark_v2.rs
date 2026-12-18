//! Integration tests for Benchmark V2.
//!
//! These are the guards a confirmatory run depends on:
//!
//! * the generators still produce the registered scene set (digest match),
//! * every scene carries the ground truth its capability needs,
//! * a dataset is readable by the pipeline's own frame decoder, and the
//!   ground truth converts to the v1 shape the existing scorers consume.

use issue1::evaluation::benchmark_v2 as v2;

fn repo(rel: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

fn config() -> v2::BenchmarkV2Config {
    v2::BenchmarkV2Config::load(&repo("configs/benchmark_v2.toml")).unwrap()
}

fn thresholds() -> v2::BenchmarkV2Thresholds {
    v2::BenchmarkV2Thresholds::load(&repo("configs/benchmark_v2_thresholds.toml")).unwrap()
}

#[test]
fn the_registered_digest_still_matches_the_generators() {
    let cfg = config();
    let th = thresholds();
    let digest = v2::scene_set_digest(&cfg, &th.seeds.dev).unwrap();
    assert_eq!(
        digest, th.scene_set_digest,
        "the scene generators no longer produce the registered scene set; re-register before any run"
    );
}

#[test]
fn the_registration_is_ahead_of_any_run() {
    let th = thresholds();
    assert!(th.registered_before_any_run);
    // Every scene has a threshold, and every capability rule points at scenes
    // that have one.
    for scene in v2::SceneId::all() {
        let t = th
            .thresholds
            .get(scene.id())
            .unwrap_or_else(|| panic!("no threshold for {}", scene.id()));
        assert!(!t.metric.trim().is_empty());
    }
    // Discovery is 5 of 5 (D-5): S1-S4 and S6, with S5, S7 and S8 excluded and
    // the reason recorded.
    assert_eq!(th.denominators.discovery.len(), 5);
    for scene in ["S5", "S7", "S8"] {
        assert!(th.denominators.excluded.contains_key(scene));
    }
}

#[test]
fn every_scene_carries_the_ground_truth_its_capability_needs() {
    let cfg = config();
    let th = thresholds();
    let seed = th.seeds.dev[0];

    // S1: two bodies, different image velocity, identical appearance.
    let s1 = v2::render_scene(v2::SceneId::S1, &cfg, seed).unwrap();
    let f = &s1.gt.frame_gt[4];
    assert_eq!(f.bodies.len(), 2);
    assert_eq!(f.bodies[0].colour, f.bodies[1].colour);
    assert!((f.bodies[0].image_velocity[0] - f.bodies[1].image_velocity[0]).abs() > 0.3);

    // S2: identical image velocity, positive gap on every frame.
    let s2 = v2::render_scene(v2::SceneId::S2, &cfg, seed).unwrap();
    for f in &s2.gt.frame_gt {
        let (a, b) = (&f.bodies[0], &f.bodies[1]);
        assert!((a.image_velocity[0] - b.image_velocity[0]).abs() < 1e-3);
        let gap = (b.center[0] - a.center[0]).abs() - a.radii[0] - b.radii[0];
        assert!(gap > cfg.scene_2.min_gap_px - 2.0, "gap {gap}");
    }

    // S3: contact measured on every frame.
    let s3 = v2::render_scene(v2::SceneId::S3, &cfg, seed).unwrap();
    assert!(s3.gt.frame_gt.iter().all(|f| f
        .contacts
        .first()
        .map(|c| c.area_px > 0)
        .unwrap_or(false)));

    // S4: one body in three parts with two parent links.
    let s4 = v2::render_scene(v2::SceneId::S4, &cfg, seed).unwrap();
    assert_eq!(s4.gt.frame_gt[0].bodies.len(), 1);
    assert_eq!(s4.gt.frame_gt[0].parts.len(), 3);
    assert_eq!(s4.gt.parent_links.len(), 2);

    // S5: one body, and the outline really moves. Radial harmonics nearly
    // preserve area, so the check is on the silhouette, not on the area.
    let s5 = v2::render_scene(v2::SceneId::S5, &cfg, seed).unwrap();
    assert_eq!(s5.gt.frame_gt[0].bodies.len(), 1);
    let n = (cfg.width * cfg.height) as usize;
    let decode = |frame: usize| -> Vec<u8> {
        issue1::evaluation::scenarios::mask_from_rle(&s5.gt.frame_gt[frame].bodies[0].mask_rle, n)
    };
    let a = decode(0);
    let b = decode(6);
    let area = a.iter().filter(|v| **v != 0).count().max(1);
    let moved = a.iter().zip(b.iter()).filter(|(x, y)| **x != **y).count();
    assert!(
        moved as f32 / area as f32 > 0.05,
        "deformation must move the silhouette: {moved} of {area}"
    );

    // S6: two camera-induced bodies at different depths plus one mover.
    let s6 = v2::render_scene(v2::SceneId::S6, &cfg, seed).unwrap();
    let mid = &s6.gt.frame_gt[s6.gt.frame_gt.len() / 2];
    let induced = mid.bodies.iter().filter(|b| b.camera_induced).count();
    assert_eq!(induced, 2);
    let depths: Vec<f32> = mid.bodies.iter().map(|b| b.depth).collect();
    assert!(
        depths.iter().cloned().fold(0.0f32, f32::max)
            - depths.iter().cloned().fold(f32::INFINITY, f32::min)
            > 1.0
    );

    // S7: at least three interior gaps, and a distractor at the exit.
    let s7 = v2::render_scene(v2::SceneId::S7, &cfg, seed).unwrap();
    let target_gaps: Vec<_> = s7
        .gt
        .gaps_of(1)
        .into_iter()
        .filter(|g| g.length_frames >= cfg.scene_7.min_gap_frames)
        .collect();
    assert!(target_gaps.len() >= 3, "{} gaps", target_gaps.len());
    assert!(target_gaps.iter().any(|g| g
        .closest_other_at_exit
        .as_ref()
        .map(|c| c.same_direction)
        .unwrap_or(false)));

    // S8: shadows on most frames, never inside a body mask, illumination ramps.
    let s8 = v2::render_scene(v2::SceneId::S8, &cfg, seed).unwrap();
    let shadowed = s8.gt.frame_gt.iter().filter(|f| f.shadow_area > 0).count();
    assert!(shadowed > s8.gt.frame_gt.len() / 2);
    let first = s8.gt.frame_gt.first().unwrap().illumination;
    let last = s8.gt.frame_gt.last().unwrap().illumination;
    assert!((last - first).abs() > 0.2);
    assert_eq!(s8.gt.shadow_body_ids.len(), 2);
}

#[test]
fn a_written_dataset_is_readable_by_the_pipeline_decoder_and_converts_to_v1_gt() {
    let cfg = config();
    let dir = std::env::temp_dir().join("issue1-benchmark-v2-integration");
    let _ = std::fs::remove_dir_all(&dir);
    let manifest = v2::write_scene(&dir, v2::SceneId::S3, &cfg, 1001).unwrap();
    let packets =
        issue1::input::decoder::load_stream(std::path::Path::new(&manifest.frames_dir)).unwrap();
    assert_eq!(packets.len(), cfg.scene_3.frames as usize);
    let gt = v2::load_scene_gt(&dir).unwrap();
    let v1 = gt.as_v1_frames();
    assert_eq!(v1.len(), gt.frame_gt.len());
    // The v1 shape keeps every body and no platform.
    for (a, b) in v1.iter().zip(gt.frame_gt.iter()) {
        assert_eq!(a.objects.len(), b.bodies.len());
        assert_eq!(a.platform.area, 0);
    }
    // The manifest records what the scene can and cannot test, and the digest of
    // the scene set it came from.
    assert_eq!(manifest.scene, "S3");
    assert!(manifest.scene_set_digest.starts_with("fnv1a128:"));
    assert!(!manifest.can_test.is_empty());
    assert!(!manifest.cannot_test.is_empty());
}

#[test]
fn the_document_covers_every_scene_and_every_capability() {
    let doc = std::fs::read_to_string(repo("docs/BENCHMARK_V2.md")).unwrap();
    for scene in v2::SceneId::all() {
        assert!(
            doc.contains(scene.id()),
            "docs/BENCHMARK_V2.md never names {}",
            scene.id()
        );
        assert!(
            doc.contains(scene.capability()),
            "docs/BENCHMARK_V2.md never names the capability {:?}",
            scene.capability()
        );
    }
    for needle in [
        "balanced pair F1",
        "discovery denominator",
        "power",
        "V1 verdict",
        "untestable",
    ] {
        assert!(
            doc.contains(needle),
            "docs/BENCHMARK_V2.md lacks {needle:?}"
        );
    }
}
