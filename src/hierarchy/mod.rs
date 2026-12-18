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
    /// Component label per unit, computed once by union-find over the merges.
    /// Every per-pair check uses this, so scoring a hypothesis is O(units+merges+
    /// pairs) rather than rebuilding a map per pair.
    pub fn labels(&self) -> Vec<u32> {
        let n = self.units.len();
        let mut parent: Vec<usize> = (0..n).collect();
        fn find(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        for m in &self.merges {
            let (Some(ia), Some(ib)) = (
                self.units.iter().position(|u| *u == m.a),
                self.units.iter().position(|u| *u == m.b),
            ) else {
                continue;
            };
            let ra = find(&mut parent, ia);
            let rb = find(&mut parent, ib);
            if ra != rb {
                parent[rb] = ra;
            }
        }
        self.units
            .iter()
            .enumerate()
            .map(|(i, u)| self.units[find(&mut parent, i)].min(*u))
            .collect()
    }

    /// Representative of `unit`'s component.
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
    // A merged group is ONE unit: the code length must be charged per component,
    // not per member. Charging per member made a merge strictly more expensive
    // than leaving the members separate, so no merge could ever pay for itself.
    let mut components: Vec<u32> = Vec::new();
    for u in &h.units {
        let p = h.parent_of(*u);
        if !components.contains(&p) {
            components.push(p);
        }
    }
    let n = components.len().max(1) as f64;
    let k = h.merges.len() as f64;
    let structure_bits = cfg.structure_bits_per_unit * n + cfg.structure_bits_per_edge * k;
    let parameter_bits = cfg.dynamics_params_per_unit * cfg.bits_per_parameter * n
        + h.merges
            .iter()
            .map(|m| family_params(m.kind) * cfg.bits_per_parameter)
            .sum::<f64>();
    let dynamics_bits = cfg.dynamics_bits_per_family * k;
    CodeLength {
        structure_bits,
        parameter_bits,
        dynamics_bits,
    }
}

