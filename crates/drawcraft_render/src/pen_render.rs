//! Rasterize freehand samples with a consistent, antialiased, round two-point stroke.

use drawcraft_scene::{ObjectStyle, Point};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// Use the same painter for draft and committed ink, including a single-point dot.
pub(super) fn paint(
    pixmap: &mut Pixmap,
    mut points: impl Iterator<Item = Point>,
    paint: &Paint<'_>,
    density: f32,
    style: ObjectStyle,
) {
    let Some(first) = points.next() else {
        return;
    };
    let scale = Transform::from_scale(density, density);
    let Some(second) = points.next() else {
        // A click without movement is a round dot with the same diameter as the pen stroke.
        if let Some(dot) =
            PathBuilder::from_circle(first.x as f32, first.y as f32, style.width * 0.5)
        {
            pixmap.fill_path(&dot, paint, FillRule::Winding, scale, None);
        }
        return;
    };
    let mut path = PathBuilder::new();
    path.move_to(first.x as f32, first.y as f32);
    path.line_to(second.x as f32, second.y as f32);
    for point in points {
        path.line_to(point.x as f32, point.y as f32);
    }
    let stroke = Stroke {
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..super::styled_stroke(style)
    };
    if let Some(path) = path.finish() {
        pixmap.stroke_path(&path, paint, &stroke, scale, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Preview, render_scene};
    use drawcraft_scene::Scene;

    /// Draft and saved ink match, and the blank space inside a stroke remains transparent.
    #[test]
    fn live_and_saved_pen_look_identical() {
        let points = [
            Point::new(20., 20.),
            Point::new(20., 80.),
            Point::new(80., 80.),
        ];
        let mut scene = Scene::default();
        let color = [32, 33, 36, 255];
        let draft = render_scene(
            &scene,
            Some(Preview::Pen(&points)),
            None,
            100,
            100,
            1.,
            color,
        )
        .unwrap();
        scene.add_pen(points.to_vec()).unwrap();
        let saved = render_scene(&scene, None, None, 100, 100, 1., color).unwrap();
        assert_eq!(draft.data(), saved.data());
        assert!(saved.pixel(20, 50).unwrap().alpha() > 0);
        assert!(saved.pixel(50, 80).unwrap().alpha() > 0);
        assert_eq!(saved.pixel(50, 50).unwrap().alpha(), 0);
        // One pointer tap paints a round dot instead of disappearing.
        scene.add_pen(vec![Point::new(60., 30.)]).unwrap();
        let with_dot = render_scene(&scene, None, None, 100, 100, 1., color).unwrap();
        assert!(with_dot.pixel(60, 30).unwrap().alpha() > 0);
    }
}
