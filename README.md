# Issue 1: raw-sensory candidate-unit discovery

Issue 1 asks whether a learner that receives only raw frames can find candidate object units, the relations between them and a hierarchy over them, with no detector, no pretrained model and no semantic prior. This repository is the V2 implementation of that design: frame ingestion and classical vision, region tracks, eight relation families fitted on held-out frames, an MDL hierarchy with a bounded beam search, a common-factor solver, six synthetic scenarios with a differential-motion control condition, and a benchmark that scores every stage against ground truth the learner cannot reach. It is a research milestone, not a working object detector, and it recommends NO-GO for acceptance.

## Verdict

**NO-GO.** Unit discovery does not beat the trivial merge-everything baseline on any scenario where the comparison is meaningful, one scenario check fails for an identifiability reason, and no intervention evidence exists anywhere, so the distinctions Issue 1 asks for cannot yet be demonstrated. The reasons, requirement by requirement, are in `docs/REQUIREMENTS_TRACEABILITY.md`; the single next step is at the end of this file.

## Build and test

Rust 1.100.1, pinned by `rust-toolchain.toml`, edition 2021. `Cargo.lock` is committed and every dependency in `Cargo.toml` is pinned to an exact version.

```bash
cargo build --release
cargo test
cargo clippy --all-targets    # optional
```

Dependencies: `nalgebra` (small dense linear algebra), `serde`/`serde_json`/`toml` (configuration and output), `image` (PNG only), `rayon` (order-preserving per-region parallelism), `clap`, `anyhow`, `thiserror`. Random numbers come from an in-crate splitmix64 generator, so the bit stream cannot drift with a dependency update.

## Commands

Every command takes `--config`. `configs/default.toml` is the default; `configs/benchmark.toml` is the frozen benchmark configuration.

```bash
# 1. render the S1 dataset: frames/ plus a separate ground_truth/
./target/release/issue1 render-s1 --out artifacts/s1_demo/dataset --config configs/default.toml

# 2. validate a frame stream (exit code 2 on any error-severity issue)
./target/release/issue1 validate-input --input artifacts/s1_demo/dataset/frames --config configs/default.toml

# 3. run the pipeline: snapshots/, overlays/, logs/, run_manifest.json
./target/release/issue1 run --input artifacts/s1_demo/dataset/frames --config configs/default.toml --output artifacts/s1_demo/run

# 4. S1 outcome check: the scene must not collapse to one unit, and the competing
#    explanations must survive. Exits non-zero if the check fails.
./target/release/issue1 scenario-check --config configs/default.toml --output artifacts/s1_check

# 5. relation families fitted on held-out frames, plus the scenario failure-mode
#    check. --scenario takes s2, s3, s4 or s6.
./target/release/issue1 relation-check --scenario s2 --config configs/default.toml --output artifacts/rel_s2
#    the same scene under the differential-motion control condition
./target/release/issue1 relation-check --scenario s2 --differential --config configs/default.toml --output artifacts/rel_s2_diff

# 6. common-factor solver on a scenario's change-energy matrix.
#    --no-diagnostics skips the identifiability diagnostics, which dominate wall time.
./target/release/issue1 factor-run --scenario s1 --config configs/default.toml --output artifacts/factor_s1

# 7. the solver's own synthetic identifiability suite
./target/release/issue1 factor-bench --output artifacts/factor_bench

# 8. S1, S2, S3, S5 and S6 in one run: pipeline, relation families, hierarchy,
#    region merge, grouping baselines, per-stage timings. --both-conditions runs
#    the differential-motion control condition as well and reports both side by side.
./target/release/issue1 benchmark-all --config configs/benchmark.toml --both-conditions --output artifacts/benchmark_both

# 9. S1 over several seeds, diagnostic report
./target/release/issue1 benchmark --config configs/benchmark.toml --output artifacts/benchmark --seeds 3
```

`benchmark-all` covers S1, S2, S3, S5 and S6. S4 has no benchmark row; it is checked by `relation-check --scenario s4`. Run output goes to `artifacts/`, which is not part of this repository.

## What is implemented

