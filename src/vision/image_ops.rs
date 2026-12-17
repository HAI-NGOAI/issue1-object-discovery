//! Pixel-level operations shared by the vision stages.
//!
//! Everything works on `f32` intensity in [0, 1] or 8-bit RGB, and every
//! resampling step is deterministic (fixed order, no threading-dependent
//! accumulation).

use crate::config::WorkingConfig;
use crate::input::frame::RawImage;

#[derive(Clone, Debug, PartialEq)]
pub struct GrayImage {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
}

impl GrayImage {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: vec![0.0; width * height],
        }
    }

    pub fn filled(width: usize, height: usize, v: f32) -> Self {
        Self {
            width,
            height,
            data: vec![v; width * height],
        }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> f32 {
        self.data[y * self.width + x]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, v: f32) {
        self.data[y * self.width + x] = v;
    }

    #[inline]
    pub fn in_bounds(&self, x: f32, y: f32) -> bool {
        x >= 0.0 && y >= 0.0 && x <= (self.width - 1) as f32 && y <= (self.height - 1) as f32
    }

    /// Bilinear sample. Returns `None` outside the valid interior, so callers
    /// never silently read a clamped edge as if it were data.
    pub fn sample_bilinear(&self, x: f32, y: f32) -> Option<f32> {
        if !self.in_bounds(x, y) {
            return None;
        }
        let x0 = x.floor() as usize;
        let y0 = y.floor() as usize;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let a = self.get(x0, y0);
        let b = self.get(x1, y0);
        let c = self.get(x0, y1);
        let d = self.get(x1, y1);
        Some((a * (1.0 - fx) + b * fx) * (1.0 - fy) + (c * (1.0 - fx) + d * fx) * fy)
    }

    /// Clamped bilinear sample, for operators (blur, LK warps) that are defined
    /// on the closed image domain.
    pub fn sample_clamped(&self, x: f32, y: f32) -> f32 {
        let x = x.clamp(0.0, (self.width - 1) as f32);
        let y = y.clamp(0.0, (self.height - 1) as f32);
        self.sample_bilinear(x, y).unwrap_or_else(|| self.get(0, 0))
    }

    pub fn min_max(&self) -> (f32, f32) {
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for v in &self.data {
            if *v < lo {
                lo = *v;
            }
            if *v > hi {
                hi = *v;
            }
        }
        (lo, hi)
    }

    pub fn mean(&self) -> f32 {
        if self.data.is_empty() {
            return 0.0;
        }
        self.data.iter().sum::<f32>() / self.data.len() as f32
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbImageU8 {
    pub width: usize,
    pub height: usize,
    /// Interleaved RGB, 3 bytes per pixel, tightly packed.
    pub data: Vec<u8>,
}

impl RgbImageU8 {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: vec![0u8; width * height * 3],
        }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> [u8; 3] {
        let o = (y * self.width + x) * 3;
        [self.data[o], self.data[o + 1], self.data[o + 2]]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, c: [u8; 3]) {
        let o = (y * self.width + x) * 3;
        self.data[o] = c[0];
        self.data[o + 1] = c[1];
        self.data[o + 2] = c[2];
    }

    #[inline]
    pub fn pixel_f(&self, x: usize, y: usize) -> [f32; 3] {
        let c = self.get(x, y);
        [
            c[0] as f32 / 255.0,
            c[1] as f32 / 255.0,
            c[2] as f32 / 255.0,
        ]
    }

    pub fn from_rgb8(width: usize, height: usize, data: Vec<u8>) -> Self {
        assert_eq!(data.len(), width * height * 3);
        Self {
            width,
            height,
            data,
        }
    }

    /// Rec. 601 luma in [0, 1].
    pub fn to_gray(&self) -> GrayImage {
        let mut g = GrayImage::new(self.width, self.height);
        for i in 0..self.width * self.height {
            let o = i * 3;
            let r = self.data[o] as f32 / 255.0;
            let gg = self.data[o + 1] as f32 / 255.0;
            let b = self.data[o + 2] as f32 / 255.0;
            g.data[i] = 0.299 * r + 0.587 * gg + 0.114 * b;
        }
        g
    }
}

/// sRGB (0..1) to CIELAB (D65). Used by the over-segmentation data term so that
/// colour distances are perceptually comparable.
pub fn srgb_to_lab(c: [f32; 3]) -> [f32; 3] {
    fn inv_gamma(v: f32) -> f32 {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    let r = inv_gamma(c[0].clamp(0.0, 1.0));
    let g = inv_gamma(c[1].clamp(0.0, 1.0));
    let b = inv_gamma(c[2].clamp(0.0, 1.0));
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
    fn f(t: f32) -> f32 {
        if t > 0.008856 {
            t.powf(1.0 / 3.0)
        } else {
            7.787 * t + 16.0 / 116.0
        }
    }
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [
        116.0 * fy - 16.0,
        500.0 * (fx - fy),
        200.0 * (fy - fz),
    ]
}

/// Integer-factor-free box down-sample: each destination pixel averages the
/// source rectangle it covers, so non-integer scale factors are handled without
/// aliasing artefacts from nearest-neighbour picking.
pub fn downsample_box_rgb(src: &RgbImageU8, dst_w: usize, dst_h: usize) -> RgbImageU8 {
    let mut out = RgbImageU8::new(dst_w, dst_h);
    for dy in 0..dst_h {
        let y0 = dy * src.height / dst_h;
        let y1 = (((dy + 1) * src.height + dst_h - 1) / dst_h)
            .max(y0 + 1)
            .min(src.height);
        for dx in 0..dst_w {
            let x0 = dx * src.width / dst_w;
            let x1 = (((dx + 1) * src.width + dst_w - 1) / dst_w)
                .max(x0 + 1)
                .min(src.width);
            let mut acc = [0u32; 3];
            let mut n = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let c = src.get(x, y);
                    acc[0] += c[0] as u32;
                    acc[1] += c[1] as u32;
                    acc[2] += c[2] as u32;
                    n += 1;
                }
            }
            let n = n.max(1);
            out.set(
                dx,
                dy,
                [
                    (acc[0] / n) as u8,
                    (acc[1] / n) as u8,
                    (acc[2] / n) as u8,
                ],
            );
        }
    }
    out
}

