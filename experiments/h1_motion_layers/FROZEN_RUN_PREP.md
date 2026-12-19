# Frozen test-seed run: prepared, not executed

Status: **prepared only.** Nothing in this document has been run against the test seeds, and nothing
in it may be run until the H1-A criterion wording is frozen and committed by the owner. The gate
rule is the one the project already uses: build, pre-flight audit, freeze and hash the criteria, then
the confirmatory run, then one report. Running the seeds before the wording is frozen would let the
criterion be chosen after the numbers.

Written at commit `b7db4ec63fab57d9e36a85e9aeec3a3222f84b3a`.

## 1. What is frozen, and what is not

| item | state |
|---|---|
| Code | `b7db4ec` (working tree clean) |
| H1 config | `experiments/h1_motion_layers/config.toml`, sha256 `d620b30c34e94bc29e353b47dfca3fc9a64f5ef86168b48bc30cbaae54459e29` |
| 2x config | `experiments/h1_motion_layers/config_2x.toml`, sha256 `6cc34e483f405f2e32a48f5546274f5cb7494d274899ad64ed84c765f3fe2850` |
| Pipeline config | `configs/default.toml`, sha256 `b68eb12f4e17fa4d5ef6a68aabd6b3f1af9669462f8390e641f056e923af54b7` |
| H1-A criterion wording | **NOT FROZEN.** `H1_PROTOCOL.md` records it as unsatisfiable as written; replacement wording is pending from the owner. |
| Test seed set | **NOT SETTLED.** `config.toml` holds `test_seeds = [101, 103, 107, 109, 113, 127, 131, 137, 139, 149]`, ten seeds. `H1_PROTOCOL.md` says "test seeds 101-149". These are different sets and the owner must say which one is frozen. |

## 2. Pre-flight checks that must pass before the run

1. Working tree clean at the frozen commit, and `git rev-parse HEAD` equals the hash recorded above.
2. `cargo fmt --check` clean; `cargo build --release` clean; `cargo test --release` all green (231
   passed, 2 ignored at `b7db4ec`, plus gate1 4, gate2 7, identifiability 6, input_contract 5).
3. Config hashes above re-verified with `sha256sum` and unchanged.
4. The frozen seed list written into `config.toml`, and its hash recorded again after that edit.
5. The H1-A criterion wording committed to `H1_PROTOCOL.md`, with its commit hash recorded and the
   thresholds it names written down before any seed runs.
6. The output directory does not exist yet; each run writes `h1_<scenario>_<flow>.json` plus the run
   manifest, so a later reader can prove the outputs came from this commit and config.
7. The ground-truth leakage audit re-run: the pipeline reads truth only in the evaluator path, and
   the only inference-path code added since the audit is the isolated `v2` experiment module.

## 3. Exact commands

`--split test` reads `cfg.test_seeds`; `--seed` overrides it, so the frozen run must use
`--split test` and never `--seed`.

```
for sc in h1-a h1-b1 h1-b2 h1-c h1-d1 h1-d2 h1-e; do
  ./target/release/issue1 h1-run --scenario $sc --flow estimated --split test \
    --config experiments/h1_motion_layers/config.toml --output out/frozen/$sc
done

./target/release/issue1 h1-run --scenario h1-a --flow oracle --split test \
  --config experiments/h1_motion_layers/config.toml --output out/frozen/h1-a-oracle
```

## 4. Metrics each run emits

Taken from the actual schema at `b7db4ec` (`h1-run`, one JSON object per seed in
`h1_<scenario>_<flow>.json`), not from the protocol text.

Top level per seed: `scenario`, `seed`, `flow`, `baseline`, `candidate`, `layer`, `components`,
`mode_pieces`, `unit_assignment`, `object_assignment`, `component_truth`, `outputs`, `timings_ms`,
`trace`.

`baseline` and `candidate` carry the same fields, which is what makes the criterion evaluable:
`mean_fragmentation`, `median_fragmentation`, `worst_fragmentation`, `mean_covering_components`,
`pixel_purity`, `foreground_precision`, `foreground_recall`, `coverage_fraction`,
`false_merge_rate`, `pair_precision`, `pair_recall`, `pair_f1`, `object_precision`, `object_recall`,
`mode_ari`, `mode_count`, `gt_mode_count`, `largest_mode_share`, `mean_iou`, `components`, `method`,
`condition`, `scenario`.

Supporting blocks: `layer` (BIC, held-out log-likelihood, modes, uncertain modes, boundary
statistics), `mode_pieces` (pieces, piece sizes, largest piece share, distinct truth objects per
mode), `unit_assignment` (per unit: pixels, purity, majority truth object), `object_assignment`
(per truth object: dominant unit and its share), `timings_ms` (render, fit, baseline).

The H1-A criterion reads: `candidate.mean_fragmentation` against `baseline.mean_fragmentation`,
`candidate.pixel_purity`, `candidate.foreground_recall` against `baseline.foreground_recall`, and the
per-seed consistency of the fragmentation reduction.

## 5. Report skeleton

```
# H1 frozen test-seed report

Commit: <hash>   Config: <hash>   Seeds: <frozen list>   Date: <date>
Machine: <CPU, cores, RAM, OS, Rust version, profile, threads>

## 1. Criterion (PENDING - not frozen at the time of writing)
H1-A: <wording as frozen by the owner, verbatim, with its commit hash>
H1-B1, H1-B2, H1-C, H1-D, H1-E: <verbatim>
Registered thresholds: <verbatim>

## 2. H1-A, estimated flow
| seed | baseline mean frag | candidate mean frag | reduction | purity | fg recall | coverage |
Per-seed consistency: <n of N seeds show a reduction>

## 3. H1-A, oracle flow (reported separately)

## 4. H1-B1 false merge rate, per seed

## 5. H1-B2 abstention

## 6. H1-C, H1-D1, H1-D2, H1-E

## 7. Verdict against the frozen criterion, one line per item
GO / NO-GO / INCONCLUSIVE, with the number that decides each line.

## 8. What is not measured

## 9. Reproduction
<commands, hashes, output paths>
```

## 6. What this document deliberately does not do

It does not choose the criterion wording, does not choose the seed set, does not run any test seed,
and does not predict the outcome. Sections 1 and 7 of the skeleton stay empty until the owner
freezes the wording, and the run happens after that, not before.
