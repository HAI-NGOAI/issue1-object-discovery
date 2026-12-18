//! Silhouette primitives for Benchmark V2.
//!
//! Every body in the benchmark is a 2-D silhouette with an analytic inside test
//! and an analytic normal, so a frame is a pure function of the scene model:
//! no mesh, no texture asset, no third-party renderer. The primitives are the
//! smallest set that covers the eight registered scenes:
//!
//! * `Ellipse` — a rigid unit or a torso,
//! * `Capsule` — a limb that swings about a pivot,
//! * `Blob` — a body whose outline deforms non-rigidly over time.
//!
//! Coordinates are image pixels at working resolution. A shape is always in the
//! state it should be drawn in for the frame; the scene modules do the
//! projection.

use serde::{Deserialize, Serialize};

/// One radial harmonic of a `Blob` outline: `r(theta) = 1 + sum a_k sin(k
/// theta + phi_k)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Harmonic {
    /// Angular frequency. 1 is a translation of the outline, 2 is an ellipse
    /// wobble, 3 and up are shape detail.
    pub k: u32,
    pub amplitude: f32,
    pub phase: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Ellipse {
        center: [f32; 2],
        radii: [f32; 2],
    },
    Capsule {
        a: [f32; 2],
        b: [f32; 2],
        radius: f32,
    },
    Blob {
        center: [f32; 2],
        radii: [f32; 2],
        harmonics: Vec<Harmonic>,
    },
}

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

fn mul(a: [f32; 2], s: f32) -> [f32; 2] {
    [a[0] * s, a[1] * s]
}

fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn norm(a: [f32; 2]) -> [f32; 2] {
    let l = dot(a, a).sqrt();
    if l <= 1e-9 {
        [0.0, -1.0]
    } else {
        [a[0] / l, a[1] / l]
    }
}

