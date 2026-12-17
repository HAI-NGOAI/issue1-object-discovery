//! Typed domain structures for one sensory packet.
//!
//! `FramePacket` is the learner-facing record: an image, optional depth, optional
//! calibration, optional proprioception, the actions the environment confirms it
//! applied, and sensor-quality metadata. There is deliberately no field for
//! object identity, masks, classes or simulator internals.

use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorSpace {
    Rgb8,
    Bgr8,
    Gray8,
}

impl ColorSpace {
    pub fn channels(self) -> usize {
        match self {
            ColorSpace::Rgb8 | ColorSpace::Bgr8 => 3,
            ColorSpace::Gray8 => 1,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ColorSpace::Rgb8 => "rgb8",
            ColorSpace::Bgr8 => "bgr8",
            ColorSpace::Gray8 => "gray8",
        }
    }

    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(ColorSpace::Rgb8),
            1 => Some(ColorSpace::Bgr8),
            2 => Some(ColorSpace::Gray8),
            _ => None,
        }
    }

    pub fn code(self) -> u8 {
        match self {
            ColorSpace::Rgb8 => 0,
            ColorSpace::Bgr8 => 1,
            ColorSpace::Gray8 => 2,
        }
    }
}

/// One raw image plane. `stride_bytes` is the distance between the starts of
/// consecutive rows, which may exceed `width * channels` for padded captures.
#[derive(Clone)]
pub struct RawImage {
    pub width: u32,
    pub height: u32,
    pub color_space: ColorSpace,
    pub stride_bytes: usize,
    pub pixels: Arc<[u8]>,
}

impl std::fmt::Debug for RawImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RawImage")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("color_space", &self.color_space)
            .field("stride_bytes", &self.stride_bytes)
            .field("bytes", &self.pixels.len())
            .finish()
    }
}

impl RawImage {
    pub fn from_rgb8(width: u32, height: u32, data: Vec<u8>) -> Self {
        let stride = width as usize * 3;
        assert_eq!(data.len(), stride * height as usize, "rgb8 buffer size");
        Self {
            width,
            height,
            color_space: ColorSpace::Rgb8,
            stride_bytes: stride,
            pixels: Arc::from(data.into_boxed_slice()),
        }
    }

    pub fn from_gray8(width: u32, height: u32, data: Vec<u8>) -> Self {
        let stride = width as usize;
        assert_eq!(data.len(), stride * height as usize, "gray8 buffer size");
        Self {
            width,
            height,
            color_space: ColorSpace::Gray8,
            stride_bytes: stride,
            pixels: Arc::from(data.into_boxed_slice()),
        }
    }

    pub fn row(&self, y: usize) -> &[u8] {
        let start = y * self.stride_bytes;
        let len = self.width as usize * self.color_space.channels();
        &self.pixels[start..start + len]
    }

    /// Smallest row length the declared geometry needs.
    pub fn required_row_bytes(&self) -> usize {
        self.width as usize * self.color_space.channels()
    }

    /// Convert to tightly packed RGB8. Documented, deterministic conversion:
    /// BGR swaps red and blue; gray is replicated to all three channels.
    pub fn to_rgb8(&self) -> Vec<u8> {
        let w = self.width as usize;
        let h = self.height as usize;
        let mut out = vec![0u8; w * h * 3];
        for y in 0..h {
            let row = self.row(y);
            for x in 0..w {
                let (r, g, b) = match self.color_space {
                    ColorSpace::Rgb8 => (row[x * 3], row[x * 3 + 1], row[x * 3 + 2]),
                    ColorSpace::Bgr8 => (row[x * 3 + 2], row[x * 3 + 1], row[x * 3]),
                    ColorSpace::Gray8 => (row[x], row[x], row[x]),
                };
                let o = (y * w + x) * 3;
                out[o] = r;
                out[o + 1] = g;
                out[o + 2] = b;
            }
        }
        out
    }
}

/// Optional metric depth. `unit_scale_m` converts stored values to metres; when
/// it is absent the frame carries relative depth only and no stage may treat it
/// as metric.
#[derive(Clone, Debug)]
pub struct DepthFrame {
    pub width: u32,
    pub height: u32,
    pub unit_scale_m: Option<f32>,
    pub values: Arc<[f32]>,
    pub validity: Option<Arc<[u8]>>,
}

