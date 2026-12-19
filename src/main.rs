//! Command-line entry point.
//!
//! ```text
//! issue1 render-s1      --out <dir>    --config configs/default.toml
//! issue1 validate-input --input <path> --config configs/default.toml
//! issue1 run            --input <path> --config configs/default.toml --output <dir>
//! issue1 benchmark      --config configs/benchmark.toml --output <dir> --seeds 3
//! ```

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use issue1::config::Config;
use issue1::evaluation::metrics::score_s1;
use issue1::evaluation::report::{render_markdown, SeedResult};
use issue1::evaluation::scenarios::{load_gt, write_s1_dataset};
use issue1::input::decoder::load_stream;
use issue1::input::validation::validate_stream;
use issue1::logging::artifacts::{ensure_dir, machine_description, write_json};
use issue1::pipeline::runner::run;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "issue1",
    version,
    about = "Raw-sensory candidate-unit discovery: Gate 1 + Gate 2 core"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Render the deterministic S1 dataset (frames plus separate ground truth).
    RenderS1 {
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "configs/default.toml")]
        config: PathBuf,
    },
    /// Validate a frame stream and print the report.
    ValidateInput {
        #[arg(long)]
        input: PathBuf,
        #[arg(long, default_value = "configs/default.toml")]
        config: PathBuf,
    },
    /// Run the pipeline and write snapshots, overlays and a manifest.
    Run {
        #[arg(long)]
        input: PathBuf,
        #[arg(long, default_value = "configs/default.toml")]
        config: PathBuf,
        #[arg(long)]
        output: PathBuf,
    },
    /// Run S1 and assert the actual outcome: not a single merged unit, with the
    /// competing explanations preserved. Exits non-zero if the check fails.
    ScenarioCheck {
        #[arg(long, default_value = "configs/default.toml")]
        config: PathBuf,
        #[arg(long)]
        output: PathBuf,
    },
    /// Render S2 or S3, run the pipeline, fit and compare every relation
    /// family on held-out frames, and check the scenario's failure mode.
    RelationCheck {
        #[arg(long, default_value = "s2")]
        scenario: String,
        /// Control variant: every body gets its own velocity relative to the
        /// background and the other bodies. Same scene and ground truth.
        #[arg(long, default_value_t = false)]
        differential: bool,
        #[arg(long, default_value = "configs/default.toml")]
        config: PathBuf,
        #[arg(long)]
        output: PathBuf,
    },
    /// Run the factor solver over a scenario's change-energy matrix and write
    /// the result, the diagnostics, and the factor record into the snapshot.
    FactorRun {
        #[arg(long, default_value = "s1")]
        scenario: String,
        /// Skip the identifiability diagnostics (they run several extra solves and
        /// dominate wall time on a full pipeline matrix).
        #[arg(long, default_value_t = false)]
        no_diagnostics: bool,
        #[arg(long, default_value = "configs/default.toml")]
        config: PathBuf,
        #[arg(long)]
        output: PathBuf,
    },
    /// One run across S1-S6: pipeline, relation families, hierarchy, region
    /// merge, grouping baselines and per-stage timings, plus a manifest.
    BenchmarkAll {
        #[arg(long, default_value = "configs/benchmark.toml")]
        config: PathBuf,
        /// Also run the differential-motion control condition for every scenario
        /// and report both side by side.
        #[arg(long, default_value_t = false)]
        both_conditions: bool,
        #[arg(long)]
        output: PathBuf,
    },
    /// Run the factor solver's own synthetic identifiability suite.
    FactorBench {
        #[arg(long)]
        output: PathBuf,
    },
    /// Run S1 over several seeds and write a diagnostic report.
    Benchmark {
        #[arg(long, default_value = "configs/benchmark.toml")]
        config: PathBuf,
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value_t = 3)]
        seeds: u32,
    },
    /// H1 experiment: run one scenario in one flow condition over the development or test
    /// seeds. Isolated from the production commands above.
    H1Run {
        #[arg(long)]
        scenario: String,
        /// Restrict to these seeds instead of the whole split (diagnostic use).
        #[arg(long)]
        seed: Vec<u64>,
        /// `oracle` or `estimated`.
        #[arg(long, default_value = "oracle")]
        flow: String,
        #[arg(long, default_value = "development")]
        split: String,
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
        #[arg(long)]
        output: PathBuf,
        /// Diagnostic override for the mode-merge tolerance, in pixels.
        #[arg(long)]
        merge_tol: Option<f64>,
        /// Stage B: region-growing threshold on normalised boundary strength.
        #[arg(long)]
        stage_b: Option<f64>,
        /// Stage B inverted construction: motion proposes the partition, image edges gate it.
        #[arg(long)]
        stage_b_motion: bool,
        /// Enable the declared spatial neighbour potential in the E-step (R8 (registration record, H1_PROTOCOL.md)).
        #[arg(long)]
        spatial: bool,
        /// Override lambda_spatial for the sensitivity sweep (diagnostic only).
        #[arg(long)]
        lambda_spatial: Option<f64>,
        /// Disable the trajectory-labelled path (diagnostic).
        #[arg(long)]
        no_trajectories: bool,
        /// Enable the trajectory-to-pixel consistency rule (amendment v9).
        #[arg(long)]
        traj_consistency: bool,
    },
    /// H1 diagnostic: is the estimated flow uncertainty calibrated inside a body?
    H1FlowDiagnostic {
        #[arg(long, default_value = "11")]
        seed: u64,
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
        #[arg(long)]
        output: PathBuf,
    },
    /// H1 diagnostic: how far apart are the two motions in the flow field, relative to the
    /// per-point uncertainty?
    H1Separation {
        #[arg(long, default_value = "h1-b1")]
        scenario: String,
        #[arg(long, default_value = "11")]
        seed: u64,
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
    },
    /// H1 diagnostic: renderer honesty and tracker sanity, with no layer code involved.
    H1MotionCheck {
        #[arg(long, default_value = "h1-a")]
        scenario: String,
        #[arg(long, default_value = "11")]
        seed: u64,
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
    },
    /// H1 diagnostic D: observation uncertainty against measured flow error.
    H1Calibration {
        #[arg(long, default_value = "h1-a")]
        scenario: String,
        #[arg(long, default_value = "11")]
        seed: u64,
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
    },
    /// H1 v2 prototype: particles and rigid clusters (Stage C falsification).
    H1V2Clusters {
        #[arg(long, default_value = "h1-a")]
        scenario: String,
        #[arg(long, default_value = "estimated")]
        flow: String,
        #[arg(long, default_value = "11")]
        seed: u64,
        #[arg(long, default_value = "4")]
        max_clusters: usize,
        #[arg(long, default_value = "true", action = clap::ArgAction::Set)]
        rotation: bool,
        #[arg(long, default_value = "all")]
        support: String,
        #[arg(long, default_value = "2")]
        step: usize,
        #[arg(long, default_value = "velocity")]
        init: String,
        /// `auto` profiles the Student-t tail parameter, `gauss` forces the Gaussian limit, a number
        /// fixes nu.
        #[arg(long, default_value = "auto")]
        nu: String,
        /// Apply the registered DK/DL sigma correction as a function of local flow gradient.
        #[arg(long, default_value = "false", action = clap::ArgAction::Set)]
        sigma_corrected: bool,
        /// Registered DF fallback: exclude silhouette particles before fitting. Evaluator-only
        /// diagnostic, since the boundary comes from ground truth.
        #[arg(long, default_value = "false", action = clap::ArgAction::Set)]
        exclude_boundary: bool,
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
    },
    /// H1 v2 DU: cluster-pair motion-difference chi-square under three denominators, before any
    /// Stage D merge rule exists.
    H1V2UnitPairs {
        #[arg(long, default_value = "h1-a")]
        scenario: String,
        #[arg(long, default_value = "11")]
        seed: u64,
        #[arg(long, default_value = "estimated")]
        flow: String,
        #[arg(long, default_value = "2")]
        step: usize,
        /// `all` for the whole field, `body` for ground-truth body pixels only (evaluator-only).
        #[arg(long, default_value = "all")]
        support: String,
        #[arg(long, default_value = "4")]
        max_clusters: usize,
        /// Force the cluster count instead of selecting it by BIC; 0 keeps BIC.
        #[arg(long, default_value = "0")]
        k: usize,
        #[arg(long, default_value = "auto")]
        nu: String,
        #[arg(long, default_value = "false", action = clap::ArgAction::Set)]
        sigma_corrected: bool,
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
    },
    /// H1 v2 DK/DL: is the flow sigma miscalibrated where the flow gradient is large?
    H1V2SigmaCalib {
        #[arg(long, default_value = "h1-a")]
        scenario: String,
        #[arg(long, default_value = "11")]
        seed: u64,
        #[arg(long, default_value = "false", action = clap::ArgAction::Set)]
        corrected: bool,
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
    },
    /// H1 diagnostic CR: does the flow field inside bodies carry looming or rotation at all?
    H1OwlCheck {
        #[arg(long, default_value = "11")]
        seed: u64,
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
    },
    /// H1 diagnostic BO: boundary-to-texture gradient ratio per scenario.
    H1EdgeRatio {
        #[arg(long, default_value = "11")]
        seed: u64,
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
    },
    /// H1 diagnostic AG/AI: observation model and boundary behaviour per condition.
    H1ObsStats {
        #[arg(long, default_value = "h1-a")]
        scenario: String,
        #[arg(long, default_value = "11")]
        seed: u64,
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
    },
    /// H1 rig validation: integer, analytic and bilinear translation pairs.
    H1RigCheck {
        #[arg(long, default_value = "11")]
        seed: u64,
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
    },
    /// H1 diagnostic H: tracker magnitude sweep on synthetic translations.
    H1SynthSweep {
        #[arg(long, default_value = "11")]
        seed: u64,
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
        /// Override the flow estimator's per-level iteration count (diagnostic).
        #[arg(long)]
        iterations: Option<u32>,
    },
    /// H1 experiment: every scenario, both flow conditions, both splits.
    H1Benchmark {
        #[arg(long, default_value = "experiments/h1_motion_layers/config.toml")]
        config: PathBuf,
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value = "development")]
        split: String,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::RenderS1 { out, config } => {
            let cfg = Config::load(&config)?;
            ensure_dir(&out)?;
            let manifest = write_s1_dataset(&out, &cfg.scenario_s1)?;
            println!("{}", serde_json::to_string_pretty(&manifest)?);
        }
        Command::ValidateInput { input, config } => {
            let cfg = Config::load(&config)?;
            let packets =
                load_stream(&input).with_context(|| format!("decoding {}", input.display()))?;
            let report = validate_stream(&packets, &cfg.input);
            println!("{}", serde_json::to_string_pretty(&report)?);
            if !report.ok() {
                std::process::exit(2);
            }
        }
        Command::Run {
            input,
            config,
            output,
        } => {
            let cfg = Config::load(&config)?;
            ensure_dir(&output)?;
            let packets =
                load_stream(&input).with_context(|| format!("decoding {}", input.display()))?;
            let (summary, _artifacts) = run(&packets, &cfg, &config, &input, &output)?;
            println!("{}", serde_json::to_string_pretty(&summary)?);
        }
        Command::RelationCheck {
            scenario,
            differential,
            config,
            output,
        } => {
            let mut cfg = Config::load(&config)?;
            let scenario_id = issue1::evaluation::scenarios::Scenario::parse(&scenario)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "unknown scenario \"{scenario}\"; expected one of s1, s2, s3, s4, s5, s6"
                    )
                })?;
            if differential {
                cfg.scenario_s1.differential_motion = true;
                cfg.scenario_s2.differential_motion = true;
                cfg.scenario_s3.differential_motion = true;
                cfg.scenario_s4.differential_motion = true;
                cfg.scenario_s5.differential_motion = true;
                cfg.scenario_s6.differential_motion = true;
            }
            ensure_dir(&output)?;
            let dataset_dir = output.join("dataset");
            ensure_dir(&dataset_dir)?;
            let manifest = issue1::evaluation::scenarios::write_multi_dataset(
                &dataset_dir,
                scenario_id.id(),
                scenario_id.multi_config(&cfg).ok_or_else(|| {
                    anyhow::anyhow!("scenario {} has no multi-body config", scenario_id.id())
                })?,
            )?;
            let frames_dir = PathBuf::from(&manifest.frames_dir);
            let packets = load_stream(&frames_dir)?;
            let run_dir = output.join("run");
            ensure_dir(&run_dir)?;
            let (_summary, artifacts) = run(&packets, &cfg, &config, &frames_dir, &run_dir)?;
            let report = issue1::relations::analyse(&artifacts.snapshots, &cfg.relations);
            let hierarchy = issue1::hierarchy::analyse(&report.pairs, &cfg.hierarchy);
            // Each scenario has its own check. There is no generic fallback: the
            // dispatch is exhaustive over the Scenario type.
            let mut check = match scenario_id {
                issue1::evaluation::scenarios::Scenario::S2 => {
                    issue1::relations::check_s2(report, &cfg.relations)
                }
                issue1::evaluation::scenarios::Scenario::S3 => {
                    issue1::relations::check_s3(report, &cfg.relations)
                }
                issue1::evaluation::scenarios::Scenario::S4 => {
                    let identity = issue1::evaluation::identity::score_reappearance(
                        &artifacts.frame_views,
                        &load_gt(&dataset_dir)?,
                        manifest.width as usize,
                        manifest.height as usize,
                        2,
                        &artifacts.snapshots,
                    );
                    issue1::relations::check_s4_with_identity(
                        &artifacts.snapshots,
                        report,
                        Some(&identity),
                    )
                }
                issue1::evaluation::scenarios::Scenario::S5 => {
                    issue1::relations::check_s5(report, &cfg.relations)
                }
                issue1::evaluation::scenarios::Scenario::S6 => {
                    let trajectories = issue1::trajectory::build(&artifacts.snapshots);
                    let dcfg = issue1::discovery::DiscoveryConfig::default();
                    let be = artifacts
                        .snapshots
                        .last()
                        .map(issue1::discovery::boundary_evidence)
                        .unwrap_or_default();
                    let discovery = issue1::discovery::discover(&trajectories, &be, &dcfg);
                    let assignment = discovery
                        .selected
                        .map(|i| discovery.hypotheses[i].assignment.clone())
                        .or_else(|| {
                            discovery
                                .hypotheses
                                .iter()
                                .find(|h| h.name == "multi_signal_strict")
                                .map(|h| h.assignment.clone())
                        })
                        .unwrap_or_default();
                    let series = issue1::discovery::entity_series(&trajectories, &assignment);
                    let freport = issue1::factors::absolute::analyse(
                        &series,
                        &issue1::factors::absolute::AbsoluteFactorConfig::default(),
                    );
                    issue1::relations::check_s6_with_factor(report, &hierarchy, Some(&freport))
                }
                issue1::evaluation::scenarios::Scenario::S1 => {
                    return Err(anyhow::anyhow!(
                        "scenario s1 is checked by `scenario-check`, not by relation-check"
                    ));
                }
            };
            check.scenario = scenario_id.id().to_uppercase();
            let hpath = output.join("hierarchy.json");
            issue1::logging::artifacts::write_json(&hpath, &hierarchy)?;
            println!(
                "hierarchy: best L={:.3} (code {:.3} + data {:.3}), merges {:?}, {} alternatives within margin, search {} iters / {} moves, approximate",
                hierarchy.best_score.total,
                hierarchy.best_score.code.total(),
                hierarchy.best_score.data_loss,
                hierarchy.best.merges,
                hierarchy.ambiguity_sets.first().map(|a| a.hypotheses.len()).unwrap_or(0),
                hierarchy.search.iterations,
                hierarchy.search.moves_evaluated
            );
            // Evaluator-side metrics: ground truth is read here only, after the
            // learner has already written its predictions.
            let gt = load_gt(&dataset_dir)?;
            let labels = issue1::evaluation::grouping::track_labels(
                &artifacts.frame_views,
                &gt,
                manifest.width as usize,
                manifest.height as usize,
            );
            // Region merging across proposal boundaries, driven by the relation
            // and hierarchy evidence (V2 5.2). Adjacency comes from the last
            // window's segmentation; merges are decided by the MDL search.
            let track_series = issue1::relations::build_track_series(&artifacts.snapshots);
            let mut region_to_track: std::collections::HashMap<u32, u64> =
                std::collections::HashMap::new();
            if let Some(w) = artifacts.snapshots.last() {
                for t in &w.tracks {
                    if let Some(rid) = t.region_id {
                        region_to_track.insert(rid, t.track_id);
                    }
                }
            }
            let mut adj_pairs: Vec<(u64, u64)> = Vec::new();
            if let Some(v) = artifacts.frame_views.last() {
                let adj = issue1::regions::adjacency::build(&v.segmentation);
                for rid in 0..v.segmentation.region_count as u32 {
                    for (other, _w) in adj.neighbours(rid) {
                        if rid < other {
                            if let (Some(a), Some(b)) =
                                (region_to_track.get(&rid), region_to_track.get(&other))
                            {
                                adj_pairs.push((*a, *b));
                            }
                        }
                    }
                }
            }
            let mut colours: std::collections::HashMap<u64, [f32; 3]> =
                std::collections::HashMap::new();
            if let Some(w) = artifacts.snapshots.last() {
                for t in &w.tracks {
                    if let (Some(rid), _) = (t.region_id, ()) {
                        if let Some(r) = w.regions.iter().find(|r| r.region_id == rid) {
                            colours.insert(t.track_id, r.mean_rgb);
                        }
                    }
                }
            }
            let mut boundary: std::collections::HashMap<(u64, u64), (f32, f32)> =
                std::collections::HashMap::new();
            if let Some(w) = artifacts.snapshots.last() {
                for b in &w.boundary_residuals {
                    let (ta, tb) = (
                        region_to_track.get(&b.a).copied(),
                        region_to_track.get(&b.b).copied(),
                    );
                    if let (Some(ta), Some(tb)) = (ta, tb) {
                        let key = if ta < tb { (ta, tb) } else { (tb, ta) };
                        let across = if ta < tb {
                            b.across_normal
                        } else {
                            -b.across_normal
                        };
                        boundary.insert(key, (across, b.uncertainty_px));
                    }
                }
            }
            let merged = issue1::units::merge::merge_by_relations(
                &track_series,
                &adj_pairs,
                &colours,
                &boundary,
                &cfg.relations,
                &cfg.hierarchy,
            );
            println!(
                "region merge: {} adjacency pairs, {} compared, {} coupling, {} merges -> {} units",
                merged.stats.adjacency_pairs,
                merged.stats.compared_pairs,
                merged.stats.coupling_pairs,
                merged.stats.merges_taken,
                merged.stats.groups
            );
            // Diagnostic: for pairs whose two tracks carry the same ground-truth
            // object label, print what the merge objective sees. This is
            // evaluator-side only, printed after the learner has written its
            // predictions.
            let label_of = |t: u64| {
                labels
                    .iter()
                    .find(|(id, _)| *id == t)
                    .map(|(_, l)| *l)
                    .unwrap_or(0)
            };
            let mut diag: Vec<serde_json::Value> = Vec::new();
            for p in merged.pairs.iter() {
                let (la, lb) = (label_of(p.a as u64), label_of(p.b as u64));
                if la == 0 || la != lb {
                    continue;
                }
                let indep = p
                    .ranked
                    .iter()
                    .find(|s| s.kind == issue1::relations::RelationKind::IndependentDynamics)
                    .map(|s| s.score)
                    .unwrap_or(f64::NAN);
                let best_coupling = p
                    .ranked
                    .iter()
                    .filter(|s| issue1::units::merge::is_coupling_kind(s.kind))
                    .min_by(|x, y| {
                        x.score
                            .partial_cmp(&y.score)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                if let Some(bc) = best_coupling {
                    let (delta, gain, penalty) =
                        issue1::hierarchy::merge_delta(&cfg.hierarchy, bc.kind, bc.score, indep);
                    diag.push(serde_json::json!({
                        "a": p.a,
                        "b": p.b,
                        "gt_object": la,
                        "independent_loss": indep,
                        "coupling_family": format!("{:?}", bc.kind),
                        "coupling_loss": bc.score,
                        "data_gain": gain,
                        "code_penalty": penalty,
                        "delta": delta,
                        "merged": merged.hypothesis.merges.iter().any(|m| {
                            (m.a == p.a && m.b == p.b) || (m.a == p.b && m.b == p.a)
                        }),
                    }));
                }
                if diag.len() >= 12 {
                    break;
                }
            }
            if !diag.is_empty() {
                println!("same-object merge diagnostic ({} pairs shown):", diag.len());
                for d in &diag {
                    println!(
                        "  a={} b={} gt={} indep={:.3} coupling={}({:.3}) gain={:.3} penalty={:.3} delta={:.3} merged={}",
                        d["a"], d["b"], d["gt_object"],
                        d["independent_loss"].as_f64().unwrap_or(f64::NAN),
                        d["coupling_family"].as_str().unwrap_or(""),
                        d["coupling_loss"].as_f64().unwrap_or(f64::NAN),
                        d["data_gain"].as_f64().unwrap_or(f64::NAN),
                        d["code_penalty"].as_f64().unwrap_or(f64::NAN),
                        d["delta"].as_f64().unwrap_or(f64::NAN),
                        d["merged"]
                    );
                }
            }
            let dpath = output.join("merge_diagnostic.json");
            issue1::logging::artifacts::write_json(&dpath, &diag)?;
            let mpath = output.join("region_merge.json");
            issue1::logging::artifacts::write_json(&mpath, &merged)?;
            let mut scores = issue1::evaluation::grouping::baselines(&check.report.groups, &labels);
            let mut merged_score = issue1::evaluation::grouping::score_partition(
                "region_merge_with_relations",
                &labels,
                &|t| {
                    merged
                        .assignment
                        .iter()
                        .find(|(id, _)| *id == t)
                        .map(|(_, g)| *g)
                },
            );
            merged_score.groups = merged.stats.groups;
            scores.push(merged_score);
            // Discovery hypotheses, scored on the same pairs as every baseline.
            let trajectories = issue1::trajectory::build(&artifacts.snapshots);
            let dcfg = issue1::discovery::DiscoveryConfig::default();
            let boundary_evidence =
                issue1::discovery::boundary_evidence_aggregated(&artifacts.snapshots);
            let discovery = issue1::discovery::discover(&trajectories, &boundary_evidence, &dcfg);
            for h in &discovery.hypotheses {
                let mut sc = issue1::evaluation::grouping::score_partition(
                    &format!("discovery_{}", h.name),
                    &labels,
                    &|t| {
                        h.assignment
                            .iter()
                            .find(|(id, _)| *id == t)
                            .map(|(_, g)| *g)
                    },
                );
                sc.groups = h.groups;
                scores.push(sc);
            }
            if let Some(sel) = discovery.selected {
                let h = &discovery.hypotheses[sel];
                let mut sc = issue1::evaluation::grouping::score_partition(
                    "discovery_selected",
                    &labels,
                    &|t| {
                        h.assignment
                            .iter()
                            .find(|(id, _)| *id == t)
                            .map(|(_, g)| *g)
                    },
                );
                sc.groups = h.groups;
                scores.push(sc);
            }
            let dpath2 = output.join("discovery.json");
            issue1::logging::artifacts::write_json(&dpath2, &discovery)?;
            let gpath = output.join("grouping_metrics.json");
            issue1::logging::artifacts::write_json(&gpath, &scores)?;
            for sc in &scores {
                println!(
                    "grouping {}: P={:.3} R={:.3} F1={:.3} false_merge={:.3} false_split={:.3} ({} track pairs)",
                    sc.method, sc.pair_precision, sc.pair_recall, sc.pair_f1,
                    sc.false_merge_rate, sc.false_split_rate, sc.tracks_scored
                );
            }
            let path = output.join("relation_check.json");
            issue1::logging::artifacts::write_json(&path, &check)?;
            println!("{}", serde_json::to_string_pretty(&check)?);
            println!("check report: {}", path.display());
            if check.passed {
                println!("{} RELATION CHECK PASSED", check.scenario);
            } else {
                println!("{} RELATION CHECK FAILED", check.scenario);
                std::process::exit(2);
            }
        }
        Command::BenchmarkAll {
            both_conditions,
            config,
            output,
        } => {
            let cfg = Config::load(&config)?;
            ensure_dir(&output)?;
            let mut rows: Vec<serde_json::Value> = Vec::new();
            let mut all_passed = true;
            let conditions: Vec<(&str, bool)> = if both_conditions {
                vec![("shared", false), ("differential", true)]
            } else {
                vec![("shared", false)]
            };
            for (condition, differential) in conditions {
                let mut cfg = cfg.clone();
                for m in [
                    &mut cfg.scenario_s2,
                    &mut cfg.scenario_s3,
                    &mut cfg.scenario_s4,
                    &mut cfg.scenario_s5,
                    &mut cfg.scenario_s6,
                ] {
                    m.differential_motion = differential;
                }
                // S1 has its own config type. It was missing from this list, so its
                // differential run rendered exactly the same frames as its shared run.
                cfg.scenario_s1.differential_motion = differential;
                // Every scenario in the closed set, each with its own config, renderer
                // and check. S4 is included; nothing falls through to another scenario.
                for scenario_id in issue1::evaluation::scenarios::Scenario::all() {
                    let scenario = scenario_id.id();
                    let dir = output.join(format!("{scenario}_{condition}"));
                    ensure_dir(&dir)?;
                    let dataset_dir = dir.join("dataset");
                    ensure_dir(&dataset_dir)?;
                    let manifest = if scenario_id == issue1::evaluation::scenarios::Scenario::S1 {
                        write_s1_dataset(&dataset_dir, &cfg.scenario_s1)?
                    } else {
                        issue1::evaluation::scenarios::write_multi_dataset(
                            &dataset_dir,
                            scenario,
                            scenario_id
                                .multi_config(&cfg)
                                .expect("non-S1 scenario has a multi-body config"),
                        )?
                    };
                    let frames_dir = PathBuf::from(&manifest.frames_dir);
                    let packets = load_stream(&frames_dir)?;
                    let run_dir = dir.join("run");
                    ensure_dir(&run_dir)?;
                    let (summary, artifacts) = run(&packets, &cfg, &config, &frames_dir, &run_dir)?;
                    let gt = load_gt(&dataset_dir)?;
                    let labels = issue1::evaluation::grouping::track_labels(
                        &artifacts.frame_views,
                        &gt,
                        manifest.width as usize,
                        manifest.height as usize,
                    );
                    let track_series = issue1::relations::build_track_series(&artifacts.snapshots);
                    let report = issue1::relations::analyse(&artifacts.snapshots, &cfg.relations);
                    let hierarchy = issue1::hierarchy::analyse(&report.pairs, &cfg.hierarchy);
                    let mut scores =
                        issue1::evaluation::grouping::baselines(&report.groups, &labels);
                    // Competing discovery hypotheses, scored on exactly the same
                    // track pairs as every baseline above.
                    let trajectories = issue1::trajectory::build(&artifacts.snapshots);
                    let dcfg = issue1::discovery::DiscoveryConfig::default();
                    let boundary_evidence =
                        issue1::discovery::boundary_evidence_aggregated(&artifacts.snapshots);
                    let discovery =
                        issue1::discovery::discover(&trajectories, &boundary_evidence, &dcfg);
                    for h in &discovery.hypotheses {
                        let mut sc = issue1::evaluation::grouping::score_partition(
                            &format!("discovery_{}", h.name),
                            &labels,
                            &|t| {
                                h.assignment
                                    .iter()
                                    .find(|(id, _)| *id == t)
                                    .map(|(_, g)| *g)
                            },
                        );
                        sc.groups = h.groups;
                        scores.push(sc);
                    }
                    {
                        // Discriminative control: the same absolute model, on every
                        // scenario. A model that reports "supported" everywhere is not
                        // measuring a shared cause, it is measuring shared translation.
                        let assignment = discovery
                            .selected
                            .map(|i| discovery.hypotheses[i].assignment.clone())
                            .or_else(|| {
                                discovery
                                    .hypotheses
                                    .iter()
                                    .find(|h| h.name == "multi_signal_strict")
                                    .map(|h| h.assignment.clone())
                            })
                            .unwrap_or_default();
                        let series = issue1::discovery::entity_series(&trajectories, &assignment);
                        let f = issue1::factors::absolute::analyse(
                            &series,
                            &issue1::factors::absolute::AbsoluteFactorConfig::default(),
                        );
                        println!(
                            "absolute factor: entities={} supported={} improvement={:.4} held_out={:.4} gain_spread={:.3} delay_spread={} verdict={:?}",
                            series.len(),
                            f.support_entities,
                            f.improvement,
                            f.held_out_improvement,
                            f.gain_spread,
                            f.delay_spread,
                            f.verdict
                        );
                    }
                    println!(
                        "discovery: {} trajectories, {} pairs, selected={:?}, margin={:.4}, hypotheses=[{}]",
                        discovery.trajectories_considered,
                        discovery.pairs.len(),
                        discovery.selected,
                        discovery.ambiguity_margin,
                        discovery
                            .hypotheses
                            .iter()
                            .map(|h| format!("{}:g{}:o{:.4}", h.name, h.groups, h.objective))
                            .collect::<Vec<_>>()
                            .join(" ")
                    );
                    if let Some(sel) = discovery.selected {
                        let h = &discovery.hypotheses[sel];
                        let mut sc = issue1::evaluation::grouping::score_partition(
                            "discovery_selected",
                            &labels,
                            &|t| {
                                h.assignment
                                    .iter()
                                    .find(|(id, _)| *id == t)
                                    .map(|(_, g)| *g)
                            },
                        );
                        sc.groups = h.groups;
                        scores.push(sc);
                    }
                    let identity = issue1::evaluation::identity::score_identity(
                        &artifacts.frame_views,
                        &gt,
                        manifest.width as usize,
                        manifest.height as usize,
                    );
                    let mut frame_ms: Vec<f64> = artifacts
                        .snapshots
                        .iter()
                        .map(|w| w.timings_ms.total_ms)
                        .collect();
                    frame_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    let pct = |p: f64| -> f64 {
                        if frame_ms.is_empty() {
                            0.0
                        } else {
                            frame_ms[((frame_ms.len() as f64 - 1.0) * p).round() as usize]
                        }
                    };
                    let check = match scenario_id {
                        issue1::evaluation::scenarios::Scenario::S1 => {
                            let units = artifacts.snapshots.last().and_then(|w| w.units.clone());
                            let verdict = units
                                .as_ref()
                                .map(|u| format!("{:?}", u.verdict))
                                .unwrap_or_else(|| "not_analysed".to_string());
                            let passed = units
                                .as_ref()
                                .map(|u| u.verdict != issue1::units::Verdict::NotAnalysed)
                                .unwrap_or(false);
                            serde_json::json!({"check": "unit_analysis", "verdict": verdict, "passed": passed})
                        }
                        issue1::evaluation::scenarios::Scenario::S2 => {
                            let c = issue1::relations::check_s2(report.clone(), &cfg.relations);
                            all_passed &= c.passed;
                            serde_json::json!({"check": "check_s2", "verdict": c.conclusion, "passed": c.passed, "failures": c.failures})
                        }
                        issue1::evaluation::scenarios::Scenario::S3 => {
                            let c = issue1::relations::check_s3(report.clone(), &cfg.relations);
                            all_passed &= c.passed;
                            serde_json::json!({"check": "check_s3", "verdict": c.conclusion, "passed": c.passed, "failures": c.failures})
                        }
                        issue1::evaluation::scenarios::Scenario::S4 => {
                            let reappearance = issue1::evaluation::identity::score_reappearance(
                                &artifacts.frame_views,
                                &gt,
                                manifest.width as usize,
                                manifest.height as usize,
                                2,
                                &artifacts.snapshots,
                            );
                            let c = issue1::relations::check_s4_with_identity(
                                &artifacts.snapshots,
                                report.clone(),
                                Some(&reappearance),
                            );
                            all_passed &= c.passed;
                            serde_json::json!({"check": "check_s4", "verdict": c.conclusion, "passed": c.passed, "failures": c.failures, "reappearance": reappearance})
                        }
                        issue1::evaluation::scenarios::Scenario::S5 => {
                            let c = issue1::relations::check_s5(report.clone(), &cfg.relations);
                            all_passed &= c.passed;
                            serde_json::json!({"check": "check_s5", "verdict": c.conclusion, "passed": c.passed, "failures": c.failures})
                        }
                        issue1::evaluation::scenarios::Scenario::S6 => {
                            let trajectories = issue1::trajectory::build(&artifacts.snapshots);
                            let dcfg = issue1::discovery::DiscoveryConfig::default();
                            let be = artifacts
                                .snapshots
                                .last()
                                .map(issue1::discovery::boundary_evidence)
                                .unwrap_or_default();
                            let discovery = issue1::discovery::discover(&trajectories, &be, &dcfg);
                            let assignment = discovery
                                .selected
                                .map(|i| discovery.hypotheses[i].assignment.clone())
                                .or_else(|| {
                                    discovery
                                        .hypotheses
                                        .iter()
                                        .find(|h| h.name == "multi_signal_strict")
                                        .map(|h| h.assignment.clone())
                                })
                                .unwrap_or_default();
                            let series =
                                issue1::discovery::entity_series(&trajectories, &assignment);
                            let freport = issue1::factors::absolute::analyse(
                                &series,
                                &issue1::factors::absolute::AbsoluteFactorConfig::default(),
                            );
                            let c = issue1::relations::check_s6_with_factor(
                                report.clone(),
                                &hierarchy,
                                Some(&freport),
                            );
                            all_passed &= c.passed;
                            serde_json::json!({"check": "check_s6", "verdict": c.conclusion, "passed": c.passed, "failures": c.failures})
                        }
                    };
                    let timings = artifacts
                        .snapshots
                        .last()
                        .map(|w| serde_json::to_value(&w.timings_ms).unwrap_or_default())
                        .unwrap_or_default();
                    rows.push(serde_json::json!({
                        "scenario": scenario.to_uppercase(),
                        "condition": condition,
                        "frames": summary.frames,
                        "windows": summary.windows,
                        "total_ms": summary.total_ms,
                        "peak_rss_mb": summary.peak_rss_kb.map(|k| k as f64 / 1024.0),
                        "input_hash": summary.input_hash,
                        "config_hash": summary.config_hash,
                        "track_series": track_series.len(),
                        "relation_pairs": report.pairs.len(),
                        "hierarchy_total": hierarchy.best_score.total,
                        "hierarchy_merges": hierarchy.best.merges.len(),
                        "ambiguity_sets": hierarchy.ambiguity_sets.len(),
                        "grouping": scores,
                        "identity": identity,
                        "frame_ms_p50": pct(0.50),
                        "frame_ms_p95": pct(0.95),
                        "check": check,
                        "timings_ms": timings,
                    }));
                }
            }
            let manifest = serde_json::json!({
                "schema": "issue1.benchmark.v1",
                "config_hash": cfg.hash(),
                "crate_version": env!("CARGO_PKG_VERSION"),
                "scenarios": rows,
                "all_relation_checks_passed": all_passed,
                "note": "one run per scenario with the frozen config; no threshold was adjusted between scenarios",
            });
            let path = output.join("benchmark.json");
            issue1::logging::artifacts::write_json(&path, &manifest)?;
            println!("{}", serde_json::to_string_pretty(&manifest)?);
            println!("benchmark: {}", path.display());
        }
        Command::FactorBench { output } => {
            ensure_dir(&output)?;
            let fcfg = issue1::factors::FactorConfig::default();
            let report = issue1::factors::run_suite(&fcfg);
            let path = output.join("factor_suite.json");
            issue1::logging::artifacts::write_json(&path, &report)?;
            let unresolved = report
                .cases
                .iter()
                .filter(|c| c.verdict.to_lowercase().contains("unresolved"))
                .count();
            println!(
                "factor suite: {} cases, {} unresolved",
                report.cases.len(),
                unresolved
            );
            println!("report: {}", path.display());
        }
        Command::FactorRun {
            scenario,
            no_diagnostics,
            config,
            output,
        } => {
            let cfg = Config::load(&config)?;
            ensure_dir(&output)?;
            let dataset_dir = output.join("dataset");
            ensure_dir(&dataset_dir)?;
            let manifest = if scenario.eq_ignore_ascii_case("s1") {
                write_s1_dataset(&dataset_dir, &cfg.scenario_s1)?
            } else {
                let multi = if scenario.eq_ignore_ascii_case("s3") {
                    &cfg.scenario_s3
                } else {
                    &cfg.scenario_s2
                };
                issue1::evaluation::scenarios::write_multi_dataset(&dataset_dir, &scenario, multi)?
            };
            let frames_dir = PathBuf::from(&manifest.frames_dir);
            let packets = load_stream(&frames_dir)?;
            let run_dir = output.join("run");
            ensure_dir(&run_dir)?;
            let (_summary, artifacts) = run(&packets, &cfg, &config, &frames_dir, &run_dir)?;
            let windows = &artifacts.snapshots;
            // Rows are tracks, columns are windows; the entry is the normalised
            // change energy of that track in that window, with weight 0 where the
            // track had no change record. No interpolation and no smoothing.
            let mut track_ids: Vec<u64> = Vec::new();
            for w in windows {
                for t in &w.tracks {
                    if !track_ids.contains(&t.track_id) {
                        track_ids.push(t.track_id);
                    }
                }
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
            let input = issue1::factors::FactorInput::from_dense(
                e,
                wt,
                track_ids.clone(),
                region_ids,
                windows.iter().map(|w| w.window_index).collect(),
            )?;
            let groups = issue1::factors::SpatialGroups::singleton(input.rows());
            let fcfg = issue1::factors::FactorConfig::default();
            let result = issue1::factors::solve_common_factors_pdhg(&input, &groups, &fcfg);
            let diagnostics = if no_diagnostics {
                None
            } else {
                Some(issue1::factors::diagnose_factor_identifiability(
                    &input, &result, &fcfg,
                ))
            };
            let energy_f: f64 = result.f.iter().map(|v| v * v).sum();
            let energy_l: f64 = result.l.iter().map(|v| v * v).sum();
            let energy_total = (energy_f + energy_l).max(1e-12);
            let (d_status, d_reasons, d_rank, d_kappa, d_incoh, d_sens) = match &diagnostics {
                Some(d) => (
                    format!("{:?}", d.factor_status),
                    d.status_reasons
                        .iter()
                        .map(|r| format!("{:?}", r))
                        .collect(),
                    d.effective_rank as f64,
                    d.kappa,
                    d.support_incoherence,
                    d.parameter_sensitivity,
                ),
                None => (
                    format!("{:?}", result.factor_status),
                    result
                        .status_reasons
                        .iter()
                        .map(|r| format!("{:?}", r))
                        .collect(),
                    0.0,
                    f64::NAN,
                    f64::NAN,
                    f64::NAN,
                ),
            };
            let record = issue1::pipeline::snapshot::FactorRecord {
                factor_status: d_status,
                status_reasons: d_reasons,
                solver_status: format!("{:?}", result.solver_status),
                rows: input.rows(),
                columns: input.cols(),
                iterations: result.iterations,
                objective: result.objective,
                share_absorbed_by_f: energy_f / energy_total,
                share_absorbed_by_l: energy_l / energy_total,
                effective_rank_l: d_rank,
                kappa: d_kappa,
                support_incoherence: d_incoh,
                parameter_sensitivity: d_sens,
                interpretation: "the shared/local split is a decomposition, not an object; when the status is unresolved the snapshot keeps both explanations rather than asserting one".to_string(),
            };
            // Attach the record to the last snapshot so the per-window output
            // carries the factor fields V2 section 4 asks for.
            if let Some(last) = artifacts.snapshots.last() {
                let path = run_dir
                    .join("snapshots")
                    .join(format!("window_{:04}.json", last.window_index));
                let mut updated = last.clone();
                updated.factor = Some(record.clone());
                updated.content_hash = updated.content_hash_value();
                issue1::logging::artifacts::write_json(&path, &updated)?;
            }
            let payload = serde_json::json!({
                "scenario": scenario.to_uppercase(),
                "input": input,
                "result": result,
                "diagnostics": diagnostics,
                "record": record,
            });
            let path = output.join("factor.json");
            issue1::logging::artifacts::write_json(&path, &payload)?;
            println!(
                "factor {}: status {}, {}x{} matrix, share_F={:.3} share_L={:.3}, {} iters, objective {:.6}",
                scenario.to_uppercase(),
                payload["record"]["factor_status"],
                rows,
                cols,
                energy_f / energy_total,
                energy_l / energy_total,
                result.iterations,
                result.objective
            );
            println!("factor report: {}", path.display());
        }
        Command::ScenarioCheck { config, output } => {
            let cfg = Config::load(&config)?;
            ensure_dir(&output)?;
            let dataset_dir = output.join("dataset");
            ensure_dir(&dataset_dir)?;
            let manifest = write_s1_dataset(&dataset_dir, &cfg.scenario_s1)?;
            let frames_dir = PathBuf::from(&manifest.frames_dir);
            let packets = load_stream(&frames_dir)?;
            let run_dir = output.join("run");
            ensure_dir(&run_dir)?;
            let (_summary, artifacts) = run(&packets, &cfg, &config, &frames_dir, &run_dir)?;
            let last = artifacts
                .snapshots
                .last()
                .expect("at least one window must be produced");
            let analysis = last
                .units
                .as_ref()
                .expect("the unit analysis must be present in the snapshot");

            let mut failures: Vec<String> = Vec::new();
            let single_unit_selected = analysis.selected.as_deref() == Some("H0_single_unit");
            if single_unit_selected {
                failures.push(
                    "FAIL: the pipeline selected H0_single_unit, i.e. it merged the two bodies and the platform into one rigid unit from shared motion alone"
                        .to_string(),
                );
            }
            if analysis.verdict == issue1::units::Verdict::NotAnalysed {
                failures.push(format!(
                    "FAIL: no unit analysis was possible: {}",
                    analysis.conclusion
                ));
            }
            if !analysis.hypotheses.iter().any(|h| h.id == "H0_single_unit") {
                failures
                    .push("FAIL: the single-unit alternative was not even considered".to_string());
            }
            if !analysis.hypotheses.iter().any(|h| h.units.len() >= 2) {
                failures.push("FAIL: no multi-unit alternative was proposed".to_string());
            }
            if analysis.verdict == issue1::units::Verdict::Unresolved
                && analysis.ambiguity_sets.is_empty()
            {
                failures.push("FAIL: unresolved without an ambiguity set".to_string());
            }
            for set in &analysis.ambiguity_sets {
                if !set.missing_observation.contains("intervention") {
                    failures.push(format!(
                        "FAIL: ambiguity set {} does not say which intervention would separate the hypotheses",
                        set.id
                    ));
                }
            }
            let report = serde_json::json!({
                "check": "s1_unit_verdict",
                "schema_version": cfg.output.schema_version,
                "verdict": analysis.verdict,
                "conclusion": analysis.conclusion,
                "selected": analysis.selected,
                "best_by_score": analysis.best_by_score,
                "cohorts_found": analysis.cohorts_found,
                "focal_cohort_tracks": analysis.focal_cohort_tracks.len(),
                "focal_cohort_area_px": analysis.focal_cohort_area_px,
                "hypotheses": analysis.hypotheses.iter().map(|h| serde_json::json!({
                    "id": h.id,
                    "description": h.description,
                    "units": h.units.len(),
                    "parameter_count": h.parameter_count,
                    "observations": h.observations,
                    "residual_sum_squares": h.residual_sum_squares,
                    "description_length": h.description_length,
                    "evidence_sufficient": h.evidence_sufficient,
                    "evidence_note": h.evidence_note,
                    "status": h.status,
                    "status_reason": h.status_reason,
                    "unit_ids": h.units.iter().map(|u| u.id.clone()).collect::<Vec<_>>(),
                    "relation_kinds": h.relations.iter().map(|r| format!("{:?}", r.kind)).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
                "ambiguity_sets": analysis.ambiguity_sets,
                "missing_to_resolve": analysis.missing_to_resolve,
                "notes": analysis.notes,
                "passed": failures.is_empty(),
                "failures": failures,
                "snapshot": last,
            });
            let report_path = output.join("s1_check.json");
            write_json(&report_path, &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            println!("\ncheck report: {}", report_path.display());
            if !report["passed"].as_bool().unwrap_or(false) {
                eprintln!("\nS1 CHECK FAILED");
                for f in report["failures"].as_array().unwrap() {
                    eprintln!("  {}", f.as_str().unwrap_or(""));
                }
                std::process::exit(1);
            }
            println!("S1 CHECK PASSED");
        }
        Command::H1Run {
            scenario,
            seed,
            flow,
            split,
            config,
            output,
            merge_tol,
            stage_b,
            stage_b_motion,
            spatial,
            lambda_spatial,
            no_trajectories,
            traj_consistency,
        } => {
            let mut cfg = issue1::experiments::h1::load_config(&config)?;
            if let Some(t) = merge_tol {
                cfg.mode_merge_tolerance_px = t;
            }
            cfg.stage_b_threshold = stage_b;
            cfg.stage_b_motion = stage_b_motion;
            cfg.use_spatial = spatial;
            if let Some(l) = lambda_spatial {
                cfg.lambda_spatial = l;
            }
            if no_trajectories {
                cfg.use_trajectories = false;
            }
            cfg.trajectory_consistency = traj_consistency;
            let sc = issue1::experiments::h1::scenarios::Scenario::parse(&scenario)
                .ok_or_else(|| anyhow::anyhow!("unknown H1 scenario {scenario}"))?;
            let seeds = if !seed.is_empty() {
                seed.clone()
            } else if split == "test" {
                cfg.test_seeds.clone()
            } else {
                cfg.development_seeds.clone()
            };
            ensure_dir(&output)?;
            let mut rows = Vec::new();
            for seed in seeds {
                let row = issue1::experiments::h1::run_one(sc, &flow, seed, &cfg, &output)?;
                rows.push(row);
            }
            let path = output.join(format!("h1_{}_{}.json", sc.id(), flow));
            write_json(&path, &rows)?;
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        Command::H1FlowDiagnostic {
            seed,
            config,
            output,
        } => {
            let cfg = issue1::experiments::h1::load_config(&config)?;
            ensure_dir(&output)?;
            let diag = issue1::experiments::h1::flow_diagnostic::run(seed, &cfg);
            let path = output.join("h1_flow_diagnostic.json");
            write_json(&path, &diag)?;
            println!("{}", serde_json::to_string_pretty(&diag)?);
        }
        Command::H1Separation {
            scenario,
            seed,
            config,
        } => {
            let cfg = issue1::experiments::h1::load_config(&config)?;
            let sc = issue1::experiments::h1::scenarios::Scenario::parse(&scenario)
                .ok_or_else(|| anyhow::anyhow!("unknown H1 scenario {scenario}"))?;
            let rep = issue1::experiments::h1::flow_diagnostic::separation(sc, seed, &cfg);
            println!("{}", serde_json::to_string_pretty(&rep)?);
        }
        Command::H1MotionCheck {
            scenario,
            seed,
            config,
        } => {
            let cfg = issue1::experiments::h1::load_config(&config)?;
            let sc = issue1::experiments::h1::scenarios::Scenario::parse(&scenario)
                .ok_or_else(|| anyhow::anyhow!("unknown H1 scenario {scenario}"))?;
            let rep = issue1::experiments::h1::flow_diagnostic::motion_check(sc, seed, &cfg);
            println!("{}", serde_json::to_string_pretty(&rep)?);
        }
        Command::H1Calibration {
            scenario,
            seed,
            config,
        } => {
            let cfg = issue1::experiments::h1::load_config(&config)?;
            let sc = issue1::experiments::h1::scenarios::Scenario::parse(&scenario)
                .ok_or_else(|| anyhow::anyhow!("unknown H1 scenario {scenario}"))?;
            let rep =
                issue1::experiments::h1::flow_diagnostic::uncertainty_calibration(sc, seed, &cfg);
            println!("{}", serde_json::to_string_pretty(&rep)?);
        }
        Command::H1V2Clusters {
            scenario,
            flow,
            seed,
            max_clusters,
            rotation,
            support,
            step,
            init,
            nu,
            sigma_corrected,
            exclude_boundary,
            config,
        } => {
            use issue1::experiments::h1::v2;
            let cfg = issue1::experiments::h1::load_config(&config)?;
            let sc = issue1::experiments::h1::scenarios::Scenario::parse(&scenario)
                .ok_or_else(|| anyhow::anyhow!("unknown H1 scenario {scenario}"))?;
            let scene = issue1::experiments::h1::scenarios::render(sc, seed, &cfg);
            let last = scene.frames.len().saturating_sub(2);
            let f = if flow == "oracle" {
                scene.truth[last].true_flow.clone()
            } else {
                issue1::experiments::h1::flow_observations::estimate_flow(
                    &scene.frames[last],
                    &scene.frames[last + 1],
                    &cfg,
                )
            };
            let mut particles = v2::particles_from_flow_with(&f, &cfg, step, sigma_corrected);
            if support == "body" {
                let oid = &scene.truth[last].object_id;
                particles.retain(|p| {
                    let (px, py) = (p.x as usize, p.y as usize);
                    px < cfg.width && oid.get(py * cfg.width + px).copied().unwrap_or(0) != 0
                });
            }
            if exclude_boundary {
                let oid = &scene.truth[last].object_id;
                particles.retain(|p| {
                    !v2::is_boundary(oid, cfg.width, cfg.height, p.x as usize, p.y as usize)
                });
            }
            let chi2 = cfg.boundary_chi2;
            let s_floor = cfg.sigma0_px.max(0.5);
            println!(
                "scenario={} flow={} seed={} support={} rotation={} init={} step={} sigma_corrected={} n={} chi2={}",
                sc.id(),
                flow,
                seed,
                support,
                rotation,
                init,
                step,
                sigma_corrected,
                particles.len(),
                chi2
            );
            let run = |k: usize, nu: f64| {
                v2::fit_clusters(&particles, k, 40, rotation, chi2, s_floor, &init, nu)
            };
            // Tail parameter: profiled jointly with the cluster count. For each k the Student-t
            // tail is estimated by maximising the normalised likelihood; BIC then selects k. The
            // per-k estimate is reported, so a tail that drifts with k is visible.
            let (reports, nu_by_k) = if nu == "auto" {
                let mut reps = Vec::new();
                let mut nus = Vec::new();
                for k in 1..=max_clusters {
                    let prof = v2::profile_nu(&particles, k, 40, rotation, chi2, s_floor, &init);
                    let bestp = prof
                        .iter()
                        .max_by(|x, y| {
                            x.loglik
                                .partial_cmp(&y.loglik)
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .cloned()
                        .unwrap();
                    let fit = run(k, bestp.nu);
                    nus.push(bestp.nu);
                    println!(
                        "profile k={} nu_hat={} loglik={:.2} bic={:.1}",
                        k, bestp.nu, bestp.loglik, bestp.bic
                    );
                    reps.push(v2::ClusterReport {
                        k,
                        loglik: fit.loglik,
                        bic: v2::bic(fit.loglik, k, particles.len()),
                        clusters: fit.clusters,
                    });
                }
                (reps, Some(nus))
            } else {
                let nu_fixed = if nu == "gauss" {
                    1e6
                } else {
                    nu.parse::<f64>()?
                };
                let reps = v2::sweep(
                    &particles,
                    max_clusters,
                    40,
                    rotation,
                    chi2,
                    s_floor,
                    &init,
                    nu_fixed,
                );
                (reps, None)
            };
            for r in &reports {
                println!("k={} bic={:.1} loglik={:.2}", r.k, r.bic, r.loglik);
                let fit = run(r.k, nu_by_k.as_ref().map(|v| v[r.k - 1]).unwrap_or(1e6));
                let diam = v2::cluster_diameter(&fit, &particles);
                let bf = v2::boundary_fraction(
                    &particles,
                    &scene.truth[last].object_id,
                    cfg.width,
                    cfg.height,
                    &fit,
                    r.k,
                );
                for (ci, c) in r.clusters.iter().enumerate() {
                    let idx: Vec<usize> = (0..particles.len())
                        .filter(|i| fit.assign[*i] == ci)
                        .collect();
                    let rd = v2::rotation_diagnostics(&particles, &idx, c, step as f64);
                    println!(
                        "  c{} t=({:.3},{:.3}) theta={:.6} stat={:.3} acc={} mu=({:.1},{:.1}) s={:.2} diam={:.1} n={} xi={:.1} n_eff={:.1} T_eff={:.3} bf={:.3}",
                        ci,
                        c.t[0],
                        c.t[1],
                        c.theta_dot,
                        c.rotation_statistic,
                        c.rotation_accepted,
                        c.mu[0],
                        c.mu[1],
                        c.s,
                        diam.get(ci).copied().unwrap_or(0.0),
                        c.members,
                        rd.xi,
                        rd.n_eff,
                        rd.t_eff,
                        bf.get(ci).copied().unwrap_or(0.0)
                    );
                }
            }
            let best = reports
                .iter()
                .min_by(|a, b| {
                    a.bic
                        .partial_cmp(&b.bic)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|r| r.k)
                .unwrap_or(1);
            let nu_hat = nu_by_k.as_ref().map(|v| v[best - 1]).unwrap_or_else(|| {
                if nu == "gauss" {
                    1e6
                } else {
                    nu.parse().unwrap_or(1e6)
                }
            });
            println!("best_k={} nu={}", best, nu_hat);
            let fit = run(best, nu_hat);
            let comp = v2::composition(
                &particles,
                &scene.truth[last].object_id,
                cfg.width,
                &fit,
                best,
            );
            let bf = v2::boundary_fraction(
                &particles,
                &scene.truth[last].object_id,
                cfg.width,
                cfg.height,
                &fit,
                best,
            );
            for (ci, row) in comp.per_cluster.iter().enumerate() {
                let parts: Vec<String> =
                    row.iter().map(|(o, n)| format!("obj{}={}", o, n)).collect();
                println!(
                    "  comp c{}: {} boundary_fraction={:.3}",
                    ci,
                    parts.join(" "),
                    bf.get(ci).copied().unwrap_or(0.0)
                );
            }
            for (obj, row) in &comp.per_object {
                let parts: Vec<String> = row
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| **v > 0.0)
                    .map(|(c, v)| format!("c{}={:.3}", c, v))
                    .collect();
                println!("  obj{} -> {}", obj, parts.join(" "));
            }
            // Derived size floor: the tracker's finest-level support window, 2 * window_radius + 1.
            // A cluster whose whole diameter fits inside one support window has no independent
            // motion measurement, so it cannot be a unit distinct from its surroundings.
            let min_diam = 2.0 * 3.0 + 1.0;
            let (pruned, merged) = v2::merge_below(
                fit.clone(),
                &particles,
                min_diam,
                rotation,
                chi2,
                s_floor,
                nu_hat,
            );
            println!(
                "size_floor={:.1} merged_clusters={:?} k_after={}",
                min_diam,
                merged,
                pruned.clusters.len()
            );
            if !merged.is_empty() {
                let comp2 = v2::composition(
                    &particles,
                    &scene.truth[last].object_id,
                    cfg.width,
                    &pruned,
                    pruned.clusters.len(),
                );
                for (obj, row) in &comp2.per_object {
                    let parts: Vec<String> = row
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| **v > 0.0)
                        .map(|(c, v)| format!("c{}={:.3}", c, v))
                        .collect();
                    println!("  pruned obj{} -> {}", obj, parts.join(" "));
                }
            }
        }
        Command::H1V2UnitPairs {
            scenario,
            seed,
            flow,
            step,
            support,
            max_clusters,
            k,
            nu,
            sigma_corrected,
            config,
        } => {
            use issue1::experiments::h1::v2;
            let cfg = issue1::experiments::h1::load_config(&config)?;
            let sc = issue1::experiments::h1::scenarios::Scenario::parse(&scenario)
                .ok_or_else(|| anyhow::anyhow!("unknown H1 scenario {scenario}"))?;
            let scene = issue1::experiments::h1::scenarios::render(sc, seed, &cfg);
            let last = scene.frames.len().saturating_sub(2);
            let f = if flow == "oracle" {
                scene.truth[last].true_flow.clone()
            } else {
                issue1::experiments::h1::flow_observations::estimate_flow(
                    &scene.frames[last],
                    &scene.frames[last + 1],
                    &cfg,
                )
            };
            let particles = v2::particles_from_flow_with(&f, &cfg, step, sigma_corrected);
            let particles = if support == "body" {
                let oid = &scene.truth[last].object_id;
                particles
                    .into_iter()
                    .filter(|p| {
                        let (px, py) = (p.x as usize, p.y as usize);
                        px < cfg.width && oid.get(py * cfg.width + px).copied().unwrap_or(0) != 0
                    })
                    .collect()
            } else {
                particles
            };
            let chi2 = cfg.boundary_chi2;
            let s_floor = cfg.sigma0_px.max(0.5);
            let rotation = true;
            let init = "velocity";
            // Cluster count by BIC, exactly as the Stage C command selects it, unless forced.
            let (reports, nu_by_k) = if k > 0 {
                let nu_fixed = if nu == "auto" || nu == "gauss" {
                    1e6
                } else {
                    nu.parse::<f64>()?
                };
                let fit =
                    v2::fit_clusters(&particles, k, 40, rotation, chi2, s_floor, init, nu_fixed);
                (
                    vec![(k, v2::bic(fit.loglik, k, particles.len()))],
                    Some(vec![nu_fixed; max_clusters.max(k)]),
                )
            } else if nu == "auto" {
                let mut reps = Vec::new();
                let mut nus = Vec::new();
                for k in 1..=max_clusters {
                    let prof = v2::profile_nu(&particles, k, 40, rotation, chi2, s_floor, init);
                    let bestp = prof
                        .iter()
                        .max_by(|x, y| {
                            x.loglik
                                .partial_cmp(&y.loglik)
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .cloned()
                        .unwrap();
                    let fit = v2::fit_clusters(
                        &particles, k, 40, rotation, chi2, s_floor, init, bestp.nu,
                    );
                    nus.push(bestp.nu);
                    reps.push((k, v2::bic(fit.loglik, k, particles.len())));
                }
                (reps, Some(nus))
            } else {
                let nu_fixed = if nu == "gauss" {
                    1e6
                } else {
                    nu.parse::<f64>()?
                };
                let reps = (1..=max_clusters)
                    .map(|k| {
                        let fit = v2::fit_clusters(
                            &particles, k, 40, rotation, chi2, s_floor, init, nu_fixed,
                        );
                        (k, v2::bic(fit.loglik, k, particles.len()))
                    })
                    .collect();
                (reps, None)
            };
            let best = reports
                .iter()
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
                .map(|r| r.0)
                .unwrap_or(1);
            let nu_hat = nu_by_k.as_ref().map(|v| v[best - 1]).unwrap_or_else(|| {
                if nu == "gauss" {
                    1e6
                } else {
                    nu.parse().unwrap_or(1e6)
                }
            });
            let fit = v2::fit_clusters(&particles, best, 40, rotation, chi2, s_floor, init, nu_hat);
            let (stats, pairs) = v2::units::pair_report(&particles, &fit, best);
            let frame = &scene.frames[last];
            let grad_frame_median = v2::units::frame_grad_median(frame);
            // Frame scope of tau, registered before the run: one tau per window, the median of the
            // per-frame Otsu thresholds, with one decision per pair from the last frame's boundary.
            let mut taus: Vec<f64> = Vec::new();
            for (i, fr) in scene.frames.iter().enumerate() {
                let o = v2::units::otsu_threshold(fr);
                println!(
                    "otsu frame={} tau={:.3} mass_low={:.3} mass_high={:.3} mean_low={:.2} mean_high={:.2} between={:.3}",
                    i, o.tau, o.mass_low, o.mass_high, o.mean_low, o.mean_high, o.between_variance
                );
                taus.push(o.tau);
            }
            taus.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let tau_window = if taus.is_empty() {
                f64::NAN
            } else {
                taus[taus.len() / 2]
            };
            println!("tau_window_median={:.3} frames={}", tau_window, taus.len());
            let mut members: Vec<Vec<usize>> = vec![Vec::new(); best];
            for (i, &a) in fit.assign.iter().enumerate() {
                if a < best {
                    members[a].push(i);
                }
            }
            let comp = v2::composition(
                &particles,
                &scene.truth[last].object_id,
                cfg.width,
                &fit,
                best,
            );
            println!(
                "scenario={} seed={} flow={} step={} particles={} best_k={} nu={:.2} chi2_thresholds={:.3}/{:.2}",
                sc.id(),
                seed,
                flow,
                step,
                particles.len(),
                best,
                nu_hat,
                v2::units::CHI2_95,
                v2::units::CHI2_99
            );
            for st in &stats {
                let parts: Vec<String> = comp.per_cluster[st.index]
                    .iter()
                    .map(|(o, n)| format!("obj{}={}", o, n))
                    .collect();
                println!(
                    "cluster c{} n={} centroid=({:.1},{:.1}) t=({:.3},{:.3}) theta={:.6} sigma_med={:.3} sigma_mean={:.3} resid_rms={:.3} extent=x[{:.0},{:.0}] y[{:.0},{:.0}] {}",
                    st.index,
                    st.n,
                    st.centroid[0],
                    st.centroid[1],
                    st.t[0],
                    st.t[1],
                    st.theta_dot,
                    st.sigma_median,
                    st.sigma_mean,
                    st.residual_rms,
                    st.min_x,
                    st.max_x,
                    st.min_y,
                    st.max_y,
                    parts.join(" ")
                );
            }
            for p in &pairs {
                println!(
                    "pair c{}-c{} contact={} min_d={:.1} dv_t={:.3} dv_mid={:.3} | D1 cluster-sigma T={:.2} {} | D1 global-sigma T={:.2} {} (sigma_global={:.3}) | D2 means/reported T={:.2} {} | D3 means/measured T={:.2} {}",
                    p.i,
                    p.j,
                    p.contact,
                    p.min_particle_distance,
                    p.dv_translation,
                    p.dv_at_midpoint,
                    p.t_per_point,
                    p.decision_per_point,
                    p.t_per_point_global,
                    p.decision_per_point_global,
                    p.sigma_global,
                    p.t_mean_reported,
                    p.decision_mean_reported,
                    p.t_mean_measured,
                    p.decision_mean_measured
                );
                let e = v2::units::pair_edge(
                    frame,
                    &particles,
                    &members[p.i],
                    &members[p.j],
                    2.0,
                    grad_frame_median,
                    tau_window,
                );
                let size_ratio = if stats[p.i].n.max(stats[p.j].n) > 0 {
                    stats[p.i].n.min(stats[p.j].n) as f64 / stats[p.i].n.max(stats[p.j].n) as f64
                } else {
                    f64::NAN
                };
                println!(
                    "  edge c{}-c{} ratio={:.3} median={:.2} iqr=[{:.2},{:.2}] grad_mean={:.2} frame_median={:.2} boundary_pairs={} | size_ratio={:.4}",
                    p.i, p.j, e.edge_ratio, e.grad_median, e.grad_q1, e.grad_q3, e.grad_mean, e.grad_frame_median, e.boundary_pairs, size_ratio
                );
                println!(
                    "    strong_frac c{}-c{} above_tau={:.4} count={}/{} tau={:.3}",
                    p.i,
                    p.j,
                    e.frac_above_tau,
                    (e.frac_above_tau * e.boundary_pairs as f64).round() as usize,
                    e.boundary_pairs,
                    e.tau
                );
                println!(
                    "    edge_vs_tau c{}-c{} below_tau={} (median {:.2} vs tau {:.3})",
                    p.i,
                    p.j,
                    e.grad_median < tau_window,
                    e.grad_median,
                    tau_window
                );
            }
            // Check 4: with no refit, a unit's motion is the Stage C cluster's fit itself, copied.
            // Shown rather than asserted: refitting the same member set reproduces the stored values
            // bit for bit, so a unit that references the fit cannot drift from it.
            for c in 0..best {
                if members[c].is_empty() {
                    continue;
                }
                let again = v2::fit_rigid(&particles, &members[c], true, chi2);
                match again {
                    Some(r) => {
                        let same = r.t[0].to_bits() == fit.clusters[c].t[0].to_bits()
                            && r.t[1].to_bits() == fit.clusters[c].t[1].to_bits()
                            && r.theta_dot.to_bits() == fit.clusters[c].theta_dot.to_bits();
                        println!(
                            "  no_refit c{} t_before=({:.6},{:.6}) theta_before={:.8} t_after=({:.6},{:.6}) theta_after={:.8} bit_identical={}",
                            c, fit.clusters[c].t[0], fit.clusters[c].t[1], fit.clusters[c].theta_dot,
                            r.t[0], r.t[1], r.theta_dot, same
                        );
                    }
                    None => println!("  no_refit c{} refit_failed", c),
                }
            }
            // Fallback under test: assign each small cluster to the large cluster it is closest to in
            // motion. Reported with its margins, because equidistance is the failure mode.
            let total = particles.len() as f64;
            for c in 0..best {
                let n = members[c].len();
                if n == 0 || n as f64 >= 0.05 * total {
                    continue;
                }
                let mut scored: Vec<(usize, f64)> = pairs
                    .iter()
                    .filter_map(|p| {
                        if p.i == c {
                            Some((p.j, p.t_per_point))
                        } else if p.j == c {
                            Some((p.i, p.t_per_point))
                        } else {
                            None
                        }
                    })
                    .collect();
                scored.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
                if scored.is_empty() {
                    continue;
                }
                let (target, best_t) = scored[0];
                let next = scored.get(1).map(|s| s.1).unwrap_or(f64::NAN);
                let margin = next / best_t;
                let mut union: Vec<usize> = members[target].clone();
                union.extend_from_slice(&members[c]);
                let refit = v2::fit_rigid(&particles, &union, true, chi2);
                let before = stats[target].t;
                match refit {
                    Some(r) => println!(
                        "fallback small c{} n={} nearest large c{} T={:.2} next T={:.2} margin={:.2} | refit c{} t=({:.3},{:.3}) -> ({:.3},{:.3}) theta={:.6} delta_t={:.3}",
                        c, n, target, best_t, next, margin, target, before[0], before[1], r.t[0], r.t[1], r.theta_dot,
                        ((r.t[0] - before[0]).powi(2) + (r.t[1] - before[1]).powi(2)).sqrt()
                    ),
                    None => println!(
                        "fallback small c{} n={} nearest large c{} T={:.2} next T={:.2} margin={:.2} | refit failed",
                        c, n, target, best_t, next, margin
                    ),
                }
            }
        }
        Command::H1V2SigmaCalib {
            scenario,
            seed,
            corrected,
            config,
        } => {
            use issue1::experiments::h1::v2;
            let cfg = issue1::experiments::h1::load_config(&config)?;
            let sc = issue1::experiments::h1::scenarios::Scenario::parse(&scenario)
                .ok_or_else(|| anyhow::anyhow!("unknown H1 scenario {scenario}"))?;
            let grad_edges = [0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0];
            let dist_edges = [1.0, 2.0, 3.0, 5.0, 8.0, 12.0, 20.0];
            let (by_grad, by_dist) =
                v2::calib::run(sc, seed, &cfg, &grad_edges, &dist_edges, corrected);
            println!(
                "scenario={} seed={} corrected={} residual=Euclidean vs truth, sigma=field sigma",
                sc.id(),
                seed,
                corrected
            );
            println!("-- by flow gradient magnitude (px/frame per px) --");
            println!(
                "{:>14} {:>6} {:>8} {:>8} {:>8} {:>7} {:>7}",
                "bin", "n", "err_p50", "err_p90", "sig_p50", "sig/err", "w1sig"
            );
            for b in &by_grad {
                println!(
                    "{:>14} {:>6} {:>8.3} {:>8.3} {:>8.3} {:>7.2} {:>7.3}",
                    format!("[{:.2},{:.2})", b.lo, b.hi.min(99.0)),
                    b.n,
                    b.err_p50,
                    b.err_p90,
                    b.sigma_p50,
                    b.ratio_sigma_over_error,
                    b.within_one_sigma
                );
            }
            println!("-- by distance to nearest object boundary (px) --");
            println!(
                "{:>14} {:>6} {:>8} {:>8} {:>8} {:>7} {:>7}",
                "bin", "n", "err_p50", "err_p90", "sig_p50", "sig/err", "w1sig"
            );
            for b in &by_dist {
                println!(
                    "{:>14} {:>6} {:>8.3} {:>8.3} {:>8.3} {:>7.2} {:>7.3}",
                    format!("[{:.0},{:.0})", b.lo, b.hi.min(999.0)),
                    b.n,
                    b.err_p50,
                    b.err_p90,
                    b.sigma_p50,
                    b.ratio_sigma_over_error,
                    b.within_one_sigma
                );
            }
        }
        Command::H1OwlCheck { seed, config } => {
            let cfg = issue1::experiments::h1::load_config(&config)?;
            let mut rows = Vec::new();
            for sc in [
                issue1::experiments::h1::scenarios::Scenario::H1A,
                issue1::experiments::h1::scenarios::Scenario::H1D2,
            ] {
                for cond in ["oracle", "estimated"] {
                    rows.push(issue1::experiments::h1::flow_diagnostic::owl_check(
                        sc, seed, &cfg, cond,
                    ));
                }
            }
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        Command::H1EdgeRatio { seed, config } => {
            let cfg = issue1::experiments::h1::load_config(&config)?;
            let mut rows = Vec::new();
            for sc in issue1::experiments::h1::scenarios::Scenario::all() {
                rows.push(issue1::experiments::h1::regions::edge_ratio(sc, seed, &cfg));
            }
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        Command::H1ObsStats {
            scenario,
            seed,
            config,
        } => {
            let cfg = issue1::experiments::h1::load_config(&config)?;
            let sc = issue1::experiments::h1::scenarios::Scenario::parse(&scenario)
                .ok_or_else(|| anyhow::anyhow!("unknown H1 scenario {scenario}"))?;
            let mut rows = Vec::new();
            for cond in ["oracle", "estimated"] {
                rows.push(issue1::experiments::h1::flow_diagnostic::obs_stats(
                    sc, seed, &cfg, cond,
                ));
            }
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        Command::H1RigCheck { seed, config } => {
            let cfg = issue1::experiments::h1::load_config(&config)?;
            let rows = issue1::experiments::h1::rig_check::run(seed, &cfg);
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        Command::H1SynthSweep {
            seed,
            config,
            iterations,
        } => {
            let mut cfg = issue1::experiments::h1::load_config(&config)?;
            cfg.flow_iterations_override = iterations;
            let rows = issue1::experiments::h1::flow_diagnostic::synth_sweep(seed, &cfg);
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        Command::H1Benchmark {
            config,
            output,
            split,
        } => {
            let cfg = issue1::experiments::h1::load_config(&config)?;
            ensure_dir(&output)?;
            let seeds = if split == "test" {
                cfg.test_seeds.clone()
            } else {
                cfg.development_seeds.clone()
            };
            let mut rows = Vec::new();
            for sc in issue1::experiments::h1::scenarios::Scenario::all() {
                for flow in ["oracle", "estimated"] {
                    for seed in &seeds {
                        rows.push(issue1::experiments::h1::run_one(
                            sc, flow, *seed, &cfg, &output,
                        )?);
                    }
                }
            }
            let path = output.join(format!("h1_benchmark_{split}.json"));
            write_json(&path, &rows)?;
            println!("{} rows written to {}", rows.len(), path.display());
        }
        Command::Benchmark {
            config,
            output,
            seeds,
        } => {
            let cfg = Config::load(&config)?;
            ensure_dir(&output)?;
            let mut results: Vec<SeedResult> = Vec::new();
            for i in 0..seeds {
                let mut run_cfg = cfg.clone();
                run_cfg.scenario_s1.seed = cfg.scenario_s1.seed + i as u64;
                let seed_dir = output.join(format!("seed_{:03}", run_cfg.scenario_s1.seed));
                ensure_dir(&seed_dir)?;
                let dataset_dir = seed_dir.join("dataset");
                ensure_dir(&dataset_dir)?;
                let manifest = write_s1_dataset(&dataset_dir, &run_cfg.scenario_s1)?;
                let frames_dir = PathBuf::from(&manifest.frames_dir);
                let packets = load_stream(&frames_dir)?;
                let run_dir = seed_dir.join("run");
                ensure_dir(&run_dir)?;
                let (summary, artifacts) = run(&packets, &run_cfg, &config, &frames_dir, &run_dir)?;
                // Ground truth is loaded only now, after predictions are written.
                let gt = load_gt(&dataset_dir)?;
                let metrics = score_s1(
                    &artifacts.frame_views,
                    &gt,
                    run_cfg.scenario_s1.width as usize,
                    run_cfg.scenario_s1.height as usize,
                );
                write_json(&seed_dir.join("metrics.json"), &metrics)?;
                println!(
                    "seed {}: regions/frame {:.1}, tracks/frame {:.1}, mean unit IoU {:.3}, total {:.0} ms",
                    run_cfg.scenario_s1.seed,
                    metrics.mean_region_count,
                    metrics.mean_track_count,
                    metrics.mean_unit_iou,
                    summary.total_ms
                );
                results.push(SeedResult {
                    seed: run_cfg.scenario_s1.seed,
                    summary,
                    metrics,
                });
            }
            let machine = machine_description();
            write_json(
                &output.join("benchmark_report.json"),
                &serde_json::json!({
                    "schema": "issue1.benchmark.v1",
                    "machine": machine,
                    "results": results.iter().map(|r| serde_json::json!({
                        "seed": r.seed,
                        "frames": r.summary.frames,
                        "windows": r.summary.windows,
                        "total_ms": r.summary.total_ms,
                        "mean_region_count": r.metrics.mean_region_count,
                        "mean_track_count": r.metrics.mean_track_count,
                        "mean_unit_iou": r.metrics.mean_unit_iou,
                        "min_unit_iou": r.metrics.min_unit_iou,
                        "pure_track_fraction": r.metrics.pure_track_fraction,
                        "timings": r.summary.timings,
                    })).collect::<Vec<_>>(),
                }),
            )?;
            let md = render_markdown(&results, &machine);
            std::fs::write(output.join("benchmark_report.md"), md)?;
            println!(
                "benchmark written to {}",
                output.join("benchmark_report.md").display()
            );
        }
    }
    Ok(())
}
