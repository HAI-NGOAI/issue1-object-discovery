# Architecture: the implemented data flow

This describes what the code does today, not what it was meant to do.

```
raw .i1f frames (RGB, no ground truth)
  │
  ├─ input contract ──────────────── validates packets, timestamps, dimensions
  │
  ├─ segmentation ─────────────────── colour/gradient regions at working scale
  │     └─ alternative segmentation kept as a second hypothesis
  │
  ├─ features ─────────────────────── per-region descriptors: area, centroid, bbox,
  │                                   mean RGB, colour std, perimeter, compactness,
  │                                   aspect, residual statistics, visibility
  │
  ├─ ego motion ───────────────────── global image motion model
  │
  ├─ residual flow ────────────────── per-point camera-compensated residual, and
  │     └─ boundary_residuals ─────── per shared boundary: across-normal difference,
  │                                   both side means, combined uncertainty
  │
  ├─ tracking ─────────────────────── association over region tracks
  │     ├─ cost: overlap, residual, shape, appearance, time, predicted position
  │     ├─ gates: motion consistency (position AND size), dormant predicted-position
  │     ├─ occlusion: coverage evidence, merges recorded with their target
  │     └─ ambiguity: alternative assignments kept as hypotheses on the track
  │
  ├─ relations ────────────────────── motion groups by residual, then per-pair families
  │                                   (shared factor, coupled, independent, hierarchy)
  │
  ├─ hierarchy ────────────────────── beam search over merges with a structure/dynamics
  │                                   coding cost, ambiguity sets retained
  │
  ├─ trajectories ─────────────────── per-track history with separate channels
  │
  ├─ discovery ────────────────────── pairwise evidence, competing partitions,
  │     │                             correlation-clustering objective, abstention
  │     └─ boundary_graph_merge ───── Felzenszwalb-Huttenlocher merge on aggregated
  │                                   boundary strength
  │
  ├─ factors/absolute ─────────────── per-entity gain and delay against a leave-one-out
  │                                   latent, held-out validation, four verdicts
  │
  └─ snapshot / artifacts ─────────── per-window JSON, overlays, run manifest, and a
                                      final window carrying relations, hierarchy,
                                      factor record and trajectory summary
```

## Where the evaluator lives

`src/evaluation/` reads ground-truth masks and is never called from the inference path:
scenario renderers, identity scoring, reappearance scoring, grouping metrics (pair F1, ARI,
VI), and the benchmark suite. Ground truth reaches only these.

## Configuration

Every threshold and bound lives in versioned TOML under `configs/` (`default.toml`,
`dev.toml`, `benchmark.toml`, `split_dev.toml`, `split_val.toml`, `split_final.toml`). No
threshold is hard-coded in a module. The split configs differ only in scene seeds.
