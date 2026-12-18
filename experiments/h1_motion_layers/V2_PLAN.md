# v2 representation reset: Stage A gate

Written before any Stage A implementation. The OWL specification referenced by the outside review is
not in this tree; the only definition available is the one in the review message
(`t_hat = (L*e_r - e_r x omega) / sqrt(L^2 + omega^2)` from de-rotated flow). That is recorded as a
gap: if the specification contains anything beyond that formula, it has not been seen here.

## CR: does the flow inside the bodies carry looming or rotation at all?

`h1-owl-check`, dev seed 11. `L` is the divergence of the flow field and `omega` its curl, both by
central differences with a +-1 px stencil (one-sided at the frame border). "Interior" means body
pixels whose whole 5x5 neighbourhood belongs to the same object, so a derivative never straddles the
silhouette.

| scenario | condition | interior pixels | fraction with L^2+omega^2 > 1e-6 | max abs L | max abs omega |
|---|---|---|---|---|---|
| H1-A | oracle | 1680 | **0.000** | **0.0000** | **0.0000** |
| H1-A | estimated | 1680 | 0.967 | 2.5218 | 1.4641 |
| H1-D2 | oracle | 1852 | **0.000** | **0.0000** | **0.0000** |
| H1-D2 | estimated | 1852 | 0.917 | 0.8438 | 1.0853 |

Over the whole body mask, including the boundary ring, the oracle shows a nonzero fraction of 0.071
(H1-A) and 0.091 (H1-D2), with max abs L of exactly 2.500. Those are the silhouette pixels, where the
finite difference crosses a 4 px flow step and divides by a 2 px stencil: an artefact of the
stencil, not looming in the body.

**The gate fails.** With the true flow, `L = 0` and `omega = 0` in every interior body pixel of both
scenarios, so `L^2 + omega^2 = 0`, `t_hat` is 0/0 and every point is invalid. The estimated field's
nonzero values (0.917-0.967 of interior pixels) are estimation noise, not looming: they would give
`t_hat` a spurious direction per pixel, which is worse than an undefined one.

Stage A therefore cannot run on these scenes. The cause is the renderer, not OWL: a body translating
at constant image velocity with no scale change and no rotation produces a flow field whose spatial
derivatives vanish by construction. OWL consumes perspective and depth change that these scenes do
not contain.

## CS: what H1-D2 actually renders

The v2 acceptance row says OWL separates the two velocities in H1-D2, described as parallax. In
`scenarios.rs` H1-D2 is a static scene under camera motion, and under true parallax both bodies are
static in the world and share the same `t_hat` exactly: their image velocities differ because of
depth, not direction, so any separation would have to come from the looming magnitude rather than
from the direction.

What is actually rendered is two bodies translating at different image velocities against a static
background. That is a scene OWL would separate, but it is not the scene the scenario is documented
as. The acceptance row describes the rendered scene, not the documented one, and the two should be
reconciled before any OWL result is quoted against it.

## Status

Stage A: not built, gate failed. Stages B, C and D: not started. The affine path stays in the tree,
renamed `legacy_affine` and marked superseded, with `b942bfb` as the last valid affine-path result.

## CV: the gate result, recorded as a finding about the scenes

The OWL gate is closed on the H1 scenes, and the reason is the renderer rather than the
representation:

* With the true flow, `L^2 + omega^2` is **exactly zero** in every interior body pixel of both H1-A
  (1680 px) and H1-D2 (1852 px): max abs L = 0.0000, max abs omega = 0.0000, fraction above 1e-6 =
  0.000.
* The estimated field's non-zero values (fraction 0.917-0.967, max abs L 2.5218) are **estimation
  noise**, not looming. Feeding them to `t_hat` would give a spurious per-pixel direction, which is
  worse than an undefined one.
* The 2.52 maximum over the whole body mask is the silhouette artefact: a 4 px flow step divided by
  a 2 px central-difference stencil at the boundary ring, and it appears only there (oracle fraction
  above threshold over the full mask is 0.071 for H1-A and 0.091 for H1-D2).

