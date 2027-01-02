//! Editable reusable scene fragments. IDs are local to each fragment and drawing.
use super::{Point, Scene};
use std::collections::{HashMap, HashSet};

impl Scene {
    /// Capture a selection, retaining its stacking, geometry, styles and complete groups.
    pub fn fragment(&self, ids: &[u64]) -> Result<Self, String> {
        let ids: HashSet<_> = ids.iter().copied().collect();
        if ids.is_empty() || !ids.iter().all(|id| self.shape(*id).is_some()) {
            return Err("Select at least one existing object".into());
        }
        let mut fragment = self.clone();
        // Retain only selected records; use the normal removal API to prune payloads and groups.
        for shape in &self.shapes {
            if !ids.contains(&shape.id) {
                fragment.remove_shape(shape.id);
            }
        }
        fragment.validate()?;
        Ok(fragment)
    }

    /// Append a fragment at a new center, keeping its original editable content and group structure.
    pub fn append_fragment(&mut self, fragment: &Self, center: Point) -> Result<Vec<u64>, String> {
        fragment.validate()?;
        if !center.is_finite() || fragment.shapes.is_empty() {
            return Err("Cannot insert an empty or invalid selection".into());
        }
        let bounds = fragment
            .shapes
            .iter()
            .map(|s| s.bounds)
            .reduce(|a, b| a.union(b))
            .unwrap();
        let delta = center - bounds.center();
        // Allocate the entire result before touching the original scene; failure is atomic.
        let mut result = self.clone();
        let mut remap = HashMap::new();
        let mut ids = Vec::new();
        for original in &fragment.shapes {
            let id = result
                .next_id
                .checked_add(1)
                .ok_or("Object ID limit reached")?;
            result.next_id = id;
            let mut shape = *original;
            shape.id = id;
            shape.bounds = shape.bounds + delta;
            remap.insert(original.id, id);
            ids.push(id);
            result.runtime.appended(id, result.shapes.len());
            result.shapes.push(shape);
            // Every shape-owned payload is copied by its new ID; Arc-backed assets remain cheap to clone.
            macro_rules! copy_payload {
                ($field:ident) => {
                    if let Some(value) = fragment.$field.get(&original.id) {
                        result.$field.insert(id, value.clone());
                    }
                };
            }
            copy_payload!(bends);
            copy_payload!(pen_strokes);
            copy_payload!(texts);
            copy_payload!(images);
            copy_payload!(tables);
            copy_payload!(styles);
            if fragment.wrapped_text.contains(&original.id) {
                result.wrapped_text.insert(id);
            }
        }
        // Remap both the arrow ID and its targets; a copied fragment never points back to the original.
        for (&arrow, anchors) in &fragment.connectors {
            let anchors = anchors.map(|a| {
                a.map(|mut a| {
                    a.target = remap[&a.target];
                    a
                })
            });
            result.connectors.insert(remap[&arrow], anchors);
        }
        // Groups are remapped, never linked back to the source document.
        result.groups.extend(
            fragment
                .groups
                .iter()
                .map(|g| g.iter().map(|id| remap[id]).collect()),
        );
        result.validate()?;
        *self = result;
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Point, Rect, Scene, ShapeKind};
    #[test]
    fn independent_group_copy_preserves_content_and_order() {
        let mut scene = Scene::default();
        let a = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(10., 10., 40., 40.))
            .unwrap();
        let b = scene
            .add_text("Math $x^2$".into(), Rect::new(50., 10., 100., 40.))
            .unwrap();
        scene.set_text_wrap(b.id, true);
        assert!(scene.group_shapes(&[a.id, b.id]));
        let fragment = scene.fragment(&[a.id, b.id]).unwrap();
        let ids = scene
            .append_fragment(&fragment, Point::new(200., 200.))
            .unwrap();
        assert_ne!(ids, [a.id, b.id]);
        assert_eq!(scene.group_of(ids[0]), Some(ids.as_slice()));
        assert_eq!(scene.text(ids[1]), Some("Math $x^2$"));
        assert!(scene.text_wraps(ids[1]));
        scene.remove_shape(ids[1]);
        assert_eq!(fragment.text(b.id), Some("Math $x^2$"));
        assert!(scene.validate().is_ok());
    }
}
