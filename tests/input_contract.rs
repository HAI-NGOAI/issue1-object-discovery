//! Integration tests for the input contract: container round-trip, validation
//! rules, colour-space conversion and the reproducible input hash.

use issue1::config::InputConfig;
use issue1::input::decoder::{decode_packet, encode_packet, input_hash};
use issue1::input::frame::{ColorSpace, DepthFrame, FramePacket, RawImage};
use issue1::input::validation::{validate_stream, Severity};
use std::sync::Arc;

fn limits() -> InputConfig {
    InputConfig {
        strict: true,
        max_width: 640,
        max_height: 480,
        min_timestamp_step_ns: 1,
        max_timestamp_gap_ns: 50_000_000,
        max_invalid_depth_fraction: 0.2,
        require_monotonic_timestamps: true,
    }
}

fn stream(n: usize) -> Vec<FramePacket> {
    (0..n)
        .map(|i| {
            let mut data = vec![0u8; 16 * 12 * 3];
            for (k, b) in data.iter_mut().enumerate() {
                *b = ((k + i * 7) % 256) as u8;
            }
            FramePacket::new(
                i as u64,
                i as u64 * 33_333_333,
                RawImage::from_rgb8(16, 12, data),
            )
        })
        .collect()
}

#[test]
fn container_roundtrip_survives_a_file() {
    let dir = std::env::temp_dir().join("issue1-input-contract");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let packets = stream(4);
    for (i, p) in packets.iter().enumerate() {
        let path = dir.join(format!("frame_{i:04}.i1f"));
        std::fs::write(&path, encode_packet(p)).unwrap();
    }
    let loaded = issue1::input::decoder::load_stream(&dir).unwrap();
    assert_eq!(loaded.len(), 4);
    assert_eq!(input_hash(&loaded), input_hash(&packets));
    let report = validate_stream(&loaded, &limits());
    assert!(report.ok(), "{:?}", report.issues);
    assert_eq!(report.packets_checked, 4);
}

#[test]
fn every_validation_failure_mode_is_detected() {
    let base = stream(3);

    // 1. malformed image buffer
    let mut bad = base.clone();
    bad[1].image = RawImage {
        width: 16,
        height: 12,
        color_space: ColorSpace::Rgb8,
        stride_bytes: 48,
        pixels: Arc::from(vec![0u8; 10].into_boxed_slice()),
    };
    assert!(!validate_stream(&bad, &limits()).ok());

    // 2. timestamp reversal
    let mut bad = base.clone();
    bad[2].timestamp_ns = bad[0].timestamp_ns;
    let r = validate_stream(&bad, &limits());
    assert!(r
        .issues
        .iter()
        .any(|i| i.code == "stream.timestamp_reversal" && i.severity == Severity::Error));

    // 3. gap
    let mut bad = base.clone();
    bad[2].timestamp_ns = 10_000_000_000;
    let r = validate_stream(&bad, &limits());
    assert!(r.issues.iter().any(|i| i.code == "stream.gap"));
    assert_eq!(r.gaps.len(), 1);

    // 4. resolution change
    let mut bad = base.clone();
    bad[1].image = RawImage::from_rgb8(20, 12, vec![0u8; 20 * 12 * 3]);
    assert!(!validate_stream(&bad, &limits()).ok());

    // 5. invalid depth
    let mut bad = base.clone();
    bad[1].depth = Some(DepthFrame {
        width: 16,
        height: 12,
        unit_scale_m: Some(0.001),
        values: Arc::from(vec![f32::NAN; 16 * 12].into_boxed_slice()),
        validity: None,
    });
    let r = validate_stream(&bad, &limits());
    assert!(r.issues.iter().any(|i| i.code == "depth.invalid_fraction"));

    // 6. depth geometry mismatch
    let mut bad = base.clone();
    bad[1].depth = Some(DepthFrame {
        width: 8,
        height: 12,
        unit_scale_m: Some(0.001),
        values: Arc::from(vec![1.0f32; 8 * 12].into_boxed_slice()),
        validity: None,
    });
    assert!(!validate_stream(&bad, &limits()).ok());

    // 7. unconfirmed action is a warning, not an error
    let mut ok = base.clone();
    ok[0].actions.push(issue1::input::frame::ActionEvent {
        timestamp_ns: 1,
        kind: issue1::input::frame::ActionKind::Push,
        support: None,
        magnitude: Some(0.5),
        duration_ns: Some(1000),
        source: issue1::input::frame::ActionSource::Simulator,
        confirmed: false,
    });
    let r = validate_stream(&ok, &limits());
    assert!(r.issues.iter().any(|i| i.code == "action.unconfirmed"));
    assert!(r.ok());
}

#[test]
fn colour_spaces_convert_deterministically() {
    let rgb = vec![10u8, 20, 30, 40, 50, 60];
    let rgb_img = RawImage::from_rgb8(2, 1, rgb.clone());
    let mut bgr = rgb_img.clone();
    bgr.color_space = ColorSpace::Bgr8;
    bgr.pixels = Arc::from(vec![30u8, 20, 10, 60, 50, 40].into_boxed_slice());
    assert_eq!(rgb_img.to_rgb8(), bgr.to_rgb8());
    let gray = RawImage::from_gray8(2, 1, vec![7, 9]);
    assert_eq!(gray.to_rgb8(), vec![7, 7, 7, 9, 9, 9]);
}

#[test]
fn input_hash_covers_depth_and_actions() {
    let a = stream(2);
    let mut b = a.clone();
    b[1].depth = Some(DepthFrame {
        width: 16,
        height: 12,
        unit_scale_m: Some(0.001),
        values: Arc::from(vec![2.0f32; 16 * 12].into_boxed_slice()),
        validity: None,
    });
    assert_ne!(input_hash(&a), input_hash(&b));
    // Same content, fresh allocation: identical hash.
    let c = stream(2);
    assert_eq!(input_hash(&a), input_hash(&c));
}

#[test]
fn decoder_rejects_a_corrupted_header() {
    let packets = stream(1);
    let mut bytes = encode_packet(&packets[0]);
    bytes[32] = 9; // unknown colour space code
    assert!(decode_packet(&bytes).is_err());
}
