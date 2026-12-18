//! PNG diagnostic overlay.
//!
//! This is a diagnostic image, not a result: region boundaries are coloured by
//! the track that currently owns the region, tracked points are drawn as dots,
//! and coherent residual flow is drawn as arrows. A small bitmap font labels
//! each region with its track number so a reader can match the picture to the
//! JSON.

use crate::motion::residual_flow::ResidualFlowField;
use crate::regions::descriptor::Visibility;
use crate::tracking::track_state::RegionTrackState;
use crate::vision::image_ops::{upscale_nearest_rgb, RgbImageU8};
use crate::vision::optical_flow::FlowField;
use crate::vision::oversegmentation::Segmentation;

pub struct OverlayInput<'a> {
    pub rgb: &'a RgbImageU8,
    pub seg: &'a Segmentation,
    pub flow: Option<&'a FlowField>,
    pub residual: Option<&'a ResidualFlowField>,
    pub tracks: &'a [RegionTrackState],
    pub scale: usize,
    pub flow_scale: f32,
    pub residual_min_px: f32,
}

/// 5x7 digits, one byte per row, bit 4 is the leftmost pixel.
const DIGITS: [[u8; 7]; 10] = [
    [
        0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
    ],
    [
        0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
    ],
    [
        0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
    ],
    [
        0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110,
    ],
    [
        0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
    ],
    [
        0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
    ],
    [
        0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
    ],
    [
        0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
    ],
    [
        0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
    ],
    [
        0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
    ],
];

fn track_color(track_id: u64) -> [u8; 3] {
    // Deterministic, well separated colours.
    let h = (track_id.wrapping_mul(2654435761) >> 8) & 0xFFFF;
    let hue = (h as f32 / 65535.0) * 6.0;
    let sector = hue.floor() as i32 % 6;
    let f = hue - hue.floor();
    let (v, p, q, t) = (
        255.0f32,
        40.0f32,
        40.0f32 + 180.0 * (1.0 - f),
        40.0f32 + 180.0 * f,
    );
    let (r, g, b) = match sector {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [r as u8, g as u8, b as u8]
}

fn set_px(img: &mut RgbImageU8, x: i32, y: i32, c: [u8; 3]) {
    if x < 0 || y < 0 || x >= img.width as i32 || y >= img.height as i32 {
        return;
    }
    img.set(x as usize, y as usize, c);
}

fn draw_line(img: &mut RgbImageU8, x0: f32, y0: f32, x1: f32, y1: f32, c: [u8; 3]) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        set_px(
            img,
            (x0 + dx * t).round() as i32,
            (y0 + dy * t).round() as i32,
            c,
        );
    }
}

fn draw_number(img: &mut RgbImageU8, x0: i32, y0: i32, value: u64, color: [u8; 3], scale: i32) {
    let text = value.to_string();
    let mut cursor = x0;
    for ch in text.chars() {
        if let Some(d) = ch.to_digit(10) {
            let glyph = DIGITS[d as usize];
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..5 {
                    if bits & (1 << (4 - col)) != 0 {
                        for sy in 0..scale {
                            for sx in 0..scale {
                                set_px(
                                    img,
                                    cursor + col * scale + sx,
                                    y0 + row as i32 * scale + sy,
                                    color,
                                );
                            }
                        }
                    }
                }
            }
            cursor += 6 * scale;
        }
    }
}

