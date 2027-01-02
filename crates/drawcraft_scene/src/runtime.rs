//! Derived scene indexes and local content versions. None is persistent data.
use crate::{Scene, Shape};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Typed runtime identity. Existing saved fields and CLI numeric IDs remain u64;
/// the index cannot accidentally use a coordinate, layer number or revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjectId(u64);
impl From<u64> for ObjectId {
    fn from(id: u64) -> Self {
        Self(id)
    }
}
impl ObjectId {
    pub fn get(self) -> u64 {
        self.0
    }
}

/// A cache key changes on content mutations, including deletion/reuse of IDs.
/// A clone, document load or history replay receives a fresh generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjectRevision {
    generation: u64,
    revision: u64,
}

/// Consumers must invalidate all previous cache entries for All. IDs also
/// include removed objects; query the scene to determine if they still exist.
#[derive(Debug, PartialEq, Eq)]
pub enum DirtyObjects {
    All,
    Ids(HashSet<u64>),
}

#[derive(Debug)]
pub(super) struct SceneRuntime {
    indices: OnceLock<HashMap<ObjectId, usize>>,
    generation: u64,
    revision: u64,
    versions: HashMap<u64, u64>,
    dirty: DirtyObjects,
    pub(super) adjacency: OnceLock<HashMap<u64, Vec<u64>>>,
}

impl Default for SceneRuntime {
    fn default() -> Self {
        Self {
            indices: OnceLock::new(),
            generation: NEXT_GENERATION.fetch_add(1, Ordering::Relaxed),
            revision: 0,
            versions: HashMap::new(),
            dirty: DirtyObjects::All,
            adjacency: OnceLock::new(),
        }
    }
}

// Snapshots never copy caches. Equality compares only stored document data.
impl Clone for SceneRuntime {
    fn clone(&self) -> Self {
        Self::default()
    }
}
impl PartialEq for SceneRuntime {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl SceneRuntime {
    pub(super) fn indices(&self, shapes: &[Shape]) -> &HashMap<ObjectId, usize> {
        self.indices.get_or_init(|| {
            shapes
                .iter()
                .enumerate()
                .map(|(i, s)| (ObjectId::from(s.id), i))
                .collect()
        })
    }
    pub(super) fn invalidate_index(&mut self) {
        self.indices.take();
    }
    pub(super) fn invalidate_order(&mut self) {
        self.invalidate_index();
        // Stacking matters for composition even if individual pixels are unchanged.
        self.dirty = DirtyObjects::All;
    }
    pub(super) fn appended(&mut self, id: u64, index: usize) {
        if let Some(indices) = self.indices.get_mut() {
            indices.insert(ObjectId::from(id), index);
        }
        self.changed(id);
    }
    pub(super) fn changed(&mut self, id: u64) {
        self.revision = self.revision.wrapping_add(1);
        self.versions.insert(id, self.revision);
        self.mark_dirty(id);
    }
    pub(super) fn removed(&mut self, id: u64) {
        self.versions.remove(&id);
        self.mark_dirty(id);
    }
    fn mark_dirty(&mut self, id: u64) {
        // Bound stale/deleted ID retention when no renderer drains the queue.
        if let DirtyObjects::Ids(ids) = &mut self.dirty {
            ids.insert(id);
            if ids.len() > 8192 {
                self.dirty = DirtyObjects::All;
            }
        }
    }
}

impl Scene {
    pub fn object(&self, id: ObjectId) -> Option<&Shape> {
        self.shape(id.get())
    }

    /// Derived identity for an object's raster/vector content; not a saved ID.
    pub fn object_revision(&self, id: u64) -> Option<ObjectRevision> {
        self.shape(id)?;
        Some(ObjectRevision {
            generation: self.runtime.generation,
            revision: self.runtime.versions.get(&id).copied().unwrap_or_default(),
        })
    }

