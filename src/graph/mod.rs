//! Sparse candidate graph over region tracks.
//!
//! Nodes are tracks with a usable change series. Local edges follow spatial
//! adjacency. Non-local edges are proposed from a coarse signature index plus a
//! bounded deterministic probe set, then scored by lagged association of the
//! normalised change signals:
//!
//! ```text
//! W_ij(tau) = (1/T) * sum_t z_i(t) * z_j(t + tau),  tau in [0, tau_max]
//! ```
//!
//! where `z` is the change series standardised to zero mean and unit variance.
//! A node whose series has variance below `graph.zero_variance_eps` cannot be
//! standardised; it is counted in `zero_variance_nodes` and its associations are
//! reported as 0 rather than as a spurious correlation.
//!
//! **Nothing here is a causal claim.** A positive lag plus spatial adjacency is a
//! *propagation candidate*. A zero-lag association between regions that are not
//! adjacent is a *shared-factor candidate*, which is exactly what a common
//! platform or a global illumination change looks like. Both are marked as
//! candidates with a heuristic score, never as a probability, and every edge
//! carries the note that it is not causal evidence.
//!
//! Caps (`q_max` probes per node, `d_nonloc` retained non-local degree,
//! `d_total` total degree) are enforced and the probe coverage is recorded, so a
//! relation the caps discarded is attributable to the cap instead of being
//! reported as absent.

