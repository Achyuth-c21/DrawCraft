//! CPU rasterization for the shared shape drawing milestone.

use drawcraft_scene::{Point, Rect, Scene, Shape, ShapeKind, transform};
// Render freehand samples with smooth round caps and joins.
mod pen_render;
// Shared raster/SVG decoding and image composition also serve future headless workflows.
mod image_import;
pub use image_import::{
    ImportedImage, SUPPORTED_EXTENSIONS, decode_image, image_preview, load_image,
};
// Shape Unicode text with Parley and fill its glyph outlines with Skrifa.
mod text_render;
// Grid and cell ink share the saved table geometry.
mod table_render;
pub use text_render::{
    TEXT_SIZE, contains_rendered_equations, math_preview, measure_reflow_text, measure_source_text,
    measure_styled_text, measure_text, native_reflow_compatible, resolve_native_fallback_faces,
    resolve_text_face, text_reflow_lines, text_size,
};
/// The same text layout provider drives explicit document commands from
/// both the native application and the CLI.
pub struct RenderTextMeasurer;
impl drawcraft_scene::TextMeasurer for RenderTextMeasurer {
    fn measure_text(&self, text: &str, wrap: Option<f64>) -> (f64, f64) {
        measure_text(text, wrap)
    }
    fn measure_styled_text(
        &self,
        text: &str,
        wrap: Option<f64>,
        style: drawcraft_scene::style::TextFormat,
    ) -> (f64, f64) {
        measure_styled_text(text, wrap, style)
    }
}
// Draw line/arrow paths and their two endpoint handles in a focused module.
mod segment_render;
// True SVG output consumes the shared vector geometry and shaped glyph outlines.
mod vector_export;
use drawcraft_scene::{
    ObjectStyle,
    style::{
        FillPattern, LineStyle, Roughness, area_polygon, ellipse_sketch_paths, hatch_segments,
        rough_path,
    },
};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, StrokeDash, Transform};
pub use vector_export::{export_bounds, render_svg_elements};

