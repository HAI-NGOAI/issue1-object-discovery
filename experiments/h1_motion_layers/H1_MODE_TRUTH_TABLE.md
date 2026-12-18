# Motion-mode ground truth per scenario, read from the code

## Definition adopted (recorded here, and every expected count below follows it)

A **mode** is a distinct velocity field present in the frame. The estimator assigns every pixel to
a component, so the static background is necessarily represented by one of them: it is 60-80% of the
frame. The background is therefore counted as a mode **when and only when its velocity differs from
every moving layer**. Two counts are reported for every scenario:

* **moving layers** - the number of distinct non-zero velocity fields. This is the "number of moving
  motions" and it is the count the physics cares about.
* **model components** - moving layers plus the static background, counted only when the background's
  velocity actually differs. This is the count the estimator's criterion must select, and it is what
  `gt_mode_count_whole_frame` computes.

Verified from the code, not assumed: `scenarios.rs` initialises `u` and `v` to zero and sets them
only inside bodies, so **the background is exactly static in every scenario, including H1-D1**. D1's
comment says "two depths under lateral camera motion" but no camera motion is rendered: the two
bodies translate at [-1.0, 0.0] while the background stays at zero. D1 therefore has two distinct
velocity fields, and the parent's hypothesis that its background moves with the bodies is not
supported by the code.

Source: `src/experiments/h1/scenarios.rs`, the `mode` and `vel` fields of each rendered body. This
table supersedes every earlier statement about how many motions a scenario contains.

| scenario | bodies | distinct `mode` ids | background velocity | moving layers | model components |
|---|---|---|---|---|---|
| H1-A | 1 | {1} | 0.0 (static) | **1** | **2** |
| H1-B1 | 2 | {1} | 0.0 (static) | **1** | **2** |
| H1-B2 | 2 | {1} | 0.0 (static) | **1** | **2** |
| H1-C | 3 parts of one body | {1, 2, 3} | 0.0 (static) | **3** | **4** |
| H1-D1 | 2 | {1} | 0.0 (static) | **1** | **2** |
| H1-D2 | 2 | {1, 2} | 0.0 (static) | **2** | **3** |
| H1-E | 1 | {1} | 0.0 (static) | **1** | **2** |

## What this corrects

* **H1-B1 is two physical bodies with one motion.** Both are rendered with `mode: 1` and
  `vel: [1.2, 0.0]`. Selecting one motion mode on H1-B1 is the correct answer, not a failure. The
  claim that B1 contains two bodies that move differently was wrong.
* **H1-B2 is also two bodies with one motion** (`mode: 1`, `vel: [1.0, 0.0]` for both), which
  contradicts the earlier description of it as two bodies with different motions.
* **H1-D1 is one motion** for both bodies plus the background, so the whole-frame reference is 2.
* **H1-C genuinely has three motion modes**, so the whole-frame reference is 4, not 3.
* **H1-D2 genuinely has two motion modes**, so the whole-frame reference is 3, not 2.

The earlier report that "H1-A expects 2 and the estimator matched it" stands, but the equivalent
statement for B1, B2 and D1 is that their references are 2 as well, and a single-component answer
on them is a failure of a different kind: not over-merging two motions, but failing to separate a
body from the static background.

## Consequences for the sigma blocker

`H1_SIGMA_BLOCKER.md` framed the problem as "two motions 3.01 px apart that the likelihood cannot
separate, ratio 1.88 against the within-cluster residual". Three things were wrong with that and
all three are withdrawn:

1. H1-B1 has one motion, so there were never two motions to separate there.
2. `flow_diagnostic::separation` forces exactly two clusters (k-means with c0 and c1 seeded from the
   minimum and maximum u-flow), so on a one-motion scene it splits noise in half. The 3.01 px
   separation and the 1.88 ratio are artifacts of a forced k=2 and must not be cited.
3. The diagnostic measured `FlowField::sigma`, which the per-pixel inference path never consumes:
   `from_flow` builds `variance = sigma0^2 + kappa * fb^2`. So 1.88 and 0.82 compared two different
   quantities, one of which inference does not use.

Fixed in this commit: the diagnostic now measures `sigma0^2 + kappa * fb^2`, the trajectory path
uses the same formula, and a regression test asserts they agree.

## Every H1 measurement before this fix is void

`scenarios.rs` evaluated the body texture at absolute image coordinates (`texture_offset(x, y)`),
so a body's interior was pixel-identical between frame 0 and frame 1 wherever the two masks
overlapped. The temporal gradient inside the body was zero, Lucas-Kanade correctly returned zero
flow, and it reported that zero with full confidence because the spatial gradient was strong.

Measured with `h1-motion-check`, before and after the fix (H1-A, seed 11, inside the body):

| | tracker on a synthetic translation | tracker on the rendered pair (mean) | tracker on the rendered pair (median) |
|---|---|---|---|
| before the fix | [1.58, 0.34] | [0.17, 0.08] | [0.00, 0.02] |
| after the fix | [1.58, 0.37] | [1.42, 0.42] | [1.43, 0.31] |

The rendered pair now recovers 0.89 of the declared [1.60, 0.40], against 0.11 before.

**Consequence: no number from any H1 run before this commit is carried forward.** Every mode count,
coverage, pair F1, object precision, sigma measurement and separation figure taken today was
measured on scenes whose body interiors did not move. They are preserved in `H1_RESULTS.md`,
`H1_VERDICT.md` and the dated sections of `H1_DEV_STATUS.md` as history, and they are void as
evidence.

Also corrected in the same pass: H1-E rendered a rigid translation (0.6 px per frame) while its
truth declared a spatially varying deformation, so the two disagreed; the truth now declares what is
rendered, and H1-E cannot test the flexible family until a real deformation renderer exists. H1-B2
renders both bodies with `texture: false`, so its interiors are flat colour plus noise and cannot
produce interior flow by construction; B2 must not be used as evidence about motion layers.
