# DAVIS 2017 validation: diagnostic run on real video

**This is diagnostic evidence about whether anything transfers. It is not a substitute for
the six controlled scenarios and it is not a basis for any GO.**

## What was run

* Dataset: DAVIS 2017 **validation** split (train/val 480p archive from davischallenge.org).
  Test-Dev was not used; its masks are not public.
* Sequences: `bear` (82 frames), `camel` (90), `boat` (75). Three of the thirty validation
  sequences, chosen arbitrarily and not tuned.
* Frames were decoded with ffmpeg and downscaled **480p -> 240x180** (nearest-neighbour scale,
  RGB24), then written into the project's own `.i1f` container. Working resolution is therefore
  240x180, four times the pixel count of the synthetic scenes (160x120).
* The system ran **unchanged**: `issue1 run --config configs/default.toml`. No retuning, no new
  thresholds, no scene-specific logic.
* Masks were read only by a Python evaluator script outside the binary. The learner path never
  received them: the pipeline consumed `.i1f` frames only. Per-pixel region labels were dumped
  under `ISSUE1_DUMP_LABELS=1`, which writes `labels_window_*.bin` for the evaluator and is off
  by default.

## Results, last window of each sequence

**Data: DAVIS 2017 validation, three sequences, last window of each. No split, no seeds: these
are fixed real videos, not a seed set.** **ARI here is pixel ARI, over all pixels, computed by
the evaluator script; it is not the track ARI reported in `docs/TEST_AND_BENCHMARK_REPORT.md`
and the two are never compared.** **Precision 1.000 in this table is an artifact of background
exclusion plus DAVIS annotating salient objects only (see the caveats below); it does not mean
the system merges correctly.**

| Sequence | annotated objects | regions | tracks | regions on the annotated object | ARI | VI (bits) | pair F1 | precision | recall |
|---|---|---|---|---|---|---|---|---|---|
| bear | 1 | 174 | 264 | 36 | 0.0036 | 6.743 | 0.108 | 1.000 | 0.057 |
| camel | 1 | 211 | 327 | 37 | 0.0017 | 7.087 | 0.126 | 1.000 | 0.067 |
| boat | 1 | 160 | 233 | 32 | 0.0012 | 7.005 | 0.155 | 1.000 | 0.084 |

Unit analysis verdict on all three: `unresolved`, with no unit selected.

Runtime: about 0.45 s per frame at 240x180 including overlay rendering.

## Reading it

* **The segmentation does not respect object boundaries.** One annotated object is covered by
  32-37 separate regions, and pixel ARI against the annotation is 0.001-0.004, i.e.
  indistinguishable from chance. The synthetic scenes showed the same fragmentation at smaller
  scale; on real video it is worse.
* **Precision 1.000 with recall 0.06-0.08** is the signature of a system that never merges
  anything: it makes no false merges because it makes almost no merges at all.
* **The unit stage does not rescue it.** Every sequence returns `unresolved` with nothing
  selected, so the pipeline does not commit to a wrong answer, but it also does not produce a
  unit.

## Caveats that must travel with these numbers

* **DAVIS annotates salient objects only.** Pixels the system labels as regions but DAVIS does
  not annotate are scored as neither true nor false here: pair metrics exclude background pairs,
  which is why precision stays at 1.000. This flatters the system on precision and does not
  penalise its extra unannotated regions at all. ARI and VI are computed over all pixels and do
  penalise the extra regions, which is why they are the numbers to read.
* **Downscaling.** 480p -> 240x180 halves each dimension. Small structures are lost and region
  counts would differ at native resolution.
* **Three sequences, one object each.** These three are single-object sequences; multi-object
  DAVIS sequences would test merges across objects, which these cannot.
* The mask value reported per sequence is the annotation's own label id, not an object count.

## What this does and does not change

It does not change any verdict in `docs/VERDICTS.md`: those rest on the controlled scenarios
with registered thresholds. It does strengthen the single most important negative finding: the
fragmentation is not an artefact of the synthetic renderer, and no stage assembles the fragments
into a unit on real video either.
