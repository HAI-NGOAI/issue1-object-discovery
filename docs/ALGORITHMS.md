# Implemented algorithms

Only what the code runs. Each entry names the module and the config keys that govern it.

## Segmentation

Colour/gradient region growing at a working scale, then a second pass producing an
alternative segmentation kept as a competing hypothesis (`segmentation.alternative`). Regions
carry descriptors: area, centroid, bbox, mean RGB, colour std, perimeter, compactness, aspect.

## Camera-compensated residual

A global image motion model is fitted per window (`ego`), and each sampled point's residual is
its motion minus the model (`motion/residual_flow.rs`). Per-region residual mean, magnitude,
variance, validity count and an uncertainty estimate are derived from those points.

## Boundary-normal residual discontinuity

For every pair of regions sharing a boundary, the residual difference across the boundary is
projected onto the boundary normal: `(mean_b - mean_a) · n`, with a combined uncertainty from
both sides' estimates. This is the only measurement in the system that is about a boundary
rather than a centroid.

## Tracking

Association is a gated assignment problem. The cost mixes overlap (motion-compensated IoU),
residual similarity, shape similarity, appearance distance, time since update, and — for
tracks that missed an observation — a predicted-position term. A track keeps its own last
mask, so a dormant track can predict; prediction extrapolates constant velocity over the
unobserved windows; the predicted-position gate grows as `reassoc_max_distance_px * sqrt(gap)`.
A track may not adopt a region that both its motion prediction and its size reject
(`motion_consistency_base_px`, `motion_consistency_speed_slack`). Two dormant tracks explaining
one region within `ambiguity_margin` produce an unresolved track with both as parents.

## Relations and hierarchy

Tracks are grouped by mean residual with deterministic k-means and a BIC-style group count.
Each group pair is fitted against relation families (shared factor, coupled, independent) and
the families in play are recorded. The hierarchy stage runs a beam search over merges scoring
structure and dynamics coding cost, keeping ambiguity sets.

## Long-term trajectories

Per track: samples of centroid, area, colour, residual and uncertainty, change energy,
visibility; plus gaps, parents, children, mean association cost. Derived: span, displacement,
per-frame velocity. Channels are stored separately and never pre-combined.

## Unit discovery

Pairwise evidence, each channel separate: motion distance (px), change-series correlation,
appearance distance, size ratio, centroid contact, boundary significance (median over windows,
with the contributing-window count). Partitions are built from different channel subsets:
`motion_only`, `multi_signal_majority`, `multi_signal_strict`, `change_led`, `boundary_led`,
and `boundary_graph_merge`.

`boundary_graph_merge` is the Felzenszwalb-Huttenlocher form: nodes are tracks, edges are shared
boundaries with weight = boundary significance in uncertainty units; an edge merges only when
`w <= Int(A) + k/|A|` and `w <= Int(B) + k/|B|`, with `Int` the largest accepted edge inside a
component and `k = boundary_scale` in uncertainty units.

The objective is correlation-clustering on residual-change evidence:
`support(pair) = change_agreement * exp(-motion_distance_px / motion_tolerance)`, every
within-group pair contributes `support - 0.5`, and the score is the negative sum. There is no
denominator, so a large group cannot dilute the average. Two hypotheses within
`objective_tie_margin` produce `selected = None`: abstention is a result.

## Absolute multi-entity response model

`x_i(t) = b_i + h_i * z(t - d_i) + u_i(t) + e_i(t)` on absolute camera-compensated responses.
The latent `z` is estimated **excluding** the entity being fitted, which prevents an entity's
own event from defining the factor that explains it. Gain is least squares; delay is searched
in `[-max_delay, max_delay]` and fitted on the first half of the windows; the score is the
held-out improvement on the second half, minus `complexity_penalty * 3 * entities`. Verdicts:
Supported, Rejected, Unresolved (within `tie_margin`), InsufficientSupport (fewer than
`min_support_entities` distinct entities), CommonMode (supported but with uniform gain and no
delay spread, i.e. indistinguishable from carriage).

## Metrics

Pair precision/recall/F1 over labelled track pairs; false merge and false split rates;
adjusted Rand index (chance-corrected, a single group scores 0); variation of information in
bits; identity preservation and reappearance recovery against ground-truth masks.
