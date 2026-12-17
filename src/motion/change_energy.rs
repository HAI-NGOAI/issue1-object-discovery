//! Change energy: how far a region track's feature vector departs from an
//! explicit, documented prediction.
//!
//! ## Definition
//!
//! For region track `i` at time `t`, the feature vector is
//! `f_i(t) = [mean residual vx (px), mean residual vy (px), ln(area px)]`.
//!
//! Prediction `fhat_i(t)`:
//!
//! * `linear_extrapolation`: `2 f(t-1) - f(t-2)` when two past samples exist;
//! * `constant_hold`: `f(t-1)` when only one exists;
//! * `no_history`: no prediction, so no residual is defined.
//!
//! Residuals use a weighted norm with a diagonal weight matrix `W` and fixed
//! per-component scales `s`, both from configuration, because the three
//! components carry different units:
//!
//! ```text
//! raw        = sqrt( sum_k w_k (f_k - fhat_k)^2 )                  [mixed units, kept for inspection]
//! normalized = sqrt( sum_k w_k ((f_k - fhat_k)/s_k)^2 ) / sigma_i  [dimensionless]
//! ```
//!
//! `sigma_i` is the standard deviation of the track's recent normalised
//! residuals (before dividing), floored by `change.uncertainty_floor`, so a
//! track that is simply noisy does not read as high change.
//!
//! The **no-history baseline** is the window mean of the history
//! (`constant_hold` against the mean rather than the last sample). Its residual
//! is computed with the same norm and recorded next to the predictor's, and
//! `beats_baseline` says which was smaller on this frame. Both are stored so the
//! predictor can be judged, not assumed.
//!
//! A large residual is not evidence of a cause; it is a change observation.

use crate::config::ChangeConfig;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::collections::VecDeque;

