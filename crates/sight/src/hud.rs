//! Pure-Rust crosshair & Panorama HUD readability lab.
//!
//! Parses `.svg` / compiled `.vsvg_c` vector crosshairs (`<circle>`, `<rect>`, `<line>`, `<polygon>`,
//! `<path>`), rasterizes them across dynamic combat states (idle, spread/bloom, ADS, hitmarker, reload),
//! composites them over standardized Deadlock environment plates, and measures objective readability
//! metrics (WCAG contrast ratio, center-pixel symmetry, head-circle obscuration, and worst-case plate).

use std::f32::consts::PI;

/// Maximum raster canvas dimension (guards against hostile SVG `width`/`height` OOM).
const MAX_CANVAS: usize = 512;
/// Maximum primitives parsed from a single SVG (guards against adversarial element bombs).
const MAX_PRIMITIVES: usize = 2048;

/// Dynamic crosshair state simulated during QA evaluation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CrosshairState {
    Idle,
    /// Outward bloom / movement spread in pixels.
    Spread(f32),
    /// ADS / zoom scale factor (e.g. `0.75`).
    Ads(f32),
    /// Hitmarker flash overlay.
    Hitmarker,
    /// Reload progress ring `[0.0, 1.0]`.
    Reload(f32),
}

impl CrosshairState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Spread(_) => "spread",
            Self::Ads(_) => "ads",
            Self::Hitmarker => "hitmarker",
            Self::Reload(_) => "reload",
        }
    }
}

/// Standardized Deadlock visual environment background plate (sRGB).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnvPlate {
    pub name: &'static str,
    pub rgb: [u8; 3],
}

/// Eight representative Deadlock environments from bright skyboxes to neon VFX flashes.
pub const DEADLOCK_PLATES: &[EnvPlate] = &[
    EnvPlate { name: "bright_skybox", rgb: [228, 236, 245] },
    EnvPlate { name: "dark_alley", rgb: [20, 22, 28] },
    EnvPlate { name: "midtown_brick", rgb: [132, 86, 68] },
    EnvPlate { name: "muzzle_flash_orange", rgb: [255, 168, 52] },
    EnvPlate { name: "ability_cyan", rgb: [64, 224, 245] },
    EnvPlate { name: "ability_purple", rgb: [164, 72, 238] },
    EnvPlate { name: "enemy_silhouette", rgb: [188, 54, 58] },
    EnvPlate { name: "heal_green", rgb: [74, 214, 118] },
];

/// Objective readability metrics on one environment plate.
#[derive(Debug, Clone, PartialEq)]
pub struct PlateMetrics {
    pub plate: String,
    pub plate_rgb: [u8; 3],
    /// Mean WCAG 2.1 contrast ratio (`1.0..=21.0`) of visible crosshair pixels against the plate.
    pub mean_contrast: f32,
    /// 10th-percentile (worst-decile) WCAG contrast ratio of visible crosshair pixels.
    pub p10_contrast: f32,
    /// Fraction of pixels in the reticle with WCAG contrast `< 3.0`.
    pub low_contrast_share: f32,
}

/// Complete QA report for one crosshair rasterized in one state.
#[derive(Debug, Clone, PartialEq)]
pub struct CrosshairReport {
    pub width: usize,
    pub height: usize,
    pub state: &'static str,
    pub primitive_count: usize,
    pub visible_pixels: usize,
    /// True when the crosshair's alpha centroid is within `0.5 px` of the exact canvas center.
    pub center_symmetric: bool,
    /// `(dx, dy)` pixel offset of alpha centroid from `(width/2, height/2)`.
    pub center_offset_px: (f32, f32),
    /// Fraction of a 12px-diameter head circle at center covered by opaque (`alpha >= 0.5`) reticle pixels.
    pub head_obscuration_12px: f32,
    /// Fraction of a 24px-diameter head circle at center covered by opaque (`alpha >= 0.5`) reticle pixels.
    pub head_obscuration_24px: f32,
    /// Name of the plate with the lowest mean WCAG contrast.
    pub worst_plate: String,
    pub min_plate_contrast: f32,
    pub plates: Vec<PlateMetrics>,
}

#[derive(Debug, Clone, Copy)]
struct Rgba {
    r: u8,
    g: u8,
    b: u8,
    a: f32,
}

#[derive(Debug, Clone)]
enum Prim {
    Circle { cx: f32, cy: f32, r: f32, fill: Option<Rgba>, stroke: Option<Rgba>, sw: f32 },
    Rect { x: f32, y: f32, w: f32, h: f32, fill: Option<Rgba>, stroke: Option<Rgba>, sw: f32 },
    Line { x1: f32, y1: f32, x2: f32, y2: f32, stroke: Option<Rgba>, sw: f32 },
    Polyline { pts: Vec<(f32, f32)>, closed: bool, fill: Option<Rgba>, stroke: Option<Rgba>, sw: f32 },
}

/// Parsed vector crosshair ready for multi-state rasterization.
#[derive(Debug, Clone)]
pub struct CrosshairSvg {
    pub view_x: f32,
    pub view_y: f32,
    pub view_w: f32,
    pub view_h: f32,
    prims: Vec<Prim>,
}

impl CrosshairSvg {
    /// Parse either raw `.svg` bytes or a compiled Source 2 `.vsvg_c` resource.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let raw = lint::svg::text(bytes).unwrap_or(bytes);
        let text = std::str::from_utf8(raw).ok()?;
        if !text.to_ascii_lowercase().contains("<svg") {
            return None;
        }
        let mut view_x = 0.0_f32;
        let mut view_y = 0.0_f32;
        let mut view_w = 64.0_f32;
        let mut view_h = 64.0_f32;
        let mut prims = Vec::new();

