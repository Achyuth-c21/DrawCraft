//! Direct object-ID editing for headless callers. Scene geometry and history remain shared.
use super::{DocumentSession, Engine, EngineError, ShapeDrag};
use drawcraft_scene::{ImageAsset, ObjectStyle, Point, Rect, Shape, ShapeKind, TextMeasurer};

/// Explicit document operations. No screen positions, widget state, file paths
/// or fake pointer events. Layout measurements are supplied by the frontend;
/// the engine defines geometry, validation and history for both clients.
pub enum DocumentCommand {
    Draw {
        kind: ShapeKind,
        start: Point,
        end: Point,
    },
    Pen(Vec<Point>),
    Text {
        text: String,
        bounds: Rect,
    },
    EditText {
        id: u64,
        text: String,
        bounds: Rect,
    },
    Image {
        asset: ImageAsset,
        bounds: Rect,
    },
    Table {
        rows: usize,
        columns: usize,
        bounds: Rect,
    },
    Cell {
        id: u64,
        row: usize,
        column: usize,
        text: String,
    },
    TableDimensions {
        id: u64,
        rows: usize,
        columns: usize,
    },
    Move {
        id: u64,
        dx: f64,
        dy: f64,
    },
    Resize {
        id: u64,
        width: f64,
        height: f64,
    },
    Style {
        id: u64,
        style: ObjectStyle,
    },
    Delete {
        id: u64,
    },
    Group(Vec<u64>),
    Ungroup {
        id: u64,
    },
}

impl Engine {
    /// Return a created shape for insertion commands; all other operations
    /// return no new object. Existing atomic history methods remain the sole
    /// mutation paths, so GUI and CLI cannot diverge on style reflow or grouping.
    pub fn execute_command(
        &mut self,
        command: DocumentCommand,
        measurer: &impl TextMeasurer,
    ) -> Result<Option<Shape>, EngineError> {
        use DocumentCommand::*;
        let require = |changed: bool, error: EngineError| {
            if changed { Ok(()) } else { Err(error) }
        };
        let created = match command {
            Draw { kind, start, end } => {
                if !start.is_finite() || !end.is_finite() {
                    return Err(EngineError::InvalidInput("Invalid drawing coordinates"));
                }
                if !matches!(
                    kind,
                    ShapeKind::Rectangle
                        | ShapeKind::Triangle
                        | ShapeKind::Circle
                        | ShapeKind::Line
                        | ShapeKind::Arrow
                ) {
                    return Err(EngineError::InvalidInput("Invalid shape geometry"));
                }
                self.cancel_selection_drag();
                self.cancel_shape();
                self.clear_selection();
                Some(
                    self.commit_shape(ShapeDrag { kind, start, end })
                        .ok_or(EngineError::InvalidInput("Invalid shape geometry"))?,
                )
            }
            Pen(mut points) => {
                if points.is_empty() || points.iter().any(|p| !p.is_finite()) {
                    return Err(EngineError::InvalidInput("Invalid pen path"));
                }
                // Identical consecutive samples are ignored by the GUI pen draft too.
                points.dedup();
                self.cancel_selection_drag();
                self.cancel_shape();
                self.clear_selection();
                Some(
                    self.commit_pen(points)
                        .ok_or(EngineError::InvalidInput("Invalid pen path"))?,
                )
            }
            Text { text, bounds } => Some(
                self.add_text(text, bounds)
                    .ok_or(EngineError::InvalidInput("Invalid text"))?,
            ),
            EditText { id, text, bounds } => {
                require(
                    self.edit_text(id, text, bounds),
                    EngineError::Rejected("Invalid text edit or unchanged text"),
                )?;
                None
            }
            Image { asset, bounds } => Some(
                self.add_image(asset, bounds)
                    .ok_or(EngineError::InvalidInput("Invalid image geometry"))?,
            ),
            Table {
                rows,
                columns,
                bounds,
            } => Some(
                self.add_table(rows, columns, bounds)
                    .ok_or(EngineError::InvalidInput("Invalid table dimensions"))?,
            ),
            Cell {
                id,
                row,
                column,
                text,
            } => {
                require(
                    self.edit_table_cell(id, row, column, text, |text, wrap| {
                        measurer.measure_text(text, wrap)
                    }),
                    EngineError::Rejected("Invalid table cell or unchanged text"),
                )?;
                None
            }
            TableDimensions { id, rows, columns } => {
                require(
                    self.set_table_dimensions(id, rows, columns, |text, wrap| {
                        measurer.measure_text(text, wrap)
                    }),
                    EngineError::Rejected("Invalid table dimensions or unchanged table"),
                )?;
                None
            }
            Move { id, dx, dy } => {
                self.move_object(id, dx, dy)?;
                None
            }
            Resize { id, width, height } => {
                self.resize_object(id, width, height)?;
                None
            }
            Style { id, style } => {
                if !self.session.scene.shapes().iter().any(|s| s.id == id) {
                    return Err(EngineError::UnknownObject);
                }
                require(
                    style.valid(),
                    EngineError::InvalidInput("Invalid object style"),
                )?;
                let previous = self.session.scene.style(id);
                if style != previous {
                    let changed = if style.text != previous.text {
                        self.set_text_format(id, style, |text, wrap, format| {
                            measurer.measure_styled_text(text, wrap, format)
                        })
                    } else {
                        self.set_object_style(id, style)
                    };
                    require(changed, EngineError::Rejected("Could not apply style"))?;
                }
                None
            }
            Delete { id } => {
                require(self.delete_object(id), EngineError::UnknownObject)?;
                None
            }
            Group(ids) => {
                require(
                    self.group_objects(&ids),
                    EngineError::Conflict("Choose distinct existing objects and complete groups"),
                )?;
                None
            }
            Ungroup { id } => {
                require(
                    self.ungroup_object(id),
                    EngineError::Rejected("Object is not grouped"),
                )?;
                None
            }
        };
        Ok(created)
    }

