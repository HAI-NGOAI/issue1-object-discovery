//! One distance-and-tolerance convention for the whole crate.
//!
//! Every threshold in this project is expressed in pixels, but the values being
//! compared are sometimes Euclidean distances and sometimes squared distances. Mixing
//! the two silently changes a gate: comparing a squared distance against a linear
//! tolerance turns `t` into `sqrt(t)`. That defect was present in the cohort gate and
//! moved the S1 numbers. This module is the only place where the comparison is made,
//! so the convention cannot drift again.
//!
//! Convention: tolerances are linear, in pixels. `within` takes a Euclidean distance;
//! `within_sq` takes a squared distance and squares the tolerance. There is no third
//! form.

/// Squared Euclidean distance between two 2-d points.
#[inline]
pub fn sq_dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    dx * dx + dy * dy
}

/// Euclidean distance between two 2-d points.
#[inline]
pub fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    sq_dist(a, b).sqrt()
}

/// Is the Euclidean distance `d` within the linear tolerance `tolerance_px`?
/// A negative or non-finite tolerance admits nothing.
#[inline]
pub fn within(d: f32, tolerance_px: f32) -> bool {
    d.is_finite() && tolerance_px.is_finite() && tolerance_px >= 0.0 && d <= tolerance_px
}

/// Is the squared distance `d_sq` within the linear tolerance `tolerance_px`?
#[inline]
pub fn within_sq(d_sq: f32, tolerance_px: f32) -> bool {
    d_sq.is_finite()
        && tolerance_px.is_finite()
        && tolerance_px >= 0.0
        && d_sq <= tolerance_px * tolerance_px
}

/// Are two points within the linear tolerance?
#[inline]
pub fn points_within(a: [f32; 2], b: [f32; 2], tolerance_px: f32) -> bool {
    within_sq(sq_dist(a, b), tolerance_px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_at_and_outside_the_tolerance() {
        let t = 0.35f32;
        assert!(within(0.2, t));
        assert!(
            within(0.35, t),
            "a point exactly at the tolerance is inside"
        );
        assert!(!within(0.351, t));
        assert!(within_sq(0.35 * 0.35, t));
        assert!(!within_sq(0.36 * 0.36, t));
    }

    #[test]
    fn squared_and_linear_forms_agree() {
        // The defect this module exists to prevent: a squared distance compared
        // against a linear tolerance would admit sqrt(t) instead of t.
        for d in [0.0f32, 0.1, 0.35, 0.5, 0.59, 0.6, 1.0] {
            assert_eq!(
                within(d, 0.35),
                within_sq(d * d, 0.35),
                "forms disagree at d = {d}"
            );
        }
        assert!(
            !within_sq(0.35, 0.35),
            "0.35 px squared is 0.59 px, outside"
        );
    }

    #[test]
    fn zero_tolerance_admits_only_coincident_points() {
        assert!(within(0.0, 0.0));
        assert!(!within(1e-6, 0.0));
        assert!(points_within([1.0, 2.0], [1.0, 2.0], 0.0));
        assert!(!points_within([1.0, 2.0], [1.0, 2.000001], 0.0));
    }

    #[test]
    fn tiny_and_large_tolerances() {
        assert!(within(1e-9, 1e-9));
        assert!(!within(1e-8, 1e-9));
        assert!(within(1e6, 1e6));
        assert!(!within(1e6 + 1.0, 1e6));
    }

    #[test]
    fn degenerate_inputs_admit_nothing() {
        assert!(!within(f32::NAN, 1.0));
        assert!(!within(0.0, f32::NAN));
        assert!(!within(0.0, -1.0));
        assert!(!within_sq(f32::INFINITY, 1.0));
    }
}