        let mut i = 0;
        let b = text.as_bytes();
        while i < b.len() {
            let Some(lt) = text[i..].find('<') else { break };
            let start = i + lt + 1;
            if start >= b.len() {
                break;
            }
            if text[start..].starts_with("!--") {
                if let Some(end) = text[start..].find("-->") {
                    i = start + end + 3;
                    continue;
                } else {
                    break;
                }
            }
            let Some(gt) = find_tag_end(&text[start..]) else { break };
            let tag_str = text[start..start + gt].trim();
            i = start + gt + 1;

            if tag_str.starts_with('/') || tag_str.starts_with('?') || tag_str.starts_with('!') {
                continue;
            }
            let name_end = tag_str.find(|c: char| c.is_ascii_whitespace() || c == '/').unwrap_or(tag_str.len());
            let tag = &tag_str[..name_end];
            let attrs = parse_attrs(&tag_str[name_end..]);

            if tag.eq_ignore_ascii_case("svg") {
                if let Some(vb) = attrs.get("viewbox") {
                    let nums = parse_numbers(vb);
                    if nums.len() >= 4 && nums[2] > 0.0 && nums[3] > 0.0 {
                        view_x = nums[0];
                        view_y = nums[1];
                        view_w = nums[2];
                        view_h = nums[3];
                    }
                } else {
                    if let Some(w) = attrs.get("width").and_then(|s| parse_len(s)).filter(|&v| v > 0.0) {
                        view_w = w;
                    }
                    if let Some(h) = attrs.get("height").and_then(|s| parse_len(s)).filter(|&v| v > 0.0) {
                        view_h = h;
                    }
                }
                continue;
            }

            if prims.len() >= MAX_PRIMITIVES {
                break;
            }

            let base_op = attrs.get("opacity").and_then(|s| s.parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(1.0).clamp(0.0, 1.0);
            let fill_op = attrs.get("fill-opacity").and_then(|s| s.parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(1.0).clamp(0.0, 1.0);
            let stroke_op = attrs.get("stroke-opacity").and_then(|s| s.parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(1.0).clamp(0.0, 1.0);
            let sw = attrs.get("stroke-width").and_then(|s| parse_len(s)).unwrap_or(1.0).clamp(0.0, 64.0);
            let fill = match attrs.get("fill") {
                Some(s) => parse_color(s, base_op * fill_op),
                None => {
                    if tag.eq_ignore_ascii_case("line") {
                        None
                    } else {
                        Some(Rgba { r: 255, g: 255, b: 255, a: base_op * fill_op })
                    }
                }
            };
            let stroke = attrs.get("stroke").and_then(|s| parse_color(s, base_op * stroke_op));

            if tag.eq_ignore_ascii_case("circle") {
                let cx = attrs.get("cx").and_then(|s| parse_len(s)).unwrap_or(0.0);
                let cy = attrs.get("cy").and_then(|s| parse_len(s)).unwrap_or(0.0);
                let r = attrs.get("r").and_then(|s| parse_len(s)).unwrap_or(0.0);
                if r > 0.0 {
                    prims.push(Prim::Circle { cx, cy, r, fill, stroke, sw });
                }
            } else if tag.eq_ignore_ascii_case("rect") {
                let x = attrs.get("x").and_then(|s| parse_len(s)).unwrap_or(0.0);
                let y = attrs.get("y").and_then(|s| parse_len(s)).unwrap_or(0.0);
                let w = attrs.get("width").and_then(|s| parse_len(s)).unwrap_or(0.0);
                let h = attrs.get("height").and_then(|s| parse_len(s)).unwrap_or(0.0);
                if w > 0.0 && h > 0.0 {
                    prims.push(Prim::Rect { x, y, w, h, fill, stroke, sw });
                }
            } else if tag.eq_ignore_ascii_case("line") {
                let x1 = attrs.get("x1").and_then(|s| parse_len(s)).unwrap_or(0.0);
                let y1 = attrs.get("y1").and_then(|s| parse_len(s)).unwrap_or(0.0);
                let x2 = attrs.get("x2").and_then(|s| parse_len(s)).unwrap_or(0.0);
                let y2 = attrs.get("y2").and_then(|s| parse_len(s)).unwrap_or(0.0);
                prims.push(Prim::Line { x1, y1, x2, y2, stroke, sw });
            } else if tag.eq_ignore_ascii_case("polygon") || tag.eq_ignore_ascii_case("polyline") {
                if let Some(pstr) = attrs.get("points") {
                    let nums = parse_numbers(pstr);
                    let mut pts = Vec::new();
                    for chunk in nums.as_chunks::<2>().0 {
                        pts.push((chunk[0], chunk[1]));
                    }
                    if pts.len() >= 2 {
                        prims.push(Prim::Polyline {
                            pts,
                            closed: tag.eq_ignore_ascii_case("polygon"),
                            fill,
                            stroke,
                            sw,
                        });
                    }
                }
            } else if tag.eq_ignore_ascii_case("path") {
                if let Some(d) = attrs.get("d") {
                    for (pts, closed) in parse_path_subpaths(d) {
                        if pts.len() >= 2 && prims.len() < MAX_PRIMITIVES {
                            prims.push(Prim::Polyline { pts, closed, fill, stroke, sw });
                        }
                    }
                }
            }
        }

        Some(Self { view_x, view_y, view_w, view_h, prims })
    }

    pub fn primitive_count(&self) -> usize {
        self.prims.len()
    }

    /// Rasterize this crosshair into an RGBA8 buffer (`w * h * 4` bytes) in the requested [`CrosshairState`].
    pub fn rasterize(&self, width: usize, height: usize, state: CrosshairState) -> Vec<u8> {
        let w = width.clamp(8, MAX_CANVAS);
        let h = height.clamp(8, MAX_CANVAS);
        let mut buf = vec![0u8; w * h * 4];
        let (scale_mul, spread_px) = match state {
            CrosshairState::Idle => (1.0_f32, 0.0_f32),
            CrosshairState::Spread(px) => (1.0, if px.is_finite() { px.clamp(0.0, 48.0) } else { 0.0 }),
            CrosshairState::Ads(s) => (if s.is_finite() { s.clamp(0.25, 2.0) } else { 0.75 }, 0.0),
            CrosshairState::Hitmarker => (1.0, 0.0),
            CrosshairState::Reload(_) => (1.0, 0.0),
        };
        let sx = (w as f32 / self.view_w.max(1e-3)) * scale_mul;
        let sy = (h as f32 / self.view_h.max(1e-3)) * scale_mul;
        let cx_v = self.view_x + self.view_w * 0.5;
        let cy_v = self.view_y + self.view_h * 0.5;
        let cx_c = w as f32 * 0.5;
        let cy_c = h as f32 * 0.5;

        let map_pt = |x: f32, y: f32, extra_spread: (f32, f32)| -> (f32, f32) {
            let dx = (x - cx_v) * sx + extra_spread.0;
            let dy = (y - cy_v) * sy + extra_spread.1;
            (cx_c + dx, cy_c + dy)
        };

        let spread_dir = |x: f32, y: f32| -> (f32, f32) {
            if spread_px <= 0.0 {
                return (0.0, 0.0);
            }
            let dx = x - cx_v;
            let dy = y - cy_v;
            let len = (dx * dx + dy * dy).sqrt();
            if len > 1e-3 {
                (spread_px * dx / len, spread_px * dy / len)
            } else {
                (0.0, 0.0)
            }
        };

        for prim in &self.prims {
            match prim {
                Prim::Circle { cx, cy, r, fill, stroke, sw } => {
                    let sp = spread_dir(*cx, *cy);
                    let (px, py) = map_pt(*cx, *cy, sp);
                    let rr = (*r) * 0.5 * (sx + sy);
                    let swp = (*sw) * 0.5 * (sx + sy);
                    draw_circle(&mut buf, w, h, px, py, rr, *fill, *stroke, swp);
                }
                Prim::Rect { x, y, w: rw, h: rh, fill, stroke, sw } => {
                    let sp = spread_dir(*x + *rw * 0.5, *y + *rh * 0.5);
                    let (x0, y0) = map_pt(*x, *y, sp);
                    let (x1, y1) = map_pt(*x + *rw, *y + *rh, sp);
                    let swp = (*sw) * 0.5 * (sx + sy);
                    draw_rect(&mut buf, w, h, x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1), *fill, *stroke, swp);
                }
                Prim::Line { x1, y1, x2, y2, stroke, sw } => {
                    if let Some(col) = *stroke {
                        let sp = spread_dir(0.5 * (*x1 + *x2), 0.5 * (*y1 + *y2));
                        let (ax, ay) = map_pt(*x1, *y1, sp);
                        let (bx, by) = map_pt(*x2, *y2, sp);
                        let swp = ((*sw) * 0.5 * (sx + sy)).max(1.0);
                        draw_segment(&mut buf, w, h, ax, ay, bx, by, col, swp);
                    }
                }
                Prim::Polyline { pts, closed, fill, stroke, sw } => {
                    let (mx, my) = pts.iter().fold((0.0_f32, 0.0_f32), |acc, &(x, y)| (acc.0 + x, acc.1 + y));
                    let inv = 1.0 / (pts.len().max(1) as f32);
                    let sp = spread_dir(mx * inv, my * inv);
                    let mapped: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| map_pt(x, y, sp)).collect();
                    if *closed {
                        if let Some(col) = *fill {
                            fill_polygon(&mut buf, w, h, &mapped, col);
                        }
                    }
                    if let Some(col) = *stroke {
                        let swp = ((*sw) * 0.5 * (sx + sy)).max(1.0);
                        for pair in mapped.windows(2) {
                            draw_segment(&mut buf, w, h, pair[0].0, pair[0].1, pair[1].0, pair[1].1, col, swp);
                        }
                        if *closed && mapped.len() >= 2 {
                            let last = mapped[mapped.len() - 1];
                            let first = mapped[0];
                            draw_segment(&mut buf, w, h, last.0, last.1, first.0, first.1, col, swp);
                        }
                    }
                }
            }
        }

        // Dynamic state overlays
        match state {
            CrosshairState::Hitmarker => {
                let col = Rgba { r: 255, g: 82, b: 82, a: 0.95 };
                let r0 = (w.min(h) as f32 * 0.12).max(4.0);
                let r1 = (w.min(h) as f32 * 0.28).max(10.0);
                for (dx, dy) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                    draw_segment(&mut buf, w, h, cx_c + dx * r0, cy_c + dy * r0, cx_c + dx * r1, cy_c + dy * r1, col, 1.5);
                }
            }
            CrosshairState::Reload(frac) => {
                let f = if frac.is_finite() { frac.clamp(0.0, 1.0) } else { 0.5 };
                let col = Rgba { r: 245, g: 245, b: 245, a: 0.9 };
                let r = (w.min(h) as f32 * 0.34).max(8.0);
                let steps = 48usize;
                let max_step = ((steps as f32) * f).round() as usize;
                for s in 0..max_step {
                    let a0 = -PI * 0.5 + (s as f32 / steps as f32) * 2.0 * PI;
                    let a1 = -PI * 0.5 + ((s + 1) as f32 / steps as f32) * 2.0 * PI;
                    draw_segment(&mut buf, w, h, cx_c + r * a0.cos(), cy_c + r * a0.sin(), cx_c + r * a1.cos(), cy_c + r * a1.sin(), col, 2.0);
                }
            }
            _ => {}
        }

