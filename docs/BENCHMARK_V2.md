# Benchmark V2 (Stage 4)

Eight scenes, their ground truth, and the thresholds registered before any run.
This is Stage 4 of `ISSUE1_MASTER_CLOSURE.md`, and it is independent of the
Stage 0 EM corrections: it changes what is measured, not how the pipeline
computes.

**No confirmatory measurement has been run.** What exists is the scene set, the
ground truth, the registered thresholds and the checks that prove the three
agree.

## Why V2 exists

In V1 every body in every synthetic scene shared one global translation. Motion
could not separate bodies, so the separation capability was never actually
tested: 11 of the 12 scene-condition cells could not test discovery at all
(benchmark fault BEN-01 / D-1). Scenes 1, 2 and 3 fix that by giving bodies
their own motion, and scene 2 tests the opposite direction: two bodies that move
identically and are still two physical units.

V2 is a **new registration**. The V1 final split stays on record as executed
once, and no V1 number is re-labelled as if it had been measured on V2.

## How to generate and verify

```text
issue1 benchmark-v2 --action digest                 # the digest to register
issue1 benchmark-v2 --action verify-registration    # refuses on a generator change
issue1 benchmark-v2 --action generate               # all eight scenes, dev seed
issue1 benchmark-v2 --action generate --scene S7 --seed 2001
```

A dataset is written as `frames/frame_%04d.i1f`, `ground_truth/gt.json` and
`manifest.json`, the same layout V1 uses, so `input::decoder::load_stream`
reads it unchanged. The frames directory contains no ground truth.

`verify-registration` recomputes the digest of the generated scene set at the
registered dev seeds and compares it with `scene_set_digest` in
`configs/benchmark_v2_thresholds.toml`. If a generator changes, the run refuses
to start until the thresholds are re-registered.

## The eight scenes

| # | Scene | Capability | What it can test | What it cannot test, and why |
|---|---|---|---|---|
| S1 | Two separate bodies, different motion, one shared appearance | separation | Whether two spatially separate bodies with one shared appearance are reported as two units; whether grouping can use motion when appearance gives nothing | Contact or occlusion: the bodies never touch and never overlap. Part-whole structure: both bodies are single-part |
| S2 | Two separate bodies, identical motion, permanent gap | false-merge resistance | Whether two bodies that move identically and never touch are merged into one unit; the false-merge direction of the discovery claim | Separation by motion: the two motions are identical by design, so a method that separates them here did not use motion. No occlusion or contact |
| S3 | Two touching bodies, independent motion | contact is not membership | Whether contact is treated as membership; whether a motion discontinuity across a contact boundary is used | Separation by gap: there is no gap on any frame. Occlusion: one depth, neither hides the other |
| S4 | One articulated body (torso plus two limbs) | part-whole organisation | Whether one body with parts moving relative to each other stays one unit; whether the hierarchy records the parts under the body (truth supplied; scorer is Stage 7) | Discovery of several bodies: there is one body. Separation: the parts never detach |
| S5 | One deforming body | persistence through deformation | Whether identity survives a non-rigid outline change; whether a deforming body is fragmented or re-created on each shape change | Discovery: one body means merge-everything scores 1.000 by construction, which is why S5 is outside the discovery denominator (D-5). Multi-body grouping, identity across a gap |
| S6 | Camera motion with depth variation | camera motion vs world motion | Whether image motion is attributed to the camera at the right depth instead of to matter; whether two bodies at different depths stay separate under camera motion | Metric depth: the renderer records a depth layer, but the frames carry no depth channel, so a method cannot read depth directly. Occlusion, contact |
| S7 | One occluded body with a similar distractor | identity across occlusion | Whether identity across an occlusion is recovered from the pre-gap trajectory rather than from proximity; whether a similar-looking distractor takes the identity | Discovery over several bodies: the target, a similar distractor and a static occluder do not make a well-posed partition claim. Deformation: the bodies are rigid |
| S8 | Changing illumination and cast shadows | illumination change is not matter | Whether a cast shadow is reported as a body; whether a global brightness change creates or destroys units | Discovery: a partition claim would be dominated by the shadow class, so S8 is outside the discovery denominator. Occlusion: the shadow is drawn on the background only |

The same list, with the same reasons, is in `SceneId::can_test` /
`SceneId::cannot_test`, and `tests/benchmark_v2.rs` fails if this document stops
naming a scene or a capability.

