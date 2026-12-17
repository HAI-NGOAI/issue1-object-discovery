# Issue 1 — raw-sensory candidate-unit discovery (Gate 1 + Gate 2 core)

Rust implementation of the first two gates of the Issue 1 design: a raw-frame
ingestion and classical-vision foundation (Gate 1), plus region tracks, change
energy and a sparse candidate graph (core of Gate 2). It is not a semantic
object detector and it makes no claim to have solved object discovery.

Everything in the perception path is implemented in pure Rust: no OpenCV, no
pretrained model, no detector, no segmentation network, no VLM, no LLM, no
external inference service. The learner receives raw frames only.

## What is implemented

| Stage | Module | Status |
|---|---|---|
| Typed sensory records, `.i1f` container, PNG stills, reproducible input hash | `src/input/` | implemented |
| Strict stream validation (geometry, stride, timestamps, gaps, depth, colour space) | `src/input/validation.rs` | implemented |
| Working-scale reduction with recorded resolution loss | `src/vision/image_ops.rs` | implemented |
| SLIC-style deterministic over-segmentation + boundary-penalty energy + grid alternative | `src/vision/oversegmentation.rs` | implemented |
| Shi–Tomasi feature points with spatial spread cap | `src/vision/feature_points.rs` | implemented |
| Pyramidal sparse Lucas–Kanade flow, forward–backward and cell-consistency rejection | `src/vision/optical_flow.rs` | implemented |
| RANSAC affine and homography, explicit model selection | `src/motion/ego_motion.rs`, `src/geometry/pose_2d.rs` | implemented |
| Residual flow retained with per-point uncertainty | `src/motion/residual_flow.rs` | implemented |
| Region descriptors, bounded assignment, split/merge/occlusion, identity hypotheses | `src/regions/`, `src/tracking/` | implemented |
| Change energy with a documented predictor and a no-history baseline | `src/motion/change_energy.rs` | implemented |
| Sparse candidate graph with `q_max` / `d_nonloc` / `d_total` caps and recall accounting | `src/graph/` | implemented |
| S1 synthetic renderer with ground truth outside the learner path | `src/evaluation/scenarios.rs` | implemented (S1 only) |
| Versioned JSON snapshot per window, PNG overlay, run manifest | `src/pipeline/` | implemented |
| Common-factor (low-rank) separation | — | **not implemented** (Gate 3) |
| Relation hypotheses, hierarchy/MDL, beam search | — | **not implemented** (Gate 4) |
| Interventions, 2×2 design, `J = C·B_all` | — | **not implemented** (Gate 3) |
| Scenarios S2–S6, baselines/ablations, final-test splits | — | **not implemented** (Gate 5) |

`docs/FACTOR_SOLVER_DECISION.md` and the other documents in `docs/` are
deliberate placeholders: they record what is still open rather than pretending a
decision was taken.

## Build and test

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release          # rustc 1.100.1, edition 2021, Cargo.lock committed
cargo test                     # 154 tests
cargo clippy --all-targets     # optional
```

Dependencies are pinned exactly in `Cargo.toml` and locked in `Cargo.lock`:
`nalgebra` (small dense linear algebra), `serde`/`serde_json`/`toml`
(configuration and output), `image` (PNG write/read, `png` feature only),
`rayon` (order-preserving per-region parallelism), `clap` (CLI), `anyhow` and
`thiserror` (errors). Random numbers come from an in-crate splitmix64 generator
so the bit stream cannot drift with a dependency update.

## Commands

```bash
# 1. render the S1 dataset: frames/ and a separate ground_truth/
./target/release/issue1 render-s1 \
    --out artifacts/s1_demo/dataset --config configs/default.toml

# 2. validate a stream (exit code 2 on any error-severity issue)
./target/release/issue1 validate-input \
    --input artifacts/s1_demo/dataset/frames --config configs/default.toml

# 3. run the pipeline: snapshots/, overlays/, logs/, run_manifest.json
./target/release/issue1 run \
    --input artifacts/s1_demo/dataset/frames \
    --config configs/default.toml \
    --output artifacts/s1_demo/run