    /// Atomic batch support, including callers that resolve later edit
    /// arguments from earlier results. Staging never mutates live history or
    /// selection and is validated once before publishing the resulting scene.
    /// No intermediate undo records are retained in the temporary session.
    pub fn transaction<T, E: From<EngineError>>(
        &mut self,
        apply: impl FnOnce(&mut Engine) -> Result<T, E>,
    ) -> Result<T, E> {
        if self.transaction_busy() || self.session.staging {
            return Err(EngineError::Busy.into());
        }
        let mut staged = Engine {
            session: DocumentSession {
                scene: self.session.scene.clone(),
                staging: true,
                ..Default::default()
            },
            ..Default::default()
        };
        // Direct edits preserve the selection unless their normal rules clear it.
        staged.tools.selected = self.tools.selected;
        staged.tools.multi_selected = self.tools.multi_selected.clone();
        let result = apply(&mut staged)?;
        if staged.transaction_busy() {
            return Err(EngineError::Busy.into());
        }
        staged
            .session
            .scene
            .validate()
            .map_err(|message| E::from(EngineError::InvalidDocument(message)))?;
        if self.session.scene != staged.session.scene {
            let before = std::mem::replace(&mut self.session.scene, staged.session.scene);
            self.session.record(before);
            self.session.revision = self.session.revision.wrapping_add(1);
            self.tools.selected = staged.tools.selected;
            self.tools.multi_selected = staged.tools.multi_selected;
        }
        Ok(result)
    }

    /// Declarative operations with a single undo boundary. Dependent CLI
    /// argument parsing can instead use transaction with the same dispatcher.
    pub fn execute_batch(
        &mut self,
        commands: Vec<DocumentCommand>,
        measurer: &impl TextMeasurer,
    ) -> Result<Vec<Option<Shape>>, EngineError> {
        self.transaction(|staged| {
            commands
                .into_iter()
                .map(|command| staged.execute_command(command, measurer))
                .collect()
        })
    }

    fn transaction_busy(&self) -> bool {
        self.tools.drag.is_some()
            || self.tools.pen.is_some()
            || self.tools.movement.is_some()
            || self.tools.resizing.is_some()
            || self.tools.rotating.is_some()
            || self.tools.vertex.is_some()
            || self.tools.table_drag.is_some()
            || self.tools.erase_start_revision.is_some()
            || self.tools.erase_anchor.is_some()
            || !self.tools.erase_marks.is_empty()
            || self.session.selection_start.is_some()
            || self.session.cell_start.is_some()
    }

