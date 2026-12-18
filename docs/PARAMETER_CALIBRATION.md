# PARAMETER_CALIBRATION.md: status NOT CALIBRATED

Every numeric bound lives in `configs/*.toml` and none is calibrated. They are
development choices made while getting the pipeline to run on the S1 renderer.
Treat them as starting points, not as scientifically justified values.

The document says "not calibrated" and that remains accurate. What has changed since it was
written is the *status of the calibration protocol*: one of its six steps is now done, and the
splits the protocol needs now exist. Both are recorded below, step by step, so the claim and the
protocol are not confused with each other.

## Where the values came from

| Group | Basis |
|---|---|
| `working.*` | chosen so a 160x120 frame is processed at full resolution and a 1920x1080 frame is reduced by at most the configured minimum scale |
| `oversegmentation.*` | target region count and compactness picked by eye so that S1 units are covered by several regions rather than one |
| `features.*`, `flow.*` | lowered until smooth synthetic backgrounds produced any points at all; the forward-backward and consistency limits were set from the observed residual distribution |
| `ego_motion.*` | RANSAC iterations and inlier threshold set from the observed flow noise (~0.1 px); `homography_rms_improvement` and `homography_max_condition` are deliberately conservative so the weaker model wins ties |
| `tracking.*` | weights chosen so motion-compensated overlap dominates; `ambiguity_margin` and `split_overlap_min` are unvalidated guesses |
| `change.*` | component scales reflect the pixel magnitudes actually observed (a few px of residual motion, log-area changes of a few percent) |
| `graph.*` | caps set from the measured node count so that the degree cap is the binding constraint, not the probe budget |

All of the above were chosen on the dev seed set (seeds 7-61) or on ad hoc runs, not on a pilot
set spanning difficulty.

## The six steps of a calibration protocol, and their status

| Step | Requirement | Status |
|---|---|---|
| 1 | a pilot set spanning easy and difficult cases (S1 alone is not enough) | **Not done.** Six scenarios exist and each has one seed per split, but the scenes share one global translation by construction and there is no difficulty ladder within a scenario |
| 2 | parameter ranges chosen on development data only | **Not done.** Values were chosen while getting the pipeline to run, before the splits existed |
| 3 | a sensitivity analysis recording which parameters move the outputs | **Not done.** The qualitative sensitivities in the next section are observations, not a sensitivity analysis |
| 4 | a frozen validation configuration | **Not done.** `configs/split_val.toml` exists and is versioned, but no validation run is recorded anywhere: `docs/ACCEPTANCE_THRESHOLDS.md` says the boundary scale `k` is "selected on dev from {2.0, 8.0} and confirmed on val", and `HISTORY.txt` contains no val-split run. The final split reports `k=2`, which is the config default, so the confirmation step is unrecorded rather than shown to have failed. Freezing the val config now would record a choice, not a confirmation |
| 5 | thresholds registered before final-test data is opened | **Done.** `docs/ACCEPTANCE_THRESHOLDS.md` was registered at 2026-12-18 09:27 EET, before the final split (seeds 207-261) was executed, and the final numbers are reported against it unchanged |
| 6 | a new version and a new held-out set if any parameter changes afterwards | **Not reached as far as the record shows.** Nothing records a parameter change after the final run. If one happened and was not recorded, step 6 is open and the final numbers no longer describe the shipped configuration |

So: step 5 done, steps 1-4 not done, step 6 not applicable yet. The consequence is precise and
worth stating plainly: the thresholds are honest, because they were fixed before the final data
was seen, but the parameters they were measured with are still development guesses, so the final
numbers describe *this configuration*, not a calibrated system.

`configs/dev.toml` and `configs/benchmark.toml` exist for debugging and for the historical
benchmark; the split configs (`configs/split_dev.toml`, `split_val.toml`, `split_final.toml`)
differ from each other only in scene seeds.

## Sensitivity known so far

These are qualitative observations from development, not a measured sensitivity analysis (step
3 above).

- `features.min_eigenvalue` and `flow.min_eigenvalue` control how many points
  exist at all; on smooth scenes they are the difference between an ego-motion
  estimate and none.
- `ego_motion.min_inliers` decides whether a model is reported. It is a hard
  cliff: below it the snapshot says no model was estimated.
- `oversegmentation.target_regions` sets the node count and therefore the
  tracking cost (the assignment is cubic in tracks + regions).
- `graph.q_max`, `d_nonloc` and `d_total` decide how many candidate edges exist
  before any scoring; the dropped counts are logged.
- `discovery.boundary_scale` (k) trades scenes against each other between 2.0 and 8.0; it is the
  one hyperparameter the dev split is allowed to choose, and the default remains 2.0.

## Superseded history

Before the repair this document read the following. The text is the pre-repair text, from the tree audited at commit `3e95c73`:

> None of steps 1-6 has been done. `configs/dev.toml` exists for debugging, not as a calibrated
> development set, and there is no validation or final split yet.

The first clause is now wrong for step 5 only; the last clause is wrong outright, because both
splits exist. The text is kept here because it is what the document said, not because it still
holds. Corrected under F-2; see `docs/RECONCILIATION.md` §2.5.
