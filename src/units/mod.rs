//! Candidate unit hypotheses and the S1 verdict.
//!
//! This is the smallest honest layer that answers the scenario question: given
//! region tracks with residual motion and colour, does the evidence support one
//! rigid unit, several welded units, or several units carried by a common
//! factor?
//!
//! ## What it uses
//!
//! Only evidence the earlier stages already produced: each track's mean residual
//! motion (what the image-motion model did not explain), its area, its centroid
//! and its mean colour. No semantic label, no object recipe, no ground truth.
//!
//! ## Hypotheses
//!
//! 1. `H0_single_unit`: every track of the focal cohort is one unit.
//! 2. `H1_welded_units`: the cohort is partitioned into `k` units whose pairwise
//!    relation is a rigid constraint (they are welded).
//! 3. `H2_common_carrier`: the same partition, but the pairwise relation is a
//!    shared external factor (they ride on something).
//!
//! `k` and the partition come from a deterministic k-means over mean colour,
//! chosen by the same description-length score as the hypotheses.
//!
//! ## The score
//!
//! BIC-style description length over the cohort's `n` tracks:
//!
//! ```text
//! N   = 5 n                                  (2 motion + 3 colour observations per track)
//! RSS = sum_i [ |m_i - mu_unit|^2 + |c_i - mu_unit|^2 / colour_scale^2 ]
//! L   = 0.5 * P * ln(N) + 0.5 * N * ln(RSS/N + residual_floor)
//! ```
//!
//! with `P` the free-parameter count: 6 for each unit's image-motion model, 3 for
//! each unit's mean colour, 1 per declared relation, and 1 for a shared external
//! factor. This is an approximation, not a calibrated evidence measure, and it is
//! labelled as such.
//!
//! ## Why the score alone cannot decide
//!
//! If every member shares one motion, all three hypotheses predict the same
//! observations to within noise, so the score is dominated by the parameter
//! count and by colour separation. Rigidity is then a *claim about attachment*
//! that passive video cannot test: two bodies on one platform and one welded body
//! produce the same frames. So a hypothesis is only selectable when
//! `evidence_sufficient` holds, which requires observed relative motion between
//! members (or an intervention, which this milestone does not implement). When no
//! hypothesis is both the clear minimum and sufficiently evidenced, the result is
//! `unresolved` with every competing hypothesis kept.

pub mod merge;

