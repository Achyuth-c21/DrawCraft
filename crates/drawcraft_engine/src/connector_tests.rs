//! Exercise the actual pointer and direct-command paths, including history and copying.
use super::*;
use drawcraft_scene::segment::Segment;

fn draw(engine: &mut Engine, kind: ShapeKind, start: Point, end: Point) -> Shape {
    engine.begin_shape(kind, start);
    engine.update_shape(end);
    engine.finish_shape().unwrap()
}

fn setup() -> (Engine, u64, u64, u64) {
    let mut e = Engine::default();
    let a = draw(
        &mut e,
        ShapeKind::Rectangle,
        Point::new(0., 0.),
        Point::new(100., 100.),
    );
    let b = draw(
        &mut e,
        ShapeKind::Circle,
        Point::new(300., 0.),
        Point::new(400., 100.),
    );
    let arrow = draw(
        &mut e,
        ShapeKind::Arrow,
        Point::new(106., 50.),
        Point::new(294., 50.),
    );
    (e, a.id, b.id, arrow.id)
}

fn points(e: &Engine, id: u64) -> Vec<Point> {
    let shape = *e.scene().shapes().iter().find(|s| s.id == id).unwrap();
    e.scene().segment_points(shape)
}

fn close(a: Point, b: Point) {
    assert!(a.distance(b) < 1e-8, "{a:?} != {b:?}");
}

/// Both endpoints snap; moving, resizing, rotating, and undoing retain the bound shape IDs.
#[test]
fn anchors_follow_body_transforms_and_history() {
    let (mut e, a, b, arrow) = setup();
    assert_eq!(
        e.scene().attachments(arrow),
        [
            Some(Attachment {
                target: a,
                anchor: 1,
                offset: 0.5
            }),
            Some(Attachment {
                target: b,
                anchor: 3,
                offset: 0.5
            }),
        ]
    );
    close(points(&e, arrow)[0], Point::new(100., 50.));
    close(points(&e, arrow)[1], Point::new(300., 50.));
    let revision = e.interaction_layer_revision();
    // Move through the actual pointer dispatcher; a stationary arrow layer must be invalidated.
    e.clear_selection();
    e.begin_selection(Point::new(50., 50.));
    e.update_selection_drag(Point::new(70., 80.));
    assert_ne!(e.interaction_layer_revision(), revision);
    close(points(&e, arrow)[0], Point::new(120., 80.));
    e.finish_selection_drag();
    // Resize via the same direct command used by the CLI.
    e.resize_object(a, 180., 100.).unwrap();
    close(points(&e, arrow)[0], Point::new(200., 80.));
    let before = e.scene().clone();
    let shape = *e.scene().shapes().iter().find(|s| s.id == a).unwrap();
    e.clear_selection();
    e.begin_selection(shape.bounds.center());
    e.finish_selection_drag();
    let handle = transform::rotation_handle(shape.bounds);
    e.begin_selection(handle);
    let rotated =
        transform::rotate_point(handle, shape.bounds.center(), std::f64::consts::FRAC_PI_2);
    e.update_selection_drag(rotated);
    close(points(&e, arrow)[0], Point::new(110., 170.));
    e.finish_selection_drag();
    assert!(e.undo());
    assert_eq!(*e.scene(), before);
    assert!(e.redo());
    close(points(&e, arrow)[0], Point::new(110., 170.));
}

/// An endpoint drag detaches or retargets; Escape and undo recover the complete scene.
#[test]
fn endpoint_edit_and_cancel() {
    let (mut e, a, b, arrow) = setup();
    let before = e.scene().clone();
    let end = points(&e, arrow)[1];
    e.begin_selection(end);
    e.update_selection_drag(Point::new(260., 180.));
    assert_eq!(e.scene().attachments(arrow)[1], None);
    e.cancel_selection_drag();
    assert_eq!(*e.scene(), before);
    e.begin_selection(end);
    e.update_selection_drag(Point::new(350., 104.));
    e.finish_selection_drag();
    assert_eq!(
        e.scene().attachments(arrow)[1],
        Some(Attachment {
            target: b,
            anchor: 2,
            offset: 0.5
        })
    );
    close(points(&e, arrow)[1], Point::new(350., 100.));
    assert!(e.delete_object(a));
    assert_eq!(e.scene().attachments(arrow)[0], None);
    close(points(&e, arrow)[0], Point::new(100., 50.));
    assert!(e.undo());
    assert_eq!(e.scene().attachments(arrow)[0].unwrap().target, a);
}

