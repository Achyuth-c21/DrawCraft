//! Shared transient marquee geometry. Selection is not part of the saved drawing.
use super::Engine;
use drawcraft_scene::{Point, Rect, Scene, Shape, ShapeKind, segment::Segment, transform};

/// The Select tool owns one pointer gesture: translate a set or draw a marquee.
/// Both single and multiple moves reuse press-time bounds and the same undo snapshot.
#[derive(Debug)]
pub(super) enum SelectionDrag {
    Move {
        anchor: Point,
        originals: Vec<Shape>,
        // Rigid translation cannot change local content; retain the press-time
        // revision for the existing live renderer until this gesture ends.
        start_revision: u64,
    },
    // Rotate all press-time shapes as one rigid selection around its shared center.
    Rotate {
        originals: Vec<Shape>,
        center: Point,
        handle: Point,
        bearing: f64,
        delta: f64,
        start_revision: u64,
    },
    Marquee {
        anchor: Point,
        pointer: Point,
    },
}

impl Engine {
    /// IDs in the temporary multi-selection, in scene stacking order.
    pub fn multi_selected(&self) -> &[u64] {
        &self.tools.multi_selected
    }

    /// Select every committed object in stacking order without editing history.
    /// A single object uses the ordinary single-object handles; groups stay intact.
    pub fn select_all(&mut self) {
        self.clear_selection();
        self.tools.multi_selected = self
            .session
            .scene
            .shapes()
            .iter()
            .map(|shape| shape.id)
            .collect();
        if self.tools.multi_selected.len() == 1 {
            self.tools.selected = self.tools.multi_selected.pop();
        }
    }

    /// The floating action is Ungroup only when the selection is exactly one persistent group.
    pub fn selection_is_group(&self) -> bool {
        self.tools
            .multi_selected
            .first()
            .and_then(|id| self.session.scene.group_of(*id))
            .is_some_and(|group| {
                // Normal selection order matches stacking order. Valid external
                // documents may store a different order; membership, not sequence,
                // determines whether all selected members form exactly one group.
                group == self.tools.multi_selected
                    || (group.len() == self.tools.multi_selected.len() && {
                        let members: std::collections::HashSet<_> = group.iter().collect();
                        self.tools
                            .multi_selected
                            .iter()
                            .all(|id| members.contains(id))
                    })
            })
    }

    /// Group or ungroup the selected set as one document edit, keeping the set selected.
    pub fn toggle_group(&mut self) -> bool {
        if self.tools.multi_selected.len() < 2 {
            return false;
        }
        // Both toolbar and CLI invoke the same persistent group edit.
        if self.selection_is_group() {
            self.ungroup_object(self.tools.multi_selected[0])
        } else {
            self.group_objects(&self.tools.multi_selected.clone())
        }
    }

    /// Populate the same movement gesture for a temporary selection or persistent group.
    pub(super) fn start_collective_move(&mut self, point: Point) {
        // Index selected IDs once; pressing a large group must not scan its ID list for every shape.
        let selected: std::collections::HashSet<_> =
            self.tools.multi_selected.iter().copied().collect();
        let originals = self
            .session
            .scene
            .shapes()
            .iter()
            .filter(|shape| selected.contains(&shape.id))
            .copied()
            .collect();
        self.tools.movement = Some(SelectionDrag::Move {
            anchor: point,
            originals,
            start_revision: self.session.revision,
        });
    }

    /// Place the collective rotation dot above the shared box. During rotation,
    /// follow the original handle about the stationary pivot instead of jumping.
    pub fn collective_rotation_handle(&self) -> Option<Point> {
        if let Some(SelectionDrag::Rotate {
            center,
            handle,
            delta,
            ..
        }) = &self.tools.movement
        {
            return Some(transform::rotate_point(*handle, *center, *delta));
        }
        let bounds = self.multi_selection_box()?;
        Some(Point::new(
            bounds.center().x,
            bounds.y0
                - self
                    .tools
                    .selection_metrics
                    .world_size(transform::ROTATION_OFFSET),
        ))
    }

