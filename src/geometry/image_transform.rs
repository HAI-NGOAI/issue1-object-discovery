//! 2-D image transforms.
//!
//! These describe where image points go between two frames. They are not
//! camera poses: an affine map or a homography summarises image motion under
//! specific geometric conditions, and nothing in this module converts one into
//! an `SE(3)` transform.

use serde::{Deserialize, Serialize};

/// `x' = a*x + b*y + tx`, `y' = c*x + d*y + ty`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Affine2D {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Affine2D {
    pub fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 0.0,
            ty: 0.0,
        }
    }

    pub fn from_rows(m: [[f64; 3]; 2]) -> Self {
        Self {
            a: m[0][0],
            b: m[0][1],
            tx: m[0][2],
            c: m[1][0],
            d: m[1][1],
            ty: m[1][2],
        }
    }

    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.b * y + self.tx,
            self.c * x + self.d * y + self.ty,
        )
    }

    pub fn det(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }

    pub fn is_finite(&self) -> bool {
        [self.a, self.b, self.c, self.d, self.tx, self.ty]
            .iter()
            .all(|v| v.is_finite())
    }

    pub fn is_identity_like(&self, tol: f64) -> bool {
        (self.a - 1.0).abs() < tol
            && self.d.abs() < tol
            && self.c.abs() < tol
            && (self.d - 1.0).abs() < tol
            && self.tx.abs() < tol
            && self.ty.abs() < tol
    }

    pub fn inverse(&self) -> Option<Self> {
        let det = self.det();
        if !det.is_finite() || det.abs() < 1e-12 {
            return None;
        }
        let ia = self.d / det;
        let ib = -self.b / det;
        let ic = -self.c / det;
        let id = self.a / det;
        let itx = -(ia * self.tx + ib * self.ty);
        let ity = -(ic * self.tx + id * self.ty);
        Some(Self {
            a: ia,
            b: ib,
            c: ic,
            d: id,
            tx: itx,
            ty: ity,
        })
    }

    /// Image-plane rotation of the linear part, in degrees. Meaningful as a
    /// rotation only when the linear part is close to a similarity; the
    /// `linear_part_is_rotation` flag says whether it is.
    pub fn rotation_deg(&self) -> f64 {
        self.c.atan2(self.a).to_degrees()
    }

    pub fn linear_part_is_rotation(&self, tol: f64) -> bool {
        (self.a - self.d).abs() < tol && (self.b + self.c).abs() < tol
    }

    /// Isotropic scale implied by the linear part (`sqrt(|det|)`).
    pub fn scale(&self) -> f64 {
        self.det().abs().sqrt()
    }

    /// Shear magnitude of the linear part, relative to the isotropic scale.
    pub fn shear(&self) -> f64 {
        let s = self.scale().max(1e-12);
        let anisotropy = (self.a * self.a + self.c * self.c).sqrt()
            - (self.b * self.b + self.d * self.d).sqrt();
        anisotropy.abs() / s
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Homography2D {
    /// Row-major 3x3, `h[2][2]` normalised to 1 when possible.
    pub h: [[f64; 3]; 3],
}

impl Homography2D {
    pub fn identity() -> Self {
        Self {
            h: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        }
    }

    pub fn from_row_major(v: [f64; 9]) -> Self {
        Self {
            h: [
                [v[0], v[1], v[2]],
                [v[3], v[4], v[5]],
                [v[6], v[7], v[8]],
            ],
        }
    }

    pub fn apply(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let w = self.h[2][0] * x + self.h[2][1] * y + self.h[2][2];
        if !w.is_finite() || w.abs() < 1e-12 {
            return None;
        }
        Some((
            (self.h[0][0] * x + self.h[0][1] * y + self.h[0][2]) / w,
            (self.h[1][0] * x + self.h[1][1] * y + self.h[1][2]) / w,
        ))
    }

    pub fn is_finite(&self) -> bool {
        self.h.iter().flatten().all(|v| v.is_finite())
    }

    pub fn invert(&self) -> Option<Self> {
        let m = &self.h;
        let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
        let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]);
        let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
        let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
        if !det.is_finite() || det.abs() < 1e-12 {
            return None;
        }
        let inv = [
            [
                c00 / det,
                -(m[0][1] * m[2][2] - m[0][2] * m[2][1]) / det,
                (m[0][1] * m[1][2] - m[0][2] * m[1][1]) / det,
            ],
            [
                c01 / det,
                (m[0][0] * m[2][2] - m[0][2] * m[2][0]) / det,
                -(m[0][0] * m[1][2] - m[0][2] * m[1][0]) / det,
            ],
            [
                c02 / det,
                -(m[0][0] * m[2][1] - m[0][1] * m[2][0]) / det,
                (m[0][0] * m[1][1] - m[0][1] * m[1][0]) / det,
            ],
        ];
        Some(Self { h: inv })
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "kind", content = "params", rename_all = "snake_case")]
pub enum ImageMotionModel {
    Affine(Affine2D),
    Homography(Homography2D),
}

impl ImageMotionModel {
    pub fn identity_affine() -> Self {
        ImageMotionModel::Affine(Affine2D::identity())
    }

    pub fn kind_name(&self) -> &'static str {
        match self {
            ImageMotionModel::Affine(_) => "affine",
            ImageMotionModel::Homography(_) => "homography",
        }
    }

    pub fn apply(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        match self {
            ImageMotionModel::Affine(a) => Some(a.apply(x, y)),
            ImageMotionModel::Homography(h) => h.apply(x, y),
        }
    }

    pub fn as_affine(&self) -> Option<Affine2D> {
        match self {
            ImageMotionModel::Affine(a) => Some(*a),
            ImageMotionModel::Homography(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn affine_apply_and_inverse_roundtrip() {
        let a = Affine2D {
            a: 1.0,
            b: -0.2,
            c: 0.2,
            d: 1.0,
            tx: 4.0,
            ty: -3.0,
        };
        let (x, y) = a.apply(10.0, 5.0);
        let inv = a.inverse().unwrap();
        let (rx, ry) = inv.apply(x, y);
        assert!((rx - 10.0).abs() < 1e-9);
        assert!((ry - 5.0).abs() < 1e-9);
    }

    #[test]
    fn singular_affine_has_no_inverse() {
        let a = Affine2D {
            a: 1.0,
            b: 2.0,
            c: 2.0,
            d: 4.0,
            tx: 0.0,
            ty: 0.0,
        };
        assert!(a.inverse().is_none());
    }

    #[test]
    fn rotation_flag_and_angle() {
        let ang = 10f64.to_radians();
        let a = Affine2D {
            a: ang.cos(),
            b: -ang.sin(),
            c: ang.sin(),
            d: ang.cos(),
            tx: 0.0,
            ty: 0.0,
        };
        assert!(a.linear_part_is_rotation(1e-9));
        assert!((a.rotation_deg() - 10.0).abs() < 1e-6);
        assert!((a.scale() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn homography_apply_and_invert() {
        let h = Homography2D::from_row_major([1.1, 0.02, 3.0, -0.03, 0.95, -2.0, 0.0005, 0.0002, 1.0]);
        let (x, y) = h.apply(20.0, 15.0).unwrap();
        let inv = h.invert().unwrap();
        let (rx, ry) = inv.apply(x, y).unwrap();
        assert!((rx - 20.0).abs() < 1e-6, "{rx}");
        assert!((ry - 15.0).abs() < 1e-6, "{ry}");
    }

    #[test]
    fn homography_with_zero_denominator_is_rejected() {
        let h = Homography2D::from_row_major([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0]);
        assert!(h.apply(0.0, 3.0).is_none());
    }
}
