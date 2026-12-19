//! Stage D: from motion clusters to physical units.
//!
//! Stage C returns motion clusters. A motion cluster is a motion pattern; a physical unit is a
//! claim about the scene, and the two are not the same thing. This module holds the measurements
//! that decide how a unit-level merge rule may be written, and then the rule itself.
//!
//! DU (registered before any merge rule existed): for every cluster pair, report the
//! motion-difference chi-square under three denominators, with the noise scale taken from
//! measurement rather than assumed. The point of DU is that the denominator is a design decision,
//! not a threshold: it decides what "the same motion" means, and the registered thresholds (5.991
//! at 95%, 9.21 at 99%, 2 dof) only decide how much evidence is enough once the design is fixed.

use super::super::types::Frame;
use super::{Fit, Particle, RigidCluster};

/// Registered 2-dof chi-square levels used throughout the H1 protocol.
pub const CHI2_95: f64 = 5.991;
pub const CHI2_99: f64 = 9.21;

/// The velocity a cluster's rigid model assigns at a point: `v = t + theta_dot * J(p - mu)` with
/// `J(p) = (-p_y, p_x)`.
pub fn model_velocity(c: &RigidCluster, p: [f64; 2]) -> [f64; 2] {
    let dx = p[0] - c.mu[0];
    let dy = p[1] - c.mu[1];
    [c.t[0] - c.theta_dot * dy, c.t[1] + c.theta_dot * dx]
}

fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        0.5 * (values[n / 2 - 1] + values[n / 2])
    }
}

/// Per-cluster measurements the pair statistic needs, all from the cluster's own members.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ClusterStat {
    pub index: usize,
    pub n: usize,
    pub centroid: [f64; 2],
    pub t: [f64; 2],
    pub theta_dot: f64,
    /// Median of the reported per-point sigma over the members, pixels.
    pub sigma_median: f64,
    pub sigma_mean: f64,
    /// RMS length of the member residuals about the cluster's own fitted rigid model, pixels.
    pub residual_rms: f64,
    /// Per-axis variance of those residuals averaged over x and y, pixels^2.
    pub residual_var_iso: f64,
    pub min_x: f64,
    pub max_x: f64,
    pub min_y: f64,
    pub max_y: f64,
}

/// One cluster pair under the three candidate denominators.
#[derive(Debug, Clone, serde::Serialize)]
pub struct PairStat {
    pub i: usize,
    pub j: usize,
    /// Distance between the two fitted translations, px/frame.
    pub dv_translation: f64,
    /// Distance between the two models evaluated at the midpoint of the two centroids, px/frame.
    pub dv_at_midpoint: f64,
    /// Smallest distance between a particle of `i` and a particle of `j`, pixels.
    pub min_particle_distance: f64,
    /// Contact under the registered 2 px dilation.
    pub contact: bool,
    /// D1: per-point noise with each cluster's own median sigma,
    /// `dv^2 / (sigma_i^2 + sigma_j^2)`.
    pub t_per_point: f64,
    /// D1 with the whole field's median sigma for both clusters, `dv^2 / (2 * sigma_global^2)`.
    /// Reported because the two give opposite answers, and the choice between them is the design.
    pub t_per_point_global: f64,
    pub sigma_global: f64,
    /// D2: difference of cluster means, reported sigma, `dv^2 / (sigma_i^2/n_i + sigma_j^2/n_j)`.
    pub t_mean_reported: f64,
    /// D3: difference of cluster means, measured residual noise,
    /// `dv^2 / (s_i^2/n_i + s_j^2/n_j)`.
    pub t_mean_measured: f64,
    pub decision_per_point: &'static str,
    pub decision_per_point_global: &'static str,
    pub decision_mean_reported: &'static str,
    pub decision_mean_measured: &'static str,
}

fn decision(t: f64) -> &'static str {
    if !t.is_finite() {
        "undefined"
    } else if t < CHI2_95 {
        "merge"
    } else if t < CHI2_99 {
        "ambiguous"
    } else {
        "separate"
    }
}