/// Change in the objective when two distinct components are merged under
/// `kind`. Positive means the merge costs more than it explains. `data_gain` is
/// the improvement in the pair's held-out loss; `code_penalty` is what the merge
/// pays in structure, edge, family-parameter and dynamics bits.
pub fn merge_delta(
    cfg: &HierarchyConfig,
    kind: RelationKind,
    coupling_loss: f64,
    independent_loss: f64,
) -> (f64, f64, f64) {
    let code_penalty = -cfg.structure_bits_per_unit
        - cfg.dynamics_params_per_unit * cfg.bits_per_parameter
        + cfg.structure_bits_per_edge
        + family_params(kind) * cfg.bits_per_parameter
        + cfg.dynamics_bits_per_family;
    let data_gain = independent_loss - coupling_loss;
    // Objective change = code penalty paid - data gain obtained. Positive means
    // the merge costs more than it explains. An earlier version wrote
    // `data_gain - code_penalty`, which inverted both signs and made every
    // improving merge look like a losing one.
    (code_penalty - data_gain, data_gain, code_penalty)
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
    let labels = h.labels();
    let label_of =
        |u: u32| -> Option<u32> { h.units.iter().position(|x| *x == u).map(|i| labels[i]) };
    let mut data_loss = 0.0;
    for p in pairs {
        let same = matches!((label_of(p.a), label_of(p.b)), (Some(x), Some(y)) if x == y);
        if same {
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
    let labels = h.labels();
    let label_of =
        |u: u32| -> Option<u32> { h.units.iter().position(|x| *x == u).map(|i| labels[i]) };
    for p in pairs {
        let same = matches!((label_of(p.a), label_of(p.b)), (Some(x), Some(y)) if x == y);
        if !same {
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
    /// True when a hypothesis reached `max_merges`, i.e. the cap, not the
    /// evidence, stopped the merges.
    pub max_merges_cap_bound: bool,
}

/// Bounded beam-greedy search.
///
/// Each beam entry is improved by a **greedy multi-merge pass**: from that
/// hypothesis the search repeatedly applies the single strictly improving move
/// until none improves or `max_merges` is reached, then re-scores. Adding one
/// merge per iteration bounds the reachable hypothesis by the iteration count,
/// which cannot get from a region count to an object count; the pass has no such
/// bound beyond `max_merges`, and the pass reports when that cap binds.
///
/// The search remains approximate and is never reported as optimal.
pub fn beam_greedy_search(
    initial: &HierarchyHypothesis,
    pairs: &[PairComparison],
    cfg: &HierarchyConfig,
) -> SearchResult {
    let mut beam: Vec<(HierarchyHypothesis, HierarchyScore)> =
        vec![(initial.clone(), score_hierarchy(initial, pairs, cfg))];
    let mut moves_evaluated = 0u64;
    let mut iterations = 0u32;
    let mut cap_bound = false;
    let edges = pairs.len().max(1) as f64;
    for _ in 0..cfg.beam_iterations {
        iterations += 1;
        // Incumbents stay in the pool: a beam of moves alone can walk the search
        // away from the best hypothesis it already has.
        let mut candidates: Vec<(HierarchyHypothesis, HierarchyScore)> = beam.clone();
        for (h, score) in &beam {
            let mut current = h.clone();
            let mut current_score = score.clone();
            loop {
                if current.merges.len() >= cfg.max_merges as usize {
                    cap_bound = true;
                    break;
                }
                // Incremental delta: a merge of two distinct components changes the
                // code length by a fixed amount and the data term by one pair's
                // loss difference, so the best move is found in one O(pairs) pass
                // instead of re-scoring the whole hypothesis per candidate.
                let labels = current.labels();
                let label_of = |u: u32| -> Option<u32> {
                    current
                        .units
                        .iter()
                        .position(|x| *x == u)
                        .map(|i| labels[i])
                };
                let mut best: Option<(u32, u32, RelationKind, f64)> = None;
                for p in pairs {
                    let same = matches!(
                        (label_of(p.a), label_of(p.b)),
                        (Some(x), Some(y)) if x == y
                    );
                    if same {
                        continue;
                    }
                    let indep = p
                        .ranked
                        .iter()
                        .find(|s| s.kind == RelationKind::IndependentDynamics)
                        .map(|s| s.score)
                        .unwrap_or(1.0);
                    // The pair is already admitted by the merge evidence, so the
                    // family used for the merge is the best-fitting coupling one.
                    // Taking the first `max_family_candidates` of the ambiguity set
                    // instead silently skipped pairs whose top families were
                    // aggregate explanations, which is why almost nothing merged.
                    let coupling_kinds: Vec<(RelationKind, f64)> = p
                        .ranked
                        .iter()
                        .filter(|s| crate::units::merge::is_coupling_kind(s.kind))
                        .map(|s| (s.kind, s.score))
                        .collect();
                    for (kind, coupling) in coupling_kinds.iter().take(1) {
                        let kind = kind;
                        let coupling = *coupling;
                        let (delta, _, _) = merge_delta(cfg, *kind, coupling, indep);
                        moves_evaluated += 1;
                        if best.as_ref().map(|b| delta < b.3).unwrap_or(true) {
                            best = Some((p.a, p.b, *kind, delta));
                        }
                    }
                }
                let trace = std::env::var("MERGE_TRACE").is_ok();
                if trace {
                    eprintln!(
                        "[merge] pairs={} merges={} best={:?} score_before={:.3}",
                        pairs.len(),
                        current.merges.len(),
                        best.as_ref().map(|b| (b.0, b.1, b.2, b.3)),
                        current_score.total
                    );
                }
                match best {
                    Some((a, b, kind, delta)) if delta < -1e-12 => {
                        current = apply_move(&current, &SearchMove::Merge { a, b, kind });
                        let after = score_hierarchy(&current, pairs, cfg);
                        if trace {
                            eprintln!(
                                "[merge] applied ({a},{b}) -> merges={} score_after={:.3} data={:.3} code={:.3}",
                                current.merges.len(),
                                after.total,
                                after.data_loss,
                                after.code.total()
                            );
                        }
                        current_score = after;
                        candidates.push((current.clone(), current_score.clone()));
                    }
                    _ => break,
                }
            }
        }
        candidates.sort_by(|a, b| {
            a.1.total
                .partial_cmp(&b.1.total)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        candidates.dedup_by(|a, b| a.0 == b.0);
        candidates.truncate(cfg.beam_width as usize);
        if std::env::var("MERGE_TRACE").is_ok() {
            eprintln!(
                "[beam] iter={} best={:?} incumbents={:?}",
                iterations,
                candidates.first().map(|c| (c.1.total, c.0.merges.len())),
                beam.iter()
                    .map(|b| (b.1.total, b.0.merges.len()))
                    .collect::<Vec<_>>()
            );
        }
        let improved = candidates
            .first()
            .map(|c| {
                beam.first()
                    .map(|b| c.1.total < b.1.total - 1e-12)
                    .unwrap_or(true)
            })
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
        max_merges_cap_bound: cap_bound,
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
            dynamics_params_per_unit: 4.0,
            ambiguity_margin: 0.05,
        }
    }

    fn comparison(
        a: u32,
        b: u32,
        scores: &[(RelationKind, f64)],
        in_play: Vec<RelationKind>,
    ) -> PairComparison {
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
        ranked.sort_by(|x, y| {
            x.score
                .partial_cmp(&y.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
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
        let _ = report.search.max_merges_cap_bound;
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