| Stage | Module |
|---|---|
| Typed sensory records, `.i1f` container, PNG stills, reproducible input hash | `src/input/` |
| Strict stream validation: geometry, stride, timestamps, gaps, depth, colour space | `src/input/validation.rs` |
| Working-scale reduction with recorded resolution loss | `src/vision/image_ops.rs` |
| SLIC-style deterministic over-segmentation, boundary-penalty energy, grid alternative | `src/vision/oversegmentation.rs` |
| Shi-Tomasi feature points with a spatial spread cap | `src/vision/feature_points.rs` |
| Pyramidal sparse Lucas-Kanade flow with forward-backward and cell-consistency rejection | `src/vision/optical_flow.rs` |
| RANSAC affine and homography with explicit model selection | `src/motion/ego_motion.rs`, `src/geometry/pose_2d.rs` |
| Residual flow retained with per-point uncertainty | `src/motion/residual_flow.rs` |
| Region descriptors, bounded assignment, split, merge, occlusion, identity hypotheses | `src/regions/`, `src/tracking/` |
| Change energy with a documented predictor and a no-history baseline | `src/motion/change_energy.rs` |
| Sparse candidate graph with `q_max` / `d_nonloc` / `d_total` caps and recall accounting | `src/graph/` |
| Eight relation families, held-out fitting, model comparison with ambiguity preserved | `src/relations/` |
| Hierarchy hypotheses, MDL code length, bounded beam-greedy search, ambiguity sets | `src/hierarchy/` |
| Common-factor solver: PDHG, objective, five methods, identifiability diagnostics, complexity | `src/factors/` |
| Region merge across proposal boundaries | `src/units/merge.rs` |
| Six synthetic scenarios with visibility-correct ground truth and per-scenario checks | `src/evaluation/scenarios.rs` |
| Grouping and identity metrics, three grouping baselines, per-stage timings | `src/evaluation/` |
| Versioned JSON snapshot per window, PNG overlay, run manifest | `src/pipeline/`, `src/logging/` |

## The eight relation families

`rigid_constraint`, `articulated_constraint`, `contact`, `deformable_coupling`, `fluid_like_coupling`, `common_factor`, `independent_dynamics`, `unknown_dynamics` (`src/relations/mod.rs`).

Each pair of tracks is fitted on the first 60% of its shared frames (`relations.fit_fraction`) and scored on the rest by a normalised predictive error. That score is a predictive error, not a likelihood, and it is labelled as one. Model comparison keeps every family within `relations.ambiguity_margin_relative` (10%) of the best and reports the pair as ambiguous instead of picking a winner. `independent_dynamics` and `unknown_dynamics` are the abstain families, and they win whenever nothing better is supported.

## Hierarchy and the MDL search

A hypothesis is a partition of the candidate units into groups, each merged group carrying the relation family that explains its members. The objective is a code length:

```text
L(H) = L_structure + L_parameters + L_dynamics + L_data|H
```

`L_data|H` sums the held-out predictive errors of the chosen families, so it is a predictive residual code and not a log likelihood. The search is a bounded beam-greedy over a candidate move set: `hierarchy.beam_width` 4, `hierarchy.beam_iterations` 6, `hierarchy.max_merges` 32 in `configs/default.toml`. It is approximate by construction, it reports a complexity estimate, and it is never described as optimal. Ambiguity sets name the missing observation that would settle each open hypothesis, and because no intervention exists, every one of them abstains.

## The factor solver

`E = L + F + eps`: a change-energy matrix split into a low-rank shared component `L`, a sparse local component `F` and noise. Section 6 of the design is implemented in full in `src/factors/`: matrix construction and normalization, the exact objective, primal-dual forward-backward (Condat-Vu) with singular-value thresholding, extrapolation, groupwise dual projection and a verified step condition, five methods with a synthetic identifiability suite, identifiability diagnostics, and measured complexity including the SVD.

The solver reports its own failure: on its 90-case synthetic suite the objective is unresolved in every case, because the section 6 objective prefers a smooth shared component over a compact local step and cannot separate the two. `docs/FACTOR_SOLVER_DECISION.md` records that decision rather than pretending one was taken.

## Scenarios

Six scenes, rendered deterministically from a seed, with ground truth written outside the learner path:

- **S1** two physically separate units carried by one platform with a shared velocity.
- **S2** articulated: a torso and two limbs rotating about joints.
- **S3** contact: two separate units touching each other and moving together.
- **S4** occlusion and reappearance.
- **S5** deformation: one unit whose two axes change independently.
- **S6** common cause with nuisance: three disjoint units sharing one additive factor.

