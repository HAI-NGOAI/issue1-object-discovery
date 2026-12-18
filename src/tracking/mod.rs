//! Temporal association of region proposals.
//!
//! Tracks are hypotheses about which proposal in frame `t` continues which
//! proposal in frame `t-1`. A track is not a physical unit. Split, merge,
//! occlusion and ambiguous reappearance are first-class states, not errors.

pub mod assignment;
pub mod occlusion;
pub mod track_state;

pub use assignment::{solve as solve_assignment, AssignmentResult};
pub use occlusion::OcclusionEvidence;
pub use track_state::{
    IdentityHypothesis, MergeEvent, RegionTrackState, SplitEvent, TrackState, Tracker,
    TrackingFrame, TruncationReport,
};
