//! Input layer: typed sensory records, a raw frame container decoder, and
//! strict stream validation.
//!
//! The learner only ever sees what this module produces. Nothing here carries
//! semantic labels, masks, boxes or simulator state.

pub mod decoder;
pub mod frame;
pub mod validation;

pub use frame::{
    ActionEvent, ActionKind, ActionSource, CameraCalibration, ColorSpace, DepthFrame,
    EgoMotionObservation, FramePacket, RawImage, SensorQuality, SpatialSupport,
};
