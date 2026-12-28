//! CPU rasterization for the rectangle drawing milestone.

use drawcraft_scene::{Rect, Scene};
use tiny_skia::{Paint, PathBuilder, Pixmap, Stroke, Transform};

/// Render committed rectangles and the transient preview into a transparent RGBA layer.
/// Geometry is in logical canvas points; pixels_per_point preserves display density.
/// The color is supplied by the app's existing light/dark palette.
pub fn render_rectangles(
    scene: &Scene,
    preview: Option<Rect>,
    width: u32,
    height: u32,
    pixels_per_point: f32,
    color: [u8; 4],
) -> Option<Pixmap> {
    if !pixels_per_point.is_finite()
        || pixels_per_point <= 0.
        || (scene.rectangles().is_empty() && preview.is_none())
    {
        return None;
    }
    let mut pixmap = Pixmap::new(width, height)?;
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
    paint.anti_alias = true;
    let stroke = Stroke {
        width: 2.,
        ..Stroke::default()
    };
    let transform = Transform::from_scale(pixels_per_point, pixels_per_point);
    // Rasterize only valid shapes; an initial zero-area draft is harmless.
    for bounds in scene.rectangles().iter().map(|r| r.bounds).chain(preview) {
        if let Some(rect) = tiny_skia::Rect::from_ltrb(
            bounds.x0 as f32,
            bounds.y0 as f32,
            bounds.x1 as f32,
            bounds.y1 as f32,
        ) {
            let path = PathBuilder::from_rect(rect);
            pixmap.stroke_path(&path, &paint, &stroke, transform, None);
        }
    }
    Some(pixmap)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Confirm that the renderer puts ink on an edge and leaves the interior transparent.
    #[test]
    fn rectangle_is_rasterized() {
        let mut scene = Scene::default();
        scene.add_rectangle(Rect::new(10., 10., 40., 30.)).unwrap();
        let pixmap = render_rectangles(&scene, None, 100, 100, 1., [32, 33, 36, 255]).unwrap();
        assert!(pixmap.pixel(10, 20).unwrap().alpha() > 0);
        assert_eq!(pixmap.pixel(25, 20).unwrap().alpha(), 0);
        assert_eq!(pixmap.pixel(0, 0).unwrap().alpha(), 0);
    }
}