use crate::config::UnitsConfig;
use crate::rng::Rng;
use crate::tracking::track_state::TrackState;
use crate::vision::oversegmentation::Segmentation;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    RigidConstraint,
    CommonFactor,
    Independent,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HypothesisStatus {
    Selected,
    Unresolved,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceTerm {
    pub name: String,
    pub value: f64,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateUnit {
    /// Opaque, non-semantic identifier such as `unit_00001`.
    pub id: String,
    pub member_tracks: Vec<u64>,
    pub member_regions: Vec<u32>,
    pub area_px: usize,
    pub centroid: [f64; 2],
    pub bbox: [usize; 4],
    pub mean_colour: [f32; 3],
    pub residual_motion: [f32; 2],
    /// Spread of member residual motion inside this unit, in pixels.
    pub motion_dispersion_px: f32,
    /// Colour spread inside this unit, in RGB units.
    pub colour_dispersion: f32,
    /// Members whose residual motion was borrowed from neighbours rather than
    /// measured in the region.
    pub interpolated_members: usize,
    pub confidence_kind: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationTerm {
    pub a: String,
    pub b: String,
    pub kind: RelationKind,
    pub evidence: String,
    pub confidence_kind: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitHypothesis {
    pub id: String,
    pub description: String,
    pub units: Vec<CandidateUnit>,
    pub relations: Vec<RelationTerm>,
    pub parameter_count: f64,
    pub observations: f64,
    pub residual_sum_squares: f64,
    pub description_length: f64,
    pub evidence_sufficient: bool,
    pub evidence_note: String,
    pub status: HypothesisStatus,
    pub status_reason: String,
    pub terms: Vec<EvidenceTerm>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitAmbiguitySet {
    pub id: String,
    pub competing: Vec<String>,
    pub evidence: Vec<String>,
    pub missing_observation: String,
    pub resolvable_under_current_sensing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// One hypothesis is clearly best and its evidence is sufficient.
    Resolved,
    /// Two or more hypotheses cannot be separated by the available evidence.
    Unresolved,
    /// No cohort could be analysed at all.
    NotAnalysed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitAnalysis {
    pub verdict: Verdict,
    pub conclusion: String,
    pub focal_cohort_tracks: Vec<u64>,
    pub focal_cohort_area_px: usize,
    pub cohorts_found: usize,
    pub hypotheses: Vec<UnitHypothesis>,
    pub selected: Option<String>,
    pub best_by_score: Option<String>,
    pub ambiguity_sets: Vec<UnitAmbiguitySet>,
    pub missing_to_resolve: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
struct Observation {
    track_id: u64,
    region_id: u32,
    residual: [f32; 2],
    colour: [f32; 3],
    area: usize,
    centroid: [f64; 2],
    bbox: [usize; 4],
    /// Mean residual-flow uncertainty of the region, in pixels.
    uncertainty_px: f32,
    /// True when this region's residual motion was borrowed from its neighbours.
    interpolated: bool,
}

fn dist2(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt()
}

fn colour_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Deterministic k-means over mean colour, k-means++ initialisation from the
/// configured seed. Returns one cluster label per observation.
fn kmeans_colour(obs: &[Observation], k: usize, cfg: &UnitsConfig) -> Vec<usize> {
    let n = obs.len();
    if k <= 1 || n <= 1 {
        return vec![0; n];
    }
    let k = k.min(n);
    let mut rng = Rng::new(cfg.kmeans_seed);
    let mut centres: Vec<[f32; 3]> = Vec::with_capacity(k);
    centres.push(obs[rng.below(n)].colour);
    while centres.len() < k {
        let mut best = (0usize, -1.0f32);
        for (i, o) in obs.iter().enumerate() {
            let d = centres
                .iter()
                .map(|c| colour_dist(o.colour, *c))
                .fold(f32::INFINITY, f32::min);
            if d > best.1 {
                best = (i, d);
            }
        }
        centres.push(obs[best.0].colour);
    }
    let mut labels = vec![0usize; n];
    for _ in 0..cfg.kmeans_iterations {
        let mut changed = false;
        for (i, o) in obs.iter().enumerate() {
            let mut bi = 0;
            let mut bd = f32::INFINITY;
            for (ci, c) in centres.iter().enumerate() {
                let d = colour_dist(o.colour, *c);
                if d < bd {
                    bd = d;
                    bi = ci;
                }
            }
            if labels[i] != bi {
                labels[i] = bi;
                changed = true;
            }
        }
        let mut sums = vec![[0.0f32; 3]; k];
        let mut counts = vec![0usize; k];
        for (i, o) in obs.iter().enumerate() {
            let l = labels[i];
            for c in 0..3 {
                sums[l][c] += o.colour[c];
            }
            counts[l] += 1;
        }
        for ci in 0..k {
            if counts[ci] > 0 {
                for c in 0..3 {
                    centres[ci][c] = sums[ci][c] / counts[ci] as f32;
                }
            }
        }
        if !changed {
            break;
        }
    }
    labels
}

/// Spatially smooth a colour partition: a region switches to the unit that most
/// of its neighbours belong to when its colour is closer to that unit's mean
/// than to its own. This keeps a shaded facet with the body it belongs to instead
/// of leaving it in another unit, and it cannot move a region away from the unit
/// whose colour actually fits it better.
fn smooth_partition(labels: &mut [usize], obs: &[Observation], seg: &Segmentation, passes: u32) {
    let w = seg.width;
    let h = seg.height;
    let mut region_index: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    for (i, o) in obs.iter().enumerate() {
        region_index.insert(o.region_id, i);
    }
    for _ in 0..passes {
        let k = labels.iter().copied().max().map(|m| m + 1).unwrap_or(1);
        let mut sums = vec![[0.0f32; 3]; k];
        let mut counts = vec![0usize; k];
        for (i, o) in obs.iter().enumerate() {
            let l = labels[i];
            for c in 0..3 {
                sums[l][c] += o.colour[c];
            }
            counts[l] += 1;
        }
        let means: Vec<[f32; 3]> = (0..k)
            .map(|i| {
                if counts[i] == 0 {
                    [0.0; 3]
                } else {
                    [
                        sums[i][0] / counts[i] as f32,
                        sums[i][1] / counts[i] as f32,
                        sums[i][2] / counts[i] as f32,
                    ]
                }
            })
            .collect();
        let mut changed = false;
        let mut next = labels.to_vec();
        for (i, o) in obs.iter().enumerate() {
            // Neighbouring units of this region.
            let mut votes: Vec<(usize, usize)> = Vec::new();
            let visit = |rid: u32, votes: &mut Vec<(usize, usize)>| {
                if let Some(j) = region_index.get(&rid) {
                    let l = labels[*j];
                    match votes.iter_mut().find(|(u, _)| *u == l) {
                        Some(e) => e.1 += 1,
                        None => votes.push((l, 1)),
                    }
                }
            };
            for y in 0..h {
                for x in 0..w {
                    if seg.label_at(x, y) != o.region_id {
                        continue;
                    }
                    for (nx, ny) in [
                        (x as isize - 1, y as isize),
                        (x as isize + 1, y as isize),
                        (x as isize, y as isize - 1),
                        (x as isize, y as isize + 1),
                    ] {
                        if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                            continue;
                        }
                        let other = seg.label_at(nx as usize, ny as usize);
                        if other != o.region_id {
                            visit(other, &mut votes);
                        }
                    }
                }
            }
            if votes.is_empty() {
                continue;
            }
            votes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            let (majority, _) = votes[0];
            if majority == labels[i] {
                continue;
            }
            let own = colour_dist(o.colour, means[labels[i]]);
            let other = colour_dist(o.colour, means[majority]);
            if other < own {
                next[i] = majority;
                changed = true;
            }
        }
        labels.copy_from_slice(&next);
        if !changed {
            break;
        }
    }
}

fn build_units(
    obs: &[Observation],
    labels: &[usize],
    k: usize,
    prefix: &str,
) -> Vec<CandidateUnit> {
    let mut units = Vec::new();
    let mut index = 0usize;
    for cluster in 0..k {
        let members: Vec<usize> = (0..obs.len()).filter(|i| labels[*i] == cluster).collect();
        if members.is_empty() {
            continue;
        }
        index += 1;
        let n = members.len() as f64;
        let mut colour = [0.0f32; 3];
        let mut residual = [0.0f32; 2];
        let mut centroid = [0.0f64; 2];
        let mut area = 0usize;
        let mut bbox = [usize::MAX, usize::MAX, 0usize, 0usize];
        for m in &members {
            let o = &obs[*m];
            for c in 0..3 {
                colour[c] += o.colour[c];
            }
            residual[0] += o.residual[0];
            residual[1] += o.residual[1];
            centroid[0] += o.centroid[0];
            centroid[1] += o.centroid[1];
            area += o.area;
            bbox[0] = bbox[0].min(o.bbox[0]);
            bbox[1] = bbox[1].min(o.bbox[1]);
            bbox[2] = bbox[2].max(o.bbox[2]);
            bbox[3] = bbox[3].max(o.bbox[3]);
        }
        for c in 0..3 {
            colour[c] /= n as f32;
        }
        residual[0] /= n as f32;
        residual[1] /= n as f32;
        centroid[0] /= n;
        centroid[1] /= n;
        let mut motion_disp = 0.0f32;
        let mut colour_disp = 0.0f32;
        for m in &members {
            let o = &obs[*m];
            motion_disp += dist2(o.residual, residual).powi(2);
            colour_disp += colour_dist(o.colour, colour).powi(2);
        }
        units.push(CandidateUnit {
            id: format!("{prefix}{:05}", index),
            member_tracks: members.iter().map(|m| obs[*m].track_id).collect(),
            member_regions: members.iter().map(|m| obs[*m].region_id).collect(),
            area_px: area,
            centroid,
            bbox,
            mean_colour: colour,
            residual_motion: residual,
            interpolated_members: members.iter().filter(|m| obs[**m].interpolated).count(),
            motion_dispersion_px: (motion_disp / n as f32).sqrt(),
            colour_dispersion: (colour_disp / n as f32).sqrt(),
            confidence_kind: "heuristic_score".to_string(),
            confidence: 0.0,
        });
    }
    units
}

fn description_length(
    units: &[CandidateUnit],
    relations: usize,
    shared_factor: bool,
    cfg: &UnitsConfig,
) -> (f64, f64, f64, f64) {
    let n_tracks: usize = units.iter().map(|u| u.member_tracks.len()).sum();
    let n = n_tracks.max(1) as f64;
    let observations = 5.0 * n;
    let mut rss = 0.0f64;
    for u in units {
        let members = u.member_tracks.len().max(1) as f64;
        rss += members * (u.motion_dispersion_px as f64).powi(2);
        rss += members * (u.colour_dispersion as f64 / cfg.colour_scale as f64).powi(2);
    }
    let mut params = 0.0;
    for _ in units {
        params += 6.0; // image-motion model per unit
        params += 3.0; // mean colour per unit
    }
    params += relations as f64;
    if shared_factor {
        params += 1.0;
    }
    let l = 0.5 * params * observations.ln()
        + 0.5 * observations * (rss / observations + cfg.residual_floor).ln();
    (l, params, observations, rss)
}

/// Analyse the tracks of the current frame.
pub fn analyse(
    tracks: &[crate::pipeline::snapshot::TrackRecord],
    regions: &[crate::pipeline::snapshot::RegionRecord],
    seg: &Segmentation,
    cfg: &UnitsConfig,
    frame_area: usize,
) -> UnitAnalysis {
    let mut notes = Vec::new();
    let region_by_id: std::collections::HashMap<u32, &crate::pipeline::snapshot::RegionRecord> =
        regions.iter().map(|r| (r.region_id, r)).collect();
    let mut obs: Vec<Observation> = Vec::new();
    for t in tracks {
        if !matches!(
            t.state,
            TrackState::Active | TrackState::Split | TrackState::Unresolved
        ) {
            continue;
        }
        let rid = match t.region_id {
            Some(r) => r,
            None => continue,
        };
        let rec = match region_by_id.get(&rid) {
            Some(r) => *r,
            None => continue,
        };
        if rec.residual_insufficient {
            continue;
        }
        obs.push(Observation {
            track_id: t.track_id,
            region_id: rid,
            residual: rec.residual_mean,
            colour: rec.mean_rgb,
            area: rec.area,
            centroid: rec.centroid,
            bbox: [rec.bbox.x0, rec.bbox.y0, rec.bbox.x1, rec.bbox.y1],
            uncertainty_px: rec.residual_uncertainty_px,
            interpolated: rec.residual_interpolated,
        });
    }
    obs.sort_by_key(|o| o.track_id);

    if obs.len() < 2 {
        return UnitAnalysis {
            verdict: Verdict::NotAnalysed,
            conclusion: "fewer than two tracks carried usable residual motion, so no unit hypothesis could be formed"
                .to_string(),
            focal_cohort_tracks: Vec::new(),
            focal_cohort_area_px: 0,
            cohorts_found: 0,
            hypotheses: Vec::new(),
            selected: None,
            best_by_score: None,
            ambiguity_sets: Vec::new(),
            missing_to_resolve: vec!["usable residual flow on at least two tracks".to_string()],
            notes,
        };
    }

    // ---- motion cohorts ---------------------------------------------------
    // Cohort membership uses a fixed residual-vector tolerance. An
    // uncertainty-normalised gate (residual difference against combined
    // per-region uncertainty) was implemented and measured: under dense evidence
    // it does stop the per-region fragmentation, but it then merges the whole
    // frame into one cohort whose mean residual is not explained by the
    // image-motion model, so S1 still returns not_analysed. Negative result,
    // recorded in HISTORY.txt; the fixed tolerance is what ships.
    let mut cohorts: Vec<Vec<usize>> = Vec::new();
    for i in 0..obs.len() {
        let mut placed = false;
        for c in cohorts.iter_mut() {
            let rep = obs[c[0]].residual;
            // One convention, enforced by crate::geometry::tolerance: a squared
            // distance against a squared tolerance. The earlier mixed form compared
            // a squared distance against a linear tolerance and silently widened the
            // gate to sqrt(t).
            if crate::geometry::tolerance::within_sq(
                dist2(obs[i].residual, rep),
                cfg.motion_tolerance_px,
            ) {
                c.push(i);
                placed = true;
                break;
            }
        }
        if !placed {
            cohorts.push(vec![i]);
        }
    }
    let cohorts_found = cohorts.len();

    // The focal cohort is the largest cohort whose motion the image-motion model
    // already explains. A cohort that the model does not explain is independently
    // moving structure, which is the residual evidence, not the scene's carrier.
    let mut focal: Option<Vec<usize>> = None;
    let mut focal_area = 0usize;
    for c in &cohorts {
        let area: usize = c.iter().map(|i| obs[*i].area).sum();
        let mean_res: [f32; 2] = {
            let n = c.len() as f32;
            let sx: f32 = c.iter().map(|i| obs[*i].residual[0]).sum();
            let sy: f32 = c.iter().map(|i| obs[*i].residual[1]).sum();
            [sx / n, sy / n]
        };
        let model_consistent = crate::geometry::tolerance::within(
            (mean_res[0].powi(2) + mean_res[1].powi(2)).sqrt(),
            cfg.model_consistent_tolerance_px,
        );
        let big_enough = area as f32 >= cfg.min_cohort_area_fraction * frame_area as f32;
        if model_consistent && big_enough && area > focal_area {
            focal_area = area;
            focal = Some(c.clone());
        }
    }
    let focal = match focal {
        Some(f) if f.len() >= 2 => f,
        _ => {
            notes.push(
                "no motion cohort was both explained by the image-motion model and large enough to analyse"
                    .to_string(),
            );
            return UnitAnalysis {
                verdict: Verdict::NotAnalysed,
                conclusion: "no cohort qualified for unit analysis".to_string(),
                focal_cohort_tracks: Vec::new(),
                focal_cohort_area_px: 0,
                cohorts_found,
                hypotheses: Vec::new(),
                selected: None,
                best_by_score: None,
                ambiguity_sets: Vec::new(),
                missing_to_resolve: vec![
                    "a motion cohort explained by the image-motion model covering enough of the frame"
                        .to_string(),
                ],
                notes,
            };
        }
    };
    let focal_obs: Vec<Observation> = focal.iter().map(|i| obs[*i]).collect();

    // ---- relative motion, which is what makes rigidity testable -----------
    let mut max_pair_motion = 0.0f32;
    for i in 0..focal_obs.len() {
        for j in (i + 1)..focal_obs.len() {
            max_pair_motion =
                max_pair_motion.max(dist2(focal_obs[i].residual, focal_obs[j].residual));
        }
    }
    // Relative motion only counts as observed if it clears both the configured
    // floor and the measurement uncertainty: a spread smaller than the noise on
    // the residual means is not evidence that the members moved independently.
    let mean_uncertainty: f32 = if focal_obs.is_empty() {
        0.0
    } else {
        focal_obs.iter().map(|o| o.uncertainty_px).sum::<f32>() / focal_obs.len() as f32
    };
    let relative_motion_observed =
        max_pair_motion >= cfg.relative_motion_observed_px && max_pair_motion > mean_uncertainty;

    // ---- choose the colour partition by the same score --------------------
    let mut best_k = 1usize;
    let mut best_labels = vec![0usize; focal_obs.len()];
    let mut best_l = f64::INFINITY;
    let mut partition_scores: Vec<(usize, f64)> = Vec::new();
    for k in 1..=(cfg.max_units as usize).min(focal_obs.len()) {
        let labels = kmeans_colour(&focal_obs, k, cfg);
        let distinct = {
            let mut seen = labels.clone();
            seen.sort_unstable();
            seen.dedup();
            seen.len()
        };
        let units = build_units(&focal_obs, &labels, k, "part_");
        let (l, _, _, _) = description_length(&units, 0, false, cfg);
        partition_scores.push((distinct, l));
        if distinct > 1 && l < best_l {
            best_l = l;
            best_k = distinct;
            best_labels = labels;
        }
    }
    if best_k == 1 {
        best_labels = vec![0usize; focal_obs.len()];
        best_l = partition_scores
            .first()
            .map(|p| p.1)
            .unwrap_or(f64::INFINITY);
        let _ = best_l;
    }

    // Keep each unit spatially coherent before scoring it.
    smooth_partition(&mut best_labels, &focal_obs, seg, cfg.grow_passes);

    // ---- the three hypotheses --------------------------------------------
    let single_units = build_units(&focal_obs, &vec![0usize; focal_obs.len()], 1, "unit_");
    let (l0, p0, n0, rss0) = description_length(&single_units, 0, false, cfg);
    let mut h0_units = single_units.clone();
    h0_units[0].id = "unit_00001".to_string();
    h0_units[0].confidence = 0.0;

    let part_units = build_units(&focal_obs, &best_labels, best_k, "unit_");
    let pair_count = if best_k >= 2 {
        best_k * (best_k - 1) / 2
    } else {
        0
    };
    let (l1, p1, n1, rss1) = description_length(&part_units, pair_count, false, cfg);
    let (l2, p2, n2, rss2) = description_length(&part_units, 0, true, cfg);

    let relation_evidence = |a: &CandidateUnit, b: &CandidateUnit| -> String {
        let dm = dist2(a.residual_motion, b.residual_motion);
        format!(
            "residual motion {:.3} px apart, below the {:.3} px motion tolerance; relative pose never varied, so attachment and a shared carrier are not separated",
            dm, cfg.motion_tolerance_px
        )
    };

    let mut welded_relations: Vec<RelationTerm> = Vec::new();
    let mut carrier_relations: Vec<RelationTerm> = Vec::new();
    for i in 0..part_units.len() {
        for j in (i + 1)..part_units.len() {
            let (a, b) = (&part_units[i], &part_units[j]);
            welded_relations.push(RelationTerm {
                a: a.id.clone(),
                b: b.id.clone(),
                kind: RelationKind::RigidConstraint,
                evidence: relation_evidence(a, b),
                confidence_kind: "heuristic_score".to_string(),
                confidence: 0.0,
            });
            carrier_relations.push(RelationTerm {
                a: a.id.clone(),
                b: b.id.clone(),
                kind: RelationKind::CommonFactor,
                evidence: relation_evidence(a, b),
                confidence_kind: "heuristic_score".to_string(),
                confidence: 0.0,
            });
        }
    }

    let mk = |id: &str,
              description: String,
              units: Vec<CandidateUnit>,
              relations: Vec<RelationTerm>,
              l: f64,
              p: f64,
              n: f64,
              rss: f64|
     -> UnitHypothesis {
        let terms = vec![
            EvidenceTerm {
                name: "parameter_count".to_string(),
                value: p,
                note: "6 per unit image-motion model + 3 per unit mean colour + 1 per relation, +1 for a shared factor"
                    .to_string(),
            },
            EvidenceTerm {
                name: "observations".to_string(),
                value: n,
                note: "5 scalar observations per member track (2 residual motion, 3 colour)".to_string(),
            },
            EvidenceTerm {
                name: "residual_sum_squares".to_string(),
                value: rss,
                note: "within-unit motion and colour deviation, colour divided by colour_scale".to_string(),
            },
            EvidenceTerm {
                name: "description_length".to_string(),
                value: l,
                note: "BIC-style approximation: 0.5*P*ln(N) + 0.5*N*ln(RSS/N + floor)".to_string(),
            },
            EvidenceTerm {
                name: "max_relative_motion_px".to_string(),
                value: max_pair_motion as f64,
                note: format!(
                    "observed relative motion between the cohort's members; the threshold for calling rigidity testable is {:.3} px",
                    cfg.relative_motion_observed_px
                ),
            },
        ];
        UnitHypothesis {
            id: id.to_string(),
            description,
            units,
            relations,
            parameter_count: p,
            observations: n,
            residual_sum_squares: rss,
            description_length: l,
            evidence_sufficient: relative_motion_observed,
            evidence_note: if relative_motion_observed {
                "members moved relative to each other, so the relation claim is testable on this data".to_string()
            } else {
                format!(
                    "members never moved relative to each other beyond measurement noise (max pairwise difference {:.3} px, mean uncertainty {:.3} px, floor {:.3} px), so attachment and a shared carrier predict identical observations; no intervention was applied, so the claim cannot be tested",
                    max_pair_motion, mean_uncertainty, cfg.relative_motion_observed_px
                )
            },
            status: HypothesisStatus::Unresolved,
            status_reason: String::new(),
            terms,
        }
    };

    let mut hypotheses = Vec::new();
    hypotheses.push(mk(
        "H0_single_unit",
        "one unit containing every track of the cohort".to_string(),
        h0_units,
        Vec::new(),
        l0,
        p0,
        n0,
        rss0,
    ));
    hypotheses.push(mk(
        "H1_welded_units",
        format!("{best_k} units joined by rigid constraints"),
        part_units.clone(),
        welded_relations,
        l1,
        p1,
        n1,
        rss1,
    ));
    hypotheses.push(mk(
        "H2_common_carrier",
        format!("{best_k} units explained by one shared external factor"),
        part_units,
        carrier_relations,
        l2,
        p2,
        n2,
        rss2,
    ));

    // ---- decision --------------------------------------------------------
    let best_idx = hypotheses
        .iter()
        .enumerate()
        .min_by(|a, b| {
            a.1.description_length
                .partial_cmp(&b.1.description_length)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, _)| i)
        .unwrap_or(0);
    let best_l = hypotheses[best_idx].description_length;
    let margin = cfg.ambiguity_margin_relative;
    let within = |l: f64| -> bool {
        if best_l.abs() < 1e-9 {
            (l - best_l).abs() <= margin
        } else {
            (l - best_l) / best_l.abs() <= margin
        }
    };
    let tied: Vec<usize> = (0..hypotheses.len())
        .filter(|i| within(hypotheses[*i].description_length))
        .collect();

    // Status rule: a hypothesis whose description length is worse than the best
    // by more than the declared band is rejected, and the gap is stated. The rest
    // stay in play. Selection additionally requires the relation claim to be
    // testable, which on passive shared motion it is not.
    let mut relative_gap: Vec<f64> = Vec::with_capacity(hypotheses.len());
    for h in hypotheses.iter() {
        let gap = if best_l.abs() < 1e-9 {
            (h.description_length - best_l).abs()
        } else {
            (h.description_length - best_l) / best_l.abs()
        };
        relative_gap.push(gap);
    }
    let mut ambiguity_sets = Vec::new();
    let (verdict, selected, conclusion) = if hypotheses[best_idx].evidence_sufficient
        && tied.len() == 1
    {
        for (i, h) in hypotheses.iter_mut().enumerate() {
            if i == best_idx {
                h.status = HypothesisStatus::Selected;
                h.status_reason =
                    "clear minimum and the relation claim is testable on this data".to_string();
            } else {
                h.status = HypothesisStatus::Rejected;
                h.status_reason = format!(
                    "description length {:.2} is {:.1}% worse than the selected {:.2}, outside the {:.1}% band",
                    h.description_length,
                    relative_gap[i] * 100.0,
                    best_l,
                    margin * 100.0
                );
            }
        }
        (
            Verdict::Resolved,
            Some(hypotheses[best_idx].id.clone()),
            format!(
                "{} is selected: description length {:.2}, every alternative at least {:.1}% worse, and relative motion between members was observed",
                hypotheses[best_idx].id,
                best_l,
                relative_gap
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != best_idx)
                    .map(|(_, g)| g * 100.0)
                    .fold(f64::INFINITY, f64::min)
            ),
        )
    } else {
        let mut in_play: Vec<String> = Vec::new();
        let mut rejected: Vec<String> = Vec::new();
        for (i, h) in hypotheses.iter_mut().enumerate() {
            if relative_gap[i] > margin {
                h.status = HypothesisStatus::Rejected;
                h.status_reason = format!(
                    "description length {:.2} is {:.1}% worse than the best ({:.2}), outside the {:.1}% band around it",
                    h.description_length,
                    relative_gap[i] * 100.0,
                    best_l,
                    margin * 100.0
                );
                rejected.push(format!("{} ({:.1}% worse)", h.id, relative_gap[i] * 100.0));
            } else {
                h.status = HypothesisStatus::Unresolved;
                h.status_reason = format!(
                    "description length {:.2} is {:.1}% from the best ({:.2}), inside the {:.1}% band, but {}",
                    h.description_length,
                    relative_gap[i] * 100.0,
                    best_l,
                    margin * 100.0,
                    if h.evidence_sufficient {
                        "the alternatives are not excluded by the evidence"
                    } else {
                        "the relation claim it makes cannot be tested on this data"
                    }
                );
                in_play.push(h.id.clone());
            }
        }
        let untested: Vec<String> = hypotheses
            .iter()
            .filter(|h| h.status == HypothesisStatus::Unresolved && !h.evidence_sufficient)
            .map(|h| h.id.clone())
            .collect();
        if !in_play.is_empty() {
            ambiguity_sets.push(UnitAmbiguitySet {
                id: "unit_structure_s1".to_string(),
                competing: in_play.clone(),
                evidence: hypotheses
                    .iter()
                    .map(|h| {
                        format!(
                            "{}: L={:.2} (P={:.0}, N={:.0}, RSS={:.4}) -> {:?}",
                            h.id, h.description_length, h.parameter_count, h.observations, h.residual_sum_squares, h.status
                        )
                    })
                    .collect(),
                missing_observation: format!(
                    "a localized intervention on one candidate unit (or a barrier between it and the others), or a frame in which the members move relative to each other by more than {:.3} px and by more than the {:.3} px measurement uncertainty; passive video with a single shared motion cannot separate them",
                    cfg.relative_motion_observed_px, mean_uncertainty
                ),
                resolvable_under_current_sensing: false,
            });
        }
        let conclusion = format!(
            "unresolved: {} candidate(s) in play ({}), rejected on description length: {}; no member ever moved relative to another beyond noise (max {:.3} px, uncertainty {:.3} px), so the relation each surviving candidate asserts cannot be tested",
            in_play.len(),
            in_play.join(", "),
            if rejected.is_empty() { "none".to_string() } else { rejected.join(", ") },
            max_pair_motion,
            mean_uncertainty
        );
        let _ = untested;
        (Verdict::Unresolved, None, conclusion)
    };

    let missing_to_resolve = vec![
        format!(
            "relative motion above {:.3} px between candidate members (none observed: max {:.3} px)",
            cfg.relative_motion_observed_px, max_pair_motion
        ),
        "a localized intervention on one candidate unit, with the response field of the others measured".to_string(),
        "a barrier between a candidate unit and the carrier, with a matched sham barrier".to_string(),
    ];

    notes.push(format!(
        "the focal cohort was chosen as the largest cohort whose residual motion the image-motion model already explains ({:.3} px tolerance); {} cohort(s) were found",
        cfg.model_consistent_tolerance_px, cohorts_found
    ));
    notes.push(format!(
        "partition scores by k (units, L): {:?}",
        partition_scores
            .iter()
            .map(|(k, l)| format!("k={k}:{l:.2}"))
            .collect::<Vec<_>>()
    ));
    notes.push(
        "colour is weak evidence: a single object with differently coloured parts would partition the same way, which is one reason the partition alone does not decide the unit structure"
            .to_string(),
    );
    notes.push(format!(
        "the analysed cohort covers {} px of {} ({} tracks)",
        focal_area,
        frame_area,
        focal_obs.len()
    ));
    let _ = seg;

    let best_by_score = hypotheses[best_idx].id.clone();
    UnitAnalysis {
        verdict,
        conclusion,
        focal_cohort_tracks: focal_obs.iter().map(|o| o.track_id).collect(),
        focal_cohort_area_px: focal_area,
        cohorts_found,
        hypotheses,
        selected,
        best_by_score: Some(best_by_score),
        ambiguity_sets,
        missing_to_resolve,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::snapshot::{RegionRecord, TrackRecord};
    use crate::regions::descriptor::Visibility;
    use crate::regions::proposal::BBox;

    fn cfg() -> UnitsConfig {
        UnitsConfig {
            motion_tolerance_px: 0.35,
            model_consistent_tolerance_px: 0.5,
            min_cohort_area_fraction: 0.02,
            max_units: 4,
            kmeans_iterations: 25,
            kmeans_seed: 7,
            colour_scale: 0.25,
            grow_passes: 3,
            ambiguity_margin_relative: 0.05,
            relative_motion_observed_px: 0.35,
            residual_floor: 1e-6,
        }
    }

    fn region(id: u32, area: usize, colour: [f32; 3], residual: [f32; 2], cx: f64) -> RegionRecord {
        RegionRecord {
            region_id: id,
            area,
            centroid: [cx, 10.0],
            bbox: BBox {
                x0: cx as usize,
                y0: 5,
                x1: cx as usize + 6,
                y1: 15,
            },
            mean_rgb: colour,
            compactness: 0.7,
            aspect: 0.8,
            residual_mean: residual,
            residual_magnitude: (residual[0].powi(2) + residual[1].powi(2)).sqrt(),
            residual_valid: 10,
            residual_uncertainty_px: 0.1,
            residual_insufficient: false,
            residual_interpolated: false,
            residual_coherent: false,
            visibility: Visibility::Visible,
            visible_fraction: 1.0,
        }
    }

    fn track(id: u64, region_id: u32) -> TrackRecord {
        TrackRecord {
            track_id: id,
            state: TrackState::Active,
            age: 3,
            frames_since_update: 0,
            first_seen_frame: 0,
            last_seen_frame: 2,
            region_id: Some(region_id),
            parents: Vec::new(),
            children: Vec::new(),
            motion_compensated_iou: 0.9,
            assignment_cost: 0.1,
            identity_ambiguous: false,
            hypotheses: Vec::new(),
            occlusion: None,
            visibility: Some(Visibility::Visible),
            change: None,
        }
    }

    fn seg(n: usize) -> Segmentation {
        Segmentation {
            width: 8,
            height: 4,
            labels: vec![0; 32],
            region_count: n,
        }
    }

    /// Two coloured blobs plus a carrier, all sharing one motion, which is what
    /// S1 looks like: the shared motion must not be reported as one rigid unit.
    fn s1_like(relative_motion: f32) -> (Vec<TrackRecord>, Vec<RegionRecord>) {
        let mut tracks = Vec::new();
        let mut regions = Vec::new();
        let specs = [
            (1u32, [0.2f32, 0.7, 0.2], [0.0f32, 0.0f32]),
            (2, [0.2, 0.3, 0.8], [0.0, 0.0]),
            (3, [0.45, 0.3, 0.25], [0.0, 0.0]),
        ];
        for (i, (rid, colour, res)) in specs.iter().enumerate() {
            let mut r = *res;
            if i == 1 {
                r[0] += relative_motion;
            }
            tracks.push(track(*rid as u64, *rid));
            regions.push(region(*rid, 400, *colour, r, 10.0 + 15.0 * i as f64));
        }
        (tracks, regions)
    }

    #[test]
    fn shared_motion_is_not_collapsed_into_one_rigid_unit() {
        let (tracks, regions) = s1_like(0.0);
        let a = analyse(&tracks, &regions, &seg(3), &cfg(), 8 * 4 * 40);
        assert_eq!(a.verdict, Verdict::Unresolved);
        assert!(a.selected.is_none());
        assert!(a.hypotheses.len() >= 2);
        assert!(a.hypotheses.iter().any(|h| h.id == "H0_single_unit"));
        assert!(a.hypotheses.iter().any(|h| h.units.len() >= 2));
        assert!(!a.ambiguity_sets.is_empty());
        assert!(a.ambiguity_sets[0]
            .missing_observation
            .contains("intervention"));
        assert!(!a.ambiguity_sets[0].resolvable_under_current_sensing);
        for h in &a.hypotheses {
            assert!(
                !h.evidence_sufficient,
                "passive shared motion is not evidence"
            );
        }
    }

    #[test]
    fn independent_motion_lands_in_its_own_cohort() {
        let (tracks, regions) = s1_like(2.0);
        let a = analyse(&tracks, &regions, &seg(3), &cfg(), 8 * 4 * 40);
        // A member that moves on its own is not part of the shared-motion
        // cohort at all, so the cohort's own relative motion stays below noise
        // and no rigidity claim is made from it.
        assert!(a.cohorts_found >= 2, "cohorts: {}", a.cohorts_found);
        assert_ne!(a.selected.as_deref(), Some("H0_single_unit"));
        for h in &a.hypotheses {
            if !h.evidence_sufficient {
                assert!(h.evidence_note.contains("never moved relative"));
            }
        }
    }

    #[test]
    fn description_length_penalises_parameters() {
        let obs = vec![
            Observation {
                track_id: 1,
                region_id: 0,
                residual: [0.0, 0.0],
                colour: [0.2, 0.7, 0.2],
                area: 400,
                centroid: [10.0, 10.0],
                bbox: [5, 5, 15, 15],
                uncertainty_px: 0.1,
                interpolated: false,
            },
            Observation {
                track_id: 2,
                region_id: 1,
                residual: [0.0, 0.0],
                colour: [0.2, 0.3, 0.8],
                area: 400,
                centroid: [25.0, 10.0],
                bbox: [20, 5, 30, 15],
                uncertainty_px: 0.1,
                interpolated: false,
            },
        ];
        let one = build_units(&obs, &[0, 0], 1, "unit_");
        let two = build_units(&obs, &[0, 1], 2, "unit_");
        let (l1, p1, _, _) = description_length(&one, 0, false, &cfg());
        let (l2, p2, _, _) = description_length(&two, 0, false, &cfg());
        assert!(p2 > p1);
        // Splitting explains the colour difference, so its residual drops enough
        // to beat the parameter penalty: the partition is found, not assumed.
        assert!(l2 < l1, "L(1)={l1} L(2)={l2}");
    }

    #[test]
    fn identical_colours_do_not_get_partitioned() {
        let obs: Vec<Observation> = (0..4)
            .map(|i| Observation {
                track_id: i + 1,
                region_id: i as u32,
                residual: [0.0, 0.0],
                colour: [0.5, 0.5, 0.5],
                area: 100,
                centroid: [10.0 + i as f64 * 10.0, 10.0],
                bbox: [5, 5, 15, 15],
                uncertainty_px: 0.1,
                interpolated: false,
            })
            .collect();
        let mut best_k = 1;
        let mut best_l = f64::INFINITY;
        for k in 1..=4usize {
            let labels = kmeans_colour(&obs, k, &cfg());
            let units = build_units(&obs, &labels, k, "part_");
            let (l, _, _, _) = description_length(&units, 0, false, &cfg());
            if l < best_l {
                best_l = l;
                best_k = units.len();
            }
        }
        assert_eq!(best_k, 1, "no colour separation means no partition");
    }

    #[test]
    fn too_little_evidence_is_reported_as_not_analysed() {
        let (tracks, regions) = s1_like(0.0);
        let a = analyse(&tracks[..1], &regions[..1], &seg(1), &cfg(), 1000);
        assert_eq!(a.verdict, Verdict::NotAnalysed);
        assert!(a.conclusion.contains("no unit hypothesis"));
    }
}
