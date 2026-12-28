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