**Differential-motion control condition.** Every multi-body scenario has a variant selected by `differential_motion` plus a per-body `body_velocity_px_per_frame` table. In the variant each body moves with its own velocity relative to the background and to the other bodies; scene, colours, texture, occluder and visibility-correct ground truth are identical, so the two conditions differ only in the motion. Reach it with `relation-check --differential`, or with `benchmark-all --both-conditions`, which writes one row per scenario per condition. The base condition keeps shared motion, which is the point of S1, S3 and S6.

## Baselines

Three grouping scores run through the same scoring path on the same tracks (`evaluation::grouping::baselines`): `over_segmentation_only` (every track is its own unit), `motion_grouping_with_relations` (the implemented method) and `single_group` (merge everything into one unit). The last one is trivial and it is the bar the method has to clear. It does not.

## Metrics

- Grouping: pairwise precision, recall and F1, false-merge rate, false-split rate. Pairs involving an unlabelled track are excluded rather than counted as a separate object, so background regions are not charged as false merges.
- Identity: tracks, mean and worst number of tracks per ground-truth object, identity switches, tracks with visibility gaps, re-associated tracks, coverage of an object's visible pixels by its single largest track.
- S1: per-object IoU, platform IoU, fragmentation, covering regions, regions without a ground-truth majority, pure-track fraction.
- Resources: total and per-stage wall time, p50 and p95 window time, peak RSS.
- Not implemented: ARI or VI, a relation-family confusion matrix, ID F1 against a matched assignment, CPU utilisation, allocation volume.

## Measured results

One run per scenario on `configs/default.toml`. Motion-grouping F1 is `motion_grouping_with_relations`; the last column is the `single_group` baseline.

| Scenario | Check | Motion-grouping F1 (shared) | Motion-grouping F1 (differential) | Merge-everything F1 |
|---|---|---|---|---|
| S1 | unresolved (correct) | 0.471 | 0.471 | 0.680 |
| S2 | pass | 0.364 | 0.349 | 0.626 |
| S3 | pass | 0.371 | 0.432 | 0.661 |
| S4 | pass | not benchmarked | not benchmarked | not benchmarked |
| S5 | pass, benchmarked without a check | 0.356 | 0.376 | 1.000 |
| S6 | **fail** | 0.266 | 0.409 | 0.474 |

Five of the six scenarios pass; S6 fails. S5 is one object, so merge-everything is correct by construction there and its 1.000 is not a competitive number. On every scenario where the comparison is meaningful, the implemented grouping scores below the trivial baseline.

The control condition changes only the motion. On S2 in the `relation-check` run it raised motion-grouping F1 from 0.367 to 0.476 against merge-everything 0.509, which shows the variant does carry real differential motion, and it still did not beat the baseline. In the multi-scenario benchmark the two conditions differ by a few points in either direction and no verdict changes. Numbers from different commands and different configurations are not directly comparable; `HISTORY.txt` records each run with its configuration.

Region merge across proposal boundaries, measured separately on S2 and S3: 285 to 349 boundary records, 1 to 3 merges taken from a 335-pair candidate set with the budget raised to 400, grouping F1 0.000 (S2) and 0.030 (S3). The merge budget does not bind. The MDL code length stops paying after the first merge because a single region's independent motion explains its series about as well as a merge does.

Identity, same runs: 165 tracks for 2 to 3 objects per scenario, 9.7 to 17 tracks per object, coverage of an object's visible pixels by its largest track 0.10 to 0.34, 0 to 6 identity switches, no track with a visibility gap. That is the same fragmentation the grouping F1 shows, measured from the identity side.

S1's own verdict is unresolved, which is the correct outcome for that scene: the hypothesis scores are -8.74 (one unit), -150.04 (welded units) and -160.48 (common carrier), and the two live explanations sit 6.5% apart, inside the margin, so nothing is selected.

Resources at 160x120: 978 to 1646 ms total per scenario, window time p50 39.6 to 44.4 ms and p95 41.4 to 45.8 ms, peak RSS 22.6 MB.

## What is not implemented, and why

