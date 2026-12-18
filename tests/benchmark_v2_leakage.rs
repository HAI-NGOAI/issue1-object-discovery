//! Leakage guard for Benchmark V2.
//!
//! The hard constraint is that ground truth is written and read only inside
//! `src/evaluation/`. V2's generators live there and nowhere else, so the guard
//! is mechanical: no file outside `src/evaluation/` may mention the module.
//! `src/main.rs` is the CLI, which is allowed to render datasets and to verify
//! the registration; it never feeds ground truth to a stage.

use std::fs;
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read_dir") {
        let entry = entry.expect("entry");
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().map(|e| e == "rs").unwrap_or(false) {
            out.push(path);
        }
    }
}

#[test]
fn no_inference_module_refers_to_benchmark_v2() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    assert!(files.len() > 20, "expected to scan the source tree");

    let mut offenders = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .to_string();
        // The evaluator owns the generators; the CLI may drive them.
        if rel.starts_with("evaluation") || rel == "main.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).expect("read source file");
        if text.contains("benchmark_v2") || text.contains("BenchmarkV2") {
            offenders.push(rel);
        }
    }
    assert!(
        offenders.is_empty(),
        "ground-truth generators are reachable from the inference path: {offenders:?}"
    );
}

#[test]
fn the_pipeline_runner_does_not_read_ground_truth() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/pipeline/runner.rs");
    let text = fs::read_to_string(&path).expect("read runner");
    for needle in ["ground_truth", "mask_rle", "V2BodyGt"] {
        assert!(
            !text.contains(needle),
            "src/pipeline/runner.rs mentions {needle:?}, which belongs to the evaluator"
        );
    }
}
