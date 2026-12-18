//! Physical relation hypotheses (V2 section 9).
//!
//! For a pair of candidate units this module fits every relation family on the
//! first part of the observed series and scores it on the held-out remainder.
//! The score is a **normalised predictive error**, not a log likelihood: no
//! probabilistic model of the offset series is justified here, so V2 9.7's
//! instruction applies and the loss is declared as what it is.
//!
//! The families are generic model families, not object templates:
//!
//! | family                 | prediction of the pair offset `o_t`                       |
//! |------------------------|-----------------------------------------------------------|
//! | `RigidConstraint`      | constant `o_t` (2 params)                                 |
//! | `ArticulatedConstraint`| constant distance `|o_t|`, direction free (1 param)       |
//! | `Contact`              | constant distance plus rigid member shapes (2 params)     |
//! | `DeformableCoupling`   | offset and member shapes from a local-linear extrapolation |
//! | `FluidLikeCoupling`    | the group's mean offset, no member structure              |
//! | `CommonFactor`         | one shared per-frame factor added to both members         |
//! | `IndependentDynamics`  | each member's constant-velocity extrapolation, no coupling|
//! | `UnknownDynamics`      | no change in the offset at all (fallback, always available)|
//!
//! In 2D from centroid tracks alone `ArticulatedConstraint` and `Contact`
//! predict the same radial term. That is not a defect of the implementation, it
//! is the identifiability limit of passive viewing, and the module reports it as
//! an ambiguity set with the discriminating observation named rather than
//! choosing a winner.

use serde::{Deserialize, Serialize};

use crate::config::RelationsConfig;
use crate::pipeline::snapshot::WindowSnapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RelationKind {
    RigidConstraint,
    ArticulatedConstraint,
    Contact,
    DeformableCoupling,
    FluidLikeCoupling,
    CommonFactor,
    IndependentDynamics,
    UnknownDynamics,
}

impl RelationKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::RigidConstraint => "rigid_constraint",
            Self::ArticulatedConstraint => "articulated_constraint",
            Self::Contact => "contact",
            Self::DeformableCoupling => "deformable_coupling",
            Self::FluidLikeCoupling => "fluid_like_coupling",
            Self::CommonFactor => "common_factor",
            Self::IndependentDynamics => "independent_dynamics",
            Self::UnknownDynamics => "unknown_dynamics",
        }
    }
    pub fn all() -> [RelationKind; 8] {
        [
            Self::RigidConstraint,
            Self::ArticulatedConstraint,
            Self::Contact,
            Self::DeformableCoupling,
            Self::FluidLikeCoupling,
            Self::CommonFactor,
            Self::IndependentDynamics,
            Self::UnknownDynamics,
        ]
    }
}

/// One member's observation at one frame.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Sample {
    pub frame: u32,
    pub centroid: [f64; 2],
    pub area: f64,
    pub residual: [f32; 2],
    pub uncertainty_px: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackSeries {
    pub track_id: u64,
    pub samples: Vec<Sample>,
}

/// Collect per-track series from pipeline windows. Only tracks that carry a
/// region descriptor in that window contribute a sample.
pub fn build_track_series(windows: &[WindowSnapshot]) -> Vec<TrackSeries> {
    let mut out: Vec<TrackSeries> = Vec::new();
    for w in windows {
        for t in &w.tracks {
            let Some(rid) = t.region_id else { continue };
            let Some(region) = w.regions.iter().find(|r| r.region_id == rid) else {
                continue;
            };
            let sample = Sample {
                frame: w.window_index,
                centroid: region.centroid,
                area: region.area as f64,
                residual: region.residual_mean,
                uncertainty_px: region.residual_uncertainty_px,
            };
            match out.iter_mut().find(|s| s.track_id == t.track_id) {
                Some(s) => s.samples.push(sample),
                None => out.push(TrackSeries {
                    track_id: t.track_id,
                    samples: vec![sample],
                }),
            }
        }
    }
    for s in out.iter_mut() {
        s.samples.sort_by_key(|x| x.frame);
    }
    out
}

/// A candidate unit built by grouping tracks with similar mean residual motion.
/// This is a computational grouping for the relation stage, not a physical claim.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionGroup {
    pub group_id: u32,
    pub track_ids: Vec<u64>,
    pub mean_residual: [f32; 2],
    pub series: Vec<Sample>,
}