        buf
    }

    /// Evaluate objective readability metrics across all [`DEADLOCK_PLATES`].
    pub fn evaluate(&self, width: usize, height: usize, state: CrosshairState) -> CrosshairReport {
        let w = width.clamp(8, MAX_CANVAS);
        let h = height.clamp(8, MAX_CANVAS);
        let rgba = self.rasterize(w, h, state);
        evaluate_rgba(&rgba, w, h, state, self.prims.len(), DEADLOCK_PLATES)
    }

    /// Render a contact sheet PNG (`plates.len()` columns × `states.len()` rows) via `geom::image::encode_png`.
    pub fn render_contact_sheet(&self, cell: usize, states: &[CrosshairState], plates: &[EnvPlate]) -> Vec<u8> {
        if states.is_empty() || plates.is_empty() {
            return Vec::new();
        }
        let states = &states[..states.len().min(16)];
        let plates = &plates[..plates.len().min(32)];
        let c = cell.clamp(16, 128);
        let cols = plates.len();
        let rows = states.len();
        let Some(total_w) = c.checked_mul(cols) else { return Vec::new() };
        let Some(total_h) = c.checked_mul(rows) else { return Vec::new() };
        let Some(bytes) = total_w.checked_mul(total_h).and_then(|n| n.checked_mul(4)) else { return Vec::new() };
        let mut sheet = vec![0u8; bytes];

        for (r_idx, &st) in states.iter().enumerate() {
            let fg = self.rasterize(c, c, st);
            for (c_idx, plate) in plates.iter().enumerate() {
                for y in 0..c {
                    for x in 0..c {
                        let fi = (y * c + x) * 4;
                        let a = fg[fi + 3] as f32 / 255.0;
                        let out_x = c_idx * c + x;
                        let out_y = r_idx * c + y;
                        let oi = (out_y * total_w + out_x) * 4;
                        for ch in 0..3 {
                            let v = fg[fi + ch] as f32 * a + plate.rgb[ch] as f32 * (1.0 - a);
                            sheet[oi + ch] = v.round().clamp(0.0, 255.0) as u8;
                        }
                        sheet[oi + 3] = 255;
                    }
                }
            }
        }
        geom::image::encode_png(total_w, total_h, &sheet)
    }
}