    /// Move an object (or its complete persistent group) by a world-coordinate delta.
    pub fn move_object(&mut self, id: u64, dx: f64, dy: f64) -> Result<(), EngineError> {
        self.cancel_selection_drag();
        let target = self
            .session
            .scene
            .shapes()
            .iter()
            .find(|s| s.id == id)
            .ok_or(EngineError::UnknownObject)?;
        let members = self
            .session
            .scene
            .group_of(id)
            .map_or_else(|| vec![target.id], |g| g.to_vec());
        let delta = Point::new(dx, dy) - Point::ORIGIN;
        // Validate the entire move before applying it, so overflow cannot move only part of a group.
        let targets: Vec<_> = self
            .session
            .scene
            .shapes()
            .iter()
            .filter(|s| members.contains(&s.id))
            .map(|s| (s.id, s.bounds + delta))
            .collect();
        if targets.iter().any(|(_, b)| {
            !b.is_finite()
                || !b.center().is_finite()
                || !b.width().is_finite()
                || !b.height().is_finite()
                || b.width() <= 0.
                || b.height() <= 0.
        }) {
            return Err(EngineError::InvalidInput("Invalid movement"));
        }
        let before = self.session.scene.clone();
        for (id, bounds) in targets {
            // Translate bound paths from the original scene, just as the pointer gesture does.
            if self.session.scene.attachments(id) != [None, None] {
                self.session.scene.translate_connected(&before, id, delta);
            } else {
                self.session.scene.set_shape_bounds(id, bounds);
            }
        }
        self.finish_direct_edit(before);
        Ok(())
    }

    /// Set area-object dimensions through the scene's shared bounds operation.
    /// Directed paths, tables and text retain their specialized geometry rules.
    pub fn resize_object(&mut self, id: u64, width: f64, height: f64) -> Result<(), EngineError> {
        self.cancel_selection_drag();
        let shape = self
            .session
            .scene
            .shapes()
            .iter()
            .find(|s| s.id == id)
            .ok_or(EngineError::UnknownObject)?;
        if !matches!(
            shape.kind,
            ShapeKind::Rectangle
                | ShapeKind::Triangle
                | ShapeKind::Circle
                | ShapeKind::Image
                | ShapeKind::Pen
        ) {
            return Err(EngineError::InvalidInput(
                "Resize supports area shapes, images and pen strokes",
            ));
        }
        if self.session.scene.group_of(id).is_some() {
            return Err(EngineError::Conflict(
                "Ungroup before resizing an individual object",
            ));
        }
        let bounds = Rect::from_origin_size(shape.bounds.origin(), (width, height));
        if !bounds.is_finite()
            || !bounds.center().is_finite()
            || bounds.width() <= 0.
            || bounds.height() <= 0.
            || !bounds.width().is_finite()
            || !bounds.height().is_finite()
        {
            return Err(EngineError::InvalidInput("Invalid object dimensions"));
        }
        let before = self.session.scene.clone();
        self.session.scene.set_shape_bounds(id, bounds);
        self.finish_direct_edit(before);
        Ok(())
    }

    /// Remove the identified object, independent of stacking order or hit-testing.
    pub fn delete_object(&mut self, id: u64) -> bool {
        self.delete_objects(&[id])
    }

    /// Delete the complete selected set as a single undoable document edit.
    pub fn delete_selection(&mut self) -> bool {
        let ids = if self.tools.multi_selected.is_empty() {
            self.tools.selected.iter().copied().collect::<Vec<_>>()
        } else {
            self.tools.multi_selected.clone()
        };
        self.delete_objects(&ids)
    }

    /// Change the selected objects' stacking by one step, recording only
    /// actual order changes and retaining the selection for repeated actions.
    pub fn step_selection_stacking(&mut self, forward: bool) -> bool {
        self.cancel_selection_drag();
        let ids = if self.tools.multi_selected.is_empty() {
            self.tools.selected.iter().copied().collect::<Vec<_>>()
        } else {
            self.tools.multi_selected.clone()
        };
        if ids.is_empty() {
            return false;
        }
        let before = self.session.scene.clone();
        if !self.session.scene.step_stacking(&ids, forward) {
            return false;
        }
        // Order affects the committed canvas and hit testing even when geometry
        // is unchanged; invalidate rendering and record exactly one undo step.
        self.session.record(before);
        self.session.revision = self.session.revision.wrapping_add(1);
        true
    }