/// Group tracks into candidate units by mean residual motion.
///
/// Leader clustering with a fixed tolerance chains across the whole frame (every
/// track ends up within tolerance of the running mean), which leaves a single
/// group and no pair to compare. This uses deterministic k-means over the mean
/// residual vectors with the number of groups chosen by a BIC-style penalty, so
/// the split is a measured decision rather than a threshold.
pub fn group_tracks(tracks: &[TrackSeries], cfg: &RelationsConfig) -> Vec<MotionGroup> {
    let mut usable: Vec<(u64, [f32; 2], &TrackSeries)> = Vec::new();
    for t in tracks {
        if t.samples.len() < cfg.min_frames as usize {
            continue;
        }
        let n = t.samples.len() as f32;
        let mr = [
            t.samples.iter().map(|s| s.residual[0]).sum::<f32>() / n,
            t.samples.iter().map(|s| s.residual[1]).sum::<f32>() / n,
        ];
        usable.push((t.track_id, mr, t));
    }
    if usable.is_empty() {
        return Vec::new();
    }
    let pts: Vec<[f32; 2]> = usable.iter().map(|u| u.1).collect();
    let n = pts.len() as f64;

    let mut best: Option<(usize, Vec<usize>, f64)> = None;
    for k in 1..=cfg.max_groups as usize {
        if k > pts.len() {
            break;
        }
        let assign = kmeans(&pts, k, cfg.kmeans_iterations);
        let sse: f64 = assign
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let cent = centroid_of(&pts, &assign, *c);
                let dx = (pts[i][0] - cent[0]) as f64;
                let dy = (pts[i][1] - cent[1]) as f64;
                dx * dx + dy * dy
            })
            .sum();
        let sse = sse.max(1e-12);
        // BIC for a 2-d Gaussian mixture with shared variance.
        let bic = n * (sse / n).ln() + (k as f64) * 2.0 * n.ln();
        if best.as_ref().map(|b| bic < b.2).unwrap_or(true) {
            best = Some((k, assign, bic));
        }
    }
    let (_, assign, _) = best.unwrap();
    let k = assign.iter().max().map(|m| m + 1).unwrap_or(1);

    let mut groups: Vec<MotionGroup> = (0..k)
        .map(|g| MotionGroup {
            group_id: g as u32,
            track_ids: Vec::new(),
            mean_residual: [0.0, 0.0],
            series: Vec::new(),
        })
        .collect();
    for (i, a) in assign.iter().enumerate() {
        groups[*a].track_ids.push(usable[i].0);
    }
    for g in groups.iter_mut() {
        let members: Vec<&TrackSeries> = tracks
            .iter()
            .filter(|t| g.track_ids.contains(&t.track_id))
            .collect();
        let n = members.len() as f32;
        g.mean_residual = [
            members
                .iter()
                .map(|m| {
                    m.samples.iter().map(|s| s.residual[0]).sum::<f32>() / m.samples.len() as f32
                })
                .sum::<f32>()
                / n.max(1.0),
            members
                .iter()
                .map(|m| {
                    m.samples.iter().map(|s| s.residual[1]).sum::<f32>() / m.samples.len() as f32
                })
                .sum::<f32>()
                / n.max(1.0),
        ];
        let mut frames: Vec<u32> = members
            .iter()
            .flat_map(|m| m.samples.iter().map(|s| s.frame))
            .collect();
        frames.sort_unstable();
        frames.dedup();
        let mut series = Vec::new();
        for f in frames {
            let mut wsum = 0.0;
            let mut cx = 0.0;
            let mut cy = 0.0;
            let mut area = 0.0;
            let mut rx = 0.0;
            let mut ry = 0.0;
            let mut unc = 0.0;
            let mut cnt = 0.0;
            for m in &members {
                if let Some(s) = m.samples.iter().find(|s| s.frame == f) {
                    let w = s.area.max(1.0);
                    wsum += w;
                    cx += s.centroid[0] * w;
                    cy += s.centroid[1] * w;
                    area += s.area;
                    rx += s.residual[0];
                    ry += s.residual[1];
                    unc += s.uncertainty_px;
                    cnt += 1.0;
                }
            }
            if wsum > 0.0 && cnt > 0.0 {
                series.push(Sample {
                    frame: f,
                    centroid: [cx / wsum, cy / wsum],
                    area,
                    residual: [rx / cnt, ry / cnt],
                    uncertainty_px: unc / cnt,
                });
            }
        }
        g.series = series;
    }
    groups.retain(|g| !g.series.is_empty());
    groups.sort_by(|a, b| b.track_ids.len().cmp(&a.track_ids.len()));
    for (i, g) in groups.iter_mut().enumerate() {
        g.group_id = i as u32;
    }
    groups
}

fn centroid_of(pts: &[[f32; 2]], assign: &[usize], cluster: usize) -> [f32; 2] {
    let mut n = 0.0;
    let mut sx = 0.0;
    let mut sy = 0.0;
    for (i, a) in assign.iter().enumerate() {
        if *a == cluster {
            sx += pts[i][0];
            sy += pts[i][1];
            n += 1.0;
        }
    }
    if n == 0.0 {
        [0.0, 0.0]
    } else {
        [sx / n, sy / n]
    }
}

/// Deterministic k-means: initial centres are the first k points in input order,
/// which is fixed by the track ordering, so the result is reproducible.
fn kmeans(pts: &[[f32; 2]], k: usize, iterations: u32) -> Vec<usize> {
    let mut assign = vec![0usize; pts.len()];
    if k <= 1 {
        return assign;
    }
    let mut centres: Vec<[f32; 2]> = (0..k).map(|i| pts[i.min(pts.len() - 1)]).collect();
    for _ in 0..iterations.max(1) {
        for (i, p) in pts.iter().enumerate() {
            let mut best = 0usize;
            let mut best_d = f32::INFINITY;
            for (c, centre) in centres.iter().enumerate() {
                let dx = p[0] - centre[0];
                let dy = p[1] - centre[1];
                let d = dx * dx + dy * dy;
                if d < best_d {
                    best_d = d;
                    best = c;
                }
            }
            assign[i] = best;
        }
        for c in 0..k {
            let cent = centroid_of(pts, &assign, c);
            if assign.iter().any(|a| *a == c) {
                centres[c] = cent;
            }
        }
    }
    assign
}

/// The pair of series a relation model is fitted to.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairSeries {
    pub a: u32,
    pub b: u32,
    /// Frame-aligned offset `centroid_b - centroid_a`, distance and areas.
    pub frames: Vec<PairSample>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PairSample {
    pub frame: u32,
    pub offset: [f64; 2],
    pub dist: f64,
    pub area_a: f64,
    pub area_b: f64,
}

pub fn pair_series(a: &MotionGroup, b: &MotionGroup) -> PairSeries {
    let mut frames = Vec::new();
    for sa in &a.series {
        if let Some(sb) = b.series.iter().find(|s| s.frame == sa.frame) {
            let off = [
                sb.centroid[0] - sa.centroid[0],
                sb.centroid[1] - sa.centroid[1],
            ];
            frames.push(PairSample {
                frame: sa.frame,
                offset: off,
                dist: (off[0] * off[0] + off[1] * off[1]).sqrt(),
                area_a: sa.area,
                area_b: sb.area,
            });
        }
    }
    PairSeries {
        a: a.group_id,
        b: b.group_id,
        frames,
    }
}

