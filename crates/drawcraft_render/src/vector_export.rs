//! SVG output uses existing shape paths, font outlines, and inline equation vectors.
use super::{
    object_transform, rotated_extent, styled_stroke,
    text_render::{self, TextVector},
    vector_paths,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use drawcraft_scene::{
    Point, Rect, Scene, Shape, ShapeKind,
    style::{LineStyle, TextFormat},
};
use std::fmt::Write;
use tiny_skia::{LineCap, LineJoin, Path, PathBuilder, PathSegment, PixmapRef, Stroke, Transform};

/// Include the entire scene, not just the visible viewport, including stroke and arrow overhang.
pub fn export_bounds(scene: &Scene) -> Option<Rect> {
    scene
        .shapes()
        .iter()
        .copied()
        .map(|shape| {
            // Preserve the established padding for text, image and table content.
            // A thick miter or rough arrow can exceed it; use the exact renderer
            // path and stroke transform to include that ink rather than guessing
            // a larger constant margin.
            let mut extent = rotated_extent(shape);
            vector_paths(
                scene,
                shape,
                [0, 0, 0, 255],
                1.,
                |path, _, stroke, matrix| {
                    let outline = if let Some(mut stroke) = stroke {
                        // A solid stroke conservatively bounds every dash of the same path.
                        stroke.dash = None;
                        path.stroke(&stroke, 1.)
                    } else {
                        Some(path)
                    };
                    if let Some(path) = outline.and_then(|p| p.transform(matrix)) {
                        let b = path.bounds();
                        // Round outward to the world-pixel grid and allow antialias coverage.
                        let ink = Rect::new(
                            f64::from(b.left()).floor() - 1.,
                            f64::from(b.top()).floor() - 1.,
                            f64::from(b.right()).ceil() + 1.,
                            f64::from(b.bottom()).ceil() + 1.,
                        );
                        extent = extent.union(ink);
                    }
                },
            );
            extent
        })
        .reduce(|a, b| a.union(b))
}

fn matrix(t: Transform) -> String {
    format!(
        "matrix({} {} {} {} {} {})",
        t.sx, t.ky, t.kx, t.sy, t.tx, t.ty
    )
}
fn rgb(c: [u8; 4]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}
fn path_data(path: &Path) -> String {
    let mut d = String::new();
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                let _ = write!(d, "M{} {} ", p.x, p.y);
            }
            PathSegment::LineTo(p) => {
                let _ = write!(d, "L{} {} ", p.x, p.y);
            }
            PathSegment::QuadTo(a, b) => {
                let _ = write!(d, "Q{} {} {} {} ", a.x, a.y, b.x, b.y);
            }
            PathSegment::CubicTo(a, b, c) => {
                let _ = write!(d, "C{} {} {} {} {} {} ", a.x, a.y, b.x, b.y, c.x, c.y);
            }
            PathSegment::Close => d.push('Z'),
        }
    }
    d
}
fn emit_path(
    out: &mut String,
    path: &Path,
    color: [u8; 4],
    stroke: Option<Stroke>,
    t: Transform,
    line: LineStyle,
) {
    let d = path_data(path);
    let color_rgb = rgb(color);
    let alpha = f32::from(color[3]) / 255.;
    if let Some(s) = stroke {
        let cap = match s.line_cap {
            LineCap::Round => "round",
            LineCap::Square => "square",
            _ => "butt",
        };
        let join = match s.line_join {
            LineJoin::Round => "round",
            LineJoin::Bevel => "bevel",
            _ => "miter",
        };
        let dash = match line {
            LineStyle::Solid => String::new(),
            LineStyle::Dashed => format!(" stroke-dasharray=\"{} {}\"", s.width * 4., s.width * 3.),
            // Match raster/live round dots instead of exporting rounded capsules.
            LineStyle::Dotted => format!(" stroke-dasharray=\"0 {}\"", s.width * 3.),
        };
        let _ = write!(
            out,
            "<path d=\"{d}\" transform=\"{}\" fill=\"none\" stroke=\"{color_rgb}\" stroke-opacity=\"{alpha}\" stroke-width=\"{}\" stroke-linecap=\"{cap}\" stroke-linejoin=\"{join}\"{dash}/>",
            matrix(t),
            s.width
        );
    } else {
        let _ = write!(
            out,
            "<path d=\"{d}\" transform=\"{}\" fill=\"{color_rgb}\" fill-opacity=\"{alpha}\"/>",
            matrix(t)
        );
    }
}
fn text(
    out: &mut String,
    source: &str,
    shape: Shape,
    ink: [u8; 4],
    wrap: Option<f64>,
    fit: bool,
    format: TextFormat,
) {
    let rgba = ink.map(|c| f32::from(c) / 255.);
    text_render::visit_layout(
        source,
        shape,
        1.,
        wrap,
        fit,
        format,
        rgba,
        |part| match part {
            TextVector::Glyphs(path, t) => emit_path(out, &path, ink, None, t, LineStyle::Solid),
            TextVector::Equation { svg, transform, .. } => {
                // The complete vector equation is embedded as a nested SVG, preserving its own colors.
                if let Some(at) = svg.find("<svg") {
                    let _ = write!(
                        out,
                        "<g transform=\"{}\">{}</g>",
                        matrix(transform),
                        &svg[at..]
                    );
                }
            }
        },
    );
}