pub fn downsample_box_gray(src: &GrayImage, dst_w: usize, dst_h: usize) -> GrayImage {
    let mut out = GrayImage::new(dst_w, dst_h);
    for dy in 0..dst_h {
        let y0 = dy * src.height / dst_h;
        let y1 = (((dy + 1) * src.height + dst_h - 1) / dst_h)
            .max(y0 + 1)
            .min(src.height);
        for dx in 0..dst_w {
            let x0 = dx * src.width / dst_w;
            let x1 = (((dx + 1) * src.width + dst_w - 1) / dst_w)
                .max(x0 + 1)
                .min(src.width);
            let mut acc = 0.0f32;
            let mut n = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    acc += src.get(x, y);
                    n += 1;
                }
            }
            out.set(dx, dy, acc / n.max(1) as f32);
        }
    }
    out
}

pub fn upscale_nearest_rgb(src: &RgbImageU8, scale: usize) -> RgbImageU8 {
    let scale = scale.max(1);
    let mut out = RgbImageU8::new(src.width * scale, src.height * scale);
    for y in 0..out.height {
        for x in 0..out.width {
            out.set(x, y, src.get(x / scale, y / scale));
        }
    }
    out
}

/// Separable box blur with the given radius (used to pre-smooth before
/// gradient operators). Deterministic and edge-clamped.
pub fn box_blur(src: &GrayImage, radius: usize) -> GrayImage {
    if radius == 0 {
        return src.clone();
    }
    let mut tmp = GrayImage::new(src.width, src.height);
    let mut out = GrayImage::new(src.width, src.height);
    let w = src.width as isize;
    let h = src.height as isize;
    let r = radius as isize;
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            let mut n = 0.0;
            for dx in -r..=r {
                let xx = (x + dx).clamp(0, w - 1) as usize;
                acc += src.get(xx, y as usize);
                n += 1.0;
            }
            tmp.set(x as usize, y as usize, acc / n);
        }
    }
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            let mut n = 0.0;
            for dy in -r..=r {
                let yy = (y + dy).clamp(0, h - 1) as usize;
                acc += tmp.get(x as usize, yy);
                n += 1.0;
            }
            out.set(x as usize, y as usize, acc / n);
        }
    }
    out
}