/// Exactly one live draft can be visible: an existing shape or a freehand pen path.
#[derive(Clone, Copy)]
pub enum Preview<'a> {
    Shape(ShapeKind, Rect, f64),
    Pen(&'a [Point]),
    // When editing saved text, temporarily omit it so the native input editor can replace it visually.
    HideText(u64),
    // Hide only the cell whose native editor is visible, leaving other cells and lines intact.
    HideCell { id: u64, row: usize, col: usize },
    // Marked eraser targets remain in the scene at reduced opacity until release.
    Erase(&'a std::collections::HashSet<u64>),
    // Desktop live interaction caches objects before and after the selected object separately.
    InteractionLayer { id: u64, above: bool },
}

/// Preserve the original shape rendering entry point for existing callers and tests.
/// The new general renderer also accepts freehand preview points without copying them.
pub fn render_shapes(
    scene: &Scene,
    preview: Option<(ShapeKind, Rect, f64)>,
    selected: Option<u64>,
    width: u32,
    height: u32,
    pixels_per_point: f32,
    color: [u8; 4],
) -> Option<Pixmap> {
    render_scene(
        scene,
        preview.map(|(kind, bounds, angle)| Preview::Shape(kind, bounds, angle)),
        selected,
        width,
        height,
        pixels_per_point,
        color,
    )
}

/// Render committed shapes and the transient preview into a transparent RGBA layer.
/// Geometry is in logical canvas points; pixels_per_point preserves display density.
/// The color is supplied by the app's existing light/dark palette.
pub fn render_scene(
    scene: &Scene,
    // Draft contains either ordinary shape geometry or borrowed freehand samples.
    preview: Option<Preview<'_>>,
    // Optional selected object ID controls the outline without changing shape geometry.
    selected: Option<u64>,
    width: u32,
    height: u32,
    pixels_per_point: f32,
    color: [u8; 4],
) -> Option<Pixmap> {
    render_scene_view(
        scene,
        preview,
        selected,
        RenderViewport {
            width,
            height,
            pixels_per_point,
            origin: Point::ZERO,
        },
        color,
    )
}

/// World-space origin and physical dimensions of the requested raster region.
#[derive(Clone, Copy, Debug)]
pub struct RenderViewport {
    pub width: u32,
    pub height: u32,
    pub pixels_per_point: f32,
    pub origin: Point,
}

/// Render a visible world region without copying or mutating the document.
pub fn render_scene_view(
    scene: &Scene,
    preview: Option<Preview<'_>>,
    selected: Option<u64>,
    viewport: RenderViewport,
    color: [u8; 4],
) -> Option<Pixmap> {
    render_scene_view_cancellable(scene, preview, selected, viewport, color, || false)
}

/// Render the identical settled image, but allow an obsolete background
/// request to stop between objects rather than consume an entire frame.
pub fn render_scene_view_cancellable(
    scene: &Scene,
    preview: Option<Preview<'_>>,
    selected: Option<u64>,
    viewport: RenderViewport,
    color: [u8; 4],
    cancelled: impl Fn() -> bool,
) -> Option<Pixmap> {
    if cancelled() {
        return None;
    }
    let RenderViewport {
        width,
        height,
        pixels_per_point,
        origin,
    } = viewport;
    let offset = Point::ZERO - origin;
    if !pixels_per_point.is_finite()
        || pixels_per_point <= 0.
        || (scene.shapes().is_empty() && preview.is_none())
    {
        return None;
    }
    // A layer request omits the moving object and includes only the original stacking-order side.
    // Empty layers require no canvas-sized allocation or upload.
    let objects = if let Some(Preview::InteractionLayer { id, above }) = preview {
        let index = scene.shapes().iter().position(|shape| shape.id == id)?;
        let shapes = if above {
            &scene.shapes()[index + 1..]
        } else {
            &scene.shapes()[..index]
        };
        if shapes.is_empty() {
            return None;
        }
        shapes
    } else {
        scene.shapes()
    };
    let visible = Rect::new(
        0.,
        0.,
        f64::from(width) / f64::from(pixels_per_point),
        f64::from(height) / f64::from(pixels_per_point),
    );
    let mut pixmap = Pixmap::new(width, height)?;
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
    paint.anti_alias = true;
    // Draw draft and committed shapes in order. ID zero is reserved for the unsaved draft,
    // so the scene can supply its straight endpoints without confusing it with saved bends.
    for shape in objects
        .iter()
        .copied()
        .chain(preview.and_then(|draft| match draft {
            Preview::Shape(kind, bounds, angle) => Some(Shape {
                id: 0,
                kind,
                bounds,
                angle,
            }),
            // The transient pen path is drawn after saved objects below.
            Preview::Pen(_)
            | Preview::HideText(_)
            | Preview::HideCell { .. }
            | Preview::Erase(_)
            | Preview::InteractionLayer { .. } => None,
        }))
    {
        if cancelled() {
            return None;
        }
        // Shift only the transient draw geometry; payload lookups retain the original ID.
        let shape = Shape {
            bounds: shape.bounds + offset,
            ..shape
        };
        // Offscreen text/images do not need shaping or rasterization. Include the rotated bounds
        // and a conservative margin for arrowheads, pen stroke, and glyph overhang.
        if visible.intersect(rotated_extent(shape)).area() <= 0. {
            continue;
        }
        // Resolve per-object style once for all committed rendering paths.
        let faded = matches!(preview, Some(Preview::Erase(ids)) if ids.contains(&shape.id));
        let fade = if faded { 0.3 } else { 1. };
        let style = scene.style(shape.id);
        let ink = style.ink(color, fade);
        let mut object_paint = Paint::default();
        object_paint.set_color_rgba8(ink[0], ink[1], ink[2], ink[3]);
        object_paint.anti_alias = true;
        let paint = &object_paint;
        // Composite original image pixels in the same scene order with the existing transform.
        if shape.kind == ShapeKind::Image {
            if let Some(asset) = scene.image(shape.id) {
                image_import::paint(
                    &mut pixmap,
                    asset,
                    shape,
                    pixels_per_point,
                    fade * f32::from(style.opacity) / 100.,
                );
            }
            continue;
        }
        // A grid is a single scene object; draft grids use the default dimensions.
        if shape.kind == ShapeKind::Table {
            let hidden = match preview {
                Some(Preview::HideCell { id, row, col }) if id == shape.id => Some((row, col)),
                _ => None,
            };
            table_render::paint(
                &mut pixmap,
                scene.table(shape.id),
                shape,
                paint,
                pixels_per_point,
                hidden,
                (style, fade),
            );
            continue;
        }
        // Text uses shared layout and outlined glyphs, keeping its stacking order and transform.
        if shape.kind == ShapeKind::Text {
            if !matches!(preview, Some(Preview::HideText(id)) if id == shape.id)
                && let Some(text) = scene.text(shape.id)
            {
                text_render::paint(
                    &mut pixmap,
                    text,
                    shape,
                    paint,
                    pixels_per_point,
                    scene.text_wraps(shape.id),
                    style.text,
                );
            }
            continue;
        }
        // Pen samples are already transformed by the scene; keep the same canvas layer order.
        if shape.kind == ShapeKind::Pen {
            pen_render::paint(
                &mut pixmap,
                scene.pen_points(shape),
                paint,
                pixels_per_point,
                style,
            );
            continue;
        }
        // Share the exact outline/fill geometry with vector export.
        vector_paths(scene, shape, color, fade, |path, ink, stroke, matrix| {
            // A fully transparent source-over stroke/fill is a no-op. Complex
            // imported drawings have thousands of these; avoid their raster work.
            if ink[3] == 0 {
                return;
            }
            let mut paint = Paint::default();
            paint.set_color_rgba8(ink[0], ink[1], ink[2], ink[3]);
            paint.anti_alias = true;
            let matrix = matrix.post_scale(pixels_per_point, pixels_per_point);
            if let Some(stroke) = stroke {
                pixmap.stroke_path(&path, &paint, &stroke, matrix, None);
            } else {
                pixmap.fill_path(&path, &paint, FillRule::Winding, matrix, None);
            }
        });
    }
    // Live freehand preview uses exactly the same stroke painter as committed pen objects.
    if let Some(Preview::Pen(points)) = preview {
        pen_render::paint(
            &mut pixmap,
            points.iter().map(|p| *p + offset),
            &paint,
            pixels_per_point,
            ObjectStyle::default(),
        );
    }
    // Match the legacy selection: a neutral outline separate from the shape stroke.
    // The selected ID may belong to any shape; its existing bounds and angle drive the same handles.
    if let Some(rectangle) = scene.shapes().iter().find(|r| Some(r.id) == selected) {
        let rectangle = Shape {
            bounds: rectangle.bounds + offset,
            ..*rectangle
        };
        // The headless overlay uses the same ink-aware selection geometry at default zoom.
        let metrics = transform::SelectionMetrics::default()
            .with_ink(rectangle.kind, scene.style(rectangle.id));
        let bounds = metrics.selection_bounds(rectangle.bounds);
        // The outline and all handles rotate together with the object around the same center.
        let selection_transform =
            object_transform(rectangle.bounds, rectangle.angle, pixels_per_point);
        // Replace the separate segment rotation circle with real vertices and midpoint handles.
        if rectangle.kind.is_segment() {
            segment_render::handles(
                &mut pixmap,
                &scene.segment_points(rectangle),
                &paint,
                Transform::from_scale(pixels_per_point, pixels_per_point),
                color,
            );
        } else if let Some(rect) = tiny_skia::Rect::from_ltrb(
            bounds.x0 as f32,
            bounds.y0 as f32,
            bounds.x1 as f32,
            bounds.y1 as f32,
        ) {
            // Keep the existing theme stroke color rather than replacing it with blue.
            let outline = Stroke {
                width: 1.,
                ..Stroke::default()
            };
            pixmap.stroke_path(
                &PathBuilder::from_rect(rect),
                &paint,
                &outline,
                selection_transform,
                None,
            );
            // Paint the five dots from the same geometry used to identify resize hits.
            paint_transform_handles(
                &mut pixmap,
                rectangle.bounds,
                metrics,
                &paint,
                selection_transform,
                color,
            );
        }
    }
    (!cancelled()).then_some(pixmap)
}

/// Construct the single shared segment path. Patterned shafts and solid
/// heads are materialized as one outline so opacity is applied only once.
fn segment_vector_path(
    kind: ShapeKind,
    points: &[Point],
    style: ObjectStyle,
) -> Option<(tiny_skia::Path, Option<Stroke>)> {
    // The approved live arrowhead follows the actual final segment, not
    // the jittered stroke samples. Patterned shafts use a solid head.
    let head = (kind == ShapeKind::Arrow && points.len() >= 2).then(|| {
        let segment = drawcraft_scene::segment::Segment {
            start: points[points.len() - 2],
            end: points[points.len() - 1],
        };
        let [a, b] = segment.arrow_wings();
        [a, segment.end, b]
    });
    let points =
        if kind == ShapeKind::Arrow && style.roughness != Roughness::Architect && points.len() >= 2
        {
            let mut rough = rough_path(&points[..points.len() - 1], style.roughness);
            rough.push(*points.last().unwrap());
            rough
        } else {
            rough_path(points, style.roughness)
        };
    if let Some(head) = head.filter(|_| style.line != LineStyle::Solid) {
        // A single path-wide dash previously patterned the head as well.
        // Stroke the patterned shaft and solid wings into one filled
        // outline so their overlap receives opacity exactly once.
        let mut outline = PathBuilder::new();
        let mut shaft_stroke = styled_stroke(style);
        if let Some(path) = segment_render::path(ShapeKind::Line, &points)
            && let Some(dash) = shaft_stroke.dash.take()
            && let Some(dashed) = path.dash(&dash, 1.)
            && let Some(stroked) = dashed.stroke(&shaft_stroke, 1.)
        {
            outline.push_path(&stroked);
        }
        let head_stroke = styled_stroke(ObjectStyle {
            line: LineStyle::Solid,
            ..style
        });
        if let Some(path) = segment_render::path(ShapeKind::Line, &head)
            && let Some(stroked) = path.stroke(&head_stroke, 1.)
        {
            outline.push_path(&stroked);
        }
        outline.finish().map(|path| (path, None))
    } else {
        segment_render::path(kind, &points).map(|path| (path, Some(styled_stroke(style))))
    }
}

/// The same styled vector paths feed both canvas rasterization and SVG export.
fn vector_paths(
    scene: &Scene,
    shape: Shape,
    color: [u8; 4],
    fade: f32,
    mut emit: impl FnMut(tiny_skia::Path, [u8; 4], Option<Stroke>, Transform),
) {
    let style = scene.style(shape.id);
    let ink = style.ink(color, fade);
    if shape.kind.is_segment() {
        if let Some((path, stroke)) =
            segment_vector_path(shape.kind, &scene.segment_points(shape), style)
        {
            emit(path, ink, stroke, Transform::identity());
        }
        return;
    }
    let bounds = shape.bounds;
    let Some(rect) = tiny_skia::Rect::from_ltrb(
        bounds.x0 as f32,
        bounds.y0 as f32,
        bounds.x1 as f32,
        bounds.y1 as f32,
    ) else {
        return;
    };
    let Some(path) = shape_path(shape.kind, rect) else {
        return;
    };
    let matrix = object_transform(bounds, shape.angle, 1.);
    let polygon = if style.rounded
        || style.roughness != Roughness::Architect
        || style.pattern != FillPattern::Solid
    {
        area_polygon(shape, style.rounded)
    } else {
        Vec::new()
    };
    let fill_path = if style.rounded {
        polygon_path(&polygon, true).unwrap_or_else(|| path.clone())
    } else {
        path.clone()
    };
    if let Some(fill) = style.background(fade) {
        if style.pattern == FillPattern::Solid {
            emit(fill_path, fill, None, matrix);
        } else {
            let mut builder = PathBuilder::new();
            for [a, b] in hatch_segments(&polygon, style.pattern) {
                builder.move_to(a.x as f32, a.y as f32);
                builder.line_to(b.x as f32, b.y as f32);
            }
            if let Some(hatch) = builder.finish() {
                emit(
                    hatch,
                    fill,
                    Some(Stroke {
                        width: 1.5,
                        ..Default::default()
                    }),
                    matrix,
                );
            }
        }
    }
    if shape.kind == ShapeKind::Circle && style.roughness != Roughness::Architect {
        for points in ellipse_sketch_paths(shape, style.roughness) {
            if let Some(trace) = polygon_path(&points, false) {
                emit(trace, ink, Some(styled_stroke(style)), matrix);
            }
        }
        return;
    }
    let stroke_path = if style.rounded || style.roughness != Roughness::Architect {
        let mut points = polygon;
        if !points.is_empty() {
            points.push(points[0]);
        }
        polygon_path(&rough_path(&points, style.roughness), false).unwrap_or(path)
    } else {
        path
    };
    emit(stroke_path, ink, Some(styled_stroke(style)), matrix);
}

/// Conservative extent for culling, including rotated objects and stroke/arrow overhang.
fn rotated_extent(shape: Shape) -> Rect {
    let b = shape.bounds;
    let center = b.center();
    let mut extent = Rect::from_points(center, center);
    for p in [
        Point::new(b.x0, b.y0),
        Point::new(b.x1, b.y0),
        Point::new(b.x1, b.y1),
        Point::new(b.x0, b.y1),
    ] {
        extent = extent.union_pt(transform::rotate_point(p, center, shape.angle));
    }
    Rect::new(
        extent.x0 - 32.,
        extent.y0 - 32.,
        extent.x1 + 32.,
        extent.y1 + 32.,
    )
}

/// Rasterize only the selected text or table into a tightly bounded local texture.
/// The desktop can move and rotate this texture on the GPU without repainting other objects.
pub fn render_local_content(
    scene: &Scene,
    shape: Shape,
    density: f32,
    color: [u8; 4],
    max_side: u32,
) -> Option<(Pixmap, (f64, f64))> {
    render_local_content_styled(
        scene,
        shape,
        scene.style(shape.id),
        density,
        color,
        max_side,
    )
}

/// Render a selected content object with a temporary appearance, without
/// inserting a style into the saved scene or changing its layout geometry.
pub fn render_local_content_styled(
    scene: &Scene,
    mut shape: Shape,
    style: ObjectStyle,
    density: f32,
    color: [u8; 4],
    max_side: u32,
) -> Option<(Pixmap, (f64, f64))> {
    let w = shape.bounds.width();
    let h = shape.bounds.height();
    if !w.is_finite()
        || !h.is_finite()
        || w <= 0.
        || h <= 0.
        || density <= 0.
        || !density.is_finite()
    {
        return None;
    }
    // Retain the existing local allocation budget, but never exceed the
    // actual backend limit. Round density down if f32 conversion would
    // otherwise produce an extra pixel beyond the limit.
    let max_side = max_side.clamp(1, 4096);
    // The old two-point margin clipped wider table borders during selection.
    // Allow half the actual stroke plus antialias margin on each side;
    // text retains its original padding and the same hardware limit.
    let padding = if shape.kind == ShapeKind::Table {
        f64::from(style.width).max(2.) + 2.
    } else if shape.kind == ShapeKind::Text
        && matches!(
            style.text.family,
            drawcraft_scene::style::TextFamily::RougeScript
                | drawcraft_scene::style::TextFamily::Agbalumo
                | drawcraft_scene::style::TextFamily::Chewy
                | drawcraft_scene::style::TextFamily::Montez
                | drawcraft_scene::style::TextFamily::PlaywriteEs
        )
    {
        // Preserve the exact ink extent of bundled display faces during local compositing.
        text_render::script_ink_padding(
            scene.text(shape.id)?,
            shape,
            scene.text_wraps(shape.id),
            style.text,
        )
    } else {
        4.
    };
    let wanted = f64::from(density).min(f64::from(max_side) / (w + padding).max(h + padding));
    let mut density = wanted as f32;
    if f64::from(density) > wanted {
        density = density.next_down();
    }
    if density <= 0. {
        return None;
    }
    let width = (((w + padding) * f64::from(density)).ceil() as u32).clamp(1, max_side);
    let height = (((h + padding) * f64::from(density)).ceil() as u32).clamp(1, max_side);
    let extent = (
        f64::from(width) / f64::from(density),
        f64::from(height) / f64::from(density),
    );
    // Center the local object within its style-aware raster margin.
    shape.bounds = Rect::from_center_size(Point::new(extent.0 / 2., extent.1 / 2.), (w, h));
    shape.angle = 0.;
    let mut pixmap = Pixmap::new(width, height)?;
    let color = style.ink(color, 1.);
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
    paint.anti_alias = true;
    match shape.kind {
        ShapeKind::Text => text_render::paint(
            &mut pixmap,
            scene.text(shape.id)?,
            shape,
            &paint,
            density,
            scene.text_wraps(shape.id),
            style.text,
        ),
        ShapeKind::Table => table_render::paint(
            &mut pixmap,
            scene.table(shape.id),
            shape,
            &paint,
            density,
            None,
            (style, 1.),
        ),
        _ => return None,
    }
    Some((pixmap, extent))
}

/// Rasterize the shared arrow outline as a local white coverage mask.
/// The live GPU painter may tint this once; separate shaft/head strokes
/// cannot correctly composite a translucent arrow at their intersection.
/// Points and returned bounds are relative to the caller's arrow origin.
pub fn render_arrow_mask(
    points: &[Point],
    style: ObjectStyle,
    density: f32,
    max_side: u32,
) -> Option<(Pixmap, Rect)> {
    // The local drawing geometry must fit tiny-skia's f32 path coordinates.
    // Huge or collapsed invalid projections must not allocate a mask.
    if !density.is_finite()
        || density <= 0.
        || max_side < 4
        || points.len() < 2
        || points
            .iter()
            .any(|p| !(p.x as f32).is_finite() || !(p.y as f32).is_finite())
    {
        return None;
    }
    let (path, stroke) = segment_vector_path(ShapeKind::Arrow, points, style)?;
    // The materialized stroke gives its allocation bounds. Rasterize the
    // original path with the same transform-aware stroke operation as saved
    // arrows; pre-filling the local outline changes antialias edge rounding.
    let bounds = if let Some(stroke) = &stroke {
        path.stroke(stroke, 1.)?.bounds()
    } else {
        path.bounds()
    };
    let max_side = max_side.min(4096);
    let span = bounds.width().max(bounds.height());
    if !span.is_finite() || span <= 0. {
        return None;
    }
    // Reserve one physical pixel around the stroked outline and one for
    // rounding its bounds outward. Align the local mask to whole pixels so
    // native-density integer translations do not filter antialiased edges twice.
    let density = density.min((max_side - 3) as f32 / span);
    if !density.is_finite() || density <= 0. {
        return None;
    }
    let d = f64::from(density);
    let left = (f64::from(bounds.left()) * d).floor() - 1.;
    let top = (f64::from(bounds.top()) * d).floor() - 1.;
    let right = (f64::from(bounds.right()) * d).ceil() + 1.;
    let bottom = (f64::from(bounds.bottom()) * d).ceil() + 1.;
    let width = ((right - left) as u32).clamp(1, max_side);
    let height = ((bottom - top) as u32).clamp(1, max_side);
    let origin = Point::new(left / d, top / d);
    let extent = Rect::from_origin_size(
        origin,
        (
            f64::from(width) / f64::from(density),
            f64::from(height) / f64::from(density),
        ),
    );
    let mut pixmap = Pixmap::new(width, height)?;
    let mut paint = Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    paint.anti_alias = true;
    // render_scene_view shifts world points before constructing the stroke.
    // Use that same coordinate order for exact raster coverage; translating a
    // prebuilt f32 path slightly changes rounding at shallow arrowhead edges.
    let shifted: Vec<_> = points
        .iter()
        .map(|p| Point::new(p.x - origin.x, p.y - origin.y))
        .collect();
    let (path, stroke) = segment_vector_path(ShapeKind::Arrow, &shifted, style)?;
    let matrix = Transform::from_scale(density, density);
    if let Some(stroke) = stroke {
        pixmap.stroke_path(&path, &paint, &stroke, matrix, None);
    } else {
        pixmap.fill_path(&path, &paint, FillRule::Winding, matrix, None);
    }
    Some((pixmap, extent))
}

/// Translate the serializable stroke policy to the CPU renderer.
fn styled_stroke(style: ObjectStyle) -> Stroke {
    let width = style.width;
    Stroke {
        width,
        line_cap: if style.rounded || style.line == LineStyle::Dotted {
            tiny_skia::LineCap::Round
        } else {
            tiny_skia::LineCap::Butt
        },
        line_join: if style.rounded {
            tiny_skia::LineJoin::Round
        } else {
            tiny_skia::LineJoin::Miter
        },
        // Shared with SVG and the live vector renderer.
        dash: style
            .line
            .dash_lengths(width)
            .and_then(|lengths| StrokeDash::new(lengths.to_vec(), 0.)),
        ..Stroke::default()
    }
}

/// Convert shared world-space sampled geometry to a native raster path.
fn polygon_path(points: &[Point], close: bool) -> Option<tiny_skia::Path> {
    let mut b = PathBuilder::new();
    let p = points.first()?;
    b.move_to(p.x as f32, p.y as f32);
    for p in &points[1..] {
        b.line_to(p.x as f32, p.y as f32);
    }
    if close {
        b.close();
    }
    b.finish()
}

/// Build the outline in local bounds; the shared renderer applies rotation and scale.
fn shape_path(kind: ShapeKind, rect: tiny_skia::Rect) -> Option<tiny_skia::Path> {
    match kind {
        ShapeKind::Rectangle => Some(PathBuilder::from_rect(rect)),
        // The circle uses the same width and height controls as the other shapes.
        ShapeKind::Circle => PathBuilder::from_oval(rect),
        // Open paths are handled by the segment renderer before this area-only helper.
        ShapeKind::Line
        | ShapeKind::Arrow
        | ShapeKind::Pen
        | ShapeKind::Text
        | ShapeKind::Image
        | ShapeKind::Table => None,
        ShapeKind::Triangle => {
            // Use the same local triangle outline as the live path and SVG.
            let shape = Shape {
                kind,
                id: 0,
                bounds: Rect::new(
                    rect.left().into(),
                    rect.top().into(),
                    rect.right().into(),
                    rect.bottom().into(),
                ),
                angle: 0.,
            };
            polygon_path(&drawcraft_scene::style::triangle_points(shape.bounds), true)
        }
    }
}

/// Compose local rotation (tiny-skia uses degrees) with physical display scaling.
fn object_transform(bounds: Rect, angle: f64, density: f32) -> Transform {
    let center = bounds.center();
    Transform::from_rotate_at(angle.to_degrees() as f32, center.x as f32, center.y as f32)
        .post_scale(density, density)
}

/// Match the legacy handles: four hollow rounded squares and an unconnected hollow circle.
fn paint_transform_handles(
    pixmap: &mut Pixmap,
    bounds: Rect,
    metrics: transform::SelectionMetrics,
    paint: &Paint<'_>,
    scale: Transform,
    color: [u8; 4],
) {
    // Use the opposite surface tone so the handle fill obscures the selection line behind it.
    let mut fill = Paint::default();
    let surface = if color[0] > 128 { 23 } else { 255 };
    fill.set_color_rgba8(surface, surface, surface, 255);
    fill.anti_alias = true;
    let border = Stroke {
        width: 1.,
        ..Stroke::default()
    };
    let r = transform::HANDLE_RADIUS as f32;
    for corner in transform::Corner::ALL {
        let p = metrics.corner_handle(bounds, corner);
        let (x, y) = (p.x as f32, p.y as f32);
        let (l, t, rr, b) = (x - r, y - r, x + r, y + r);
        // Small rounded corners match the old outlined square handles.
        let q = 1.5;
        let mut path = PathBuilder::new();
        path.move_to(l + q, t);
        path.line_to(rr - q, t);
        path.quad_to(rr, t, rr, t + q);
        path.line_to(rr, b - q);
        path.quad_to(rr, b, rr - q, b);
        path.line_to(l + q, b);
        path.quad_to(l, b, l, b - q);
        path.line_to(l, t + q);
        path.quad_to(l, t, l + q, t);
        path.close();
        if let Some(path) = path.finish() {
            pixmap.fill_path(&path, &fill, tiny_skia::FillRule::Winding, scale, None);
            pixmap.stroke_path(&path, paint, &border, scale, None);
        }
    }
    // No stem: keep the approved separate rotation circle, now rotating with the selection.
    let rotation = metrics.rotation_handle(bounds);
    if let Some(dot) = PathBuilder::from_circle(rotation.x as f32, rotation.y as f32, r) {
        pixmap.fill_path(&dot, &fill, tiny_skia::FillRule::Winding, scale, None);
        pixmap.stroke_path(&dot, paint, &border, scale, None);
    }
}

#[cfg(test)]
mod tests {
    /// Eraser preview reduces the opacity of both vector and raster objects without deleting them.
    #[test]
    fn marked_eraser_objects_fade_without_touching_neighbors() {
        use drawcraft_scene::ImageAsset;
        let mut scene = Scene::default();
        let rect = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(10., 10., 50., 40.))
            .unwrap();
        let other = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(60., 10., 100., 40.))
            .unwrap();
        let image = scene
            .add_image(
                ImageAsset::from_rgba(1, 1, vec![255, 0, 0, 255]).unwrap(),
                Rect::new(110., 10., 150., 40.),
            )
            .unwrap();
        let marked = std::collections::HashSet::from([rect.id, image.id]);
        let normal = render_scene(&scene, None, None, 170, 60, 1., [0, 0, 0, 255]).unwrap();
        let faded = render_scene(
            &scene,
            Some(Preview::Erase(&marked)),
            None,
            170,
            60,
            1.,
            [0, 0, 0, 255],
        )
        .unwrap();
        assert!(faded.pixel(30, 10).unwrap().alpha() < normal.pixel(30, 10).unwrap().alpha());
        assert!(faded.pixel(130, 25).unwrap().alpha() < normal.pixel(130, 25).unwrap().alpha());
        assert_eq!(faded.pixel(80, 10), normal.pixel(80, 10));
        assert_eq!(scene.shapes().len(), 3);
        assert!(!marked.contains(&other.id));
    }

    use super::*;

    // Existing rectangle tests now specify ShapeKind::Rectangle explicitly; their pixel assertions are unchanged.
    /// Confirm that the renderer puts ink on an edge and leaves the interior transparent.
    #[test]
    fn rectangle_is_rasterized() {
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, Rect::new(10., 10., 40., 30.))
            .unwrap();
        // The first None means no draft rectangle; the added second None means no
        // selected object, preserving this test of ordinary rectangle rendering.
        let pixmap = render_shapes(&scene, None, None, 100, 100, 1., [32, 33, 36, 255]).unwrap();
        assert!(pixmap.pixel(10, 20).unwrap().alpha() > 0);
        assert_eq!(pixmap.pixel(25, 20).unwrap().alpha(), 0);
        assert_eq!(pixmap.pixel(0, 0).unwrap().alpha(), 0);
    }

    /// Selection adds a neutral outline outside the shape without changing its geometry.
    #[test]
    fn selected_rectangle_has_outline() {
        let mut scene = Scene::default();
        let rect = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(10., 10., 40., 30.))
            .unwrap();
        let pixmap =
            render_shapes(&scene, None, Some(rect.id), 100, 100, 1., [32, 33, 36, 255]).unwrap();
        // The outline has moved outside the stroke; the old pixel is now in the gap.
        let metrics =
            transform::SelectionMetrics::default().with_ink(rect.kind, scene.style(rect.id));
        let outline = pixmap
            .pixel(metrics.selection_bounds(rect.bounds).x0 as u32, 20)
            .unwrap();
        assert_eq!(pixmap.pixel(6, 20).unwrap().alpha(), 0);
        // Neutral outline replaces blue; its dark stroke must still be visible.
        assert!(outline.alpha() > 0);
        assert!(outline.red() < 80);
        assert_eq!(pixmap.pixel(25, 20).unwrap().alpha(), 0);
    }

    /// Every corner and the rotation dot are rasterized at the shared handle centers.
    #[test]
    fn five_transform_handles_are_visible() {
        let mut scene = Scene::default();
        let rectangle = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(40., 40., 100., 100.))
            .unwrap();
        let pixmap = render_shapes(
            &scene,
            None,
            Some(rectangle.id),
            150,
            150,
            1.,
            [32, 33, 36, 255],
        )
        .unwrap();
        let metrics = transform::SelectionMetrics::default()
            .with_ink(rectangle.kind, scene.style(rectangle.id));
        for point in transform::Corner::ALL
            .into_iter()
            .map(|corner| metrics.corner_handle(rectangle.bounds, corner))
            .chain([metrics.rotation_handle(rectangle.bounds)])
        {
            let pixel = pixmap.pixel(point.x as u32, point.y as u32).unwrap();
            // Hollow handles have an opaque light center, not a solid blue dot.
            assert_eq!(pixel.alpha(), 255);
            assert!(pixel.red() > 200);
        }
    }

    /// A rotated rectangle paints its newly oriented border rather than the old one.
    #[test]
    fn rotated_rectangle_rasterizes() {
        let mut scene = Scene::default();
        let r = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(20., 40., 80., 60.))
            .unwrap();
        scene.set_shape_angle(r.id, std::f64::consts::FRAC_PI_2);
        let pixmap = render_shapes(&scene, None, None, 100, 100, 1., [32, 33, 36, 255]).unwrap();
        assert!(pixmap.pixel(40, 50).unwrap().alpha() > 0);
        assert_eq!(pixmap.pixel(20, 50).unwrap().alpha(), 0);
    }
}

