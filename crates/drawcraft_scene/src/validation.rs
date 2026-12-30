//! Validate an untrusted deserialized document before replacing the live scene.
use super::{Scene, ShapeKind};
use std::collections::HashMap;

impl Scene {
    /// Reject malformed geometry, dangling payloads and duplicate identifiers.
    pub fn validate(&self) -> Result<(), String> {
        let mut kinds = HashMap::with_capacity(self.shapes.len());
        for shape in &self.shapes {
            if shape.id == 0
                || shape.id > self.next_id
                || kinds.insert(shape.id, shape.kind).is_some()
                || !shape.bounds.is_finite()
                || !shape.angle.is_finite()
                || !shape.bounds.width().is_finite()
                || !shape.bounds.height().is_finite()
                || shape.bounds.width() <= 0.
                || shape.bounds.height() <= 0.
                || !shape.bounds.center().is_finite()
            {
                return Err("Invalid object identifier or geometry".into());
            }
            // Every payload-bearing object needs exactly its matching data.
            let ok = match shape.kind {
                ShapeKind::Text => self
                    .texts
                    .get(&shape.id)
                    .is_some_and(|t| !t.trim().is_empty()),
                ShapeKind::Image => self.images.get(&shape.id).is_some_and(|i| i.valid()),
                ShapeKind::Pen => self.pen_strokes.get(&shape.id).is_some_and(|p| p.valid()),
                ShapeKind::Table => self.tables.get(&shape.id).is_some_and(|t| {
                    let (w, h) = t.dimensions();
                    t.valid()
                        && (w - shape.bounds.width()).abs() <= 1e-6 * w.max(1.)
                        && (h - shape.bounds.height()).abs() <= 1e-6 * h.max(1.)
                }),
                _ => true,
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
