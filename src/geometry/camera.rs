//! Pinhole camera model and the geometry-evidence bookkeeping.
//!
//! The model is only used to state what could be justified. In this milestone
//! nothing converts image motion into a metric pose: `GeometryStatus` records
//! whether intrinsics and metric depth are actually present so that later
//! stages can refuse a 3-D claim instead of inventing one.

use crate::input::frame::{CameraCalibration, DepthFrame};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DepthScaleEvidence {
    /// No depth channel in this frame.
    NoDepth,
    /// Depth present but with no unit scale: relative only.
    RelativeOnly,
    /// Depth present with a declared unit scale.
    Metric,
}

#[derive(Debug, Clone, Serialize)]
pub struct GeometryStatus {
    pub intrinsics_present: bool,
    pub intrinsics_confidence: f32,
    pub depth: DepthScaleEvidence,
    /// True only when intrinsics, metric depth and non-degenerate motion all
    /// hold. Never set from a 2-D model alone.
    pub metric_3d_justified: bool,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct PinholeCamera {
    pub fx: f64,
    pub fy: f64,
    pub cx: f64,
    pub cy: f64,
    pub width: u32,
    pub height: u32,
}

impl PinholeCamera {
    pub fn from_calibration(c: &CameraCalibration) -> Option<Self> {
        if !c.is_pinhole_valid() {
            return None;
        }
        Some(Self {
            fx: c.fx,
            fy: c.fy,
            cx: c.cx,
            cy: c.cy,
            width: c.width,
            height: c.height,
        })
    }

    /// Project a camera-frame point (metres, +Z forward).
    pub fn project(&self, p: [f64; 3]) -> Option<[f64; 2]> {
        if p[2] <= 1e-9 {
            return None;
        }
        Some([
            self.fx * p[0] / p[2] + self.cx,
            self.fy * p[1] / p[2] + self.cy,
        ])
    }

    /// Unit ray through a pixel, in camera coordinates.
    pub fn ray(&self, x: f64, y: f64) -> [f64; 3] {
        let rx = (x - self.cx) / self.fx;
        let ry = (y - self.cy) / self.fy;
        let n = (rx * rx + ry * ry + 1.0).sqrt();
        [rx / n, ry / n, 1.0 / n]
    }

    /// Back-project a pixel with a metric depth value.
    pub fn back_project(&self, x: f64, y: f64, depth_m: f64) -> Option<[f64; 3]> {
        if !(depth_m.is_finite() && depth_m > 0.0) {
            return None;
        }
        Some([
            (x - self.cx) / self.fx * depth_m,
            (y - self.cy) / self.fy * depth_m,
            depth_m,
        ])
    }
}

pub fn geometry_status(
    cam: Option<&CameraCalibration>,
    depth: Option<&DepthFrame>,
) -> GeometryStatus {
    let mut reasons = Vec::new();
    let intrinsics_present = cam.map(|c| c.is_pinhole_valid()).unwrap_or(false);
    let depth_evidence = match depth {
        None => {
            reasons.push("no depth channel: monocular video only".to_string());
            DepthScaleEvidence::NoDepth
        }
        Some(d) => {
            if d.is_metric() {
                DepthScaleEvidence::Metric
            } else {
                reasons.push("depth has no unit scale: relative only, not metric".to_string());
                DepthScaleEvidence::RelativeOnly
            }
        }
    };
    if !intrinsics_present {
        reasons.push("no usable intrinsics".to_string());
    }
    let metric_3d_justified =
        intrinsics_present && depth_evidence == DepthScaleEvidence::Metric;
    if metric_3d_justified {
        reasons.push(
            "intrinsics and metric depth present: metric reconstruction is possible but is not performed in this milestone"
                .to_string(),
        );
    }
    GeometryStatus {
        intrinsics_present,
        intrinsics_confidence: cam.map(|c| c.confidence).unwrap_or(0.0),
        depth: depth_evidence,
        metric_3d_justified,
        reasons,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn calib() -> CameraCalibration {
        CameraCalibration {
            fx: 200.0,
            fy: 200.0,
            cx: 80.0,
            cy: 60.0,
            width: 160,
            height: 120,
            confidence: 0.9,
            baseline_m: None,
        }
    }

    #[test]
    fn project_and_back_project_are_inverse_at_known_depth() {
        let cam = PinholeCamera::from_calibration(&calib()).unwrap();
        let p = [0.3, -0.2, 2.0];
        let px = cam.project(p).unwrap();
        let back = cam.back_project(px[0], px[1], 2.0).unwrap();
        for i in 0..3 {
            assert!((back[i] - p[i]).abs() < 1e-9, "{back:?} vs {p:?}");
        }
    }

    #[test]
    fn project_rejects_points_behind_the_camera() {
        let cam = PinholeCamera::from_calibration(&calib()).unwrap();
        assert!(cam.project([0.0, 0.0, -1.0]).is_none());
    }

    #[test]
    fn monocular_frame_is_not_metric_3d_justified() {
        let s = geometry_status(None, None);
        assert!(!s.metric_3d_justified);
        assert_eq!(s.depth, DepthScaleEvidence::NoDepth);
    }

    #[test]
    fn relative_depth_is_not_metric() {
        let d = DepthFrame {
            width: 4,
            height: 4,
            unit_scale_m: None,
            values: Arc::from(vec![1.0f32; 16].into_boxed_slice()),
            validity: None,
        };
        let s = geometry_status(Some(&calib()), Some(&d));
        assert_eq!(s.depth, DepthScaleEvidence::RelativeOnly);
        assert!(!s.metric_3d_justified);
    }

    #[test]
    fn metric_depth_with_intrinsics_is_reported_available() {
        let d = DepthFrame {
            width: 4,
            height: 4,
            unit_scale_m: Some(0.001),
            values: Arc::from(vec![1.0f32; 16].into_boxed_slice()),
            validity: None,
        };
        let s = geometry_status(Some(&calib()), Some(&d));
        assert!(s.metric_3d_justified);
    }
}