    /// Both single-object CLI deletion and multi-object desktop deletion share
    /// the same scene cleanup, connector refresh and one history snapshot.
    fn delete_objects(&mut self, ids: &[u64]) -> bool {
        self.cancel_selection_drag();
        if ids.is_empty()
            || !ids
                .iter()
                .all(|id| self.session.scene.shapes().iter().any(|s| s.id == *id))
        {
            return false;
        }
        let before = self.session.scene.clone();
        for &id in ids {
            self.session.scene.remove_shape(id);
        }
        self.clear_selection();
        self.finish_direct_edit(before);
        true
    }

    /// The same persistent group rules apply to explicit IDs and toolbar selections.
    pub fn group_objects(&mut self, ids: &[u64]) -> bool {
        self.cancel_selection_drag();
        let before = self.session.scene.clone();
        if !self.session.scene.group_shapes(ids) {
            return false;
        }
        // Group metadata is undoable but leaves every rendered shape unchanged.
        self.session.record(before);
        true
    }

    /// Dissolve the group containing the supplied member, preserving every object.
    pub fn ungroup_object(&mut self, id: u64) -> bool {
        self.cancel_selection_drag();
        let before = self.session.scene.clone();
        if !self.session.scene.ungroup(id) {
            return false;
        }
        // Group metadata is undoable but leaves every rendered shape unchanged.
        self.session.record(before);
        true
    }

    /// Direct commands use the normal history and revision tracking.
    fn finish_direct_edit(&mut self, before: drawcraft_scene::Scene) {
        // Resolve every bound endpoint after all direct edits, before history and saving.
        self.session.scene.refresh_connectors();
        if before != self.session.scene {
            self.session.record(before);
            self.session.revision = self.session.revision.wrapping_add(1);
        }
    }
}

#[cfg(test)]
mod stacking_tests {
    use super::*;

    /// Group members move together one neighbor at a time. History restores
    /// the exact prior stacking, and a boundary click creates no undo entry.
    #[test]
    fn grouped_stacking_steps_preserve_membership_and_history() {
        let mut engine = Engine::default();
        let ids: Vec<_> = (0..5)
            .map(|_| {
                engine
                    .session
                    .scene
                    .add_shape(ShapeKind::Rectangle, Rect::new(10., 10., 90., 90.))
                    .unwrap()
                    .id
            })
            .collect();
        let [a, b, c, d, e] = ids[..] else {
            panic!("five objects")
        };
        assert!(engine.session.scene.group_shapes(&[b, c]));
        let original = engine.session.scene.clone();
        let order = |engine: &Engine| {
            engine
                .session
                .scene
                .shapes()
                .iter()
                .map(|s| s.id)
                .collect::<Vec<_>>()
        };
        engine.tools.multi_selected = vec![b, c];
        assert!(engine.step_selection_stacking(true));
        assert_eq!(order(&engine), [a, d, b, c, e]);
        assert_eq!(engine.multi_selected(), &[b, c]);
        assert!(engine.selection_is_group());
        assert!(engine.step_selection_stacking(true));
        assert_eq!(order(&engine), [a, d, e, b, c]);
        assert!(!engine.step_selection_stacking(true));
        assert_eq!(
            engine
                .session
                .scene
                .shape_at(Point::new(50., 50.))
                .unwrap()
                .id,
            c
        );
        assert!(engine.undo());
        assert_eq!(order(&engine), [a, d, b, c, e]);
        assert!(engine.undo());
        assert_eq!(engine.session.scene, original);
        assert!(engine.redo());
        assert_eq!(order(&engine), [a, d, b, c, e]);
        engine.tools.multi_selected = vec![b, c];
        assert!(engine.step_selection_stacking(false));
        assert_eq!(engine.session.scene, original);
        assert!(engine.session.scene.validate().is_ok());
    }
}