    /// Give the top dot the same screen-sized grab zone as a single object's dot.
    pub(super) fn start_collective_rotation(&mut self, point: Point) -> bool {
        let Some(handle) = self.collective_rotation_handle() else {
            return false;
        };
        if handle.distance(point)
            > self
                .tools
                .selection_metrics
                .world_size(transform::HANDLE_HIT_RADIUS)
        {
            return false;
        }
        let Some(bounds) = self.multi_selection_box() else {
            return false;
        };
        let center = bounds.center();
        let offset = point - center;
        // Use the same linear membership lookup for starting rotation.
        let selected: std::collections::HashSet<_> =
            self.tools.multi_selected.iter().copied().collect();
        self.tools.movement = Some(SelectionDrag::Rotate {
            originals: self
                .session
                .scene
                .shapes()
                .iter()
                .filter(|s| selected.contains(&s.id))
                .copied()
                .collect(),
            center,
            handle,
            bearing: offset.y.atan2(offset.x),
            delta: 0.,
            start_revision: self.session.revision,
        });
        true
    }

    /// A collective rigid transform can reuse local object pixels at the press-time revision.
    /// The normal scene revision still changes for every geometry edit and history restore.
    pub fn collective_move_revision(&self) -> Option<u64> {
        match &self.tools.movement {
            Some(SelectionDrag::Move {
                originals,
                start_revision,
                ..
            }) if originals.len() > 1 => Some(*start_revision),
            Some(SelectionDrag::Rotate { start_revision, .. }) => Some(*start_revision),
            _ => None,
        }
    }

    /// Current selection rectangle while the pointer is held on empty canvas.
    pub fn marquee(&self) -> Option<Rect> {
        match &self.tools.movement {
            Some(SelectionDrag::Marquee { anchor, pointer }) => {
                Some(Rect::from_points(*anchor, *pointer))
            }
            _ => None,
        }
    }

    /// Ink-aware bounds by selected ID. Index membership once rather than
    /// scanning the whole selection for every member of a large drawing.
    fn multi_selection_member_boxes(&self) -> impl Iterator<Item = (u64, Rect)> + '_ {
        let selected: std::collections::HashSet<_> =
            self.tools.multi_selected.iter().copied().collect();
        self.session
            .scene
            .shapes()
            .iter()
            .filter(move |s| selected.contains(&s.id))
            .map(|s| {
                (
                    s.id,
                    self.tools
                        .selection_metrics
                        .with_ink(s.kind, self.session.scene.style(s.id))
                        .selection_bounds(world_bounds(&self.session.scene, *s)),
                )
            })
    }

    /// A persistent group is one visual selection unit; only ungrouped objects
    /// get individual outlines. When a group and loose shapes are selected,
    /// union all member bounds under the group's stable first-member ID.
    pub fn multi_selection_outline_boxes(&self) -> Vec<Rect> {
        // Build the membership lookup once from each existing group, avoiding
        // repeated linear group lookup when many groups are selected together.
        let unit_by_member: std::collections::HashMap<_, _> = self
            .session
            .scene
            .group_memberships()
            .flat_map(|group| group.iter().map(move |&member| (member, group[0])))
            .collect();
        let mut bounds_by_unit = std::collections::BTreeMap::<u64, Rect>::new();
        for (id, bounds) in self.multi_selection_member_boxes() {
            let unit = unit_by_member.get(&id).copied().unwrap_or(id);
            bounds_by_unit
                .entry(unit)
                .and_modify(|r| *r = r.union(bounds))
                .or_insert(bounds);
        }
        bounds_by_unit.into_values().collect()
    }

    /// Shared move hit area encloses every member's outline; the whole group
    /// remains draggable, including its empty gaps.
    pub fn multi_selection_box(&self) -> Option<Rect> {
        self.multi_selection_member_boxes()
            .map(|(_, bounds)| bounds)
            .reduce(|a, b| a.union(b))
    }

    /// Clear the multi-selection and report whether its chrome changed.
    pub(super) fn clear_multi_selection(&mut self) -> bool {
        let changed = !self.tools.multi_selected.is_empty();
        self.tools.multi_selected.clear();
        changed
    }

    /// Release a marquee into the selected ID set; zero-area clicks only deselect.
    /// Only fully enclosed geometry qualifies; singleton results use the existing single-selection path.
    pub(super) fn complete_marquee(&mut self, rect: Rect) {
        let minimum = self.tools.selection_metrics.world_size(3.);
        // The threshold distinguishes a click from deliberate pointer travel,
        // not the aspect ratio of the marquee. Requiring both axes to exceed
        // it rejected long narrow drags containing a straight line.
        if rect.width().max(rect.height()) < minimum {
            return;
        }
        self.tools.multi_selected = self
            .session
            .scene
            .shapes()
            .iter()
            .filter(|shape| contains_rect(rect, world_bounds(&self.session.scene, **shape)))
            .map(|shape| shape.id)
            .collect();
        // A marquee may not split a persistent group. Previously every selected
        // member re-scanned its entire group, with a linear search of enclosed IDs
        // for each peer: cubic work for a large fully enclosed group. Index the
        // enclosed IDs once and evaluate each persistent group exactly once.
        let enclosed: std::collections::HashSet<_> =
            self.tools.multi_selected.iter().copied().collect();
        let rejected: std::collections::HashSet<_> = self
            .session
            .scene
            .group_memberships()
            .filter(|group| !group.iter().all(|member| enclosed.contains(member)))
            .flat_map(|group| group.iter().copied())
            .collect();
        self.tools
            .multi_selected
            .retain(|id| !rejected.contains(id));
        if self.tools.multi_selected.len() == 1 {
            self.tools.selected = self.tools.multi_selected.pop();
        }
        // Marquee completion changes only the selected IDs; the overlay redraws
        // without re-rasterizing the saved content.
    }
}

