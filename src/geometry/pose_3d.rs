//! `SE(3)` guard.
//!
//! A 2-D affine map or homography is not a rigid-body pose. This module exists
//! so that the refusal is an explicit, testable API rather than a comment: the
//! only constructors return `Se3Status::NotAvailable` with a stated reason, and
//! a caller cannot obtain a pose object from image-plane evidence at all.
//!
//! Metric `SE(3)` recovery needs calibrated intrinsics, metric depth or a known
//! baseline, and non-degenerate correspondences. It is not implemented in this
//! milestone, so even the well-equipped path reports
//! `NotImplementedInThisMilestone` instead of a number.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotAvailableReason {
    /// Only an image-plane model (affine/homography) was estimated.
    ImagePlaneModelOnly,
    /// No calibrated depth or baseline, so translation scale is unobservable.
    NoCalibratedDepth,
    /// Correspondences were degenerate (collinear, too few, or ill-conditioned).
    DegenerateCorrespondences,
    /// The capability itself is out of scope for this milestone.
    NotImplementedInThisMilestone,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Se3Status {
    Available {
        /// 4x4 row-major matrix, camera-to-camera. Never produced here.
        matrix: [[f64; 4]; 4],
        note: String,
    },
    NotAvailable {
        reason: NotAvailableReason,
        detail: String,
    },
}

impl Se3Status {
    pub fn is_available(&self) -> bool {
        matches!(self, Se3Status::Available { .. })
    }
}

/// Called by the ego-motion stage. Always refuses: the input is an image-plane
/// model, which cannot determine a rigid-body pose.
pub fn se3_from_image_motion(model_kind: &str) -> Se3Status {
    Se3Status::NotAvailable {
        reason: NotAvailableReason::ImagePlaneModelOnly,
        detail: format!(
            "an image-plane {model_kind} model summarises pixel motion; it is not a rigid-body pose and is not promoted to SE(3)"
        ),
    }
}

/// The calibrated path. Present so the boundary is explicit and testable.
pub fn se3_from_calibrated_depth(
    intrinsics_present: bool,
    metric_depth: bool,
    non_degenerate: bool,
) -> Se3Status {
    if !intrinsics_present || !metric_depth {
        return Se3Status::NotAvailable {
            reason: NotAvailableReason::NoCalibratedDepth,
            detail: "metric SE(3) needs intrinsics plus metric depth or a known baseline"
                .to_string(),
        };
    }
    if !non_degenerate {
        return Se3Status::NotAvailable {
            reason: NotAvailableReason::DegenerateCorrespondences,
            detail: "correspondences are degenerate for a 3-D fit".to_string(),
        };
    }
    Se3Status::NotAvailable {
        reason: NotAvailableReason::NotImplementedInThisMilestone,
        detail: "metric depth is present but 3-D pose estimation is out of scope for Gate 1"
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_plane_models_are_never_promoted() {
        for kind in ["affine", "homography"] {
            let s = se3_from_image_motion(kind);
            assert!(!s.is_available());
            match s {
                Se3Status::NotAvailable { reason, .. } => {
                    assert_eq!(reason, NotAvailableReason::ImagePlaneModelOnly)
                }
                _ => panic!("must not be available"),
            }
        }
    }

    #[test]
    fn calibrated_path_still_reports_out_of_scope() {
        let s = se3_from_calibrated_depth(true, true, true);
        match s {
            Se3Status::NotAvailable { reason, .. } => {
                assert_eq!(reason, NotAvailableReason::NotImplementedInThisMilestone)
            }
            _ => panic!("must not be available"),
        }
        let s = se3_from_calibrated_depth(true, false, true);
        match s {
            Se3Status::NotAvailable { reason, .. } => {
                assert_eq!(reason, NotAvailableReason::NoCalibratedDepth)
            }
            _ => panic!("must not be available"),
        }
    }
}
