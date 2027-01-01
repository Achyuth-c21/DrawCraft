//! Persistent, non-nested groups of scene-local object IDs.
use super::Scene;
use std::collections::HashSet;

impl Scene {
    /// Every object belongs to at most one group. Members retain scene stacking order.
    pub fn group_of(&self, id: u64) -> Option<&[u64]> {
        self.groups
            .iter()
            .find(|group| group.contains(&id))
            .map(Vec::as_slice)
    }

    /// Iterate persistent group memberships without searching by each object ID.
    /// Callers can evaluate a whole group once when selecting or painting it.
    pub fn group_memberships(&self) -> impl Iterator<Item = &[u64]> {
        self.groups.iter().map(Vec::as_slice)
    }

    /// Merge a complete selection into one group without moving or copying objects.
    /// Reject partial existing groups so the engine cannot accidentally split one.
    pub fn group_shapes(&mut self, ids: &[u64]) -> bool {
        let members: HashSet<_> = ids.iter().copied().collect();
        if members.len() < 2
            || members.len() != ids.len()
            || self
                .shapes
                .iter()
                .filter(|s| members.contains(&s.id))
                .count()
                != members.len()
        {
            return false;
        }
        if self.groups.iter().any(|g| {
            g.iter().any(|id| members.contains(id)) && !g.iter().all(|id| members.contains(id))
        }) {
            return false;
        }
        if self
            .group_of(ids[0])
            .is_some_and(|g| g.len() == members.len() && g.iter().all(|id| members.contains(id)))
        {
            return false;
        }
        // Current groups are flat; merging complete groups replaces their memberships, never their shapes.
        self.groups
            .retain(|g| !g.iter().any(|id| members.contains(id)));
        self.groups.push(
            self.shapes
                .iter()
                .filter(|s| members.contains(&s.id))
                .map(|s| s.id)
                .collect(),
        );
        true
    }

    /// Dissolve the group containing this member and leave each object intact.
    pub fn ungroup(&mut self, id: u64) -> bool {
        let before = self.groups.len();
        self.groups.retain(|group| !group.contains(&id));
        self.groups.len() != before
    }

    /// Deletion removes the membership; a one-object remainder is not a group.
    pub(super) fn remove_group_member(&mut self, id: u64) {
        for group in &mut self.groups {
            group.retain(|member| *member != id);
        }
        self.groups.retain(|group| group.len() >= 2);
    }

    /// Refuse duplicate, missing or singleton memberships on native file load.
    pub(super) fn groups_valid(&self, ids: &HashSet<u64>) -> bool {
        let mut seen = HashSet::new();
        self.groups.iter().all(|group| {
            group.len() >= 2 && group.iter().all(|id| ids.contains(id) && seen.insert(*id))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Rect, ShapeKind};

    #[test]
    fn grouping_preserves_order_and_prunes_deleted_members() {
        let mut scene = Scene::default();
        let a = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(0., 0., 30., 30.))
            .unwrap();
        let b = scene
            .add_shape(ShapeKind::Circle, Rect::new(40., 0., 70., 30.))
            .unwrap();
        let c = scene
            .add_shape(ShapeKind::Triangle, Rect::new(80., 0., 110., 30.))
            .unwrap();
        assert!(scene.group_shapes(&[b.id, a.id]));
        assert_eq!(scene.group_of(b.id), Some([a.id, b.id].as_slice()));
        assert!(!scene.group_shapes(&[b.id, c.id]));
        assert!(scene.group_shapes(&[c.id, b.id, a.id]));
        assert_eq!(scene.shapes(), &[a, b, c]);
        assert!(scene.remove_shape(a.id));
        assert_eq!(scene.group_of(c.id), Some([b.id, c.id].as_slice()));
        assert!(scene.remove_shape(b.id));
        assert!(scene.group_of(c.id).is_none());
        assert!(scene.validate().is_ok());
    }
}