/// Emit scene objects in stacking order, with image data embedded so the SVG is self-contained.
pub fn render_svg_elements(scene: &Scene, theme: [u8; 4]) -> Result<String, String> {
    let mut out = String::new();
    for shape in scene.shapes().iter().copied() {
        let style = scene.style(shape.id);
        let ink = style.ink(theme, 1.);
        let b = shape.bounds;
        let t = object_transform(b, shape.angle, 1.);
        match shape.kind {
            ShapeKind::Image => {
                let a = scene.image(shape.id).ok_or("Missing image content")?;
                let pix = PixmapRef::from_bytes(a.pixels(), a.width(), a.height())
                    .ok_or("Invalid image pixels")?;
                let png = pix.encode_png().map_err(|e| e.to_string())?;
                let _ = write!(
                    out,
                    "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" transform=\"{}\" opacity=\"{}\" preserveAspectRatio=\"none\" href=\"data:image/png;base64,{}\"/>",
                    b.x0,
                    b.y0,
                    b.width(),
                    b.height(),
                    matrix(t),
                    f32::from(style.opacity) / 100.,
                    STANDARD.encode(png)
                );
            }
            ShapeKind::Text => {
                if let Some(source) = scene.text(shape.id) {
                    let wrapped = scene.text_wraps(shape.id);
                    // Keep the same actual-equation/fitted-text policy as raster output.
                    let fit = !text_render::uses_paragraph_layout(source, wrapped, style.text);
                    text(
                        &mut out,
                        source,
                        shape,
                        ink,
                        wrapped.then_some(b.width()),
                        fit,
                        style.text,
                    );
                }
            }
            ShapeKind::Table => {
                let table = scene.table(shape.id).ok_or("Missing table")?;
                let r =
                    tiny_skia::Rect::from_ltrb(b.x0 as f32, b.y0 as f32, b.x1 as f32, b.y1 as f32)
                        .ok_or("Invalid table")?;
                if let Some(fill) = style.background(1.) {
                    emit_path(
                        &mut out,
                        &PathBuilder::from_rect(r),
                        fill,
                        None,
                        t,
                        LineStyle::Solid,
                    );
                }
                let mut grid = PathBuilder::new();
                grid.push_rect(r);
                for c in 1..table.columns() {
                    if let Some(cell) = table.cell_bounds(b, 0, c) {
                        grid.move_to(cell.x0 as f32, r.top());
                        grid.line_to(cell.x0 as f32, r.bottom());
                    }
                }
                for row in 1..table.rows() {
                    if let Some(cell) = table.cell_bounds(b, row, 0) {
                        grid.move_to(r.left(), cell.y0 as f32);
                        grid.line_to(r.right(), cell.y0 as f32);
                    }
                }
                if let Some(path) = grid.finish() {
                    emit_path(
                        &mut out,
                        &path,
                        ink,
                        Some(styled_stroke(style)),
                        t,
                        style.line,
                    );
                }
                for row in 0..table.rows() {
                    for col in 0..table.columns() {
                        let Some(source) = table.cell(row, col).filter(|text| !text.is_empty())
                        else {
                            continue;
                        };
                        let Some(cell) = table.cell_bounds(b, row, col) else {
                            continue;
                        };
                        let clip = cell.inset(-drawcraft_scene::table::Table::PADDING);
                        if clip.width() <= 0. || clip.height() <= 0. {
                            continue;
                        }
                        let wrap = table.column_wraps(col).then_some(clip.width());
                        let (w, h) = super::measure_text(source, wrap);
                        let text_bounds =
                            Rect::from_origin_size(Point::new(clip.x0, clip.y0), (w, h));
                        let center = text_bounds.center();
                        let rotated = drawcraft_scene::transform::rotate_point(
                            center,
                            b.center(),
                            shape.angle,
                        );
                        let text_shape = Shape {
                            bounds: text_bounds + (rotated - center),
                            ..shape
                        };
                        let clip_id = format!("cell-{}-{row}-{col}", shape.id);
                        if w > clip.width() || h > clip.height() {
                            let _ = write!(
                                out,
                                "<defs><clipPath id=\"{clip_id}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" transform=\"{}\"/></clipPath></defs><g clip-path=\"url(#{clip_id})\">",
                                clip.x0,
                                clip.y0,
                                clip.width(),
                                clip.height(),
                                matrix(t)
                            );
                        }
                        text(
                            &mut out,
                            source,
                            text_shape,
                            ink,
                            wrap,
                            true,
                            TextFormat::default(),
                        );
                        if w > clip.width() || h > clip.height() {
                            out.push_str("</g>");
                        }
                    }
                }
            }
            ShapeKind::Pen => {
                let points = scene.pen_points(shape).collect::<Vec<_>>();
                if let [p] = points.as_slice() {
                    if let Some(path) =
                        PathBuilder::from_circle(p.x as f32, p.y as f32, style.width * 0.5)
                    {
                        emit_path(
                            &mut out,
                            &path,
                            ink,
                            None,
                            Transform::identity(),
                            LineStyle::Solid,
                        );
                    }
                } else if let Some(path) = super::polygon_path(&points, false) {
                    let stroke = Stroke {
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..styled_stroke(style)
                    };
                    emit_path(
                        &mut out,
                        &path,
                        ink,
                        Some(stroke),
                        Transform::identity(),
                        style.line,
                    );
                }
            }
            _ => vector_paths(scene, shape, theme, 1., |path, color, stroke, t| {
                // Hatch primitives have their own solid thin stroke; outlines keep the object line style.
                let line = if stroke.as_ref().is_some_and(|s| s.dash.is_some()) {
                    style.line
                } else {
                    LineStyle::Solid
                };
                emit_path(&mut out, &path, color, stroke, t, line)
            }),
        }
    }
    Ok(out)
}
