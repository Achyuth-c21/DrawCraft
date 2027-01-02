//! Reversible record changes for editor history. The serialized Scene remains
//! unchanged; these private in-memory changes preserve exact payloads and IDs.
use super::*;

#[derive(Debug)]
struct Entry<T> {
    id: u64,
    before: Option<T>,
    after: Option<T>,
}

#[derive(Debug)]
struct MapDelta<T>(Vec<Entry<T>>);
impl<T: Clone + PartialEq> MapDelta<T> {
    fn between(before: &HashMap<u64, T>, after: &HashMap<u64, T>) -> Self {
        // Most edits leave whole payload categories unchanged. HashMap
        // equality checks one side; skip the second membership scan then.
        if before == after {
            return Self(Vec::new());
        }
        let mut entries = Vec::new();
        for (&id, value) in before {
            if after.get(&id) != Some(value) {
                entries.push(Entry {
                    id,
                    before: Some(value.clone()),
                    after: after.get(&id).cloned(),
                });
            }
        }
        for (&id, value) in after {
            if !before.contains_key(&id) {
                entries.push(Entry {
                    id,
                    before: None,
                    after: Some(value.clone()),
                });
            }
        }
        Self(entries)
    }

    fn matches(&self, target: &HashMap<u64, T>, forward: bool) -> bool {
        self.0.iter().all(|e| {
            target.get(&e.id)
                == if forward {
                    e.before.as_ref()
                } else {
                    e.after.as_ref()
                }
        })
    }

    fn apply(&self, target: &mut HashMap<u64, T>, forward: bool) {
        for entry in &self.0 {
            match if forward { &entry.after } else { &entry.before } {
                Some(value) => {
                    target.insert(entry.id, value.clone());
                }
                None => {
                    target.remove(&entry.id);
                }
            }
        }
    }
}