/// Inclusive rectangle containment accepts objects exactly touching a marquee edge.
fn contains_rect(outer: Rect, inner: Rect) -> bool {
    outer.x0 <= inner.x0 && inner.x1 <= outer.x1 && outer.y0 <= inner.y0 && inner.y1 <= outer.y1
}

/// Enclose transformed geometry and path bends; straight or horizontal lines can have zero-height bounds.
fn world_bounds(scene: &Scene, shape: Shape) -> Rect {
    let b = shape.bounds;
    // Axis-aligned area shapes already have their exact envelope; avoid vertex
    // allocation and trigonometry for thousands of ordinary board details.
    if shape.angle == 0. && !shape.kind.is_segment() && shape.kind != ShapeKind::Pen {
        return b;
    }
    let c = b.center();
    if shape.kind.is_segment() {
        let mut points = scene.segment_points(shape);
        // The arrowhead is part of the object and must also lie inside the marquee.
        if shape.kind == ShapeKind::Arrow && points.len() >= 2 {
            let n = points.len();
            points.extend(
                Segment {
                    start: points[n - 2],
                    end: points[n - 1],
                }
                .arrow_wings(),
            );
        }
        return envelope(points.into_iter()).unwrap_or(b);
    }
    if shape.kind == ShapeKind::Pen {
        return envelope(scene.pen_points(shape)).unwrap_or(b);
    }
    if shape.kind == ShapeKind::Circle {
        // Exact extrema of a rotated ellipse.
        let (s, t) = shape.angle.sin_cos();
        let rx = b.width() / 2.;
        let ry = b.height() / 2.;
        let x = (rx * t).hypot(ry * s);
        let y = (rx * s).hypot(ry * t);
        return Rect::new(c.x - x, c.y - y, c.x + x, c.y + y);
    }
    // Use actual triangle vertices or the transformed rectangle corners for closed content.
    let points = if shape.kind == ShapeKind::Triangle {
        vec![
            Point::new(c.x, b.y0),
            Point::new(b.x1, b.y1),
            Point::new(b.x0, b.y1),
        ]
    } else {
        vec![
            Point::new(b.x0, b.y0),
            Point::new(b.x1, b.y0),
            Point::new(b.x1, b.y1),
            Point::new(b.x0, b.y1),
        ]
    };
    envelope(
        points
            .into_iter()
            .map(|p| transform::rotate_point(p, c, shape.angle)),
    )
    .unwrap_or(b)
}

