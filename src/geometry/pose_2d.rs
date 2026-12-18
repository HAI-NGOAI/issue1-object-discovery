//! Least-squares fitting of 2-D image motion models.
//!
//! Affine is solved from normal equations (six unknowns, separable into two
//! three-unknown systems). Homography is solved by normalised DLT: Hartley
//! centring and scaling first, then the right singular vector of the design
//! matrix corresponding to the smallest singular value. The condition number of
//! the design matrix is returned so the caller can refuse a numerically
//! meaningless fit instead of accepting it.

use super::image_transform::{Affine2D, Homography2D};
use nalgebra::{DMatrix, Matrix3, Vector3};

pub type PointPair = ([f64; 2], [f64; 2]);

/// Affine fit by least squares over all supplied pairs.
pub fn fit_affine_lsq(pairs: &[PointPair]) -> Option<Affine2D> {
    if pairs.len() < 3 {
        return None;
    }
    let mut ata = Matrix3::<f64>::zeros();
    let mut atx = Vector3::<f64>::zeros();
    let mut aty = Vector3::<f64>::zeros();
    for (src, dst) in pairs {
        let row = Vector3::new(1.0, src[0], src[1]);
        ata += row * row.transpose();
        atx += row * dst[0];
        aty += row * dst[1];
    }
    let lu = ata.lu();
    let sx = lu.solve(&atx)?;
    let sy = lu.solve(&aty)?;
    let model = Affine2D {
        a: sx[1],
        b: sx[2],
        tx: sx[0],
        c: sy[1],
        d: sy[2],
        ty: sy[0],
    };
    if model.is_finite() {
        Some(model)
    } else {
        None
    }
}

fn normalise(points: &[[f64; 2]]) -> ([[f64; 3]; 3], f64) {
    let n = points.len().max(1) as f64;
    let mx = points.iter().map(|p| p[0]).sum::<f64>() / n;
    let my = points.iter().map(|p| p[1]).sum::<f64>() / n;
    let mean_dist = points
        .iter()
        .map(|p| ((p[0] - mx).powi(2) + (p[1] - my).powi(2)).sqrt())
        .sum::<f64>()
        / n;
    let s = if mean_dist > 1e-9 {
        (2.0f64).sqrt() / mean_dist
    } else {
        1.0
    };
    ([[s, 0.0, -s * mx], [0.0, s, -s * my], [0.0, 0.0, 1.0]], s)
}

fn apply3(m: &[[f64; 3]; 3], p: [f64; 2]) -> [f64; 2] {
    [
        m[0][0] * p[0] + m[0][1] * p[1] + m[0][2],
        m[1][0] * p[0] + m[1][1] * p[1] + m[1][2],
    ]
}

fn mul3(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

fn inv3(m: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let mm = Matrix3::new(
        m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2],
    );
    let inv = mm.try_inverse()?;
    Some([
        [inv[(0, 0)], inv[(0, 1)], inv[(0, 2)]],
        [inv[(1, 0)], inv[(1, 1)], inv[(1, 2)]],
        [inv[(2, 0)], inv[(2, 1)], inv[(2, 2)]],
    ])
}

/// Normalised DLT. Returns the homography and the design-matrix condition
/// number (`s_max / s_second_smallest`).
pub fn fit_homography_dlt(pairs: &[PointPair]) -> Option<(Homography2D, f64)> {
    if pairs.len() < 4 {
        return None;
    }
    let src: Vec<[f64; 2]> = pairs.iter().map(|p| p.0).collect();
    let dst: Vec<[f64; 2]> = pairs.iter().map(|p| p.1).collect();
    let (ts, _) = normalise(&src);
    let (td, _) = normalise(&dst);
    let ns: Vec<[f64; 2]> = src.iter().map(|p| apply3(&ts, *p)).collect();
    let nd: Vec<[f64; 2]> = dst.iter().map(|p| apply3(&td, *p)).collect();

    let rows = pairs.len() * 2;
    let mut a = DMatrix::<f64>::zeros(rows, 9);
    for i in 0..pairs.len() {
        let (x, y) = (ns[i][0], ns[i][1]);
        let (u, v) = (nd[i][0], nd[i][1]);
        let r0 = [-x, -y, -1.0, 0.0, 0.0, 0.0, u * x, u * y, u];
        let r1 = [0.0, 0.0, 0.0, -x, -y, -1.0, v * x, v * y, v];
        for (j, val) in r0.iter().enumerate() {
            a[(i * 2, j)] = *val;
        }
        for (j, val) in r1.iter().enumerate() {
            a[(i * 2 + 1, j)] = *val;
        }
    }
    let svd = a.svd(false, true);
    let vt = svd.v_t.as_ref()?;
    if vt.nrows() < 9 {
        return None;
    }
    let mut hn = [0.0f64; 9];
    for j in 0..9 {
        hn[j] = vt[(8, j)];
    }
    let sv = &svd.singular_values;
    let s_max = sv.iter().cloned().fold(0.0f64, f64::max);
    let s_min_nonzero = sv.iter().cloned().fold(f64::INFINITY, f64::min);
    let s_second_smallest = {
        let mut v: Vec<f64> = sv.iter().cloned().collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        if v.len() >= 2 {
            v[1]
        } else {
            f64::NAN
        }
    };
    let _ = s_min_nonzero;
    let condition = if s_second_smallest.is_finite() && s_second_smallest > 1e-15 {
        s_max / s_second_smallest
    } else {
        f64::INFINITY
    };

    let hn3 = [
        [hn[0], hn[1], hn[2]],
        [hn[3], hn[4], hn[5]],
        [hn[6], hn[7], hn[8]],
    ];
    let td_inv = inv3(&td)?;
    let h = mul3(&mul3(&td_inv, &hn3), &ts);
    if !h.iter().flatten().all(|v| v.is_finite()) {
        return None;
    }
    let scale = if h[2][2].abs() > 1e-12 {
        h[2][2]
    } else {
        h.iter()
            .flatten()
            .cloned()
            .fold(0.0f64, |acc: f64, v| acc.max(v.abs()))
    };
    if scale.abs() < 1e-12 {
        return None;
    }
    let normalised = [
        [h[0][0] / scale, h[0][1] / scale, h[0][2] / scale],
        [h[1][0] / scale, h[1][1] / scale, h[1][2] / scale],
        [h[2][0] / scale, h[2][1] / scale, h[2][2] / scale],
    ];
    Some((Homography2D { h: normalised }, condition))
}

