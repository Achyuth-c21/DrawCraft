//! Validate an untrusted deserialized document before replacing the live scene.
use super::{Scene, Shape, ShapeKind, segment::Segment, transform, valid_bounds};
use std::collections::HashMap;

/// The same affected-path validation is used for live transforms and full
/// document validation. Ordinary area shapes need no segment work.
pub(super) fn segment_geometry_valid(shape: Shape, offsets: Option<&[kurbo::Vec2]>) -> bool {
    if !shape.kind.is_segment() {
        return true;
    }
    if let Some(offsets) = offsets {
        let center = shape.bounds.center();
        offsets.iter().all(|offset| {
            transform::rotate_point(center + *offset, center, shape.angle).is_finite()
        })
    } else {
        let segment = Segment::from_shape(shape);
        segment.start.is_finite() && segment.end.is_finite()
    }
}

impl Scene {
    /// Reject malformed geometry, dangling payloads and duplicate identifiers.
    pub fn validate(&self) -> Result<(), String> {
        let mut kinds = HashMap::with_capacity(self.shapes.len());
        for shape in &self.shapes {
            if shape.id == 0
                || shape.id > self.next_id
                || kinds.insert(shape.id, shape.kind).is_some()
                || !valid_bounds(shape.bounds)
                || !shape.angle.is_finite()
            {
                return Err("Invalid object identifier or geometry".into());
            }
            // Every payload-bearing object needs exactly its matching data.
            let ok = match shape.kind {
                ShapeKind::Text => self
                    .texts
                    .get(&shape.id)
                    .is_some_and(|t| !t.trim().is_empty()),
                // All serialized offsets may be finite while their transformed
                // canvas coordinates overflow. Validate without allocating a second path.
                ShapeKind::Line | ShapeKind::Arrow => {
                    segment_geometry_valid(*shape, self.bends.get(&shape.id).map(Vec::as_slice))
                }
                ShapeKind::Image => self.images.get(&shape.id).is_some_and(|i| i.valid()),
                ShapeKind::Pen => self.pen_strokes.get(&shape.id).is_some_and(|p| p.valid()),
                ShapeKind::Table => self.tables.get(&shape.id).is_some_and(|t| {
                    let (w, h) = t.dimensions();
                    t.valid()
                        && (w - shape.bounds.width()).abs() <= 1e-6 * w.max(1.)
                        && (h - shape.bounds.height()).abs() <= 1e-6 * h.max(1.)
                }),
                ShapeKind::Rectangle | ShapeKind::Triangle | ShapeKind::Circle => true,
            };
            if !ok {
                return Err(format!("Invalid content for object {}", shape.id));
            }
        }
        // Reject payloads detached from a matching shape rather than silently losing data.
        let matches = |id: &u64, kind: ShapeKind| kinds.get(id) == Some(&kind);
        if self
            .styles
            .iter()
            .any(|(id, style)| !kinds.contains_key(id) || !style.valid())
            || self
                .wrapped_text
                .iter()
                .any(|id| !matches(id, ShapeKind::Text))
            || self.texts.keys().any(|id| !matches(id, ShapeKind::Text))
            || self.images.keys().any(|id| !matches(id, ShapeKind::Image))
            || self
                .pen_strokes
                .keys()
                .any(|id| !matches(id, ShapeKind::Pen))
            || self.tables.keys().any(|id| !matches(id, ShapeKind::Table))
            || self.bends.iter().any(|(id, p)| {
                !kinds.get(id).is_some_and(|k| k.is_segment())
                    // An attached arrow may temporarily collapse to a two-offset path.
                    || p.len() < if matches(id, ShapeKind::Arrow) { 2 } else { 3 }
                    || p.iter().any(|v| !v.is_finite())
            })
        {
            return Err("Unexpected or invalid object payload".into());
        }
        // Attachments are scene-local and must identify a supported target and anchor.
        if !self.connectors_valid() {
            return Err("Invalid arrow attachment".into());
        }
        // Persistent groups must reference only existing, uniquely grouped objects.
        if !self.groups_valid(&kinds.keys().copied().collect()) {
            return Err("Invalid group membership".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod finite_geometry_tests {
    use super::*;
    use crate::{Point, Rect, segment::Segment};

    /// Finite endpoint fields alone do not guarantee usable dimensions/center.
    /// Reject overflow before it enters the document, not only when saving.
    #[test]
    fn invalid_derived_bounds_are_rejected_before_mutation() {
        let mut scene = Scene::default();
        let invalid = Rect::new(-1e308, 0., 1e308, 20.);
        assert!(invalid.is_finite() && !invalid.width().is_finite());
        assert!(scene.add_shape(ShapeKind::Rectangle, invalid).is_none());
        let shape = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(10., 10., 50., 50.))
            .unwrap();
        let before = scene.clone();
        assert!(!scene.set_shape_bounds(shape.id, invalid));
        assert_eq!(scene, before);
        assert!(
            scene
                .add_shape(ShapeKind::Rectangle, Rect::new(0., 0., 1e200, 1e200))
                .is_some()
        );
        assert!(
            scene.validate().is_ok(),
            "finite large geometry is not arbitrarily capped"
        );
    }

    /// A malformed stored bend can overflow even though all serialized f64s are finite.
    #[test]
    fn nonfinite_reconstructed_bend_is_rejected() {
        let mut scene = Scene::default();
        let arrow = scene
            .add_segment(
                ShapeKind::Arrow,
                Segment {
                    start: Point::ZERO,
                    end: Point::new(100., 0.),
                },
            )
            .unwrap();
        assert!(scene.set_shape_bounds(arrow.id, Rect::new(4e307, 0., 5e307, 10.)));
        scene.bends.insert(
            arrow.id,
            vec![kurbo::Vec2::ZERO, kurbo::Vec2::new(1.6e308, 0.)],
        );
        assert!(
            scene
                .segment_points(scene.shapes()[0])
                .iter()
                .any(|p| !p.is_finite())
        );
        assert!(scene.validate().is_err());
    }
    #[test]
    fn affected_table_rejects_invalid_metrics_without_touching_other_objects() {
        let mut scene = Scene::default();
        let table = scene
            .add_table(
                crate::table::Table::new(2, 2).unwrap(),
                Rect::new(0., 0., 200., 100.),
            )
            .unwrap();
        scene
            .add_shape(ShapeKind::Rectangle, Rect::new(300., 0., 350., 50.))
            .unwrap();
        let before = scene.clone();
        let version = scene.object_revision(table.id);
        assert!(!scene.update_table(table.id, |t| {
            t.edit(0, 0, "invalid".into(), |_, _| (f64::NAN, 10.))
        }));
        assert_eq!(scene, before);
        assert_eq!(scene.object_revision(table.id), version);
        assert!(scene.validate().is_ok());
    }
}
