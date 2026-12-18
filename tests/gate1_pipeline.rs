//! Gate 1 integration: the pipeline runs end to end on the S1 renderer, writes
//! the versioned artifacts, never promotes image motion to a pose, and does not
//! depend on the evaluator's ground-truth store.

use issue1::config::Config;
use issue1::evaluation::scenarios::write_s1_dataset;
use issue1::input::decoder::load_stream;
use issue1::pipeline::runner::run;
use std::path::{Path, PathBuf};

fn cfg() -> Config {
    let mut cfg = Config::from_toml_str(include_str!("../configs/default.toml")).unwrap();
    cfg.working.max_width = 96;
    cfg.working.max_height = 72;
    cfg.oversegmentation.target_regions = 45;
    cfg.oversegmentation.cap_max_regions = 80;
    cfg.features.max_features = 120;
    cfg.scenario_s1.frames = 6;
    cfg.scenario_s1.width = 96;
    cfg.scenario_s1.height = 72;
    cfg.scenario_s1.supersample = 2;
    cfg.output.overlay_scale = 2;
    cfg.output.window_frames = 1;
    cfg
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("issue1-it-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn s1_runs_end_to_end_and_writes_every_artifact() {
    let cfg = cfg();
    let dir = scratch("s1");
    let dataset = dir.join("dataset");
    std::fs::create_dir_all(&dataset).unwrap();
    let manifest = write_s1_dataset(&dataset, &cfg.scenario_s1).unwrap();
    let frames = PathBuf::from(&manifest.frames_dir);
    let packets = load_stream(&frames).unwrap();
    let out = dir.join("run");
    std::fs::create_dir_all(&out).unwrap();
    let (summary, artifacts) = run(
        &packets,
        &cfg,
        Path::new("configs/default.toml"),
        &frames,
        &out,
    )
    .unwrap();

    assert_eq!(summary.frames, 6);
    assert_eq!(summary.windows, 6);
    assert!(summary.validation_ok);
    assert!(
        summary.final_region_count > 3,
        "regions: {}",
        summary.final_region_count
    );
    assert!(summary.final_track_count > 3);
    assert!(
        summary.mean_flow_ok > 5.0,
        "flow ok: {}",
        summary.mean_flow_ok
    );

    // Every window wrote a snapshot and an overlay.
    assert_eq!(summary.snapshot_paths.len(), 6);
    // One superpixel overlay plus one unit-level overlay per window.
    assert_eq!(summary.overlay_paths.len(), 12);
    for p in summary
        .snapshot_paths
        .iter()
        .chain(summary.overlay_paths.iter())
    {
        assert!(Path::new(p).exists(), "missing {p}");
        assert!(std::fs::metadata(p).unwrap().len() > 0);
    }
    assert!(Path::new(&summary.manifest_path).exists());

    // Schema and evidence fields are present.
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&summary.snapshot_paths[5]).unwrap())
            .unwrap();
    assert_eq!(json["schema_version"], "issue1.snapshot.v1");
    assert_eq!(json["input_hash"], summary.input_hash.as_str());
    assert!(json["segmentation"]["energy"]["total"].as_f64().unwrap() > 0.0);
    assert!(
        json["segmentation"]["energy"]["boundary_edges"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(json["regions"].as_array().unwrap().len() > 3);
    assert!(json["tracks"].as_array().unwrap().len() > 3);
    assert!(json["graph"]["d_total"].as_u64().unwrap() >= json["graph"]["d_loc"].as_u64().unwrap());
    assert!(json["residual"]["retained_points"].as_u64().unwrap() > 0);
    assert!(!json["content_hash"].as_str().unwrap().is_empty());

    // The unit-level verdict is present and S1 is not collapsed into one unit.
    let units = &json["units"];
    assert!(units.is_object());
    assert_ne!(units["verdict"], "not_analysed");
    assert_ne!(units["selected"], "H0_single_unit");
    assert!(units["hypotheses"].as_array().unwrap().len() >= 2);

    // Image motion is reported as image-plane only, and no pose exists.
    let ego = &json["ego_motion"];
    assert_eq!(ego["image_plane_only"], true);
    assert_eq!(ego["se3"]["status"], "not_available");
    assert_eq!(ego["se3"]["reason"], "image_plane_model_only");
    assert!(ego["selection_reason"].as_str().unwrap().len() > 10);

    // The ambiguity channel exists and is explicit about resolvability.
    for a in json["ambiguity_sets"].as_array().unwrap() {
        assert!(
            a["missing_observation"]
                .as_str()
                .unwrap()
                .contains("intervention")
                || a["missing_observation"]
                    .as_str()
                    .unwrap()
                    .contains("viewpoint")
        );
    }
    let _ = artifacts;
}

#[test]
fn the_learner_does_not_read_ground_truth() {
    let cfg = cfg();
    let dir = scratch("leak");
    let dataset = dir.join("dataset");
    std::fs::create_dir_all(&dataset).unwrap();
    let manifest = write_s1_dataset(&dataset, &cfg.scenario_s1).unwrap();
    let frames = PathBuf::from(&manifest.frames_dir);
    let packets = load_stream(&frames).unwrap();

    let out_a = dir.join("run_a");
    std::fs::create_dir_all(&out_a).unwrap();
    let (a, _) = run(&packets, &cfg, Path::new("c"), &frames, &out_a).unwrap();

    // Remove the ground-truth store entirely and re-run.
    std::fs::remove_dir_all(&dataset.join("ground_truth")).unwrap();
    assert!(!dataset.join("ground_truth").exists());
    let out_b = dir.join("run_b");
    std::fs::create_dir_all(&out_b).unwrap();
    let (b, _) = run(&packets, &cfg, Path::new("c"), &frames, &out_b).unwrap();

    assert_eq!(a.input_hash, b.input_hash);
    for (pa, pb) in a.snapshot_paths.iter().zip(b.snapshot_paths.iter()) {
        let ja: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(pa).unwrap()).unwrap();
        let jb: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(pb).unwrap()).unwrap();
        assert_eq!(ja["content_hash"], jb["content_hash"]);
    }
    let manifest_json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&a.manifest_path).unwrap()).unwrap();
    let learner_inputs = manifest_json["learner_inputs"].to_string();
    assert!(!learner_inputs.contains("ground_truth"), "{learner_inputs}");
}