## Ground truth

Every frame carries:

* `bodies[]` — one entry per **physical unit**: `id`, kind, colour, visible
  centroid, bounds, depth, world velocity, **measured image velocity** (from the
  visible centroid difference), `camera_induced`, `area`, `visible`, a
  visibility-correct RLE mask, and the part ids drawn for it.
* `parts[]` — the same for each part of an articulated body.
* `shadow_mask_rle`, `shadow_area` — pixels in shadow that no body covers. A
  shadow is never a body.
* `contacts[]` — per body pair, the number of pixels inside both silhouettes,
  measured from the silhouettes rather than asserted by the scene code.
* `illumination`, `camera` — the global gain and the camera state for the frame.

Every sequence carries `gap_events[]` (each visibility gap of each body, with the
nearest other body at the **exit** frame and at the **entry** frame, and whether
that body was moving the same way), `parent_links[]` for articulated bodies,
`shadow_body_ids[]` and the background depth.

`V2SequenceGt::as_v1_frames()` converts to the V1 `FrameGt` shape, so the
existing evaluator scorers (`score_identity`, `score_reappearance`,
`score_partition`) run on a V2 dataset without a second implementation.

Ground truth lives in `src/evaluation/benchmark_v2/` only. `tests/benchmark_v2_leakage.rs`
fails if any inference module refers to it, and if `pipeline/runner.rs` starts
mentioning masks or ground truth.

## Metrics

**Balanced pair F1 (D-2), the registered discovery metric.** V1's pair F1 is
dominated by a label-imbalance constant: merge-everything scores
`2·same / (2·same + cross)`, which depends only on the object size ratio and
reaches 1.000 when one object has a single track. The registered metric is a
separation F1 averaged over object pairs: for each pair of objects, cross pairs
placed in different groups are `tp`, cross pairs merged are `fn`, and
within-object pairs split are `fp`; `F1_ij = 2·tp / (2·tp + fp + fn)`, and the
balanced F1 is the mean over pairs. Merge-everything scores 0 whatever the
sizes. V1-style pair F1 and merge-everything F1 are still reported as columns so
the change is auditable.

> Section 4.2 of the master file states the same formula but describes `tp` and
> `fp` with the same set of pairs ("put in same group"), which cannot both hold.
> The implementation takes the reading that fixes the defect the section names:
> merging everything must not score well. This is the one place where the
> master file's text and the code disagree, and it is recorded here rather than
> silently resolved.

Beside it: ARI (chance-corrected, so over-segmentation cannot hide), the false
merge rate, the false split rate, and VI. Identity reuses the existing
reappearance scorer; persistence uses identity switches and the coverage of the
largest track; S8 uses the shadow-false-body rate.

## Discovery denominator (D-5)

Discovery is **5 of 5: S1, S2, S3, S4 and S6**. S5 stays for tracking and
identity but leaves the discovery denominator: with one body, merge-everything
scores 1.000 by construction, which is the same reason V1's S5 was a bad
denominator. S7 and S8 are outside it for their own reasons, recorded in the
thresholds file. `BenchmarkV2Thresholds::validate` rejects any other set.

## Replication and power (D-6)

Three seeds is the development minimum, not a sufficient number. The registered
confirmatory set is **24 seeds per scene**:

```text
n = (z_(1-alpha/2) + z_(1-power))^2 * sigma^2 / delta^2
  = (1.96 + 1.28)^2 * 0.15^2 / 0.10^2 = 23.62  ->  24
```

with `alpha = 0.05`, power 0.80, `delta = 0.10` on balanced pair F1 and
`sigma = 0.15`. Results are reported as median and full range, never as the mean
alone, and Holm-Bonferroni controls the family of eight scene claims. Seeds are
disjoint from every V1 split, and the loader rejects a V2 seed that appears in
the V1 final split.

## Which V1 verdicts become testable under V2

