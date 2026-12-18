# PARAMETER_CALIBRATION.md — status: NOT CALIBRATED

Every numeric bound lives in `configs/*.toml` and none is calibrated. They are
development choices made while getting the pipeline to run on the S1 renderer.
Treat them as starting points, not as scientifically justified values.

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

## What calibration would require

1. a pilot set spanning easy and difficult cases (S1 alone is not enough);
2. parameter ranges chosen on development data only;
3. a sensitivity analysis recording which parameters move the outputs;
4. a frozen validation configuration;
5. thresholds registered before final-test data is opened;
6. a new version and a new held-out set if any parameter changes afterwards.

None of steps 1-6 has been done. `configs/dev.toml` exists for debugging, not as
a calibrated development set, and there is no validation or final split yet.

## Sensitivity known so far

- `features.min_eigenvalue` and `flow.min_eigenvalue` control how many points
  exist at all; on smooth scenes they are the difference between an ego-motion
  estimate and none.
- `ego_motion.min_inliers` decides whether a model is reported. It is a hard
  cliff: below it the snapshot says no model was estimated.
- `oversegmentation.target_regions` sets the node count and therefore the
  tracking cost (the assignment is cubic in tracks + regions).
- `graph.q_max`, `d_nonloc` and `d_total` decide how many candidate edges exist
  before any scoring; the dropped counts are logged.