/// Measure one cluster from its own members. No truth enters.
pub fn cluster_stat(particles: &[Particle], idx: &[usize], c: &RigidCluster) -> ClusterStat {
    let n = idx.len();
    let mut sigmas = Vec::with_capacity(n);
    let mut cx = 0.0;
    let mut cy = 0.0;
    let mut sx = 0.0;
    let mut sy = 0.0;
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &i in idx {
        let p = &particles[i];
        sigmas.push(p.sigma);
        cx += p.x;
        cy += p.y;
        let pred = model_velocity(c, [p.x, p.y]);
        let rx = p.v[0] - pred[0];
        let ry = p.v[1] - pred[1];
        sx += rx * rx;
        sy += ry * ry;
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    let nf = n.max(1) as f64;
    let var_x = sx / nf;
    let var_y = sy / nf;
    let residual_var_iso = 0.5 * (var_x + var_y);
    let sigma_median = median(&mut sigmas.clone());
    let sigma_mean = if sigmas.is_empty() {
        f64::NAN
    } else {
        sigmas.iter().sum::<f64>() / sigmas.len() as f64
    };
    ClusterStat {
        index: 0,
        n,
        centroid: [cx / nf, cy / nf],
        t: c.t,
        theta_dot: c.theta_dot,
        sigma_median,
        sigma_mean,
        residual_rms: residual_var_iso.max(0.0).sqrt(),
        residual_var_iso,
        min_x,
        max_x,
        min_y,
        max_y,
    }
}

/// Measure one pair under all three denominators.
pub fn pair_stat(
    particles: &[Particle],
    idx_i: &[usize],
    idx_j: &[usize],
    si: &ClusterStat,
    sj: &ClusterStat,
    ci: &RigidCluster,
    cj: &RigidCluster,
    sigma_global: f64,
) -> PairStat {
    let mid = [
        0.5 * (si.centroid[0] + sj.centroid[0]),
        0.5 * (si.centroid[1] + sj.centroid[1]),
    ];
    let vi = model_velocity(ci, mid);
    let vj = model_velocity(cj, mid);
    let dx = vi[0] - vj[0];
    let dy = vi[1] - vj[1];
    let dv2 = dx * dx + dy * dy;
    let dt = si.t[0] - sj.t[0];
    let dt2 = si.t[1] - sj.t[1];
    let dv_translation = (dt * dt + dt2 * dt2).sqrt();

    // Contact: smallest particle-to-particle distance, against the registered 2 px dilation.
    let mut min_d2 = f64::INFINITY;
    for &a in idx_i {
        let pa = &particles[a];
        for &b in idx_j {
            let pb = &particles[b];
            let ddx = pa.x - pb.x;
            let ddy = pa.y - pb.y;
            let d2 = ddx * ddx + ddy * ddy;
            if d2 < min_d2 {
                min_d2 = d2;
            }
        }
    }
    let min_particle_distance = min_d2.sqrt();

    let ni = si.n.max(1) as f64;
    let nj = sj.n.max(1) as f64;
    let d1 = si.sigma_median * si.sigma_median + sj.sigma_median * sj.sigma_median;
    let d2 = si.sigma_median * si.sigma_median / ni + sj.sigma_median * sj.sigma_median / nj;
    let d3 = si.residual_var_iso / ni + sj.residual_var_iso / nj;
    let t_per_point = if d1 > 0.0 { dv2 / d1 } else { f64::NAN };
    let t_per_point_global = if sigma_global > 0.0 {
        dv2 / (2.0 * sigma_global * sigma_global)
    } else {
        f64::NAN
    };
    let t_mean_reported = if d2 > 0.0 { dv2 / d2 } else { f64::NAN };
    let t_mean_measured = if d3 > 0.0 { dv2 / d3 } else { f64::NAN };

    PairStat {
        i: si.index,
        j: sj.index,
        dv_translation,
        dv_at_midpoint: dv2.sqrt(),
        min_particle_distance,
        contact: min_particle_distance <= 2.0,
        t_per_point,
        t_per_point_global,
        sigma_global,
        t_mean_reported,
        t_mean_measured,
        decision_per_point: decision(t_per_point),
        decision_per_point_global: decision(t_per_point_global),
        decision_mean_reported: decision(t_mean_reported),
        decision_mean_measured: decision(t_mean_measured),
    }
}

/// The full DU table: every cluster measured, every pair scored.
pub fn pair_report(
    particles: &[Particle],
    fit: &Fit,
    k: usize,
) -> (Vec<ClusterStat>, Vec<PairStat>) {
    let mut stats = Vec::with_capacity(k);
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); k];
    for (i, &a) in fit.assign.iter().enumerate() {
        if a < k {
            members[a].push(i);
        }
    }
    for c in 0..k {
        let mut st = cluster_stat(particles, &members[c], &fit.clusters[c]);
        st.index = c;
        stats.push(st);
    }
    let mut pairs = Vec::new();
    let mut all_sigmas: Vec<f64> = particles.iter().map(|p| p.sigma).collect();
    let sigma_global = median(&mut all_sigmas);
    for i in 0..k {
        for j in (i + 1)..k {
            if members[i].is_empty() || members[j].is_empty() {
                continue;
            }
            pairs.push(pair_stat(
                particles,
                &members[i],
                &members[j],
                &stats[i],
                &stats[j],
                &fit.clusters[i],
                &fit.clusters[j],
                sigma_global,
            ));
        }
    }
    (stats, pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cluster(t: [f64; 2], theta: f64, mu: [f64; 2]) -> RigidCluster {
        RigidCluster {
            theta_dot: theta,
            t,
            mu,
            s: 1.0,
            weight: 1.0,
            members: 0,
            rotation_statistic: 0.0,
            rotation_accepted: false,
        }
    }

    fn particle(x: f64, y: f64, v: [f64; 2], sigma: f64) -> Particle {
        Particle { x, y, v, sigma }
    }

    #[test]
    fn model_velocity_is_translation_plus_rotation() {
        let c = cluster([2.0, -1.0], 0.5, [10.0, 10.0]);
        let v = model_velocity(&c, [12.0, 10.0]);
        // J(p - mu) = (-(y - mu_y), x - mu_x) = (0, 2), so v = (2, -1) + 0.5 * (0, 2).
        assert!((v[0] - 2.0).abs() < 1e-12);
        assert!((v[1] - 0.0).abs() < 1e-12);
    }

    #[test]
    fn identical_motion_gives_zero_statistic_and_merge() {
        let c = cluster([3.0, 0.0], 0.0, [10.0, 10.0]);
        let ps = vec![
            particle(9.0, 10.0, [3.0, 0.0], 0.4),
            particle(11.0, 10.0, [3.0, 0.0], 0.4),
            particle(10.0, 9.0, [3.0, 0.0], 0.4),
            particle(10.0, 11.0, [3.0, 0.0], 0.4),
        ];
        let idx: Vec<usize> = (0..4).collect();
        let st = cluster_stat(&ps, &idx, &c);
        assert!(st.residual_rms < 1e-12);
        assert!((st.sigma_median - 0.4).abs() < 1e-12);
        let p = pair_stat(&ps, &idx, &idx, &st, &st, &c, &c, 0.4);
        assert_eq!(p.decision_per_point, "merge");
        assert_eq!(p.decision_per_point_global, "merge");
    }

    #[test]
    fn four_pixel_separation_against_four_tenths_sigma_is_separate() {
        let ca = cluster([4.0, 0.0], 0.0, [10.0, 10.0]);
        let cb = cluster([0.0, 0.0], 0.0, [30.0, 10.0]);
        let pa = vec![
            particle(9.0, 10.0, [4.0, 0.0], 0.4),
            particle(11.0, 10.0, [4.0, 0.0], 0.4),
        ];
        let pb = vec![
            particle(29.0, 10.0, [0.0, 0.0], 0.4),
            particle(31.0, 10.0, [0.0, 0.0], 0.4),
        ];
        let ia: Vec<usize> = (0..2).collect();
        let ib: Vec<usize> = (2..4).collect();
        let sa = cluster_stat(&pa, &ia, &ca);
        let sb = cluster_stat(&pb, &(0..2).collect::<Vec<usize>>(), &cb);
        let mut all = pa.clone();
        all.extend(pb.iter().cloned());
        let p = pair_stat(&all, &ia, &ib, &sa, &sb, &ca, &cb, 0.4);
        // dv = 4 px, per-point sigma 0.4 each: 16 / (0.16 + 0.16) = 50.
        assert!((p.dv_at_midpoint - 4.0).abs() < 1e-12);
        assert!((p.t_per_point - 50.0).abs() < 1e-9);
        assert_eq!(p.decision_per_point, "separate");
        // Means with n = 2 each are far more significant, not less: 16 / (0.08 + 0.08) = 100.
        assert!((p.t_mean_reported - 100.0).abs() < 1e-9);
        // The clusters are 18 px apart, so they are not in contact.
        assert!(!p.contact);
    }

    #[test]
    fn ambiguity_band_is_between_the_two_registered_levels() {
        assert_eq!(decision(5.99), "merge");
        assert_eq!(decision(6.0), "ambiguous");
        assert_eq!(decision(9.20), "ambiguous");
        assert_eq!(decision(9.22), "separate");
        assert_eq!(decision(f64::NAN), "undefined");
    }
}