/// Only copy the middle range of a changed ordered collection. Group order
/// and member order are part of the exact document state, not canonicalized.
#[derive(Debug)]
struct Splice<T> {
    start: usize,
    before: Vec<T>,
    after: Vec<T>,
}
impl<T: Clone + PartialEq> Splice<T> {
    fn between(before: &[T], after: &[T]) -> Option<Self> {
        if before == after {
            return None;
        }
        let start = before.iter().zip(after).take_while(|(a, b)| a == b).count();
        let tail = before[start..]
            .iter()
            .rev()
            .zip(after[start..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        Some(Self {
            start,
            before: before[start..before.len() - tail].to_vec(),
            after: after[start..after.len() - tail].to_vec(),
        })
    }
    fn matches(&self, target: &[T], forward: bool) -> bool {
        let expected = if forward { &self.before } else { &self.after };
        target.get(self.start..self.start + expected.len()) == Some(expected.as_slice())
    }
    fn apply(&self, target: &mut Vec<T>, forward: bool) {
        let (source, dest) = if forward {
            (&self.before, &self.after)
        } else {
            (&self.after, &self.before)
        };
        target.splice(self.start..self.start + source.len(), dest.iter().cloned());
    }
}

#[derive(Debug)]
struct ShapesDelta {
    before_len: usize,
    after_len: usize,
    changed: Vec<(Shape, Shape)>,
    added: Vec<(usize, Shape)>,
    removed: Vec<(usize, Shape)>,
    // Most edits leave existing z-order unchanged. Keep an explicit order
    // only when surviving objects actually change order (stacking edits).
    order: Option<(Vec<u64>, Vec<u64>)>,
}
impl ShapesDelta {
    fn between(before: &[Shape], after: &[Shape]) -> Self {
        let mut delta = Self {
            before_len: before.len(),
            after_len: after.len(),
            changed: Vec::new(),
            added: Vec::new(),
            removed: Vec::new(),
            order: None,
        };
        // Common geometry updates and append/remove-at-tail do not need
        // temporary ID indexes or a full list of ordering records.
        if before.iter().zip(after).all(|(a, b)| a.id == b.id) {
            for (&a, &b) in before.iter().zip(after) {
                if a != b {
                    delta.changed.push((a, b));
                }
            }
            delta
                .removed
                .extend(before.iter().copied().enumerate().skip(after.len()));
            delta
                .added
                .extend(after.iter().copied().enumerate().skip(before.len()));
            return delta;
        }

        // A one-off index for constructing the diff, not a persisted scene
        // index or change to hit-testing (that belongs to a later phase).
        let old: HashMap<_, _> = before.iter().map(|s| (s.id, s)).collect();
        let new: HashMap<_, _> = after.iter().map(|s| (s.id, s)).collect();
        for (index, &shape) in before.iter().enumerate() {
            match new.get(&shape.id) {
                None => delta.removed.push((index, shape)),
                Some(&next) if shape != *next => delta.changed.push((shape, *next)),
                _ => {}
            }
        }
        for (index, &shape) in after.iter().enumerate() {
            if !old.contains_key(&shape.id) {
                delta.added.push((index, shape));
            }
        }
        if !before
            .iter()
            .filter(|s| new.contains_key(&s.id))
            .map(|s| s.id)
            .eq(after
                .iter()
                .filter(|s| old.contains_key(&s.id))
                .map(|s| s.id))
        {
            delta.order = Some((
                before.iter().map(|s| s.id).collect(),
                after.iter().map(|s| s.id).collect(),
            ));
        }
        delta
    }

    fn matches(&self, target: &[Shape], forward: bool) -> bool {
        let (expected_len, removed, added) = if forward {
            (self.before_len, &self.removed, &self.added)
        } else {
            (self.after_len, &self.added, &self.removed)
        };
        if target.len() != expected_len {
            return false;
        }
        if let Some((before, after)) = &self.order {
            let order = if forward { before } else { after };
            if !target.iter().map(|s| s.id).eq(order.iter().copied()) {
                return false;
            }
        }
        if !removed.iter().all(|(idx, s)| target.get(*idx) == Some(s)) {
            return false;
        }
        // One-off lookup only for changed records. Verify before mutation so
        // misuse of an internal delta cannot half-apply an undo.
        let touched = self.changed.len() + added.len();
        if touched == 0 {
            return true;
        }
        if touched <= 1 {
            return self
                .changed
                .iter()
                .all(|(a, b)| target.contains(if forward { a } else { b }))
                && added
                    .iter()
                    .all(|(_, s)| !target.iter().any(|t| t.id == s.id));
        }
        let index: HashMap<_, _> = target.iter().map(|s| (s.id, s)).collect();
        self.changed
            .iter()
            .all(|(a, b)| index.get(&a.id).copied() == Some(if forward { a } else { b }))
            && added.iter().all(|(_, s)| !index.contains_key(&s.id))
    }

    fn apply(&self, target: &mut Vec<Shape>, forward: bool) {
        let (removed, added) = if forward {
            (&self.removed, &self.added)
        } else {
            (&self.added, &self.removed)
        };
        if !removed.is_empty() {
            // Undoing a newly appended object should not scan the whole scene.
            let start = target.len() - removed.len();
            if removed
                .iter()
                .enumerate()
                .all(|(i, (at, _))| *at == start + i)
            {
                target.truncate(start);
            } else {
                let ids: HashSet<_> = removed.iter().map(|(_, s)| s.id).collect();
                target.retain(|s| !ids.contains(&s.id));
            }
        }
        if let [(a, b)] = self.changed.as_slice() {
            let next = if forward { b } else { a };
            if let Some(shape) = target.iter_mut().find(|s| s.id == next.id) {
                *shape = *next;
            }
        } else if !self.changed.is_empty() {
            let changes: HashMap<_, _> = self
                .changed
                .iter()
                .map(|(a, b)| (a.id, if forward { *b } else { *a }))
                .collect();
            for shape in target.iter_mut() {
                if let Some(next) = changes.get(&shape.id) {
                    *shape = *next;
                }
            }
        }
        if let Some((before, after)) = &self.order {
            let order = if forward { after } else { before };
            let mut shapes: HashMap<_, _> = target.drain(..).map(|s| (s.id, s)).collect();
            shapes.extend(added.iter().map(|(_, s)| (s.id, *s)));
            // The exact source order and changes were checked before replay.
            target.extend(order.iter().filter_map(|id| shapes.remove(id)));
            debug_assert!(shapes.is_empty());
        } else if !added.is_empty() {
            let len = target.len();
            if added.iter().enumerate().all(|(i, (at, _))| *at == len + i) {
                target.extend(added.iter().map(|(_, s)| *s));
            } else {
                // Rebuild ordering in one linear pass for many interspersed
                // deletions/restorations, avoiding repeated Vec::insert shifts.
                let old = std::mem::take(target);
                let mut old = old.into_iter();
                let mut insert = added.iter().peekable();
                target.reserve(len + added.len());
                for index in 0..len + added.len() {
                    if insert.peek().is_some_and(|(at, _)| *at == index) {
                        if let Some((_, shape)) = insert.next() {
                            target.push(*shape);
                        }
                    } else if let Some(shape) = old.next() {
                        target.push(shape);
                    }
                }
                debug_assert!(old.next().is_none() && insert.next().is_none());
            }
        }
        debug_assert_eq!(
            target.len(),
            if forward {
                self.after_len
            } else {
                self.before_len
            }
        );
    }
}

/// Opaque reversible change between two editor scene states. Only modified
/// records and changed ordering are retained; immutable image/pen payloads
/// continue to share the scene's existing Arc-backed data.
#[derive(Debug)]
pub struct SceneDelta {
    shapes: ShapesDelta,
    bends: MapDelta<Vec<kurbo::Vec2>>,
    pen_strokes: MapDelta<PenStroke>,
    texts: MapDelta<String>,
    wrapped_added: Vec<u64>,
    wrapped_removed: Vec<u64>,
    images: MapDelta<ImageAsset>,
    tables: MapDelta<Table>,
    styles: MapDelta<ObjectStyle>,
    groups: Option<Splice<Vec<u64>>>,
    connectors: MapDelta<[Option<Attachment>; 2]>,
    before_id: u64,
    after_id: u64,
}

impl SceneDelta {
    /// No history entry is needed when the exact scene state is unchanged.
    pub fn between(before: &Scene, after: &Scene) -> Option<Self> {
        if before == after {
            return None;
        }
        Some(Self {
            shapes: ShapesDelta::between(&before.shapes, &after.shapes),
            bends: MapDelta::between(&before.bends, &after.bends),
            pen_strokes: MapDelta::between(&before.pen_strokes, &after.pen_strokes),
            texts: MapDelta::between(&before.texts, &after.texts),
            wrapped_added: after
                .wrapped_text
                .difference(&before.wrapped_text)
                .copied()
                .collect(),
            wrapped_removed: before
                .wrapped_text
                .difference(&after.wrapped_text)
                .copied()
                .collect(),
            images: MapDelta::between(&before.images, &after.images),
            tables: MapDelta::between(&before.tables, &after.tables),
            styles: MapDelta::between(&before.styles, &after.styles),
            groups: Splice::between(&before.groups, &after.groups),
            connectors: MapDelta::between(&before.connectors, &after.connectors),
            before_id: before.next_id,
            after_id: after.next_id,
        })
    }
    /// Apply an edit to its original state, or return false without changing
    /// the target if the affected source records do not match.
    pub fn apply_forward(&self, target: &mut Scene) -> bool {
        self.apply(target, true)
    }
    /// Restore the prior state, including ID allocation and ordering.
    pub fn apply_backward(&self, target: &mut Scene) -> bool {
        self.apply(target, false)
    }
    fn apply(&self, target: &mut Scene, forward: bool) -> bool {
        let (source_id, dest_id, add_wrap, remove_wrap) = if forward {
            (
                self.before_id,
                self.after_id,
                &self.wrapped_added,
                &self.wrapped_removed,
            )
        } else {
            (
                self.after_id,
                self.before_id,
                &self.wrapped_removed,
                &self.wrapped_added,
            )
        };
        if target.next_id != source_id
            || !self.shapes.matches(&target.shapes, forward)
            || !self.bends.matches(&target.bends, forward)
            || !self.pen_strokes.matches(&target.pen_strokes, forward)
            || !self.texts.matches(&target.texts, forward)
            || !self.images.matches(&target.images, forward)
            || !self.tables.matches(&target.tables, forward)
            || !self.styles.matches(&target.styles, forward)
            || !self.connectors.matches(&target.connectors, forward)
            || self
                .groups
                .as_ref()
                .is_some_and(|g| !g.matches(&target.groups, forward))
            || add_wrap.iter().any(|id| target.wrapped_text.contains(id))
            || remove_wrap
                .iter()
                .any(|id| !target.wrapped_text.contains(id))
        {
            return false;
        }
        self.shapes.apply(&mut target.shapes, forward);
        self.bends.apply(&mut target.bends, forward);
        self.pen_strokes.apply(&mut target.pen_strokes, forward);
        self.texts.apply(&mut target.texts, forward);
        self.images.apply(&mut target.images, forward);
        self.tables.apply(&mut target.tables, forward);
        self.styles.apply(&mut target.styles, forward);
        self.connectors.apply(&mut target.connectors, forward);
        if let Some(groups) = &self.groups {
            groups.apply(&mut target.groups, forward);
        }
        for id in remove_wrap {
            target.wrapped_text.remove(id);
        }
        target.wrapped_text.extend(add_wrap.iter().copied());
        target.next_id = dest_id;
        // Replay can replace records and order; discard all derived cache state.
        target.runtime = Default::default();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reversible_mixed_scene_restores_every_payload_order_group_and_id() {
        let mut before = Scene::default();
        let a = before
            .add_shape(ShapeKind::Rectangle, Rect::new(10., 10., 80., 80.))
            .unwrap();
        let b = before
            .add_shape(ShapeKind::Circle, Rect::new(180., 10., 250., 80.))
            .unwrap();
        let text = before
            .add_text("original".into(), Rect::new(10., 100., 110., 120.))
            .unwrap();
        let table = before
            .add_table(Table::new(2, 2).unwrap(), Rect::new(10., 150., 210., 250.))
            .unwrap();
        let image = before
            .add_image(
                ImageAsset::from_rgba(1, 1, vec![1, 2, 3, 255]).unwrap(),
                Rect::new(280., 10., 320., 50.),
            )
            .unwrap();
        let pen = before
            .add_pen(vec![Point::new(10., 300.), Point::new(70., 350.)])
            .unwrap();
        let arrow = before
            .add_segment(
                ShapeKind::Arrow,
                Segment {
                    start: Point::new(80., 45.),
                    end: Point::new(180., 45.),
                },
            )
            .unwrap();
        assert!(before.set_polyline(
            arrow.id,
            &[
                Point::new(80., 45.),
                Point::new(130., 70.),
                Point::new(180., 45.)
            ]
        ));
        assert!(before.set_attachments(
            arrow.id,
            [
                Some(Attachment {
                    target: a.id,
                    anchor: 1,
                    offset: 0.5
                }),
                Some(Attachment {
                    target: b.id,
                    anchor: 3,
                    offset: 0.5
                })
            ]
        ));
        before.refresh_connectors();
        assert!(before.group_shapes(&[a.id, text.id]));
        assert!(before.set_cell(table.id, 0, 0, "old".into()));
        assert!(before.validate().is_ok());
        let mut after = before.clone();
        assert!(after.ungroup(a.id));
        assert!(after.set_shape_bounds(a.id, Rect::new(30., 12., 100., 82.)));
        after.refresh_connectors();
        assert!(after.set_text(text.id, "new text".into(), Rect::new(10., 100., 120., 140.)));
        assert!(after.set_text_wrap(text.id, true));
        assert!(after.set_cell(table.id, 0, 0, "new".into()));
        let style = ObjectStyle {
            fill: Some([30, 110, 200, 200]),
            ..Default::default()
        };
        assert!(after.set_style(b.id, style));
        assert!(after.remove_shape(image.id));
        assert!(after.remove_shape(pen.id));
        after
            .add_image(
                ImageAsset::from_rgba(1, 1, vec![4, 5, 6, 255]).unwrap(),
                Rect::new(300., 10., 360., 70.),
            )
            .unwrap();
        after
            .add_pen(vec![
                Point::new(10., 300.),
                Point::new(75., 330.),
                Point::new(90., 350.),
            ])
            .unwrap();
        assert!(after.step_stacking(&[b.id], false));
        assert!(after.group_shapes(&[text.id, table.id]));
        assert!(after.validate().is_ok());
        let delta = SceneDelta::between(&before, &after).unwrap();
        let mut replay = before.clone();
        for _ in 0..3 {
            assert!(delta.apply_forward(&mut replay));
            assert_eq!(replay, after);
            assert!(replay.validate().is_ok());
            assert!(delta.apply_backward(&mut replay));
            assert_eq!(replay, before);
            assert!(replay.validate().is_ok());
        }
        let mut wrong = before.clone();
        wrong.set_style(
            b.id,
            ObjectStyle {
                opacity: 30,
                ..Default::default()
            },
        );
        let untouched = wrong.clone();
        assert!(!delta.apply_forward(&mut wrong));
        assert_eq!(wrong, untouched);
        assert!(SceneDelta::between(&before, &before).is_none());
    }

    #[test]
    fn insertion_and_interspersed_removal_do_not_store_unaffected_shapes() {
        let mut before = Scene::default();
        for i in 0..2000 {
            let x = f64::from(i);
            before
                .add_shape(ShapeKind::Rectangle, Rect::new(x, 0., x + 20., 30.))
                .unwrap();
        }
        let mut after = before.clone();
        let added = after
            .add_shape(ShapeKind::Circle, Rect::new(1., 10., 20., 30.))
            .unwrap();
        let delta = SceneDelta::between(&before, &after).unwrap();
        assert_eq!(delta.shapes.added, vec![(2000, added)]);
        assert!(
            delta.shapes.changed.is_empty()
                && delta.shapes.removed.is_empty()
                && delta.shapes.order.is_none()
        );
        let mut replay = after.clone();
        assert!(delta.apply_backward(&mut replay));
        assert_eq!(replay, before);
        let ids: Vec<_> = after.shapes().iter().step_by(3).map(|s| s.id).collect();
        for id in ids {
            assert!(after.remove_shape(id));
        }
        let delta = SceneDelta::between(&replay, &after).unwrap();
        assert!(delta.shapes.changed.is_empty() && delta.shapes.order.is_none());
        assert!(delta.apply_forward(&mut replay));
        assert_eq!(replay, after);
        assert!(delta.apply_backward(&mut replay));
        assert_eq!(replay, before);
    }
}
