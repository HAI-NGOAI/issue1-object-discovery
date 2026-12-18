//! Rig validation: is the synthetic translation sweep measuring the tracker, or its own
//! interpolation?
//!
//! The sweep in `flow_diagnostic::synth_sweep` builds its second frame by bilinear-shifting the
//! first, which low-passes it. A tracker matching a sharp frame against a blurred one can report
//! a biased displacement that says nothing about the tracker's accuracy on real (analytic)
//! content. This module measures the same displacements three ways:
//!
//! 1. `integer`: a whole-pixel copy shift, no interpolation at all. Any deviation from the
//!    applied displacement here is a tracker error, not a rig error.
//! 2. `analytic`: the same moving content sampled analytically at t = 0 and t = 1 from a closed
//!    form, so neither frame is a resampled copy of the other.
//! 3. `bilinear`: the t = 0 analytic frame resampled by bilinear interpolation, which is what
//!    `synth_sweep` does.
//!
//! Comparing (2) with (3) at the same applied displacement isolates the rig's own bias.

use crate::experiments::h1::flow_observations::estimate_flow;
use crate::experiments::h1::types::{Frame, H1Config};

#[derive(Debug, Clone, serde::Serialize)]
pub struct RigRow {
    pub kind: String,
    pub applied: [f64; 2],
    pub recovered: [f64; 2],
    pub ratio: [f64; 2],
    pub pixels: usize,
}

/// A closed-form moving texture. Sampling it at two times never resamples one frame from the
/// other, so a pair built this way carries no interpolation bias.
fn analytic_gray(x: f64, y: f64, hf: bool) -> u8 {
    let tau = std::f64::consts::TAU;
    if hf {
        // Near-Nyquist content: 0.4 cycles/px, close to the 0.5 c/px limit of the pixel grid.
        let v = 0.5
            + 0.20 * (tau * (x * 0.40 + y * 0.05)).sin()
            + 0.14 * (tau * (y * 0.38 - x * 0.04)).sin()
            + 0.10 * (tau * (x * 0.21 - y * 0.29)).sin()
            + 0.10 * ((tau * x * 0.011).sin().signum());
        return (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    let v = 0.5
        + 0.22 * (tau * (x * 0.031 + y * 0.017)).sin()
        + 0.16 * (tau * (x * 0.073 - y * 0.041)).sin()
        + 0.10 * (tau * (x * 0.113 + y * 0.087)).sin()
        // Sharp edges, so the tracker has real gradients and not only low-frequency texture.
        + 0.08 * ((tau * x * 0.011).sin().signum())
        + 0.06 * ((tau * y * 0.013).sin().signum());
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn analytic_frame(w: usize, h: usize, t: f64, v: [f64; 2], hf: bool) -> Frame {
    let mut rgb = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let g = analytic_gray(x as f64 - t * v[0], y as f64 - t * v[1], hf);
            let i = (y * w + x) * 3;
            rgb[i] = g;
            rgb[i + 1] = g;
            rgb[i + 2] = g;
        }
    }
    Frame {
        index: 0,
        width: w,
        height: h,
        rgb,
    }
}

fn integer_shift(src: &Frame, dx: i64, dy: i64) -> Frame {
    let (w, h) = (src.width, src.height);
    let mut rgb = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let sx = (x as i64 - dx).clamp(0, w as i64 - 1) as usize;
            let sy = (y as i64 - dy).clamp(0, h as i64 - 1) as usize;
            let si = (sy * w + sx) * 3;
            let di = (y * w + x) * 3;
            rgb[di] = src.rgb[si];
            rgb[di + 1] = src.rgb[si + 1];
            rgb[di + 2] = src.rgb[si + 2];
        }
    }
    Frame {
        index: 0,
        width: w,
        height: h,
        rgb,
    }
}