/// Evaluate readability metrics on any already-rasterized RGBA8 crosshair/HUD image.
pub fn evaluate_rgba(
    rgba: &[u8],
    width: usize,
    height: usize,
    state: CrosshairState,
    primitive_count: usize,
    plates: &[EnvPlate],
) -> CrosshairReport {
    let cx = width as f32 * 0.5;
    let cy = height as f32 * 0.5;
    let mut visible_pixels = 0usize;
    let mut sum_a = 0.0_f32;
    let mut sum_x = 0.0_f32;
    let mut sum_y = 0.0_f32;
    let mut head12_total = 0usize;
    let mut head12_cov = 0usize;
    let mut head24_total = 0usize;
    let mut head24_cov = 0usize;

    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) * 4;
            if idx + 3 >= rgba.len() {
                continue;
            }
            let a = rgba[idx + 3] as f32 / 255.0;
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let d2 = (px - cx) * (px - cx) + (py - cy) * (py - cy);
            if d2 <= 36.0 {
                head12_total += 1;
                if a >= 0.5 {
                    head12_cov += 1;
                }
            }
            if d2 <= 144.0 {
                head24_total += 1;
                if a >= 0.5 {
                    head24_cov += 1;
                }
            }
            if a >= 0.1 {
                visible_pixels += 1;
                sum_a += a;
                sum_x += px * a;
                sum_y += py * a;
            }
        }
    }

    let (dx, dy) = if sum_a > 1e-4 {
        (sum_x / sum_a - cx, sum_y / sum_a - cy)
    } else {
        (0.0, 0.0)
    };
    let center_symmetric = dx.abs() <= 0.5 && dy.abs() <= 0.5;

    let mut plate_metrics = Vec::with_capacity(plates.len());
    let mut worst_plate = String::new();
    let mut min_plate_contrast = f32::INFINITY;

    for plate in plates {
        let bg_l = rel_luminance(plate.rgb);
        let mut ratios = Vec::with_capacity(visible_pixels);
        for y in 0..height {
            for x in 0..width {
                let idx = (y * width + x) * 4;
                if idx + 3 >= rgba.len() {
                    continue;
                }
                let a = rgba[idx + 3] as f32 / 255.0;
                if a < 0.1 {
                    continue;
                }
                let comp = [
                    (rgba[idx] as f32 * a + plate.rgb[0] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8,
                    (rgba[idx + 1] as f32 * a + plate.rgb[1] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8,
                    (rgba[idx + 2] as f32 * a + plate.rgb[2] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8,
                ];
                let fg_l = rel_luminance(comp);
                let cr = wcag_contrast(fg_l, bg_l);
                ratios.push(cr);
            }
        }
        let (mean_c, p10_c, low_share) = if ratios.is_empty() {
            (1.0, 1.0, 1.0)
        } else {
            ratios.sort_by(|a, b| a.total_cmp(b));
            let mean = ratios.iter().sum::<f32>() / ratios.len() as f32;
            let p10 = ratios[ratios.len() / 10];
            let low = ratios.iter().filter(|&&r| r < 3.0).count() as f32 / ratios.len() as f32;
            (mean, p10, low)
        };
        if mean_c < min_plate_contrast {
            min_plate_contrast = mean_c;
            worst_plate = plate.name.to_string();
        }
        plate_metrics.push(PlateMetrics {
            plate: plate.name.to_string(),
            plate_rgb: plate.rgb,
            mean_contrast: mean_c,
            p10_contrast: p10_c,
            low_contrast_share: low_share,
        });
    }
    if !min_plate_contrast.is_finite() {
        min_plate_contrast = 1.0;
    }

    CrosshairReport {
        width,
        height,
        state: state.label(),
        primitive_count,
        visible_pixels,
        center_symmetric,
        center_offset_px: (dx, dy),
        head_obscuration_12px: if head12_total > 0 { head12_cov as f32 / head12_total as f32 } else { 0.0 },
        head_obscuration_24px: if head24_total > 0 { head24_cov as f32 / head24_total as f32 } else { 0.0 },
        worst_plate,
        min_plate_contrast,
        plates: plate_metrics,
    }
}

fn srgb_to_linear(c: u8) -> f32 {
    let v = c as f32 / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn rel_luminance(rgb: [u8; 3]) -> f32 {
    0.2126 * srgb_to_linear(rgb[0]) + 0.7152 * srgb_to_linear(rgb[1]) + 0.0722 * srgb_to_linear(rgb[2])
}

/// WCAG 2.1 contrast ratio in `[1.0, 21.0]`.
pub fn wcag_contrast(l1: f32, l2: f32) -> f32 {
    let hi = l1.max(l2);
    let lo = l1.min(l2);
    (hi + 0.05) / (lo + 0.05)
}

fn blend_px(buf: &mut [u8], w: usize, h: usize, x: i32, y: i32, col: Rgba, cov: f32) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
        return;
    }
    if !col.a.is_finite() || !cov.is_finite() {
        return;
    }
    let a = (col.a * cov).clamp(0.0, 1.0);
    if !a.is_finite() || a <= 1e-4 {
        return;
    }
    let idx = (y as usize * w + x as usize) * 4;
    let dst_a = buf[idx + 3] as f32 / 255.0;
    let out_a = a + dst_a * (1.0 - a);
    if !out_a.is_finite() || out_a <= 1e-5 {
        return;
    }
    let src = [col.r as f32, col.g as f32, col.b as f32];
    for ch in 0..3 {
        let dst = buf[idx + ch] as f32;
        let out_c = (src[ch] * a + dst * dst_a * (1.0 - a)) / out_a;
        buf[idx + ch] = out_c.round().clamp(0.0, 255.0) as u8;
    }
    buf[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

fn draw_circle(buf: &mut [u8], w: usize, h: usize, cx: f32, cy: f32, r: f32, fill: Option<Rgba>, stroke: Option<Rgba>, sw: f32) {
    if !cx.is_finite() || !cy.is_finite() || !r.is_finite() || !sw.is_finite() || r <= 0.0 || r > 4096.0 {
        return;
    }
    let pad = r + sw * 0.5 + 2.0;
    let x0 = (cx - pad).floor().max(0.0) as i32;
    let y0 = (cy - pad).floor().max(0.0) as i32;
    let x1 = (cx + pad).ceil().min((w as f32) - 1.0) as i32;
    let y1 = (cy + pad).ceil().min((h as f32) - 1.0) as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            if let Some(col) = fill {
                let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                blend_px(buf, w, h, x, y, col, cov);
            }
            if let Some(col) = stroke {
                if sw > 0.0 {
                    let ring = (d - r).abs();
                    let cov = (sw * 0.5 + 0.5 - ring).clamp(0.0, 1.0);
                    blend_px(buf, w, h, x, y, col, cov);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rect(buf: &mut [u8], w: usize, h: usize, x0: f32, y0: f32, x1: f32, y1: f32, fill: Option<Rgba>, stroke: Option<Rgba>, sw: f32) {
    if let Some(col) = fill {
        let ix0 = x0.floor().max(0.0) as i32;
        let iy0 = y0.floor().max(0.0) as i32;
        let ix1 = x1.ceil().min((w as f32) - 1.0) as i32;
        let iy1 = y1.ceil().min((h as f32) - 1.0) as i32;
        for y in iy0..=iy1 {
            for x in ix0..=ix1 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                if (x0..=x1).contains(&px) && (y0..=y1).contains(&py) {
                    blend_px(buf, w, h, x, y, col, 1.0);
                }
            }
        }
    }
    if let Some(col) = stroke {
        if sw > 0.0 {
            let swp = sw.max(1.0);
            draw_segment(buf, w, h, x0, y0, x1, y0, col, swp);
            draw_segment(buf, w, h, x1, y0, x1, y1, col, swp);
            draw_segment(buf, w, h, x1, y1, x0, y1, col, swp);
            draw_segment(buf, w, h, x0, y1, x0, y0, col, swp);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_segment(buf: &mut [u8], w: usize, h: usize, ax: f32, ay: f32, bx: f32, by: f32, col: Rgba, sw: f32) {
    if !ax.is_finite() || !ay.is_finite() || !bx.is_finite() || !by.is_finite() || !sw.is_finite() {
        return;
    }
    let half = (sw * 0.5).max(0.5);
    let min_x = (ax.min(bx) - half - 1.0).floor().max(0.0) as i32;
    let min_y = (ay.min(by) - half - 1.0).floor().max(0.0) as i32;
    let max_x = (ax.max(bx) + half + 1.0).ceil().min((w as f32) - 1.0) as i32;
    let max_y = (ay.max(by) + half + 1.0).ceil().min((h as f32) - 1.0) as i32;
    let vx = bx - ax;
    let vy = by - ay;
    let len2 = vx * vx + vy * vy;
    if !len2.is_finite() { return; }
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let t = if len2 > 1e-6 { ((px - ax) * vx + (py - ay) * vy) / len2 } else { 0.0 }.clamp(0.0, 1.0);
            let dx = px - (ax + t * vx);
            let dy = py - (ay + t * vy);
            let d = (dx * dx + dy * dy).sqrt();
            let cov = (half + 0.5 - d).clamp(0.0, 1.0);
            blend_px(buf, w, h, x, y, col, cov);
        }
    }
}

fn fill_polygon(buf: &mut [u8], w: usize, h: usize, pts: &[(f32, f32)], col: Rgba) {
    if pts.len() < 3 || pts.iter().any(|(x, y)| !x.is_finite() || !y.is_finite()) {
        return;
    }
    let min_x = pts.iter().map(|p| p.0).fold(f32::INFINITY, f32::min).floor().max(0.0) as i32;
    let min_y = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min).floor().max(0.0) as i32;
    let max_x = pts.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max).ceil().min((w as f32) - 1.0) as i32;
    let max_y = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max).ceil().min((h as f32) - 1.0) as i32;
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let mut inside = false;
            let mut j = pts.len() - 1;
            for i in 0..pts.len() {
                let (xi, yi) = pts[i];
                let (xj, yj) = pts[j];
                if ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi) + xi) {
                    inside = !inside;
                }
                j = i;
            }
            if inside {
                blend_px(buf, w, h, x, y, col, 1.0);
            }
        }
    }
}

