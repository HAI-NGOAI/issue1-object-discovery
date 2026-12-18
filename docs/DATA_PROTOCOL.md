# DATA_PROTOCOL.md — status: PARTIAL

## What exists

`issue1 render-s1` writes one dataset:

```text
<dir>/frames/frame_NNNN.i1f        # learner input
<dir>/ground_truth/gt.json         # evaluator only: unit and platform masks (RLE), ids, velocities
<dir>/manifest.json                # scene parameters, seed, paths
```

The learner path (`issue1 run`) takes a frames path. It has no parameter for
ground truth, and `tests/gate1_pipeline.rs` deletes the ground-truth directory
and confirms every snapshot `content_hash` is unchanged.

The renderer is deterministic given the seed: scene geometry, colours, platform
colour, background gradient and blobs, and sensor noise all derive from the
configured seed through the in-crate generator.

## What does not exist yet

- **Splits.** There is one seed per run. Development/validation/final seeds are
  not separated, and no combination is held out. `issue1 benchmark --seeds N`
  varies the seed but that is not a held-out final set.
- **Scenario coverage.** Only S1 is rendered. S2 (articulated), S3 (contact),
  S4 (occlusion and reappearance), S5 (deformation) and S6 (common cause with
  illumination and shadow variants) are not implemented.
- **Baselines and ablations.** Over-segmentation only, flow clustering only,
  tracking plus appearance, motion without factor separation, and the
  no-ambiguity diagnostic ablation are not implemented.
- **Label hiding beyond the directory boundary.** Ground truth is in a separate
  directory and is never read by the learner, but there is no separate process
  or encryption boundary. For a real final test, the evaluator should run in a
  separate process with the labels mounted only after predictions are stored.

## Reproducibility

Every run records: config text and hash, git commit (or the reason it is
unavailable), input hash over all observable frame bytes, machine description,
per-stage timings, peak RSS and the artifact list. Snapshot `content_hash`
excludes wall-clock timings, so two runs on the same input and config are
directly comparable.
