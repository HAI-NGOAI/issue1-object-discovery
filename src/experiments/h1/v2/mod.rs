//! v2 representation reset, prototype stage: particles and rigid clusters.
//!
//! Protocol amendment v2.1 (Crets): Stage B supplies particles from local flow plus the calibrated
//! uncertainty, with `t_hat = None` because the scenes carry no perspective signal (Issue 13).
//! Stage C is a hierarchical particles-to-clusters generative model: each cluster has a rigid
//! transform (translation plus rotation rate) and a spatial Gaussian.
//!
//! This module is the prototype that decides whether the representation fixes the absorption
//! problem before the full blocked-Gibbs inference is built. It fits rigid clusters by hard
//! assignment EM, applies the registered rotation significance test, and reports the fitted spatial
//! extent so Defense 1 can be measured rather than assumed.
//!
//! Isolation: nothing here is reachable from `pipeline::runner` or from any production command.

pub mod calib;
pub mod units;

use super::types::{FlowField, H1Config};

#[derive(Debug, Clone, Copy)]
pub struct Particle {
    pub x: f64,
    pub y: f64,
    pub v: [f64; 2],
    /// Calibrated flow sigma at this point, in pixels.
    pub sigma: f64,
}

/// Stage B: particles from the dense flow field and its propagated uncertainty.
///
/// Every `step`-th pixel with non-zero confidence becomes a particle. No new parameter: `step`
/// is the same grid the experiment already samples flow on, and `sigma` is the estimator's own
/// per-point uncertainty.
pub fn particles_from_flow(flow: &FlowField, cfg: &H1Config, step: usize) -> Vec<Particle> {
    particles_from_flow_with(flow, cfg, step, false)
}

