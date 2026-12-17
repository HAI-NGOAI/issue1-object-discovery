//! Pipeline orchestration and the versioned output schema.

pub mod font;
pub mod overlay;
pub mod runner;
pub mod snapshot;

pub use runner::{run, RunArtifacts, RunSummary};
pub use snapshot::{RunManifest, WindowSnapshot};
