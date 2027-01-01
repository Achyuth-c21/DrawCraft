//! Draw table tracks and wrapped cell text with the same geometry used for editing.
use drawcraft_scene::{Point, Rect, Shape, table::Table, transform};
use tiny_skia::{FillRule, Mask, Paint, PathBuilder, Pixmap};

/// Paint a grid in one stroke, then paint nonempty cells at their natural font size.
pub(super) fn paint(
    pixmap: &mut Pixmap,
    table: Option<&Table>,
    shape: Shape,
    ink: &Paint<'_>,
    density: f32,
    hidden: Option<(usize, usize)>,
    appearance: (drawcraft_scene::ObjectStyle, f32),
) {
    // Carry style and eraser fade together; they resolve one appearance.
    let (style, fade) = appearance;
    let bounds = shape.bounds;
    let (rows, cols) = table.map_or((Table::DEFAULT_ROWS, Table::DEFAULT_COLUMNS), |t| {
        (t.rows(), t.columns())
    });
    let Some(rect) = tiny_skia::Rect::from_ltrb(
        bounds.x0 as f32,
        bounds.y0 as f32,
        bounds.x1 as f32,
        bounds.y1 as f32,
    ) else {
        return;
    };
    let mut path = PathBuilder::new();
    path.push_rect(rect);
    for col in 1..cols {
        let x = table
            .and_then(|t| t.cell_bounds(bounds, 0, col))
            .map_or(bounds.x0 + bounds.width() * col as f64 / cols as f64, |b| {
                b.x0
            }) as f32;
        path.move_to(x, rect.top());
        path.line_to(x, rect.bottom());
    }
    for row in 1..rows {
        let y = table.and_then(|t| t.cell_bounds(bounds, row, 0)).map_or(
            bounds.y0 + bounds.height() * row as f64 / rows as f64,
            |b| b.y0,
        ) as f32;
        path.move_to(rect.left(), y);
        path.line_to(rect.right(), y);
    }
    let matrix = super::object_transform(bounds, shape.angle, density);
    // Fill the entire table behind cell text and grid lines.
    if let Some(fill) = style.background(fade) {
        let mut paint = Paint::default();
        paint.set_color_rgba8(fill[0], fill[1], fill[2], fill[3]);
        paint.anti_alias = true;
        pixmap.fill_path(
            &PathBuilder::from_rect(rect),
            &paint,
            FillRule::Winding,
            matrix,
            None,
        );
    }
    if let Some(path) = path.finish() {
        pixmap.stroke_path(&path, ink, &super::styled_stroke(style), matrix, None);
    }
    let Some(table) = table else {
        return;
    };
    for row in 0..rows {
        for col in 0..cols {
            if hidden == Some((row, col)) {
                continue;
            }
            let Some(text) = table.cell(row, col).filter(|text| !text.is_empty()) else {
                continue;
            };
            let Some(cell) = table.cell_bounds(bounds, row, col) else {
                continue;
            };
            // Wrap with the shared paragraph layout, never shrink the font to fit a cell.
            let padding = Table::PADDING;
            let clip = cell.inset(-padding);
            if clip.width() <= 0. || clip.height() <= 0. {
                continue;
            }
            // Do not ask the line breaker to wrap an automatic column even at nearly equal floating-point widths.
            let wrap = table.column_wraps(col).then_some(clip.width());
            let (w, h) = super::text_render::measure_text(text, wrap);
            let text_bounds = Rect::from_origin_size(Point::new(clip.x0, clip.y0), (w, h));
            let center = text_bounds.center();
            let rotated_center = transform::rotate_point(center, bounds.center(), shape.angle);
            let text_shape = Shape {
                bounds: text_bounds + (rotated_center - center),
                ..shape
            };
            // Most cells fit: allocate a clip mask only for text that actually overflows.
            let mask = if w > clip.width() || h > clip.height() {
                let Some(mut mask) = Mask::new(pixmap.width(), pixmap.height()) else {
                    continue;
                };
                let Some(rect) = tiny_skia::Rect::from_ltrb(
                    clip.x0 as f32,
                    clip.y0 as f32,
                    clip.x1 as f32,
                    clip.y1 as f32,
                ) else {
                    continue;
                };
                mask.fill_path(
                    &PathBuilder::from_rect(rect),
                    FillRule::Winding,
                    true,
                    matrix,
                );
                Some(mask)
            } else {
                None
            };
            super::text_render::paint_with_clip(
                pixmap,
                text,
                text_shape,
                ink,
                density,
                mask.as_ref(),
                wrap,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Preview, render_scene};
    use drawcraft_scene::Scene;

    /// Actual font shaping has to wrap an unbroken string and explicit line breaks.
    #[test]
    fn shared_measurement_wraps_unbroken_text_and_newlines() {
        let text = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
        let natural = crate::measure_text(text, None);
        let wrapped = crate::measure_text(text, Some(50.));
        assert!(wrapped.1 > natural.1);
        assert!(wrapped.0 <= 50.);
        assert!(crate::measure_text("one\ntwo", None).1 > crate::measure_text("one", None).1);
    }

    /// Local preview padding must hold the entire thick table border. Grid
    /// crossings in the same stroke should preserve the requested alpha.
    #[test]
    fn thick_table_local_preview_preserves_border_and_alpha() {
        let mut scene = Scene::default();
        let shape = scene
            .add_table(Table::new(2, 2).unwrap(), Rect::new(30., 30., 190., 130.))
            .unwrap();
        let style = drawcraft_scene::ObjectStyle {
            width: 12.,
            opacity: 50,
            ..Default::default()
        };
        assert!(scene.set_style(shape.id, style));
        let (preview, extent) =
            crate::render_local_content(&scene, shape, 1., [0, 0, 0, 255], 2048).unwrap();
        let left = (extent.0 - shape.bounds.width()) / 2.;
        let top = (extent.1 - shape.bounds.height()) / 2.;
        assert!(
            left >= 7. && top >= 7.,
            "full thickness plus antialias margin"
        );
        // Both border and grid crossings should be fully inside the local raster.
        assert_eq!(preview.pixel(0, 0).unwrap().alpha(), 0);
        let table = scene.table(shape.id).unwrap();
        let cell = table.cell_bounds(shape.bounds, 1, 1).unwrap();
        let x = (left + cell.x0 - shape.bounds.x0) as u32;
        let y = (top + cell.y0 - shape.bounds.y0) as u32;
        let crossing = preview.pixel(x, y).unwrap().alpha();
        let track = preview.pixel(x, y - 15).unwrap().alpha();
        assert_eq!(crossing, track, "grid intersection must not double blend");
        assert_eq!(track, 128);
    }

    /// Grid lines remain visible; hidden and overflowing cell content cannot erase adjacent cells.
    #[test]
    fn table_renders_and_hides_only_active_cell() {
        let mut scene = Scene::default();
        let shape = scene
            .add_table(Table::new(2, 2).unwrap(), Rect::new(10., 10., 170., 80.))
            .unwrap();
        scene.update_table(shape.id, |table| {
            // Enter the content first, then narrow the column to exercise genuine wrapping.
            table.edit(
                0,
                0,
                "Extremely long text for a fixed cell".into(),
                crate::measure_text,
            );
            table.resize_column(0, 80., crate::measure_text)
        });
        scene.set_cell(shape.id, 1, 1, "B".into());
        let render =
            |preview| render_scene(&scene, preview, None, 200, 100, 1., [0, 0, 0, 255]).unwrap();
        let normal = render(None);
        let hidden = render(Some(Preview::HideCell {
            id: shape.id,
            row: 0,
            col: 0,
        }));
        assert_ne!(normal.data(), hidden.data());
        // The neighboring cell must remain pixel-identical even when text overflows.
        for y in 15..40 {
            for x in 94..165 {
                assert_eq!(normal.pixel(x, y), hidden.pixel(x, y));
            }
        }
        assert!(normal.pixel(90, 20).unwrap().alpha() > 0);
    }
}
