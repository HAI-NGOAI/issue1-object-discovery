//! Persistent long-term trajectories (mission 4.1-4.3).
//!
//! A physical object cannot be identified from one frame or one two-frame flow
//! field. This module accumulates each track's history across the whole run and
//! keeps the evidence channels **separate**, so a later stage can ask which channel
//! supports a grouping instead of receiving one averaged motion number:
//!
//! | channel | what it carries |
//! |---|---|
//! | motion | camera-compensated residual per frame, and its uncertainty |
//! | geometry | centroid path, per-frame velocity, displacement |
//! | appearance | mean colour and area per frame, kept as a series |
//! | visibility | whether the track was visible in that window, and its gaps |
//! | change | normalised change energy per window, when the predictor ran |
//! | identity | ancestry (parents/children) and association cost |
//!
//! Nothing here decides identity or grouping. It is the representation the unit
//! discovery stage reads.

use serde::{Deserialize, Serialize};

use crate::pipeline::snapshot::WindowSnapshot;

/// One window's observation of a trajectory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrajectorySample {
    pub window: u32,
    pub frame: u32,
    pub centroid: [f64; 2],
    pub area: f64,
    pub colour: [f32; 3],
    /// Camera-compensated residual motion, pixels.
    pub residual: [f32; 2],
    pub residual_uncertainty_px: f32,
    /// Normalised change energy for this window, when a predictor produced one.
    pub change_energy: Option<f32>,
    pub visible: bool,
}

/// A track's full observed history.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trajectory {
    pub track_id: u64,
    pub samples: Vec<TrajectorySample>,
    /// Windows in which the track existed but had no observation.
    pub gaps: u32,
    /// Parents and children in the lineage graph, kept for identity reasoning.
    pub parents: Vec<u64>,
    pub children: Vec<u64>,
    pub mean_association_cost: f64,
}

