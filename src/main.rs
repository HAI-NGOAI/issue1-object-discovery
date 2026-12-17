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
        #[arg(long, default_value = "configs/default.toml")]
        config: PathBuf,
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
            let packets = load_stream(&input)
                .with_context(|| format!("decoding {}", input.display()))?;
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
            let packets = load_stream(&input)
                .with_context(|| format!("decoding {}", input.display()))?;
            let (summary, _artifacts) = run(&packets, &cfg, &config, &input, &output)?;
            println!("{}", serde_json::to_string_pretty(&summary)?);
        }
        Command::RelationCheck {
            scenario,
            config,
            output,
        } => {
            let cfg = Config::load(&config)?;
            ensure_dir(&output)?;
            let dataset_dir = output.join("dataset");
            ensure_dir(&dataset_dir)?;
            let manifest =
                issue1::evaluation::scenarios::write_multi_dataset(&dataset_dir, &scenario, {
                    if scenario.eq_ignore_ascii_case("s3") {
                        &cfg.scenario_s3
                    } else {
                        &cfg.scenario_s2
                    }
                })?;
            let frames_dir = PathBuf::from(&manifest.frames_dir);
            let packets = load_stream(&frames_dir)?;
            let run_dir = output.join("run");
            ensure_dir(&run_dir)?;
            let (_summary, artifacts) = run(&packets, &cfg, &config, &frames_dir, &run_dir)?;
            let report = issue1::relations::analyse(&artifacts.snapshots, &cfg.relations);
            let hierarchy = issue1::hierarchy::analyse(&report.pairs, &cfg.hierarchy);
            let mut check = if scenario.eq_ignore_ascii_case("s3") {
                issue1::relations::check_s3(report, &cfg.relations)
            } else if scenario.eq_ignore_ascii_case("s6") {
                issue1::relations::check_s6(report, &hierarchy)
            } else {
                issue1::relations::check_s2(report, &cfg.relations)
            };
            check.scenario = scenario.to_uppercase();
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
            let scores = issue1::evaluation::grouping::baselines(&check.report.groups, &labels);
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
                failures.push("FAIL: the single-unit alternative was not even considered".to_string());
            }
            if !analysis.hypotheses.iter().any(|h| h.units.len() >= 2) {
                failures.push("FAIL: no multi-unit alternative was proposed".to_string());
            }
            if analysis.verdict == issue1::units::Verdict::Unresolved && analysis.ambiguity_sets.is_empty() {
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
                let (summary, artifacts) =
                    run(&packets, &run_cfg, &config, &frames_dir, &run_dir)?;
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