/// Image-edge evidence on the boundary shared by two clusters.
///
/// The motion statistic asks whether two clusters move alike. This asks whether the scene shows a
/// surface boundary between them at all: the mean grey-level gradient magnitude at the midpoints of
/// touching particle pairs, against the median gradient over the whole frame. A silhouette has a
/// strong edge; a line inside one surface does not.
#[derive(Debug, Clone, serde::Serialize)]
pub struct EdgeStat {
    /// Number of touching particle pairs the mean is taken over.
    pub boundary_pairs: usize,
    /// Mean gradient magnitude at the boundary midpoints, grey levels per pixel.
    pub grad_mean: f64,
    /// Median and quartiles of the same boundary samples, grey levels per pixel.
    pub grad_median: f64,
    pub grad_q1: f64,
    pub grad_q3: f64,
    /// Median gradient magnitude over the whole frame, grey levels per pixel.
    pub grad_frame_median: f64,
    /// `grad_mean / grad_frame_median`.
    pub edge_ratio: f64,
    /// Fraction of boundary samples strictly above the frame's Otsu tau (the strong class).
    pub frac_above_tau: f64,
    /// The tau the fraction was taken against.
    pub tau: f64,
}

fn grey_at(frame: &Frame, x: usize, y: usize) -> f64 {
    let i = (y * frame.width + x) * 3;
    if i + 2 >= frame.rgb.len() {
        return 0.0;
    }
    0.299 * frame.rgb[i] as f64 + 0.587 * frame.rgb[i + 1] as f64 + 0.114 * frame.rgb[i + 2] as f64
}