/// Calculate the axis-aligned envelope from actual world points.
fn envelope(mut points: impl Iterator<Item = Point>) -> Option<Rect> {
    let first = points.next()?;
    Some(points.fold(Rect::from_points(first, first), |r, p| {
        Rect::new(r.x0.min(p.x), r.y0.min(p.y), r.x1.max(p.x), r.y1.max(p.y))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Select in reverse, exclude an intersecting object, and move the entire box from a blank gap.
    #[test]
    fn reverse_marquee_and_one_press_group_movement() {
        let mut scene = Scene::default();
        for x in [20., 80., 140.] {
            scene
                .add_shape(ShapeKind::Rectangle, Rect::new(x, 20., x + 30., 50.))
                .unwrap();
        }
        let originals = scene.shapes().to_vec();
        let mut engine = Engine::default();
        engine.open_scene(scene.clone()).unwrap();
        engine.begin_selection(Point::new(155., 65.));
        engine.update_move(Point::new(10., 10.));
        assert_eq!(engine.marquee(), Some(Rect::new(10., 10., 155., 65.)));
        assert!(engine.multi_selected().is_empty());
        engine.finish_selection_drag();
        assert_eq!(engine.multi_selected(), &[originals[0].id, originals[1].id]);
        let gap = Point::new(65., 35.);
        assert!(engine.scene().shape_at(gap).is_none());
        engine.begin_selection(gap);
        engine.update_move(gap + Point::new(25., 30.).to_vec2());
        engine.finish_selection_drag();
        let delta = Point::new(25., 30.).to_vec2();
        assert_eq!(
            engine.scene().shapes()[0].bounds,
            originals[0].bounds + delta
        );
        assert_eq!(
            engine.scene().shapes()[1].bounds,
            originals[1].bounds + delta
        );
        assert_eq!(engine.scene().shapes()[2], originals[2]);
        assert!(engine.undo());
        assert_eq!(engine.scene(), &scene);
        assert!(engine.redo());
        assert_eq!(
            engine.scene().shapes()[0].bounds,
            originals[0].bounds + delta
        );
    }

    /// A deliberate long, narrow drag may fully enclose a straight path.
    /// Minimum movement rejects clicks, not one-axis selection geometry.
    #[test]
    fn thin_marquee_selects_only_fully_enclosed_straight_paths() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Line, Point::new(20., 50.));
        engine.update_shape(Point::new(100., 50.));
        let horizontal = engine.finish_shape().unwrap();
        engine.begin_shape(ShapeKind::Line, Point::new(200., 40.));
        engine.update_shape(Point::new(200., 100.));
        let vertical = engine.finish_shape().unwrap();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(30., 48.));
        engine.update_shape(Point::new(60., 60.));
        engine.finish_shape().unwrap();
        let before = engine.scene().clone();
        engine.begin_selection(Point::new(0., 49.5));
        engine.update_move(Point::new(120., 50.5));
        engine.finish_selection_drag();
        let h = engine.selected();
        engine.begin_selection(Point::new(199.5, 20.));
        engine.update_move(Point::new(200.5, 120.));
        engine.finish_selection_drag();
        let v = engine.selected();
        assert_eq!((h, v), (Some(horizontal.id), Some(vertical.id)));
        // A tiny incidental motion does not select or create history.
        engine.begin_selection(Point::new(0., 0.));
        engine.update_move(Point::new(1., 1.));
        engine.finish_selection_drag();
        assert_eq!(engine.selected(), None);
        assert!(engine.multi_selected().is_empty());
        assert_eq!(engine.scene(), &before);
    }

    /// A click on an existing object starts a possible move, not an edit.
    /// Keep redo without eagerly copying the scene until actual movement.
    #[test]
    fn click_selection_defers_move_snapshot() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(20., 20.));
        engine.update_shape(Point::new(80., 80.));
        let shape = engine.finish_shape().unwrap();
        engine.begin_shape(ShapeKind::Circle, Point::new(100., 20.));
        engine.update_shape(Point::new(160., 80.));
        engine.finish_shape().unwrap();
        assert!(engine.undo());
        let before = engine.scene().clone();
        let point = shape.bounds.center();
        engine.begin_selection(point);
        assert!(engine.selection_transform_active());
        assert!(engine.session.selection_start.is_none());
        engine.update_move(point);
        assert!(engine.session.selection_start.is_none());
        engine.finish_selection_drag();
        assert_eq!(engine.scene(), &before);
        assert!(engine.can_redo());
        engine.begin_selection(point);
        engine.update_move(Point::new(point.x + 20., point.y + 10.));
        assert!(engine.session.selection_start.is_some());
        engine.cancel_selection_drag();
        assert_eq!(engine.scene(), &before);
        assert!(engine.can_redo());
        engine.begin_selection(point);
        engine.update_move(Point::new(point.x + 20., point.y + 10.));
        engine.finish_selection_drag();
        assert!(engine.undo());
        assert_eq!(engine.scene(), &before);
    }

    /// Marquee selection never mutates scene content, so it must not allocate
    /// a full undo snapshot or discard an existing redo entry.
    #[test]
    fn marquee_needs_no_scene_snapshot() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(20., 20.));
        engine.update_shape(Point::new(80., 80.));
        engine.finish_shape().unwrap();
        engine.begin_shape(ShapeKind::Circle, Point::new(100., 20.));
        engine.update_shape(Point::new(160., 80.));
        engine.finish_shape().unwrap();
        assert!(engine.undo());
        let before = engine.session.scene.clone();
        engine.begin_selection(Point::new(5., 5.));
        assert!(engine.session.selection_start.is_none());
        engine.update_move(Point::new(90., 90.));
        engine.escape_selection();
        assert!(engine.marquee().is_none());
        assert_eq!(engine.session.scene, before);
        assert!(engine.can_redo());

        engine.begin_selection(Point::new(5., 5.));
        engine.update_move(Point::new(90., 90.));
        engine.finish_selection_drag();
        assert!(engine.selected().is_some());
        assert_eq!(engine.session.scene, before);
        assert!(engine.can_redo());
        assert!(engine.redo());
        assert_eq!(engine.session.scene.shapes().len(), 2);
    }

    /// Group membership persists across deselection and moving any member, and is independently undoable.
    #[test]
    fn persistent_group_select_move_ungroup_and_history() {
        let mut scene = Scene::default();
        let a = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(20., 20., 50., 50.))
            .unwrap();
        let b = scene
            .add_shape(ShapeKind::Circle, Rect::new(80., 20., 110., 50.))
            .unwrap();
        let c = scene
            .add_shape(ShapeKind::Triangle, Rect::new(140., 20., 170., 50.))
            .unwrap();
        let mut engine = Engine::default();
        engine.open_scene(scene.clone()).unwrap();
        engine.begin_selection(Point::new(10., 10.));
        engine.update_move(Point::new(120., 60.));
        engine.finish_selection_drag();
        assert_eq!(engine.multi_selected(), &[a.id, b.id]);
        assert!(engine.toggle_group());
        assert!(engine.selection_is_group());
        let grouped = engine.scene().clone();
        assert_eq!(grouped.shapes(), scene.shapes());
        engine.clear_selection();
        // A partially enclosed existing group never splits under the marquee.
        engine.begin_selection(Point::new(10., 10.));
        engine.update_move(Point::new(60., 60.));
        engine.finish_selection_drag();
        assert!(engine.multi_selected().is_empty());
        assert!(engine.selected().is_none());
        // Click any member to move all members immediately; outsider remains unchanged.
        let p = b.bounds.center();
        let delta = drawcraft_scene::Point::new(15., 30.).to_vec2();
        engine.begin_selection(p);
        assert!(engine.selection_is_group());
        engine.update_move(p + delta);
        engine.finish_selection_drag();
        assert_eq!(engine.scene().shapes()[0].bounds, a.bounds + delta);
        assert_eq!(engine.scene().shapes()[1].bounds, b.bounds + delta);
        assert_eq!(engine.scene().shapes()[2], c);
        assert!(engine.toggle_group());
        assert!(!engine.selection_is_group());
        assert!(engine.scene().group_of(a.id).is_none());
        assert!(engine.undo());
        assert!(engine.scene().group_of(b.id).is_some());
        assert!(engine.undo());
        assert_eq!(engine.scene(), &grouped);
        assert!(engine.undo());
        assert_eq!(engine.scene(), &scene);
        assert!(engine.redo());
        assert_eq!(engine.scene(), &grouped);
    }
}

