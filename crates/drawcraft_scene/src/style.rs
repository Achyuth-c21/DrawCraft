//! Shared, serializable object appearance. Defaults preserve older native files.
use serde::{Deserialize, Serialize};

/// Path line pattern, common to shape outlines, arrows and pen strokes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

/// Optional fill patterns, shared by headless and live GPU rendering.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillPattern {
    #[default]
    Solid,
    Hachure,
    Backslash,
    Crosshatch,
    Horizontal,
    Vertical,
}
/// Deterministic path roughness preserves the object's geometry and stable IDs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Roughness {
    #[default]
    Architect,
    Artist,
    Cartoonist,
}

/// Standalone paragraph options; defaults preserve the original text appearance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextFamily {
    #[default]
    Inter,
    Serif,
    Monospace,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextFormat {
    pub size: f32,
    pub family: TextFamily,
    pub align: TextAlign,
    // None retains the original font's natural line height.
    pub spacing: Option<f32>,
}
impl Default for TextFormat {
    fn default() -> Self {
        Self {
            size: 20.,
            family: TextFamily::Inter,
            align: TextAlign::Left,
            spacing: None,
        }
    }
}
impl TextFormat {
    pub fn valid(self) -> bool {
        self.size.is_finite()
            && (8.0..=128.0).contains(&self.size)
            && self
                .spacing
                .is_none_or(|s| s.is_finite() && (0.8..=3.).contains(&s))
    }
}

/// A theme-relative default stroke is distinct from a user-selected fixed color.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ObjectStyle {
    pub stroke: Option<[u8; 4]>,
    pub fill: Option<[u8; 4]>,
    pub width: f32,
    pub opacity: u8,
    pub line: LineStyle,
    pub text: TextFormat,
    pub pattern: FillPattern,
    pub rounded: bool,
    pub roughness: Roughness,
}
impl Default for ObjectStyle {
    fn default() -> Self {
        Self {
            stroke: None,
            fill: None,
            width: 2.,
            opacity: 100,
            line: LineStyle::Solid,
            text: TextFormat::default(),
            pattern: FillPattern::Solid,
            rounded: false,
            roughness: Roughness::Architect,
        }
    }
}
impl ObjectStyle {
    /// Resolve the theme default and multiply alpha once, including eraser previews.
    pub fn ink(self, theme: [u8; 4], fade: f32) -> [u8; 4] {
        self.resolve(self.stroke.unwrap_or(theme), fade)
    }
    /// Fill uses the same opacity policy as the outline.
    pub fn background(self, fade: f32) -> Option<[u8; 4]> {
        self.fill.map(|c| self.resolve(c, fade))
    }
    fn resolve(self, mut color: [u8; 4], fade: f32) -> [u8; 4] {
        color[3] = (f32::from(color[3]) * f32::from(self.opacity) / 100. * fade).round() as u8;
        color
    }
    /// Reject malformed native documents and invalid headless commands.
    pub fn valid(self) -> bool {
        self.width.is_finite()
            && (0.5..=32.).contains(&self.width)
            && self.opacity <= 100
            && self.text.valid()
    }
}