fn grad_mag_at(frame: &Frame, x: usize, y: usize) -> f64 {
    if x == 0 || y == 0 || x + 1 >= frame.width || y + 1 >= frame.height {
        return 0.0;
    }
    let gx = (grey_at(frame, x + 1, y - 1)
        + 2.0 * grey_at(frame, x + 1, y)
        + grey_at(frame, x + 1, y + 1))
        - (grey_at(frame, x - 1, y - 1)
            + 2.0 * grey_at(frame, x - 1, y)
            + grey_at(frame, x - 1, y + 1));
    let gy = (grey_at(frame, x - 1, y + 1)
        + 2.0 * grey_at(frame, x, y + 1)
        + grey_at(frame, x + 1, y + 1))
        - (grey_at(frame, x - 1, y - 1)
            + 2.0 * grey_at(frame, x, y - 1)
            + grey_at(frame, x + 1, y - 1));
    (gx * gx + gy * gy).sqrt() / 8.0
}

/// Median gradient magnitude over the frame, the reference a boundary is judged against.
pub fn frame_grad_median(frame: &Frame) -> f64 {
    let mut g = Vec::with_capacity(frame.width * frame.height);
    for y in 1..frame.height.saturating_sub(1) {
        for x in 1..frame.width.saturating_sub(1) {
            g.push(grad_mag_at(frame, x, y));
        }
    }
    if g.is_empty() {
        return f64::NAN;
    }
    g.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    g[g.len() / 2]
}

