# Issue 1: object discovery from raw frames

A CPU-first Rust system that takes raw RGB frames and builds temporal, physical descriptions of
the scene without pretrained models, semantic labels or ground-truth leakage in inference.
Ground truth exists only inside the evaluator.

**Status: the repair is complete and the verdicts are NO-GO.** See `docs/VERDICTS.md`. The
system runs, is measured, and fails the capability thresholds it registered before its final
run. Read that document first; it is the honest summary. Where two documents quote different
numbers, `docs/RECONCILIATION.md` says which run each belongs to and which contradictions are
still open.

## What it does

```
raw frames -> segmentation -> per-region descriptors -> ego motion -> camera-compensated
residual flow (+ boundary residuals) -> tracking with dormant-track prediction ->
relations -> hierarchy -> trajectories -> unit discovery -> absolute factor model ->
per-window snapshots and overlays
```

Every stage writes into the same `WindowSnapshot`, so a reader can inspect any stage without
re-running the pipeline. The final snapshot additionally carries the relation hypotheses, the
hierarchy report, the factor record and the trajectory summary.

## Build and test

```
cargo build --release
cargo test --release
```

217 library tests and 22 integration tests, `cargo fmt` clean. These are the post-repair counts;
the pre-repair audit (`docs/AUDIT_REPORT.md`, commit `3e95c73`) counted 212 and reported format
diffs.

## Run

```
# one scenario end to end
./target/release/issue1 scenario-check --config configs/default.toml --output out/s1

# the full suite, both motion conditions
./target/release/issue1 benchmark-all --config configs/benchmark.toml --both-conditions --output out/bench

# splits used for the final evaluation
./target/release/issue1 benchmark-all --config configs/split_final.toml --both-conditions --output out/final
```

Artifacts: per-window `snapshots.jsonl`, PNG overlays, `run_manifest.json`, and per-scenario
`benchmark.json` with every grouping method scored on the same track pairs.

## Documents

| Document | What it is |
|---|---|
| `docs/VERDICTS.md` | per-capability GO/NO-GO with the measured numbers and the registered thresholds |
| `docs/REPAIR_REPORT.md` | what was wrong, what changed, before/after numbers |
| `docs/ARCHITECTURE.md` | the implemented data flow |
| `docs/ALGORITHMS.md` | the algorithms actually implemented, with their config keys |
| `docs/TEST_AND_BENCHMARK_REPORT.md` | tests, benchmarks, ablations |
| `docs/KNOWN_LIMITATIONS.md` | measured limitations |
| `docs/ACCEPTANCE_THRESHOLDS.md` | thresholds registered before the final run |
| `docs/AUDIT_REPORT.md` | the source audit that started the repair |
| `HISTORY.txt` | chronological record of every measurement, including the negative results |
| `docs/RECONCILIATION.md` | which run every contested number belongs to, and which contradictions remain open |
| `docs/VERDICT_IMPACT.md` | the corrections that came near a verdict, for the owner to decide |

## Principles the code follows

* Every threshold and bound lives in versioned TOML under `configs/`.
* Nothing in the inference path reads ground truth, object names or scene identity.
* Ambiguity is a valid answer: tracks, partitions and factors can all return unresolved.
* A check that a trivial baseline can satisfy is not a check; two such checks were found and
  replaced during the repair.