pub fn render(input: &OverlayInput<'_>) -> RgbImageU8 {
    let scale = input.scale.max(1);
    let mut img = upscale_nearest_rgb(input.rgb, scale);

    // Region boundaries, coloured by the owning track.
    let mut region_track: Vec<Option<u64>> = vec![None; input.seg.region_count];
    for t in input.tracks {
        if let Some(r) = t.region_id {
            if (r as usize) < region_track.len()
                && t.state != crate::tracking::track_state::TrackState::Occluded
            {
                region_track[r as usize] = Some(t.track_id);
            }
        }
    }
    let mut boundary: Vec<[u8; 3]> = vec![[0, 0, 0]; input.seg.region_count];
    for (r, slot) in boundary.iter_mut().enumerate() {
        *slot = match region_track[r] {
            Some(id) => track_color(id),
            None => [255, 255, 255],
        };
    }
    for y in 0..input.seg.height {
        for x in 0..input.seg.width {
            let l = input.seg.label_at(x, y) as usize;
            let mut is_boundary = false;
            if x + 1 < input.seg.width && input.seg.label_at(x + 1, y) as usize != l {
                is_boundary = true;
            }
            if y + 1 < input.seg.height && input.seg.label_at(x, y + 1) as usize != l {
                is_boundary = true;
            }
            if x == 0 || y == 0 || x + 1 == input.seg.width || y + 1 == input.seg.height {
                is_boundary = true;
            }
            if is_boundary {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = x * scale + dx;
                        let py = y * scale + dy;
                        if px < img.width && py < img.height {
                            img.set(px, py, boundary[l]);
                        }
                    }
                }
            }
        }
    }

    // Residual flow arrows for coherent residual motion.
    if let Some(rf) = input.residual {
        for p in &rf.points {
            if p.status != crate::vision::optical_flow::PointStatus::Ok {
                continue;
            }
            if p.magnitude < input.residual_min_px {
                continue;
            }
            let x0 = p.x * scale as f32;
            let y0 = p.y * scale as f32;
            let x1 = x0 + p.residual[0] * input.flow_scale;
            let y1 = y0 + p.residual[1] * input.flow_scale;
            draw_line(&mut img, x0, y0, x1, y1, [255, 235, 40]);
        }
    }

    // Tracked points.
    if let Some(flow) = input.flow {
        for p in &flow.points {
            if p.status != crate::vision::optical_flow::PointStatus::Ok {
                continue;
            }
            let x = (p.x0 * scale as f32).round() as i32;
            let y = (p.y0 * scale as f32).round() as i32;
            set_px(&mut img, x, y, [255, 255, 255]);
        }
    }

    // Track numbers at region centroids.
    let props = crate::regions::proposal::build(input.seg);
    for t in input.tracks {
        if let Some(r) = t.region_id {
            if let Some(p) = props.get(r as usize) {
                if t.state == crate::tracking::track_state::TrackState::Occluded {
                    continue;
                }
                let color = track_color(t.track_id);
                let x = (p.centroid[0] as f32 * scale as f32) as i32;
                let y = (p.centroid[1] as f32 * scale as f32) as i32 - 3;
                draw_number(&mut img, x, y, t.track_id, color, 1);
            }
        }
    }

    // Occluded tracks: draw their last known centroid as a hollow cross.
    for t in input.tracks {
        if t.state == crate::tracking::track_state::TrackState::Occluded {
            if let Some(occ) = &t.occlusion {
                let x = (occ.predicted_centroid[0] as f32 * scale as f32) as i32;
                let y = (occ.predicted_centroid[1] as f32 * scale as f32) as i32;
                let c = track_color(t.track_id);
                draw_line(
                    &mut img,
                    (x - 4) as f32,
                    y as f32,
                    (x + 4) as f32,
                    y as f32,
                    c,
                );
                draw_line(
                    &mut img,
                    x as f32,
                    (y - 4) as f32,
                    x as f32,
                    (y + 4) as f32,
                    c,
                );
            }
        }
    }

    // Visibility legend strip: a thin bar whose colour is the track colour, so
    // the picture can be matched to the JSON without reading pixels.
    let mut cursor = 2usize;
    for t in input.tracks.iter().take(24) {
        let c = match t.state {
            crate::tracking::track_state::TrackState::Active => track_color(t.track_id),
            crate::tracking::track_state::TrackState::Unresolved => [255, 0, 255],
            crate::tracking::track_state::TrackState::Occluded => [90, 90, 90],
            crate::tracking::track_state::TrackState::Split => [0, 200, 255],
            crate::tracking::track_state::TrackState::Merged => [255, 140, 0],
            crate::tracking::track_state::TrackState::Terminated => [40, 40, 40],
        };
        for dy in 0..3 {
            for dx in 0..6 {
                if cursor + dx < img.width && dy < img.height {
                    img.set(cursor + dx, dy, c);
                }
            }
        }
        cursor += 7;
        if cursor + 8 >= img.width {
            break;
        }
    }
    let _ = Visibility::Visible;

    img
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny_input() -> (RgbImageU8, Segmentation) {
        let mut rgb = RgbImageU8::new(16, 12);
        for y in 0..12 {
            for x in 0..16 {
                rgb.set(x, y, [40, 60, 80]);
            }
        }
        let mut labels = vec![0u32; 16 * 12];
        for y in 0..12 {
            for x in 8..16 {
                labels[y * 16 + x] = 1;
            }
        }
        (
            rgb,
            Segmentation {
                width: 16,
                height: 12,
                labels,
                region_count: 2,
            },
        )
    }

    #[test]
    fn overlay_has_the_expected_size_and_draws_boundaries() {
        let (rgb, seg) = tiny_input();
        let img = render(&OverlayInput {
            rgb: &rgb,
            seg: &seg,
            flow: None,
            residual: None,
            tracks: &[],
            scale: 3,
            flow_scale: 4.0,
            residual_min_px: 0.4,
        });
        assert_eq!(img.width, 48);
        assert_eq!(img.height, 36);
        // The boundary between the two regions sits at column 7 (the pixel
        // whose right neighbour carries the other label).
        let c = img.get(7 * 3, 5 * 3);
        assert_ne!(c, [40, 60, 80], "boundary must be visible");
    }

    #[test]
    fn digit_glyphs_are_five_by_seven() {
        for d in DIGITS.iter() {
            assert_eq!(d.len(), 7);
            for row in d.iter() {
                assert!(*row <= 0b11111);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Unit-level diagnostic overlay
// ---------------------------------------------------------------------------

use crate::pipeline::font::{draw_text, wrap};
use crate::units::{HypothesisStatus, UnitAnalysis};

pub struct UnitOverlayInput<'a> {
    pub rgb: &'a RgbImageU8,
    pub seg: &'a Segmentation,
    pub analysis: &'a UnitAnalysis,
    pub scale: usize,
    /// Gaps up to this many working-scale pixels between parts of one unit are
    /// bridged before the contour is traced.
    pub bridge_px: usize,
}

/// Bridge short gaps between mask runs along rows and columns, so a unit whose
/// visible parts are separated by something in front of it becomes one
/// connected set. Gaps longer than `bridge` are left alone: they are the space
/// between units, not a unit with something in front of it.
fn bridge_gaps(mask: &mut [bool], w: usize, h: usize, bridge: usize) {
    let bridge = bridge.max(1);
    for y in 0..h {
        let mut last_end: Option<usize> = None;
        for x in 0..w {
            let i = y * w + x;
            if mask[i] {
                if let Some(end) = last_end {
                    if x > end + 1 && x - end - 1 <= bridge {
                        for k in (end + 1)..x {
                            mask[y * w + k] = true;
                        }
                    }
                }
                last_end = Some(x);
            }
        }
    }
    for x in 0..w {
        let mut last_end: Option<usize> = None;
        for y in 0..h {
            let i = y * w + x;
            if mask[i] {
                if let Some(end) = last_end {
                    if y > end + 1 && y - end - 1 <= bridge {
                        for k in (end + 1)..y {
                            mask[k * w + x] = true;
                        }
                    }
                }
                last_end = Some(y);
            }
        }
    }
}

/// Fill enclosed empty cells: flood the background from the frame border, then
/// any empty cell not reached is a hole inside the unit.
fn fill_holes(mask: &mut [bool], w: usize, h: usize) {
    let mut reachable = vec![false; w * h];
    let mut stack: Vec<usize> = Vec::new();
    for x in 0..w {
        for y in [0usize, h - 1] {
            let i = y * w + x;
            if !mask[i] && !reachable[i] {
                reachable[i] = true;
                stack.push(i);
            }
        }
    }
    for y in 0..h {
        for x in [0usize, w - 1] {
            let i = y * w + x;
            if !mask[i] && !reachable[i] {
                reachable[i] = true;
                stack.push(i);
            }
        }
    }
    while let Some(i) = stack.pop() {
        let x = i % w;
        let y = i / w;
        let push = |j: usize, reachable: &mut Vec<bool>, stack: &mut Vec<usize>| {
            if !mask[j] && !reachable[j] {
                reachable[j] = true;
                stack.push(j);
            }
        };
        if x > 0 {
            push(i - 1, &mut reachable, &mut stack);
        }
        if x + 1 < w {
            push(i + 1, &mut reachable, &mut stack);
        }
        if y > 0 {
            push(i - w, &mut reachable, &mut stack);
        }
        if y + 1 < h {
            push(i + w, &mut reachable, &mut stack);
        }
    }
    for i in 0..w * h {
        if !mask[i] && !reachable[i] {
            mask[i] = true;
        }
    }
}

fn unit_colour(index: usize) -> [u8; 3] {
    const PALETTE: [[u8; 3]; 6] = [
        [0, 255, 170],
        [255, 90, 90],
        [90, 170, 255],
        [255, 220, 60],
        [220, 90, 255],
        [60, 255, 90],
    ];
    PALETTE[index % PALETTE.len()]
}

/// Draw the candidate units themselves: one closed outline per unit over its full
/// region set, a colour-coded legend, and a text panel with the verdict and the
/// alternatives. Units are drawn largest first so smaller ones stay visible.
pub fn render_units(input: &UnitOverlayInput<'_>) -> RgbImageU8 {
    let scale = input.scale.max(1);
    let mut img = upscale_nearest_rgb(input.rgb, scale);
    for b in img.data.iter_mut() {
        *b = (*b as f32 * 0.45) as u8;
    }

    let hypothesis = input
        .analysis
        .hypotheses
        .iter()
        .max_by(|a, b| a.units.len().cmp(&b.units.len()).then(b.id.cmp(&a.id)));

    // Colour per unit, stable by position in the drawn hypothesis.
    let mut unit_colours: Vec<[u8; 3]> = Vec::new();
    if let Some(h) = hypothesis {
        let mut order: Vec<usize> = (0..h.units.len()).collect();
        order.sort_by(|a, b| h.units[*b].area_px.cmp(&h.units[*a].area_px).then(a.cmp(b)));
        for (rank, ui) in order.iter().enumerate() {
            unit_colours.push(unit_colour(*ui));
            let unit = &h.units[*ui];
            let colour = unit_colour(*ui);
            let w = input.seg.width;
            let hgt = input.seg.height;
            let members: std::collections::HashSet<u32> =
                unit.member_regions.iter().copied().collect();
            // 1. union mask of the unit's regions
            let mut mask = vec![false; w * hgt];
            for y in 0..hgt {
                for x in 0..w {
                    if members.contains(&input.seg.label_at(x, y)) {
                        mask[y * w + x] = true;
                    }
                }
            }
            // 2. bridge the gaps where another unit stands in front of this one,
            //    then fill any enclosed hole, so the unit is one connected set.
            bridge_gaps(&mut mask, w, hgt, input.bridge_px);
            fill_holes(&mut mask, w, hgt);
            // 3. one closed contour around that set
            for y in 0..hgt {
                for x in 0..w {
                    let i = y * w + x;
                    if !mask[i] {
                        continue;
                    }
                    let mut edge = false;
                    for (nx, ny) in [
                        (x as isize - 1, y as isize),
                        (x as isize + 1, y as isize),
                        (x as isize, y as isize - 1),
                        (x as isize, y as isize + 1),
                    ] {
                        if nx < 0 || ny < 0 || nx >= w as isize || ny >= hgt as isize {
                            edge = true;
                            continue;
                        }
                        if !mask[ny as usize * w + nx as usize] {
                            edge = true;
                        }
                    }
                    if edge {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                let px = x * scale + dx;
                                let py = y * scale + dy;
                                if px < img.width && py < img.height {
                                    img.set(px, py, colour);
                                }
                            }
                        }
                    }
                }
            }
            let _ = rank;
        }
    }

    // ---- text panel: legend, then verdict, then what is missing ------------
    let mut lines: Vec<(String, [u8; 3])> = Vec::new();
    if let Some(h) = hypothesis {
        for (ui, unit) in h.units.iter().enumerate() {
            lines.push((
                format!(
                    "{}  AREA {}  PX  {} MEMBERS",
                    unit.id,
                    unit.area_px,
                    unit.member_tracks.len()
                ),
                unit_colour(ui),
            ));
        }
    }
    let verdict = match input.analysis.verdict {
        crate::units::Verdict::Resolved => "RESOLVED",
        crate::units::Verdict::Unresolved => "UNRESOLVED",
        crate::units::Verdict::NotAnalysed => "NOT ANALYSED",
    };
    lines.push((format!("S1 VERDICT: {verdict}"), [255, 255, 255]));
    for h in &input.analysis.hypotheses {
        let (mark, colour) = match h.status {
            HypothesisStatus::Selected => ("SELECTED", [0, 255, 170]),
            HypothesisStatus::Unresolved => ("IN PLAY", [255, 210, 60]),
            HypothesisStatus::Rejected => ("REJECTED", [150, 150, 150]),
        };
        lines.push((
            format!(
                "{}  L={:.2}  UNITS={}  {}",
                h.id,
                h.description_length,
                h.units.len(),
                mark
            ),
            colour,
        ));
    }
    if let Some(sel) = &input.analysis.selected {
        lines.push((format!("SELECTED: {sel}"), [0, 255, 170]));
    } else {
        lines.push((
            "SELECTED: NONE - ALTERNATIVES PRESERVED".to_string(),
            [255, 210, 60],
        ));
    }
    for m in input.analysis.missing_to_resolve.iter().take(2) {
        lines.push((format!("MISSING: {m}"), [220, 220, 220]));
    }

    // ---- panel below the frame, sized to the wrapped text ------------------
    let panel_scale = 1.max(scale / 2);
    let line_height = 7 * panel_scale + 3;
    let max_chars = (img.width.saturating_sub(6)) / (6 * panel_scale);
    let mut wrapped: Vec<(String, [u8; 3])> = Vec::new();
    for (text, colour) in lines {
        for piece in wrap(&text, max_chars) {
            wrapped.push((piece, colour));
        }
    }
    let panel_height = wrapped.len() * line_height + 6;
    let frame_height = img.height;
    let mut out = RgbImageU8::new(img.width, frame_height + panel_height);
    for y in 0..frame_height {
        for x in 0..img.width {
            out.set(x, y, img.get(x, y));
        }
    }
    for y in frame_height..frame_height + panel_height {
        for x in 0..img.width {
            out.set(x, y, [12, 12, 14]);
        }
    }
    let mut y = frame_height + 3;
    for (text, colour) in wrapped {
        draw_text(&mut out, 3, y, &text, colour, panel_scale);
        y += line_height;
    }
    let _ = unit_colours;
    out
}