/// Edge evidence between two clusters, measured on the frame the flow was estimated from.
pub fn pair_edge(
    frame: &Frame,
    particles: &[Particle],
    idx_i: &[usize],
    idx_j: &[usize],
    radius: f64,
    grad_frame_median: f64,
    tau: f64,
) -> EdgeStat {
    let mut sum = 0.0;
    let mut count = 0usize;
    let mut samples: Vec<f64> = Vec::new();
    let r2 = radius * radius;
    for &a in idx_i {
        let pa = &particles[a];
        for &b in idx_j {
            let pb = &particles[b];
            let dx = pa.x - pb.x;
            let dy = pa.y - pb.y;
            if dx * dx + dy * dy > r2 {
                continue;
            }
            let mx = (0.5 * (pa.x + pb.x)).round() as usize;
            let my = (0.5 * (pa.y + pb.y)).round() as usize;
            if mx >= frame.width || my >= frame.height {
                continue;
            }
            sum += grad_mag_at(frame, mx, my);
            samples.push(grad_mag_at(frame, mx, my));
            count += 1;
        }
    }
    let grad_mean = if count > 0 {
        sum / count as f64
    } else {
        f64::NAN
    };
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let q = |p: f64| -> f64 {
        if samples.is_empty() {
            return f64::NAN;
        }
        let idx = ((samples.len() as f64 - 1.0) * p).round() as usize;
        samples[idx.min(samples.len() - 1)]
    };
    EdgeStat {
        boundary_pairs: count,
        grad_mean,
        grad_median: q(0.5),
        grad_q1: q(0.25),
        grad_q3: q(0.75),
        grad_frame_median,
        edge_ratio: if grad_frame_median > 0.0 {
            grad_mean / grad_frame_median
        } else {
            f64::NAN
        },
        frac_above_tau: if samples.is_empty() {
            f64::NAN
        } else {
            samples.iter().filter(|m| **m > tau).count() as f64 / samples.len() as f64
        },
        tau,
    }
}

/// Otsu's two-class split of a frame's Sobel-magnitude histogram, in grey levels per pixel.
#[derive(Debug, Clone, serde::Serialize)]
pub struct OtsuStat {
    /// Threshold between the two classes.
    pub tau: f64,
    /// Fraction of pixels below and above the threshold.
    pub mass_low: f64,
    pub mass_high: f64,
    /// Mean magnitude of each class.
    pub mean_low: f64,
    pub mean_high: f64,
    /// Between-class variance at the split, the quantity Otsu maximises.
    pub between_variance: f64,
}

/// Otsu two-class threshold on the frame's Sobel magnitude. No free parameter: the image picks
/// its own split. Which pair of modes that split separates is reported, not assumed.
pub fn otsu_threshold(frame: &Frame) -> OtsuStat {
    let mut mags = Vec::with_capacity(frame.width * frame.height);
    let mut max = 0.0f64;
    for y in 1..frame.height.saturating_sub(1) {
        for x in 1..frame.width.saturating_sub(1) {
            let m = grad_mag_at(frame, x, y);
            if m > max {
                max = m;
            }
            mags.push(m);
        }
    }
    if mags.is_empty() || max <= 0.0 {
        return OtsuStat {
            tau: f64::NAN,
            mass_low: f64::NAN,
            mass_high: f64::NAN,
            mean_low: f64::NAN,
            mean_high: f64::NAN,
            between_variance: f64::NAN,
        };
    }
    const BINS: usize = 256;
    let mut hist = vec![0.0f64; BINS];
    for m in &mags {
        let b = ((m / max) * (BINS as f64 - 1.0)).round() as usize;
        hist[b.min(BINS - 1)] += 1.0;
    }
    let total: f64 = hist.iter().sum();
    let mut sum_all = 0.0;
    for (i, h) in hist.iter().enumerate() {
        sum_all += (i as f64) * h;
    }
    let mut w_low = 0.0;
    let mut sum_low = 0.0;
    let mut best = (0.0f64, 0usize);
    for (i, h) in hist.iter().enumerate() {
        w_low += h;
        sum_low += (i as f64) * h;
        let w_high = total - w_low;
        if w_low <= 0.0 || w_high <= 0.0 {
            continue;
        }
        let m_low = sum_low / w_low;
        let m_high = (sum_all - sum_low) / w_high;
        let between = w_low * w_high * (m_low - m_high) * (m_low - m_high);
        if between > best.0 {
            best = (between, i);
        }
    }
    let (between_variance, split) = best;
    let bin_w = max / (BINS as f64 - 1.0);
    let mut w_low = 0.0;
    let mut sum_low = 0.0;
    for (i, h) in hist.iter().enumerate() {
        if i <= split {
            w_low += h;
            sum_low += (i as f64) * h;
        }
    }
    let w_high = total - w_low;
    OtsuStat {
        tau: (split as f64 + 0.5) * bin_w,
        mass_low: w_low / total,
        mass_high: w_high / total,
        mean_low: if w_low > 0.0 {
            sum_low / w_low * bin_w
        } else {
            f64::NAN
        },
        mean_high: if w_high > 0.0 {
            (sum_all - sum_low) / w_high * bin_w
        } else {
            f64::NAN
        },
        between_variance: between_variance / (total * total),
    }
}