#[cfg(test)]
mod added_shape_tests {
    use super::*;

    /// Draft and committed paths agree, and the empty bounding-box corners remain transparent.
    #[test]
    fn triangle_and_circle_have_distinct_outlines() {
        let bounds = Rect::new(20., 20., 80., 80.);
        for (kind, edge) in [
            (ShapeKind::Triangle, (50, 20)),
            (ShapeKind::Circle, (20, 50)),
        ] {
            let mut scene = Scene::default();
            let color = [32, 33, 36, 255];
            let draft =
                render_shapes(&scene, Some((kind, bounds, 0.)), None, 100, 100, 1., color).unwrap();
            scene.add_shape(kind, bounds).unwrap();
            let committed = render_shapes(&scene, None, None, 100, 100, 1., color).unwrap();
            assert_eq!(draft.data(), committed.data());
            assert!(committed.pixel(edge.0, edge.1).unwrap().alpha() > 0);
            assert_eq!(committed.pixel(20, 20).unwrap().alpha(), 0);
            assert_eq!(committed.pixel(50, 50).unwrap().alpha(), 0);
        }
    }
}

#[cfg(test)]
mod viewport_tests {
    use super::*;

    /// A world region with a negative origin renders the same scene without translating saved objects.
    #[test]
    fn pan_zoom_raster_world_geometry() {
        let mut scene = Scene::default();
        let shape = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(-120., -100., -70., -50.))
            .unwrap();
        let original = scene.clone();
        let image = render_scene_view(
            &scene,
            None,
            None,
            RenderViewport {
                width: 300,
                height: 300,
                pixels_per_point: 2.,
                origin: Point::new(-150., -150.),
            },
            [32, 33, 36, 255],
        )
        .unwrap();
        assert!(image.pixel(60, 150).unwrap().alpha() > 0);
        assert!(image.pixel(160, 150).unwrap().alpha() > 0);
        assert_eq!(image.pixel(110, 150).unwrap().alpha(), 0);
        assert_eq!(scene, original);
        assert_eq!(scene.shapes(), &[shape]);
    }
}