# 4. diagnostic benchmark over several S1 seeds (ground truth is read only after
#    the predictions have been written)
./target/release/issue1 benchmark \
    --config configs/benchmark.toml --output artifacts/benchmark --seeds 3
```

Configuration: `configs/default.toml`, `configs/dev.toml` (smaller working
scale, four-frame windows, a small independent jitter to test the split case),
`configs/benchmark.toml` (more regions, more RANSAC iterations, 36 frames).
Every threshold, weight and cap lives in these files; no stage carries its own
numeric constant, and `Config::validate` rejects configurations that would make
a stage degenerate.

## Input format

`.i1f` is a little-endian container written by the renderer and by
`encode_packet`. Layout (see `src/input/decoder.rs` for the authoritative
version):

```text
"I1F1" | version u16 | flags u16 | sequence u64 | timestamp_ns u64
       | width u32 | height u32 | colour_space u8 | stride_bytes u32 | pixel_len u32
       | pixels[pixel_len]
depth   (flags & 1): width u32 | height u32 | unit_scale f32 (NaN = none)
       | has_validity u8 | values_len u32 | validity_len u32 | values f32[] | validity u8[]
actions (flags & 2): count u32 | { ts u64, kind u8, support, magnitude, duration, source u8, confirmed u8 }[]
```

`png`/`jpg` stills are also accepted and become a one-frame stream. A directory
is decoded in lexicographic filename order, which the renderer zero-pads.

The input hash is FNV-1a 128 over a length-prefixed canonical encoding of every
field the learner can observe (sequence, timestamp, geometry, pixels, depth,
actions). It is a reproducibility checksum, not a cryptographic digest.

## Output schema

One `WindowSnapshot` per `output.window_frames` frames (`snapshots/window_NNNN.json`,
also appended to `snapshots.jsonl`), one PNG per window (`overlays/window_NNNN.png`),
a JSONL stage log (`logs/events.jsonl`), and one `run_manifest.json` holding the
config text and hash, git commit, input hash, machine description, per-stage
timings, peak RSS and the artifact list.

`schema_version` is `issue1.snapshot.v1`. Each snapshot carries the
segmentation energy (data term and boundary term separately, with edge counts),
the alternative-proposal comparison, the feature set, flow statistics,
ego-motion fits with their selection reason, residual-flow statistics, region
records, track records with split/merge/occlusion/identity hypotheses, change
energy per track, graph diagnostics and ambiguity sets. `content_hash` is the
hash of the snapshot with timings zeroed: two runs on the same input and config
must agree on it.

The overlay draws region boundaries coloured by owning track, tracked points,
coherent residual-flow arrows (scaled by `output.overlay_flow_scale`), a track
number at each region centroid, a cross at the predicted centroid of occluded
tracks, and a colour strip along the top whose colours are the track colours.

## Design decisions that are easy to get wrong

- **Image motion is not a pose.** An affine map or a homography is reported as
  an image-plane model (`image_plane_only: true`) and `geometry::pose_3d`
  returns `not_available` for every such model. `se3_from_calibrated_depth`
  exists so the boundary is testable; it reports
  `not_implemented_in_this_milestone` even when metric depth is present.
- **The boundary penalty is a real function of the labels.** `E(z)` is the SLIC
  data term plus `lambda_b * sum over 4-neighbour pixel pairs with different
  labels of w_pq`; both terms and the edge counts are logged, and the boundary
  term is zero for a single-label map.
- **Region boundaries are provisional.** Nothing downstream treats a
  superpixel as an object, and the tracker may split and merge across them.
- **Caps are visible.** Region caps, feature caps, assignment truncation and
  graph degree caps each record what they discarded; the graph's `recall_note`
  states that candidate recall lost to those caps is not measured against
  ground truth in this milestone.
- **Ambiguity is preserved.** When two continuations explain a track within
  `tracking.ambiguity_margin`, the track becomes `unresolved` and keeps both
  hypotheses. Two occluded tracks that both explain a reappearing region become
  two parents of an unresolved track instead of a guess.
- **Correlation is not causation.** Graph edges carry
  `causal_status: "not_causal_evidence"` and a `heuristic_score`, never a
  probability. A zero-lag association is labelled a shared-factor candidate,
  which is exactly what a shared platform looks like.

## Scenario S1

Two separate units on one platform, sharing one velocity, over a procedural
background, rendered at 3× and box-downsampled. Randomised per seed: unit
radii, gaps, colours, platform colour, background gradient and blobs. Ground
truth (unit masks, platform mask, velocities) is written to
`ground_truth/gt.json`; `pipeline::runner` has no parameter through which it
could be reached, and `tests/gate1_pipeline.rs` deletes the ground-truth
directory and checks that every snapshot content hash is unchanged.

## Measured S1 result (this machine, release build)

`artifacts/s1_demo/run`, 24 frames at 160×120, `configs/default.toml`:

- 140 regions per frame (target 140, cap 400 not reached), 23 tiny components
  merged by the connectivity repair, region areas 64–199 px.
- Energy per frame: data term 135562, boundary term 1599 over 3271 boundary
  pixel edges of 38120 (mean boundary weight 0.81).
- Boundary alignment: SLIC 0.0134 mean gradient on boundary pixels vs grid
  0.0045 (diagnostic comparison only).
- 37 feature points, 31 tracked successfully, 4 rejected as RANSAC outliers,
  median flow 1.57 px/frame.
- Ego-motion: affine, 31/35 inliers, RMS 0.378 px, translation at the image
  centre 1.604 px (the platform's shared velocity; the renderer's value is 1.7).
- Residual flow: mean magnitude 0.196 px, p95 0.50 px, 0 coherent points above
  the configured 0.35 px threshold with the measured 0.82 px uncertainty.
- 140 tracks, all `active`, no split or merge events, 140 change records with
  `linear_extrapolation` as the predictor, 34% of frames where the predictor
  beat the no-history baseline.
- Graph: 140 nodes, 256 local edges, 135 non-local edges retained, 1564
  non-local candidates dropped by the degree caps, probe coverage 100% of the
  `q_max` budget.
- 789 ms total for 24 frames (segmentation 302 ms, tracking 178 ms, flow 74 ms,
  ego-motion 60 ms, overlay 47 ms), 30.4 frames/s, peak RSS 15 MB, single core.

These are diagnostics. No pass/fail threshold has been registered for this
milestone, so nothing here is an acceptance decision.

## Known limitations

- Feature density is low on smooth synthetic backgrounds (37 points on a
  160×120 frame), so the residual flow field is sparse and a slowly moving
  background can be under-sampled.
- The dominant image motion wins the RANSAC consensus. In S1 the platform's
  motion explains most points, so the background appears as the residual
  outlier set; that is reported, not resolved.
- The change-energy series is short (one sample per frame) and the graph needs
  `graph.min_series_len` samples before it proposes non-local edges, so early
  windows have local edges only.
- No factor solver, no relation hypotheses, no hierarchy, no interventions, no
  baselines, no validation/final splits, no multi-scenario benchmark.
- Only S1 is rendered. S2–S6 do not exist yet.
- `cargo bench` is not set up; timings come from the run manifest.

## Repository layout

```text
Cargo.toml  Cargo.lock  rust-toolchain.toml  README.md
configs/{default,dev,benchmark}.toml
src/
  main.rs  lib.rs  config.rs  hash.rs  rng.rs
  input/{frame,decoder,validation}.rs
  vision/{image_ops,oversegmentation,feature_points,optical_flow}.rs
  geometry/{camera,image_transform,pose_2d,pose_3d}.rs
  motion/{ego_motion,residual_flow,change_energy}.rs
  regions/{proposal,descriptor,adjacency}.rs
  tracking/{assignment,track_state,occlusion}.rs
  graph/mod.rs
  pipeline/{runner,snapshot,overlay}.rs
  evaluation/{scenarios,metrics,report}.rs
  logging/{events,artifacts}.rs
tests/{input_contract,gate1_pipeline,gate2_tracking,identifiability}.rs
docs/{FACTOR_SOLVER_DECISION,PARAMETER_CALIBRATION,DATA_PROTOCOL,FAILURE_MODES}.md
artifacts/s1_demo/{dataset,run}/     # output of the demo commands above
```