/// Closest point to `p` on the segment `a`–`b`.
fn closest_on_segment(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> [f32; 2] {
    let ab = sub(b, a);
    let denom = dot(ab, ab);
    if denom <= 1e-9 {
        return a;
    }
    let t = (dot(sub(p, a), ab) / denom).clamp(0.0, 1.0);
    add(a, mul(ab, t))
}

impl Shape {
    pub fn center(&self) -> [f32; 2] {
        match self {
            Shape::Ellipse { center, .. } => *center,
            Shape::Capsule { a, b, .. } => mul(add(*a, *b), 0.5),
            Shape::Blob { center, .. } => *center,
        }
    }

    /// Axis-aligned bounds, conservative for a `Blob` because the harmonics can
    /// push the outline outwards by their total amplitude.
    pub fn bounds(&self) -> ([f32; 2], [f32; 2]) {
        match self {
            Shape::Ellipse { center, radii } => (
                [center[0] - radii[0], center[1] - radii[1]],
                [center[0] + radii[0], center[1] + radii[1]],
            ),
            Shape::Capsule { a, b, radius } => (
                [a[0].min(b[0]) - radius, a[1].min(b[1]) - radius],
                [a[0].max(b[0]) + radius, a[1].max(b[1]) + radius],
            ),
            Shape::Blob {
                center,
                radii,
                harmonics,
            } => {
                let swell = 1.0 + harmonics.iter().map(|h| h.amplitude.abs()).sum::<f32>();
                (
                    [center[0] - radii[0] * swell, center[1] - radii[1] * swell],
                    [center[0] + radii[0] * swell, center[1] + radii[1] * swell],
                )
            }
        }
    }

    pub fn contains(&self, p: [f32; 2]) -> bool {
        match self {
            Shape::Ellipse { center, radii } => {
                let dx = (p[0] - center[0]) / radii[0].max(1e-3);
                let dy = (p[1] - center[1]) / radii[1].max(1e-3);
                dx * dx + dy * dy <= 1.0
            }
            Shape::Capsule { a, b, radius } => {
                let q = closest_on_segment(*a, *b, p);
                dot(sub(p, q), sub(p, q)) <= radius * radius
            }
            Shape::Blob {
                center,
                radii,
                harmonics,
            } => {
                let dx = (p[0] - center[0]) / radii[0].max(1e-3);
                let dy = (p[1] - center[1]) / radii[1].max(1e-3);
                let r = (dx * dx + dy * dy).sqrt();
                let theta = dy.atan2(dx);
                let mut limit = 1.0f32;
                for h in harmonics {
                    limit += h.amplitude * (h.k as f32 * theta + h.phase).sin();
                }
                r <= limit.max(0.05)
            }
        }
    }

    /// Outward normal at `p`, used for the diffuse term. For a point outside the
    /// shape the direction is still the outward one, so the shading is
    /// continuous across the boundary.
    pub fn normal(&self, p: [f32; 2]) -> [f32; 2] {
        match self {
            Shape::Ellipse { center, radii } => norm([
                (p[0] - center[0]) / (radii[0] * radii[0]).max(1e-3),
                (p[1] - center[1]) / (radii[1] * radii[1]).max(1e-3),
            ]),
            Shape::Capsule { a, b, radius: _ } => {
                let q = closest_on_segment(*a, *b, p);
                norm(sub(p, q))
            }
            Shape::Blob {
                center,
                radii,
                harmonics: _,
            } => norm([
                (p[0] - center[0]) / (radii[0] * radii[0]).max(1e-3),
                (p[1] - center[1]) / (radii[1] * radii[1]).max(1e-3),
            ]),
        }
    }

    pub fn translated(&self, d: [f32; 2]) -> Shape {
        match self {
            Shape::Ellipse { center, radii } => Shape::Ellipse {
                center: add(*center, d),
                radii: *radii,
            },
            Shape::Capsule { a, b, radius } => Shape::Capsule {
                a: add(*a, d),
                b: add(*b, d),
                radius: *radius,
            },
            Shape::Blob {
                center,
                radii,
                harmonics,
            } => Shape::Blob {
                center: add(*center, d),
                radii: *radii,
                harmonics: harmonics.clone(),
            },
        }
    }

    /// Analytic area, used only for scene-design assertions (never for scoring).
    pub fn area(&self) -> f32 {
        match self {
            Shape::Ellipse { radii, .. } => std::f32::consts::PI * radii[0] * radii[1],
            Shape::Capsule { a, b, radius } => {
                let d = sub(*b, *a);
                let len = dot(d, d).sqrt();
                2.0 * radius * len + std::f32::consts::PI * radius * radius
            }
            Shape::Blob {
                radii, harmonics, ..
            } => {
                // The mean radius of 1 + sum a_k sin(k theta + phi) is 1, and the
                // harmonics add area in quadrature; this is an estimate only.
                let swell = 1.0
                    + 0.5
                        * harmonics
                            .iter()
                            .map(|h| h.amplitude * h.amplitude)
                            .sum::<f32>();
                std::f32::consts::PI * radii[0] * radii[1] * swell
            }
        }
    }
}

/// Run-length encode a 0/1 mask row-major as `[start, length]` pairs and return
/// it with the covered pixel count. The same encoding the v1 scenarios use, so
/// one decoder serves both.
pub fn rle_from_mask(mask: &[u8]) -> (Vec<[u32; 2]>, usize) {
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut area = 0usize;
    while i < mask.len() {
        if mask[i] != 0 {
            let start = i;
            while i < mask.len() && mask[i] != 0 {
                i += 1;
            }
            out.push([start as u32, (i - start) as u32]);
            area += i - start;
        } else {
            i += 1;
        }
    }
    (out, area)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ellipse_inside_and_outside() {
        let s = Shape::Ellipse {
            center: [10.0, 10.0],
            radii: [4.0, 2.0],
        };
        assert!(s.contains([10.0, 10.0]));
        assert!(s.contains([13.9, 10.0]));
        assert!(!s.contains([14.1, 10.0]));
        assert!(!s.contains([10.0, 12.1]));
        let (lo, hi) = s.bounds();
        assert_eq!(lo, [6.0, 8.0]);
        assert_eq!(hi, [14.0, 12.0]);
    }

    #[test]
    fn capsule_covers_the_segment_and_its_radius() {
        let s = Shape::Capsule {
            a: [0.0, 0.0],
            b: [10.0, 0.0],
            radius: 2.0,
        };
        assert!(s.contains([5.0, 1.9]));
        assert!(s.contains([-1.9, 0.0]));
        assert!(!s.contains([5.0, 2.1]));
        assert!(!s.contains([12.1, 0.0]));
        assert!((s.area() - (2.0 * 2.0 * 10.0 + std::f32::consts::PI * 4.0)).abs() < 1e-3);
    }

    #[test]
    fn blob_harmonics_change_the_outline() {
        let flat = Shape::Blob {
            center: [0.0, 0.0],
            radii: [10.0, 10.0],
            harmonics: vec![],
        };
        let wavy = Shape::Blob {
            center: [0.0, 0.0],
            radii: [10.0, 10.0],
            harmonics: vec![Harmonic {
                k: 3,
                amplitude: 0.3,
                phase: 0.0,
            }],
        };
        // Along +x the k=3 harmonic is zero at theta = 0, so both agree there.
        assert_eq!(flat.contains([9.9, 0.0]), wavy.contains([9.9, 0.0]));
        // At theta = pi/6 the harmonic adds 0.3, so the wavy outline reaches
        // further than the flat one: a point just outside the flat ellipse at
        // that angle is inside the wavy one.
        let p = [11.0 * 0.866, 11.0 * 0.5];
        assert!(!flat.contains(p));
        assert!(wavy.contains(p));
    }

    #[test]
    fn translation_preserves_shape() {
        let s = Shape::Ellipse {
            center: [1.0, 2.0],
            radii: [3.0, 4.0],
        };
        let t = s.translated([5.0, -1.0]);
        assert_eq!(t.center(), [6.0, 1.0]);
        assert!(t.contains([6.0, 1.0]));
        assert!(!s.contains([6.0, 1.0]));
    }

    #[test]
    fn rle_roundtrips_against_a_reference_decode() {
        let mut mask = vec![0u8; 12];
        for i in [2usize, 3, 4, 9] {
            mask[i] = 1;
        }
        let (rle, area) = rle_from_mask(&mask);
        assert_eq!(area, 4);
        assert_eq!(rle, vec![[2, 3], [9, 1]]);
        let mut back = vec![0u8; 12];
        for [s, l] in rle {
            for slot in back.iter_mut().skip(s as usize).take(l as usize) {
                *slot = 1;
            }
        }
        assert_eq!(back, mask);
    }
}