#[cfg(test)]
mod property_render_tests {
    use super::*;
    /// A dotted line uses the same round, three-width-spaced dots as the
    /// live renderer; exporting or deselecting must not turn them into pills.
    #[test]
    fn dotted_raster_matches_round_dot_spacing() {
        let mut scene = Scene::default();
        let shape = scene
            .add_segment(
                ShapeKind::Line,
                drawcraft_scene::segment::Segment {
                    start: Point::new(20., 50.),
                    end: Point::new(100., 50.),
                },
            )
            .unwrap();
        assert!(scene.set_style(
            shape.id,
            ObjectStyle {
                width: 4.,
                line: LineStyle::Dotted,
                ..Default::default()
            }
        ));
        let raster = render_scene(&scene, None, None, 120, 100, 1., [0, 0, 0, 255]).unwrap();
        assert!(raster.pixel(20, 50).unwrap().alpha() > 100);
        assert!(raster.pixel(32, 50).unwrap().alpha() > 100);
        assert_eq!(
            raster.pixel(24, 50).unwrap().alpha(),
            0,
            "round dot must not become a capsule"
        );
        let svg = vector_export::render_svg_elements(&scene, [0, 0, 0, 255]).unwrap();
        assert!(svg.contains("stroke-dasharray=\"0 12\""));
        // Rasterize the exported vector too: the zero-length dash must
        // actually survive an SVG consumer, not just appear in its markup.
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="100" viewBox="0 0 120 100">{svg}</svg>"#
        );
        let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).unwrap();
        let mut exported = Pixmap::new(120, 100).unwrap();
        resvg::render(&tree, Transform::identity(), &mut exported.as_mut());
        assert!(exported.pixel(20, 50).unwrap().alpha() > 100);
        assert!(exported.pixel(32, 50).unwrap().alpha() > 100);
        assert_eq!(exported.pixel(24, 50).unwrap().alpha(), 0);
    }

    /// Verify the existing raster backend supports zero-length, round-cap
    /// dashes before changing the shared dotted style.
    #[test]
    fn zero_length_round_dash_draws_dots() {
        let mut pixmap = Pixmap::new(120, 100).unwrap();
        let mut builder = PathBuilder::new();
        builder.move_to(20., 50.);
        builder.line_to(100., 50.);
        let path = builder.finish().unwrap();
        let mut paint = Paint::default();
        paint.set_color_rgba8(0, 0, 0, 255);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: 4.,
            line_cap: tiny_skia::LineCap::Round,
            dash: StrokeDash::new(vec![0., 12.], 0.),
            ..Default::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        assert!(pixmap.pixel(20, 50).unwrap().alpha() > 100);
        assert!(pixmap.pixel(32, 50).unwrap().alpha() > 100);
        assert_eq!(pixmap.pixel(24, 50).unwrap().alpha(), 0);
    }

    /// The previous script clipping fixture and new display faces must retain
    /// every ink pixel in local textures at both 1x and 2x display densities.
    #[test]
    fn bundled_display_fonts_local_textures_preserve_ink() {
        use drawcraft_scene::style::{TextFamily, TextFormat};
        let text = "fjgyL love you";
        for family in [
            TextFamily::RougeScript,
            TextFamily::Agbalumo,
            TextFamily::Chewy,
            TextFamily::Montez,
            TextFamily::PlaywriteEs,
        ] {
            let format = TextFormat {
                family,
                size: 72.,
                ..Default::default()
            };
            let (w, h) = measure_styled_text(text, None, format);
            let mut scene = Scene::default();
            let shape = scene
                .add_text(text.into(), Rect::new(0., 0., w, h))
                .unwrap();
            let style = ObjectStyle {
                text: format,
                ..Default::default()
            };
            assert!(scene.set_style(shape.id, style));
            for density in [1., 2.] {
                let (local, extent) =
                    render_local_content(&scene, shape, density, [0, 0, 0, 255], 4096).unwrap();
                let pad = 16.;
                let moved = Rect::from_center_size(
                    Point::new(extent.0 / 2. + pad, extent.1 / 2. + pad),
                    (w, h),
                );
                scene.set_shape_bounds(shape.id, moved);
                let margin = (pad * density as f64) as u32;
                let full = render_scene(
                    &scene,
                    None,
                    None,
                    local.width() + 2 * margin,
                    local.height() + 2 * margin,
                    density,
                    [0, 0, 0, 255],
                )
                .unwrap();
                let ink = |p: &Pixmap| {
                    p.data()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter(|px| px[3] > 0)
                        .count()
                };
                assert_eq!(
                    ink(&local),
                    ink(&full),
                    "local texture clipped {family:?} ink at {density}x"
                );
                for x in 0..local.width() {
                    assert_eq!(local.pixel(x, 0).unwrap().alpha(), 0);
                    assert_eq!(local.pixel(x, local.height() - 1).unwrap().alpha(), 0);
                }
            }
        }
    }

    #[test]
    fn styled_shape_fill_and_opacity_render_actual_pixels() {
        let mut scene = Scene::default();
        let shape = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(10., 10., 80., 80.))
            .unwrap();
        let style = ObjectStyle {
            stroke: Some([200, 0, 0, 255]),
            fill: Some([0, 0, 240, 255]),
            width: 4.,
            opacity: 50,
            ..Default::default()
        };
        scene.set_style(shape.id, style);
        let pix = render_scene(&scene, None, None, 100, 100, 1., [0, 0, 0, 255]).unwrap();
        let center = pix.pixel(40, 40).unwrap();
        assert!(center.blue() > 100 && center.alpha() >= 127 && center.alpha() <= 129);
        assert!(pix.pixel(10, 40).unwrap().red() > 90);
        scene.set_style(
            shape.id,
            ObjectStyle {
                pattern: FillPattern::Crosshatch,
                ..style
            },
        );
        let patterned = render_scene(&scene, None, None, 100, 100, 1., [0, 0, 0, 255]).unwrap();
        assert_ne!(patterned.data(), pix.data());
    }
    /// Rasterize each mode: the outline must visibly change while the interior remains stable.
    #[test]
    fn ellipse_roughness_changes_rendered_ink_not_the_fill() {
        let mut scene = Scene::default();
        let shape = scene
            .add_shape(ShapeKind::Circle, Rect::new(30., 30., 430., 270.))
            .unwrap();
        let mut renders = Vec::new();
        for roughness in [
            Roughness::Architect,
            Roughness::Artist,
            Roughness::Cartoonist,
        ] {
            scene.set_style(
                shape.id,
                ObjectStyle {
                    roughness,
                    fill: Some([220, 230, 240, 255]),
                    ..Default::default()
                },
            );
            let image = render_scene(&scene, None, None, 460, 300, 1., [0, 0, 0, 255]).unwrap();
            assert_eq!(image.pixel(230, 150).unwrap().blue(), 240);
            assert_eq!(scene.shapes()[0], shape);
            renders.push(image);
        }
        assert_ne!(renders[0].data(), renders[1].data());
        assert_ne!(renders[1].data(), renders[2].data());
        // Overlapping strokes cover more dark pixels than a single hand-traced outline.
        let ink_count = |image: &Pixmap| {
            image
                .pixels()
                .iter()
                .filter(|p| p.alpha() > 128 && p.red() < 80)
                .count()
        };
        assert!(ink_count(&renders[2]) > ink_count(&renders[1]));
    }

    #[test]
    fn formatted_parley_text_uses_actual_size_and_spacing() {
        use drawcraft_scene::style::TextFormat;
        let normal = measure_styled_text("one two\nthree", None, TextFormat::default());
        let big = measure_styled_text(
            "one two\nthree",
            None,
            TextFormat {
                size: 40.,
                spacing: Some(1.6),
                ..Default::default()
            },
        );
        assert!(big.0 > normal.0 * 1.5 && big.1 > normal.1 * 1.5);
    }
}