**Any future OWL claim measured on H1 scenes is void until the renderer carries perspective and
depth.** That is a statement about the scenes, not about OWL: the operator needs a flow field whose
spatial derivatives are non-zero inside a surface, and a rigid image-plane translation produces none.

## CW: the Stage C falsification test (prepared, not run)

This is a **prerequisite for Stage C, not a follow-up to it.** It decides whether the new
representation fixes Issue 2 or merely reproduces it under a different name.

The concern: a cluster with a rigid transform including rotation produces the velocity field
`v = omega x r + t`, which is **linear in position**. A single rotating cluster can therefore absorb
two bodies moving at different velocities exactly as one affine absorbed them, and rigidity would be
no protection at all. If that is what happens, the separation in GenMatter must be coming from the
cluster's spatial Gaussian - `mu_k` and `Sigma_k` keeping its points spatially compact - and not from
rigidity.

The test, to be run before Stage C is built:

1. Fit **one** cluster, with rotation allowed, to H1-D2's two bodies (oracle and estimated flow).
2. Report the fitted rotation `omega`, the fitted `mu_k` and `Sigma_k`, and the spatial extent that
   `Sigma_k` implies against the separation of the two bodies.
3. Fit **two** clusters to the same data and report the likelihood penalty of the one-cluster
   explanation (BIC or the same evidence standard used elsewhere, registered before the run).
4. State the verdict in one line: if one rotating cluster explains both bodies at acceptable cost,
   **Issue 2 survives the representation reset** and that is known before Stages B and D are built.

Pre-registered interpretation, so the outcome is not decided after the numbers:

* One cluster wins on the evidence criterion -> gradient absorption is a property of any
  linear-in-position motion model, rigidity does not fix it, and the reset cannot be justified on
  Issue 2 grounds.
* Two clusters win, and the one-cluster fit's `Sigma_k` is wide enough to span both bodies -> the
  separation is coming from the spatial Gaussian rather than from rigidity, which must be stated as
  the mechanism in the Stage C write-up.
* Two clusters win and the one-cluster fit's `Sigma_k` stays compact -> rigidity plus locality does
  fix Issue 2, and that is the result Stage C should then be built on.

No code has been written for this test.

## CX: Issue 13 — the scenes lack perspective and depth, so OWL is not testable on them

Recorded as a scene defect of the same family as Issue 3 (the renderer cannot rotate a body) and
Issue 10 (flat surfaces), not as an OWL failure: the hypothesis was never tested.

| scenario | interior body pixels | fraction with L^2+omega^2 > 1e-6 (truth flow) | max abs L | max abs omega |
|---|---|---|---|---|
| H1-A | 1680 | 0.000 | 0.0000 | 0.0000 |
| H1-D2 | 1852 | 0.000 | 0.0000 | 0.0000 |

Benchmark V2 list gains one entry: **a perspective/depth scene with looming**, for OWL later. It must
render a surface approaching the camera (scale change) or a camera translating in depth, so that the
flow field has non-zero divergence inside a surface. Until then OWL has no signal to consume.

**H1-D2 description/render contradiction.** H1-D2 is documented as parallax, a static scene under
camera motion. It is rendered as two bodies translating at different image velocities against a
static background. The **render is the reference** for every number measured so far, because the
numbers were measured on it; the documentation is what needs correcting. Any future claim about
"parallax" on H1-D2 must be made against a re-rendered scene, not the current one.

## CY: representation decision

Option 2. Stage B uses particles from local flow plus the calibrated uncertainty, with
`t_hat = None` until a perspective scene exists. Stage C is the hierarchical particle-to-cluster
generative model with a rigid transform plus a spatial Gaussian, inferred by blocked Gibbs. OWL is
deferred, not abandoned: it becomes an additional channel once Issue 13 is fixed.

## CZ: Defense 2, the rotation significance test