/// Repeated group motion uses the baseline geometry; copying remaps all references.
#[test]
fn group_movement_and_fragment_remapping() {
    let (mut e, a, b, arrow) = setup();
    assert!(e.group_objects(&[a, b, arrow]));
    e.begin_selection(Point::new(50., 50.));
    e.update_selection_drag(Point::new(60., 60.));
    e.update_selection_drag(Point::new(70., 80.));
    e.finish_selection_drag();
    close(points(&e, arrow)[0], Point::new(120., 80.));
    close(points(&e, arrow)[1], Point::new(320., 80.));
    let fragment = e.scene().fragment(&[a, b, arrow]).unwrap();
    let mut copied = e.scene().clone();
    let ids = copied
        .append_fragment(&fragment, Point::new(600., 600.))
        .unwrap();
    assert_eq!(copied.attachments(ids[2])[0].unwrap().target, ids[0]);
    assert_eq!(copied.attachments(ids[2])[1].unwrap().target, ids[1]);
    // Partial exports/copies keep the arrow, but references outside the fragment disappear.
    let partial = copied.fragment(&[arrow]).unwrap();
    assert_eq!(partial.attachments(arrow), [None, None]);
    assert!(copied.validate().is_ok());
}

/// Colliding anchors remain attached and become visible again when the target moves away.
#[test]
fn overlapping_targets_and_free_arrows() {
    let (mut e, _, b, arrow) = setup();
    e.move_object(b, -200., 0.).unwrap();
    let collapsed = points(&e, arrow);
    close(collapsed[0], collapsed[1]);
    assert!(e.scene().validate().is_ok());
    e.move_object(b, 200., 0.).unwrap();
    close(points(&e, arrow)[1], Point::new(300., 50.));
    let free = draw(
        &mut e,
        ShapeKind::Arrow,
        Point::new(0., 200.),
        Point::new(100., 200.),
    );
    assert_eq!(e.scene().attachments(free.id), [None, None]);
    let segment = Segment::from_shape(free);
    close(segment.end, Point::new(100., 200.));
}

/// Freeze coincident endpoints when both targets disappear, but keep the
/// free arrow recoverable through the ordinary selection and vertex gesture.
#[test]
fn detached_collapsed_arrow_can_be_recovered() {
    let (mut e, a, b, arrow) = setup();
    e.move_object(b, -200., 0.).unwrap();
    assert!(e.delete_object(a));
    assert!(e.delete_object(b));
    assert_eq!(e.scene().attachments(arrow), [None, None]);
    let collapsed = e.scene().clone();
    let anchor = points(&e, arrow)[0];
    close(anchor, points(&e, arrow)[1]);
    let near = Point::new(anchor.x, anchor.y + 3.);
    e.clear_selection();
    e.begin_selection(near);
    e.finish_selection_drag();
    assert_eq!(
        e.selected(),
        Some(arrow),
        "frozen arrow must remain selectable"
    );
    // Returning to the start is a no-op even if the saved path is shorter
    // than the minimum for a new manual segment.
    e.begin_selection(near);
    assert!(e.history.selection_start.is_none());
    e.update_selection_drag(near);
    assert!(e.history.selection_start.is_none());
    e.update_selection_drag(Point::new(anchor.x + 40., anchor.y + 30.));
    assert!(e.history.selection_start.is_some());
    e.update_selection_drag(near);
    assert_eq!(
        e.scene(),
        &collapsed,
        "return must restore frozen endpoints"
    );
    e.finish_selection_drag();
    // Canceling a recovered endpoint must retain the stored collapsed offsets.
    e.begin_selection(near);
    e.update_selection_drag(Point::new(anchor.x + 40., anchor.y + 30.));
    e.cancel_selection_drag();
    assert_eq!(e.scene(), &collapsed);
    e.begin_selection(near);
    e.update_selection_drag(Point::new(anchor.x + 40., anchor.y + 30.));
    e.finish_selection_drag();
    let recovered = points(&e, arrow);
    assert!(
        recovered[0].distance(recovered[1]) >= 2.,
        "endpoint drag must recover a real arrow, not translate the collapsed path"
    );
    assert!(recovered.iter().any(|p| p.distance(anchor) < 1e-8));
    assert!(e.undo());
    assert_eq!(e.scene(), &collapsed);
    assert!(e.redo());
    assert_eq!(points(&e, arrow), recovered);
}

