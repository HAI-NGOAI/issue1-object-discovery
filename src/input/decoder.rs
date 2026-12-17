//! Raw frame container decoder.
//!
//! Two sources are supported:
//!
//! * `.i1f` files: a small little-endian container written by this crate's
//!   synthetic renderer (or by any producer that follows the layout below), so
//!   the demo exercises a real byte-level decode rather than handing structs
//!   across a function call.
//! * PNG/JPEG stills through the `image` crate, for spot checks of real
//!   captures. A still becomes a one-frame stream with sequence 0.
//!
//! Layout (all integers little-endian):
//!
//! ```text
//! "I1F1" | version u16 | flags u16 | sequence u64 | timestamp_ns u64
//!        | width u32 | height u32 | color_space u8 | stride_bytes u32 | pixel_len u32
//!        | pixels[pixel_len]
//! depth  (flags & 1): width u32 | height u32 | unit_scale f32 (NaN = none)
//!        | has_validity u8 | values_len u32 | validity_len u32
//!        | values f32[values_len] | validity u8[validity_len]
//! actions(flags & 2): count u32 | entries
//! ```
//!
//! The decoder refuses anything whose declared geometry does not match the
//! bytes actually present; it never pads or guesses.

use super::frame::{
    ActionEvent, ActionKind, ActionSource, ColorSpace, DepthFrame, FramePacket, RawImage,
    SensorQuality, SpatialSupport,
};
use crate::hash::Fnv128;
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MAGIC: [u8; 4] = *b"I1F1";
pub const CONTAINER_VERSION: u16 = 1;
const FLAG_DEPTH: u16 = 1;
const FLAG_ACTIONS: u16 = 2;

