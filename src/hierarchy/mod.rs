//! Hierarchy hypotheses, MDL objective, bounded beam-greedy search and ambiguity
//! sets (V2 section 10).
//!
//! A hypothesis is a partition of the candidate units into groups, each merged
//! group carrying the relation family that explains its members. The objective
//! is a code length:
//!
//! ```text
//! L(H) = L_structure + L_parameters + L_dynamics + L_data|H
//! ```
//!
//! `L_data|H` is the sum of held-out normalised predictive errors of the chosen
//! families, so it is a predictive residual code and not a log likelihood. The
//! search is a bounded beam-greedy over a candidate move set, approximate by
//! construction and never reported as optimal.

use serde::{Deserialize, Serialize};

use crate::config::HierarchyConfig;
use crate::relations::{PairComparison, RelationKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Merge {
    pub a: u32,
    pub b: u32,
    pub kind: RelationKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HierarchyHypothesis {
    /// Candidate unit ids that are separate units in this hypothesis.
    pub units: Vec<u32>,
    /// Merged pairs with the relation family that explains them.
    pub merges: Vec<Merge>,
}

impl HierarchyHypothesis {
    pub fn singletons(units: &[u32]) -> Self {
        Self {
            units: units.to_vec(),
            merges: Vec::new(),
        }
    }
    /// Representative of `unit`'s component, by union-find over the merges.
    /// Walking the merge list edge by edge oscillates on a single edge, so the
    /// component is resolved properly instead.
    pub fn parent_of(&self, unit: u32) -> u32 {
        let mut label: std::collections::HashMap<u32, u32> =
            self.units.iter().map(|u| (*u, *u)).collect();
        let mut find = |label: &mut std::collections::HashMap<u32, u32>, mut x: u32| -> u32 {
            while let Some(p) = label.get(&x).copied() {
                if p == x {
                    return x;
                }
                x = p;
            }
            x
        };
        for m in &self.merges {
            let ra = find(&mut label, m.a);
            let rb = find(&mut label, m.b);
            if ra != rb {
                let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
                label.insert(hi, lo);
            }
        }
        find(&mut label, unit)
    }

    pub fn merged(&self, a: u32, b: u32) -> bool {
        self.parent_of(a) == self.parent_of(b)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CodeLength {
    pub structure_bits: f64,
    pub parameter_bits: f64,
    pub dynamics_bits: f64,
}

impl CodeLength {
    pub fn total(&self) -> f64 {
        self.structure_bits + self.parameter_bits + self.dynamics_bits
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HierarchyScore {
    pub code: CodeLength,
    pub data_loss: f64,
    /// `code.total() + data_loss`, the objective that is ranked.
    pub total: f64,
}

/// Number of free parameters a family carries, for the parameter code length.
fn family_params(kind: RelationKind) -> f64 {
    match kind {
        RelationKind::RigidConstraint => 2.0,
        RelationKind::ArticulatedConstraint => 1.0,
        RelationKind::Contact => 2.0,
        RelationKind::DeformableCoupling => 0.0,
        RelationKind::FluidLikeCoupling => 2.0,
        RelationKind::CommonFactor => 4.0,
        RelationKind::IndependentDynamics => 4.0,
        RelationKind::UnknownDynamics => 0.0,
    }
}

pub fn encode_hierarchy(h: &HierarchyHypothesis, cfg: &HierarchyConfig) -> CodeLength {
    let n = h.units.len().max(1) as f64;
    let k = h.merges.len() as f64;
    let structure_bits = cfg.structure_bits_per_unit * n + cfg.structure_bits_per_edge * k;
    let parameter_bits: f64 = h
        .merges
        .iter()
        .map(|m| family_params(m.kind) * cfg.bits_per_parameter)
        .sum();
    let dynamics_bits = cfg.dynamics_bits_per_family * k;
    CodeLength {
        structure_bits,
        parameter_bits,
        dynamics_bits,
    }
}

fn pair_loss(pairs: &[PairComparison], a: u32, b: u32, kind: RelationKind) -> f64 {
    let Some(p) = pairs
        .iter()
        .find(|p| (p.a == a && p.b == b) || (p.a == b && p.b == a))
    else {
        // No compared pair: the merge is not supported by any held-out evidence,
        // and it is charged as if it explained nothing.
        return 1.0;
    };
    p.ranked
        .iter()
        .find(|s| s.kind == kind)
        .map(|s| s.score)
        .unwrap_or(1.0)
}

/// Score a hypothesis: code length plus the held-out predictive error of every
/// merged pair, with unmerged units charged the independent-dynamics loss for the
/// pairs they leave unexplained.
pub fn score_hierarchy(
    h: &HierarchyHypothesis,
    pairs: &[PairComparison],
    cfg: &HierarchyConfig,
) -> HierarchyScore {
    let code = encode_hierarchy(h, cfg);
    let mut data_loss = 0.0;
    for p in pairs {
        if h.merged(p.a, p.b) {
            let kind = h
                .merges
                .iter()
                .find(|m| (m.a == p.a && m.b == p.b) || (m.a == p.b && m.b == p.a))
                .map(|m| m.kind)
                .unwrap_or(RelationKind::UnknownDynamics);
            data_loss += pair_loss(pairs, p.a, p.b, kind);
        } else {
            data_loss += pair_loss(pairs, p.a, p.b, RelationKind::IndependentDynamics);
        }
    }
    HierarchyScore {
        code,
        data_loss,
        total: code.total() + data_loss,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchMove {
    Merge { a: u32, b: u32, kind: RelationKind },
    Unmerge { a: u32, b: u32 },
    ChangeFamily { a: u32, b: u32, kind: RelationKind },
}

pub fn generate_search_moves(
    h: &HierarchyHypothesis,
    pairs: &[PairComparison],
    cfg: &HierarchyConfig,
) -> Vec<SearchMove> {
    let mut moves = Vec::new();
    for p in pairs {
        if !h.merged(p.a, p.b) {
            if h.merges.len() >= cfg.max_merges as usize {
                continue;
            }
            // Only families that survived the ambiguity margin are merge candidates.
            for kind in p.in_play.iter().take(cfg.max_family_candidates as usize) {
                moves.push(SearchMove::Merge {
                    a: p.a,
                    b: p.b,
                    kind: *kind,
                });
            }
        } else {
            moves.push(SearchMove::Unmerge { a: p.a, b: p.b });
            for kind in p.in_play.iter().take(cfg.max_family_candidates as usize) {
                moves.push(SearchMove::ChangeFamily {
                    a: p.a,
                    b: p.b,
                    kind: *kind,
                });
            }
        }
    }
    moves
}

pub fn apply_move(h: &HierarchyHypothesis, mv: &SearchMove) -> HierarchyHypothesis {
    let mut next = h.clone();
    match mv {
        SearchMove::Merge { a, b, kind } => {
            next.merges.push(Merge {
                a: *a,
                b: *b,
                kind: *kind,
            });
        }
        SearchMove::Unmerge { a, b } => {
            next.merges
                .retain(|m| !((m.a == *a && m.b == *b) || (m.a == *b && m.b == *a)));
        }
        SearchMove::ChangeFamily { a, b, kind } => {
            for m in next.merges.iter_mut() {
                if (m.a == *a && m.b == *b) || (m.a == *b && m.b == *a) {
                    m.kind = *kind;
                }
            }
        }
    }
    next
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub ranked: Vec<(HierarchyHypothesis, HierarchyScore)>,
    pub iterations: u32,
    pub moves_evaluated: u64,
    /// Declared complexity of the search, from V2 10.3, evaluated with the
    /// measured quantities. Not a claim of optimality.
    pub complexity_estimate: f64,
    pub approximate: bool,
}

pub fn beam_greedy_search(
    initial: &HierarchyHypothesis,
    pairs: &[PairComparison],
    cfg: &HierarchyConfig,
) -> SearchResult {
    let mut beam: Vec<(HierarchyHypothesis, HierarchyScore)> =
        vec![(initial.clone(), score_hierarchy(initial, pairs, cfg))];
    let mut moves_evaluated = 0u64;
    let mut iterations = 0u32;
    let edges = pairs.len().max(1) as f64;
    for _ in 0..cfg.beam_iterations {
        iterations += 1;
        // Incumbents stay in the pool: a beam of moves alone can walk the search
        // away from the best hypothesis it already has.
        let mut candidates: Vec<(HierarchyHypothesis, HierarchyScore)> = beam.clone();
        for (h, _) in &beam {
            for mv in generate_search_moves(h, pairs, cfg) {
                moves_evaluated += 1;
                let next = apply_move(h, &mv);
                let score = score_hierarchy(&next, pairs, cfg);
                candidates.push((next, score));
            }
        }
        if candidates.is_empty() {
            break;
        }
        candidates.sort_by(|a, b| {
            a.1.total
                .partial_cmp(&b.1.total)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        candidates.dedup_by(|a, b| a.0 == b.0);
        candidates.truncate(cfg.beam_width as usize);
        let improved = candidates
            .first()
            .map(|c| beam.first().map(|b| c.1.total < b.1.total - 1e-12).unwrap_or(true))
            .unwrap_or(false);
        beam = candidates;
        if !improved {
            break;
        }
    }
    let beam_width = cfg.beam_width as f64;
    let k_iter = iterations as f64;
    let log_term = (beam_width * edges).max(2.0).ln();
    let complexity_estimate = k_iter * beam_width * edges * (1.0 + log_term);
    SearchResult {
        ranked: beam,
        iterations,
        moves_evaluated,
        complexity_estimate,
        approximate: true,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HierarchyAmbiguitySet {
    pub hypotheses: Vec<HierarchyHypothesis>,
    pub scores: Vec<f64>,
    pub missing_observation: String,
    pub identifiable: bool,
    pub abstain_reason: Option<String>,
}

/// Keep every hypothesis within the calibrated margin of the best one.
pub fn build_ambiguity_sets(
    ranked: &[(HierarchyHypothesis, HierarchyScore)],
    margin: f64,
    has_intervention: bool,
) -> Vec<HierarchyAmbiguitySet> {
    let Some(best) = ranked.first() else {
        return Vec::new();
    };
    let limit = best.1.total + margin;
    let kept: Vec<(HierarchyHypothesis, HierarchyScore)> = ranked
        .iter()
        .filter(|(_, s)| s.total <= limit)
        .cloned()
        .collect();
    if kept.len() < 2 {
        return Vec::new();
    }
    let identifiable = has_intervention;
    vec![HierarchyAmbiguitySet {
        hypotheses: kept.iter().map(|(h, _)| h.clone()).collect(),
        scores: kept.iter().map(|(_, s)| s.total).collect(),
        missing_observation: if has_intervention {
            "a localized intervention on one candidate unit with the response of the others measured"
                .to_string()
        } else {
            "a localized intervention on one candidate unit with the response of the others measured; no actuator is available in this benchmark, so the distinction is not identifiable here"
                .to_string()
        },
        identifiable,
        abstain_reason: if identifiable {
            None
        } else {
            Some("no safe discriminating intervention exists in the passive benchmark".to_string())
        },
    }]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HierarchyReport {
    pub initial: HierarchyHypothesis,
    pub best: HierarchyHypothesis,
    pub best_score: HierarchyScore,
    pub ranked: Vec<(HierarchyHypothesis, HierarchyScore)>,
    pub ambiguity_sets: Vec<HierarchyAmbiguitySet>,
    pub search: SearchResult,
}

pub fn analyse(pairs: &[PairComparison], cfg: &HierarchyConfig) -> HierarchyReport {
    let mut units: Vec<u32> = Vec::new();
    for p in pairs {
        if !units.contains(&p.a) {
            units.push(p.a);
        }
        if !units.contains(&p.b) {
            units.push(p.b);
        }
    }
    units.sort_unstable();
    let initial = HierarchyHypothesis::singletons(&units);
    let search = beam_greedy_search(&initial, pairs, cfg);
    let best = search
        .ranked
        .first()
        .map(|(h, _)| h.clone())
        .unwrap_or_else(|| initial.clone());
    let best_score = search
        .ranked
        .first()
        .map(|(_, s)| s.clone())
        .unwrap_or_else(|| score_hierarchy(&initial, pairs, cfg));
    let ambiguity_sets = build_ambiguity_sets(&search.ranked, cfg.ambiguity_margin, false);
    HierarchyReport {
        initial,
        best,
        best_score,
        ranked: search.ranked.clone(),
        ambiguity_sets,
        search,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relations::PredictiveScore;

    fn cfg() -> HierarchyConfig {
        HierarchyConfig {
            beam_width: 4,
            beam_iterations: 6,
            max_merges: 4,
            max_family_candidates: 3,
            structure_bits_per_unit: 2.0,
            structure_bits_per_edge: 1.0,
            bits_per_parameter: 0.5,
            dynamics_bits_per_family: 1.0,
            ambiguity_margin: 0.05,
        }
    }

    fn comparison(a: u32, b: u32, scores: &[(RelationKind, f64)], in_play: Vec<RelationKind>) -> PairComparison {
        let mut ranked: Vec<PredictiveScore> = scores
            .iter()
            .map(|(k, s)| PredictiveScore {
                kind: *k,
                heldout_loss: *s,
                parameter_count: family_params(*k) as usize,
                observations: 10,
                score: *s,
                loss_kind: "normalised_predictive_error".to_string(),
            })
            .collect();
        ranked.sort_by(|x, y| x.score.partial_cmp(&y.score).unwrap_or(std::cmp::Ordering::Equal));
        PairComparison {
            a,
            b,
            observations: 10,
            best: ranked[0].kind,
            ranked,
            in_play,
            ambiguous: true,
            missing_to_resolve: Vec::new(),
        }
    }

    #[test]
    fn merging_is_only_taken_when_the_code_length_pays_for_it() {
        // Two units whose joint relation is explained far better than
        // independently: the merge must be taken.
        let pairs = vec![comparison(
            0,
            1,
            &[
                (RelationKind::ArticulatedConstraint, 0.01),
                (RelationKind::IndependentDynamics, 5.0),
            ],
            vec![RelationKind::ArticulatedConstraint],
        )];
        let c = cfg();
        let report = analyse(&pairs, &c);
        assert!(
            report.best.merges.len() == 1,
            "expected a merge, got {:?}",
            report.best
        );
        let initial_score = score_hierarchy(&report.initial, &pairs, &c);
        assert!(
            report.best_score.total < initial_score.total,
            "merged {} should beat unmerged {}",
            report.best_score.total,
            initial_score.total
        );
    }

    #[test]
    fn independent_units_are_left_unmerged_when_that_is_cheaper() {
        // Independent motion is the best explanation, so merging must cost more.
        let pairs = vec![comparison(
            0,
            1,
            &[
                (RelationKind::IndependentDynamics, 0.01),
                (RelationKind::RigidConstraint, 4.0),
            ],
            vec![RelationKind::IndependentDynamics],
        )];
        let c = cfg();
        let report = analyse(&pairs, &c);
        assert!(
            report.best.merges.is_empty(),
            "expected no merge, got {:?}",
            report.best
        );
    }

    #[test]
    fn search_is_reported_as_approximate_with_a_complexity_estimate() {
        let pairs = vec![comparison(
            0,
            1,
            &[
                (RelationKind::ArticulatedConstraint, 0.01),
                (RelationKind::IndependentDynamics, 5.0),
            ],
            vec![RelationKind::ArticulatedConstraint],
        )];
        let c = cfg();
        let report = analyse(&pairs, &c);
        assert!(report.search.approximate);
        assert!(report.search.complexity_estimate > 0.0);
        assert!(report.search.moves_evaluated > 0);
    }

    #[test]
    fn ambiguity_set_names_the_missing_intervention_and_abstains() {
        let h1 = HierarchyHypothesis {
            units: vec![0, 1],
            merges: vec![Merge {
                a: 0,
                b: 1,
                kind: RelationKind::ArticulatedConstraint,
            }],
        };
        let h2 = HierarchyHypothesis::singletons(&[0, 1]);
        let ranked = vec![
            (
                h1,
                HierarchyScore {
                    code: CodeLength {
                        structure_bits: 1.0,
                        parameter_bits: 0.0,
                        dynamics_bits: 0.0,
                    },
                    data_loss: 0.5,
                    total: 1.5,
                },
            ),
            (
                h2,
                HierarchyScore {
                    code: CodeLength {
                        structure_bits: 1.0,
                        parameter_bits: 0.0,
                        dynamics_bits: 0.0,
                    },
                    data_loss: 0.52,
                    total: 1.52,
                },
            ),
        ];
        let sets = build_ambiguity_sets(&ranked, 0.05, false);
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].hypotheses.len(), 2);
        assert!(!sets[0].identifiable);
        assert!(sets[0].missing_observation.contains("intervention"));
        assert!(sets[0].abstain_reason.is_some());
    }
}
