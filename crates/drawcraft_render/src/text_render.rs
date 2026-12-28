//! Shared text layout and vector glyph rendering, independent of desktop widgets.

use drawcraft_scene::Shape;
use parley::{FontContext, Layout, LayoutContext, PositionedLayoutItem, StyleProperty};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlinePen},
};
use std::{borrow::Cow, cell::RefCell, sync::Arc};
use tiny_skia::{FillRule, Mask, Paint, PathBuilder, Pixmap, Transform};

/// Default canvas text size in logical points, also used by the desktop editor.
pub const TEXT_SIZE: f32 = 20.;

/// Reuse font discovery and layout scratch space on each rendering thread.
struct TextLayout {
    fonts: FontContext,
    context: LayoutContext<()>,
}
impl TextLayout {
    /// Initialize the reusable font database and scratch layout resources.
    fn new() -> Self {
        let mut fonts = FontContext::new();
        // Register the existing bundled Inter font instead of requiring a machine-local install.
        fonts.collection.register_fonts(
            parley::fontique::Blob::new(Arc::new(
                include_bytes!("../../../assets/fonts/inter/Inter-Regular.ttf").as_slice(),
            )),
            None,
        );
        Self {
            fonts,
            context: LayoutContext::new(),
        }
    }

    /// Layout at a stable base size; the object's bounds later scale the glyphs like other shapes.
    fn layout(&mut self, text: &str, wrap: Option<f64>) -> Layout<()> {
        let mut builder = self.context.ranged_builder(&mut self.fonts, text, 1., true);
        builder.push_default(StyleProperty::FontFamily(parley::FontFamily::Source(
            Cow::Borrowed("Inter, sans-serif"),
        )));
        builder.push_default(StyleProperty::FontSize(TEXT_SIZE));
        // Use emergency line breaks for long unbroken words when a table column is constrained.
        if wrap.is_some() {
            builder.push_default(StyleProperty::OverflowWrap(parley::OverflowWrap::Anywhere));
        }
        let mut layout = builder.build(text);
        layout.break_all_lines(wrap.map(|w| w.max(1.) as f32));
        layout
    }
}

thread_local! {
    // Font discovery stays cached on the renderer thread instead of repeating per text object.
    static LAYOUT: RefCell<TextLayout> = RefCell::new(TextLayout::new());
}

/// Measure the natural text extent in the same layout used for drawing and selection.
pub fn text_size(text: &str) -> (f64, f64) {
    measure_text(text, None)
}

/// Measure natural or wrapped text with the exact same font and shaping as rasterization.
pub fn measure_text(text: &str, wrap: Option<f64>) -> (f64, f64) {
    LAYOUT.with(|ctx| {
        let layout = ctx.borrow_mut().layout(text, wrap);
        (
            f64::from(layout.width().max(2.)),
            f64::from(layout.height().max(TEXT_SIZE)),
        )
    })
}

/// Convert font-coordinate outlines (Y up) into the paragraph's canvas coordinates (Y down).
struct GlyphPen<'a> {
    // Append outlines to one paragraph path for a single fill operation.
    path: &'a mut PathBuilder,
    x: f32,
    baseline: f32,
}
impl OutlinePen for GlyphPen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.x + x, self.baseline - y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.x + x, self.baseline - y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.path.quad_to(
            self.x + cx,
            self.baseline - cy,
            self.x + x,
            self.baseline - y,
        );
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.path.cubic_to(
            self.x + cx0,
            self.baseline - cy0,
            self.x + cx1,
            self.baseline - cy1,
            self.x + x,
            self.baseline - y,
        );
    }
    fn close(&mut self) {
        self.path.close();
    }
}

/// Shape text once, then fill the outlined glyphs using the same scale and angle as the object.
pub(super) fn paint(
    pixmap: &mut Pixmap,
    text: &str,
    shape: Shape,
    paint: &Paint<'_>,
    density: f32,
) {
    paint_with_clip(pixmap, text, shape, paint, density, None, None);
}

/// Draw fixed-size cell text, optionally clipping ink to the rotated cell.
pub(super) fn paint_with_clip(
    pixmap: &mut Pixmap,
    text: &str,
    shape: Shape,
    paint: &Paint<'_>,
    density: f32,
    mask: Option<&Mask>,
    wrap: Option<f64>,
) {
    LAYOUT.with(|ctx| {
        let layout = ctx.borrow_mut().layout(text, wrap);
        let width = layout.width().max(2.);
        let height = layout.height().max(TEXT_SIZE);
        let mut path = PathBuilder::new();
        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let font = run.run().font();
                let Ok(font_ref) = FontRef::from_index(font.data.as_ref(), font.index) else {
                    continue;
                };
                let outlines = font_ref.outline_glyphs();
                for glyph in run.positioned_glyphs() {
                    if let Some(outline) = outlines.get(GlyphId::new(glyph.id)) {
                        let mut pen = GlyphPen {
                            path: &mut path,
                            x: glyph.x,
                            baseline: glyph.y,
                        };
                        let settings = DrawSettings::unhinted(
                            Size::new(run.run().font_size()),
                            LocationRef::default(),
                        );
                        // Missing or non-outline glyphs are skipped rather than panicking.
                        let _ = outline.draw(settings, &mut pen);
                    }
                }
            }
        }
        if let Some(path) = path.finish() {
            let bounds = shape.bounds;
            let center = bounds.center();
            // Fit natural text to the current bounds, rotate around the center, then scale for DPI.
            let transform = Transform::from_scale(
                bounds.width() as f32 / width,
                bounds.height() as f32 / height,
            )
            .post_translate(bounds.x0 as f32, bounds.y0 as f32)
            .post_concat(Transform::from_rotate_at(
                shape.angle.to_degrees() as f32,
                center.x as f32,
                center.y as f32,
            ))
            .post_scale(density, density);
            pixmap.fill_path(&path, paint, FillRule::Winding, transform, mask);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Preview, render_scene};
    use drawcraft_scene::{Rect, Scene};

    /// Shared layout measures multiline content and shared rasterization actually paints glyphs.
    #[test]
    fn measured_text_produces_ink_and_hides_while_editing() {
        let text = "DrawCraft
Text";
        let (width, height) = text_size(text);
        assert!(width > 20. && height > TEXT_SIZE as f64);
        let mut scene = Scene::default();
        let shape = scene
            .add_text(text.into(), Rect::new(10., 10., 10. + width, 10. + height))
            .unwrap();
        let color = [32, 33, 36, 255];
        let image = render_scene(&scene, None, None, 250, 140, 1., color).unwrap();
        assert!(
            image
                .data()
                .chunks_exact(4)
                .filter(|pixel| pixel[3] > 0)
                .count()
                > 100
        );
        // The editor hides only the original text; the scene content stays intact.
        let hidden = render_scene(
            &scene,
            Some(Preview::HideText(shape.id)),
            None,
            250,
            140,
            1.,
            color,
        )
        .unwrap();
        assert!(hidden.data().iter().all(|v| *v == 0));
        assert_eq!(scene.text(shape.id), Some(text));
        // Rotation must produce differently positioned glyph pixels through the shared renderer.
        scene.set_shape_angle(shape.id, std::f64::consts::FRAC_PI_2);
        let rotated = render_scene(&scene, None, None, 250, 140, 1., color).unwrap();
        assert_ne!(rotated.data(), image.data());
    }
}
