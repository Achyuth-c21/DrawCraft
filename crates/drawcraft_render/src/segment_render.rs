//! Polyline outlines, arrowheads and editable path handles.

use drawcraft_scene::{Point, ShapeKind, segment::Segment, transform};
use tiny_skia::{Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

/// Draw every directed vertex in order; an arrowhead belongs only to the final segment.
pub(super) fn path(kind: ShapeKind, points: &[Point]) -> Option<Path> {
    let first = *points.first()?;
    let mut path = PathBuilder::new();
    path.move_to(first.x as f32, first.y as f32);
    for point in &points[1..] {
        path.line_to(point.x as f32, point.y as f32);
    }
    if kind == ShapeKind::Arrow && points.len() >= 2 {
        let segment = Segment {
            start: points[points.len() - 2],
            end: points[points.len() - 1],
        };
        let [a, b] = segment.arrow_wings();
        path.move_to(a.x as f32, a.y as f32);
        path.line_to(segment.end.x as f32, segment.end.y as f32);
        path.line_to(b.x as f32, b.y as f32);
    }
    path.finish()
}

/// Paint hollow real vertices and smaller on-line midpoint handles, matching the reference.
pub(super) fn handles(
    pixmap: &mut Pixmap,
    points: &[Point],
    paint: &Paint<'_>,
    scale: Transform,
    color: [u8; 4],
) {
    let mut fill = Paint::default();
    // Keep the same theme-sensitive hollow dot appearance.
    let surface = if color[0] > 128 { 23 } else { 255 };
    fill.set_color_rgba8(surface, surface, surface, 255);
    fill.anti_alias = true;
    let border = Stroke {
        width: 1.,
        ..Stroke::default()
    };
    // Midpoints are smaller than vertices; dragging or double-clicking creates a full-size handle.
    let midpoints = points
        .windows(2)
        .map(|pair| (pair[0].midpoint(pair[1]), 3.));
    let vertices = points
        .iter()
        .copied()
        .map(|p| (p, transform::HANDLE_RADIUS as f32));
    for (point, radius) in midpoints.chain(vertices) {
        if let Some(dot) = PathBuilder::from_circle(point.x as f32, point.y as f32, radius) {
            pixmap.fill_path(&dot, &fill, tiny_skia::FillRule::Winding, scale, None);
            pixmap.stroke_path(&dot, paint, &border, scale, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_shapes;
    use drawcraft_scene::Scene;

    /// The opaque local coverage texture must contain the same union as
    /// ordinary saved-arrow rendering, including patterned shafts.
    #[test]
    fn local_arrow_mask_matches_committed_stroke_coverage() {
        use drawcraft_scene::{ObjectStyle, style::LineStyle};
        let points = [Point::new(0., 0.), Point::new(80., 0.)];
        for line in [LineStyle::Solid, LineStyle::Dashed, LineStyle::Dotted] {
            let style = ObjectStyle {
                width: 12.,
                line,
                stroke: Some([255; 4]),
                ..Default::default()
            };
            let (mask, bounds) = crate::render_arrow_mask(&points, style, 1., 4096).unwrap();
            let mut scene = Scene::default();
            let shape = scene
                .add_segment(
                    ShapeKind::Arrow,
                    Segment {
                        start: points[0],
                        end: points[1],
                    },
                )
                .unwrap();
            assert!(scene.set_style(shape.id, style));
            let expected = crate::render_scene_view(
                &scene,
                None,
                None,
                crate::RenderViewport {
                    width: mask.width(),
                    height: mask.height(),
                    pixels_per_point: 1.,
                    origin: bounds.origin(),
                },
                [255; 4],
            )
            .unwrap();
            let differences: Vec<_> = mask
                .pixels()
                .iter()
                .zip(expected.pixels())
                .enumerate()
                .filter_map(|(i, (a, b))| (a != b).then_some((i, a.alpha(), b.alpha())))
                .collect();
            println!(
                "{line:?}: {} different pixels of {}, max alpha difference {}, examples {:?}",
                differences.len(),
                mask.pixels().len(),
                differences
                    .iter()
                    .map(|(_, a, b)| a.abs_diff(*b))
                    .max()
                    .unwrap_or(0),
                &differences[..differences.len().min(8)]
            );
            assert!(differences.is_empty(), "{line:?} coverage pixels differ");
            // Existing display limits cap a long arrow's temporary pixels,
            // not the source path or the user's saved geometry.
            let (small, _) = crate::render_arrow_mask(&points, style, 5., 32).unwrap();
            assert!(small.width() <= 32 && small.height() <= 32);
        }
        assert!(
            crate::render_arrow_mask(
                &[Point::ZERO, Point::new(1e200, 0.)],
                ObjectStyle::default(),
                1.,
                4096
            )
            .is_none()
        );
    }

    /// Patterned shafts retain the solid head used in the live canvas.
    /// Draw the stroke once so the head/shaft overlap cannot darken opacity.
    #[test]
    fn patterned_arrow_retains_solid_head_and_uniform_alpha() {
        let mut scene = Scene::default();
        let arrow = scene
            .add_segment(
                ShapeKind::Arrow,
                Segment {
                    start: Point::new(20., 50.),
                    end: Point::new(100., 50.),
                },
            )
            .unwrap();
        let solid = drawcraft_scene::ObjectStyle {
            width: 2.,
            opacity: 50,
            ..Default::default()
        };
        assert!(scene.set_style(arrow.id, solid));
        let reference = render_shapes(&scene, None, None, 120, 100, 1., [0, 0, 0, 255]).unwrap();
        for line in [
            drawcraft_scene::style::LineStyle::Dashed,
            drawcraft_scene::style::LineStyle::Dotted,
        ] {
            assert!(scene.set_style(arrow.id, drawcraft_scene::ObjectStyle { line, ..solid }));
            let raster = render_shapes(&scene, None, None, 120, 100, 1., [0, 0, 0, 255]).unwrap();
            // Compare the head away from the centerline, where only the two
            // wings contribute; an exported pattern must not remove its ink.
            for y in (40..48).chain(52..60) {
                for x in 86..106 {
                    assert_eq!(
                        raster.pixel(x, y),
                        reference.pixel(x, y),
                        "{line:?} head at {x},{y}"
                    );
                }
            }
            assert!(
                raster.pixels().iter().all(|p| p.alpha() <= 128),
                "overlap double-blended"
            );
            // The shared outline also reaches actual SVG consumers, including
            // head opacity. Check pixels after parsing the exported vector.
            let elements =
                crate::vector_export::render_svg_elements(&scene, [0, 0, 0, 255]).unwrap();
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="100" viewBox="0 0 120 100">{elements}</svg>"#
            );
            let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).unwrap();
            let mut exported = Pixmap::new(120, 100).unwrap();
            resvg::render(&tree, Transform::identity(), &mut exported.as_mut());
            assert!(exported.pixels().iter().all(|p| p.alpha() <= 128));
            for y in (40..48).chain(52..60) {
                for x in 86..106 {
                    assert_eq!(
                        exported.pixel(x, y),
                        raster.pixel(x, y),
                        "{line:?} SVG head at {x},{y}"
                    );
                }
            }
        }
    }

    /// A reversed arrow has its head at the final point, and its draft equals the committed pixels.
    #[test]
    fn reverse_arrow_and_line_render_correctly() {
        let segment = Segment {
            start: Point::new(90., 50.),
            end: Point::new(20., 50.),
        };
        let (bounds, angle) = segment.geometry().unwrap();
        let mut scene = Scene::default();
        let color = [32, 33, 36, 255];
        let draft = render_shapes(
            &scene,
            Some((ShapeKind::Arrow, bounds, angle)),
            None,
            120,
            100,
            1.,
            color,
        )
        .unwrap();
        let arrow = scene.add_segment(ShapeKind::Arrow, segment).unwrap();
        let committed = render_shapes(&scene, None, None, 120, 100, 1., color).unwrap();
        assert_eq!(draft.data(), committed.data());
        // Arrowhead points left, so its upper wing appears to the right of the final tip.
        assert!(committed.pixel(30, 45).unwrap().alpha() > 0);
        assert_eq!(committed.pixel(80, 45).unwrap().alpha(), 0);
        let selected = render_shapes(&scene, None, Some(arrow.id), 120, 100, 1., color).unwrap();
        assert!(selected.pixel(20, 50).unwrap().red() > 200);
        assert!(selected.pixel(90, 50).unwrap().red() > 200);
        let mut line_scene = Scene::default();
        line_scene.add_segment(ShapeKind::Line, segment).unwrap();
        let line = render_shapes(&line_scene, None, None, 120, 100, 1., color).unwrap();
        assert!(line.pixel(50, 50).unwrap().alpha() > 0);
        assert_eq!(line.pixel(30, 45).unwrap().alpha(), 0);
    }

    /// A bent arrow follows every vertex and has a final upward head, not the initial horizontal direction.
    #[test]
    fn bent_arrow_renders_midpoint_handles_and_final_head() {
        let mut scene = Scene::default();
        let points = [
            Point::new(20., 70.),
            Point::new(80., 70.),
            Point::new(80., 20.),
        ];
        let arrow = scene
            .add_segment(
                ShapeKind::Arrow,
                Segment {
                    start: points[0],
                    end: points[2],
                },
            )
            .unwrap();
        assert!(scene.set_polyline(arrow.id, &points));
        let color = [32, 33, 36, 255];
        let image = render_shapes(&scene, None, None, 120, 100, 1., color).unwrap();
        assert!(image.pixel(50, 70).unwrap().alpha() > 0);
        assert!(image.pixel(80, 45).unwrap().alpha() > 0);
        assert!(image.pixel(75, 30).unwrap().alpha() > 0);
        assert_eq!(image.pixel(50, 45).unwrap().alpha(), 0);
        let selected = render_shapes(&scene, None, Some(arrow.id), 120, 100, 1., color).unwrap();
        // Both segment midpoints and the real bend are visible, with light centers.
        for (x, y) in [(50, 70), (80, 45), (80, 70)] {
            assert!(selected.pixel(x, y).unwrap().red() > 200);
        }
    }
}
