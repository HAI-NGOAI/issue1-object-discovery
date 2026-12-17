//! Run artifacts and machine description.
//!
//! Everything a run produces is written through here: JSON snapshots, the JSONL
//! event log, PNG diagnostics, and the manifest that pins config, commit, input
//! hash, machine and timings.

pub mod artifacts;
pub mod events;

pub use artifacts::{
    ensure_dir, git_commit, machine_description, peak_rss_kb, write_json, write_png, MachineInfo,
};
pub use events::EventLog;