fn find_tag_end(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut quote: Option<u8> = None;
    for (idx, &c) in b.iter().enumerate() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == b'"' || c == b'\'' => quote = Some(c),
            None if c == b'>' => return Some(idx),
            _ => {}
        }
    }
    None
}

fn parse_attrs(s: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let k_start = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'/' {
            i += 1;
        }
        let key = s[k_start..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            continue;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let quote = b[i];
        if quote == b'"' || quote == b'\'' {
            i += 1;
            let v_start = i;
            while i < b.len() && b[i] != quote {
                i += 1;
            }
            if !key.is_empty() {
                map.insert(key, s[v_start..i].to_string());
            }
            if i < b.len() {
                i += 1;
            }
        }
    }
    map
}

fn parse_len(s: &str) -> Option<f32> {
    let trimmed = s.trim().trim_end_matches("px").trim_end_matches("pt").trim_end_matches("rem").trim_end_matches("em").trim_end_matches("cm").trim_end_matches("mm").trim_end_matches("in").trim_end_matches('%').trim();
    trimmed.parse::<f32>().ok().filter(|v| v.is_finite())
}

fn parse_numbers(s: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && out.len() < 4096 {
        let c = bytes[i] as char;
        if c.is_ascii_digit() || (c == '.' && !cur.contains('.') && !cur.contains('e') && !cur.contains('E')) || ((c == '-' || c == '+') && (cur.is_empty() || cur.ends_with('e') || cur.ends_with('E'))) || ((c == 'e' || c == 'E') && !cur.is_empty() && !cur.contains('e') && !cur.contains('E')) {
            cur.push(c);
            i += 1;
        } else {
            if !cur.is_empty() {
                if let Ok(v) = cur.parse::<f32>() {
                    if v.is_finite() {
                        out.push(v);
                    }
                }
                cur.clear();
            }
            if c == '-' || c == '+' || c == '.' {
                cur.push(c);
            }
            i += 1;
        }
    }
    if !cur.is_empty() {
        if let Ok(v) = cur.parse::<f32>() {
            if v.is_finite() {
                out.push(v);
            }
        }
    }
    out
}

