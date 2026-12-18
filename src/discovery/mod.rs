//! Physical-unit discovery (mission 5.1-5.6).
//!
//! The previous design grouped tracks by one averaged motion vector and then
//! post-processed the result with relations. That collapses several independent
//! kinds of evidence into a single number before any decision is made, so a wrong
//! grouping cannot be attributed to the evidence that caused it, and a scene whose
//! bodies share one global translation has nothing left to group by.
//!
//! Here each pair of trajectories carries **separate** evidence channels, each on
//! its own scale and reported separately. Partitions are built from different
//! subsets of those channels, so they are genuinely competing hypotheses rather than
//! one answer with a confidence. When two hypotheses explain the evidence about
//! equally well the result is `selected: None` and both are kept: abstaining is a
//! valid answer and committing to one continuation is the error this stage exists to
//! avoid.
//!
//! The merge objective reads **residual-change evidence**: whether two trajectories
//! change together over time, not merely whether their mean offsets are close. Two
//! parts of one body move together; two different bodies that happen to move at the
//! same average speed do not change together.

use serde::{Deserialize, Serialize};

use crate::trajectory::Trajectory;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryConfig {
    /// Weight-free thresholds: a channel either supports a merge or it does not.
    pub motion_tolerance_px: f64,
    pub appearance_tolerance: f64,
    pub size_ratio_tolerance: f64,
    pub change_correlation_min: f64,
    /// How many independent channels must agree before a merge is proposed.
    pub support_majority: usize,
    pub support_strict: usize,
    /// Two hypotheses closer than this in objective are treated as tied.
    pub objective_tie_margin: f64,
    /// Penalty per group, so a partition cannot win by splitting everything.
    pub group_penalty: f64,
    pub min_trajectory_windows: usize,
    /// Largest boundary-normal discontinuity, in uncertainty units, that still counts
    /// as evidence of one body. Two sides of one rigid body sit within the noise of
    /// each other; separate bodies do not.
    pub boundary_significance_max: f64,
    /// Felzenszwalb-Huttenlocher scale term k: the amount of boundary strength a
    /// component tolerates before an edge counts as a real boundary. Expressed in
    /// uncertainty units, so it is the same across scenes and sensors.
    pub boundary_scale: f64,
}

impl Default for DiscoveryConfig {
    fn default() -> Self {
        Self {
            motion_tolerance_px: 1.0,
            appearance_tolerance: 0.15,
            size_ratio_tolerance: 0.35,
            change_correlation_min: 0.5,
            support_majority: 3,
            support_strict: 4,
            objective_tie_margin: 0.05,
            group_penalty: 0.02,
            min_trajectory_windows: 3,
            boundary_significance_max: 2.0,
            boundary_scale: 2.0,
        }
    }
}

/// Boundary-normal residual discontinuity for one track pair, from the motion stage's
/// own boundary statistic. Two regions of one body have a near-zero discontinuity
/// across their shared boundary; two separate bodies moving differently have a large
/// one. This is the only channel that measures a *boundary* rather than a centroid.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoundaryEvidence {
    pub a: u64,
    pub b: u64,
    /// |across_normal| in pixels.
    pub discontinuity_px: f64,
    /// Combined uncertainty of the two side estimates, pixels.
    pub uncertainty_px: f64,
    /// discontinuity / uncertainty: how many uncertainty units apart the two sides are.
    pub significance: f64,
    /// How many windows contributed to this edge. A pair measured in twenty windows is
    /// stronger evidence than the same number from two, so the count travels with the
    /// edge instead of being lost in the aggregation.
    #[serde(default)]
    pub windows: usize,
}

