//! Direct object-ID editing for headless callers. Scene geometry and history remain shared.
use super::{Engine, ShapeDrag};
use drawcraft_scene::{
    ImageAsset, ObjectStyle, Point, Rect, Shape, ShapeKind, style::TextFormat, table::MeasureText,
};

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
        measure: MeasureText,
        measure_styled: fn(&str, Option<f64>, TextFormat) -> (f64, f64),
    ) -> Result<Option<Shape>, String> {
        use DocumentCommand::*;
        let require = |changed: bool, message: &str| {
            if changed {
                Ok(())
            } else {
                Err(message.to_owned())
            }
        };
        let created = match command {
            Draw { kind, start, end } => {
                if !start.is_finite() || !end.is_finite() {
                    return Err("Invalid drawing coordinates".into());
                }
                if !matches!(
                    kind,
                    ShapeKind::Rectangle
                        | ShapeKind::Triangle
                        | ShapeKind::Circle
                        | ShapeKind::Line
                        | ShapeKind::Arrow
                ) {
                    return Err("Invalid shape geometry".into());
                }
                self.cancel_selection_drag();
                self.cancel_shape();
                self.clear_selection();
                Some(
                    self.commit_shape(ShapeDrag { kind, start, end })
                        .ok_or("Invalid shape geometry")?,
                )
            }
            Pen(mut points) => {
                if points.is_empty() || points.iter().any(|p| !p.is_finite()) {
                    return Err("Invalid pen path".into());
                }
                // Identical consecutive samples are ignored by the GUI pen draft too.
                points.dedup();
                self.cancel_selection_drag();
                self.cancel_shape();
                self.clear_selection();
                Some(self.commit_pen(points).ok_or("Invalid pen path")?)
            }
            Text { text, bounds } => Some(self.add_text(text, bounds).ok_or("Invalid text")?),
            Image { asset, bounds } => Some(
                self.add_image(asset, bounds)
                    .ok_or("Invalid image geometry")?,
            ),
            Table {
                rows,
                columns,
                bounds,
            } => Some(
                self.add_table(rows, columns, bounds)
                    .ok_or("Invalid table dimensions")?,
            ),
            Cell {
                id,
                row,
                column,
                text,
            } => {
                require(
                    self.edit_table_cell(id, row, column, text, measure),
                    "Invalid table cell or unchanged text",
                )?;
                None
            }
            TableDimensions { id, rows, columns } => {
                require(
                    self.set_table_dimensions(id, rows, columns, measure),
                    "Invalid table dimensions or unchanged table",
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
                if !self.scene.shapes().iter().any(|s| s.id == id) {
                    return Err("Unknown object ID".into());
                }
                require(style.valid(), "Invalid object style")?;
                let previous = self.scene.style(id);
                if style != previous {
                    let changed = if style.text != previous.text {
                        self.set_text_format(id, style, measure_styled)
                    } else {
                        self.set_object_style(id, style)
                    };
                    require(changed, "Could not apply style")?;
                }
                None
            }
            Delete { id } => {
                require(self.delete_object(id), "Unknown object ID")?;
                None
            }
            Group(ids) => {
                require(
                    self.group_objects(&ids),
                    "Choose distinct existing objects and complete groups",
                )?;
                None
            }
            Ungroup { id } => {
                require(self.ungroup_object(id), "Object is not grouped")?;
                None
            }
        };
        Ok(created)
    }

    /// Move an object (or its complete persistent group) by a world-coordinate delta.
    pub fn move_object(&mut self, id: u64, dx: f64, dy: f64) -> Result<(), String> {
        self.cancel_selection_drag();
        let target = self
            .scene
            .shapes()
            .iter()
            .find(|s| s.id == id)
            .ok_or("Unknown object ID")?;
        let members = self
            .scene
            .group_of(id)
            .map_or_else(|| vec![target.id], |g| g.to_vec());
        let delta = Point::new(dx, dy) - Point::ORIGIN;
        // Validate the entire move before applying it, so overflow cannot move only part of a group.
        let targets: Vec<_> = self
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
            return Err("Invalid movement".into());
        }
        let before = self.scene.clone();
        for (id, bounds) in targets {
            // Translate bound paths from the original scene, just as the pointer gesture does.
            if self.scene.attachments(id) != [None, None] {
                self.scene.translate_connected(&before, id, delta);
            } else {
                self.scene.set_shape_bounds(id, bounds);
            }
        }
        self.finish_direct_edit(before);
        Ok(())
    }

    /// Set area-object dimensions through the scene's shared bounds operation.
    /// Directed paths, tables and text retain their specialized geometry rules.
    pub fn resize_object(&mut self, id: u64, width: f64, height: f64) -> Result<(), String> {
        self.cancel_selection_drag();
        let shape = self
            .scene
            .shapes()
            .iter()
            .find(|s| s.id == id)
            .ok_or("Unknown object ID")?;
        if !matches!(
            shape.kind,
            ShapeKind::Rectangle
                | ShapeKind::Triangle
                | ShapeKind::Circle
                | ShapeKind::Image
                | ShapeKind::Pen
        ) {
            return Err("Resize supports area shapes, images and pen strokes".into());
        }
        if self.scene.group_of(id).is_some() {
            return Err("Ungroup before resizing an individual object".into());
        }
        let bounds = Rect::from_origin_size(shape.bounds.origin(), (width, height));
        if !bounds.is_finite()
            || !bounds.center().is_finite()
            || bounds.width() <= 0.
            || bounds.height() <= 0.
            || !bounds.width().is_finite()
            || !bounds.height().is_finite()
        {
            return Err("Invalid object dimensions".into());
        }
        let before = self.scene.clone();
        self.scene.set_shape_bounds(id, bounds);
        self.finish_direct_edit(before);
        Ok(())
    }

    /// Remove the identified object, independent of stacking order or hit-testing.
    pub fn delete_object(&mut self, id: u64) -> bool {
        self.delete_objects(&[id])
    }

    /// Delete the complete selected set as a single undoable document edit.
    pub fn delete_selection(&mut self) -> bool {
        let ids = if self.multi_selected.is_empty() {
            self.selected.iter().copied().collect::<Vec<_>>()
        } else {
            self.multi_selected.clone()
        };
        self.delete_objects(&ids)
    }

    /// Change the selected objects' stacking by one step, recording only
    /// actual order changes and retaining the selection for repeated actions.
    pub fn step_selection_stacking(&mut self, forward: bool) -> bool {
        self.cancel_selection_drag();
        let ids = if self.multi_selected.is_empty() {
            self.selected.iter().copied().collect::<Vec<_>>()
        } else {
            self.multi_selected.clone()
        };
        if ids.is_empty() {
            return false;
        }
        let before = self.scene.clone();
        if !self.scene.step_stacking(&ids, forward) {
            return false;
        }
        // Order affects the committed canvas and hit testing even when geometry
        // is unchanged; invalidate rendering and record exactly one undo step.
        self.history.record(before, &self.scene);
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Both single-object CLI deletion and multi-object desktop deletion share
    /// the same scene cleanup, connector refresh and one history snapshot.
    fn delete_objects(&mut self, ids: &[u64]) -> bool {
        self.cancel_selection_drag();
        if ids.is_empty()
            || !ids
                .iter()
                .all(|id| self.scene.shapes().iter().any(|s| s.id == *id))
        {
            return false;
        }
        let before = self.scene.clone();
        for &id in ids {
            self.scene.remove_shape(id);
        }
        self.clear_selection();
        self.finish_direct_edit(before);
        true
    }

    /// The same persistent group rules apply to explicit IDs and toolbar selections.
    pub fn group_objects(&mut self, ids: &[u64]) -> bool {
        self.cancel_selection_drag();
        let before = self.scene.clone();
        if !self.scene.group_shapes(ids) {
            return false;
        }
        // Group metadata is undoable but leaves every rendered shape unchanged.
        self.history.record(before, &self.scene);
        true
    }

    /// Dissolve the group containing the supplied member, preserving every object.
    pub fn ungroup_object(&mut self, id: u64) -> bool {
        self.cancel_selection_drag();
        let before = self.scene.clone();
        if !self.scene.ungroup(id) {
            return false;
        }
        // Group metadata is undoable but leaves every rendered shape unchanged.
        self.history.record(before, &self.scene);
        true
    }

    /// Direct commands use the normal history and revision tracking.
    fn finish_direct_edit(&mut self, before: drawcraft_scene::Scene) {
        // Resolve every bound endpoint after all direct edits, before history and saving.
        self.scene.refresh_connectors();
        if before != self.scene {
            self.history.record(before, &self.scene);
            self.revision = self.revision.wrapping_add(1);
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
                    .scene
                    .add_shape(ShapeKind::Rectangle, Rect::new(10., 10., 90., 90.))
                    .unwrap()
                    .id
            })
            .collect();
        let [a, b, c, d, e] = ids[..] else {
            panic!("five objects")
        };
        assert!(engine.scene.group_shapes(&[b, c]));
        let original = engine.scene.clone();
        let order = |engine: &Engine| {
            engine
                .scene
                .shapes()
                .iter()
                .map(|s| s.id)
                .collect::<Vec<_>>()
        };
        engine.multi_selected = vec![b, c];
        assert!(engine.step_selection_stacking(true));
        assert_eq!(order(&engine), [a, d, b, c, e]);
        assert_eq!(engine.multi_selected(), &[b, c]);
        assert!(engine.selection_is_group());
        assert!(engine.step_selection_stacking(true));
        assert_eq!(order(&engine), [a, d, e, b, c]);
        assert!(!engine.step_selection_stacking(true));
        assert_eq!(engine.scene.shape_at(Point::new(50., 50.)).unwrap().id, c);
        assert!(engine.undo());
        assert_eq!(order(&engine), [a, d, b, c, e]);
        assert!(engine.undo());
        assert_eq!(engine.scene, original);
        assert!(engine.redo());
        assert_eq!(order(&engine), [a, d, b, c, e]);
        engine.multi_selected = vec![b, c];
        assert!(engine.step_selection_stacking(false));
        assert_eq!(engine.scene, original);
        assert!(engine.scene.validate().is_ok());
    }
}

#[cfg(test)]
mod frontend_command_tests {
    use super::*;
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
                .execute_command(
                    DocumentCommand::Draw { kind, start, end },
                    measure,
                    measure_styled,
                )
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
            .execute_command(DocumentCommand::Pen(points), measure, measure_styled)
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
                    measure,
                    measure_styled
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
                measure,
                measure_styled,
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
                measure,
                measure_styled,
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
                measure,
                measure_styled,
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
                    measure,
                    measure_styled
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
}