#[test]
fn strict_validation_stops_a_broken_stream_before_any_output() {
    let cfg = cfg();
    let dir = scratch("strict");
    let mut packets = issue1::evaluation::scenarios::render_s1(&cfg.scenario_s1).0;
    packets[3].timestamp_ns = packets[1].timestamp_ns;
    let out = dir.join("run");
    std::fs::create_dir_all(&out).unwrap();
    let err = run(&packets, &cfg, Path::new("c"), Path::new("f"), &out);
    assert!(err.is_err());
    assert!(format!("{}", err.err().unwrap()).contains("timestamp_reversal"));
}

/// The reasoning stages must be reachable from the normal pipeline, not only from
/// the check commands. The last snapshot carries the relation hypotheses, the
/// hierarchy report and the common-factor record.
#[test]
fn reasoning_stages_reach_the_normal_pipeline_snapshot() {
    let cfg = issue1::config::Config::load(std::path::Path::new("configs/default.toml")).unwrap();
    let out = std::env::temp_dir().join("issue1_reasoning_wiring");
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    let dataset = out.join("dataset");
    std::fs::create_dir_all(&dataset).unwrap();
    let manifest =
        issue1::evaluation::scenarios::write_s1_dataset(&dataset, &cfg.scenario_s1).unwrap();
    let packets =
        issue1::input::decoder::load_stream(std::path::Path::new(&manifest.frames_dir)).unwrap();
    let run_dir = out.join("run");
    std::fs::create_dir_all(&run_dir).unwrap();
    let (_summary, artifacts) = issue1::pipeline::runner::run(
        &packets,
        &cfg,
        std::path::Path::new("configs/default.toml"),
        std::path::Path::new(&manifest.frames_dir),
        &run_dir,
    )
    .unwrap();
    let last = artifacts.snapshots.last().expect("at least one window");
    assert!(
        !last.relations.is_empty(),
        "the normal pipeline produced no relation hypotheses"
    );
    assert!(
        last.hierarchy.is_some(),
        "the normal pipeline produced no hierarchy report"
    );
    let factor = last
        .factor
        .as_ref()
        .expect("the normal pipeline produced no factor record");
    assert!(factor.rows > 1 && factor.columns > 0);
    assert!((0.0..=1.0).contains(&factor.share_absorbed_by_f));
}