    /// Drain changes since the last consumer checkpoint. New/replaced scenes
    /// require a full refresh; this never changes saved document equality.
    pub fn take_dirty_objects(&mut self) -> DirtyObjects {
        std::mem::replace(&mut self.runtime.dirty, DirtyObjects::Ids(HashSet::new()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Attachment, ObjectStyle, Point, Rect, SceneDelta, ShapeKind, segment::Segment};

    #[test]
    fn index_and_versions_follow_order_insertion_deletion_and_history() {
        let mut scene = Scene::default();
        let bounds = Rect::new(0., 0., 30., 30.);
        let a = scene.add_shape(ShapeKind::Rectangle, bounds).unwrap();
        let b = scene.add_text("text".into(), bounds).unwrap();
        assert_eq!(scene.object(ObjectId::from(a.id)), Some(&a));
        assert_eq!(scene.take_dirty_objects(), DirtyObjects::All);
        let version_a = scene.object_revision(a.id).unwrap();
        let version_b = scene.object_revision(b.id).unwrap();
        let original = scene.clone();
        assert_eq!(scene, original);
        assert!(scene.set_shape_angle(a.id, 0.5));
        assert_ne!(scene.object_revision(a.id), Some(version_a));
        assert_eq!(scene.object_revision(b.id), Some(version_b));
        assert_eq!(
            scene.take_dirty_objects(),
            DirtyObjects::Ids(HashSet::from([a.id]))
        );
        assert!(scene.step_stacking(&[a.id], true));
        assert_eq!(scene.shapes()[1].id, a.id);
        assert_eq!(scene.shape(a.id), Some(&scene.shapes()[1]));
        assert_eq!(scene.take_dirty_objects(), DirtyObjects::All);
        assert!(scene.remove_shape(b.id));
        assert!(scene.shape(b.id).is_none());
        assert_eq!(
            scene.take_dirty_objects(),
            DirtyObjects::Ids(HashSet::from([b.id]))
        );
        let c = scene.add_shape(ShapeKind::Circle, bounds).unwrap();
        assert_eq!(scene.shape(c.id), Some(&c));
        let changed = scene.clone();
        let delta = SceneDelta::between(&original, &scene).unwrap();
        let before_undo = scene.object_revision(a.id);
        assert!(delta.apply_backward(&mut scene));
        assert_eq!(scene, original);
        assert_ne!(scene.object_revision(a.id), before_undo);
        assert_eq!(scene.take_dirty_objects(), DirtyObjects::All);
        assert_eq!(scene.shape(b.id), Some(&b));
        assert!(delta.apply_forward(&mut scene));
        assert_eq!(scene, changed);
        assert_eq!(scene.shape(c.id), Some(&c));
        assert!(scene.validate().is_ok());
    }

    #[test]
    fn targeted_connector_refresh_matches_full_refresh_and_rebinding() {
        let mut scene = Scene::default();
        let a = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(0., 0., 30., 30.))
            .unwrap();
        let b = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(100., 0., 130., 30.))
            .unwrap();
        let arrow = scene
            .add_segment(
                ShapeKind::Arrow,
                Segment {
                    start: Point::new(30., 15.),
                    end: Point::new(100., 15.),
                },
            )
            .unwrap();
        let anchor_a = Attachment {
            target: a.id,
            anchor: 1,
            offset: 0.5,
        };
        let anchor_b = Attachment {
            target: b.id,
            anchor: 3,
            offset: 0.5,
        };
        assert!(scene.set_attachments(arrow.id, [Some(anchor_a), Some(anchor_b)]));
        let mut full = scene.clone();
        for (id, bounds) in [
            (a.id, a.bounds + kurbo::Vec2::new(10., 7.)),
            (b.id, b.bounds + kurbo::Vec2::new(20., -9.)),
        ] {
            assert!(scene.set_shape_bounds(id, bounds));
            assert!(full.set_shape_bounds(id, bounds));
            assert!(scene.refresh_connectors_for(&[id]));
            assert!(full.refresh_connectors());
            assert_eq!(scene, full);
        }
        assert!(scene.set_attachments(arrow.id, [Some(anchor_a), None]));
        assert!(full.set_attachments(arrow.id, [Some(anchor_a), None]));
        assert!(scene.set_shape_bounds(b.id, b.bounds));
        assert!(full.set_shape_bounds(b.id, b.bounds));
        assert!(!scene.refresh_connectors_for(&[b.id]));
        assert!(!full.refresh_connectors());
        assert_eq!(scene, full);
        assert!(scene.remove_shape(a.id));
        assert_eq!(scene.attachments(arrow.id), [None, None]);
        assert!(scene.validate().is_ok());
    }

    #[test]
    fn content_revision_tracks_style_text_and_cell_but_not_noop() {
        let mut scene = Scene::default();
        let bounds = Rect::new(0., 0., 200., 100.);
        let text = scene.add_text("before".into(), bounds).unwrap();
        let table = scene
            .add_table(crate::table::Table::new(2, 2).unwrap(), bounds)
            .unwrap();
        scene.take_dirty_objects();
        let t0 = scene.object_revision(text.id);
        let c0 = scene.object_revision(table.id);
        assert!(!scene.set_text(text.id, "before".into(), bounds));
        assert_eq!(scene.object_revision(text.id), t0);
        assert!(scene.set_text(text.id, "after".into(), bounds));
        let t1 = scene.object_revision(text.id);
        assert_ne!(t1, t0);
        let style = ObjectStyle {
            opacity: 50,
            ..ObjectStyle::default()
        };
        assert!(scene.set_style(text.id, style));
        assert_ne!(scene.object_revision(text.id), t1);
        assert_eq!(scene.object_revision(table.id), c0);
        assert!(scene.set_cell(table.id, 0, 0, "cell".into()));
        assert_ne!(scene.object_revision(table.id), c0);
        assert_eq!(
            scene.take_dirty_objects(),
            DirtyObjects::Ids(HashSet::from([text.id, table.id]))
        );
    }
}