impl Trajectory {
    pub fn first_window(&self) -> Option<u32> {
        self.samples.first().map(|s| s.window)
    }
    pub fn last_window(&self) -> Option<u32> {
        self.samples.last().map(|s| s.window)
    }
    /// Number of windows the trajectory spans, gaps included.
    pub fn span(&self) -> u32 {
        match (self.first_window(), self.last_window()) {
            (Some(a), Some(b)) => b - a + 1,
            _ => 0,
        }
    }
    /// Mean camera-compensated residual over the trajectory.
    pub fn mean_residual(&self) -> [f32; 2] {
        if self.samples.is_empty() {
            return [0.0, 0.0];
        }
        let n = self.samples.len() as f32;
        [
            self.samples.iter().map(|s| s.residual[0]).sum::<f32>() / n,
            self.samples.iter().map(|s| s.residual[1]).sum::<f32>() / n,
        ]
    }
    /// Total displacement of the centroid over the trajectory.
    pub fn displacement(&self) -> f64 {
        match (self.samples.first(), self.samples.last()) {
            (Some(a), Some(b)) => {
                let dx = b.centroid[0] - a.centroid[0];
                let dy = b.centroid[1] - a.centroid[1];
                (dx * dx + dy * dy).sqrt()
            }
            _ => 0.0,
        }
    }
    /// Frames per window, from the sample spacing, for velocity estimates.
    pub fn per_frame_velocity(&self) -> Vec<[f64; 2]> {
        self.samples
            .windows(2)
            .filter(|w| w[1].frame > w[0].frame)
            .map(|w| {
                let dt = (w[1].frame - w[0].frame) as f64;
                [
                    (w[1].centroid[0] - w[0].centroid[0]) / dt,
                    (w[1].centroid[1] - w[0].centroid[1]) / dt,
                ]
            })
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrajectorySummary {
    pub trajectories: usize,
    pub windows: usize,
    pub mean_span: f64,
    pub max_span: u32,
    pub spanning_most_of_run: usize,
    pub total_gaps: u32,
    pub with_change_energy: usize,
}

/// Build the trajectory set from the run's windows.
pub fn build(snapshots: &[WindowSnapshot]) -> Vec<Trajectory> {
    let mut out: Vec<Trajectory> = Vec::new();
    for w in snapshots {
        for t in &w.tracks {
            let Some(region) = t
                .region_id
                .and_then(|rid| w.regions.iter().find(|r| r.region_id == rid))
            else {
                continue;
            };
            let sample = TrajectorySample {
                window: w.window_index,
                frame: w.frame.sequence as u32,
                centroid: region.centroid,
                area: region.area as f64,
                colour: region.mean_rgb,
                residual: region.residual_mean,
                residual_uncertainty_px: region.residual_uncertainty_px,
                change_energy: t.change.as_ref().map(|c| c.normalized),
                visible: !matches!(
                    t.visibility,
                    Some(crate::regions::descriptor::Visibility::Occluded)
                ),
            };
            match out.iter_mut().find(|tr| tr.track_id == t.track_id) {
                Some(tr) => tr.samples.push(sample),
                None => out.push(Trajectory {
                    track_id: t.track_id,
                    samples: vec![sample],
                    gaps: 0,
                    parents: t.parents.clone(),
                    children: t.children.clone(),
                    mean_association_cost: t.assignment_cost,
                }),
            }
        }
    }
    for tr in out.iter_mut() {
        tr.samples.sort_by_key(|s| s.window);
        tr.samples.dedup_by_key(|s| s.window);
        let span = tr.span();
        tr.gaps = span.saturating_sub(tr.samples.len() as u32);
    }
    out
}

pub fn summarise(trajectories: &[Trajectory], windows: usize) -> TrajectorySummary {
    let n = trajectories.len();
    let mean_span = if n == 0 {
        0.0
    } else {
        trajectories.iter().map(|t| t.span() as f64).sum::<f64>() / n as f64
    };
    TrajectorySummary {
        trajectories: n,
        windows,
        mean_span,
        max_span: trajectories.iter().map(|t| t.span()).max().unwrap_or(0),
        spanning_most_of_run: trajectories
            .iter()
            .filter(|t| windows > 0 && t.span() as usize * 2 > windows)
            .count(),
        total_gaps: trajectories.iter().map(|t| t.gaps).sum(),
        with_change_energy: trajectories
            .iter()
            .filter(|t| t.samples.iter().any(|s| s.change_energy.is_some()))
            .count(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(window: u32, x: f64) -> TrajectorySample {
        TrajectorySample {
            window,
            frame: window,
            centroid: [x, 0.0],
            area: 10.0,
            colour: [0.5, 0.5, 0.5],
            residual: [0.1, 0.0],
            residual_uncertainty_px: 0.05,
            change_energy: None,
            visible: true,
        }
    }

    #[test]
    fn span_gaps_and_displacement_are_consistent() {
        let t = Trajectory {
            track_id: 1,
            samples: vec![sample(0, 0.0), sample(2, 4.0), sample(3, 6.0)],
            gaps: 0,
            parents: Vec::new(),
            children: Vec::new(),
            mean_association_cost: 0.0,
        };
        assert_eq!(t.span(), 4);
        assert!((t.displacement() - 6.0).abs() < 1e-9);
        assert_eq!(t.per_frame_velocity().len(), 2);
        assert!((t.per_frame_velocity()[0][0] - 2.0).abs() < 1e-9);
    }

    #[test]
    fn summary_counts_long_trajectories() {
        let long = Trajectory {
            track_id: 1,
            samples: (0..8).map(|w| sample(w, w as f64)).collect(),
            gaps: 0,
            parents: Vec::new(),
            children: Vec::new(),
            mean_association_cost: 0.0,
        };
        let short = Trajectory {
            track_id: 2,
            samples: vec![sample(0, 0.0)],
            gaps: 0,
            parents: Vec::new(),
            children: Vec::new(),
            mean_association_cost: 0.0,
        };
        let s = summarise(&[long, short], 8);
        assert_eq!(s.trajectories, 2);
        assert_eq!(s.max_span, 8);
        assert_eq!(s.spanning_most_of_run, 1);
    }
}