const SERIES_CAP: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PredictorKind {
    LinearExtrapolation,
    ConstantHold,
    NoHistory,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct FeatureVector {
    pub vx: f32,
    pub vy: f32,
    pub log_area: f32,
}

impl FeatureVector {
    pub fn as_array(&self) -> [f32; 3] {
        [self.vx, self.vy, self.log_area]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeEnergyRecord {
    pub raw: f32,
    pub normalized: f32,
    pub predictor: PredictorKind,
    pub baseline_raw: Option<f32>,
    pub baseline_normalized: Option<f32>,
    pub beats_baseline: Option<bool>,
    pub uncertainty: f32,
    pub missing: bool,
    pub raw_vector: [f32; 3],
    pub predicted_vector: Option<[f32; 3]>,
    pub baseline_vector: Option<[f32; 3]>,
    pub normalized_vector: [f32; 3],
    pub scales: [f32; 3],
    pub weights: [f32; 3],
    pub history_len: u32,
}

#[derive(Debug, Default)]
struct TrackHistory {
    samples: VecDeque<FeatureVector>,
    recent_residuals: VecDeque<f32>,
    series: VecDeque<f32>,
}

#[derive(Debug)]
pub struct ChangeTracker {
    cfg: ChangeConfig,
    tracks: HashMap<u64, TrackHistory>,
}

fn uncertainty_of(cfg: &ChangeConfig, entry: &TrackHistory) -> f32 {
    let floor = cfg.uncertainty_floor;
    if entry.recent_residuals.len() < 2 {
        return floor;
    }
    let n = entry.recent_residuals.len() as f32;
    let mean = entry.recent_residuals.iter().sum::<f32>() / n;
    let var = entry
        .recent_residuals
        .iter()
        .map(|r| (r - mean) * (r - mean))
        .sum::<f32>()
        / n;
    (var.sqrt()).max(floor)
}

impl ChangeTracker {
    pub fn new(cfg: ChangeConfig) -> Self {
        Self {
            cfg,
            tracks: HashMap::new(),
        }
    }

    pub fn config(&self) -> &ChangeConfig {
        &self.cfg
    }

    pub fn forget(&mut self, track_id: u64) {
        self.tracks.remove(&track_id);
    }

    /// Normalised change series, oldest first, for the candidate graph.
    pub fn normalized_series(&self, track_id: u64) -> Vec<f32> {
        self.tracks
            .get(&track_id)
            .map(|h| h.series.iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn active_tracks(&self) -> Vec<u64> {
        let mut v: Vec<u64> = self.tracks.keys().copied().collect();
        v.sort_unstable();
        v
    }

    pub fn history_len(&self, track_id: u64) -> u32 {
        self.tracks
            .get(&track_id)
            .map(|h| h.samples.len() as u32)
            .unwrap_or(0)
    }

    pub fn update(&mut self, track_id: u64, obs: Option<FeatureVector>) -> ChangeEnergyRecord {
        let cfg = &self.cfg;
        let scales = [cfg.scale_vx_px, cfg.scale_vy_px, cfg.scale_log_area];
        let weights = [cfg.w_vx, cfg.w_vy, cfg.w_area];
        let entry = self.tracks.entry(track_id).or_default();
        let history_len = entry.samples.len() as u32;

        let predicted: Option<[f32; 3]>;
        let predictor: PredictorKind;
        match entry.samples.len() {
            0 => {
                predicted = None;
                predictor = PredictorKind::NoHistory;
            }
            1 => {
                let last = entry.samples.back().unwrap().as_array();
                predicted = Some(last);
                predictor = PredictorKind::ConstantHold;
            }
            _ => {
                let n = entry.samples.len();
                let last = entry.samples[n - 1].as_array();
                let prev = entry.samples[n - 2].as_array();
                predicted = Some([
                    2.0 * last[0] - prev[0],
                    2.0 * last[1] - prev[1],
                    2.0 * last[2] - prev[2],
                ]);
                predictor = PredictorKind::LinearExtrapolation;
            }
        }

        let baseline: Option<[f32; 3]> = if entry.samples.is_empty() {
            None
        } else {
            let n = entry.samples.len() as f32;
            let mut acc = [0.0f32; 3];
            for s in &entry.samples {
                let a = s.as_array();
                acc[0] += a[0];
                acc[1] += a[1];
                acc[2] += a[2];
            }
            Some([acc[0] / n, acc[1] / n, acc[2] / n])
        };

        let f = obs.map(|o| o.as_array()).unwrap_or([0.0; 3]);
        let weighted_raw = |target: &[f32; 3]| -> f32 {
            let mut acc = 0.0f32;
            for k in 0..3 {
                let d = f[k] - target[k];
                acc += weights[k] * d * d;
            }
            acc.max(0.0).sqrt()
        };
        let weighted_norm = |target: &[f32; 3]| -> (f32, [f32; 3]) {
            let mut acc = 0.0f32;
            let mut nv = [0.0f32; 3];
            for k in 0..3 {
                let d = (f[k] - target[k]) / scales[k];
                nv[k] = d;
                acc += weights[k] * d * d;
            }
            (acc.max(0.0).sqrt(), nv)
        };

        if obs.is_none() {
            // Missing observation: no residual, no history update.
            return ChangeEnergyRecord {
                raw: 0.0,
                normalized: 0.0,
                predictor,
                baseline_raw: None,
                baseline_normalized: None,
                beats_baseline: None,
                uncertainty: uncertainty_of(cfg, entry),
                missing: true,
                raw_vector: f,
                predicted_vector: predicted,
                baseline_vector: baseline,
                normalized_vector: [0.0; 3],
                scales,
                weights,
                history_len,
            };
        }

        let uncertainty = uncertainty_of(cfg, entry);
        let (raw, normalized_vector, normalized, baseline_raw, baseline_normalized, baseline_vector) =
            match predicted {
                None => (0.0, [0.0f32; 3], 0.0, None, None, baseline),
                Some(p) => {
                    let raw = weighted_raw(&p);
                    let (norm_raw, nv) = weighted_norm(&p);
                    let normalized = norm_raw / uncertainty;
                    entry.recent_residuals.push_back(norm_raw);
                    while entry.recent_residuals.len() > cfg.uncertainty_window as usize {
                        entry.recent_residuals.pop_front();
                    }
                    let (braw, bnorm, bvec) = match baseline {
                        Some(b) => {
                            let braw = weighted_raw(&b);
                            let (bn, _) = weighted_norm(&b);
                            (Some(braw), Some(bn / uncertainty), Some(b))
                        }
                        None => (None, None, None),
                    };
                    (raw, nv, normalized, braw, bnorm, bvec)
                }
            };

        entry.samples.push_back(FeatureVector {
            vx: f[0],
            vy: f[1],
            log_area: f[2],
        });
        while entry.samples.len() > cfg.history_window as usize {
            entry.samples.pop_front();
        }
        entry.series.push_back(normalized);
        while entry.series.len() > SERIES_CAP {
            entry.series.pop_front();
        }

        let beats_baseline = match baseline_raw {
            Some(b) => Some(raw < b),
            None => None,
        };

        ChangeEnergyRecord {
            raw,
            normalized,
            predictor,
            baseline_raw,
            baseline_normalized,
            beats_baseline,
            uncertainty,
            missing: false,
            raw_vector: f,
            predicted_vector: predicted,
            baseline_vector,
            normalized_vector,
            scales,
            weights,
            history_len,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> ChangeConfig {
        ChangeConfig {
            history_window: 6,
            uncertainty_window: 4,
            uncertainty_floor: 0.25,
            w_vx: 1.0,
            w_vy: 1.0,
            w_area: 0.5,
            scale_vx_px: 2.0,
            scale_vy_px: 2.0,
            scale_log_area: 0.05,
        }
    }

    fn fv(vx: f32, vy: f32, area_px: f32) -> FeatureVector {
        FeatureVector {
            vx,
            vy,
            log_area: area_px.ln(),
        }
    }

    #[test]
    fn no_history_gives_no_residual() {
        let mut t = ChangeTracker::new(cfg());
        let r = t.update(1, Some(fv(0.0, 0.0, 100.0)));
        assert_eq!(r.predictor, PredictorKind::NoHistory);
        assert_eq!(r.raw, 0.0);
        assert_eq!(r.history_len, 0);
        assert!(!r.missing);
    }

    #[test]
    fn constant_signal_produces_low_residual_after_warmup() {
        let mut t = ChangeTracker::new(cfg());
        for _ in 0..6 {
            t.update(1, Some(fv(1.0, 0.5, 100.0)));
        }
        let r = t.update(1, Some(fv(1.0, 0.5, 100.0)));
        assert_eq!(r.predictor, PredictorKind::LinearExtrapolation);
        assert!(r.raw < 1e-4, "raw {}", r.raw);
        assert!(r.normalized < 1e-3, "normalized {}", r.normalized);
    }

    #[test]
    fn step_change_produces_a_large_residual() {
        let mut t = ChangeTracker::new(cfg());
        for _ in 0..5 {
            t.update(1, Some(fv(0.0, 0.0, 100.0)));
        }
        let r = t.update(1, Some(fv(6.0, 0.0, 100.0)));
        assert!(r.raw > 5.0, "raw {}", r.raw);
        assert!(r.normalized > 1.0, "normalized {}", r.normalized);
    }

    #[test]
    fn linear_ramp_is_predicted_better_than_the_constant_baseline() {
        let mut t = ChangeTracker::new(cfg());
        let mut last = None;
        for i in 0..8 {
            last = Some(t.update(1, Some(fv(i as f32 * 0.5, 0.0, 100.0))));
        }
        let r = last.unwrap();
        assert_eq!(r.predictor, PredictorKind::LinearExtrapolation);
        assert_eq!(r.beats_baseline, Some(true), "{:?}", r);
        assert!(r.raw < r.baseline_raw.unwrap());
    }

    #[test]
    fn missing_observation_is_flagged_and_does_not_advance_history() {
        let mut t = ChangeTracker::new(cfg());
        for _ in 0..3 {
            t.update(7, Some(fv(1.0, 1.0, 50.0)));
        }
        let before = t.history_len(7);
        let r = t.update(7, None);
        assert!(r.missing);
        assert_eq!(t.history_len(7), before);
        assert_eq!(r.raw, 0.0);
    }

    #[test]
    fn series_is_recorded_per_track_and_bounded() {
        let mut t = ChangeTracker::new(cfg());
        for i in 0..100 {
            t.update(3, Some(fv((i % 3) as f32, 0.0, 100.0)));
        }
        let s = t.normalized_series(3);
        assert!(s.len() <= SERIES_CAP);
        assert!(s.len() > 10);
    }

    #[test]
    fn uncertainty_floor_prevents_division_blowup() {
        let mut t = ChangeTracker::new(cfg());
        for _ in 0..6 {
            t.update(2, Some(fv(0.0, 0.0, 100.0)));
        }
        let r = t.update(2, Some(fv(0.0, 0.0, 100.0)));
        assert!(r.uncertainty >= 0.25);
        assert!(r.normalized.is_finite());
    }

    #[test]
    fn tracks_are_independent() {
        let mut t = ChangeTracker::new(cfg());
        for _ in 0..4 {
            t.update(1, Some(fv(0.0, 0.0, 100.0)));
            t.update(2, Some(fv(5.0, 0.0, 100.0)));
        }
        let a = t.update(1, Some(fv(0.0, 0.0, 100.0)));
        let b = t.update(2, Some(fv(9.0, 0.0, 100.0)));
        assert!(a.raw < 1e-3);
        assert!(b.raw > 3.0);
    }
}