- **Interventions (sections 7, 8 and 11).** No actuator exists in the benchmark, so there is no way to intervene, no local sensitivity matrix `J` and no active information-seeking. Every joint-versus-contact and common-factor call therefore abstains. That is honest behaviour, and it also means the system cannot yet demonstrate the distinctions Issue 1 asks for.
- **Unit discovery that beats a trivial baseline.** This is the substantive failure. The residual-agreement criterion, the appearance gate, the greedy multi-merge pass and incremental delta scoring are implemented and measured; the merge evidence is the residual difference across a shared boundary, normal to it. With the merge budget at 400 the search still takes 3 merges on S2 and 1 on S3, so the budget is not what limits it. The boundary statistic does find the signal once a real measurement bug is fixed (10.08 uncertainty units against a gate of 1.5), so the evidence exists in the data; what fails is the merge objective's data term, which prefers the independent explanation. A residual-change data term that fixes this was tried and reverted because it raised the merge count without lowering the unit count.
- **S6's identifiability limit.** A shared additive factor is observationally a constant offset in 2D centroid space, so the common-factor family cannot be separated from it and the check fails. The factor solver hits the same wall from the other side.
- **Held-out splits.** One seed set. No D_dev, D_val or D_final separation, so nothing here is a generalization claim.
- **Other gaps.** No factor-solver baselines in the pipeline, and no no-hierarchy or ambiguity-disabled ablation. Dense Horn-Schunck flow is implemented and measured but disabled by default, because the cohort selector then finds no analysable cohort. Tracking uses a fixed cost matrix with no Kalman prediction and no Mahalanobis motion term. Identity metrics have no ID F1. The benchmark manifest carries no per-run git commit.

## Known limitations

- Feature density is low on smooth synthetic backgrounds, so the residual flow field is sparse and a slowly moving background can be under-sampled.
- The dominant image motion wins the RANSAC consensus. In S1 the platform's motion explains most points, so the background appears as the residual outlier set. That is reported, not resolved.
- The change-energy series is one sample per frame, and the graph needs `graph.min_series_len` samples before it proposes non-local edges, so early windows carry local edges only.
- S4's occlusion check depends on the scenes carrying inside-object and background texture; before they did, the occlusion stage never fired.
- Region merge needs the residual-change evidence rather than the pair offset series to have anything to gain from merging. That work is started and reverted, not finished.
- `cargo bench` is not set up; timings come from the run manifest.
- Image motion is not a pose. Affine and homography fits are reported as image-plane models, and `geometry::pose_3d` returns `not_available` for them.

## Design decisions that are easy to get wrong

- **The boundary penalty is a real function of the labels.** `E(z)` is the SLIC data term plus `lambda_b` times the sum of boundary weights over 4-neighbour pixel pairs with different labels. Both terms and the edge counts are logged, and the boundary term is zero for a single-label map.
- **Region boundaries are provisional.** Nothing downstream treats a superpixel as an object, and the tracker may split and merge across them.
- **Caps are visible.** Region caps, feature caps, assignment truncation and graph degree caps each record what they discarded. The graph's `recall_note` states that candidate recall lost to those caps is not measured against ground truth in this milestone.
- **Ambiguity is preserved.** When two continuations explain a track within `tracking.ambiguity_margin`, the track becomes `unresolved` and keeps both hypotheses. Two occluded tracks that both explain a reappearing region become two parents of an unresolved track instead of a guess.
- **Correlation is not causation.** Graph edges carry `causal_status: "not_causal_evidence"` and a `heuristic_score`, never a probability. A zero-lag association is labelled a shared-factor candidate, which is exactly what a shared platform looks like.

## Input format

`.i1f` is a little-endian container written by the renderer and by `encode_packet`. Layout (see `src/input/decoder.rs` for the authoritative version):

```text
"I1F1" | version u16 | flags u16 | sequence u64 | timestamp_ns u64
       | width u32 | height u32 | colour_space u8 | stride_bytes u32 | pixel_len u32
       | pixels[pixel_len]
depth   (flags & 1): width u32 | height u32 | unit_scale f32 (NaN = none)
       | has_validity u8 | values_len u32 | validity_len u32 | values f32[] | validity u8[]
actions (flags & 2): count u32 | { ts u64, kind u8, support, magnitude, duration, source u8, confirmed u8 }[]
```

