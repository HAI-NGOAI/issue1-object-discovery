//! Motion: ego-motion model selection, the retained residual flow field, and
//! change energy against a documented predictor.

pub mod change_energy;
pub mod ego_motion;
pub mod residual_flow;

pub use change_energy::{ChangeEnergyRecord, ChangeTracker, FeatureVector, PredictorKind};
pub use ego_motion::{estimate_flow_model, EgoMotionEstimate, ModelFit};
pub use residual_flow::{PointResidual, RegionResidual, ResidualFlowField, ResidualStats};
