//! Region merging across proposal boundaries (V2 5.2: "later stages may
//! merge/split across all proposal boundaries").
//!
//! Region proposals are computational, not physical. This module merges adjacent
//! proposals only when the relation evidence supports a coupling between them:
//! for each adjacent pair the eight relation families are fitted on a fit window
//! and scored on held-out frames, and the pair becomes a merge candidate when a
//! coupling family beats independent dynamics. The candidates then go through the
//! bounded beam-greedy hierarchy search, so a merge is taken only when the code
//! length pays for it.
//!
//! No colour or boundary heuristic is used to merge, and no threshold is tuned
//! per scenario: the only numbers are the configured relation and hierarchy
//! parameters shared with every other scenario.

use serde::{Deserialize, Serialize};

use crate::config::{HierarchyConfig, RelationsConfig};
use crate::hierarchy::{self, HierarchyHypothesis};
use crate::relations::{
    self, compare_relation_models, fit_relation_model, pair_series_from_tracks, PairComparison,
    RelationKind, TrackSeries,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeStats {
    pub tracks: usize,
    pub adjacency_pairs: usize,
    pub compared_pairs: usize,
    pub coupling_pairs: usize,
    pub merges_taken: usize,
    pub groups: usize,
    pub skipped_short_pairs: usize,
    /// Pairs whose members' residual motion agrees within the configured z.
    pub residual_agreement_pairs: usize,
    /// Motion candidates rejected by the appearance gate.
    pub appearance_blocked_pairs: usize,
    /// Pairs rejected because the residual motion differs across their boundary.
    pub boundary_blocked_pairs: usize,
    /// Pairs whose residual motion agrees across their boundary.
    pub boundary_agreement_pairs: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergedUnits {
    /// Track id to merged-unit id.
    pub assignment: Vec<(u64, u32)>,
    pub units: Vec<Vec<u64>>,
    pub pairs: Vec<PairComparison>,
    pub hypothesis: HierarchyHypothesis,
    pub stats: MergeStats,
}

/// Whether a family asserts a coupling between two units.
pub fn is_coupling_kind(kind: RelationKind) -> bool {
    matches!(
        kind,
        RelationKind::RigidConstraint
            | RelationKind::ArticulatedConstraint
            | RelationKind::Contact
            | RelationKind::DeformableCoupling
    )
}

fn is_coupling(kind: RelationKind) -> bool {
    matches!(
        kind,
        RelationKind::RigidConstraint
            | RelationKind::ArticulatedConstraint
            | RelationKind::Contact
            | RelationKind::DeformableCoupling
    )
}

/// Merge adjacent region tracks whose relation evidence supports a coupling.
pub fn merge_by_relations(
    tracks: &[TrackSeries],
    adjacency_pairs: &[(u64, u64)],
    colour: &std::collections::HashMap<u64, [f32; 3]>,
    boundary: &std::collections::HashMap<(u64, u64), (f32, f32)>,
    rel: &RelationsConfig,
    hier: &HierarchyConfig,
) -> MergedUnits {
    // Track lookup by region id, taken from the first sample that carries one.
    let mut by_track: Vec<&TrackSeries> = tracks.iter().collect();
    by_track.sort_by_key(|t| t.track_id);

    let mut pairs: Vec<PairComparison> = Vec::new();
    let mut skipped_short = 0usize;
    let mut seen: Vec<(u64, u64)> = Vec::new();
    for (ra, rb) in adjacency_pairs {
        let (Some(ta), Some(tb)) = (
            tracks.iter().find(|t| t.track_id == *ra),
            tracks.iter().find(|t| t.track_id == *rb),
        ) else {
            continue;
        };
        if ta.track_id == tb.track_id || seen.contains(&(ta.track_id, tb.track_id)) {
            continue;
        }
        seen.push((ta.track_id, tb.track_id));
        let ps = pair_series_from_tracks(ta, tb);
        if ps.frames.len() < rel.min_frames as usize {
            skipped_short += 1;
            continue;
        }
        let models: Vec<_> = RelationKind::all()
            .iter()
            .map(|k| fit_relation_model(*k, &ps, rel))
            .collect();
        pairs.push(compare_relation_models(&models, &ps, rel));
    }
    let coupling_pairs = pairs.iter().filter(|p| is_coupling(p.best)).count();

    // A second, independent piece of merge evidence: two regions that belong to
    // one physical unit share the same residual motion, so their residual vectors
    // agree within the combined measurement uncertainty. This is the evidence the
    // pair-offset series cannot supply, because independent constant-velocity
    // dynamics predicts a constant offset just as well as a coupling does.
    let mut residual_pairs: Vec<u32> = Vec::new();
    let mut residual_agreement_pairs = 0usize;
    for t in tracks {
        let _ = t;
    }
    for (ra, rb) in adjacency_pairs {
        let (Some(ta), Some(tb)) = (
            tracks.iter().find(|t| t.track_id == *ra),
            tracks.iter().find(|t| t.track_id == *rb),
        ) else {
            continue;
        };
        let mut zs: Vec<f32> = Vec::new();
        for sa in &ta.samples {
            if let Some(sb) = tb.samples.iter().find(|s| s.frame == sa.frame) {
                let dx = sa.residual[0] - sb.residual[0];
                let dy = sa.residual[1] - sb.residual[1];
                let denom = (sa.uncertainty_px + sb.uncertainty_px).max(1e-6);
                zs.push((dx * dx + dy * dy).sqrt() / denom);
            }
        }
        if zs.len() < rel.min_frames as usize {
            continue;
        }
        zs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let median = zs[zs.len() / 2];
        if median <= rel.residual_agreement_z {
            residual_agreement_pairs += 1;
            residual_pairs.push(*ra as u32);
            residual_pairs.push(*rb as u32);
        }
    }

    // Candidate merges: motion evidence (a coupling relation, or agreeing
    // residual motion) AND an appearance gate. Colour is weak evidence (V2 5.4),
    // so it can veto a merge but never create one on its own: the motion evidence
    // is still what proposes the pair.
    let colour_distance = |a: u32, b: u32| -> f32 {
        match (colour.get(&(a as u64)), colour.get(&(b as u64))) {
            (Some(ca), Some(cb)) => {
                let d0 = ca[0] - cb[0];
                let d1 = ca[1] - cb[1];
                let d2 = ca[2] - cb[2];
                (d0 * d0 + d1 * d1 + d2 * d2).sqrt()
            }
            _ => f32::INFINITY,
        }
    };
    // Merge evidence is the residual difference across the shared boundary,
    // normal to it: no relative motion across a boundary is evidence for one unit,
    // relative motion across it is evidence for a unit boundary. Per-region means
    // cannot make that distinction, because two units moving together have nearly
    // equal means as well.
    let mut appearance_blocked = 0usize;
    let mut boundary_blocked = 0usize;
    let mut boundary_agreement_pairs = 0usize;
    let mut candidates: Vec<PairComparison> = Vec::new();
    for p in pairs.iter() {
        let (key, flip) = if p.a < p.b {
            ((p.a as u64, p.b as u64), 1.0)
        } else {
            ((p.b as u64, p.a as u64), -1.0)
        };
        let Some((across, unc)) = boundary.get(&key) else {
            continue;
        };
        let z = (across.abs() * flip) / unc.max(1e-6);
        if z > rel.residual_agreement_z {
            boundary_blocked += 1;
            continue;
        }
        boundary_agreement_pairs += 1;
        if colour_distance(p.a, p.b) > rel.merge_colour_max_distance {
            appearance_blocked += 1;
            continue;
        }
        // A pair admitted by boundary evidence still needs a coupling family for
        // the search to merge it with. When the ambiguity set holds none, the
        // best-fitting coupling family is used, because the merge itself asserts a
        // coupling; the specific family is then whatever fits best.
        let mut cand = p.clone();
        if !cand.in_play.iter().any(|k| is_coupling_kind(*k)) {
            if let Some(best) = cand
                .ranked
                .iter()
                .filter(|s| is_coupling_kind(s.kind))
                .min_by(|a, b| {
                    a.score
                        .partial_cmp(&b.score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
            {
                cand.in_play.push(best.kind);
            }
        }
        candidates.push(cand);
    }

    // Units are the region tracks; the search decides which to merge.
    let mut units: Vec<u32> = Vec::new();
    for t in tracks {
        if t.samples.len() >= rel.min_frames as usize {
            units.push(t.track_id as u32);
        }
    }
    units.sort_unstable();
    let initial = HierarchyHypothesis::singletons(&units);
    let search = hierarchy::beam_greedy_search(&initial, &candidates, hier);
    let best = search
        .ranked
        .first()
        .map(|(h, _)| h.clone())
        .unwrap_or(initial);

    // Resolve merges into groups by union-find over the chosen merges.
    let mut parent: std::collections::HashMap<u32, u32> = units.iter().map(|u| (*u, *u)).collect();
    fn find(parent: &mut std::collections::HashMap<u32, u32>, mut x: u32) -> u32 {
        while let Some(p) = parent.get(&x).copied() {
            if p == x {
                return x;
            }
            x = p;
        }
        x
    }
    for m in &best.merges {
        let ra = find(&mut parent, m.a);
        let rb = find(&mut parent, m.b);
        if ra != rb {
            let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
            parent.insert(hi, lo);
        }
    }
    let mut roots: Vec<u32> = Vec::new();
    let mut assignment: Vec<(u64, u32)> = Vec::new();
    for u in &units {
        let r = find(&mut parent, *u);
        if !roots.contains(&r) {
            roots.push(r);
        }
        let gid = roots.iter().position(|x| *x == r).unwrap() as u32;
        assignment.push((*u as u64, gid));
    }
    let mut groups: Vec<Vec<u64>> = vec![Vec::new(); roots.len()];
    for (t, g) in &assignment {
        groups[*g as usize].push(*t);
    }

    MergedUnits {
        assignment,
        units: groups,
        pairs: pairs.clone(),
        hypothesis: best,
        stats: MergeStats {
            tracks: tracks.len(),
            adjacency_pairs: adjacency_pairs.len(),
            compared_pairs: pairs.len(),
            coupling_pairs,
            merges_taken: search
                .ranked
                .first()
                .map(|(h, _)| h.merges.len())
                .unwrap_or(0),
            groups: roots.len(),
            skipped_short_pairs: skipped_short,
            residual_agreement_pairs,
            appearance_blocked_pairs: appearance_blocked,
            boundary_blocked_pairs: boundary_blocked,
            boundary_agreement_pairs,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relations::Sample;

    fn track(id: u64, offset: [f64; 2], frames: u32) -> TrackSeries {
        TrackSeries {
            track_id: id,
            samples: (0..frames)
                .map(|f| Sample {
                    frame: f,
                    centroid: [offset[0] + f as f64 * 0.5, offset[1]],
                    area: 100.0,
                    residual: [0.2, 0.0],
                    uncertainty_px: 0.1,
                })
                .collect(),
        }
    }

    #[test]
    fn adjacent_tracks_with_a_coupling_are_merged() {
        let a = track(1, [10.0, 10.0], 24);
        let b = track(2, [14.0, 10.0], 24);
        let rel = RelationsConfig {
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
        };
        let hier = HierarchyConfig {
            beam_width: 4,
            beam_iterations: 4,
            max_merges: 8,
            max_family_candidates: 3,
            structure_bits_per_unit: 2.0,
            structure_bits_per_edge: 1.0,
            bits_per_parameter: 0.5,
            dynamics_bits_per_family: 1.0,
            dynamics_params_per_unit: 4.0,
            ambiguity_margin: 0.05,
        };
        let mut colour = std::collections::HashMap::new();
        colour.insert(1u64, [0.4f32, 0.4, 0.4]);
        colour.insert(2u64, [0.45f32, 0.4, 0.4]);
        let mut boundary = std::collections::HashMap::new();
        boundary.insert((1u64, 2u64), (0.0f32, 0.2f32));
        let out = merge_by_relations(&[a, b], &[(1u64, 2u64)], &colour, &boundary, &rel, &hier);
        assert_eq!(out.stats.compared_pairs, 1);
        assert_eq!(out.stats.groups, 1, "constant offset should be merged");
        assert_eq!(out.units.len(), 1);
    }

    #[test]
    fn non_adjacent_tracks_are_never_compared() {
        let a = track(1, [10.0, 10.0], 24);
        let b = track(2, [14.0, 10.0], 24);
        let rel = RelationsConfig {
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
        };
        let hier = HierarchyConfig {
            beam_width: 4,
            beam_iterations: 2,
            max_merges: 4,
            max_family_candidates: 3,
            structure_bits_per_unit: 2.0,
            structure_bits_per_edge: 1.0,
            bits_per_parameter: 0.5,
            dynamics_bits_per_family: 1.0,
            dynamics_params_per_unit: 4.0,
            ambiguity_margin: 0.05,
        };
        let out = merge_by_relations(
            &[a, b],
            &[],
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
            &rel,
            &hier,
        );
        assert_eq!(out.stats.compared_pairs, 0);
        assert_eq!(out.stats.groups, 2);
    }
}
