//! Issue 1 — raw-sensory candidate-unit discovery (Gate 1 + Gate 2 core).
//!
//! The crate is a library plus a thin CLI. Every stage of the perception
//! pipeline is a module with an explicit contract, and every numeric bound it
//! uses is read from a versioned TOML configuration (see `config`). Nothing in
//! the perception path consumes semantic labels, masks, bounding boxes, model
//! outputs or simulator internals: the only learner input is the decoded
//! `FramePacket` stream.
//!
//! Stage order (see README for the gate mapping):
//! input -> working scale -> oversegmentation -> feature points -> optical flow
//! -> ego-motion -> residual flow -> region descriptors -> region tracking
//! -> change energy -> sparse candidate graph -> versioned snapshot.

pub mod config;
pub mod discovery;
pub mod evaluation;
pub mod experiments;
pub mod factors;
pub mod geometry;
pub mod graph;
pub mod hash;
pub mod hierarchy;
pub mod input;
pub mod logging;
pub mod motion;
pub mod pipeline;
pub mod regions;
pub mod relations;
pub mod rng;
pub mod tracking;
pub mod trajectory;
pub mod units;
pub mod vision;

/// Crate version, copied into every run manifest.
pub const CRATE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Snapshot schema identifier. Bumped whenever a field is removed or its
/// meaning changes; additive fields keep the same major tag.
pub const SNAPSHOT_SCHEMA: &str = "issue1.snapshot.v1";