/// Triangle side anchors use the real sloped outline, and a bent arrow retains its middle vertex.
#[test]
fn triangle_zoom_and_bends() {
    let mut e = Engine::default();
    let triangle = draw(
        &mut e,
        ShapeKind::Triangle,
        Point::new(0., 0.),
        Point::new(100., 100.),
    );
    e.set_selection_zoom(2.);
    // Six world units correspond to twelve screen points at this zoom.
    e.begin_shape(ShapeKind::Arrow, Point::new(79., 48.));
    e.update_shape(Point::new(200., 50.));
    let (_, bounds, angle) = e.preview().unwrap();
    let arrow = e.finish_shape().unwrap();
    assert_eq!((bounds, angle), (arrow.bounds, arrow.angle));
    assert_eq!(
        e.scene().attachments(arrow.id)[0].unwrap().target,
        triangle.id
    );
    close(points(&e, arrow.id)[0], Point::new(75., 50.));
    assert!(e.insert_path_vertex_at(Point::new(137.5, 50.)));
    e.begin_selection(Point::new(137.5, 50.));
    e.update_selection_drag(Point::new(137.5, 90.));
    e.finish_selection_drag();
    e.move_object(triangle.id, 0., 40.).unwrap();
    let path = points(&e, arrow.id);
    close(path[0], Point::new(75., 90.));
    close(path[1], Point::new(137.5, 90.));
    close(path[2], Point::new(200., 50.));
}

/// Arbitrary edge fractions survive independent moves, resizes and rotation.
#[test]
fn off_center_attachment_follows_resize() {
    let mut e = Engine::default();
    let body = draw(
        &mut e,
        ShapeKind::Rectangle,
        Point::new(0., 0.),
        Point::new(100., 100.),
    );
    let arrow = draw(
        &mut e,
        ShapeKind::Arrow,
        Point::new(106., 25.),
        Point::new(230., 150.),
    );
    close(points(&e, arrow.id)[0], Point::new(100., 25.));
    let a = e.scene().attachments(arrow.id)[0].unwrap();
    assert_eq!(a.anchor, 1);
    assert_eq!(a.offset, 0.25);
    e.resize_object(body.id, 160., 200.).unwrap();
    close(points(&e, arrow.id)[0], Point::new(160., 50.));
    e.move_object(body.id, 10., 20.).unwrap();
    close(points(&e, arrow.id)[0], Point::new(170., 70.));
    close(points(&e, arrow.id)[1], Point::new(230., 150.));
}

/// The preview's magnetic endpoint is the actual saved endpoint, and cancellation
/// restores the attachment even after an endpoint has moved outside the snap range.
#[test]
fn magnetic_preview_matches_binding_and_cancel() {
    let mut e = Engine::default();
    let target = draw(
        &mut e,
        ShapeKind::Rectangle,
        Point::new(0., 0.),
        Point::new(100., 100.),
    );
    let on = Point::new(100., 25.);
    e.begin_shape(ShapeKind::Arrow, Point::new(106., 25.));
    e.update_shape(Point::new(200., 55.));
    let (kind, bounds, angle) = e.preview().unwrap();
    close(
        Segment::from_shape(Shape {
            kind,
            bounds,
            angle,
            id: 0,
        })
        .start,
        on,
    );
    let arrow = e.finish_shape().unwrap();
    assert_eq!(
        e.scene().attachments(arrow.id)[0].unwrap().target,
        target.id
    );
    close(points(&e, arrow.id)[0], on);
    // Dragging beyond the radius releases the endpoint rather than sticking silently.
    e.begin_selection(on);
    e.update_selection_drag(Point::new(130., 25.));
    assert_eq!(e.scene().attachments(arrow.id), [None, None]);
    close(points(&e, arrow.id)[0], Point::new(130., 25.));
    e.cancel_selection_drag();
    assert_eq!(
        e.scene().attachments(arrow.id)[0].unwrap().target,
        target.id
    );
    close(points(&e, arrow.id)[0], on);
}

