//! Camera model for Benchmark V2.
//!
//! The benchmark renders a 2.5-D world: every body sits on a depth layer, and
//! the camera can pan (a pure rotation, which shifts every depth equally),
//! dolly (a translation, which shifts a layer by `1 / z`) and zoom (which
//! scales the image about the principal point). Scene 6 is the only scene that
//! uses anything but the identity camera, and it needs all three so that the
//! image motion of a body depends on its depth. That is the whole point of the
//! scene: a single global translation cannot explain the frame, and a body that
//! is static in the world still moves in the image.
//!
//! The projection is deliberately simple and invertible:
//!
//! ```text
//! x_img = c + k(t) * (x_world - c) + pan(t) + dolly(t) / z
//! ```
//!
//! with `k(t) = 1 + zoom_per_frame * t`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    /// Pure-rotation pan, pixels per frame, applied equally at every depth.
    pub pan_px_per_frame: [f32; 2],
    /// Translation (dolly), pixels per frame at depth 1, scaled by `1 / z`.
    pub dolly_px_per_frame: [f32; 2],
    /// Fractional zoom per frame; 0 disables zoom.
    pub zoom_per_frame: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            pan_px_per_frame: [0.0, 0.0],
            dolly_px_per_frame: [0.0, 0.0],
            zoom_per_frame: 0.0,
        }
    }
}

impl Camera {
    pub fn is_identity(&self) -> bool {
        self.pan_px_per_frame == [0.0, 0.0]
            && self.dolly_px_per_frame == [0.0, 0.0]
            && self.zoom_per_frame == 0.0
    }

    pub fn state_at(&self, frame: u32) -> CameraState {
        let t = frame as f32;
        CameraState {
            frame,
            pan: [self.pan_px_per_frame[0] * t, self.pan_px_per_frame[1] * t],
            dolly: [
                self.dolly_px_per_frame[0] * t,
                self.dolly_px_per_frame[1] * t,
            ],
            zoom: 1.0 + self.zoom_per_frame * t,
        }
    }

    /// World point at `depth` to image point at `frame`, about `principal`.
    pub fn project(
        &self,
        world: [f32; 2],
        depth: f32,
        principal: [f32; 2],
        frame: u32,
    ) -> [f32; 2] {
        let s = self.state_at(frame);
        let z = depth.max(1e-3);
        [
            principal[0] + s.zoom * (world[0] - principal[0]) + s.pan[0] + s.dolly[0] / z,
            principal[1] + s.zoom * (world[1] - principal[1]) + s.pan[1] + s.dolly[1] / z,
        ]
    }

    /// Image point back to world coordinates at `depth` and `frame`. Used to
    /// sample the background in world space, so a camera move really moves the
    /// background texture instead of leaving it pinned to the image.
    pub fn unproject(
        &self,
        image: [f32; 2],
        depth: f32,
        principal: [f32; 2],
        frame: u32,
    ) -> [f32; 2] {
        let s = self.state_at(frame);
        let z = depth.max(1e-3);
        let k = if s.zoom.abs() < 1e-3 { 1e-3 } else { s.zoom };
        [
            principal[0] + (image[0] - principal[0] - s.pan[0] - s.dolly[0] / z) / k,
            principal[1] + (image[1] - principal[1] - s.pan[1] - s.dolly[1] / z) / k,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CameraState {
    pub frame: u32,
    /// Accumulated pan, pixels.
    pub pan: [f32; 2],
    /// Accumulated dolly, pixels at depth 1.
    pub dolly: [f32; 2],
    /// Accumulated zoom scale about the principal point.
    pub zoom: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_camera_leaves_points_alone() {
        let c = Camera::default();
        assert!(c.is_identity());
        assert_eq!(c.project([12.0, 34.0], 1.0, [80.0, 60.0], 5), [12.0, 34.0]);
    }

    #[test]
    fn pan_is_depth_independent_and_dolly_is_not() {
        let c = Camera {
            pan_px_per_frame: [1.0, 0.0],
            dolly_px_per_frame: [1.0, 0.0],
            zoom_per_frame: 0.0,
        };
        let p = [80.0, 60.0];
        let near = c.project([50.0, 40.0], 1.0, p, 10);
        let far = c.project([50.0, 40.0], 2.0, p, 10);
        // Pan is the same at both depths; the dolly part is 10 and 5 px.
        assert!((near[0] - (50.0 + 10.0 + 10.0)).abs() < 1e-3);
        assert!((far[0] - (50.0 + 10.0 + 5.0)).abs() < 1e-3);
        assert!(near[0] - far[0] > 4.9);
    }

    #[test]
    fn project_and_unproject_invert_each_other() {
        let c = Camera {
            pan_px_per_frame: [0.7, -0.2],
            dolly_px_per_frame: [1.1, 0.3],
            zoom_per_frame: 0.004,
        };
        let p = [80.0, 60.0];
        let world = [37.0, 91.0];
        let img = c.project(world, 1.7, p, 9);
        let back = c.unproject(img, 1.7, p, 9);
        assert!((back[0] - world[0]).abs() < 1e-3);
        assert!((back[1] - world[1]).abs() < 1e-3);
    }
}