/// As `particles_from_flow`, with the registered DK/DL sigma correction optionally applied. The
/// correction depends only on the estimated field's own gradient, so nothing from truth enters.
pub fn particles_from_flow_with(
    flow: &FlowField,
    cfg: &H1Config,
    step: usize,
    correct_sigma: bool,
) -> Vec<Particle> {
    let grad = if correct_sigma {
        calib::gradient_magnitude(flow)
    } else {
        Vec::new()
    };
    let mut out = Vec::new();
    let step = step.max(1);
    let mut y = step / 2;
    while y < cfg.height {
        let mut x = step / 2;
        while x < cfg.width {
            let conf = flow.confidence_at(x, y);
            if conf > 0.0 {
                let [u, v] = flow.at(x, y);
                if u.is_finite() && v.is_finite() {
                    out.push(Particle {
                        x: x as f64 + 0.5,
                        y: y as f64 + 0.5,
                        v: [u as f64, v as f64],
                        sigma: {
                            let base =
                                flow.sigma.get(y * cfg.width + x).copied().unwrap_or(1.0) as f64;
                            if correct_sigma {
                                base * calib::sigma_multiplier(grad[y * cfg.width + x] as f64)
                            } else {
                                base
                            }
                        },
                    });
                }
            }
            x += step;
        }
        y += step;
    }
    out
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RigidCluster {
    /// Rotation rate, radians per frame.
    pub theta_dot: f64,
    pub t: [f64; 2],
    pub mu: [f64; 2],
    /// Isotropic spatial sigma of the cluster's Gaussian, pixels.
    pub s: f64,
    pub weight: f64,
    pub members: usize,
    /// theta_dot^2 / var(theta_dot), the registered rotation statistic.
    pub rotation_statistic: f64,
    /// Whether rotation survives the registered chi-square test.
    pub rotation_accepted: bool,
}

fn solve3(a: &mut [[f64; 3]; 3], b: &mut [f64; 3]) -> Option<[f64; 3]> {
    // Gaussian elimination with partial pivoting.
    for col in 0..3 {
        let mut piv = col;
        for r in col + 1..3 {
            if a[r][col].abs() > a[piv][col].abs() {
                piv = r;
            }
        }
        if a[piv][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        for r in col + 1..3 {
            let f = a[r][col] / a[col][col];
            for c in col..3 {
                a[r][c] -= f * a[col][c];
            }
            b[r] -= f * b[col];
        }
    }
    let mut x = [0.0f64; 3];
    for r in (0..3).rev() {
        let mut sum = b[r];
        for c in r + 1..3 {
            sum -= a[r][c] * x[c];
        }
        x[r] = sum / a[r][r];
    }
    Some(x)
}

/// Least-squares rigid fit `v = t + theta_dot * J (p - mu)` over the given particles.
///
/// `J(p) = (-p_y, p_x)`, so the model is linear in `(t_x, t_y, theta_dot)` for a fixed `mu`. The
/// spatial Gaussian's `s` is the RMS radial distance of the members from `mu`.
pub fn fit_rigid(
    particles: &[Particle],
    idx: &[usize],
    allow_rotation: bool,
    chi2: f64,
) -> Option<RigidCluster> {
    if idx.len() < 4 {
        return None;
    }
    let n = idx.len() as f64;
    let mut mu = [0.0f64; 2];
    for &i in idx {
        mu[0] += particles[i].x;
        mu[1] += particles[i].y;
    }
    mu[0] /= n;
    mu[1] /= n;

    // Normal equations for (t_x, t_y, theta) from v = t + theta * J(p - mu).
    let mut ata = [[0.0f64; 3]; 3];
    let mut atb = [0.0f64; 3];
    for &i in idx {
        let p = &particles[i];
        let w = 1.0 / (p.sigma * p.sigma).max(1e-6);
        let rx = p.x - mu[0];
        let ry = p.y - mu[1];
        // u row: [1, 0, -ry]; v row: [0, 1, rx]
        let rows: [([f64; 3], f64); 2] = [([1.0, 0.0, -ry], p.v[0]), ([0.0, 1.0, rx], p.v[1])];
        for (row, val) in rows {
            for a in 0..3 {
                for b in 0..3 {
                    ata[a][b] += w * row[a] * row[b];
                }
                atb[a] += w * row[a] * val;
            }
        }
    }
    if !allow_rotation {
        // Drop the rotation column: solve translation only.
        let mut ata2 = ata;
        for r in 0..3 {
            ata2[r][2] = 0.0;
            ata2[2][r] = 0.0;
        }
        ata2[2][2] = 1.0;
        atb[2] = 0.0;
        let sol = solve3(&mut ata2, &mut atb)?;
        let mut s0 = 0.0f64;
        for &i in idx {
            let rx = particles[i].x - mu[0];
            let ry = particles[i].y - mu[1];
            s0 += rx * rx + ry * ry;
        }
        return Some(RigidCluster {
            theta_dot: 0.0,
            t: [sol[0], sol[1]],
            mu,
            s: (s0 / n).sqrt(),
            weight: 1.0,
            members: idx.len(),
            rotation_statistic: 0.0,
            rotation_accepted: false,
        });
    }
    let sol = solve3(&mut ata, &mut atb)?;
    let theta_dot = sol[2];

    // Residual variance and the standard error of theta_dot, from the same normal equations.
    let mut ss = 0.0f64;
    let mut dof = 0.0f64;
    for &i in idx {
        let p = &particles[i];
        let w = 1.0 / (p.sigma * p.sigma).max(1e-6);
        let rx = p.x - mu[0];
        let ry = p.y - mu[1];
        let pu = sol[0] - theta_dot * ry;
        let pv = sol[1] + theta_dot * rx;
        // Weighted residual sum of squares, matching the weighted normal equations above. With the
        // unweighted sum the covariance mixed two weightings and the statistic depended on the
        // absolute sigma scale; with the weighted one a global sigma multiplier cancels exactly.
        ss += w * ((p.v[0] - pu).powi(2) + (p.v[1] - pv).powi(2));
        dof += 2.0;
    }
    dof = (dof - 3.0).max(1.0);
    let var_resid = ss / dof;
    // var(theta) = var_resid * [(A^T A)^-1]_{22}
    let mut a_inv = ata;
    let mut b_unit = [0.0f64, 0.0, 1.0];
    let inv_col = solve3(&mut a_inv, &mut b_unit)?;
    let var_theta = (var_resid * inv_col[2]).max(1e-12);
    let stat = theta_dot * theta_dot / var_theta;

    let mut s = 0.0f64;
    for &i in idx {
        let rx = particles[i].x - mu[0];
        let ry = particles[i].y - mu[1];
        s += rx * rx + ry * ry;
    }
    s = (s / n).sqrt();

    Some(RigidCluster {
        theta_dot,
        t: [sol[0], sol[1]],
        mu,
        s,
        weight: 1.0,
        members: idx.len(),
        rotation_statistic: stat,
        rotation_accepted: stat > chi2,
    })
}

fn predict(c: &RigidCluster, p: &Particle) -> [f64; 2] {
    let rx = p.x - c.mu[0];
    let ry = p.y - c.mu[1];
    [c.t[0] - c.theta_dot * ry, c.t[1] + c.theta_dot * rx]
}

/// ln Gamma by the Lanczos approximation (g = 7, 9 coefficients). Used only for the Student-t
/// normalising constant, which is what makes the profile likelihood over the tail parameter
/// comparable across its values.
pub fn ln_gamma(x: f64) -> f64 {
    const G: [f64; 9] = [
        0.999_999_999_999_809_93,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_13,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        return std::f64::consts::PI.ln()
            - (std::f64::consts::PI * x).sin().abs().ln()
            - ln_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let mut a = G[0];
    let t = x + 7.5;
    for (i, g) in G.iter().enumerate().skip(1) {
        a += g / (x + i as f64);
    }
    0.5 * (2.0 * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

/// Normalising constant of a 2D Student-t with `nu` degrees of freedom, per dimension.
pub fn student_t_const(nu: f64) -> f64 {
    2.0 * (ln_gamma(0.5 * (nu + 1.0)) - ln_gamma(0.5 * nu) - 0.5 * (nu * std::f64::consts::PI).ln())
}

/// Log density of the motion residual under a 2D Student-t with `nu` degrees of freedom and a
/// per-dimension scale `sigma`. `nu = f64::INFINITY` is not used; a large finite value is the
/// Gaussian limit, so every comparison goes through the same normalised expression.
pub fn student_t_logpdf(r: [f64; 2], sigma: f64, nu: f64) -> f64 {
    let s = sigma.max(1e-6);
    let mut out = student_t_const(nu) - 2.0 * s.ln();
    for d in 0..2 {
        let z = r[d] * r[d] / (nu * s * s);
        out -= 0.5 * (nu + 1.0) * (1.0 + z).ln();
    }
    out
}

fn log_post(p: &Particle, c: &RigidCluster, s_floor: f64, nu: f64) -> f64 {
    let pred = predict(c, p);
    let motion = -student_t_logpdf([p.v[0] - pred[0], p.v[1] - pred[1]], p.sigma, nu);
    let s = c.s.max(s_floor);
    let spatial =
        ((p.x - c.mu[0]).powi(2) + (p.y - c.mu[1]).powi(2)) / (2.0 * s * s) + (s / s_floor).ln();
    c.weight.max(1e-9).ln() - motion - spatial
}

/// Hard-assignment EM over rigid clusters, with the rotation test applied to each cluster.
/// Deterministic initialisation by farthest-point seeding.
///
/// `mode` selects the space the seeds spread over: `"velocity"` spreads over flow velocity only,
/// `"spatial"` spreads over position only. Both are deterministic and parameter-free apart from
/// the choice of space. The choice matters and is reported rather than hidden: a velocity spread
/// can never separate two bodies that share a velocity, and a spatial spread can never separate
/// two layers that overlap in space.
pub fn init_assign(particles: &[Particle], k: usize, mode: &str) -> Vec<usize> {
    let n = particles.len();
    let mut assign = vec![0usize; n];
    if n == 0 || k == 0 {
        return assign;
    }
    let feat = |p: &Particle| -> [f64; 2] {
        if mode == "spatial" {
            [p.x, p.y]
        } else {
            [p.v[0], p.v[1]]
        }
    };
    let mut mean = [0.0f64; 2];
    for p in particles {
        let f = feat(p);
        mean[0] += f[0];
        mean[1] += f[1];
    }
    mean[0] /= n as f64;
    mean[1] /= n as f64;
    let d2 = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
    // Seed 0: the particle farthest from the mean, which is deterministic.
    let mut centres: Vec<[f64; 2]> = Vec::with_capacity(k);
    let mut best = (0usize, -1.0f64);
    for (i, p) in particles.iter().enumerate() {
        let d = d2(feat(p), mean);
        if d > best.1 {
            best = (i, d);
        }
    }
    centres.push(feat(&particles[best.0]));
    while centres.len() < k {
        let mut pick = (0usize, -1.0f64);
        for (i, p) in particles.iter().enumerate() {
            let f = feat(p);
            let mut nearest = f64::INFINITY;
            for c in &centres {
                nearest = nearest.min(d2(f, *c));
            }
            if nearest > pick.1 {
                pick = (i, nearest);
            }
        }
        if pick.1 <= 0.0 {
            centres.push(mean);
        } else {
            centres.push(feat(&particles[pick.0]));
        }
    }
    for (i, p) in particles.iter().enumerate() {
        let f = feat(p);
        let mut bi = 0usize;
        let mut bd = f64::INFINITY;
        for (c, cc) in centres.iter().enumerate() {
            let d = d2(f, *cc);
            if d < bd {
                bd = d;
                bi = c;
            }
        }
        assign[i] = bi;
    }
    assign
}

pub fn fit_clusters(
    particles: &[Particle],
    k: usize,
    iterations: usize,
    allow_rotation: bool,
    chi2: f64,
    s_floor: f64,
    init_mode: &str,
    nu: f64,
) -> Fit {
    let n = particles.len();
    if n == 0 || k == 0 {
        return Fit {
            clusters: Vec::new(),
            loglik: f64::NEG_INFINITY,
            assign: Vec::new(),
        };
    }
    let mut assign = init_assign(particles, k, init_mode);
    let mut clusters: Vec<RigidCluster> = Vec::new();
    for _ in 0..iterations {
        clusters.clear();
        for c in 0..k {
            let idx: Vec<usize> = (0..n).filter(|i| assign[*i] == c).collect();
            match fit_rigid(particles, &idx, allow_rotation, chi2) {
                Some(mut cl) => {
                    cl.weight = idx.len() as f64 / n as f64;
                    clusters.push(cl);
                }
                None => clusters.push(RigidCluster {
                    theta_dot: 0.0,
                    t: [0.0, 0.0],
                    mu: [0.0, 0.0],
                    s: s_floor,
                    weight: 1e-9,
                    members: 0,
                    rotation_statistic: 0.0,
                    rotation_accepted: false,
                }),
            }
        }
        let mut changed = 0usize;
        for i in 0..n {
            let mut best = (assign[i], f64::NEG_INFINITY);
            for (c, cl) in clusters.iter().enumerate() {
                let lp = log_post(&particles[i], cl, s_floor, nu);
                if lp > best.1 {
                    best = (c, lp);
                }
            }
            if best.0 != assign[i] {
                assign[i] = best.0;
                changed += 1;
            }
        }
        if changed == 0 {
            break;
        }
    }
    // Final fit and log-likelihood.
    clusters.clear();
    for c in 0..k {
        let idx: Vec<usize> = (0..n).filter(|i| assign[*i] == c).collect();
        match fit_rigid(particles, &idx, allow_rotation, chi2) {
            Some(mut cl) => {
                cl.weight = idx.len() as f64 / n as f64;
                clusters.push(cl);
            }
            None => clusters.push(RigidCluster {
                theta_dot: 0.0,
                t: [0.0, 0.0],
                mu: [0.0, 0.0],
                s: s_floor,
                weight: 1e-9,
                members: 0,
                rotation_statistic: 0.0,
                rotation_accepted: false,
            }),
        }
    }
    let mut ll = 0.0;
    for i in 0..n {
        let mut best = f64::NEG_INFINITY;
        for cl in &clusters {
            let lp = log_post(&particles[i], cl, s_floor, nu);
            if lp > best {
                best = lp;
            }
        }
        ll += best;
    }
    Fit {
        clusters,
        loglik: ll,
        assign,
    }
}

/// BIC over the cluster count. Parameters per cluster: 3 motion + 2 spatial centre + 1 spatial
/// sigma + 1 weight = 7.
pub fn bic(loglik: f64, k: usize, n: usize) -> f64 {
    -2.0 * loglik + (7.0 * k as f64) * (n as f64).ln()
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ClusterReport {
    pub k: usize,
    pub loglik: f64,
    pub bic: f64,
    pub clusters: Vec<RigidCluster>,
}

/// A completed hard-assignment EM fit.
#[derive(Debug, Clone)]
pub struct Fit {
    pub clusters: Vec<RigidCluster>,
    pub loglik: f64,
    /// Cluster label per particle.
    pub assign: Vec<usize>,
}

/// Cluster composition against evaluator-only ground truth. Never fed back into inference.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Composition {
    /// For each cluster, the member count per ground-truth object id (0 = background).
    pub per_cluster: Vec<Vec<(u16, usize)>>,
    /// For each ground-truth object, the fraction of its particles in each cluster.
    pub per_object: Vec<(u16, Vec<f64>)>,
}

pub fn composition(
    particles: &[Particle],
    object_id: &[u16],
    width: usize,
    fit: &Fit,
    k: usize,
) -> Composition {
    let mut per_cluster: Vec<Vec<(u16, usize)>> = vec![Vec::new(); k];
    let mut obj_counts: std::collections::BTreeMap<u16, Vec<f64>> =
        std::collections::BTreeMap::new();
    for (i, p) in particles.iter().enumerate() {
        let px = p.x as usize;
        let py = p.y as usize;
        if px >= width || py * width + px >= object_id.len() {
            continue;
        }
        let obj = object_id[py * width + px];
        let c = fit.assign[i];
        if c >= k {
            continue;
        }
        match per_cluster[c].iter_mut().find(|(o, _)| *o == obj) {
            Some(e) => e.1 += 1,
            None => per_cluster[c].push((obj, 1)),
        }
        let row = obj_counts.entry(obj).or_insert_with(|| vec![0.0; k]);
        row[c] += 1.0;
    }
    for (_, row) in obj_counts.iter_mut() {
        let tot: f64 = row.iter().sum();
        if tot > 0.0 {
            for v in row.iter_mut() {
                *v /= tot;
            }
        }
    }
    for v in per_cluster.iter_mut() {
        v.sort_by_key(|(o, _)| *o);
    }
    Composition {
        per_cluster,
        per_object: obj_counts.into_iter().collect(),
    }
}

pub fn sweep(
    particles: &[Particle],
    max_k: usize,
    iterations: usize,
    allow_rotation: bool,
    chi2: f64,
    s_floor: f64,
    init_mode: &str,
    nu: f64,
) -> Vec<ClusterReport> {
    let n = particles.len();
    (1..=max_k)
        .map(|k| {
            let fit = fit_clusters(
                particles,
                k,
                iterations,
                allow_rotation,
                chi2,
                s_floor,
                init_mode,
                nu,
            );
            ClusterReport {
                k,
                loglik: fit.loglik,
                bic: bic(fit.loglik, k, n),
                clusters: fit.clusters,
            }
        })
        .collect()
}

/// Grid for the tail parameter. `1e6` is the Gaussian limit, carried as a finite value so the same
/// normalised expression scores every point.
pub const NU_GRID: [f64; 15] = [
    1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 15.0, 20.0, 30.0, 50.0, 100.0, 1e6,
];

#[derive(Debug, Clone, serde::Serialize)]
pub struct NuPoint {
    pub nu: f64,
    pub loglik: f64,
    pub bic: f64,
}

/// Profile likelihood over the tail parameter at a fixed cluster count. The tail is estimated, not
/// chosen: the grid is the search domain and the maximiser is the estimate.
pub fn profile_nu(
    particles: &[Particle],
    k: usize,
    iterations: usize,
    allow_rotation: bool,
    chi2: f64,
    s_floor: f64,
    init_mode: &str,
) -> Vec<NuPoint> {
    let n = particles.len();
    NU_GRID
        .iter()
        .map(|&nu| {
            let fit = fit_clusters(
                particles,
                k,
                iterations,
                allow_rotation,
                chi2,
                s_floor,
                init_mode,
                nu,
            );
            NuPoint {
                nu,
                loglik: fit.loglik,
                bic: bic(fit.loglik, k, n),
            }
        })
        .collect()
}

/// Diameter of a cluster's members, taken as twice the largest member distance from `mu`. This is
/// the quantity the derived size floor is applied to.
pub fn cluster_diameter(fit: &Fit, particles: &[Particle]) -> Vec<f64> {
    let mut out = Vec::with_capacity(fit.clusters.len());
    for (ci, c) in fit.clusters.iter().enumerate() {
        let mut max_r = 0.0f64;
        for (i, p) in particles.iter().enumerate() {
            if fit.assign[i] == ci {
                let r = ((p.x - c.mu[0]).powi(2) + (p.y - c.mu[1]).powi(2)).sqrt();
                if r > max_r {
                    max_r = r;
                }
            }
        }
        out.push(2.0 * max_r);
    }
    out
}

/// Merge clusters whose diameter is below `min_diameter` into the nearest remaining cluster, then
/// refit. Returns the pruned fit and the indices that were merged away.
pub fn merge_below(
    fit: Fit,
    particles: &[Particle],
    min_diameter: f64,
    allow_rotation: bool,
    chi2: f64,
    s_floor: f64,
    nu: f64,
) -> (Fit, Vec<usize>) {
    let k = fit.clusters.len();
    if k <= 1 {
        return (fit, Vec::new());
    }
    let diam = cluster_diameter(&fit, particles);
    let mut keep: Vec<usize> = (0..k).filter(|c| diam[*c] >= min_diameter).collect();
    if keep.is_empty() {
        // Everything is below the floor: keep the largest single cluster.
        let biggest = (0..k)
            .max_by(|a, b| fit.clusters[*a].members.cmp(&fit.clusters[*b].members))
            .unwrap_or(0);
        keep = vec![biggest];
    }
    let mut merged: Vec<usize> = (0..k).filter(|c| !keep.contains(c)).collect();
    if merged.is_empty() {
        return (fit, merged);
    }
    // Reassign each particle in a merged cluster to the nearest kept cluster centre, and renumber
    // the kept labels to 0..keep.len()-1 so the pruned fit's labels index its own cluster vector.
    let mut remap: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for (new, &old) in keep.iter().enumerate() {
        remap.insert(old, new);
    }
    let mut assign = fit.assign.clone();
    for i in 0..particles.len() {
        let c = fit.assign[i];
        if keep.contains(&c) {
            assign[i] = remap[&c];
            continue;
        }
        let p = &particles[i];
        let mut best = keep[0];
        let mut bd = f64::INFINITY;
        for &kc in &keep {
            let m = fit.clusters[kc].mu;
            let d = (p.x - m[0]).powi(2) + (p.y - m[1]).powi(2);
            if d < bd {
                bd = d;
                best = kc;
            }
        }
        assign[i] = remap[&best];
    }
    // Refit on the kept labels.
    let mut clusters = Vec::new();
    for &kc in &keep {
        let new_label = remap[&kc];
        let idx: Vec<usize> = (0..particles.len())
            .filter(|i| assign[*i] == new_label)
            .collect();
        match fit_rigid(particles, &idx, allow_rotation, chi2) {
            Some(mut cl) => {
                cl.weight = idx.len() as f64 / particles.len() as f64;
                clusters.push(cl);
            }
            None => clusters.push(RigidCluster {
                theta_dot: 0.0,
                t: [0.0, 0.0],
                mu: [0.0, 0.0],
                s: s_floor,
                weight: 1e-9,
                members: 0,
                rotation_statistic: 0.0,
                rotation_accepted: false,
            }),
        }
    }
    let mut ll = 0.0;
    for i in 0..particles.len() {
        let mut best = f64::NEG_INFINITY;
        for cl in &clusters {
            let lp = log_post(&particles[i], cl, s_floor, nu);
            if lp > best {
                best = lp;
            }
        }
        ll += best;
    }
    merged.sort_unstable();
    (
        Fit {
            clusters,
            loglik: ll,
            assign,
        },
        merged,
    )
}

/// Whether a pixel has a 4-neighbour with a different ground-truth object id (or is at the image
/// border). Evaluator-only diagnostic, used by the registered fallback that excludes boundary
/// particles from the rotation test.
pub fn is_boundary(object_id: &[u16], width: usize, height: usize, x: usize, y: usize) -> bool {
    if x >= width || y >= height {
        return true;
    }
    let here = object_id[y * width + x];
    for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
        let nx = x as i64 + dx;
        let ny = y as i64 + dy;
        if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
            return true;
        }
        if object_id[ny as usize * width + nx as usize] != here {
            return true;
        }
    }
    false
}

/// Fraction of each cluster's members that sit on a silhouette, i.e. that have a 4-neighbour with a
/// different ground-truth object id. Evaluator-only diagnostic: it explains where a cluster's
/// members come from, and is never an input to inference.
pub fn boundary_fraction(
    particles: &[Particle],
    object_id: &[u16],
    width: usize,
    height: usize,
    fit: &Fit,
    k: usize,
) -> Vec<f64> {
    let mut on = vec![0usize; k];
    let mut tot = vec![0usize; k];
    for (i, p) in particles.iter().enumerate() {
        let (px, py) = (p.x as usize, p.y as usize);
        if px >= width || py >= height {
            continue;
        }
        let c = fit.assign[i];
        if c >= k {
            continue;
        }
        let here = object_id[py * width + px];
        let mut edge = false;
        for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
            let nx = px as i64 + dx;
            let ny = py as i64 + dy;
            if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                edge = true;
                continue;
            }
            if object_id[ny as usize * width + nx as usize] != here {
                edge = true;
            }
        }
        tot[c] += 1;
        if edge {
            on[c] += 1;
        }
    }
    (0..k)
        .map(|c| {
            if tot[c] == 0 {
                0.0
            } else {
                on[c] as f64 / tot[c] as f64
            }
        })
        .collect()
}

/// Registered amendment DQ: effective-sample-size correction to the rotation statistic.
#[derive(Debug, Clone, serde::Serialize)]
pub struct RotationDiag {
    /// Spatial correlation length of the cluster's own motion residuals, pixels.
    pub xi: f64,
    /// Effective sample size, n / (pi * xi^2 / step^2), clamped to [1, n].
    pub n_eff: f64,
    /// Registered statistic T, unchanged.
    pub t: f64,
    /// Corrected statistic T * n_eff / n.
    pub t_eff: f64,
}

/// Measure the correlation length of a cluster's motion residuals and the corrected rotation
/// statistic. The residuals are the cluster's own, available at inference, so no truth enters.
pub fn rotation_diagnostics(
    particles: &[Particle],
    idx: &[usize],
    c: &RigidCluster,
    step: f64,
) -> RotationDiag {
    let mut pos: Vec<[f64; 2]> = Vec::with_capacity(idx.len());
    let mut res: Vec<[f64; 2]> = Vec::with_capacity(idx.len());
    for &i in idx {
        let p = &particles[i];
        let pred = predict(c, p);
        pos.push([p.x, p.y]);
        res.push([p.v[0] - pred[0], p.v[1] - pred[1]]);
    }
    let n = idx.len();
    if n < 16 {
        return RotationDiag {
            xi: 0.0,
            n_eff: n as f64,
            t: c.rotation_statistic,
            t_eff: c.rotation_statistic,
        };
    }
    let max_d = 40.0f64;
    let bin = 2.0f64;
    let nb = (max_d / bin) as usize;
    let mut num = vec![0.0f64; nb];
    let mut cnt = vec![0usize; nb];
    let mut total = 0.0f64;
    for r in &res {
        total += r[0] * r[0] + r[1] * r[1];
    }
    let total = total.max(1e-18);
    for i in 0..n {
        for j in i + 1..n {
            let dx = pos[i][0] - pos[j][0];
            let dy = pos[i][1] - pos[j][1];
            let d2 = dx * dx + dy * dy;
            if d2 >= max_d * max_d {
                continue;
            }
            let b = (d2.sqrt() / bin) as usize;
            if b >= nb {
                continue;
            }
            num[b] += res[i][0] * res[j][0] + res[i][1] * res[j][1];
            cnt[b] += 1;
        }
    }
    let var = total / n as f64;
    let mut xi = max_d;
    for b in 0..nb {
        if cnt[b] == 0 {
            continue;
        }
        let cd = (num[b] / cnt[b] as f64) / var;
        if cd < 1.0 / std::f64::consts::E {
            xi = (b as f64 + 0.5) * bin;
            break;
        }
    }
    let area = std::f64::consts::PI * xi * xi / (step * step);
    let n_eff = (n as f64 / area).clamp(1.0, n as f64);
    RotationDiag {
        xi,
        n_eff,
        t: c.rotation_statistic,
        t_eff: c.rotation_statistic * n_eff / n as f64,
    }
}
