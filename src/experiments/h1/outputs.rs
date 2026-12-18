//! P5: the three H1 outputs, kept separate (spec 6, section 7).
//!
//! H1 answers three different questions and must not answer them with one number:
//!
//! * `MotionModes` — how many distinct motion models the observations support.
//! * `SupportComponents` — how many connected spatial supports carry those models. Two
//!   disconnected supports may share one motion model and stay separate.
//! * `PhysicalUnits` — an evaluator-side aggregation of support components into groups that the
//!   evidence relates to one another.
//!
//! `PhysicalUnits` carries no `physical_unit_id` in any per-pixel output: the spec forbids it and
//! H1 is not allowed to claim part-whole recognition. It is a reported count over support
//! components, with its grouping rule stated, so that "2 modes against 4" cannot be read as a
//! physical-object error. The grouping is conservative: components join a unit only when they
//! share a motion model and are spatially adjacent, or when an articulated/contact relationship
//! joins them (P6, not yet implemented).

use super::motion_models::Model;
use super::types::{PixelLabel, SupportComponent};

#[derive(Debug, Clone, serde::Serialize)]
pub struct MotionModeRecord {
    pub id: usize,
    pub family: String,
    pub affine: [f64; 6],
    pub support: f64,
    pub covariance: f64,
    pub flexible_terms: usize,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct MotionModes {
    pub count: usize,
    pub modes: Vec<MotionModeRecord>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SupportComponentRecord {
    pub id: u32,
    pub motion_model_id: u32,
    pub pixels: usize,
    pub mean_confidence: f32,
    pub bbox: [usize; 4],
    pub physical_relationship: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SupportComponents {
    pub count: usize,
    pub components: Vec<SupportComponentRecord>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PhysicalUnitRecord {
    pub id: usize,
    pub support_component_ids: Vec<u32>,
    pub motion_model_ids: Vec<u32>,
    pub pixels: usize,
    pub relationship: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PhysicalUnits {
    pub count: usize,
    /// Evaluator-side reference: distinct ground-truth object ids in the frame, background
    /// included. Inference never receives this; it is filled by the evaluator for comparison.
    pub reference_object_count: usize,
    /// How the count was produced, so it can never be mistaken for a per-pixel identity claim.
    pub method: String,
    pub units: Vec<PhysicalUnitRecord>,
    /// component id -> unit id, so per-pixel unit assignment can be recovered from the labels
    /// without changing the per-pixel output contract.
    pub unit_of_component: Vec<(u32, u32)>,
    /// Adjacent unit pairs whose relation H1 does not decide. Unresolved is a valid answer.
    pub unresolved_pairs: usize,
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }
    fn find(&mut self, a: usize) -> usize {
        let mut a = a;
        while self.parent[a] != a {
            self.parent[a] = self.parent[self.parent[a]];
            a = self.parent[a];
        }
        a
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

/// Build the three outputs from one frame's fitted modes, support components and pixel labels.
pub fn build(
    models: &[Model],
    components: &[SupportComponent],
    labels: &[PixelLabel],
    width: usize,
    height: usize,
    reference_object_count: usize,
) -> (MotionModes, SupportComponents, PhysicalUnits) {
    let modes = MotionModes {
        count: models.len(),
        modes: models
            .iter()
            .enumerate()
            .map(|(i, m)| MotionModeRecord {
                id: i,
                family: format!("{:?}", m.family).to_lowercase(),
                affine: m.affine,
                support: m.support,
                covariance: m.covariance,
                flexible_terms: m.flexible.len() / 2,
            })
            .collect(),
    };

    let comps = SupportComponents {
        count: components.len(),
        components: components
            .iter()
            .map(|c| SupportComponentRecord {
                id: c.id,
                motion_model_id: c.motion_model_id,
                pixels: c.pixels,
                mean_confidence: c.mean_confidence,
                bbox: c.bbox,
                physical_relationship: c.physical_relationship.clone(),
            })
            .collect(),
    };

    // Component ids are not guaranteed dense, so index by id through a lookup rather than by
    // casting the id to an index.
    let n = components.len();
    let max_id = components.iter().map(|c| c.id).max().unwrap_or(0) as usize;
    let mut index_of_id = vec![usize::MAX; max_id + 1];
    for (i, c) in components.iter().enumerate() {
        index_of_id[c.id as usize] = i;
    }

    // Pixel -> component index, for adjacency.
    let mut comp_of = vec![usize::MAX; width * height];
    for l in labels {
        if l.support_component_id != u32::MAX && l.x < width && l.y < height {
            let id = l.support_component_id as usize;
            if id < index_of_id.len() && index_of_id[id] != usize::MAX {
                comp_of[l.y * width + l.x] = index_of_id[id];
            }
        }
    }
    let model_of = |id: usize| -> u32 {
        components
            .iter()
            .find(|c| c.id == id as u32)
            .map(|c| c.motion_model_id)
            .unwrap_or(u32::MAX)
    };

    let mut uf = UnionFind::new(n.max(1));
    let mut adjacent_pairs: Vec<(usize, usize)> = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let a = comp_of[y * width + x];
            if a == usize::MAX {
                continue;
            }
            for (dx, dy) in [(1i32, 0i32), (0, 1)] {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 {
                    continue;
                }
                let b = comp_of[ny as usize * width + nx as usize];
                if b == usize::MAX || b == a {
                    continue;
                }
                adjacent_pairs.push((a.min(b), a.max(b)));
                // Same motion model and touching: one surface the evidence relates.
                if model_of(a) == model_of(b) && model_of(a) != u32::MAX {
                    uf.union(a, b);
                }
            }
        }
    }

    // Group by union-find root, in a deterministic order (first component id wins).
    let mut roots: Vec<usize> = Vec::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut group_of: Vec<Option<usize>> = vec![None; n];
    for id in 0..n {
        let root = uf.find(id);
        let gi = match roots.iter().position(|r| *r == root) {
            Some(gi) => gi,
            None => {
                roots.push(root);
                groups.push(Vec::new());
                groups.len() - 1
            }
        };
        groups[gi].push(id);
        group_of[id] = Some(gi);
    }

    let mut unresolved: Vec<(usize, usize)> = Vec::new();
    for (a, b) in adjacent_pairs {
        if let (Some(ga), Some(gb)) = (group_of[a], group_of[b]) {
            if ga != gb {
                let pair = (ga.min(gb), ga.max(gb));
                if !unresolved.contains(&pair) {
                    unresolved.push(pair);
                }
            }
        }
    }

    let units: Vec<PhysicalUnitRecord> = groups
        .iter()
        .enumerate()
        .map(|(gi, g)| {
            let ids: Vec<u32> = g.iter().map(|i| *i as u32).collect();
            let mut model_ids: Vec<u32> = g.iter().map(|i| model_of(*i)).collect();
            model_ids.sort_unstable();
            model_ids.dedup();
            let pixels = g
                .iter()
                .filter_map(|i| components.iter().find(|c| c.id == *i as u32))
                .map(|c| c.pixels)
                .sum();
            let touches_other = unresolved.iter().any(|(a, b)| *a == gi || *b == gi);
            PhysicalUnitRecord {
                id: gi,
                support_component_ids: ids,
                motion_model_ids: model_ids,
                pixels,
                relationship: if touches_other {
                    "unresolved".to_string()
                } else {
                    "separate".to_string()
                },
            }
        })
        .collect();

    let physical = PhysicalUnits {
        count: units.len(),
        reference_object_count,
        method: "support components grouped by shared motion model and spatial adjacency; \
                 articulated and contact relations not yet implemented; no physical_unit_id is \
                 emitted per pixel"
            .to_string(),
        units,
        unit_of_component: groups
            .iter()
            .enumerate()
            .flat_map(|(gi, g)| g.iter().map(move |i| (*i as u32, gi as u32)))
            .collect(),
        unresolved_pairs: unresolved.len(),
    };

    (modes, comps, physical)
}
