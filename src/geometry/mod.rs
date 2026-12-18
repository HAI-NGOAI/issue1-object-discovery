//! Geometry: image transforms, 2-D model fitting, camera model, and an explicit
//! guard against promoting an image-plane model to a 3-D rigid transform.

pub mod camera;
pub mod image_transform;
pub mod pose_2d;
pub mod pose_3d;

pub use image_transform::{Affine2D, Homography2D, ImageMotionModel};
pub use pose_3d::{NotAvailableReason, Se3Status};
pub mod tolerance;