impl DepthFrame {
    pub fn is_metric(&self) -> bool {
        self.unit_scale_m.is_some()
    }

    pub fn value_at(&self, x: usize, y: usize) -> f32 {
        self.values[y * self.width as usize + x]
    }

    pub fn valid_at(&self, x: usize, y: usize) -> bool {
        let idx = y * self.width as usize + x;
        match &self.validity {
            Some(v) => v[idx] != 0,
            None => true,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CameraCalibration {
    pub fx: f64,
    pub fy: f64,
    pub cx: f64,
    pub cy: f64,
    pub width: u32,
    pub height: u32,
    /// Caller-declared confidence in the calibration, 0..1.
    pub confidence: f32,
    /// Stereo baseline in metres, when the rig provides one.
    pub baseline_m: Option<f32>,
}

impl CameraCalibration {
    pub fn is_pinhole_valid(&self) -> bool {
        self.fx.is_finite()
            && self.fy.is_finite()
            && self.cx.is_finite()
            && self.cy.is_finite()
            && self.fx > 0.0
            && self.fy > 0.0
            && self.width > 0
            && self.height > 0
    }
}

/// Proprioceptive motion record supplied by the platform, if any. This is a
/// sensor reading, not a derived estimate.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct EgoMotionObservation {
    pub timestamp_ns: u64,
    pub angular_velocity_rad_s: [f32; 3],
    pub linear_accel_m_s2: [f32; 3],
    pub confidence: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Push,
    Pull,
    Illuminate,
    Occlude,
    MoveActuator,
    Other,
}

impl ActionKind {
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => ActionKind::Push,
            1 => ActionKind::Pull,
            2 => ActionKind::Illuminate,
            3 => ActionKind::Occlude,
            4 => ActionKind::MoveActuator,
            _ => ActionKind::Other,
        }
    }

    pub fn code(self) -> u8 {
        match self {
            ActionKind::Push => 0,
            ActionKind::Pull => 1,
            ActionKind::Illuminate => 2,
            ActionKind::Occlude => 3,
            ActionKind::MoveActuator => 4,
            ActionKind::Other => 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionSource {
    Simulator,
    Physical,
    Operator,
    Unknown,
}

impl ActionSource {
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => ActionSource::Simulator,
            1 => ActionSource::Physical,
            2 => ActionSource::Operator,
            _ => ActionSource::Unknown,
        }
    }

    pub fn code(self) -> u8 {
        match self {
            ActionSource::Simulator => 0,
            ActionSource::Physical => 1,
            ActionSource::Operator => 2,
            ActionSource::Unknown => 3,
        }
    }
}

/// Where an action was applied, in image coordinates. A mask is not carried
/// here on purpose: the record states a support region and its covered fraction
/// so that a response field can be compared against the requested support.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SpatialSupport {
    pub center_x: f32,
    pub center_y: f32,
    pub radius_px: f32,
    pub covered_fraction: f32,
}

/// An action the environment reports it actually applied. `confirmed` is the
/// environment's statement; a requested action with `confirmed == false` is not
/// evidence that anything happened.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ActionEvent {
    pub timestamp_ns: u64,
    pub kind: ActionKind,
    pub support: Option<SpatialSupport>,
    pub magnitude: Option<f32>,
    pub duration_ns: Option<u64>,
    pub source: ActionSource,
    pub confirmed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensorQuality {
    pub exposure_ok: bool,
    pub blur_score: Option<f32>,
    pub dropped_frames: u32,
    pub notes: Vec<String>,
}

impl Default for SensorQuality {
    fn default() -> Self {
        Self {
            exposure_ok: true,
            blur_score: None,
            dropped_frames: 0,
            notes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FramePacket {
    pub sequence: u64,
    pub timestamp_ns: u64,
    pub image: RawImage,
    pub depth: Option<DepthFrame>,
    pub camera: Option<CameraCalibration>,
    pub ego_motion: Option<EgoMotionObservation>,
    pub actions: Vec<ActionEvent>,
    pub quality: SensorQuality,
}

impl FramePacket {
    pub fn new(sequence: u64, timestamp_ns: u64, image: RawImage) -> Self {
        Self {
            sequence,
            timestamp_ns,
            image,
            depth: None,
            camera: None,
            ego_motion: None,
            actions: Vec::new(),
            quality: SensorQuality::default(),
        }
    }
}