/// Boundary evidence accumulated over every window, one edge per track pair.
///
/// A single window is a coverage lottery: the residual field samples points sparsely, so
/// a fragment pair that shares a boundary in twenty frames may have no sampled boundary
/// in the last one, and with a last-window graph it could never merge. Aggregating takes
/// the median significance over the windows that did measure the pair, which a single
/// noisy window cannot move, and carries the contributing-window count with the edge.
pub fn boundary_evidence_aggregated(
    snapshots: &[crate::pipeline::snapshot::WindowSnapshot],
) -> Vec<BoundaryEvidence> {
    use std::collections::HashMap;
    let mut acc: HashMap<(u64, u64), (Vec<f64>, f64, f64)> = HashMap::new();
    for snapshot in snapshots {
        for e in boundary_evidence(snapshot) {
            let key = if e.a <= e.b { (e.a, e.b) } else { (e.b, e.a) };
            let entry = acc.entry(key).or_insert((Vec::new(), 0.0, 0.0));
            entry.0.push(e.significance);
            entry.1 += e.discontinuity_px;
            entry.2 += e.uncertainty_px;
        }
    }
    let mut out: Vec<BoundaryEvidence> = acc
        .into_iter()
        .map(|((a, b), (mut values, disc_sum, unc_sum))| {
            values.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
            let n = values.len();
            let median = if n == 0 {
                0.0
            } else if n % 2 == 1 {
                values[n / 2]
            } else {
                0.5 * (values[n / 2 - 1] + values[n / 2])
            };
            BoundaryEvidence {
                a,
                b,
                discontinuity_px: disc_sum / n.max(1) as f64,
                uncertainty_px: unc_sum / n.max(1) as f64,
                significance: median,
                windows: n,
            }
        })
        .collect();
    out.sort_by_key(|e| (e.a, e.b));
    out
}