/// Both temporary multi-selection and persistent groups rotate all members
/// about their shared center; connected arrows and undo retain exact bindings.
#[test]
fn collective_rotation_preserves_geometry_connectors_and_history() {
    for grouped in [false, true] {
        let (mut e, a, b, arrow) = setup();
        let ids = [a, b, arrow];
        if grouped {
            assert!(e.group_objects(&ids));
        }
        e.clear_selection();
        // Marquee fully contains both shapes and the attached arrow.
        e.begin_selection(Point::new(-20., -20.));
        e.update_selection_drag(Point::new(420., 120.));
        e.finish_selection_drag();
        assert_eq!(e.multi_selected(), &ids);
        let original = e.scene().clone();
        let center = e.multi_selection_box().unwrap().center();
        let handle = e.collective_rotation_handle().unwrap();
        let quarter = std::f64::consts::FRAC_PI_2;
        let target = transform::rotate_point(handle, center, quarter);
        e.begin_selection(handle);
        assert!(e.selection_transform_active());
        e.update_selection_drag(handle);
        assert!(e.history.selection_start.is_none());
        e.update_selection_drag(target);
        for shape in original.shapes().iter().filter(|s| !s.kind.is_segment()) {
            let rotated = e
                .scene()
                .shapes()
                .iter()
                .find(|s| s.id == shape.id)
                .unwrap();
            close(
                rotated.bounds.center(),
                transform::rotate_point(shape.bounds.center(), center, quarter),
            );
            assert!((rotated.angle - quarter).abs() < 1e-8);
            assert!((rotated.bounds.width() - shape.bounds.width()).abs() < 1e-8);
        }
        let original_arrow = *original.shapes().iter().find(|s| s.id == arrow).unwrap();
        for (p, q) in original
            .segment_points(original_arrow)
            .into_iter()
            .zip(points(&e, arrow))
        {
            close(q, transform::rotate_point(p, center, quarter));
        }
        assert_eq!(e.scene().attachments(arrow), original.attachments(arrow));
        e.scene().validate().unwrap();
        let rotated = e.scene().clone();
        e.update_selection_drag(handle);
        assert_eq!(
            *e.scene(),
            original,
            "return to press bearing must restore exact geometry"
        );
        e.update_selection_drag(target);
        e.cancel_selection_drag();
        assert_eq!(
            *e.scene(),
            original,
            "Escape must restore the complete selection"
        );
        assert_eq!(e.multi_selected(), &ids);
        e.begin_selection(handle);
        e.update_selection_drag(target);
        e.finish_selection_drag();
        assert_eq!(*e.scene(), rotated);
        assert!(e.undo());
        assert_eq!(*e.scene(), original, "one undo restores all shapes");
        assert!(e.redo());
        assert_eq!(*e.scene(), rotated);
    }
}

/// Moving a large group with a bound arrow updates all members once, and
/// cancel/undo/redo preserve both exact stored geometry and endpoint bindings.
#[test]
fn collective_batch_move_with_connector_cancel_and_history() {
    let (mut e, a, b, arrow) = setup();
    let mut ids = vec![a, b, arrow];
    for i in 0..64 {
        let x = 500. + f64::from(i) * 20.;
        ids.push(
            draw(
                &mut e,
                ShapeKind::Rectangle,
                Point::new(x, 0.),
                Point::new(x + 10., 10.),
            )
            .id,
        );
    }
    assert!(e.group_objects(&ids));
    let original = e.scene().clone();
    let anchor = Point::new(50., 50.);
    let delta = Point::new(25., 40.).to_vec2();
    e.clear_selection();
    e.begin_selection(anchor);
    e.update_selection_drag(anchor + delta);
    for p in points(&e, arrow)
        .into_iter()
        .zip(original.segment_points(*original.shapes().iter().find(|s| s.id == arrow).unwrap()))
    {
        close(p.0, p.1 + delta);
    }
    assert_eq!(e.scene().attachments(arrow), original.attachments(arrow));
    e.cancel_selection_drag();
    assert_eq!(e.scene(), &original);
    e.begin_selection(anchor);
    e.update_selection_drag(anchor + delta);
    e.finish_selection_drag();
    let moved = e.scene().clone();
    assert!(e.undo());
    assert_eq!(e.scene(), &original);
    assert!(e.redo());
    assert_eq!(e.scene(), &moved);
}