| Capability | V1 verdict | Under V2 | Why, and what still blocks it |
|---|---|---|---|
| A-1 Temporal tracking | NO-GO (pair F1 below merge-everything in 0 of 6 scenes) | **Testable** | In V1 merge-everything was often right by construction, so the comparison could not separate a tracker from a merger. S1, S2, S3 and S6 give it a baseline that is wrong, and balanced pair F1 removes the size-ratio constant |
| A-2 Occlusion identity | NO-GO (n = 1 event) | **Testable** | S7 has five interior gaps per run, three or more seeds' worth of events, and a distractor sitting where the target was last seen (D-3, D-7). The registered threshold is a rate with a CI, not one event |
| A-3 Physical-unit discovery | NO-GO (11 of 12 cells could not test it) | **Testable** | Five discovery scenes, each with a partition that is well posed and a baseline that is not trivially right. This is the fault BEN-01 was |
| A-4 Hierarchical organisation | Unmeasured | **Partly** | S4 supplies parent/child truth (torso 1 → limbs 2, 3) and S1/S2/S3/S6 supply the flat negative cases. The parent-link scorer is Stage 7 work; until it exists the verdict stays unmeasured, not passed |
| A-5 Shared-factor recovery | NO-GO (rejects the true positive) | **Still untestable** | It needs the B-29 ground-truth-entity control (Stage 6.1) before any factor verdict can be attributed. V2 supplies the contrast cells (S2: one shared cause, two bodies; S4: one body, parts carried together) but does not settle the question |
| A-6 Overall Issue 1 | NO-GO | **No** | It is the conjunction of the above |

## What V2 still cannot test

* **Three dimensions.** It is a 2.5-D renderer: no out-of-plane rotation, no
  curved-surface occlusion, no perspective foreshortening of a body's own shape.
* **Depth from pixels.** Depth exists only in the ground truth. S6 can test
  whether motion is *attributed* to the camera and whether a system abstains; it
  cannot test depth estimation.
* **Photorealism.** Gaussian noise and a procedural background only: no motion
  blur, no sensor model, no compression artefacts.
* **Multi-body deformation.** S5 is one body.
* **Static multi-object scenes.** Every scene has motion, so discovery from
  appearance alone is not covered.
* **Long-horizon identity.** S7 gaps are about five frames. Nothing here says
  anything about dormancy over hundreds of frames.
* **Natural articulation.** Limbs are capsules on pivots: no joints, no skin, no
  cloth, no fluids.
* **The reverse hierarchy case.** S4 tests that parts do not split a unit; it
  does not test a chain of moving parents (a limb on a limb).

## Notes worth knowing before a run

* **S7's trap is 17 px wide.** The distractor passes the target's last-seen
  position about one body diameter away, moving the same way. A tracker whose
  reassociation gate is narrower than that is not exposed to it, and that must
  be reported as a property of the tracker rather than counted as a pass.
* **S7's target transits.** It disappears on one side of the bar and returns on
  the other, so a tracker that insists on constant velocity through the gap will
  lose it. That is deliberate: the scene is about identity, not extrapolation.
* **S6 allows abstention.** The registered failure is a *confident*
  independent-motion claim on a body that is static in the world. Abstaining is
  not a failure, and it must be reported as abstention.
* **S3 measures contact, it does not assert it.** The contact area comes from
  the two silhouettes, so a change to the geometry that separates the bodies
  shows up as a lost contact rather than as a silently wrong scene.
* **S8's shadows fall on the background only.** A shadow cast onto another body
  is not modelled.

## Files

| Path | What it is |
|---|---|
| `src/evaluation/benchmark_v2/mod.rs` | Scene ids, ground-truth types, rendering, dataset writing, the scene-set digest |
| `src/evaluation/benchmark_v2/scenes.rs` | The eight scene plans |
| `src/evaluation/benchmark_v2/render.rs` | Depth-ordered renderer, visibility-correct masks, shadows |
| `src/evaluation/benchmark_v2/geometry.rs` | Ellipse, capsule, deforming blob |
| `src/evaluation/benchmark_v2/camera.rs` | Pan, dolly and zoom projection |
| `src/evaluation/benchmark_v2/config.rs` | Scene-set and threshold configs, with validation |
| `src/evaluation/benchmark_v2/pair_f1.rs` | Balanced pair F1 and the baselines reported beside it |
| `configs/benchmark_v2.toml` | The registered scene set |
| `configs/benchmark_v2_thresholds.toml` | The registered thresholds, seeds, power and denominators |
| `tests/benchmark_v2.rs` | Registration, ground-truth and layout guards |
| `tests/benchmark_v2_leakage.rs` | Proves ground truth is not reachable from inference |