#[cfg(test)]
mod stability_group_tests {
    use super::*;

    /// Membership is a set, while selection and native group order may differ.
    #[test]
    fn group_recognition_is_independent_of_member_order() {
        let mut e = Engine::default();
        for x in [20., 100.] {
            e.begin_shape(ShapeKind::Rectangle, Point::new(x, 20.));
            e.update_shape(Point::new(x + 40., 60.));
            e.finish_shape().unwrap();
        }
        let ids: Vec<_> = e.scene().shapes().iter().map(|s| s.id).collect();
        assert!(e.group_objects(&ids));
        e.tools.multi_selected = ids.iter().rev().copied().collect();
        assert!(e.selection_is_group());
        assert!(e.toggle_group());
        assert!(e.scene().group_of(ids[0]).is_none());
        assert!(e.undo());
        assert!(e.scene().group_of(ids[0]).is_some());
    }
}

#[cfg(test)]
mod selection_outline_unit_tests {
    use super::*;

    /// Mixed selections show one bounds rectangle per persistent group or
    /// ungrouped object, not one rectangle per grouped member.
    #[test]
    fn mixed_selection_uses_group_units() {
        let mut scene = Scene::default();
        let a = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(100., 100., 200., 200.))
            .unwrap();
        let b = scene
            .add_shape(ShapeKind::Circle, Rect::new(120., 120., 180., 180.))
            .unwrap();
        let c = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(250., 100., 320., 180.))
            .unwrap();
        assert!(scene.group_shapes(&[a.id, b.id]));
        let mut engine = Engine::default();
        engine.open_scene(scene).unwrap();
        engine.begin_selection(Point::new(80., 80.));
        engine.update_selection_drag(Point::new(340., 220.));
        engine.finish_selection_drag();
        assert_eq!(engine.multi_selected(), &[a.id, b.id, c.id]);
        let units = engine.multi_selection_outline_boxes();
        assert_eq!(units.len(), 2);
        assert!(units[0].contains(a.bounds.center()) && units[0].contains(b.bounds.center()));
        assert!(units[1].contains(c.bounds.center()));
        assert_eq!(
            units[0].union(units[1]),
            engine.multi_selection_box().unwrap()
        );
    }
}