/// Central-difference gradients on the interior; edges replicate the nearest
/// interior difference.
pub fn gradient_central(src: &GrayImage) -> (GrayImage, GrayImage) {
    let w = src.width;
    let h = src.height;
    let mut gx = GrayImage::new(w, h);
    let mut gy = GrayImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            let ym = y.saturating_sub(1);
            let yp = (y + 1).min(h - 1);
            let dx = src.get(xp, y) - src.get(xm, y);
            let dy = src.get(x, yp) - src.get(x, ym);
            gx.set(x, y, dx * 0.5);
            gy.set(x, y, dy * 0.5);
        }
    }
    (gx, gy)
}

/// Sobel gradients, divided by 8 so that the magnitude stays on the intensity
/// scale of the input.
pub fn gradient_sobel(src: &GrayImage) -> (GrayImage, GrayImage) {
    let w = src.width;
    let h = src.height;
    let mut gx = GrayImage::new(w, h);
    let mut gy = GrayImage::new(w, h);
    for y in 0..h {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(h - 1);
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            let a = src.get(xm, ym);
            let b = src.get(x, ym);
            let c = src.get(xp, ym);
            let d = src.get(xm, y);
            let f = src.get(xp, y);
            let g = src.get(xm, yp);
            let hh = src.get(x, yp);
            let i = src.get(xp, yp);
            gx.set(x, y, ((c + 2.0 * f + i) - (a + 2.0 * d + g)) / 8.0);
            gy.set(x, y, ((g + 2.0 * hh + i) - (a + 2.0 * b + c)) / 8.0);
        }
    }
    (gx, gy)
}

pub fn gradient_magnitude(gx: &GrayImage, gy: &GrayImage) -> GrayImage {
    let mut m = GrayImage::new(gx.width, gx.height);
    for i in 0..gx.data.len() {
        m.data[i] = (gx.data[i] * gx.data[i] + gy.data[i] * gy.data[i]).sqrt();
    }
    m
}

/// How much spatial detail a working-scale reduction discards. Recorded so that
/// the cap is visible in every snapshot instead of being an invisible choice.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WorkingScaleLoss {
    pub source_width: usize,
    pub source_height: usize,
    pub working_width: usize,
    pub working_height: usize,
    pub scale: f32,
    pub downsampled: bool,
    pub resolution_loss_ratio: f32,
    pub clamped_by_min_scale: bool,
}

#[derive(Clone, Debug)]
pub struct WorkingFrame {
    pub rgb: RgbImageU8,
    pub gray: GrayImage,
    pub loss: WorkingScaleLoss,
}