#[cfg(test)]
mod stability_handle_ink_tests {
    use super::*;

    /// Red object ink does not determine neutral selection chrome in either theme.
    #[test]
    fn custom_shape_style_keeps_theme_handle_surface() {
        let mut scene = Scene::default();
        let shape = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(40., 40., 90., 90.))
            .unwrap();
        scene.set_style(
            shape.id,
            ObjectStyle {
                stroke: Some([255, 0, 0, 255]),
                ..Default::default()
            },
        );
        let corner = transform::SelectionMetrics::default()
            .with_ink(shape.kind, scene.style(shape.id))
            .corner_handle(shape.bounds, transform::Corner::TopLeft);
        for (theme, expected) in [([32, 33, 36, 255], 255), ([236, 238, 242, 255], 23)] {
            let pix = render_shapes(&scene, None, Some(shape.id), 150, 150, 1., theme).unwrap();
            let pixel = pix.pixel(corner.x as u32, corner.y as u32).unwrap();
            assert_eq!(
                (pixel.red(), pixel.green(), pixel.blue()),
                (expected, expected, expected)
            );
        }
    }
}

#[cfg(test)]
mod settled_render_tests {
    use super::*;
    use std::cell::Cell;
    #[test]
    fn cancellable_renderer_stops_between_objects_and_matches_normal_render() {
        let mut scene = Scene::default();
        for i in 0..20 {
            let x = f64::from(i) * 15.;
            scene
                .add_shape(ShapeKind::Rectangle, Rect::new(x, 0., x + 12., 50.))
                .unwrap();
        }
        let viewport = RenderViewport {
            width: 320,
            height: 200,
            pixels_per_point: 1.,
            origin: Point::ZERO,
        };
        let color = [8, 9, 10, 255];
        let expected = render_scene_view(&scene, None, None, viewport, color).unwrap();
        let same =
            render_scene_view_cancellable(&scene, None, None, viewport, color, || false).unwrap();
        assert_eq!(expected.data(), same.data());
        let checks = Cell::new(0);
        assert!(
            render_scene_view_cancellable(&scene, None, None, viewport, color, || {
                checks.set(checks.get() + 1);
                checks.get() > 5
            })
            .is_none()
        );
        assert_eq!(checks.get(), 6);
    }