#[cfg(test)]
mod frontend_command_tests {
    use super::*;
    use drawcraft_scene::style::TextFormat;
    struct TestMeasurer;
    impl TextMeasurer for TestMeasurer {
        fn measure_text(&self, text: &str, wrap: Option<f64>) -> (f64, f64) {
            measure(text, wrap)
        }
        fn measure_styled_text(
            &self,
            text: &str,
            wrap: Option<f64>,
            style: TextFormat,
        ) -> (f64, f64) {
            measure_styled(text, wrap, style)
        }
    }
    fn measure(text: &str, _wrap: Option<f64>) -> (f64, f64) {
        (text.len().max(1) as f64 * 10., 20.)
    }
    fn measure_styled(text: &str, _wrap: Option<f64>, style: TextFormat) -> (f64, f64) {
        (
            text.len().max(1) as f64 * f64::from(style.size),
            f64::from(style.size),
        )
    }

    /// CLI commands and pointer releases must produce identical scene data,
    /// including magnetic connectors, reverse paths, normalized pen points,
    /// object IDs and undo snapshots. Neither backend replays the other's UI.
    #[test]
    fn direct_creation_matches_desktop_gestures_and_history() {
        let mut direct = Engine::default();
        let mut desktop = Engine::default();
        for (kind, start, end) in [
            (
                ShapeKind::Rectangle,
                Point::new(200., 200.),
                Point::new(100., 100.),
            ),
            (
                ShapeKind::Circle,
                Point::new(300., 100.),
                Point::new(380., 200.),
            ),
            (
                ShapeKind::Arrow,
                Point::new(200., 150.),
                Point::new(300., 150.),
            ),
            (
                ShapeKind::Line,
                Point::new(350., 350.),
                Point::new(250., 350.),
            ),
            (
                ShapeKind::Triangle,
                Point::new(450., 200.),
                Point::new(530., 290.),
            ),
        ] {
            desktop.begin_shape(kind, start);
            desktop.update_shape(end);
            let gui_shape = desktop.finish_shape().unwrap();
            let cli_shape = direct
                .execute_command(DocumentCommand::Draw { kind, start, end }, &TestMeasurer)
                .unwrap()
                .unwrap();
            assert_eq!(gui_shape, cli_shape);
            assert_eq!(desktop.scene(), direct.scene());
        }
        let points = vec![
            Point::new(50., 250.),
            Point::new(50., 250.),
            Point::new(90., 290.),
        ];
        desktop.begin_shape(ShapeKind::Pen, points[0]);
        for &point in &points[1..] {
            desktop.update_shape(point);
        }
        desktop.finish_shape().unwrap();
        direct
            .execute_command(DocumentCommand::Pen(points), &TestMeasurer)
            .unwrap();
        assert_eq!(desktop.scene(), direct.scene());
        assert!(direct.scene().validate().is_ok());
        let original = direct.scene().clone();
        for _ in 0..6 {
            assert!(desktop.undo());
            assert!(direct.undo());
            assert_eq!(desktop.scene(), direct.scene());
        }
        assert!(direct.scene().shapes().is_empty());
        for _ in 0..6 {
            assert!(desktop.redo());
            assert!(direct.redo());
            assert_eq!(desktop.scene(), direct.scene());
        }
        assert_eq!(direct.scene(), &original);
        assert!(
            direct
                .execute_command(
                    DocumentCommand::Draw {
                        kind: ShapeKind::Rectangle,
                        start: Point::new(f64::NAN, 0.),
                        end: Point::new(10., 10.)
                    },
                    &TestMeasurer,
                )
                .is_err()
        );
        assert_eq!(direct.scene(), &original);
    }

