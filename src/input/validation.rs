//! Strict stream validation.
//!
//! The checks here are the ones the rest of the pipeline assumes have already
//! passed: geometry consistent with the buffer, monotonic timestamps, explicit
//! gaps, matching depth geometry, and depth values that are usable. Errors stop
//! a run when `input.strict` is set; warnings are recorded either way.

use super::frame::{ColorSpace, FramePacket};
use crate::config::InputConfig;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Issue {
    pub severity: Severity,
    pub code: String,
    pub sequence: Option<u64>,
    pub detail: String,
}

impl Issue {
    fn error(code: &str, sequence: Option<u64>, detail: String) -> Self {
        Self {
            severity: Severity::Error,
            code: code.to_string(),
            sequence,
            detail,
        }
    }
    fn warning(code: &str, sequence: Option<u64>, detail: String) -> Self {
        Self {
            severity: Severity::Warning,
            code: code.to_string(),
            sequence,
            detail,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameGap {
    pub from_sequence: u64,
    pub to_sequence: u64,
    pub gap_ns: u64,
    pub estimated_missed_frames: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimestampStats {
    pub first_ns: u64,
    pub last_ns: u64,
    pub dt_min_ns: u64,
    pub dt_max_ns: u64,
    pub dt_median_ns: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationReport {
    pub packets_checked: usize,
    pub issues: Vec<Issue>,
    pub gaps: Vec<FrameGap>,
    pub dropped_sequences: u64,
    pub resolution_changes: u64,
    pub color_space_changes: u64,
    pub depth_present_frames: u64,
    pub depth_missing_frames: u64,
    pub depth_metric_frames: u64,
    pub max_invalid_depth_fraction: f32,
    pub timestamps: Option<TimestampStats>,
    pub color_spaces: Vec<String>,
    pub frame_width: u32,
    pub frame_height: u32,
}

impl ValidationReport {
    pub fn ok(&self) -> bool {
        !self.issues.iter().any(|i| i.severity == Severity::Error)
    }

    pub fn errors(&self) -> impl Iterator<Item = &Issue> {
        self.issues.iter().filter(|i| i.severity == Severity::Error)
    }

    pub fn warnings(&self) -> impl Iterator<Item = &Issue> {
        self.issues
            .iter()
            .filter(|i| i.severity == Severity::Warning)
    }

    pub fn summary_line(&self) -> String {
        format!(
            "{} packets, {} errors, {} warnings, {} gaps, {} dropped seq",
            self.packets_checked,
            self.errors().count(),
            self.warnings().count(),
            self.gaps.len(),
            self.dropped_sequences
        )
    }
}

fn check_packet(p: &FramePacket, cfg: &InputConfig, issues: &mut Vec<Issue>) -> Option<f32> {
    let seq = Some(p.sequence);
    let img = &p.image;
    if img.width == 0 || img.height == 0 {
        issues.push(Issue::error(
            "image.empty",
            seq,
            "zero image dimension".to_string(),
        ));
        return None;
    }
    if img.width > cfg.max_width || img.height > cfg.max_height {
        issues.push(Issue::error(
            "image.too_large",
            seq,
            format!(
                "{}x{} exceeds configured cap {}x{}",
                img.width, img.height, cfg.max_width, cfg.max_height
            ),
        ));
    }
    let need_row = img.required_row_bytes();
    if img.stride_bytes < need_row {
        issues.push(Issue::error(
            "image.stride_too_small",
            seq,
            format!("stride {} < required {}", img.stride_bytes, need_row),
        ));
        return None;
    }
    let need_total = img.stride_bytes * img.height as usize;
    if img.pixels.len() < need_total {
        issues.push(Issue::error(
            "image.buffer_too_short",
            seq,
            format!(
                "{} bytes present, {} required for {}x{} at stride {}",
                img.pixels.len(),
                need_total,
                img.width,
                img.height,
                img.stride_bytes
            ),
        ));
        return None;
    }
    if img.pixels.len() > need_total {
        issues.push(Issue::warning(
            "image.trailing_bytes",
            seq,
            format!(
                "{} bytes beyond the declared geometry are ignored",
                img.pixels.len() - need_total
            ),
        ));
    }

    let mut invalid_fraction = 0.0f32;
    if let Some(d) = &p.depth {
        if d.width != img.width || d.height != img.height {
            issues.push(Issue::error(
                "depth.geometry_mismatch",
                seq,
                format!(
                    "depth {}x{} vs image {}x{}",
                    d.width, d.height, img.width, img.height
                ),
            ));
        } else {
            let n = d.values.len();
            if n != d.width as usize * d.height as usize {
                issues.push(Issue::error(
                    "depth.buffer_size",
                    seq,
                    format!(
                        "depth has {} values for {} pixels",
                        n,
                        d.width as u32 * d.height
                    ),
                ));
            } else {
                let mut bad = 0usize;
                for (i, v) in d.values.iter().enumerate() {
                    let valid_flag = d.validity.as_ref().map(|m| m[i] != 0).unwrap_or(true);
                    if !valid_flag || !v.is_finite() || *v <= 0.0 {
                        bad += 1;
                    }
                }
                invalid_fraction = bad as f32 / n as f32;
                if invalid_fraction > cfg.max_invalid_depth_fraction {
                    issues.push(Issue::error(
                        "depth.invalid_fraction",
                        seq,
                        format!(
                            "{:.3} of depth samples unusable (limit {:.3})",
                            invalid_fraction, cfg.max_invalid_depth_fraction
                        ),
                    ));
                } else if invalid_fraction > 0.0 {
                    issues.push(Issue::warning(
                        "depth.partial_invalid",
                        seq,
                        format!("{:.3} of depth samples unusable", invalid_fraction),
                    ));
                }
                if d.unit_scale_m.is_none() {
                    issues.push(Issue::warning(
                        "depth.relative_only",
                        seq,
                        "no unit scale: depth is relative, not metric".to_string(),
                    ));
                }
            }
        }
    }

    if let Some(cam) = &p.camera {
        if !cam.is_pinhole_valid() {
            issues.push(Issue::error(
                "camera.invalid_intrinsics",
                seq,
                "non-finite or non-positive intrinsics".to_string(),
            ));
        } else if cam.width != img.width || cam.height != img.height {
            issues.push(Issue::warning(
                "camera.size_mismatch",
                seq,
                format!(
                    "calibration for {}x{} applied to {}x{}",
                    cam.width, cam.height, img.width, img.height
                ),
            ));
        }
    }

    if img.color_space == ColorSpace::Gray8 {
        issues.push(Issue::warning(
            "image.gray_input",
            seq,
            "gray input: colour features degenerate".to_string(),
        ));
    }

    for a in &p.actions {
        if !a.confirmed {
            issues.push(Issue::warning(
                "action.unconfirmed",
                seq,
                "requested action not confirmed by the environment".to_string(),
            ));
        }
    }

    Some(invalid_fraction)
}

pub fn validate_stream(packets: &[FramePacket], cfg: &InputConfig) -> ValidationReport {
    let mut issues = Vec::new();
    let mut gaps = Vec::new();
    let mut dropped_sequences = 0u64;
    let mut resolution_changes = 0u64;
    let mut color_space_changes = 0u64;
    let mut depth_present = 0u64;
    let mut depth_metric = 0u64;
    let mut max_invalid = 0.0f32;
    let mut dts: Vec<u64> = Vec::new();
    let mut color_spaces: Vec<String> = Vec::new();

    if packets.is_empty() {
        issues.push(Issue::error(
            "stream.empty",
            None,
            "no frames decoded".to_string(),
        ));
    }

    for (i, p) in packets.iter().enumerate() {
        if let Some(f) = check_packet(p, cfg, &mut issues) {
            max_invalid = max_invalid.max(f);
        }
        if let Some(d) = &p.depth {
            depth_present += 1;
            if d.is_metric() {
                depth_metric += 1;
            }
        }
        let cs = p.image.color_space.name().to_string();
        if !color_spaces.contains(&cs) {
            color_spaces.push(cs);
        }
        if i > 0 {
            let prev = &packets[i - 1];
            if p.image.width != prev.image.width || p.image.height != prev.image.height {
                resolution_changes += 1;
                issues.push(Issue::error(
                    "stream.resolution_change",
                    Some(p.sequence),
                    format!(
                        "{}x{} after {}x{}",
                        p.image.width, p.image.height, prev.image.width, prev.image.height
                    ),
                ));
            }
            if p.image.color_space != prev.image.color_space {
                color_space_changes += 1;
                issues.push(Issue::warning(
                    "stream.color_space_change",
                    Some(p.sequence),
                    format!(
                        "{} after {}",
                        p.image.color_space.name(),
                        prev.image.color_space.name()
                    ),
                ));
            }
            if p.sequence > prev.sequence + 1 {
                let skipped = p.sequence - prev.sequence - 1;
                dropped_sequences += skipped;
                issues.push(Issue::warning(
                    "stream.dropped_sequence",
                    Some(p.sequence),
                    format!("{skipped} sequence numbers skipped"),
                ));
            }
            if p.timestamp_ns <= prev.timestamp_ns {
                if cfg.require_monotonic_timestamps {
                    issues.push(Issue::error(
                        "stream.timestamp_reversal",
                        Some(p.sequence),
                        format!(
                            "timestamp {} ns is not after {} ns",
                            p.timestamp_ns, prev.timestamp_ns
                        ),
                    ));
                } else {
                    issues.push(Issue::warning(
                        "stream.timestamp_reversal",
                        Some(p.sequence),
                        "non-monotonic timestamp accepted in non-strict mode".to_string(),
                    ));
                }
            } else {
                let dt = p.timestamp_ns - prev.timestamp_ns;
                if dt < cfg.min_timestamp_step_ns {
                    issues.push(Issue::warning(
                        "stream.timestamp_step",
                        Some(p.sequence),
                        format!("dt {} ns below configured minimum", dt),
                    ));
                }
                if dt > cfg.max_timestamp_gap_ns {
                    let median = if dts.is_empty() {
                        dt
                    } else {
                        *dts.last().unwrap()
                    };
                    let missed = if median > 0 { dt / median } else { 0 };
                    gaps.push(FrameGap {
                        from_sequence: prev.sequence,
                        to_sequence: p.sequence,
                        gap_ns: dt,
                        estimated_missed_frames: missed.saturating_sub(1),
                    });
                    issues.push(Issue::warning(
                        "stream.gap",
                        Some(p.sequence),
                        format!("dt {} ns exceeds the configured gap limit", dt),
                    ));
                }
                dts.push(dt);
            }
        }
    }

    let timestamps = if packets.len() >= 2 {
        let mut sorted = dts.clone();
        sorted.sort_unstable();
        Some(TimestampStats {
            first_ns: packets[0].timestamp_ns,
            last_ns: packets[packets.len() - 1].timestamp_ns,
            dt_min_ns: *sorted.first().unwrap_or(&0),
            dt_max_ns: *sorted.last().unwrap_or(&0),
            dt_median_ns: sorted.get(sorted.len() / 2).copied().unwrap_or(0),
        })
    } else {
        None
    };

    let (w, h) = packets
        .first()
        .map(|p| (p.image.width, p.image.height))
        .unwrap_or((0, 0));

    ValidationReport {
        packets_checked: packets.len(),
        issues,
        gaps,
        dropped_sequences,
        resolution_changes,
        color_space_changes,
        depth_present_frames: depth_present,
        depth_missing_frames: packets.len() as u64 - depth_present,
        depth_metric_frames: depth_metric,
        max_invalid_depth_fraction: max_invalid,
        timestamps,
        color_spaces,
        frame_width: w,
        frame_height: h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::frame::{DepthFrame, RawImage};
    use std::sync::Arc;

    fn cfg() -> InputConfig {
        InputConfig {
            strict: true,
            max_width: 640,
            max_height: 480,
            min_timestamp_step_ns: 1,
            max_timestamp_gap_ns: 50_000_000,
            max_invalid_depth_fraction: 0.25,
            require_monotonic_timestamps: true,
        }
    }

    fn frame(seq: u64, ts: u64) -> FramePacket {
        FramePacket::new(seq, ts, RawImage::from_gray8(8, 6, vec![10u8; 8 * 6]))
    }

    fn has(report: &ValidationReport, code: &str) -> bool {
        report.issues.iter().any(|i| i.code == code)
    }

    #[test]
    fn clean_stream_passes() {
        let packets: Vec<_> = (0..5).map(|i| frame(i, 1000 * i)).collect();
        let r = validate_stream(&packets, &cfg());
        assert!(r.ok(), "{:?}", r.issues);
    }

    #[test]
    fn short_buffer_is_an_error() {
        let mut p = frame(0, 0);
        let short = vec![0u8; 10];
        p.image = RawImage {
            width: 8,
            height: 6,
            color_space: ColorSpace::Gray8,
            stride_bytes: 8,
            pixels: Arc::from(short.into_boxed_slice()),
        };
        let r = validate_stream(&[p], &cfg());
        assert!(has(&r, "image.buffer_too_short"));
        assert!(!r.ok());
    }

    #[test]
    fn small_stride_is_an_error() {
        let mut p = frame(0, 0);
        p.image.stride_bytes = 4;
        let r = validate_stream(&[p], &cfg());
        assert!(has(&r, "image.stride_too_small"));
    }

    #[test]
    fn timestamp_reversal_is_an_error() {
        let packets = vec![frame(0, 100), frame(1, 50)];
        let r = validate_stream(&packets, &cfg());
        assert!(has(&r, "stream.timestamp_reversal"));
        assert!(!r.ok());
    }

    #[test]
    fn equal_timestamps_are_an_error() {
        let packets = vec![frame(0, 100), frame(1, 100)];
        let r = validate_stream(&packets, &cfg());
        assert!(has(&r, "stream.timestamp_reversal"));
    }

    #[test]
    fn gap_is_recorded_as_warning_with_estimate() {
        let packets = vec![
            frame(0, 0),
            frame(1, 10_000),
            frame(2, 20_000),
            frame(3, 500_000_000),
        ];
        let r = validate_stream(&packets, &cfg());
        assert!(has(&r, "stream.gap"));
        assert_eq!(r.gaps.len(), 1);
        assert!(r.gaps[0].estimated_missed_frames > 1);
        assert!(r.ok());
    }

    #[test]
    fn resolution_change_is_an_error() {
        let mut a = frame(0, 0);
        a.image = RawImage::from_gray8(8, 6, vec![0; 48]);
        let mut b = frame(1, 1000);
        b.image = RawImage::from_gray8(9, 6, vec![0; 54]);
        let r = validate_stream(&[a, b], &cfg());
        assert!(has(&r, "stream.resolution_change"));
        assert!(!r.ok());
    }

    #[test]
    fn depth_nan_and_mismatch_are_reported() {
        let mut p = frame(0, 0);
        let mut values = vec![1.0f32; 48];
        values[3] = f32::NAN;
        values[4] = f32::INFINITY;
        values[5] = -1.0;
        p.depth = Some(DepthFrame {
            width: 8,
            height: 6,
            unit_scale_m: Some(0.001),
            values: Arc::from(values.into_boxed_slice()),
            validity: None,
        });
        let r = validate_stream(&[p.clone()], &cfg());
        assert!(has(&r, "depth.partial_invalid"));
        assert!(r.ok());

        let mut bad = p;
        if let Some(d) = &mut bad.depth {
            d.values = Arc::from(vec![f32::NAN; 48].into_boxed_slice());
        }
        let r = validate_stream(&[bad], &cfg());
        assert!(has(&r, "depth.invalid_fraction"));
        assert!(!r.ok());

        let mut mism = frame(0, 0);
        mism.depth = Some(DepthFrame {
            width: 4,
            height: 6,
            unit_scale_m: None,
            values: Arc::from(vec![1.0f32; 24].into_boxed_slice()),
            validity: None,
        });
        let r = validate_stream(&[mism], &cfg());
        assert!(has(&r, "depth.geometry_mismatch"));
        assert!(!r.ok());
    }

    #[test]
    fn relative_depth_is_flagged() {
        let mut p = frame(0, 0);
        p.depth = Some(DepthFrame {
            width: 8,
            height: 6,
            unit_scale_m: None,
            values: Arc::from(vec![2.0f32; 48].into_boxed_slice()),
            validity: None,
        });
        let r = validate_stream(&[p], &cfg());
        assert!(has(&r, "depth.relative_only"));
        assert_eq!(r.depth_metric_frames, 0);
        assert_eq!(r.depth_present_frames, 1);
    }

    #[test]
    fn empty_stream_is_an_error() {
        let r = validate_stream(&[], &cfg());
        assert!(has(&r, "stream.empty"));
        assert!(!r.ok());
    }
}