Accept rotation only when `curl^2 / sigma_curl^2 > chi^2 = 5.991` (the registered 95%, 2 dof
threshold), with `sigma_curl` derived from the calibrated flow sigma (measured 1.22-1.41x the actual
error) rather than a new free parameter. On these scenes the renderer produces no rotation, so curl
inside bodies is zero on truth flow, the test rejects rotation, `theta_dot = 0`, and the absorption
path is closed. The curl statistic is reported per cluster.

## DA: Defense 1 must be measured, not assumed

A cluster's `Sigma_k` is estimated from its assigned particles and can inflate until it spans two
bodies. For the one-cluster fit on H1-D2 the plan requires the fitted `Sigma_k` and the spatial
extent it implies, reported against the 60 px body separation.

## DB: Test R, registered before running

Two bodies whose velocity difference is **perpendicular** to their separation vector: the only
arrangement a single rotation can absorb, since absorption requires
`v2 - v1 = theta_dot * J(r2 - r1)`. Required outcome: **two clusters or unresolved, never one
confident cluster.** Constructed arrangement on dev seed 11, not a change to an existing scenario.

For the record, H1-D2 is **not** this case: its bodies are separated by (60, 35) px while their
velocity difference is horizontal, so the relevant dot product is `-120` and a single rotation cannot
absorb them there. H1-D2 is the easy case. Test R is the adversarial one, so passing H1-D2 is weak
evidence and failing it is highly diagnostic.

## DC: run order (dev seed 11)

1. Stage C prototype on H1-A, H1-B1, H1-D2: cluster-versus-unit agreement.
2. Test R.
3. Regression set: oracle canary, runtime per frame, and the Issue 1 purity numbers (H1-A 0.84,
   H1-B1 0.64-0.77), which must not regress.

## DD: verdict change

H1-C is recorded as **UNTESTABLE** until Issue 3 (renderer rotation) is fixed, not as NO-GO. No
result is forced on it.

## DE: OWL details stored for later, not implemented

References: Raviv and Yepes, "OWL: A Novel Approach to Machine Perception During Motion",
arXiv:2603.05686 (2026); "Segmentation of Moving Objects During Camera Motion Using the OWL
Function" (2026). Equations 9, 30, 13 and 14. `L` is the flow divergence after removing camera
rotation; `omega` is the curl half-difference; central differences on a 3x3 or 5x5 stencil; boundary
pixels excluded or marked invalid; `valid = false` when `L^2 + omega^2` falls below a noise threshold
derived from the flow sigma. Stored here for when a perspective scene exists.

## DC-R: Stage C prototype result (run 2026-12-18, dev seed 11)

Executed in the registered order. Full measurements in `V2_STAGE_C_RESULTS.md`; summary:

1. Test R, the registered falsification probe: **required outcome met**. Two clusters, 100% / 100%
   composition, per-cluster rotation statistic 0.039 and 0.409, both under 5.991.
2. H1-D2: two clusters on body support (0.994 / 0.970 dominant-cluster fractions) and on the
   whole-field path (0.987 / 0.970). Defense 1 measured rather than assumed: the one-cluster fit's
   `s = 33.05 px` does not separate a 69.5 px centre separation; the separation is carried by the
   motion term, not by the spatial Gaussian.
3. H1-B1: separated, but only with a position-seeded initialisation (k=2, 1.000 / 1.000); velocity
   seeding needs k=3 (0.974 / 1.000). Recorded as an initialisation dependence.
4. H1-A: over-segments (k=2 with 3.7% of the body split off; k=3 with position seeding). No outlier
   component or size prior was added, because neither is in the registered model.
5. Whole-field BIC is contaminated by the static background and k runs to the sweep limit, so a
   whole-field cluster count is not an object count.
6. Defense 2 as registered is anti-conservative here: static background clusters accept rotation with
   |theta_dot| ~1e-4 rad/frame because the flow errors are spatially correlated. Effect-size
   bounding is left to the parent as a decision; nothing was added silently.
7. Regression set unchanged: H1-A 0.842 estimated / 0.911 oracle object precision, H1-B1 0.707
   estimated / 0.872 oracle, false merge rate 0.000 on H1-A, 227 lib tests passing.