    /// Evaluate a tiled full render against the existing visible-region raster.
    /// Synthetic mixed geometry spans tile boundaries; no renderer swap.
    #[test]
    #[ignore = "opt-in release tile evaluation"]
    fn measure_tile_evaluation() {
        let mut scene = Scene::default();
        for i in 0..500 {
            let x = f64::from(i % 20) * 25.;
            let y = f64::from(i / 20) * 20.;
            scene
                .add_shape(ShapeKind::Rectangle, Rect::new(x, y, x + 30., y + 30.))
                .unwrap();
        }
        scene
            .add_text(
                "Text $x^2$ crossing tile".into(),
                Rect::new(190., 245., 420., 285.),
            )
            .unwrap();
        let viewport = RenderViewport {
            width: 512,
            height: 512,
            pixels_per_point: 1.,
            origin: Point::ZERO,
        };
        let color = [0, 0, 0, 255];
        let _ = render_scene_view(&scene, None, None, viewport, color);
        let start = std::time::Instant::now();
        let full = render_scene_view(&scene, None, None, viewport, color).unwrap();
        let full_time = start.elapsed();
        let start = std::time::Instant::now();
        let mut pixels = vec![0u8; 512 * 512 * 4];
        let mut first_tile = std::time::Duration::ZERO;
        for ty in 0..2 {
            for tx in 0..2 {
                let tile_start = std::time::Instant::now();
                let tile = render_scene_view(
                    &scene,
                    None,
                    None,
                    RenderViewport {
                        width: 256,
                        height: 256,
                        pixels_per_point: 1.,
                        origin: Point::new(f64::from(tx) * 256., f64::from(ty) * 256.),
                    },
                    color,
                )
                .unwrap();
                if tx == 0 && ty == 0 {
                    first_tile = tile_start.elapsed();
                }
                for y in 0..256 {
                    let dest = ((ty as usize * 256 + y) * 512 + tx as usize * 256) * 4;
                    pixels[dest..dest + 1024]
                        .copy_from_slice(&tile.data()[y * 1024..(y + 1) * 1024]);
                }
            }
        }
        let tile_time = start.elapsed();
        let differences = full
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(pixels.as_chunks::<4>().0.iter())
            .filter(|(a, b)| a != b)
            .count();
        println!(
            "full {:.3} ms; four tiles {:.3} ms; one tile {:.3} ms; differing pixels {}",
            full_time.as_secs_f64() * 1000.,
            tile_time.as_secs_f64() * 1000.,
            first_tile.as_secs_f64() * 1000.,
            differences
        );
    }
}

