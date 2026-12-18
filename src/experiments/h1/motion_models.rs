//! Motion model families (spec 4.5).
//!
//! Family A: affine image motion, six parameters.
//! Family B: affine plus a small smooth spatial basis with a ridge penalty, for deforming
//! surfaces. The flexible model is only selected when held-out prediction improves.

use super::types::{ModelFamily, Observation};

#[derive(Debug, Clone)]
pub struct Model {
    pub family: ModelFamily,
    pub affine: [f64; 6],
    /// Total responsibility mass assigned to this mode in the last E-step, used as its mixture
    /// weight. Without a mixture weight, M identical components gain ln M per group for free.
    pub support: f64,
    /// Residual variance this mode cannot explain, estimated from its own weighted
    /// residuals rather than fixed in advance. Honest per-mode noise is what stops a
    /// body's flow noise from paying for extra modes.
    pub covariance: f64,
    /// Flexible coefficients, two per basis function (u and v).
    pub flexible: Vec<f64>,
}

impl Model {
    pub fn affine_default() -> Self {
        Self {
            family: ModelFamily::Affine,
            affine: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            covariance: 0.0,
            support: 0.0,
            flexible: Vec::new(),
        }
    }

    fn basis(x: f64, y: f64, k: usize, w: f64, h: f64) -> f64 {
        let nx = (x / w) * 2.0 - 1.0;
        let ny = (y / h) * 2.0 - 1.0;
        match k {
            0 => nx * nx,
            1 => ny * ny,
            _ => nx * ny,
        }
    }

    pub fn predict(&self, o: &Observation, w: f64, h: f64) -> [f64; 2] {
        let a = &self.affine;
        let mut u = a[0] * o.x + a[1] * o.y + a[2];
        let mut v = a[3] * o.x + a[4] * o.y + a[5];
        for k in 0..(self.flexible.len() / 2) {
            let b = Self::basis(o.x, o.y, k, w, h);
            u += self.flexible[2 * k] * b;
            v += self.flexible[2 * k + 1] * b;
        }
        [u, v]
    }

    pub fn residual(&self, o: &Observation, w: f64, h: f64) -> [f64; 2] {
        let p = self.predict(o, w, h);
        [o.flow[0] - p[0], o.flow[1] - p[1]]
    }

    /// Weighted regularised least squares for the given responsibilities.
    pub fn fit(
        &mut self,
        obs: &[Observation],
        weights: &[f64],
        w: f64,
        h: f64,
        lambda_deform: f64,
    ) {
        let nb = self.flexible.len() / 2;
        let dim = 3 + nb;
        let mut ata = vec![vec![0.0; dim]; dim];
        let mut atu = vec![0.0; dim];
        let mut atv = vec![0.0; dim];
        for (o, wt) in obs.iter().zip(weights) {
            if !wt.is_finite() || *wt <= 0.0 || !o.visible {
                continue;
            }
            let mut phi = vec![1.0, o.x, o.y];
            for k in 0..nb {
                phi.push(Self::basis(o.x, o.y, k, w, h));
            }
            let s = *wt / (o.variance + 1e-6);
            for i in 0..dim {
                atu[i] += s * phi[i] * o.flow[0];
                atv[i] += s * phi[i] * o.flow[1];
                for j in 0..dim {
                    ata[i][j] += s * phi[i] * phi[j];
                }
            }
        }
        // Ridge on the flexible block only.
        for k in 3..dim {
            ata[k][k] += lambda_deform;
        }
        // Tiny ridge on the affine block keeps the system solvable when observations are
        // degenerate; it is not a model prior, only a numerical floor.
        for k in 0..3 {
            ata[k][k] += 1e-9;
        }
        let solve = |ata: &Vec<Vec<f64>>, b: &Vec<f64>| -> Vec<f64> {
            let n = b.len();
            let mut m = ata.clone();
            let mut rhs = b.clone();
            for col in 0..n {
                let mut piv = col;
                for r in col + 1..n {
                    if m[r][col].abs() > m[piv][col].abs() {
                        piv = r;
                    }
                }
                if m[piv][col].abs() < 1e-12 {
                    return vec![0.0; n];
                }
                m.swap(col, piv);
                rhs.swap(col, piv);
                let d = m[col][col];
                for r in col + 1..n {
                    let f = m[r][col] / d;
                    if f == 0.0 {
                        continue;
                    }
                    for c in col..n {
                        m[r][c] -= f * m[col][c];
                    }
                    rhs[r] -= f * rhs[col];
                }
            }
            let mut x = vec![0.0; n];
            for r in (0..n).rev() {
                let mut s = rhs[r];
                for c in r + 1..n {
                    s -= m[r][c] * x[c];
                }
                x[r] = s / m[r][r];
            }
            x
        };
        let su = solve(&ata, &atu);
        let sv = solve(&ata, &atv);
        // phi order is [1, x, y, basis...]; affine coefficients are (a00,a01,a02) for u.
        self.affine = [su[1], su[2], su[0], sv[1], sv[2], sv[0]];
        self.flexible = (0..nb).flat_map(|k| [su[3 + k], sv[3 + k]]).collect();
    }

    pub fn parameter_count(&self) -> usize {
        6 + self.flexible.len()
    }

    /// Update the mode's residual covariance from its own weighted residuals, with a floor
    /// that scales with the observation noise floor rather than being an absolute constant.
    pub fn update_covariance(
        &mut self,
        obs: &[Observation],
        weights: &[f64],
        w: f64,
        h: f64,
        floor: f64,
    ) {
        let mut num = 0.0;
        let mut den = 0.0;
        for (o, wt) in obs.iter().zip(weights) {
            if !wt.is_finite() || *wt <= 0.0 || !o.visible {
                continue;
            }
            let r = self.residual(o, w, h);
            num += wt * (r[0] * r[0] + r[1] * r[1]) / 2.0;
            den += wt;
        }
        let est = if den > 0.0 { num / den } else { floor };
        self.covariance = est.max(floor);
    }
}