/// Build the working-scale frame: the largest reduction that keeps both
/// dimensions inside the configured working cap, never below `min_scale`.
pub fn build_working_frame(img: &RawImage, cfg: &WorkingConfig) -> WorkingFrame {
    let rgb_full = RgbImageU8::from_rgb8(
        img.width as usize,
        img.height as usize,
        img.to_rgb8(),
    );
    let sw = rgb_full.width as f32;
    let sh = rgb_full.height as f32;
    let sx = cfg.max_width as f32 / sw;
    let sy = cfg.max_height as f32 / sh;
    let mut scale = sx.min(sy).min(1.0);
    let mut clamped = false;
    if scale < cfg.min_scale {
        scale = cfg.min_scale;
        clamped = true;
    }
    let dw = ((sw * scale).round() as usize).clamp(8, rgb_full.width);
    let dh = ((sh * scale).round() as usize).clamp(8, rgb_full.height);
    let downsampled = dw != rgb_full.width || dh != rgb_full.height;
    let rgb = if downsampled {
        downsample_box_rgb(&rgb_full, dw, dh)
    } else {
        rgb_full
    };
    let gray = rgb.to_gray();
    let effective = rgb.width as f32 / sw;
    WorkingFrame {
        loss: WorkingScaleLoss {
            source_width: img.width as usize,
            source_height: img.height as usize,
            working_width: rgb.width,
            working_height: rgb.height,
            scale: effective,
            downsampled,
            resolution_loss_ratio: (1.0 - effective * effective).max(0.0),
            clamped_by_min_scale: clamped,
        },
        rgb,
        gray,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downsample_averages_and_is_deterministic() {
        let mut src = RgbImageU8::new(4, 4);
        for y in 0..4 {
            for x in 0..4 {
                let v = (x * 10 + y) as u8;
                src.set(x, y, [v, v, v]);
            }
        }
        let a = downsample_box_rgb(&src, 2, 2);
        let b = downsample_box_rgb(&src, 2, 2);
        assert_eq!(a, b);
        assert_eq!(a.width, 2);
        // top-left block covers (0,0),(1,0),(0,1),(1,1) = 0,10,1,11 -> 5.5 -> 5
        assert_eq!(a.get(0, 0), [5, 5, 5]);
    }

    #[test]
    fn bilinear_rejects_out_of_bounds() {
        let g = GrayImage::filled(4, 4, 1.0);
        assert!(g.sample_bilinear(-0.5, 0.0).is_none());
        assert!(g.sample_bilinear(3.5, 0.0).is_none());
        assert!(g.sample_bilinear(1.5, 1.5).is_some());
    }

    #[test]
    fn bilinear_interpolates_the_midpoint() {
        let mut g = GrayImage::new(2, 1);
        g.set(0, 0, 0.0);
        g.set(1, 0, 1.0);
        assert!((g.sample_bilinear(0.5, 0.0).unwrap() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn lab_conversion_matches_known_values() {
        let white = srgb_to_lab([1.0, 1.0, 1.0]);
        assert!((white[0] - 100.0).abs() < 0.2, "{white:?}");
        let black = srgb_to_lab([0.0, 0.0, 0.0]);
        assert!(black[0].abs() < 0.2);
        let red = srgb_to_lab([1.0, 0.0, 0.0]);
        assert!(red[1] > 60.0, "red should be strongly +a: {red:?}");
    }

    #[test]
    fn sobel_detects_a_vertical_edge() {
        let mut g = GrayImage::new(8, 8);
        for y in 0..8 {
            for x in 0..8 {
                g.set(x, y, if x < 4 { 0.0 } else { 1.0 });
            }
        }
        let (gx, gy) = gradient_sobel(&g);
        assert!(gx.get(3, 4).abs() > 0.4, "gx at the edge: {}", gx.get(3, 4));
        assert!(gy.get(3, 4).abs() < 0.05);
    }

    #[test]
    fn working_frame_respects_the_cap_and_reports_loss() {
        let img = RawImage::from_rgb8(640, 480, vec![128u8; 640 * 480 * 3]);
        let cfg = WorkingConfig {
            max_width: 320,
            max_height: 240,
            min_scale: 0.1,
        };
        let wf = build_working_frame(&img, &cfg);
        assert!(wf.rgb.width <= 320 && wf.rgb.height <= 240);
        assert!(wf.loss.downsampled);
        assert!(wf.loss.resolution_loss_ratio > 0.5);
        assert!(!wf.loss.clamped_by_min_scale);
    }

    #[test]
    fn working_frame_flags_min_scale_clamp() {
        let img = RawImage::from_rgb8(4000, 3000, vec![10u8; 4000 * 3000 * 3]);
        let cfg = WorkingConfig {
            max_width: 320,
            max_height: 240,
            min_scale: 0.5,
        };
        let wf = build_working_frame(&img, &cfg);
        assert!(wf.loss.clamped_by_min_scale);
        assert!(wf.rgb.width > 320);
    }

    #[test]
    fn gray_conversion_is_luma_weighted() {
        let img = RgbImageU8::from_rgb8(2, 1, vec![255, 0, 0, 0, 255, 0]);
        let g = img.to_gray();
        assert!((g.get(0, 0) - 0.299).abs() < 1e-3);
        assert!((g.get(1, 0) - 0.587).abs() < 1e-3);
    }
}
