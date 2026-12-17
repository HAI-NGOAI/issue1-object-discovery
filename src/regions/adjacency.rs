//! Region adjacency graph.
//!
//! Local edges come from shared boundary length between proposals. The local
//! degree is capped by configuration; how many edges the cap discarded is
//! recorded so a missed relation can be attributed to the cap rather than
//! reported as an absence of relation.

use crate::vision::oversegmentation::Segmentation;
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct AdjacencyEdge {
    pub a: u32,
    pub b: u32,
    pub shared_boundary: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Adjacency {
    pub edges: Vec<AdjacencyEdge>,
    pub degree: Vec<u32>,
}

pub fn build(seg: &Segmentation) -> Adjacency {
    let k = seg.region_count;
    let mut counts: Vec<(u32, u32, usize)> = Vec::new();
    let push = |a: u32, b: u32, counts: &mut Vec<(u32, u32, usize)>| {
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        match counts
            .iter_mut()
            .find(|(x, y, _)| *x == lo && *y == hi)
        {
            Some(e) => e.2 += 1,
            None => counts.push((lo, hi, 1)),
        }
    };
    for y in 0..seg.height {
        for x in 0..seg.width {
            let l = seg.label_at(x, y);
            if x + 1 < seg.width {
                let r = seg.label_at(x + 1, y);
                if r != l {
                    push(l, r, &mut counts);
                }
            }
            if y + 1 < seg.height {
                let d = seg.label_at(x, y + 1);
                if d != l {
                    push(l, d, &mut counts);
                }
            }
        }
    }
    let mut degree = vec![0u32; k];
    for (a, b, _) in &counts {
        degree[*a as usize] += 1;
        degree[*b as usize] += 1;
    }
    let mut edges: Vec<AdjacencyEdge> = counts
        .into_iter()
        .map(|(a, b, s)| AdjacencyEdge {
            a,
            b,
            shared_boundary: s,
        })
        .collect();
    edges.sort_by(|x, y| {
        y.shared_boundary
            .cmp(&x.shared_boundary)
            .then(x.a.cmp(&y.a))
            .then(x.b.cmp(&y.b))
    });
    Adjacency { edges, degree }
}

impl Adjacency {
    pub fn neighbours(&self, region: u32) -> Vec<(u32, usize)> {
        let mut out = Vec::new();
        for e in &self.edges {
            if e.a == region {
                out.push((e.b, e.shared_boundary));
            } else if e.b == region {
                out.push((e.a, e.shared_boundary));
            }
        }
        out
    }

    /// Keep at most `d_loc` strongest local edges per region, counted in both
    /// directions. Returns the kept edges and the number discarded.
    pub fn local_edges_capped(&self, d_loc: u32) -> (Vec<AdjacencyEdge>, usize) {
        let mut per_node: Vec<u32> = vec![0; self.degree.len()];
        let mut kept = Vec::new();
        let mut dropped = 0usize;
        for e in &self.edges {
            if per_node[e.a as usize] < d_loc && per_node[e.b as usize] < d_loc {
                per_node[e.a as usize] += 1;
                per_node[e.b as usize] += 1;
                kept.push(*e);
            } else {
                dropped += 1;
            }
        }
        (kept, dropped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stripes(n: usize) -> Segmentation {
        let w = n * 4;
        let h = 6;
        let mut labels = vec![0u32; w * h];
        for y in 0..h {
            for x in 0..w {
                labels[y * w + x] = (x / 4) as u32;
            }
        }
        Segmentation {
            width: w,
            height: h,
            labels,
            region_count: n,
        }
    }

    #[test]
    fn stripes_are_adjacent_in_a_chain() {
        let seg = stripes(4);
        let adj = build(&seg);
        assert_eq!(adj.edges.len(), 3);
        assert_eq!(adj.neighbours(1).len(), 2);
        assert_eq!(adj.neighbours(0).len(), 1);
        assert_eq!(adj.degree[1], 2);
    }

    #[test]
    fn local_degree_cap_is_enforced_and_counted() {
        let seg = stripes(6);
        let adj = build(&seg);
        let (kept, dropped) = adj.local_edges_capped(1);
        assert!(dropped > 0);
        let mut per_node = vec![0u32; adj.degree.len()];
        for e in &kept {
            per_node[e.a as usize] += 1;
            per_node[e.b as usize] += 1;
        }
        assert!(per_node.iter().all(|d| *d <= 1));
        assert_eq!(kept.len() + dropped, adj.edges.len());
    }

    #[test]
    fn single_region_has_no_edges() {
        let seg = Segmentation {
            width: 4,
            height: 4,
            labels: vec![0; 16],
            region_count: 1,
        };
        let adj = build(&seg);
        assert!(adj.edges.is_empty());
    }
}