/// Euclidean residual of a model on one pair, in pixels.
pub fn residual_affine(model: &Affine2D, src: [f64; 2], dst: [f64; 2]) -> f64 {
    let (px, py) = model.apply(src[0], src[1]);
    ((px - dst[0]).powi(2) + (py - dst[1]).powi(2)).sqrt()
}

pub fn residual_homography(model: &Homography2D, src: [f64; 2], dst: [f64; 2]) -> f64 {
    match model.apply(src[0], src[1]) {
        Some((px, py)) => ((px - dst[0]).powi(2) + (py - dst[1]).powi(2)).sqrt(),
        None => f64::INFINITY,
    }
}

/// Spread of a point set: the smaller side of its principal extent. Used to
/// refuse a homography fitted from nearly collinear points.
pub fn point_spread(points: &[[f64; 2]]) -> f64 {
    if points.len() < 2 {
        return 0.0;
    }
    let n = points.len() as f64;
    let mx = points.iter().map(|p| p[0]).sum::<f64>() / n;
    let my = points.iter().map(|p| p[1]).sum::<f64>() / n;
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for p in points {
        let dx = p[0] - mx;
        let dy = p[1] - my;
        sxx += dx * dx;
        sxy += dx * dy;
        syy += dy * dy;
    }
    sxx /= n;
    sxy /= n;
    syy /= n;
    let tr = sxx + syy;
    let det = sxx * syy - sxy * sxy;
    let disc = (tr * tr / 4.0 - det).max(0.0).sqrt();
    let l_min = tr / 2.0 - disc;
    l_min.max(0.0).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_grid(n: usize) -> Vec<[f64; 2]> {
        let mut v = Vec::new();
        for i in 0..n {
            for j in 0..n {
                v.push([10.0 + i as f64 * 8.0, 12.0 + j as f64 * 7.0]);
            }
        }
        v
    }

    #[test]
    fn affine_recovers_known_transform() {
        let truth = Affine2D {
            a: 1.02,
            b: -0.03,
            c: 0.04,
            d: 0.98,
            tx: 1.5,
            ty: -2.25,
        };
        let pairs: Vec<PointPair> = sample_grid(5)
            .into_iter()
            .map(|p| {
                (p, {
                    let (x, y) = truth.apply(p[0], p[1]);
                    [x, y]
                })
            })
            .collect();
        let fit = fit_affine_lsq(&pairs).expect("fit");
        assert!((fit.a - truth.a).abs() < 1e-9);
        assert!((fit.tx - truth.tx).abs() < 1e-9);
        assert!((fit.d - truth.d).abs() < 1e-9);
    }

    #[test]
    fn affine_needs_three_pairs() {
        assert!(fit_affine_lsq(&[([0.0, 0.0], [0.0, 0.0])]).is_none());
    }

    #[test]
    fn homography_recovers_known_transform() {
        let truth =
            Homography2D::from_row_major([1.05, 0.02, 2.0, -0.01, 0.97, -1.0, 0.0004, 0.0001, 1.0]);
        let pairs: Vec<PointPair> = sample_grid(5)
            .into_iter()
            .map(|p| {
                (p, {
                    let (x, y) = truth.apply(p[0], p[1]).unwrap();
                    [x, y]
                })
            })
            .collect();
        let (fit, cond) = fit_homography_dlt(&pairs).expect("fit");
        assert!(cond.is_finite() && cond > 0.0);
        for (src, dst) in &pairs {
            assert!(residual_homography(&fit, *src, *dst) < 1e-6);
        }
    }

    #[test]
    fn homography_needs_four_pairs() {
        let pairs: Vec<PointPair> = vec![
            ([0.0, 0.0], [0.0, 0.0]),
            ([1.0, 0.0], [1.0, 0.0]),
            ([0.0, 1.0], [0.0, 1.0]),
        ];
        assert!(fit_homography_dlt(&pairs).is_none());
    }

    #[test]
    fn collinear_points_have_near_zero_spread() {
        let pts: Vec<[f64; 2]> = (0..10)
            .map(|i| [i as f64 * 3.0, 2.0 * i as f64 * 3.0])
            .collect();
        assert!(point_spread(&pts) < 1e-6);
        let grid = sample_grid(4);
        assert!(point_spread(&grid) > 5.0);
    }
}
