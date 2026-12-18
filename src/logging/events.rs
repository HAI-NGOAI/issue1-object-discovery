//! Append-only JSONL event log.
//!
//! One line per stage per frame, so a failure can be traced to the stage that
//! produced it without re-running anything.

use anyhow::Result;
use serde::Serialize;
use std::fs::File;
use std::io::Write;
use std::path::Path;

pub struct EventLog {
    file: Option<File>,
}

#[derive(Debug, Serialize)]
pub struct Event<'a> {
    pub ts: &'a str,
    pub frame: u32,
    pub stage: &'a str,
    pub message: String,
    pub data: serde_json::Value,
}

impl EventLog {
    pub fn new(path: Option<&Path>) -> Result<Self> {
        let file = match path {
            Some(p) => Some(File::create(p)?),
            None => None,
        };
        Ok(Self { file })
    }

    pub fn disabled() -> Self {
        Self { file: None }
    }

    pub fn stage(
        &mut self,
        frame: u32,
        stage: &str,
        message: impl Into<String>,
        data: serde_json::Value,
    ) {
        if self.file.is_none() {
            return;
        }
        let ts = crate::logging::artifacts::utc_now_string();
        let event = Event {
            ts: &ts,
            frame,
            stage,
            message: message.into(),
            data,
        };
        if let Ok(line) = serde_json::to_string(&event) {
            if let Some(f) = self.file.as_mut() {
                let _ = writeln!(f, "{line}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_one_line_per_event() {
        let path = std::env::temp_dir().join("issue1-events-test.jsonl");
        {
            let mut log = EventLog::new(Some(&path)).unwrap();
            log.stage(0, "segmentation", "done", serde_json::json!({"regions": 3}));
            log.stage(1, "flow", "done", serde_json::json!({"ok": 10}));
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains("segmentation"));
    }
}
