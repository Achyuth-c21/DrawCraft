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

impl LineStyle {
    /// Canonical dash and gap lengths in the supplied stroke-width units.
    /// Dotted traces use a zero-length dash with a round cap.
    pub fn dash_lengths(self, width: f32) -> Option<[f32; 2]> {
        match self {
            Self::Solid => None,
            Self::Dashed => Some([width * 4., width * 3.]),
            Self::Dotted => Some([0., width * 3.]),
        }
    }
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
    // Append the bundled script face without changing existing document defaults.
    RougeScript,
    // New bundled display faces are appended; existing serialized names stay unchanged.
    Agbalumo,
    Chewy,
    // Append handwriting faces without altering existing saved family names.
    Montez,
    PlaywriteEs,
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
    area_polygon_sampled(shape, rounded, 128)
}

/// One local outline definition; the interactive ellipse may request more or
/// fewer samples to suit zoom, while patterned fills preserve their fixed 128.
pub fn area_polygon_sampled(
    shape: crate::Shape,
    rounded: bool,
    ellipse_samples: usize,
) -> Vec<crate::Point> {
    let points = area_outline_projected(shape, ellipse_samples, |point| point);
    if !rounded || shape.kind == crate::ShapeKind::Circle {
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

/// Canonical triangle vertices used by the native raster path and live path.
pub fn triangle_points(b: crate::Rect) -> [crate::Point; 3] {
    use crate::Point;
    [
        Point::new(b.center().x, b.y0),
        Point::new(b.x1, b.y1),
        Point::new(b.x0, b.y1),
    ]
}

/// Project while building the unrounded outline so interactive drawing does
/// not allocate a second geometry vector just to convert coordinates.
pub fn area_outline_projected<T>(
    shape: crate::Shape,
    ellipse_samples: usize,
    mut project: impl FnMut(crate::Point) -> T,
) -> Vec<T> {
    use crate::{Point, ShapeKind};
    let b = shape.bounds;
    match shape.kind {
        ShapeKind::Rectangle => [
            Point::new(b.x0, b.y0),
            Point::new(b.x1, b.y0),
            Point::new(b.x1, b.y1),
            Point::new(b.x0, b.y1),
        ]
        .into_iter()
        .map(project)
        .collect(),
        ShapeKind::Triangle => triangle_points(b).into_iter().map(project).collect(),
        ShapeKind::Circle => {
            let n = ellipse_samples.max(3);
            (0..n)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / n as f64;
                    project(Point::new(
                        b.center().x + b.width() * 0.5 * a.cos(),
                        b.center().y + b.height() * 0.5 * a.sin(),
                    ))
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Produce smooth, hand-traced ellipse outlines in local world coordinates.
/// Architect uses the existing precise ellipse; Artist traces one slightly imperfect loop,
/// while Cartoonist traces two more irregular loops. Fill, handles and bounds stay unchanged.
pub fn ellipse_sketch_paths(shape: crate::Shape, roughness: Roughness) -> Vec<Vec<crate::Point>> {
    use crate::Point;
    use std::f64::consts::{FRAC_PI_2, TAU};
    let b = shape.bounds;
    let rx = b.width() * 0.5;
    let ry = b.height() * 0.5;
    if rx <= 0. || ry <= 0. {
        return Vec::new();
    }
    // The displacement scales down for small ellipses but is bounded for large drawings.
    let (amplitude, traces, overlap) = match roughness {
        Roughness::Architect => return Vec::new(),
        Roughness::Artist => ((rx.min(ry) * 0.026).min(2.8), 1, 0.055),
        Roughness::Cartoonist => ((rx.min(ry) * 0.045).min(6.), 2, 0.12),
    };
    // Low-frequency variations look like a hand moving around a curve, not jagged noise.
    // Seed by object ID, independent of translation, rotation or screen zoom.
    let phase = (shape.id % 31) as f64 * 0.37;
    let samples = (rx.max(ry).sqrt() * 10.).ceil().clamp(96., 384.) as usize;
    let center = b.center();
    (0..traces)
        .map(|trace| {
            let trace_phase = phase + trace as f64 * 1.9;
            // A tiny overrun at the top gives the natural overlap of a pen finishing a loop.
            (0..=samples)
                .map(|i| {
                    let fraction = i as f64 / samples as f64;
                    let a = -FRAC_PI_2 + (TAU + overlap) * fraction + trace as f64 * 0.06;
                    let (sin, cos) = a.sin_cos();
                    let normal = kurbo::Vec2::new(cos * ry, sin * rx);
                    // Kurbo's fast squared norm underflows for tiny ellipses
                    // and overflows for huge ones. Use the robust scalar hypot,
                    // with component division rather than a reciprocal multiply.
                    let length = normal.x.hypot(normal.y);
                    let normal = if length > 0. && length.is_finite() {
                        kurbo::Vec2::new(normal.x / length, normal.y / length)
                    } else {
                        kurbo::Vec2::ZERO
                    };
                    let wobble = (3. * a + trace_phase).sin() * 0.52
                        + (5. * a - trace_phase * 0.8).sin() * 0.30
                        + (8. * a + trace_phase * 0.6).sin() * 0.18;
                    // Slightly different start/end positions prevent a perfectly joined seam.
                    let drift = 0.30 * (fraction - 0.5);
                    Point::new(center.x + rx * cos, center.y + ry * sin)
                        + normal * (amplitude * (wobble + drift))
                })
                .collect()
        })
        .collect()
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

#[cfg(test)]
mod ellipse_tests {
    use super::*;
    use crate::{Point, Rect, Shape, ShapeKind};

    /// Even extreme finite ellipse dimensions must never emit non-finite points.
    #[test]
    fn ellipse_sketch_handles_extreme_finite_sizes() {
        for size in [1e-200, 1e200] {
            let shape = Shape {
                id: 7,
                kind: ShapeKind::Circle,
                bounds: Rect::new(0., 0., size, size),
                angle: 0.,
            };
            let paths = ellipse_sketch_paths(shape, Roughness::Cartoonist);
            assert_eq!(paths.len(), 2);
            assert!(
                paths.iter().flatten().all(|p| p.is_finite()),
                "ellipse {size:e}"
            );
        }
    }

    /// The three modes produce distinct, repeatable traces without deforming the source bounds.
    #[test]
    fn ellipse_sketch_levels_are_stable_and_distinct() {
        let shape = Shape {
            id: 7,
            kind: ShapeKind::Circle,
            bounds: Rect::new(20., 30., 620., 350.),
            angle: 0.,
        };
        assert!(ellipse_sketch_paths(shape, Roughness::Architect).is_empty());
        let artist = ellipse_sketch_paths(shape, Roughness::Artist);
        let cartoon = ellipse_sketch_paths(shape, Roughness::Cartoonist);
        assert_eq!(artist.len(), 1);
        assert_eq!(cartoon.len(), 2);
        assert_ne!(artist[0], cartoon[0]);
        assert_ne!(cartoon[0], cartoon[1]);
        assert_eq!(cartoon, ellipse_sketch_paths(shape, Roughness::Cartoonist));
        // A translation moves every trace point by the same amount, even during live dragging.
        let delta = Point::new(140., 90.) - Point::ZERO;
        let moved = Shape {
            bounds: shape.bounds + delta,
            ..shape
        };
        for (before, after) in cartoon
            .iter()
            .zip(ellipse_sketch_paths(moved, Roughness::Cartoonist))
        {
            assert!(
                before
                    .iter()
                    .zip(after)
                    .all(|(a, b)| (*a + delta).distance(b) < 1e-8)
            );
        }
        // The sketch remains close to the ellipse rather than turning into random spikes.
        let envelope = shape.bounds.inflate(8., 8.);
        assert!(cartoon.iter().flatten().all(|p| envelope.contains(*p)));
    }
}