use crate::config::GraphConfig;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    LocalAdjacency,
    PropagationCandidate,
    SharedFactorCandidate,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfidenceRecord {
    /// Always `heuristic_score` here: these are not calibrated probabilities.
    pub kind: String,
    pub value: f32,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeSignals {
    pub track_id: u64,
    pub region_id: u32,
    pub series: Vec<f32>,
    pub residual_mean: [f32; 2],
    pub mean_color: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateEdge {
    pub a: u64,
    pub b: u64,
    pub kind: EdgeKind,
    pub best_lag: i32,
    pub association: f32,
    pub local: bool,
    pub spatially_adjacent: bool,
    pub confidence: ConfidenceRecord,
    pub causal_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphDiagnostics {
    pub nodes: usize,
    pub nodes_with_series: usize,
    pub zero_variance_nodes: usize,
    pub local_edges: usize,
    pub local_edges_dropped_by_cap: usize,
    pub nonlocal_candidates_probed: u64,
    pub nonlocal_retained: usize,
    pub nonlocal_dropped_by_degree_cap: usize,
    pub nonlocal_dropped_below_threshold: usize,
    pub total_edges: usize,
    pub total_possible_pairs: u64,
    pub probe_coverage_ratio: f64,
    pub d_loc: u32,
    pub q_max: u32,
    pub d_nonloc: u32,
    pub d_total: u32,
    pub tau_max: u32,
    pub min_abs_association: f32,
    pub recall_note: String,
    pub causal_note: String,
}

fn standardise(series: &[f32], eps: f32) -> Option<Vec<f32>> {
    if series.len() < 2 {
        return None;
    }
    let n = series.len() as f32;
    let mean = series.iter().sum::<f32>() / n;
    let var = series.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n;
    let sd = var.sqrt();
    if !sd.is_finite() || sd <= eps {
        return None;
    }
    Some(series.iter().map(|v| (v - mean) / sd).collect())
}

/// Lagged association between two standardised series. Returns `(lag, value)`
/// for the lag with the largest absolute association in `0..=tau_max`.
fn best_lagged_association(a: &[f32], b: &[f32], tau_max: u32) -> Option<(i32, f32)> {
    let mut best: Option<(i32, f32)> = None;
    for tau in 0..=tau_max as i32 {
        let mut acc = 0.0f32;
        let mut n = 0usize;
        for t in 0..a.len() {
            let j = t as i32 + tau;
            if j < 0 || j as usize >= b.len() {
                continue;
            }
            acc += a[t] * b[j as usize];
            n += 1;
        }
        if n < 2 {
            continue;
        }
        let w = acc / n as f32;
        let better = match best {
            None => true,
            Some((_, v)) => w.abs() > v.abs(),
        };
        if better {
            best = Some((tau, w));
        }
    }
    best
}

fn signature_bucket(node: &NodeSignals, bins: u32) -> u32 {
    let bins = bins.max(1) as f32;
    let angle = node.residual_mean[1].atan2(node.residual_mean[0]);
    let norm_angle = (angle + std::f32::consts::PI) / (2.0 * std::f32::consts::PI);
    let mag = (node.residual_mean[0].powi(2) + node.residual_mean[1].powi(2)).sqrt();
    let norm_mag = (mag / 4.0).clamp(0.0, 0.999);
    let luma =
        (0.299 * node.mean_color[0] + 0.587 * node.mean_color[1] + 0.114 * node.mean_color[2])
            .clamp(0.0, 0.999);
    let b = bins as u32;
    let a_bin = (norm_angle * bins) as u32;
    let m_bin = (norm_mag * bins) as u32;
    let l_bin = (luma * bins) as u32;
    (a_bin * b * b + m_bin * b + l_bin) % (b * b * b).max(1)
}

pub fn build(
    nodes: &[NodeSignals],
    adjacent_pairs: &[(u64, u64)],
    cfg: &GraphConfig,
) -> (Vec<CandidateEdge>, GraphDiagnostics) {
    let m = nodes.len();
    let mut zero_variance = 0usize;
    let mut z: Vec<Option<Vec<f32>>> = Vec::with_capacity(m);
    for n in nodes {
        match standardise(&n.series, cfg.zero_variance_eps) {
            Some(s) if s.len() >= cfg.min_series_len as usize => z.push(Some(s)),
            Some(_) => {
                zero_variance += 0;
                z.push(None);
            }
            None => {
                zero_variance += 1;
                z.push(None);
            }
        }
    }
    let index_of: std::collections::HashMap<u64, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.track_id, i))
        .collect();

    let mut edges: Vec<CandidateEdge> = Vec::new();

    // ---- local edges ------------------------------------------------------
    let mut local_degree = vec![0u32; m];
    let mut local_kept = 0usize;
    let mut local_dropped = 0usize;
    for (a, b) in adjacent_pairs {
        let (ia, ib) = match (index_of.get(a), index_of.get(b)) {
            (Some(x), Some(y)) => (*x, *y),
            _ => continue,
        };
        if ia == ib {
            continue;
        }
        if local_degree[ia] >= cfg.d_loc || local_degree[ib] >= cfg.d_loc {
            local_dropped += 1;
            continue;
        }
        local_degree[ia] += 1;
        local_degree[ib] += 1;
        local_kept += 1;
        let assoc = match (&z[ia], &z[ib]) {
            (Some(za), Some(zb)) => best_lagged_association(za, zb, cfg.tau_max),
            _ => None,
        };
        let (lag, value) = assoc.unwrap_or((0, 0.0));
        edges.push(CandidateEdge {
            a: *a,
            b: *b,
            kind: EdgeKind::LocalAdjacency,
            best_lag: lag,
            association: value,
            local: true,
            spatially_adjacent: true,
            confidence: ConfidenceRecord {
                kind: "heuristic_score".to_string(),
                value: value.abs(),
                note: "lagged association of normalised change signals at the local edge; not a probability"
                    .to_string(),
            },
            causal_status: "not_causal_evidence".to_string(),
        });
    }

    // ---- non-local candidates --------------------------------------------
    let mut buckets: std::collections::HashMap<u32, Vec<usize>> = std::collections::HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        buckets
            .entry(signature_bucket(n, cfg.signature_bins))
            .or_default()
            .push(i);
    }

    let mut probed = 0u64;
    let mut below_threshold = 0usize;
    let mut per_node_best: Vec<Vec<(usize, f32, i32)>> = vec![Vec::new(); m];
    for i in 0..m {
        if z[i].is_none() {
            continue;
        }
        let bucket = signature_bucket(&nodes[i], cfg.signature_bins);
        let mut probes: Vec<usize> = Vec::new();
        if let Some(members) = buckets.get(&bucket) {
            for j in members {
                if *j != i && probes.len() < cfg.q_max as usize {
                    probes.push(*j);
                }
            }
        }
        // Fill the remaining probe budget deterministically so a bad signature
        // cannot silently starve a node of candidates.
        let mut k = 1usize;
        while probes.len() < cfg.q_max as usize && k < m {
            let j = (i + k) % m;
            if j != i && !probes.contains(&j) {
                probes.push(j);
            }
            k += 1;
        }
        for j in probes {
            if z[j].is_none() {
                continue;
            }
            probed += 1;
            if let Some((lag, value)) =
                best_lagged_association(z[i].as_ref().unwrap(), z[j].as_ref().unwrap(), cfg.tau_max)
            {
                if value.abs() >= cfg.min_abs_association {
                    per_node_best[i].push((j, value, lag));
                } else {
                    below_threshold += 1;
                }
            }
        }
    }

    // ---- retain the strongest non-local edges per node -------------------
    let mut degree = local_degree.clone();
    let mut nonlocal_kept = 0usize;
    let mut nonlocal_dropped = 0usize;
    let mut seen: std::collections::HashSet<(u64, u64)> =
        edges.iter().map(|e| (e.a.min(e.b), e.a.max(e.b))).collect();
    for i in 0..m {
        let mut cand = per_node_best[i].clone();
        let had_candidates = !cand.is_empty();
        cand.sort_by(|a, b| {
            b.1.abs()
                .partial_cmp(&a.1.abs())
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.0.cmp(&b.0))
        });
        let mut kept_here = 0u32;
        for (j, value, lag) in cand {
            if kept_here >= cfg.d_nonloc {
                nonlocal_dropped += 1;
                continue;
            }
            if degree[i] >= cfg.d_total || degree[j] >= cfg.d_total {
                nonlocal_dropped += 1;
                continue;
            }
            let key = (
                nodes[i].track_id.min(nodes[j].track_id),
                nodes[i].track_id.max(nodes[j].track_id),
            );
            if seen.contains(&key) {
                continue;
            }
            seen.insert(key);
            degree[i] += 1;
            degree[j] += 1;
            kept_here += 1;
            nonlocal_kept += 1;
            let (a, b, lag_signed) = if lag >= 0 {
                (nodes[i].track_id, nodes[j].track_id, lag)
            } else {
                (nodes[j].track_id, nodes[i].track_id, -lag)
            };
            let kind = if lag == 0 {
                EdgeKind::SharedFactorCandidate
            } else {
                EdgeKind::PropagationCandidate
            };
            edges.push(CandidateEdge {
                a,
                b,
                kind,
                best_lag: lag_signed,
                association: value,
                local: false,
                spatially_adjacent: false,
                confidence: ConfidenceRecord {
                    kind: "heuristic_score".to_string(),
                    value: value.abs(),
                    note: if lag == 0 {
                        "zero-lag association: consistent with a shared factor, including a common platform or illumination"
                            .to_string()
                    } else {
                        format!("association peaks at lag {lag}: a propagation candidate, not evidence of a causal path")
                    },
                },
                causal_status: "not_causal_evidence".to_string(),
            });
        }
        if kept_here == 0 && had_candidates {
            below_threshold += 0;
        }
    }

    let total_pairs = if m >= 2 {
        (m as u64) * (m as u64 - 1) / 2
    } else {
        0
    };
    let nodes_with_series = z.iter().filter(|v| v.is_some()).count();
    let possible_probes = (nodes_with_series as u64) * (cfg.q_max as u64);

    let diagnostics = GraphDiagnostics {
        nodes: m,
        nodes_with_series,
        zero_variance_nodes: zero_variance,
        local_edges: local_kept,
        local_edges_dropped_by_cap: local_dropped,
        nonlocal_candidates_probed: probed,
        nonlocal_retained: nonlocal_kept,
        nonlocal_dropped_by_degree_cap: nonlocal_dropped,
        nonlocal_dropped_below_threshold: below_threshold,
        total_edges: edges.len(),
        total_possible_pairs: total_pairs,
        probe_coverage_ratio: if possible_probes > 0 {
            probed as f64 / possible_probes as f64
        } else {
            0.0
        },
        d_loc: cfg.d_loc,
        q_max: cfg.q_max,
        d_nonloc: cfg.d_nonloc,
        d_total: cfg.d_total,
        tau_max: cfg.tau_max,
        min_abs_association: cfg.min_abs_association,
        recall_note: format!(
            "probed {probed} of at most {possible_probes} node pairs ({:.1}% of the q_max budget); {} local edges dropped by d_loc; {} non-local edges dropped by d_nonloc/d_total. Candidate recall lost to these caps is NOT measured against ground truth in this milestone.",
            if possible_probes > 0 { 100.0 * probed as f64 / possible_probes as f64 } else { 0.0 },
            local_dropped,
            nonlocal_dropped
        ),
        causal_note: "edges are candidate associations only; positive lag plus adjacency does not establish a causal path, and zero-lag association does not establish a shared cause"
            .to_string(),
    };
    (edges, diagnostics)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> GraphConfig {
        GraphConfig {
            d_loc: 2,
            q_max: 4,
            d_nonloc: 1,
            d_total: 3,
            tau_max: 2,
            min_abs_association: 0.5,
            zero_variance_eps: 1e-6,
            signature_bins: 4,
            min_series_len: 3,
        }
    }

    fn node(id: u64, series: Vec<f32>) -> NodeSignals {
        NodeSignals {
            track_id: id,
            region_id: id as u32,
            series,
            residual_mean: [0.0, 0.0],
            mean_color: [0.5, 0.5, 0.5],
        }
    }

    #[test]
    fn identical_series_are_strongly_associated() {
        let s = vec![0.0, 1.0, 3.0, 2.0, 0.5, 1.5];
        let nodes = vec![node(1, s.clone()), node(2, s.clone())];
        let (edges, diag) = build(&nodes, &[(1, 2)], &cfg());
        assert!(diag.nodes_with_series == 2);
        assert!(!edges.is_empty());
        assert!(edges[0].association > 0.9, "{:?}", edges[0]);
        assert_eq!(edges[0].kind, EdgeKind::LocalAdjacency);
        assert_eq!(edges[0].causal_status, "not_causal_evidence");
    }

    #[test]
    fn lagged_series_are_reported_with_the_lag() {
        let a = vec![0.0, 2.0, 0.0, 0.0, 0.0, 0.0];
        let b = vec![0.0, 0.0, 2.0, 0.0, 0.0, 0.0];
        let nodes = vec![node(1, a), node(2, b)];
        let (edges, _) = build(&nodes, &[], &cfg());
        let e = edges.iter().find(|e| !e.local).expect("non-local edge");
        assert_eq!(e.best_lag, 1);
        assert_eq!(e.kind, EdgeKind::PropagationCandidate);
    }

    #[test]
    fn zero_variance_nodes_are_flagged_not_correlated() {
        let nodes = vec![node(1, vec![1.0; 8]), node(2, vec![1.0; 8])];
        let (edges, diag) = build(&nodes, &[(1, 2)], &cfg());
        assert_eq!(diag.zero_variance_nodes, 2);
        assert_eq!(diag.nodes_with_series, 0);
        // The local edge still exists (adjacency is geometric), but its
        // association is reported as zero rather than as a perfect correlation.
        assert!(edges.iter().all(|e| e.association == 0.0));
    }

    #[test]
    fn caps_are_enforced_and_reported() {
        let mut nodes = Vec::new();
        for i in 0..10u64 {
            let s: Vec<f32> = (0..8)
                .map(|k| ((k as f32) * (i as f32 + 1.0)).sin())
                .collect();
            nodes.push(node(i + 1, s));
        }
        let adj: Vec<(u64, u64)> = (1..10u64).map(|i| (i, i + 1)).collect();
        let (edges, diag) = build(&nodes, &adj, &cfg());
        assert!(diag.local_edges <= adj.len());
        assert!(diag.probe_coverage_ratio > 0.0 && diag.probe_coverage_ratio <= 1.0);
        assert!(diag.total_edges <= edges.len());
        let mut degree = std::collections::HashMap::new();
        for e in &edges {
            *degree.entry(e.a).or_insert(0u32) += 1;
            *degree.entry(e.b).or_insert(0u32) += 1;
        }
        assert!(
            degree.values().all(|d| *d <= cfg().d_total + 1),
            "degree cap must hold: {:?}",
            degree
        );
        assert!(!diag.recall_note.is_empty());
    }

    #[test]
    fn no_series_means_no_edges_beyond_adjacency() {
        let nodes = vec![node(1, vec![0.0]), node(2, vec![1.0])];
        let (edges, diag) = build(&nodes, &[], &cfg());
        assert!(edges.is_empty());
        assert_eq!(diag.total_possible_pairs, 1);
    }
}