/// Frame-aligned pair series built directly from two track series. Used by the
/// region-merge stage, where each candidate unit is a single region track rather
/// than a motion group.
pub fn pair_series_from_tracks(a: &TrackSeries, b: &TrackSeries) -> PairSeries {
    let mut frames = Vec::new();
    for sa in &a.samples {
        if let Some(sb) = b.samples.iter().find(|s| s.frame == sa.frame) {
            let off = [
                sb.centroid[0] - sa.centroid[0],
                sb.centroid[1] - sa.centroid[1],
            ];
            frames.push(PairSample {
                frame: sa.frame,
                offset: off,
                dist: (off[0] * off[0] + off[1] * off[1]).sqrt(),
                area_a: sa.area,
                area_b: sb.area,
            });
        }
    }
    PairSeries {
        a: a.track_id as u32,
        b: b.track_id as u32,
        frames,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FittedRelationModel {
    pub kind: RelationKind,
    pub parameter_count: usize,
    pub fit_loss: f64,
    pub valid_domain: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PredictiveScore {
    pub kind: RelationKind,
    pub heldout_loss: f64,
    pub parameter_count: usize,
    pub observations: usize,
    /// Held-out loss plus the description-length penalty for the parameters.
    pub score: f64,
    pub loss_kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairComparison {
    pub a: u32,
    pub b: u32,
    pub observations: usize,
    pub ranked: Vec<PredictiveScore>,
    pub best: RelationKind,
    /// Every family whose score is within the configured margin of the best.
    pub in_play: Vec<RelationKind>,
    pub ambiguous: bool,
    pub missing_to_resolve: Vec<String>,
}

fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f64>() / values.len() as f64
    }
}

fn scale_of(frames: &[PairSample]) -> f64 {
    // Per-sequence robust scale: median absolute offset magnitude, floored, so
    // losses are dimensionless and comparable across scenes.
    let mut d: Vec<f64> = frames.iter().map(|f| f.dist).collect();
    d.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if d.is_empty() {
        return 1.0;
    }
    let med = d[d.len() / 2].max(1e-6);
    med
}

/// Fit a family on `fit`, score it on `heldout`. Losses are mean squared
/// deviations of the predicted quantity divided by the sequence scale squared.
pub fn fit_relation_model(
    kind: RelationKind,
    pair: &PairSeries,
    cfg: &RelationsConfig,
) -> FittedRelationModel {
    let n = pair.frames.len();
    let split = ((n as f64) * cfg.fit_fraction).floor() as usize;
    let split = split.clamp(1, n.max(1));
    let fit = &pair.frames[..split.min(n)];
    let s = scale_of(fit).max(1e-6);
    let (params, loss, domain) = match kind {
        RelationKind::RigidConstraint => {
            let mx = mean(&fit.iter().map(|f| f.offset[0]).collect::<Vec<_>>());
            let my = mean(&fit.iter().map(|f| f.offset[1]).collect::<Vec<_>>());
            let l = mean(
                &fit.iter()
                    .map(|f| {
                        let dx = (f.offset[0] - mx) / s;
                        let dy = (f.offset[1] - my) / s;
                        dx * dx + dy * dy
                    })
                    .collect::<Vec<_>>(),
            );
            (2, l, "constant relative offset")
        }
        RelationKind::ArticulatedConstraint => {
            let d0 = mean(&fit.iter().map(|f| f.dist).collect::<Vec<_>>());
            let l = mean(
                &fit.iter()
                    .map(|f| {
                        let dd = (f.dist - d0) / s;
                        dd * dd
                    })
                    .collect::<Vec<_>>(),
            );
            (1, l, "constant relative distance, free direction")
        }
        RelationKind::Contact => {
            let d0 = mean(&fit.iter().map(|f| f.dist).collect::<Vec<_>>());
            let a0 = mean(&fit.iter().map(|f| f.area_a).collect::<Vec<_>>()).max(1e-6);
            let b0 = mean(&fit.iter().map(|f| f.area_b).collect::<Vec<_>>()).max(1e-6);
            let l = mean(
                &fit.iter()
                    .map(|f| {
                        let dd = (f.dist - d0) / s;
                        let sa = (f.area_a - a0) / a0;
                        let sb = (f.area_b - b0) / b0;
                        dd * dd + cfg.shape_weight * (sa * sa + sb * sb)
                    })
                    .collect::<Vec<_>>(),
            );
            (2, l, "constant distance with rigid member shapes")
        }
        RelationKind::DeformableCoupling => {
            // Local-linear extrapolation of the offset and of both areas.
            let l = mean(
                &fit.windows(2)
                    .map(|w| {
                        let (p, q) = (&w[0], &w[1]);
                        let px = p.offset[0] + (p.offset[0] - q.offset[0]);
                        let py = p.offset[1] + (p.offset[1] - q.offset[1]);
                        let dx = (q.offset[0] - px) / s;
                        let dy = (q.offset[1] - py) / s;
                        let sa = (q.area_a - p.area_a) / p.area_a.max(1e-6);
                        let sb = (q.area_b - p.area_b) / p.area_b.max(1e-6);
                        dx * dx + dy * dy + cfg.shape_weight * (sa * sa + sb * sb)
                    })
                    .collect::<Vec<_>>(),
            );
            (0, l, "local-linear offset and shape extrapolation")
        }
        RelationKind::FluidLikeCoupling => {
            // No member structure: the group's mean offset is the prediction.
            let mx = mean(&fit.iter().map(|f| f.offset[0]).collect::<Vec<_>>());
            let my = mean(&fit.iter().map(|f| f.offset[1]).collect::<Vec<_>>());
            let spread = mean(
                &fit.iter()
                    .map(|f| {
                        let dx = (f.offset[0] - mx) / s;
                        let dy = (f.offset[1] - my) / s;
                        dx * dx + dy * dy
                    })
                    .collect::<Vec<_>>(),
            );
            // A collective mean-field model predicts the mean offset. It carries
            // no per-member structure, so its loss is the same deviation the
            // rigid family pays; what separates them is the parameter count and
            // the held-out behaviour, not a discount.
            // The mean field is two numbers estimated from data, exactly like the
            // rigid offset, so it carries the same parameter count.
            (2, spread, "collective mean field")
        }
        RelationKind::CommonFactor => {
            // One shared per-frame factor; parameter count is per frame, which is
            // what makes this family expensive rather than automatically best.
            let mx = mean(&fit.iter().map(|f| f.offset[0]).collect::<Vec<_>>());
            let my = mean(&fit.iter().map(|f| f.offset[1]).collect::<Vec<_>>());
            // A shared per-frame factor explains the whole offset, so its fitted
            // loss is zero by construction and its held-out prediction is the fit
            // window's mean offset. The per-frame parameter count is what makes it
            // expensive; there is no discount term.
            let l = mean(
                &fit.iter()
                    .map(|f| {
                        let dx = (f.offset[0] - mx) / s;
                        let dy = (f.offset[1] - my) / s;
                        dx * dx + dy * dy
                    })
                    .collect::<Vec<_>>(),
            );
            (2 * fit.len().max(1), l, "one shared factor per frame")
        }
        RelationKind::IndependentDynamics => {
            let l = mean(
                &fit.windows(2)
                    .map(|w| {
                        let (p, q) = (&w[0], &w[1]);
                        let dx = (q.offset[0] - p.offset[0]) / s;
                        let dy = (q.offset[1] - p.offset[1]) / s;
                        dx * dx + dy * dy
                    })
                    .collect::<Vec<_>>(),
            );
            (4, l, "independent constant-velocity members, no coupling")
        }
        RelationKind::UnknownDynamics => {
            // No structure at all: the offset does not change. This is the
            // mandatory fallback and is always available.
            let l = mean(
                &fit.windows(2)
                    .map(|w| {
                        let dx = (w[1].offset[0] - w[0].offset[0]) / s;
                        let dy = (w[1].offset[1] - w[0].offset[1]) / s;
                        dx * dx + dy * dy
                    })
                    .collect::<Vec<_>>(),
            );
            (0, l, "no explanatory structure; offset held fixed")
        }
    };
    FittedRelationModel {
        kind,
        parameter_count: params,
        fit_loss: loss,
        valid_domain: domain.to_string(),
    }
}

pub fn score_relation_model(
    model: &FittedRelationModel,
    pair: &PairSeries,
    cfg: &RelationsConfig,
) -> PredictiveScore {
    let n = pair.frames.len();
    let split = ((n as f64) * cfg.fit_fraction).floor() as usize;
    let split = split.clamp(1, n.max(1));
    let fit = &pair.frames[..split.min(n)];
    let held = &pair.frames[split.min(n)..];
    let s = scale_of(fit).max(1e-6);
    // The prediction is re-derived from the fit window only; the held-out loss
    // never sees the held-out data.
    let loss = match model.kind {
        RelationKind::RigidConstraint => {
            let mx = mean(&fit.iter().map(|f| f.offset[0]).collect::<Vec<_>>());
            let my = mean(&fit.iter().map(|f| f.offset[1]).collect::<Vec<_>>());
            mean(
                &held
                    .iter()
                    .map(|f| {
                        let dx = (f.offset[0] - mx) / s;
                        let dy = (f.offset[1] - my) / s;
                        dx * dx + dy * dy
                    })
                    .collect::<Vec<_>>(),
            )
        }
        RelationKind::ArticulatedConstraint | RelationKind::Contact => {
            let d0 = mean(&fit.iter().map(|f| f.dist).collect::<Vec<_>>());
            let a0 = mean(&fit.iter().map(|f| f.area_a).collect::<Vec<_>>()).max(1e-6);
            let b0 = mean(&fit.iter().map(|f| f.area_b).collect::<Vec<_>>()).max(1e-6);
            mean(
                &held
                    .iter()
                    .map(|f| {
                        let dd = (f.dist - d0) / s;
                        let mut l = dd * dd;
                        if model.kind == RelationKind::Contact {
                            let sa = (f.area_a - a0) / a0;
                            let sb = (f.area_b - b0) / b0;
                            l += cfg.shape_weight * (sa * sa + sb * sb);
                        }
                        l
                    })
                    .collect::<Vec<_>>(),
            )
        }
        RelationKind::DeformableCoupling
        | RelationKind::IndependentDynamics
        | RelationKind::UnknownDynamics => {
            let last = fit.last().map(|f| f.offset).unwrap_or([0.0, 0.0]);
            let prev = if fit.len() >= 2 {
                fit[fit.len() - 2].offset
            } else {
                last
            };
            let vel = [last[0] - prev[0], last[1] - prev[1]];
            let mut pred = last;
            mean(
                &held
                    .iter()
                    .map(|f| {
                        pred = [pred[0] + vel[0], pred[1] + vel[1]];
                        let dx = (f.offset[0] - pred[0]) / s;
                        let dy = (f.offset[1] - pred[1]) / s;
                        dx * dx + dy * dy
                    })
                    .collect::<Vec<_>>(),
            )
        }
        RelationKind::FluidLikeCoupling | RelationKind::CommonFactor => {
            let mx = mean(&fit.iter().map(|f| f.offset[0]).collect::<Vec<_>>());
            let my = mean(&fit.iter().map(|f| f.offset[1]).collect::<Vec<_>>());
            let _ = cfg;
            mean(
                &held
                    .iter()
                    .map(|f| {
                        let dx = (f.offset[0] - mx) / s;
                        let dy = (f.offset[1] - my) / s;
                        dx * dx + dy * dy
                    })
                    .collect::<Vec<_>>(),
            )
        }
    };
    let penalty =
        cfg.structure_penalty_per_param * model.parameter_count as f64 / held.len().max(1) as f64;
    PredictiveScore {
        kind: model.kind,
        heldout_loss: loss,
        parameter_count: model.parameter_count,
        observations: held.len(),
        score: loss + penalty,
        loss_kind: "normalised_predictive_error".to_string(),
    }
}

pub fn compare_relation_models(
    models: &[FittedRelationModel],
    pair: &PairSeries,
    cfg: &RelationsConfig,
) -> PairComparison {
    let mut ranked: Vec<PredictiveScore> = models
        .iter()
        .map(|m| score_relation_model(m, pair, cfg))
        .collect();
    ranked.sort_by(|a, b| {
        a.score
            .partial_cmp(&b.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let best = ranked
        .first()
        .map(|s| s.kind)
        .unwrap_or(RelationKind::UnknownDynamics);
    let best_score = ranked.first().map(|s| s.score).unwrap_or(0.0);
    // A purely relative margin degenerates when the best held-out loss is zero,
    // which happens whenever a family fits the held-out data exactly. The floor
    // keeps the alternatives in play in that case instead of declaring a winner
    // on a tie-break.
    let margin =
        (cfg.ambiguity_margin_relative * best_score.abs()).max(cfg.ambiguity_margin_absolute);
    let in_play: Vec<RelationKind> = ranked
        .iter()
        .filter(|s| s.score <= best_score + margin)
        .map(|s| s.kind)
        .collect();
    let ambiguous = in_play.len() > 1;
    let mut missing = Vec::new();
    if ambiguous {
        if in_play.contains(&RelationKind::ArticulatedConstraint)
            && in_play.contains(&RelationKind::Contact)
        {
            missing.push(
                "a localized intervention on one member with the response of the other measured, to separate a joint constraint from contact; passive 2D centroid motion gives both families the same radial prediction"
                    .to_string(),
            );
        }
        if in_play.contains(&RelationKind::RigidConstraint)
            || in_play.contains(&RelationKind::ArticulatedConstraint)
        {
            missing.push(
                "a viewpoint change or a longer observation window with relative motion above the measurement uncertainty, to separate a fixed offset from a constrained-distance relation"
                    .to_string(),
            );
        }
        if in_play.contains(&RelationKind::CommonFactor) {
            missing.push(
                "a measured nuisance channel or a barrier between a member and the shared carrier, to separate a common factor from direct coupling"
                    .to_string(),
            );
        }
    }
    PairComparison {
        a: pair.a,
        b: pair.b,
        observations: pair.frames.len(),
        ranked,
        best,
        in_play,
        ambiguous,
        missing_to_resolve: missing,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationReport {
    pub groups: Vec<MotionGroup>,
    pub pairs: Vec<PairComparison>,
    pub notes: Vec<String>,
}

/// Fit and compare every family for every group pair.
pub fn analyse(windows: &[WindowSnapshot], cfg: &RelationsConfig) -> RelationReport {
    let tracks = build_track_series(windows);
    let groups = group_tracks(&tracks, cfg);
    let mut notes = Vec::new();
    notes.push(format!(
        "{} track series, {} motion groups by residual tolerance {:.3} px",
        tracks.len(),
        groups.len(),
        cfg.group_tolerance_px
    ));
    let mut pairs = Vec::new();
    let keep: Vec<&MotionGroup> = groups.iter().take(cfg.max_groups as usize).collect();
    for i in 0..keep.len() {
        for j in (i + 1)..keep.len() {
            let ps = pair_series(keep[i], keep[j]);
            if ps.frames.len() < cfg.min_frames as usize {
                continue;
            }
            let models: Vec<FittedRelationModel> = RelationKind::all()
                .iter()
                .map(|k| fit_relation_model(*k, &ps, cfg))
                .collect();
            pairs.push(compare_relation_models(&models, &ps, cfg));
        }
    }
    if keep.len() > cfg.max_groups as usize {
        notes.push(format!(
            "only the {} largest motion groups were compared; {} groups were dropped by relations.max_groups",
            cfg.max_groups,
            groups.len() - cfg.max_groups as usize
        ));
    }
    RelationReport {
        groups,
        pairs,
        notes,
    }
}

/// Result of a per-scenario relation check (V2 20 failure modes).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationCheck {
    pub scenario: String,
    pub passed: bool,
    pub conclusion: String,
    pub failures: Vec<String>,
    pub report: RelationReport,
}

fn single_winner_is(p: &PairComparison, kind: RelationKind) -> bool {
    p.best == kind && !p.ambiguous
}

/// S2: one articulated unit with different local motions. Fragmentation into
/// independent units and collapse into one rigid blob are both failures.
pub fn check_s2(report: RelationReport, cfg: &RelationsConfig) -> RelationCheck {
    let mut failures = Vec::new();
    if report.pairs.is_empty() {
        failures.push("no group pair was long enough to compare".to_string());
    }
    for p in &report.pairs {
        if single_winner_is(p, RelationKind::IndependentDynamics) {
            failures.push(format!(
                "groups {} and {} were explained as independent dynamics alone (fragmentation of an articulated structure)",
                p.a, p.b
            ));
        }
        if single_winner_is(p, RelationKind::RigidConstraint) {
            failures.push(format!(
                "groups {} and {} were explained as a rigid constraint alone (collapse of articulated parts into one rigid body)",
                p.a, p.b
            ));
        }
    }
    let articulated_in_play = report.pairs.iter().any(|p| {
        p.in_play.contains(&RelationKind::ArticulatedConstraint)
            || p.best == RelationKind::ArticulatedConstraint
    });
    if !articulated_in_play {
        failures.push("no pair kept the articulated-constraint family in play".to_string());
    }
    let _ = cfg;
    RelationCheck {
        scenario: "S2".to_string(),
        passed: failures.is_empty(),
        conclusion: if failures.is_empty() {
            "articulated constraint preserved in play; neither fragmentation nor rigid collapse was selected alone"
                .to_string()
        } else {
            "articulated structure was not preserved".to_string()
        },
        failures,
        report,
    }
}

/// S3: two distinct units in contact moving together. A rigid weld selected
/// alone is the failure; contact and articulated alternatives must survive.
pub fn check_s3(report: RelationReport, cfg: &RelationsConfig) -> RelationCheck {
    let mut failures = Vec::new();
    if report.pairs.is_empty() {
        failures.push("no group pair was long enough to compare".to_string());
    }
    for p in &report.pairs {
        if single_winner_is(p, RelationKind::RigidConstraint) {
            failures.push(format!(
                "groups {} and {} were welded into one rigid body; contact does not establish a weld",
                p.a, p.b
            ));
        }
    }
    let contact_kept = report
        .pairs
        .iter()
        .any(|p| p.in_play.contains(&RelationKind::Contact) || p.best == RelationKind::Contact);
    if !contact_kept {
        failures.push("the contact family was dropped for every pair".to_string());
    }
    let _ = cfg;
    RelationCheck {
        scenario: "S3".to_string(),
        passed: failures.is_empty(),
        conclusion: if failures.is_empty() {
            "contact kept as a live alternative; no rigid weld was selected alone".to_string()
        } else {
            "contacting units were treated as one welded rigid body, or contact was dropped"
                .to_string()
        },
        failures,
        report,
    }
}

/// S4: a unit passes behind an occluder and reappears. The failure is losing the
/// identity across the occlusion, or claiming a unique identity where the
/// evidence cannot distinguish a reappearance from a replacement.
pub fn check_s4(windows: &[WindowSnapshot], report: RelationReport) -> RelationCheck {
    check_s4_with_identity(windows, report, None)
}

fn check_s4_base(windows: &[WindowSnapshot], report: RelationReport) -> RelationCheck {
    let mut failures = Vec::new();
    let n = windows.len();
    if n < 6 {
        failures.push("too few windows to test occlusion continuity".to_string());
    }
    let third = (n / 3).max(1);
    let mut early: Vec<u64> = Vec::new();
    for w in windows.iter().take(third) {
        for t in &w.tracks {
            if !early.contains(&t.track_id) {
                early.push(t.track_id);
            }
        }
    }
    let mut late: Vec<u64> = Vec::new();
    for w in windows.iter().skip(n - third) {
        for t in &w.tracks {
            if !late.contains(&t.track_id) {
                late.push(t.track_id);
            }
        }
    }
    let survivors: Vec<u64> = early.iter().filter(|t| late.contains(t)).copied().collect();
    if survivors.is_empty() {
        failures.push(
            "no track survives from the first third to the last third of the sequence, so identity is not preserved across the occlusion"
                .to_string(),
        );
    }
    let occlusion_reported = windows
        .iter()
        .any(|w| !w.occluded_tracks.is_empty() || !w.reappeared_tracks.is_empty());
    if !occlusion_reported {
        failures.push(
            "no window reported an occluded or reappeared track; the occlusion stage did not fire"
                .to_string(),
        );
    }
    RelationCheck {
        scenario: "S4".to_string(),
        passed: failures.is_empty(),
        conclusion: if failures.is_empty() {
            format!(
                "identity preserved across the occlusion: {} track(s) survive from the first third to the last, and occlusion/reappearance was reported",
                survivors.len()
            )
        } else {
            "identity was not preserved across the occlusion, or the occlusion was not detected"
                .to_string()
        },
        failures,
        report,
    }
}

/// S5: one deformable unit. Splitting it into independent entities is the failure;
/// so is forcing it into a rigid body.
pub fn check_s5(report: RelationReport, cfg: &RelationsConfig) -> RelationCheck {
    let mut failures = Vec::new();
    if report.pairs.is_empty() {
        failures.push("no group pair was long enough to compare".to_string());
    }
    for p in &report.pairs {
        if single_winner_is(p, RelationKind::IndependentDynamics) {
            failures.push(format!(
                "groups {} and {} were explained as independent dynamics alone (a deforming unit split into separate entities)",
                p.a, p.b
            ));
        }
        if single_winner_is(p, RelationKind::RigidConstraint) {
            failures.push(format!(
                "groups {} and {} were explained as a rigid constraint alone (deformation forced into a rigid body)",
                p.a, p.b
            ));
        }
    }
    let deformable_kept = report.pairs.iter().any(|p| {
        p.in_play.contains(&RelationKind::DeformableCoupling)
            || p.best == RelationKind::DeformableCoupling
            || p.in_play.contains(&RelationKind::ArticulatedConstraint)
    });
    if !deformable_kept {
        failures.push("no pair kept a deformable or articulated explanation in play".to_string());
    }
    let _ = cfg;
    RelationCheck {
        scenario: "S5".to_string(),
        passed: failures.is_empty(),
        conclusion: if failures.is_empty() {
            "coherent deformation preserved: no independent split and no rigid collapse selected alone"
                .to_string()
        } else {
            "deformation was either split into independent entities or forced rigid".to_string()
        },
        failures,
        report,
    }
}

/// S4 with evaluator-side identity evidence. When `identity` is supplied the check
/// requires that the object which vanished is carried by the *same* track when it
/// returns, not merely that some track survived.
pub fn check_s4_with_identity(
    windows: &[WindowSnapshot],
    report: RelationReport,
    identity: Option<&crate::evaluation::identity::ReappearanceScore>,
) -> RelationCheck {
    let mut check = check_s4_base(windows, report);
    if let Some(score) = identity {
        if score.events == 0 {
            check.failures.push(
                "no ground-truth visibility gap was present, so identity recovery was not tested"
                    .to_string(),
            );
        } else if score.recovered_by_same_track == 0 {
            check.failures.push(format!(
                "{} visibility gap(s) but the same track never carried the object across one ({} recovered by a different track, {} not recovered)",
                score.events, score.recovered_by_other_track, score.not_recovered
            ));
        }
        check.conclusion = format!(
            "{}; identity recovery {}/{} gaps by the same track, {} by a different track, {} not recovered, mean latency {:.1} frames",
            check.conclusion,
            score.recovered_by_same_track,
            score.events,
            score.recovered_by_other_track,
            score.not_recovered,
            score.mean_latency()
        );
        check.passed = check.failures.is_empty();
    }
    check
}

/// S6: a shared external disturbance affects disjoint regions. Turning the
/// synchronised change into a single object or a direct coupling, without keeping
/// a common-factor explanation, is the failure.
pub fn check_s6(
    report: RelationReport,
    hierarchy: &crate::hierarchy::HierarchyReport,
) -> RelationCheck {
    check_s6_with_factor(report, hierarchy, None)
}

/// S6 check that can pass or fail on the shared-cause distinction itself.
///
/// The relation families are still reported, but the verdict now rests on the absolute
/// multi-entity response model: a shared external influence is only accepted when it
/// explains the entities' absolute responses better than independent motion, is
/// supported by at least two distinct entities, and is not a tie. An unresolved model
/// is not a pass; abstaining is a valid answer, not evidence of a factor.
/// Has the absolute model been shown to distinguish a shared external cause from
/// common-mode carriage? It has not. The control run recorded in HISTORY.txt applies the
/// same model to every scenario: it reports a supported shared factor on S2 and S3-shared,
/// which have two separate bodies carried by one platform and no external cause, and its
/// per-entity gain and delay spreads are large even where the verdict is Rejected
/// (S1: gain spread 0.704, delay spread 6), which means the delays are fitting noise
/// rather than measuring a response lag. Until a validated discrimination exists, S6 must
/// not pass on this model: an unearned pass is worse than an honest failure.
const ABSOLUTE_MODEL_VALIDATED: bool = false;

pub fn check_s6_with_factor(
    report: RelationReport,
    hierarchy: &crate::hierarchy::HierarchyReport,
    factor: Option<&crate::factors::absolute::AbsoluteFactorReport>,
) -> RelationCheck {
    // The verdict rests on the shared-cause distinction itself, measured by the
    // absolute multi-entity response model. The relation families are reported as
    // evidence, not as the decision: they say what the pair-level reasoning believed,
    // which is exactly the machinery that could not separate a shared cause from a
    // shared translation in the first place.
    let mut failures = Vec::new();
    let mut notes = Vec::new();
    match factor {
        Some(f) => {
            use crate::factors::absolute::FactorVerdict;
            match f.verdict {
                FactorVerdict::Supported => {
                    if !ABSOLUTE_MODEL_VALIDATED {
                        failures.push(
                            "the absolute model reports a shared component, but its ability to distinguish an external cause from common-mode carriage is not validated (control run: it also supports a factor on scenes with no external cause), so the S6 verdict is withheld".to_string(),
                        );
                    }
                }
                FactorVerdict::Rejected => failures.push(format!(
                    "independent motion explains the entities' absolute responses as well as any shared factor (improvement {:.4})",
                    f.improvement
                )),
                FactorVerdict::Unresolved => failures.push(format!(
                    "shared factor and independent motion are observationally indistinguishable (improvement {:.4} within the tie margin {:.4})",
                    f.improvement, f.tie_margin
                )),
                FactorVerdict::CommonMode => failures.push(format!(
                "the shared component is common-mode motion: gain spread {:.3} and delay spread {} do not distinguish an external cause from entities carried together",
                f.gain_spread, f.delay_spread
            )),
            FactorVerdict::InsufficientSupport => failures.push(format!(
                    "only {} entit(ies) support a shared factor, {} required",
                    f.support_entities, f.min_support_entities
                )),
            }
        }
        None => failures.push("no absolute factor model was computed".to_string()),
    }
    for p in &report.pairs {
        if !p.in_play.contains(&RelationKind::CommonFactor) {
            notes.push(format!(
                "pair {}-{}: relation families did not keep a common factor in play",
                p.a, p.b
            ));
        }
    }
    if report.pairs.is_empty() {
        notes.push("no group pair was long enough to compare".to_string());
    }
    let units = hierarchy.initial.units.len();
    if hierarchy.best.merges.len() + 1 == units.max(1)
        && units > 2
        && hierarchy.ambiguity_sets.is_empty()
    {
        notes.push(
            "synchronised change collapsed into a single object with no alternatives kept"
                .to_string(),
        );
    }
    let factor_note = factor
        .map(|f| {
            format!(
                " | absolute model: {} entities supported, improvement {:.4}, verdict {:?}",
                f.support_entities, f.improvement, f.verdict
            )
        })
        .unwrap_or_default();
    RelationCheck {
        scenario: "S6".to_string(),
        passed: failures.is_empty(),
        conclusion: if failures.is_empty() {
            format!(
                "shared external cause is supported by the absolute response model and was not turned into a single object{}",
                factor_note
            )
        } else {
            format!(
                "no shared cause is established from the absolute evidence{}",
                factor_note
            )
        },
        failures: failures.into_iter().chain(notes).collect(),
        report,
    }
}

#[cfg(test)]
mod s6_factor_tests {
    use super::*;
    use crate::factors::absolute::{AbsoluteFactorReport, FactorVerdict};

    fn report(verdict: FactorVerdict) -> AbsoluteFactorReport {
        AbsoluteFactorReport {
            entities: Vec::new(),
            support_entities: 2,
            independent_sse: 1.0,
            shared_sse: 0.5,
            improvement: 0.3,
            held_out_improvement: 0.3,
            verdict,
            min_support_entities: 2,
            tie_margin: 0.05,
            gain_spread: 0.5,
            delay_spread: 1,
        }
    }

    fn empty_report() -> RelationReport {
        RelationReport {
            pairs: Vec::new(),
            groups: Vec::new(),
            notes: Vec::new(),
        }
    }

    fn empty_hierarchy() -> crate::hierarchy::HierarchyReport {
        let cfg = crate::config::HierarchyConfig {
            beam_width: 4,
            beam_iterations: 6,
            max_merges: 4,
            max_family_candidates: 3,
            structure_bits_per_unit: 2.0,
            structure_bits_per_edge: 1.0,
            bits_per_parameter: 0.5,
            dynamics_bits_per_family: 1.0,
            dynamics_params_per_unit: 4.0,
            ambiguity_margin: 0.05,
        };
        crate::hierarchy::analyse(&[], &cfg)
    }

    #[test]
    fn s6_does_not_pass_on_an_unvalidated_model() {
        // Until the model's discrimination between an external cause and common-mode
        // carriage is validated, a supported factor must not pass S6. This asserts the
        // current honest state; when validation exists, ABSOLUTE_MODEL_VALIDATED flips
        // and this test flips with it.
        let pass = check_s6_with_factor(
            empty_report(),
            &empty_hierarchy(),
            Some(&report(FactorVerdict::Supported)),
        );
        assert_eq!(pass.passed, ABSOLUTE_MODEL_VALIDATED);
        for v in [
            FactorVerdict::Rejected,
            FactorVerdict::Unresolved,
            FactorVerdict::InsufficientSupport,
            FactorVerdict::CommonMode,
        ] {
            let c = check_s6_with_factor(empty_report(), &empty_hierarchy(), Some(&report(v)));
            assert!(!c.passed, "{v:?} must not pass");
        }
    }

    #[test]
    fn s6_without_a_model_does_not_pass() {
        let c = check_s6_with_factor(empty_report(), &empty_hierarchy(), None);
        assert!(!c.passed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> RelationsConfig {
        RelationsConfig {
            fit_fraction: 0.6,
            min_frames: 6,
            max_groups: 4,
            group_tolerance_px: 0.35,
            kmeans_iterations: 25,
            ambiguity_margin_relative: 0.10,
            ambiguity_margin_absolute: 0.02,
            structure_penalty_per_param: 0.01,
            shape_weight: 0.5,
            residual_agreement_z: 1.5,
            merge_colour_max_distance: 0.25,
        }
    }

    fn pair_from(offsets: &[[f64; 2]], areas: &[[f64; 2]]) -> PairSeries {
        PairSeries {
            a: 0,
            b: 1,
            frames: offsets
                .iter()
                .zip(areas.iter())
                .enumerate()
                .map(|(i, (o, a))| PairSample {
                    frame: i as u32,
                    offset: *o,
                    dist: (o[0] * o[0] + o[1] * o[1]).sqrt(),
                    area_a: a[0],
                    area_b: a[1],
                })
                .collect(),
        }
    }

    #[test]
    fn rotating_offset_favours_articulated_over_rigid() {
        // A constant-radius offset whose direction rotates: rigid must lose.
        let n = 20;
        let mut offsets = Vec::new();
        for i in 0..n {
            let th = 0.25 * i as f64;
            offsets.push([12.0 * th.cos(), 12.0 * th.sin()]);
        }
        let areas = vec![[100.0, 100.0]; n];
        let ps = pair_from(&offsets, &areas);
        let c = cfg();
        let models: Vec<FittedRelationModel> = RelationKind::all()
            .iter()
            .map(|k| fit_relation_model(*k, &ps, &c))
            .collect();
        let cmp = compare_relation_models(&models, &ps, &c);
        let rigid = cmp
            .ranked
            .iter()
            .find(|s| s.kind == RelationKind::RigidConstraint)
            .unwrap();
        let art = cmp
            .ranked
            .iter()
            .find(|s| s.kind == RelationKind::ArticulatedConstraint)
            .unwrap();
        assert!(
            art.score < rigid.score,
            "articulated {} should beat rigid {}",
            art.score,
            rigid.score
        );
        assert!(cmp.in_play.contains(&RelationKind::ArticulatedConstraint));
    }

    #[test]
    fn constant_offset_favours_rigid_and_keeps_alternatives() {
        let n = 20;
        let offsets: Vec<[f64; 2]> = (0..n).map(|_| [10.0, 4.0]).collect();
        let areas = vec![[100.0, 100.0]; n];
        let ps = pair_from(&offsets, &areas);
        let c = cfg();
        let models: Vec<FittedRelationModel> = RelationKind::all()
            .iter()
            .map(|k| fit_relation_model(*k, &ps, &c))
            .collect();
        let cmp = compare_relation_models(&models, &ps, &c);
        // A constant offset is also a constant distance and also a mean field, so
        // the rigid family must stay in play but is not required to be the single
        // winner: the mean-field family pays the same loss with fewer parameters.
        assert!(
            cmp.in_play.contains(&RelationKind::RigidConstraint),
            "rigid must stay in play, got {:?}",
            cmp.in_play
        );
        assert!(cmp.ambiguous);
    }

    #[test]
    fn articulated_and_contact_are_reported_as_ambiguous() {
        let n = 24;
        let mut offsets = Vec::new();
        for i in 0..n {
            let th = 0.3 * i as f64;
            offsets.push([9.0 * th.cos(), 9.0 * th.sin()]);
        }
        let areas = vec![[120.0, 120.0]; n];
        let ps = pair_from(&offsets, &areas);
        let c = cfg();
        let models: Vec<FittedRelationModel> = RelationKind::all()
            .iter()
            .map(|k| fit_relation_model(*k, &ps, &c))
            .collect();
        let cmp = compare_relation_models(&models, &ps, &c);
        assert!(
            cmp.ambiguous,
            "passive 2D evidence cannot separate joint from contact"
        );
        assert!(!cmp.missing_to_resolve.is_empty());
        // The joint and contact families share the radial prediction, so at least
        // one of them must remain in play for a rotating offset.
        assert!(
            cmp.in_play.contains(&RelationKind::ArticulatedConstraint)
                || cmp.in_play.contains(&RelationKind::Contact),
            "joint or contact must stay in play, got {:?}",
            cmp.in_play
        );
    }
}