#[cfg(test)]
mod phase_five_bench {
    use super::*;
    use std::{hint::black_box, time::Instant};
    #[test]
    #[ignore = "opt-in release text/math and SVG decoding benchmark"]
    fn measure_text_math_and_svg_import() {
        let paragraphs: Vec<_> = (1..=96)
            .map(|i| format!(r"Example {i}: $\frac{{x^2}}{{{i}+1}}$ and $V=IR$"))
            .collect();
        for text in &paragraphs {
            black_box(measure_styled_text(text, Some(240.), Default::default()));
        }
        let start = Instant::now();
        for _ in 0..10 {
            for text in &paragraphs {
                black_box(measure_styled_text(text, Some(240.), Default::default()));
            }
        }
        let layouts = start.elapsed();
        let mut scene = Scene::default();
        for (i, text) in paragraphs.iter().take(40).enumerate() {
            let x = (i % 4) as f64 * 250.;
            let y = (i / 4) as f64 * 65.;
            scene
                .add_text(text.clone(), Rect::new(x, y, x + 240., y + 60.))
                .unwrap();
        }
        let table = scene
            .add_table(
                drawcraft_scene::table::Table::new(6, 5).unwrap(),
                Rect::new(0., 660., 750., 925.),
            )
            .unwrap();
        for row in 0..6 {
            for col in 0..5 {
                scene.set_cell(table.id, row, col, format!("Cell {row},{col}: Ω"));
            }
        }
        let viewport = RenderViewport {
            width: 1024,
            height: 960,
            pixels_per_point: 1.,
            origin: Point::ZERO,
        };
        let color = [0, 0, 0, 255];
        let expected = render_scene_view(&scene, None, None, viewport, color).unwrap();
        let start = Instant::now();
        for _ in 0..6 {
            let actual = render_scene_view(&scene, None, None, viewport, color).unwrap();
            assert_eq!(actual.data(), expected.data());
            black_box(actual);
        }
        let render = start.elapsed();
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="100"><rect width="320" height="100" fill="white"/><text x="10" y="40" font-family="DejaVu Sans" font-size="20">DrawCraft Ω</text></svg>"#.as_bytes();
        let expected = decode_image(svg, Some("svg")).unwrap().asset;
        let start = Instant::now();
        for _ in 0..12 {
            let actual = decode_image(svg, Some("svg")).unwrap().asset;
            assert_eq!(actual, expected);
            black_box(actual);
        }
        let imports = start.elapsed();
        println!(
            "960 repeated mixed layouts {:.3} ms; 6 full mixed text+math+table frames {:.3} ms; 12 identical SVG decodes {:.3} ms",
            layouts.as_secs_f64() * 1000.,
            render.as_secs_f64() * 1000.,
            imports.as_secs_f64() * 1000.
        );
    }
}
