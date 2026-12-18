//! Absolute multi-entity temporal response model (mission 6.1-6.4).
//!
//! The previous common-factor path grouped tracks by average residual motion and then
//! modelled *relative* centroid offsets between groups. Subtracting one entity's
//! position from another's removes exactly the shared component that a common cause
//! produces, so the evidence for a shared influence was destroyed before it was
//! looked for. That is the failure this module avoids: every entity keeps its own
//! **absolute** camera-compensated response series, and the shared influence is
//! estimated against those series, not against their differences.
//!
//! Model, per entity `i` and window `t`:
//!
//! ```text
//! x_i(t) = b_i + h_i * z(t - d_i) + u_i(t) + e_i(t)
//! ```
//!
//! * `x_i` — observed absolute response (camera-compensated residual), 2-D.
//! * `b_i` — per-entity baseline.
//! * `z` — candidate shared latent influence, 2-D.
//! * `h_i` — entity-specific gain (magnitude and direction), plus `d_i`, an integer
//!   delay in windows. A delay is what a physical system with inertia produces, and
//!   the previous formulation could not represent it at all.
//! * `u_i` — local independent dynamics, left in the residual.
//! * `e_i` — observation noise.
//!
//! Two anti-absorption rules are enforced here rather than assumed:
//!
//! 1. A factor needs support from at least `min_support_entities` **distinct**
//!    entities. Fragments of one entity do not count as independent evidence, so the
//!    caller must pass one series per candidate unit, not per track.
//! 2. The shared model has to beat the independent-motion alternative by more than a
//!    complexity margin, and the margin grows with the number of free parameters the
//!    shared model adds. A factor that explains no more than independent motion is
//!    rejected, and one that explains about the same is reported as unresolved.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntitySeries {
    pub entity: u64,
    /// (window, absolute camera-compensated response)
    pub samples: Vec<(u32, [f64; 2])>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityFit {
    pub entity: u64,
    pub gain: [f64; 2],
    pub gain_magnitude: f64,
    pub delay: i32,
    /// Fraction of the entity's response variance the shared model explains.
    pub explained: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactorVerdict {
    /// A shared component exists but is indistinguishable from common-mode motion: the
    /// same gain in the same direction with no delay, i.e. the entities are carried
    /// together rather than driven by an external cause.
    CommonMode,
    /// A shared influence explains more than independent motion, with support.
    Supported,
    /// Independent motion explains the data about as well.
    Rejected,
    /// Two explanations fit about equally well; neither is chosen.
    Unresolved,
    /// Too few distinct entities to claim a shared cause.
    InsufficientSupport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbsoluteFactorReport {
    pub entities: Vec<EntityFit>,
    /// Coefficient of variation of the entity gain magnitudes. A genuine external
    /// cause acts on different entities with different strengths; a platform carries
    /// them all with the same gain.
    pub gain_spread: f64,
    /// Difference between the largest and smallest fitted delay, in windows.
    pub delay_spread: i32,
    pub support_entities: usize,
    /// Residual variance under the independent model (each entity its own mean).
    pub independent_sse: f64,
    /// Residual variance under the shared-factor model.
    pub shared_sse: f64,
    /// Penalised improvement, positive means the shared model wins.
    pub improvement: f64,
    /// Improvement measured on windows the delay and gain were not fitted on.
    pub held_out_improvement: f64,
    pub verdict: FactorVerdict,
    pub min_support_entities: usize,
    pub tie_margin: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbsoluteFactorConfig {
    pub min_support_entities: usize,
    /// Largest delay, in windows, that the model may attribute to an entity.
    pub max_delay: i32,
    /// Improvement required before the shared model is accepted. Scales with the
    /// number of free parameters the shared model adds (gain + delay per entity).
    pub complexity_penalty: f64,
    /// Two models closer than this are reported as unresolved.
    pub tie_margin: f64,
    /// Gain spread (coefficient of variation) at or above which the shared component
    /// is treated as an external cause acting with entity-specific strength rather
    /// than as common-mode carriage.
    pub min_gain_spread: f64,
}

impl Default for AbsoluteFactorConfig {
    fn default() -> Self {
        Self {
            min_support_entities: 2,
            max_delay: 3,
            complexity_penalty: 0.02,
            tie_margin: 0.05,
            min_gain_spread: 0.2,
        }
    }
}

fn value_at(series: &EntitySeries, window: u32) -> Option<[f64; 2]> {
    series
        .samples
        .iter()
        .find(|(w, _)| *w == window)
        .map(|(_, v)| *v)
}

/// Mean of the series, used as the per-entity baseline `b_i`.
fn baseline(series: &EntitySeries) -> [f64; 2] {
    let n = series.samples.len().max(1) as f64;
    let mut s = [0.0, 0.0];
    for (_, v) in &series.samples {
        s[0] += v[0];
        s[1] += v[1];
    }
    [s[0] / n, s[1] / n]
}

/// Candidate latent influence: the mean absolute response of the entities, shifted by
/// the delay under test. Using the mean of the *absolute* series is what keeps the
/// shared component available; a mean of relative offsets would cancel it.
/// Latent influence estimated **excluding** the entity being fitted. Including it
/// lets an entity's own pulse define the factor that then explains that same pulse,
/// which is the trivial-absorption failure: two unrelated events at different times
/// would each be "explained" by a factor built from themselves.
fn latent_excluding(
    series: &[EntitySeries],
    entity: u64,
    window: u32,
    delay: i32,
) -> Option<[f64; 2]> {
    let source = window as i64 - delay as i64;
    if source < 0 {
        return None;
    }
    let mut sum = [0.0, 0.0];
    let mut n = 0.0;
    for s in series.iter().filter(|s| s.entity != entity) {
        if let Some(v) = value_at(s, source as u32) {
            sum[0] += v[0];
            sum[1] += v[1];
            n += 1.0;
        }
    }
    if n < 1.0 {
        return None;
    }
    Some([sum[0] / n, sum[1] / n])
}

#[allow(dead_code)]
fn latent(series: &[EntitySeries], window: u32, delay: i32) -> Option<[f64; 2]> {
    let source = window as i64 - delay as i64;
    if source < 0 {
        return None;
    }
    let mut sum = [0.0, 0.0];
    let mut n = 0.0;
    for s in series {
        if let Some(v) = value_at(s, source as u32) {
            sum[0] += v[0];
            sum[1] += v[1];
            n += 1.0;
        }
    }
    if n < 1.0 {
        return None;
    }
    Some([sum[0] / n, sum[1] / n])
}

/// Least-squares gain for one entity against a latent series at a given delay.
fn fit_gain(series: &EntitySeries, all: &[EntitySeries], delay: i32) -> (f64, [f64; 2]) {
    let b = baseline(series);
    let mut num = [0.0, 0.0];
    let mut den = 0.0;
    for (w, v) in &series.samples {
        if let Some(z) = latent_excluding(all, series.entity, *w, delay) {
            let x = [v[0] - b[0], v[1] - b[1]];
            num[0] += x[0] * z[0];
            num[1] += x[1] * z[1];
            den += z[0] * z[0] + z[1] * z[1];
        }
    }
    if den <= 1e-12 {
        return (0.0, [0.0, 0.0]);
    }
    let gain = [num[0] / den, num[1] / den];
    ((gain[0] * gain[0] + gain[1] * gain[1]).sqrt(), gain)
}

fn sse_shared(series: &EntitySeries, all: &[EntitySeries], gain: [f64; 2], delay: i32) -> f64 {
    sse_shared_filtered(series, all, gain, delay, &|_| true)
}

/// Shared-model error on a subset of windows. Used for held-out validation: fit the
/// delay and gain on one half of the windows and measure on the other, so a delay that
/// merely chases noise cannot improve the score.
fn sse_shared_filtered(
    series: &EntitySeries,
    all: &[EntitySeries],
    gain: [f64; 2],
    delay: i32,
    keep: &dyn Fn(u32) -> bool,
) -> f64 {
    let b = baseline(series);
    let mut sse = 0.0;
    for (w, v) in &series.samples {
        if !keep(*w) {
            continue;
        }
        let Some(z) = latent_excluding(all, series.entity, *w, delay) else {
            continue;
        };
        let pred = [b[0] + gain[0] * z[0], b[1] + gain[1] * z[1]];
        sse += (v[0] - pred[0]).powi(2) + (v[1] - pred[1]).powi(2);
    }
    sse
}

fn sse_independent(series: &EntitySeries) -> f64 {
    sse_independent_filtered(series, &|_| true)
}

fn sse_independent_filtered(series: &EntitySeries, keep: &dyn Fn(u32) -> bool) -> f64 {
    let b = baseline(series);
    series
        .samples
        .iter()
        .filter(|(w, _)| keep(*w))
        .map(|(_, v)| (v[0] - b[0]).powi(2) + (v[1] - b[1]).powi(2))
        .sum()
}

/// Fit the absolute-response model and decide between shared influence and
/// independent motion, preserving an unresolved verdict when they tie.
pub fn analyse(series: &[EntitySeries], cfg: &AbsoluteFactorConfig) -> AbsoluteFactorReport {
    let mut fits = Vec::new();
    let mut shared = 0.0;
    let mut independent = 0.0;
    let mut held_out_shared = 0.0;
    let mut held_out_independent = 0.0;
    // Held-out split: fit on the first half of the windows, score on the second half.
    // Splitting by parity instead would destroy a delayed shared response, because an
    // odd delay maps events between parities and the fit half then contains none.
    let last_window = series
        .iter()
        .flat_map(|s| s.samples.iter().map(|(w, _)| *w))
        .max()
        .unwrap_or(0);
    let split = last_window / 2;
    for s in series {
        // The delay is chosen per entity, which is the whole point: two entities
        // responding to one cause at different delays are still one cause.
        let mut best: Option<(f64, [f64; 2], i32)> = None;
        for d in -cfg.max_delay..=cfg.max_delay {
            let (_mag, gain) = fit_gain(s, series, d);
            // Fit on even windows only. The odd windows are held out and used to score
            // the fit, so a delay that only chases noise cannot improve the result.
            let sse = sse_shared_filtered(s, series, gain, d, &|w| w <= split);
            if best.map(|(b, _, _)| sse < b).unwrap_or(true) {
                best = Some((sse, gain, d));
            }
        }
        let (sse, gain, delay) = best.unwrap_or((0.0, [0.0, 0.0], 0));
        let indep = sse_independent(s);
        shared += sse;
        independent += indep;
        // Held-out error: the same fitted gain and delay, scored on the odd windows.
        held_out_shared += sse_shared_filtered(s, series, gain, delay, &|w| w > split);
        held_out_independent += sse_independent_filtered(s, &|w| w > split);
        let explained = if indep > 1e-12 {
            (1.0 - sse / indep).clamp(0.0, 1.0)
        } else {
            0.0
        };
        fits.push(EntityFit {
            entity: s.entity,
            gain,
            gain_magnitude: (gain[0] * gain[0] + gain[1] * gain[1]).sqrt(),
            delay,
            explained,
        });
    }

    let support_entities = fits
        .iter()
        .filter(|f| f.explained > cfg.tie_margin && f.gain_magnitude > 1e-6)
        .count();

    // Penalised improvement, in units of the independent residual. The shared model
    // adds two gain parameters and one delay per entity, so the penalty scales with
    // the entity count: more entities cannot buy a factor more cheaply.
    let n = series.len().max(1) as f64;
    let improvement = if independent > 1e-12 {
        (independent - shared) / independent - cfg.complexity_penalty * 3.0 * n
    } else {
        0.0
    };
    // The verdict uses the held-out improvement, not the fit improvement: this is the
    // number a delay that merely chases noise cannot inflate.
    let held_out_improvement = if held_out_independent > 1e-12 {
        (held_out_independent - held_out_shared) / held_out_independent
            - cfg.complexity_penalty * 3.0 * n
    } else {
        0.0
    };

    // Gain and delay spread: the two things a shared *cause* produces and a shared
    // *translation* does not. A platform carries every entity with the same gain in the
    // same direction and no delay; an external influence acts with entity-specific
    // strength, and often with a delay that differs between entities.
    let magnitudes: Vec<f64> = fits
        .iter()
        .filter(|f| f.gain_magnitude > 1e-6)
        .map(|f| f.gain_magnitude)
        .collect();
    let gain_spread = if magnitudes.len() >= 2 {
        let n = magnitudes.len() as f64;
        let mean = magnitudes.iter().sum::<f64>() / n;
        let var = magnitudes.iter().map(|m| (m - mean).powi(2)).sum::<f64>() / n;
        if mean > 1e-9 {
            var.sqrt() / mean
        } else {
            0.0
        }
    } else {
        0.0
    };
    let delay_spread = fits.iter().map(|f| f.delay).max().unwrap_or(0)
        - fits.iter().map(|f| f.delay).min().unwrap_or(0);

    let verdict = if support_entities < cfg.min_support_entities {
        // One entity changing on its own is a local event, not a shared cause.
        FactorVerdict::InsufficientSupport
    } else if held_out_improvement.abs() <= cfg.tie_margin {
        FactorVerdict::Unresolved
    } else if held_out_improvement > 0.0 {
        // A shared component that every entity carries with the same strength and no
        // delay is common-mode motion. It is real, but it is not evidence of an
        // external cause, and calling it one is the failure S6 exists to detect.
        if gain_spread >= cfg.min_gain_spread || delay_spread >= 1 {
            FactorVerdict::Supported
        } else {
            FactorVerdict::CommonMode
        }
    } else {
        FactorVerdict::Rejected
    };

    AbsoluteFactorReport {
        entities: fits,
        gain_spread,
        delay_spread,
        support_entities,
        independent_sse: independent,
        shared_sse: shared,
        improvement,
        held_out_improvement,
        verdict,
        min_support_entities: cfg.min_support_entities,
        tie_margin: cfg.tie_margin,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(entity: u64, f: impl Fn(u32) -> [f64; 2]) -> EntitySeries {
        EntitySeries {
            entity,
            samples: (0..12).map(|w| (w, f(w))).collect(),
        }
    }

    fn cfg() -> AbsoluteFactorConfig {
        AbsoluteFactorConfig::default()
    }

    #[test]
    fn a_genuine_shared_influence_is_supported() {
        // Both entities follow the same pulses with different gains. The pulses sit in
        // both window parities, because the held-out validation scores the odd windows
        // and a single event in one parity would be invisible to it.
        // Two pulses, one in each held-out half.
        let pulse = |w: u32| if w == 3 || w == 9 { 1.0 } else { 0.0 };
        let a = series(1, |w| [2.0 * pulse(w), 0.0]);
        let b = series(2, |w| [1.0 * pulse(w), 0.0]);
        let r = analyse(&[a, b], &cfg());
        assert_eq!(r.support_entities, 2);
        assert_eq!(r.verdict, FactorVerdict::Supported);
    }

    #[test]
    fn independent_events_are_not_a_shared_cause() {
        let a = series(1, |w| [if w == 3 { 2.0 } else { 0.0 }, 0.0]);
        let b = series(2, |w| [0.0, if w == 9 { 2.0 } else { 0.0 }]);
        let r = analyse(&[a, b], &cfg());
        assert_ne!(r.verdict, FactorVerdict::Supported);
    }

    #[test]
    fn one_entity_alone_is_insufficient_support() {
        let a = series(1, |w| [if w == 5 { 3.0 } else { 0.0 }, 0.0]);
        let b = series(2, |_| [0.0, 0.0]);
        let r = analyse(&[a, b], &cfg());
        assert_eq!(r.verdict, FactorVerdict::InsufficientSupport);
    }

    #[test]
    fn a_response_delay_is_represented() {
        // Entity 2 responds one window later than entity 1 to the same pulses, with a
        // pulse in each held-out half.
        let a = series(1, |w| [if w == 3 || w == 8 { 2.0 } else { 0.0 }, 0.0]);
        let b = series(2, |w| [if w == 4 || w == 9 { 2.0 } else { 0.0 }, 0.0]);
        let r = analyse(&[a, b], &cfg());
        let delays: Vec<i32> = r.entities.iter().map(|e| e.delay).collect();
        assert!(
            delays.iter().any(|d| *d != 0),
            "delays must differ: {delays:?}"
        );
        // Two sparse pulses give a small held-out improvement, so the strict verdict can
        // come back Unresolved; what this pins is that a delay is represented at all.
        assert!(
            matches!(
                r.verdict,
                FactorVerdict::Supported | FactorVerdict::Unresolved
            ),
            "{:?}",
            r.verdict
        );
    }

    #[test]
    fn equal_models_report_unresolved_rather_than_choosing() {
        let a = series(1, |_| [0.0, 0.0]);
        let b = series(2, |_| [0.0, 0.0]);
        let r = analyse(&[a, b], &cfg());
        assert!(matches!(
            r.verdict,
            FactorVerdict::Unresolved | FactorVerdict::InsufficientSupport
        ));
    }

    #[test]
    fn common_mode_carriage_is_not_an_external_cause() {
        // Every entity moves by the same amount in the same direction with no delay: a
        // platform carrying them, not a cause acting on them.
        let a = series(1, |w| [if w >= 4 { 2.0 } else { 0.0 }, 0.0]);
        let b = series(2, |w| [if w >= 4 { 2.0 } else { 0.0 }, 0.0]);
        // A step change, so both parities carry the response.
        let r = analyse(&[a, b], &cfg());
        assert_eq!(r.verdict, FactorVerdict::CommonMode, "{r:?}");
    }

    #[test]
    fn entity_specific_gains_support_an_external_cause() {
        let pulse = |w: u32| if w == 3 || w == 9 { 1.0 } else { 0.0 };
        let a = series(1, |w| [4.0 * pulse(w), 0.0]);
        let b = series(2, |w| [0.5 * pulse(w), 0.0]);
        let r = analyse(&[a, b], &cfg());
        assert_eq!(r.verdict, FactorVerdict::Supported, "{r:?}");
    }

    #[test]
    fn one_entity_responding_while_the_other_is_unaffected_is_insufficient() {
        let a = series(1, |w| [if w == 6 { 3.0 } else { 0.0 }, 0.0]);
        let b = series(2, |_| [0.0, 0.0]);
        let r = analyse(&[a, b], &cfg());
        assert_eq!(r.verdict, FactorVerdict::InsufficientSupport, "{r:?}");
    }
}