/// Boundary evidence for the last window, mapped from region pairs to track pairs.
pub fn boundary_evidence(
    snapshot: &crate::pipeline::snapshot::WindowSnapshot,
) -> Vec<BoundaryEvidence> {
    let mut out = Vec::new();
    for br in &snapshot.boundary_residuals {
        let ta = snapshot
            .tracks
            .iter()
            .find(|t| t.region_id == Some(br.a))
            .map(|t| t.track_id);
        let tb = snapshot
            .tracks
            .iter()
            .find(|t| t.region_id == Some(br.b))
            .map(|t| t.track_id);
        let (Some(ta), Some(tb)) = (ta, tb) else {
            continue;
        };
        let uncertainty = br.uncertainty_px.max(1e-6) as f64;
        let discontinuity = br.across_normal.abs() as f64;
        out.push(BoundaryEvidence {
            a: ta,
            b: tb,
            discontinuity_px: discontinuity,
            uncertainty_px: uncertainty,
            significance: discontinuity / uncertainty,
            windows: 1,
        });
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairEvidence {
    pub a: u64,
    pub b: u64,
    /// Distance between mean camera-compensated residuals, pixels.
    pub motion_distance_px: f64,
    /// Correlation of the two normalised change-energy series over shared windows.
    pub change_correlation: f64,
    pub appearance_distance: f64,
    pub size_ratio: f64,
    pub centroid_distance_px: f64,
    /// Boundary-normal discontinuity, when the pair shares a measured boundary.
    #[serde(default)]
    pub boundary_significance: Option<f64>,
    /// Which channels support treating the pair as one unit, by name.
    pub supporting: Vec<String>,
    pub supporting_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Partition {
    pub name: String,
    /// track id -> group id
    pub assignment: Vec<(u64, u32)>,
    pub groups: usize,
    pub objective: f64,
    /// Which channels this hypothesis was built from.
    pub channels: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryReport {
    pub trajectories_considered: usize,
    pub pairs: Vec<PairEvidence>,
    pub hypotheses: Vec<Partition>,
    /// Index into `hypotheses` of the chosen partition, or None when the top two
    /// hypotheses are tied and the stage abstains.
    pub selected: Option<usize>,
    pub ambiguity_margin: f64,
    pub channels_used: Vec<String>,
}

fn change_series(t: &Trajectory) -> Vec<(u32, f64)> {
    t.samples
        .iter()
        .filter_map(|s| s.change_energy.map(|c| (s.window, c as f64)))
        .collect()
}

fn correlation(x: &[(u32, f64)], y: &[(u32, f64)]) -> f64 {
    let pairs: Vec<(f64, f64)> = x
        .iter()
        .filter_map(|(w, v)| y.iter().find(|(wy, _)| wy == w).map(|(_, u)| (*v, *u)))
        .collect();
    if pairs.len() < 3 {
        return 0.0;
    }
    let n = pairs.len() as f64;
    let mx = pairs.iter().map(|p| p.0).sum::<f64>() / n;
    let my = pairs.iter().map(|p| p.1).sum::<f64>() / n;
    let mut sxy = 0.0;
    let mut sxx = 0.0;
    let mut syy = 0.0;
    for (a, b) in &pairs {
        sxy += (a - mx) * (b - my);
        sxx += (a - mx) * (a - mx);
        syy += (b - my) * (b - my);
    }
    if sxx <= 1e-12 || syy <= 1e-12 {
        return 0.0;
    }
    (sxy / (sxx.sqrt() * syy.sqrt())).clamp(-1.0, 1.0)
}

/// Build the pairwise evidence table. Every channel is computed and reported; none
/// is folded into the others.
pub fn pair_evidence(
    trajectories: &[Trajectory],
    boundary: &[BoundaryEvidence],
    cfg: &DiscoveryConfig,
) -> Vec<PairEvidence> {
    let usable: Vec<&Trajectory> = trajectories
        .iter()
        .filter(|t| t.samples.len() >= cfg.min_trajectory_windows)
        .collect();
    let mut out = Vec::new();
    for i in 0..usable.len() {
        for j in (i + 1)..usable.len() {
            let a = usable[i];
            let b = usable[j];
            let ma = a.mean_residual();
            let mb = b.mean_residual();
            let motion_distance =
                (((ma[0] - mb[0]) as f64).powi(2) + ((ma[1] - mb[1]) as f64).powi(2)).sqrt();
            let change_corr = correlation(&change_series(a), &change_series(b));
            let (ca, cb) = (
                a.samples.last().map(|s| s.colour).unwrap_or([0.0; 3]),
                b.samples.last().map(|s| s.colour).unwrap_or([0.0; 3]),
            );
            let appearance =
                (((ca[0] - cb[0]).powi(2) + (ca[1] - cb[1]).powi(2) + (ca[2] - cb[2]).powi(2))
                    .sqrt()
                    / (3.0f32).sqrt()) as f64;
            let (aa, ab) = (
                a.samples.last().map(|s| s.area).unwrap_or(1.0).max(1.0),
                b.samples.last().map(|s| s.area).unwrap_or(1.0).max(1.0),
            );
            let size_ratio = (aa.min(ab) / aa.max(ab)).max(0.0);
            let centroid_distance = match (a.samples.last(), b.samples.last()) {
                (Some(sa), Some(sb)) => ((sa.centroid[0] - sb.centroid[0]).powi(2)
                    + (sa.centroid[1] - sb.centroid[1]).powi(2))
                .sqrt(),
                _ => f64::INFINITY,
            };
            let mut supporting = Vec::new();
            if motion_distance <= cfg.motion_tolerance_px {
                supporting.push("motion".to_string());
            }
            if change_corr >= cfg.change_correlation_min {
                supporting.push("change".to_string());
            }
            if appearance <= cfg.appearance_tolerance {
                supporting.push("appearance".to_string());
            }
            if size_ratio >= 1.0 - cfg.size_ratio_tolerance {
                supporting.push("size".to_string());
            }
            let contact_radius = 0.75 * ((aa.sqrt() + ab.sqrt()) as f64);
            if centroid_distance <= contact_radius {
                supporting.push("contact".to_string());
            }
            let boundary_significance = boundary
                .iter()
                .find(|e| {
                    (e.a == a.track_id && e.b == b.track_id)
                        || (e.a == b.track_id && e.b == a.track_id)
                })
                .map(|e| e.significance);
            if boundary_significance
                .map(|s| s <= cfg.boundary_significance_max)
                .unwrap_or(false)
            {
                supporting.push("boundary".to_string());
            }
            out.push(PairEvidence {
                a: a.track_id,
                b: b.track_id,
                motion_distance_px: motion_distance,
                change_correlation: change_corr,
                appearance_distance: appearance,
                size_ratio,
                centroid_distance_px: centroid_distance,
                boundary_significance,
                supporting_count: supporting.len(),
                supporting,
            });
        }
    }
    out
}

/// Evidence that two trajectories belong to one unit, in `[0, 1]`: whether the pair
/// changes together over time, times whether their camera-compensated motion agrees.
///
/// Merge objective on residual-change evidence, in correlation-clustering form. Every
/// pair inside a group contributes `support - 0.5`: positive when the evidence
/// supports the merge, negative when it does not, and the score is the negative sum,
/// so lower is better. There is no denominator, so a large group cannot dilute the
/// average; that dilution is what made the previous objective prefer one group on
/// every scenario. `0.5` is the indifference point of the evidence, not a tuned value.
pub fn support(p: &PairEvidence, cfg: &DiscoveryConfig) -> f64 {
    let change_agreement = ((p.change_correlation + 1.0) / 2.0).clamp(0.0, 1.0);
    let motion_closeness = (-p.motion_distance_px / cfg.motion_tolerance_px.max(1e-9)).exp();
    (change_agreement * motion_closeness).clamp(0.0, 1.0)
}

pub fn objective(pairs: &[PairEvidence], assignment: &[(u64, u32)], cfg: &DiscoveryConfig) -> f64 {
    let group_of = |t: u64| assignment.iter().find(|(id, _)| *id == t).map(|(_, g)| *g);
    let mut signed = 0.0;
    for p in pairs {
        if let (Some(ga), Some(gb)) = (group_of(p.a), group_of(p.b)) {
            if ga == gb {
                signed += support(p, cfg) - 0.5;
            }
        }
    }
    let groups = assignment
        .iter()
        .map(|(_, g)| *g)
        .max()
        .map(|m| m as usize + 1)
        .unwrap_or(0);
    -signed + cfg.group_penalty * groups as f64
}

fn build_partition(
    name: &str,
    channels: &[&str],
    min_support: usize,
    pairs: &[PairEvidence],
    tracks: &[u64],
    cfg: &DiscoveryConfig,
) -> Partition {
    let mut parent: Vec<usize> = (0..tracks.len()).collect();
    fn find(p: &mut Vec<usize>, x: usize) -> usize {
        if p[x] != x {
            let r = find(p, p[x]);
            p[x] = r;
        }
        p[x]
    }
    let idx = |t: u64| tracks.iter().position(|x| *x == t);
    for p in pairs {
        let (Some(ia), Some(ib)) = (idx(p.a), idx(p.b)) else {
            continue;
        };
        let agree = p
            .supporting
            .iter()
            .filter(|s| channels.contains(&s.as_str()))
            .count();
        if agree >= min_support {
            let (ra, rb) = (find(&mut parent, ia), find(&mut parent, ib));
            if ra != rb {
                parent[rb] = ra;
            }
        }
    }
    let mut group_ids: Vec<u32> = Vec::new();
    let mut assignment = Vec::new();
    for (i, t) in tracks.iter().enumerate() {
        let r = find(&mut parent, i);
        let g = match group_ids.iter().position(|x| *x == r as u32) {
            Some(g) => g as u32,
            None => {
                group_ids.push(r as u32);
                (group_ids.len() - 1) as u32
            }
        };
        assignment.push((*t, g));
    }
    let obj = objective(pairs, &assignment, cfg);
    Partition {
        name: name.to_string(),
        assignment,
        groups: group_ids.len(),
        objective: obj,
        channels: channels.iter().map(|s| s.to_string()).collect(),
    }
}

/// Build one absolute response series per candidate entity, from a partition.
///
/// The entity's response is the mean **absolute** camera-compensated residual of its
/// member tracks per window. Averaging absolute responses keeps the shared component;
/// averaging relative offsets between entities would subtract exactly the shared part
/// the factor model is looking for. Fragments of one body end up in the same entity
/// when the partition is right, which is what stops them counting as independent
/// evidence for a shared cause.
pub fn entity_series(
    trajectories: &[Trajectory],
    assignment: &[(u64, u32)],
) -> Vec<crate::factors::absolute::EntitySeries> {
    use std::collections::BTreeMap;
    let group_of = |t: u64| assignment.iter().find(|(id, _)| *id == t).map(|(_, g)| *g);
    let mut acc: BTreeMap<u32, BTreeMap<u32, ([f64; 2], usize)>> = BTreeMap::new();
    for tr in trajectories {
        let Some(g) = group_of(tr.track_id) else {
            continue;
        };
        for sample in &tr.samples {
            let entry = acc
                .entry(g)
                .or_default()
                .entry(sample.window)
                .or_insert(([0.0, 0.0], 0));
            entry.0[0] += sample.residual[0] as f64;
            entry.0[1] += sample.residual[1] as f64;
            entry.1 += 1;
        }
    }
    acc.into_iter()
        .map(|(g, windows)| crate::factors::absolute::EntitySeries {
            entity: g as u64,
            samples: windows
                .into_iter()
                .map(|(w, (sum, n))| {
                    let n = n.max(1) as f64;
                    (w, [sum[0] / n, sum[1] / n])
                })
                .collect(),
        })
        .collect()
}

/// Boundary-graph merge in the Felzenszwalb-Huttenlocher form.
///
/// Nodes are region tracks; edges are shared boundaries, weighted by the boundary-normal
/// residual discontinuity in uncertainty units. An edge is treated as a real boundary
/// only if its strength exceeds the internal variation of both components plus a scale
/// term, so two fragments of one body merge when nothing inside them is as strong as the
/// discontinuity between them, and two different bodies stay apart when their shared
/// boundary is stronger than anything inside either. The scale term comes from config,
/// not from the scene.
///
/// This is the stage the pipeline was missing: the hypothesis scorer could only accept
/// or reject merges one at a time, so fragments of one object were never assembled into
/// a unit, and no method could beat chance on the scenes where that matters.
pub fn boundary_graph_partition(
    boundary: &[BoundaryEvidence],
    tracks: &[u64],
    cfg: &DiscoveryConfig,
) -> Partition {
    let idx = |t: u64| tracks.iter().position(|x| *x == t);
    let mut parent: Vec<usize> = (0..tracks.len()).collect();
    fn find(p: &mut Vec<usize>, x: usize) -> usize {
        if p[x] != x {
            let r = find(p, p[x]);
            p[x] = r;
        }
        p[x]
    }
    // FH internal variation: the largest edge weight already accepted inside a
    // component. A singleton starts at zero, so the first merge is decided by the scale
    // term alone, which is what keeps small isolated fragments from merging into noise.
    let mut internal: Vec<f64> = vec![0.0; tracks.len()];
    let mut size: Vec<usize> = vec![1; tracks.len()];
    let mut edges: Vec<(f64, usize, usize)> = boundary
        .iter()
        .filter_map(|e| {
            let a = idx(e.a)?;
            let b = idx(e.b)?;
            Some((e.significance, a, b))
        })
        .collect();
    edges.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
    for (w, a, b) in edges {
        let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
        if ra == rb {
            continue;
        }
        let k = cfg.boundary_scale;
        let tau_a = internal[ra] + k / size[ra] as f64;
        let tau_b = internal[rb] + k / size[rb] as f64;
        if w <= tau_a && w <= tau_b {
            parent[rb] = ra;
            internal[ra] = w.max(internal[ra]).max(internal[rb]);
            size[ra] += size[rb];
        }
    }
    let mut group_ids: Vec<u32> = Vec::new();
    let mut assignment = Vec::new();
    for (i, t) in tracks.iter().enumerate() {
        let r = find(&mut parent, i);
        let g = match group_ids.iter().position(|x| *x == r as u32) {
            Some(g) => g as u32,
            None => {
                group_ids.push(r as u32);
                (group_ids.len() - 1) as u32
            }
        };
        assignment.push((*t, g));
    }
    Partition {
        name: "boundary_graph_merge".to_string(),
        groups: group_ids.len(),
        objective: 0.0,
        channels: vec!["boundary".to_string()],
        assignment,
    }
}

/// Run discovery over the run's trajectories.
pub fn discover(
    trajectories: &[Trajectory],
    boundary: &[BoundaryEvidence],
    cfg: &DiscoveryConfig,
) -> DiscoveryReport {
    let usable: Vec<&Trajectory> = trajectories
        .iter()
        .filter(|t| t.samples.len() >= cfg.min_trajectory_windows)
        .collect();
    let tracks: Vec<u64> = usable.iter().map(|t| t.track_id).collect();
    let pairs = pair_evidence(trajectories, boundary, cfg);
    let mut hypotheses = Vec::new();
    // Competing hypotheses over different channel subsets, not one weighted sum.
    hypotheses.push(build_partition(
        "motion_only",
        &["motion"],
        1,
        &pairs,
        &tracks,
        cfg,
    ));
    hypotheses.push(build_partition(
        "multi_signal_majority",
        &[
            "motion",
            "change",
            "appearance",
            "size",
            "contact",
            "boundary",
        ],
        cfg.support_majority,
        &pairs,
        &tracks,
        cfg,
    ));
    hypotheses.push(build_partition(
        "multi_signal_strict",
        &[
            "motion",
            "change",
            "appearance",
            "size",
            "contact",
            "boundary",
        ],
        cfg.support_strict,
        &pairs,
        &tracks,
        cfg,
    ));
    hypotheses.push(boundary_graph_partition(boundary, &tracks, cfg));
    hypotheses.push(build_partition(
        "boundary_led",
        &["boundary", "change", "motion"],
        2,
        &pairs,
        &tracks,
        cfg,
    ));
    hypotheses.push(build_partition(
        "change_led",
        &["change", "motion"],
        2,
        &pairs,
        &tracks,
        cfg,
    ));

    let mut order: Vec<usize> = (0..hypotheses.len()).collect();
    order.sort_by(|a, b| {
        hypotheses[*a]
            .objective
            .partial_cmp(&hypotheses[*b].objective)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let (best, second) = (order[0], order.get(1).copied());
    let margin = match second {
        Some(s) => hypotheses[s].objective - hypotheses[best].objective,
        None => f64::INFINITY,
    };
    // Abstain when two hypotheses explain the evidence about equally well.
    let selected = if margin >= cfg.objective_tie_margin {
        Some(best)
    } else {
        None
    };
    DiscoveryReport {
        trajectories_considered: tracks.len(),
        pairs,
        hypotheses,
        selected,
        ambiguity_margin: margin,
        channels_used: vec![
            "motion".into(),
            "change".into(),
            "appearance".into(),
            "size".into(),
            "contact".into(),
            "boundary".into(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trajectory::TrajectorySample;

    fn traj(id: u64, colour: [f32; 3], residual: [f32; 2], change: f32) -> Trajectory {
        Trajectory {
            track_id: id,
            samples: (0..6)
                .map(|w| TrajectorySample {
                    window: w,
                    frame: w,
                    centroid: [w as f64 * 2.0, 10.0],
                    area: 40.0,
                    colour,
                    residual,
                    residual_uncertainty_px: 0.1,
                    change_energy: Some(change),
                    visible: true,
                })
                .collect(),
            gaps: 0,
            parents: Vec::new(),
            children: Vec::new(),
            mean_association_cost: 0.0,
        }
    }

    #[test]
    fn channels_are_reported_separately() {
        let a = traj(1, [0.2, 0.5, 0.7], [0.0, 0.0], 0.4);
        let b = traj(2, [0.2, 0.5, 0.7], [0.0, 0.0], 0.4);
        let cfg = DiscoveryConfig::default();
        let pairs = pair_evidence(&[a, b], &[], &cfg);
        assert_eq!(pairs.len(), 1);
        assert!(pairs[0].supporting.contains(&"motion".to_string()));
        assert!(pairs[0].supporting.contains(&"appearance".to_string()));
        assert!(pairs[0].supporting_count >= 3);
    }

    #[test]
    fn different_objects_are_not_merged_by_strict_hypothesis() {
        let a = traj(1, [0.2, 0.5, 0.7], [0.0, 0.0], 0.9);
        let b = traj(2, [0.8, 0.2, 0.1], [4.0, 0.0], 0.05);
        let cfg = DiscoveryConfig::default();
        let report = discover(&[a, b], &[], &cfg);
        let strict = report
            .hypotheses
            .iter()
            .find(|h| h.name == "multi_signal_strict")
            .unwrap();
        assert_eq!(strict.groups, 2);
    }

    #[test]
    fn a_supported_merge_beats_leaving_them_apart() {
        // Two trajectories that move alike and change together: the evidence supports
        // one unit, so a partition that keeps them together must score better than one
        // that splits them.
        let a = traj(1, [0.2, 0.5, 0.7], [0.0, 0.0], 0.6);
        let b = traj(2, [0.2, 0.5, 0.7], [0.0, 0.0], 0.6);
        let cfg = DiscoveryConfig::default();
        let pairs = pair_evidence(&[a, b], &[], &cfg);
        let together = vec![(1u64, 0u32), (2, 0)];
        let apart = vec![(1u64, 0u32), (2, 1)];
        assert!(
            objective(&pairs, &together, &cfg) < objective(&pairs, &apart, &cfg),
            "supported merge must cost less than a split"
        );
    }

    #[test]
    fn an_unsupported_merge_costs_more_than_leaving_them_apart() {
        // Different colour, different motion, and a change series that does not
        // agree: merging them must be the expensive option, so the one-group
        // partition cannot win by existing.
        let a = traj(1, [0.2, 0.5, 0.7], [0.0, 0.0], 0.9);
        let b = traj(2, [0.8, 0.2, 0.1], [6.0, 0.0], 0.9);
        let cfg = DiscoveryConfig::default();
        let pairs = pair_evidence(&[a, b], &[], &cfg);
        let together = vec![(1u64, 0u32), (2, 0)];
        let apart = vec![(1u64, 0u32), (2, 1)];
        assert!(
            objective(&pairs, &apart, &cfg) < objective(&pairs, &together, &cfg),
            "unsupported merge must cost more than a split"
        );
    }

    #[test]
    fn tied_hypotheses_abstain_rather_than_choose() {
        let a = traj(1, [0.2, 0.5, 0.7], [0.0, 0.0], 0.5);
        let b = traj(2, [0.2, 0.5, 0.7], [0.0, 0.0], 0.5);
        let cfg = DiscoveryConfig {
            objective_tie_margin: 1e9,
            ..DiscoveryConfig::default()
        };
        let report = discover(&[a, b], &[], &cfg);
        assert!(report.selected.is_none());
    }
}
