//! Synthetic benchmark environment and evaluator-side diagnostics.
//!
//! The renderer emits raw RGB frames plus a separate ground-truth store. The
//! learner path (`pipeline::runner`) only ever receives the frames. Metrics are
//! computed here, after predictions have been written, and are labelled as
//! diagnostics rather than acceptance criteria.

pub mod benchmark_v2;
pub mod grouping;
pub mod identity;
pub mod metrics;
pub mod report;
pub mod scenarios;

pub use metrics::{score_s1, FrameMetrics, S1Report};
pub use scenarios::{render_s1, write_s1_dataset, FrameGt, S1Manifest, S1SceneSpec};