fn bilinear_shift(src: &Frame, dx: f64, dy: f64) -> Frame {
    let (w, h) = (src.width, src.height);
    let mut rgb = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let sx = x as f64 - dx;
            let sy = y as f64 - dy;
            let x0 = sx.floor() as i64;
            let y0 = sy.floor() as i64;
            let fx = sx - x0 as f64;
            let fy = sy - y0 as f64;
            for k in 0..3 {
                let mut acc = 0.0;
                for (ddx, ddy, wgt) in [
                    (0i64, 0i64, (1.0 - fx) * (1.0 - fy)),
                    (1, 0, fx * (1.0 - fy)),
                    (0, 1, (1.0 - fx) * fy),
                    (1, 1, fx * fy),
                ] {
                    let nx = (x0 + ddx).clamp(0, w as i64 - 1) as usize;
                    let ny = (y0 + ddy).clamp(0, h as i64 - 1) as usize;
                    acc += wgt * src.rgb[(ny * w + nx) * 3 + k] as f64;
                }
                rgb[(y * w + x) * 3 + k] = acc.clamp(0.0, 255.0) as u8;
            }
        }
    }
    Frame {
        index: 0,
        width: w,
        height: h,
        rgb,
    }
}

/// Mean recovered displacement over confident pixels away from the clamped border.
fn mean_flow(a: &Frame, b: &Frame, cfg: &H1Config, margin: usize) -> ([f64; 2], usize) {
    let field = estimate_flow(a, b, cfg);
    let (w, h) = (a.width, a.height);
    let mut su = 0.0;
    let mut sv = 0.0;
    let mut n = 0usize;
    for y in margin..h.saturating_sub(margin) {
        for x in margin..w.saturating_sub(margin) {
            if field.confidence_at(x, y) > 0.0 {
                let [u, v] = field.at(x, y);
                if u.is_finite() && v.is_finite() {
                    su += u as f64;
                    sv += v as f64;
                    n += 1;
                }
            }
        }
    }
    if n == 0 {
        ([f64::NAN, f64::NAN], 0)
    } else {
        ([su / n as f64, sv / n as f64], n)
    }
}

fn row(kind: &str, applied: [f64; 2], rec: [f64; 2], n: usize) -> RigRow {
    RigRow {
        kind: kind.to_string(),
        applied,
        recovered: rec,
        ratio: [
            if applied[0].abs() > 1e-9 {
                rec[0] / applied[0]
            } else {
                f64::NAN
            },
            if applied[1].abs() > 1e-9 {
                rec[1] / applied[1]
            } else {
                f64::NAN
            },
        ],
        pixels: n,
    }
}

/// Y (i) and Y (ii): integer shifts must recover exactly; analytic and bilinear pairs at the same
/// subpixel displacement are compared directly.
pub fn run(_seed: u64, cfg: &H1Config) -> Vec<RigRow> {
    let (w, h) = (cfg.width, cfg.height);
    let margin = 8;
    let mut rows = Vec::new();

    // Y (i): whole-pixel shifts, no interpolation anywhere.
    let base = analytic_frame(w, h, 0.0, [0.0, 0.0], false);
    for d in [[4.0f64, 0.0], [0.0, 4.0], [6.0, 0.0], [0.0, 6.0]] {
        let shifted = integer_shift(&base, d[0] as i64, d[1] as i64);
        let (rec, n) = mean_flow(&base, &shifted, cfg, margin);
        rows.push(row("integer", d, rec, n));
    }

    // Y (ii): the same displacements, analytic pair against bilinear pair.
    for d in [
        [1.6f64, 0.0],
        [0.0, 1.6],
        [1.6, 1.6],
        [2.5, 0.0],
        [4.0, 0.0],
        [6.0, 0.0],
        [4.24, 4.24],
    ] {
        for (hf, tag) in [(false, ""), (true, "-hf")] {
            let a = analytic_frame(w, h, 0.0, [0.0, 0.0], hf);
            let b_analytic = analytic_frame(w, h, 1.0, d, hf);
            let (rec_a, n_a) = mean_flow(&a, &b_analytic, cfg, margin);
            rows.push(row(&format!("analytic{tag}"), d, rec_a, n_a));

            let b_bilinear = bilinear_shift(&a, d[0], d[1]);
            let (rec_b, n_b) = mean_flow(&a, &b_bilinear, cfg, margin);
            rows.push(row(&format!("bilinear{tag}"), d, rec_b, n_b));
        }
    }

    rows
}