/// Approximate optional rounded corners in local world coordinates; preserve the
/// existing precise analytic paths for ordinary unstyled CPU rendering.
pub fn area_polygon(shape: crate::Shape, rounded: bool) -> Vec<crate::Point> {
    use crate::{Point, ShapeKind};
    let b = shape.bounds;
    let points = match shape.kind {
        ShapeKind::Rectangle => vec![
            Point::new(b.x0, b.y0),
            Point::new(b.x1, b.y0),
            Point::new(b.x1, b.y1),
            Point::new(b.x0, b.y1),
        ],
        ShapeKind::Triangle => vec![
            Point::new(b.center().x, b.y0),
            Point::new(b.x1, b.y1),
            Point::new(b.x0, b.y1),
        ],
        ShapeKind::Circle => {
            return (0..128)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / 128.;
                    Point::new(
                        b.center().x + b.width() * 0.5 * a.cos(),
                        b.center().y + b.height() * 0.5 * a.sin(),
                    )
                })
                .collect();
        }
        _ => return vec![],
    };
    if !rounded {
        return points;
    }
    let mut out = Vec::new();
    for i in 0..points.len() {
        let p = points[i];
        let prev = points[(i + points.len() - 1) % points.len()];
        let next = points[(i + 1) % points.len()];
        let radius = 12_f64
            .min(p.distance(prev) * 0.22)
            .min(p.distance(next) * 0.22);
        if radius <= 0. {
            out.push(p);
            continue;
        }
        let start = p + (prev - p) * (radius / p.distance(prev));
        let end = p + (next - p) * (radius / p.distance(next));
        for j in 0..=8 {
            let t = j as f64 / 8.;
            out.push(start.lerp(p, t).lerp(p.lerp(end, t), t));
        }
    }
    out
}

/// Add a repeatable, small wobble between vertices without changing the stored path.
/// A fixed world-space step prevents the sketch style from changing on every zoom.
pub fn rough_path(points: &[crate::Point], roughness: Roughness) -> Vec<crate::Point> {
    let amplitude = match roughness {
        Roughness::Architect => return points.to_vec(),
        Roughness::Artist => 1.4,
        Roughness::Cartoonist => 3.,
    };
    let mut out = Vec::new();
    for (i, pair) in points.windows(2).enumerate() {
        let a = pair[0];
        let b = pair[1];
        let d = b - a;
        let length = d.hypot();
        out.push(a);
        if length > 12. {
            let count = (length / 20.).ceil().clamp(1., 80.) as usize;
            let normal = kurbo::Vec2::new(-d.y, d.x) / length;
            for j in 1..count {
                let t = j as f64 / count as f64;
                let phase = ((i * 17 + j * 23) % 13) as f64 / 6. - 1.;
                out.push(a.lerp(b, t) + normal * (amplitude * phase));
            }
        }
    }
    if let Some(p) = points.last() {
        out.push(*p);
    }
    out
}

/// Clip hatch lines against the convex shape polygon in local coordinates.
/// Bound the segment count even at unusually large document dimensions.
pub fn hatch_segments(points: &[crate::Point], pattern: FillPattern) -> Vec<[crate::Point; 2]> {
    use crate::Point;
    let directions: &[(f64, f64)] = match pattern {
        FillPattern::Solid => return vec![],
        FillPattern::Hachure => &[(1., 1.)],
        FillPattern::Backslash => &[(1., -1.)],
        FillPattern::Crosshatch => &[(1., 1.), (1., -1.)],
        FillPattern::Horizontal => &[(0., 1.)],
        FillPattern::Vertical => &[(1., 0.)],
    };
    let mut out = Vec::new();
    for &(nx, ny) in directions {
        let dot = |p: Point| p.x * nx + p.y * ny;
        let min = points
            .iter()
            .copied()
            .map(dot)
            .fold(f64::INFINITY, f64::min);
        let max = points
            .iter()
            .copied()
            .map(dot)
            .fold(f64::NEG_INFINITY, f64::max);
        let step = 8_f64.max((max - min) / 256.);
        if !min.is_finite() || !max.is_finite() {
            continue;
        }
        let mut offset = min + step * 0.5;
        while offset < max {
            let mut intersections = Vec::new();
            for i in 0..points.len() {
                let a = points[i];
                let b = points[(i + 1) % points.len()];
                let da = dot(a) - offset;
                let db = dot(b) - offset;
                if (da <= 0. && db > 0.) || (db <= 0. && da > 0.) {
                    intersections.push(a.lerp(b, da / (da - db)));
                }
            }
            if intersections.len() >= 2 {
                out.push([intersections[0], intersections[1]]);
            }
            let next = offset + step;
            if next <= offset {
                break;
            }
            offset = next;
        }
    }
    out
}