`png` and `jpg` stills are also accepted and become a one-frame stream. A directory is decoded in lexicographic filename order, which the renderer zero-pads.

The input hash is FNV-1a 128 over a length-prefixed canonical encoding of every field the learner can observe (sequence, timestamp, geometry, pixels, depth, actions). It is a reproducibility checksum, not a cryptographic digest.

## Output schema

One `WindowSnapshot` per `output.window_frames` frames (`snapshots/window_NNNN.json`, also appended to `snapshots.jsonl`), one PNG per window (`overlays/window_NNNN.png`), a JSONL stage log (`logs/events.jsonl`), and one `run_manifest.json` holding the config text and hash, git commit, input hash, machine description, per-stage timings, peak RSS and the artifact list.

`schema_version` is `issue1.snapshot.v1` (`lib::SNAPSHOT_SCHEMA`). Each snapshot carries the segmentation energy with its data and boundary terms separated, the alternative-proposal comparison, the feature set, flow statistics, ego-motion fits with their selection reason, residual-flow statistics, region records, track records with split, merge, occlusion and identity hypotheses, change energy per track, graph diagnostics and ambiguity sets. `content_hash` is the hash of the snapshot with timings zeroed: two runs on the same input and config must agree on it.

The overlay draws region boundaries coloured by owning track, tracked points, coherent residual-flow arrows scaled by `output.overlay_flow_scale`, a track number at each region centroid, a cross at the predicted centroid of occluded tracks, and a colour strip along the top whose colours are the track colours.

## Where to read more

- `docs/REQUIREMENTS_TRACEABILITY.md`: one row per numbered requirement with implementation, test, result, artifact, status and limitation, plus the recommendation and the measured benchmark table. Start here.
- `HISTORY.txt`: dated engineering log. Every measurement, every bug found and fixed, and every attempt that was reverted, including the ones that did not work.
- `docs/FACTOR_SOLVER_DECISION.md`: why the factor objective is reported as unresolved rather than tuned until it looked resolved.
- `docs/PARAMETER_CALIBRATION.md`, `docs/DATA_PROTOCOL.md`, `docs/FAILURE_MODES.md`: the calibration protocol, the data protocol and the failure-mode catalogue. The first two were written against V1 and are stale where they say S2 to S6 do not exist; the code and the traceability table are current.

## Verdict and next step

**NO-GO for Issue 1 acceptance.** The pipeline runs end to end, keeps ambiguity instead of forcing a winner, and every stage is configured, logged and reproducible. It does not beat a trivial baseline on unit discovery, one scenario fails for an identifiability reason, and no intervention evidence exists.

Single next step: fix the component bookkeeping in the region-merge pass in isolation, with a test that asserts `unit_count == tracks - merges` on a synthetic case, then re-wire the residual-change data term that was reverted on 2026-12-18. Nothing else in the merge chain needs changing: the sign, the family selection and the delta path are already verified.

## Repository layout

```text
Cargo.toml  Cargo.lock  rust-toolchain.toml  README.md  HISTORY.txt
configs/{default,dev,benchmark,merge_diag}.toml
docs/{REQUIREMENTS_TRACEABILITY,FACTOR_SOLVER_DECISION,PARAMETER_CALIBRATION,DATA_PROTOCOL,FAILURE_MODES}.md
src/
  main.rs  lib.rs  config.rs  hash.rs  rng.rs
  input/{frame,decoder,validation}.rs
  vision/{image_ops,oversegmentation,feature_points,optical_flow}.rs
  geometry/{camera,image_transform,pose_2d,pose_3d}.rs
  motion/{ego_motion,residual_flow,change_energy}.rs
  regions/{proposal,descriptor,adjacency}.rs
  tracking/{assignment,track_state,occlusion}.rs
  units/merge.rs
  graph/mod.rs
  relations/mod.rs
  hierarchy/mod.rs
  factors/{model,objective,pdhg,baselines,synthetic,bench,diagnostics,complexity}.rs
  pipeline/{runner,snapshot,overlay,font}.rs
  evaluation/{scenarios,metrics,identity,grouping,report}.rs
  logging/{events,artifacts}.rs
tests/{input_contract,gate1_pipeline,gate2_tracking,identifiability}.rs
```