#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    #[error("buffer too short: needed {needed} bytes, have {have}")]
    Truncated { needed: usize, have: usize },
    #[error("bad magic bytes")]
    BadMagic,
    #[error("unsupported container version {0}")]
    BadVersion(u16),
    #[error("unknown color space code {0}")]
    BadColorSpace(u8),
    #[error("declared geometry is inconsistent: {0}")]
    Geometry(String),
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn need(&self, n: usize) -> Result<(), DecodeError> {
        if self.pos + n > self.buf.len() {
            Err(DecodeError::Truncated {
                needed: self.pos + n,
                have: self.buf.len(),
            })
        } else {
            Ok(())
        }
    }

    fn u8(&mut self) -> Result<u8, DecodeError> {
        self.need(1)?;
        let v = self.buf[self.pos];
        self.pos += 1;
        Ok(v)
    }

    fn u16(&mut self) -> Result<u16, DecodeError> {
        self.need(2)?;
        let v = u16::from_le_bytes([self.buf[self.pos], self.buf[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    fn u32(&mut self) -> Result<u32, DecodeError> {
        self.need(4)?;
        let mut a = [0u8; 4];
        a.copy_from_slice(&self.buf[self.pos..self.pos + 4]);
        self.pos += 4;
        Ok(u32::from_le_bytes(a))
    }

    fn u64(&mut self) -> Result<u64, DecodeError> {
        self.need(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(&self.buf[self.pos..self.pos + 8]);
        self.pos += 8;
        Ok(u64::from_le_bytes(a))
    }

    fn f32(&mut self) -> Result<f32, DecodeError> {
        Ok(f32::from_bits(self.u32()?))
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        self.need(n)?;
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
}

pub fn decode_packet(bytes: &[u8]) -> Result<FramePacket, DecodeError> {
    let mut r = Reader::new(bytes);
    let magic = r.take(4)?;
    if magic != MAGIC {
        return Err(DecodeError::BadMagic);
    }
    let version = r.u16()?;
    if version != CONTAINER_VERSION {
        return Err(DecodeError::BadVersion(version));
    }
    let flags = r.u16()?;
    let sequence = r.u64()?;
    let timestamp_ns = r.u64()?;
    let width = r.u32()?;
    let height = r.u32()?;
    let cs_code = r.u8()?;
    let color_space = ColorSpace::from_code(cs_code).ok_or(DecodeError::BadColorSpace(cs_code))?;
    let stride_bytes = r.u32()? as usize;
    let pixel_len = r.u32()? as usize;

    let min_stride = width as usize * color_space.channels();
    if stride_bytes < min_stride {
        return Err(DecodeError::Geometry(format!(
            "stride {stride_bytes} < width*channels {min_stride}"
        )));
    }
    if pixel_len < stride_bytes * height as usize {
        return Err(DecodeError::Geometry(format!(
            "pixel_len {pixel_len} < stride*height {}",
            stride_bytes * height as usize
        )));
    }
    let pixels = r.take(pixel_len)?;

    let depth = if flags & FLAG_DEPTH != 0 {
        let dw = r.u32()?;
        let dh = r.u32()?;
        let unit_scale = r.f32()?;
        let has_validity = r.u8()?;
        let values_len = r.u32()? as usize;
        let validity_len = r.u32()? as usize;
        if values_len != dw as usize * dh as usize {
            return Err(DecodeError::Geometry(format!(
                "depth values_len {values_len} != {dw}x{dh}"
            )));
        }
        let raw = r.take(values_len * 4)?;
        let mut values = Vec::with_capacity(values_len);
        for i in 0..values_len {
            let mut a = [0u8; 4];
            a.copy_from_slice(&raw[i * 4..i * 4 + 4]);
            values.push(f32::from_le_bytes(a));
        }
        let validity = if has_validity != 0 {
            if validity_len != values_len {
                return Err(DecodeError::Geometry(format!(
                    "validity_len {validity_len} != values_len {values_len}"
                )));
            }
            Some(Arc::from(r.take(validity_len)?.to_vec().into_boxed_slice()))
        } else {
            None
        };
        Some(DepthFrame {
            width: dw,
            height: dh,
            unit_scale_m: if unit_scale.is_finite() && unit_scale > 0.0 {
                Some(unit_scale)
            } else {
                None
            },
            values: Arc::from(values.into_boxed_slice()),
            validity,
        })
    } else {
        None
    };

    let actions = if flags & FLAG_ACTIONS != 0 {
        let count = r.u32()?;
        let mut out = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let ts = r.u64()?;
            let kind = ActionKind::from_code(r.u8()?);
            let has_support = r.u8()?;
            let support = if has_support != 0 {
                let center_x = r.f32()?;
                let center_y = r.f32()?;
                let radius_px = r.f32()?;
                let covered_fraction = r.f32()?;
                Some(SpatialSupport {
                    center_x,
                    center_y,
                    radius_px,
                    covered_fraction,
                })
            } else {
                let _ = r.f32()?;
                let _ = r.f32()?;
                let _ = r.f32()?;
                let _ = r.f32()?;
                None
            };
            let has_magnitude = r.u8()?;
            let magnitude = r.f32()?;
            let has_duration = r.u8()?;
            let duration_ns = r.u64()?;
            let source = ActionSource::from_code(r.u8()?);
            let confirmed = r.u8()? != 0;
            out.push(ActionEvent {
                timestamp_ns: ts,
                kind,
                support,
                magnitude: if has_magnitude != 0 {
                    Some(magnitude)
                } else {
                    None
                },
                duration_ns: if has_duration != 0 {
                    Some(duration_ns)
                } else {
                    None
                },
                source,
                confirmed,
            });
        }
        out
    } else {
        Vec::new()
    };

    Ok(FramePacket {
        sequence,
        timestamp_ns,
        image: RawImage {
            width,
            height,
            color_space,
            stride_bytes,
            pixels: Arc::from(pixels.to_vec().into_boxed_slice()),
        },
        depth,
        camera: None,
        ego_motion: None,
        actions,
        quality: SensorQuality::default(),
    })
}

fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_bits().to_le_bytes());
}

pub fn encode_packet(p: &FramePacket) -> Vec<u8> {
    let mut out = Vec::with_capacity(p.image.pixels.len() + 128);
    out.extend_from_slice(&MAGIC);
    put_u16(&mut out, CONTAINER_VERSION);
    let mut flags = 0u16;
    if p.depth.is_some() {
        flags |= FLAG_DEPTH;
    }
    if !p.actions.is_empty() {
        flags |= FLAG_ACTIONS;
    }
    put_u16(&mut out, flags);
    put_u64(&mut out, p.sequence);
    put_u64(&mut out, p.timestamp_ns);
    put_u32(&mut out, p.image.width);
    put_u32(&mut out, p.image.height);
    out.push(p.image.color_space.code());
    put_u32(&mut out, p.image.stride_bytes as u32);
    put_u32(&mut out, p.image.pixels.len() as u32);
    out.extend_from_slice(&p.image.pixels);
    if let Some(d) = &p.depth {
        put_u32(&mut out, d.width);
        put_u32(&mut out, d.height);
        put_f32(&mut out, d.unit_scale_m.unwrap_or(f32::NAN));
        match &d.validity {
            Some(v) => {
                out.push(1);
                put_u32(&mut out, d.values.len() as u32);
                put_u32(&mut out, v.len() as u32);
                for value in d.values.iter() {
                    put_f32(&mut out, *value);
                }
                out.extend_from_slice(v);
            }
            None => {
                out.push(0);
                put_u32(&mut out, d.values.len() as u32);
                put_u32(&mut out, 0);
                for value in d.values.iter() {
                    put_f32(&mut out, *value);
                }
            }
        }
    }
    if !p.actions.is_empty() {
        put_u32(&mut out, p.actions.len() as u32);
        for a in &p.actions {
            put_u64(&mut out, a.timestamp_ns);
            out.push(a.kind.code());
            match a.support {
                Some(s) => {
                    out.push(1);
                    put_f32(&mut out, s.center_x);
                    put_f32(&mut out, s.center_y);
                    put_f32(&mut out, s.radius_px);
                    put_f32(&mut out, s.covered_fraction);
                }
                None => {
                    out.push(0);
                    put_f32(&mut out, 0.0);
                    put_f32(&mut out, 0.0);
                    put_f32(&mut out, 0.0);
                    put_f32(&mut out, 0.0);
                }
            }
            match a.magnitude {
                Some(m) => {
                    out.push(1);
                    put_f32(&mut out, m);
                }
                None => {
                    out.push(0);
                    put_f32(&mut out, 0.0);
                }
            }
            match a.duration_ns {
                Some(d) => {
                    out.push(1);
                    put_u64(&mut out, d);
                }
                None => {
                    out.push(0);
                    put_u64(&mut out, 0);
                }
            }
            out.push(a.source.code());
            out.push(if a.confirmed { 1 } else { 0 });
        }
    }
    out
}

/// All frame files of a stream, in decode order (lexicographic by file name,
/// which the renderer zero-pads so that order is numeric).
pub fn list_frame_files(path: &Path) -> Result<Vec<PathBuf>> {
    if path.is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    if !path.is_dir() {
        bail!("input path does not exist: {}", path.display());
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(path)
        .with_context(|| format!("reading input dir {}", path.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && matches!(
                    p.extension().and_then(|e| e.to_str()),
                    Some("i1f") | Some("png") | Some("jpg") | Some("jpeg")
                )
        })
        .collect();
    files.sort();
    if files.is_empty() {
        bail!("no .i1f/.png frames found in {}", path.display());
    }
    Ok(files)
}

fn load_still(path: &Path) -> Result<FramePacket> {
    let img = image::open(path)
        .with_context(|| format!("decoding image {}", path.display()))?
        .to_rgb8();
    let (w, h) = img.dimensions();
    Ok(FramePacket::new(
        0,
        0,
        RawImage::from_rgb8(w, h, img.into_raw()),
    ))
}

/// Decode a stream: a directory of `.i1f` frames, or one image file.
pub fn load_stream(path: &Path) -> Result<Vec<FramePacket>> {
    let files = list_frame_files(path)?;
    let mut out = Vec::with_capacity(files.len());
    for (i, f) in files.iter().enumerate() {
        let bytes = std::fs::read(f).with_context(|| format!("reading {}", f.display()))?;
        let mut packet = if f.extension().and_then(|e| e.to_str()) == Some("i1f") {
            decode_packet(&bytes).map_err(|e| anyhow::anyhow!("{}: {e}", f.display()))?
        } else {
            load_still(f)?
        };
        packet.sequence = i as u64;
        out.push(packet);
    }
    Ok(out)
}

/// Reproducible identity of the decoded input. Covers every field the learner
/// can observe, including depth, so a manifest hash pins the exact bytes seen.
pub fn input_hash(packets: &[FramePacket]) -> String {
    let mut h = Fnv128::new();
    h.write_tagged(0, b"issue1.input.v1");
    h.write_u64(packets.len() as u64);
    for p in packets {
        h.write_u64(p.sequence);
        h.write_u64(p.timestamp_ns);
        h.write_u64(p.image.width as u64);
        h.write_u64(p.image.height as u64);
        h.write_u64(p.image.stride_bytes as u64);
        h.write(&[p.image.color_space.code()]);
        h.write_tagged(1, &p.image.pixels);
        match &p.depth {
            Some(d) => {
                h.write(&[1]);
                h.write_u64(d.width as u64);
                h.write_u64(d.height as u64);
                h.write_f32(d.unit_scale_m.unwrap_or(f32::NAN));
                for v in d.values.iter() {
                    h.write_f32(*v);
                }
                if let Some(v) = &d.validity {
                    h.write_tagged(2, v);
                }
            }
            None => h.write(&[0]),
        }
        h.write_u64(p.actions.len() as u64);
        for a in &p.actions {
            h.write_u64(a.timestamp_ns);
            h.write(&[a.kind.code(), a.source.code(), a.confirmed as u8]);
            if let Some(s) = a.support {
                h.write_f32(s.center_x);
                h.write_f32(s.center_y);
                h.write_f32(s.radius_px);
                h.write_f32(s.covered_fraction);
            }
            h.write_f32(a.magnitude.unwrap_or(f32::NAN));
            h.write_u64(a.duration_ns.unwrap_or(0));
        }
    }
    h.hex()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_packet() -> FramePacket {
        let mut p = FramePacket::new(
            3,
            123_456_789,
            RawImage::from_rgb8(4, 3, (0..36).collect::<Vec<u8>>()),
        );
        p.depth = Some(DepthFrame {
            width: 4,
            height: 3,
            unit_scale_m: Some(0.001),
            values: Arc::from(vec![1.0f32; 12].into_boxed_slice()),
            validity: Some(Arc::from(vec![1u8; 12].into_boxed_slice())),
        });
        p.actions = vec![ActionEvent {
            timestamp_ns: 123_456_700,
            kind: ActionKind::Push,
            support: Some(SpatialSupport {
                center_x: 2.0,
                center_y: 1.5,
                radius_px: 1.0,
                covered_fraction: 0.5,
            }),
            magnitude: Some(0.4),
            duration_ns: Some(1000),
            source: ActionSource::Simulator,
            confirmed: true,
        }];
        p
    }

    #[test]
    fn roundtrip_preserves_every_observable_field() {
        let p = sample_packet();
        let bytes = encode_packet(&p);
        let q = decode_packet(&bytes).expect("decode");
        assert_eq!(p.sequence, q.sequence);
        assert_eq!(p.timestamp_ns, q.timestamp_ns);
        assert_eq!(p.image.width, q.image.width);
        assert_eq!(p.image.height, q.image.height);
        assert_eq!(&p.image.pixels[..], &q.image.pixels[..]);
        let d = q.depth.expect("depth survives");
        assert_eq!(d.values.len(), 12);
        assert_eq!(d.unit_scale_m, Some(0.001));
        assert_eq!(q.actions.len(), 1);
        assert!(q.actions[0].confirmed);
        assert_eq!(q.actions[0].kind, ActionKind::Push);
    }

    #[test]
    fn truncated_buffer_is_rejected() {
        let bytes = encode_packet(&sample_packet());
        assert!(decode_packet(&bytes[..bytes.len() - 5]).is_err());
    }

    #[test]
    fn bad_magic_and_version_are_rejected() {
        let mut bytes = encode_packet(&sample_packet());
        bytes[0] = b'X';
        assert!(matches!(decode_packet(&bytes), Err(DecodeError::BadMagic)));
        let mut bytes = encode_packet(&sample_packet());
        bytes[4] = 9;
        assert!(matches!(
            decode_packet(&bytes),
            Err(DecodeError::BadVersion(9))
        ));
    }

    #[test]
    fn inconsistent_stride_is_rejected() {
        let mut bytes = encode_packet(&sample_packet());
        // stride_bytes lives at offset 4+2+2+8+8+4+4+1 = 33
        let stride_off = 33;
        bytes[stride_off] = 1;
        bytes[stride_off + 1] = 0;
        assert!(matches!(
            decode_packet(&bytes),
            Err(DecodeError::Geometry(_))
        ));
    }

    #[test]
    fn input_hash_is_stable_and_pixel_sensitive() {
        let a = vec![sample_packet()];
        let b = vec![sample_packet()];
        assert_eq!(input_hash(&a), input_hash(&b));
        let mut c = sample_packet();
        let mut px = c.image.to_rgb8();
        px[0] = px[0].wrapping_add(1);
        c.image = RawImage::from_rgb8(4, 3, px);
        assert_ne!(input_hash(&a), input_hash(&[c]));
    }

    #[test]
    fn depth_unit_scale_absence_means_relative_depth() {
        let mut p = sample_packet();
        if let Some(d) = &mut p.depth {
            d.unit_scale_m = None;
        }
        let q = decode_packet(&encode_packet(&p)).unwrap();
        assert!(!q.depth.unwrap().is_metric());
    }
}