#[cfg(test)]
mod large_group_marquee_regression {
    use super::*;

    /// A full marquee over a thousands-member persistent group previously stalled
    /// because every selected object's group was checked against a linear ID list.
    /// A partially enclosed group still must be rejected in its entirety.
    #[test]
    fn large_group_marquee_selects_all_or_none() {
        let mut scene = Scene::default();
        let ids: Vec<_> = (0..4096)
            .map(|i| {
                let x = 20. + f64::from(i % 64) * 10.;
                let y = 20. + f64::from(i / 64) * 10.;
                scene
                    .add_shape(ShapeKind::Rectangle, Rect::new(x, y, x + 5., y + 5.))
                    .unwrap()
                    .id
            })
            .collect();
        let loose = scene
            .add_shape(ShapeKind::Circle, Rect::new(700., 20., 710., 30.))
            .unwrap()
            .id;
        assert!(scene.group_shapes(&ids));
        let mut engine = Engine::default();
        engine.open_scene(scene).unwrap();
        engine.begin_selection(Point::new(5., 5.));
        engine.update_selection_drag(Point::new(665., 665.));
        engine.finish_selection_drag();
        assert_eq!(engine.multi_selected(), ids.as_slice());
        assert!(engine.selection_is_group());
        engine.clear_selection();
        engine.begin_selection(Point::new(5., 5.));
        engine.update_selection_drag(Point::new(720., 300.));
        engine.finish_selection_drag();
        assert_eq!(engine.selected(), Some(loose));
        assert!(engine.multi_selected().is_empty());
    }
}