    #[test]
    fn shared_style_command_reflows_once_and_rejects_invalid_edits() {
        let mut engine = Engine::default();
        let shape = engine
            .execute_command(
                DocumentCommand::Text {
                    text: "test".into(),
                    bounds: Rect::new(10., 20., 90., 40.),
                },
                &TestMeasurer,
            )
            .unwrap()
            .unwrap();
        let before = engine.scene().clone();
        let mut style = engine.scene().style(shape.id);
        style.text.size = 40.;
        engine
            .execute_command(
                DocumentCommand::Style {
                    id: shape.id,
                    style,
                },
                &TestMeasurer,
            )
            .unwrap();
        assert_eq!(
            engine
                .scene()
                .shapes()
                .iter()
                .find(|s| s.id == shape.id)
                .unwrap()
                .bounds
                .width(),
            160.
        );
        let formatted = engine.scene().clone();
        engine
            .execute_command(
                DocumentCommand::Style {
                    id: shape.id,
                    style,
                },
                &TestMeasurer,
            )
            .unwrap();
        let mut invalid = style;
        invalid.text.size = f32::NAN;
        assert!(
            engine
                .execute_command(
                    DocumentCommand::Style {
                        id: shape.id,
                        style: invalid
                    },
                    &TestMeasurer,
                )
                .is_err()
        );
        assert_eq!(engine.scene(), &formatted);
        assert!(engine.undo());
        assert_eq!(
            engine.scene(),
            &before,
            "no-op and rejected edits must not add history"
        );
        assert!(engine.redo());
        assert_eq!(engine.scene(), &formatted);
    }
    #[test]
    fn batch_failure_preserves_scene_selection_redo_and_allocator() {
        let mut engine = Engine::default();
        let bounds = Rect::new(10., 20., 90., 40.);
        let original = engine.add_text("original".into(), bounds).unwrap();
        let second = engine.add_text("second".into(), bounds).unwrap();
        let redo_scene = engine.scene().clone();
        assert!(engine.undo());
        let before = engine.scene().clone();
        let revision = engine.revision();
        let selection = engine.selected();
        assert_eq!(
            engine.execute_batch(
                vec![
                    DocumentCommand::Text {
                        text: "temporary".into(),
                        bounds
                    },
                    DocumentCommand::Move {
                        id: u64::MAX,
                        dx: 1.,
                        dy: 1.
                    },
                ],
                &TestMeasurer
            ),
            Err(EngineError::UnknownObject)
        );
        assert_eq!(engine.scene(), &before);
        assert_eq!(engine.revision(), revision);
        assert_eq!(engine.selected(), selection);
        assert!(engine.redo());
        assert_eq!(engine.scene(), &redo_scene);
        assert!(engine.undo());
        let applied = engine
            .execute_batch(
                vec![
                    DocumentCommand::Text {
                        text: "new".into(),
                        bounds,
                    },
                    DocumentCommand::Move {
                        id: original.id,
                        dx: 50.,
                        dy: 10.,
                    },
                ],
                &TestMeasurer,
            )
            .unwrap();
        assert_eq!(applied[0].unwrap().id, second.id);
        let after = engine.scene().clone();
        assert!(engine.undo());
        assert_eq!(engine.scene(), &before);
        assert!(engine.redo());
        assert_eq!(engine.scene(), &after);
        assert!(!engine.redo());
    }

    #[test]
    fn batch_rejects_live_gesture_and_preserves_noop_history() {
        let mut engine = Engine::default();
        let bounds = Rect::new(10., 20., 90., 40.);
        let shape = engine.add_text("original".into(), bounds).unwrap();
        engine.add_text("second".into(), bounds).unwrap();
        assert!(engine.undo());
        let before = engine.scene().clone();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(1., 1.));
        assert_eq!(
            engine.execute_batch(vec![], &TestMeasurer),
            Err(EngineError::Busy)
        );
        assert!(engine.is_shape_drawing());
        engine.cancel_shape();
        engine
            .execute_batch(
                vec![DocumentCommand::Move {
                    id: shape.id,
                    dx: 0.,
                    dy: 0.,
                }],
                &TestMeasurer,
            )
            .unwrap();
        assert_eq!(engine.scene(), &before);
        assert!(engine.redo());
    }

    #[test]
    fn invalid_text_measurement_preserves_style_and_geometry() {
        let mut engine = Engine::default();
        let shape = engine
            .add_text("example".into(), Rect::new(10., 20., 90., 40.))
            .unwrap();
        let before = engine.scene().clone();
        let mut style = engine.scene().style(shape.id);
        style.text.size = 40.;
        assert!(!engine.set_text_format(shape.id, style, |_, _, _| (f64::NAN, 20.)));
        assert_eq!(engine.scene(), &before);
        assert!(engine.undo());
        assert!(engine.scene().shapes().is_empty());
    }
}
