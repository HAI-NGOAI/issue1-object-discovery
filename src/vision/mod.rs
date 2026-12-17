//! Classical vision primitives, implemented in pure Rust.
//!
//! No pretrained weights, no external CV library, no inference service. These
//! are deterministic pixel operations: colour conversion, resampling, gradients,
//! over-segmentation, corner detection and pyramidal Lucas-Kanade flow.

pub mod feature_points;
pub mod image_ops;
pub mod optical_flow;
pub mod oversegmentation;

pub use image_ops::{GrayImage, RgbImageU8, WorkingFrame, WorkingScaleLoss};