fn parse_color(s: &str, alpha: f32) -> Option<Rgba> {
    let low = s.trim().to_ascii_lowercase();
    if low == "none" || low == "transparent" || low.is_empty() {
        return None;
    }
    let a = if alpha.is_finite() { alpha.clamp(0.0, 1.0) } else { 1.0 };
    if let Some(hex) = low.strip_prefix('#') {
        let b = hex.as_bytes();
        let hex_u8 = |hi: u8, lo: u8| -> Option<u8> {
            let d = |c: u8| match c {
                b'0'..=b'9' => Some(c - b'0'),
                b'a'..=b'f' => Some(c - b'a' + 10),
                _ => None,
            };
            Some(d(hi)? * 16 + d(lo)?)
        };
        return match b.len() {
            3 => Some(Rgba { r: hex_u8(b[0], b[0])?, g: hex_u8(b[1], b[1])?, b: hex_u8(b[2], b[2])?, a }),
            6 => Some(Rgba { r: hex_u8(b[0], b[1])?, g: hex_u8(b[2], b[3])?, b: hex_u8(b[4], b[5])?, a }),
            8 => {
                let ha = hex_u8(b[6], b[7])? as f32 / 255.0;
                Some(Rgba { r: hex_u8(b[0], b[1])?, g: hex_u8(b[2], b[3])?, b: hex_u8(b[4], b[5])?, a: a * ha })
            }
            _ => None,
        };
    }
    if low == "currentcolor" {
        return Some(Rgba { r: 255, g: 255, b: 255, a });
    }
    if let Some(inner) = low.strip_prefix("rgba(").and_then(|r| r.strip_suffix(')')) {
        let nums = parse_numbers(inner);
        if nums.len() >= 4 {
            let ca = if nums[3].is_finite() { nums[3].clamp(0.0, 1.0) } else { 1.0 };
            return Some(Rgba {
                r: nums[0].clamp(0.0, 255.0) as u8,
                g: nums[1].clamp(0.0, 255.0) as u8,
                b: nums[2].clamp(0.0, 255.0) as u8,
                a: a * ca,
            });
        }
    }
    if let Some(inner) = low.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let nums = parse_numbers(inner);
        if nums.len() >= 3 {
            return Some(Rgba {
                r: nums[0].clamp(0.0, 255.0) as u8,
                g: nums[1].clamp(0.0, 255.0) as u8,
                b: nums[2].clamp(0.0, 255.0) as u8,
                a,
            });
        }
    }
    let rgb = match low.as_str() {
        "white" => [255, 255, 255],
        "black" => [0, 0, 0],
        "red" => [255, 0, 0],
        "lime" | "green" => [0, 255, 0],
        "blue" => [0, 128, 255],
        "cyan" | "aqua" => [0, 255, 255],
        "yellow" => [255, 255, 0],
        "magenta" | "fuchsia" => [255, 0, 255],
        _ => return None,
    };
    Some(Rgba { r: rgb[0], g: rgb[1], b: rgb[2], a })
}

fn parse_path_subpaths(d: &str) -> Vec<(Vec<(f32, f32)>, bool)> {
    let mut subpaths = Vec::new();
    let mut cur_pts: Vec<(f32, f32)> = Vec::new();
    let mut cx = 0.0_f32;
    let mut cy = 0.0_f32;
    let mut sx = 0.0_f32;
    let mut sy = 0.0_f32;
    let mut last_ctrl: Option<(f32, f32)> = None;
    let mut last_cmd = b'M';
    let bytes = d.as_bytes();
    let mut i = 0;
    let mut cmd = b'M';

    while i < bytes.len() && subpaths.len() < 128 {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i].is_ascii_alphabetic() {
            cmd = bytes[i];
            i += 1;
            if cmd == b'Z' || cmd == b'z' {
                if !cur_pts.is_empty() {
                    subpaths.push((std::mem::take(&mut cur_pts), true));
                }
                cx = sx;
                cy = sy;
                continue;
            }
        }
        // Collect numeric arguments until next path command letter (preserving `e`/`E` in scientific notation)
        let start = i;
        while i < bytes.len() {
            let b = bytes[i];
            if b.is_ascii_alphabetic() {
                let is_exp = (b == b'e' || b == b'E')
                    && i > start
                    && (bytes[i - 1].is_ascii_digit() || bytes[i - 1] == b'.');
                if !is_exp {
                    break;
                }
            }
            i += 1;
        }
        if cur_pts.len() >= 1024 {
            continue;
        }
        let nums = parse_numbers(&d[start..i]);
        let mut idx = 0;
        match cmd {
            b'M' | b'm' => {
                while idx + 1 < nums.len() {
                    let (nx, ny) = if cmd == b'm' { (cx + nums[idx], cy + nums[idx + 1]) } else { (nums[idx], nums[idx + 1]) };
                    if idx == 0 {
                        if !cur_pts.is_empty() {
                            subpaths.push((std::mem::take(&mut cur_pts), false));
                        }
                        sx = nx;
                        sy = ny;
                    }
                    cx = nx;
                    cy = ny;
                    cur_pts.push((cx, cy));
                    idx += 2;
                }
            }
            b'L' | b'l' => {
                while idx + 1 < nums.len() {
                    let (nx, ny) = if cmd == b'l' { (cx + nums[idx], cy + nums[idx + 1]) } else { (nums[idx], nums[idx + 1]) };
                    cx = nx;
                    cy = ny;
                    cur_pts.push((cx, cy));
                    idx += 2;
                }
            }
            b'H' | b'h' => {
                for &v in &nums {
                    cx = if cmd == b'h' { cx + v } else { v };
                    cur_pts.push((cx, cy));
                }
            }
            b'V' | b'v' => {
                for &v in &nums {
                    cy = if cmd == b'v' { cy + v } else { v };
                    cur_pts.push((cx, cy));
                }
            }
            b'C' | b'c' => {
                while idx + 5 < nums.len() {
                    let (x1, y1, x2, y2, x3, y3) = if cmd == b'c' {
                        (cx + nums[idx], cy + nums[idx + 1], cx + nums[idx + 2], cy + nums[idx + 3], cx + nums[idx + 4], cy + nums[idx + 5])
                    } else {
                        (nums[idx], nums[idx + 1], nums[idx + 2], nums[idx + 3], nums[idx + 4], nums[idx + 5])
                    };
                    let (x0, y0) = (cx, cy);
                    for s in 1..=8 {
                        let t = s as f32 / 8.0;
                        let u = 1.0 - t;
                        let px = u * u * u * x0 + 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t * x3;
                        let py = u * u * u * y0 + 3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t * y3;
                        cur_pts.push((px, py));
                    }
                    last_ctrl = Some((x2, y2));
                    last_cmd = cmd;
                    cx = x3;
                    cy = y3;
                    idx += 6;
                }
            }
            b'Q' | b'q' => {
                while idx + 3 < nums.len() && cur_pts.len() < 1024 {
                    let (x1, y1, x2, y2) = if cmd == b'q' {
                        (cx + nums[idx], cy + nums[idx + 1], cx + nums[idx + 2], cy + nums[idx + 3])
                    } else {
                        (nums[idx], nums[idx + 1], nums[idx + 2], nums[idx + 3])
                    };
                    let (x0, y0) = (cx, cy);
                    for s in 1..=6 {
                        let t = s as f32 / 6.0;
                        let u = 1.0 - t;
                        cur_pts.push((u * u * x0 + 2.0 * u * t * x1 + t * t * x2, u * u * y0 + 2.0 * u * t * y1 + t * t * y2));
                    }
                    last_ctrl = Some((x1, y1));
                    last_cmd = cmd;
                    cx = x2;
                    cy = y2;
                    idx += 4;
                }
            }
            b'S' | b's' => {
                while idx + 3 < nums.len() && cur_pts.len() < 1024 {
                    let (x1, y1) = if matches!(last_cmd, b'C' | b'c' | b'S' | b's') {
                        last_ctrl.map_or((cx, cy), |(px, py)| (2.0 * cx - px, 2.0 * cy - py))
                    } else {
                        (cx, cy)
                    };
                    let (x2, y2, x3, y3) = if cmd == b's' {
                        (cx + nums[idx], cy + nums[idx + 1], cx + nums[idx + 2], cy + nums[idx + 3])
                    } else {
                        (nums[idx], nums[idx + 1], nums[idx + 2], nums[idx + 3])
                    };
                    let (x0, y0) = (cx, cy);
                    for s in 1..=8 {
                        let t = s as f32 / 8.0;
                        let u = 1.0 - t;
                        let px = u * u * u * x0 + 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t * x3;
                        let py = u * u * u * y0 + 3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t * y3;
                        cur_pts.push((px, py));
                    }
                    last_ctrl = Some((x2, y2));
                    last_cmd = cmd;
                    cx = x3;
                    cy = y3;
                    idx += 4;
                }
            }
            b'T' | b't' => {
                while idx + 1 < nums.len() && cur_pts.len() < 1024 {
                    let (x1, y1) = if matches!(last_cmd, b'Q' | b'q' | b'T' | b't') {
                        last_ctrl.map_or((cx, cy), |(px, py)| (2.0 * cx - px, 2.0 * cy - py))
                    } else {
                        (cx, cy)
                    };
                    let (x2, y2) = if cmd == b't' { (cx + nums[idx], cy + nums[idx + 1]) } else { (nums[idx], nums[idx + 1]) };
                    let (x0, y0) = (cx, cy);
                    for s in 1..=6 {
                        let t = s as f32 / 6.0;
                        let u = 1.0 - t;
                        cur_pts.push((u * u * x0 + 2.0 * u * t * x1 + t * t * x2, u * u * y0 + 2.0 * u * t * y1 + t * t * y2));
                    }
                    last_ctrl = Some((x1, y1));
                    last_cmd = cmd;
                    cx = x2;
                    cy = y2;
                    idx += 2;
                }
            }
            b'A' | b'a' => {
                // Panorama skips arc curves: break the subpath instead of drawing a fake chord, while advancing (cx, cy)
                while idx + 6 < nums.len() {
                    if !cur_pts.is_empty() && subpaths.len() < 128 {
                        subpaths.push((std::mem::take(&mut cur_pts), false));
                    }
                    let (nx, ny) = if cmd == b'a' { (cx + nums[idx + 5], cy + nums[idx + 6]) } else { (nums[idx + 5], nums[idx + 6]) };
                    cx = nx;
                    cy = ny;
                    cur_pts.push((cx, cy));
                    last_ctrl = None;
                    last_cmd = cmd;
                    idx += 7;
                }
            }
            _ => {}
        }
    }
    if !cur_pts.is_empty() {
        subpaths.push((cur_pts, false));
    }
    subpaths
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLASSIC_CROSSHAIR: &str = r##"<svg viewBox="0 0 64 64" width="64" height="64">
        <line x1="32" y1="16" x2="32" y2="26" stroke="#00ff88" stroke-width="2"/>
        <line x1="32" y1="38" x2="32" y2="48" stroke="#00ff88" stroke-width="2"/>
        <line x1="16" y1="32" x2="26" y2="32" stroke="#00ff88" stroke-width="2"/>
        <line x1="38" y1="32" x2="48" y2="32" stroke="#00ff88" stroke-width="2"/>
        <circle cx="32" cy="32" r="1.5" fill="#ffffff" stroke="#000000" stroke-width="1"/>
    </svg>"##;

    #[test]
    fn classic_crosshair_is_centered_and_measures_contrast_across_deadlock_plates() {
        let svg = CrosshairSvg::parse(CLASSIC_CROSSHAIR.as_bytes()).unwrap();
        assert_eq!(svg.primitive_count(), 5);
        let rep = svg.evaluate(64, 64, CrosshairState::Idle);
        assert!(rep.visible_pixels > 40);
        assert!(rep.center_symmetric, "offset={:?}", rep.center_offset_px);
        assert!(rep.head_obscuration_12px < 0.5);
        assert_eq!(rep.plates.len(), DEADLOCK_PLATES.len());
        assert!(rep.min_plate_contrast >= 1.0 && rep.min_plate_contrast <= 21.0);

        // Spread state expands reticle outward, reducing 12px head obscuration or keeping it bounded
        let spread = svg.evaluate(64, 64, CrosshairState::Spread(8.0));
        assert!(spread.visible_pixels > 20);
        assert!(spread.head_obscuration_12px <= rep.head_obscuration_12px + 0.05);

        // Contact sheet encodes a valid PNG
        let png = svg.render_contact_sheet(32, &[CrosshairState::Idle, CrosshairState::Hitmarker], DEADLOCK_PLATES);
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn off_center_crosshair_flags_asymmetry_and_hostile_svg_never_panics() {
        let off = r#"<svg viewBox="0 0 64 64"><circle cx="40" cy="32" r="4" fill="white"/></svg>"#;
        let rep = CrosshairSvg::parse(off.as_bytes()).unwrap().evaluate(64, 64, CrosshairState::Idle);
        assert!(!rep.center_symmetric);
        assert!(rep.center_offset_px.0 > 5.0);

        for garbage in [
            "<svg viewBox=\"nan inf -1 0\"><path d=\"M 1e99 1e99 C nan inf 0 0 1 1 Z\"/></svg>",
            "<svg><polygon points=\"1,2,3\" fill=\"#zzzzzz\"/></svg>",
            "not an svg at all",
            "<svg width=\"999999\" height=\"999999\"><rect x=\"0\" y=\"0\" width=\"99999\" height=\"99999\"/></svg>",
        ] {
            if let Some(s) = CrosshairSvg::parse(garbage.as_bytes()) {
                let r = s.evaluate(32, 32, CrosshairState::Reload(f32::NAN));
                assert!(r.min_plate_contrast.is_finite());
            }
        }
    }
}
