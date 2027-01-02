//! UI-independent drawing data. The scene stores objects in their creation order.

pub use kurbo::{Point, Rect};

// Share handle positions with both the renderer and editing engine.
pub mod transform;
// Keep endpoint and arrowhead geometry shared by the scene, engine and renderer.
pub mod segment;
// Keep freehand sample storage and hit testing in a focused scene module.
mod pen;
// Store decoded images in a focused module, with no file-picker or renderer dependency.
mod image;
// Table content is independent of the desktop and renderer.
pub mod table;
// Validation of untrusted serialized geometry remains beside the scene model.
pub mod style;
mod validation;
// Group membership is document data, independent of temporary selection.
mod grouping;
// Persistent arrow attachments reuse scene IDs and transformed shape geometry.
mod connectors;
pub use connectors::Attachment;
// Library copies retain all editable scene payloads and remap scene-local IDs.
mod delta;
mod library;
mod runtime;
pub use delta::SceneDelta;
pub use image::ImageAsset;
use pen::PenStroke;
pub use runtime::{DirtyObjects, ObjectId, ObjectRevision};
use segment::Segment;
use std::collections::{HashMap, HashSet};
pub use style::ObjectStyle;
use table::Table;

/// Layout policy supplied by a frontend's renderer, independent of input and
/// storage. Stateful providers can retain font/layout data; tests can inject
/// deterministic metrics without a renderer dependency.
pub trait TextMeasurer {
    fn measure_text(&self, text: &str, wrap: Option<f64>) -> (f64, f64);
    fn measure_styled_text(
        &self,
        text: &str,
        wrap: Option<f64>,
        style: style::TextFormat,
    ) -> (f64, f64);
}

/// Finite corners alone do not guarantee finite dimensions or a usable center.
/// Keep constructors, edits and native document validation on the same policy.
fn valid_bounds(bounds: Rect) -> bool {
    bounds.is_finite()
        && bounds.width().is_finite()
        && bounds.height().is_finite()
        && bounds.width() > 0.
        && bounds.height() > 0.
        && bounds.center().is_finite()
}

/// Shape geometry determines the outline and interior hit test, not the transform math.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ShapeKind {
    Rectangle,
    Triangle,
    Circle,
    // Open shapes retain direction and use endpoint handles instead of corner handles.
    Line,
    Arrow,
    // Freehand strokes retain sampled points and use the existing area transform handles.
    Pen,
    // Text remains editable content, but shares the same object bounds and angle.
    Text,
    // Images share the existing rectangular selection and transform geometry.
    Image,
    // A table owns a rectangular grid of independently editable cells.
    Table,
}

impl ShapeKind {
    /// Identify shapes that use directed endpoints rather than rectangular resizing.
    pub fn is_segment(self) -> bool {
        matches!(self, Self::Line | Self::Arrow)
    }
}

/// A shape with a stable scene-local identifier and normalized canvas bounds.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Shape {
    /// All shapes share bounds and angle; only their geometry depends on this tag.
    pub kind: ShapeKind,
    pub id: u64,
    pub bounds: Rect,
    // Rotation in radians about the center; the unrotated bounds retain width and height.
    pub angle: f64,
}

/// The editable drawing and its next object identifier.
// History snapshots share immutable large payloads through their Arc-backed storage.
#[derive(Default, Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Scene {
    // One ordered collection keeps all shapes in the same stacking and selection order.
    shapes: Vec<Shape>,
    // Only bent open shapes need extra vertices. Store offsets from the shape center so
    // the existing movement operation translates all bends without copying the path.
    bends: HashMap<u64, Vec<kurbo::Vec2>>,
    // Freehand samples share the scene ID and stacking order, but scale with their bounds.
    pen_strokes: HashMap<u64, PenStroke>,
    // Store UTF-8 content by scene ID, independent of its measured drawing bounds.
    texts: HashMap<u64, String>,
    // A manually resized text box retains its width on future edits. Older native files default to auto width.
    #[serde(default)]
    wrapped_text: HashSet<u64>,
    // Store each image once under its scene ID; bounds changes do not duplicate pixel data.
    images: HashMap<u64, ImageAsset>,
    // Table data shares the scene ID and stacking order.
    tables: HashMap<u64, Table>,
    // Sparse styles preserve the default appearance of previous native files.
    #[serde(default)]
    styles: HashMap<u64, ObjectStyle>,
    // Persistent flat groups store stable member IDs without changing object geometry or stacking.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    groups: Vec<Vec<u64>>,
    // Older CBOR documents have no attachments; keep the normal unbound path representation.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    connectors: HashMap<u64, [Option<Attachment>; 2]>,
    next_id: u64,
    // Derived acceleration state never enters document bytes or equality.
    #[serde(skip)]
    runtime: runtime::SceneRuntime,
}

impl Shape {
    /// Test primitive geometry in local coordinates; bounding-box corners outside
    /// triangles and ellipses do not intercept clicks. A Shape has no scene-owned
    /// bend or freehand payload: callers must use Scene::shape_at_with_metrics
    /// for authoritative picking of complete objects, including bent paths.
    pub fn contains(self, point: Point) -> bool {
        let p = transform::rotate_point(point, self.bounds.center(), -self.angle);
        // Open shapes use stroke proximity; their two-point local height is not a hit box.
        if self.kind.is_segment() {
            return Segment::local(self.bounds).contains_local(p, self.kind);
        }
        if !self.bounds.contains(p) {
            return false;
        }
        // Normalize once so the same geometry works at any size or orientation.
        let x = (p.x - self.bounds.x0) / self.bounds.width();
        let y = (p.y - self.bounds.y0) / self.bounds.height();
        match self.kind {
            ShapeKind::Rectangle | ShapeKind::Text | ShapeKind::Image | ShapeKind::Table => true,
            // Apex at the top center; the allowed width grows linearly toward the base.
            ShapeKind::Triangle => (x - 0.5).abs() <= y * 0.5,
            // The circle tool uses the original free-width/height resize behavior.
            ShapeKind::Circle => (2. * x - 1.).powi(2) + (2. * y - 1.).powi(2) <= 1.,
            // Open shapes are handled by the stroke test above.
            ShapeKind::Line | ShapeKind::Arrow | ShapeKind::Pen => false,
        }
    }
}

impl Scene {
    /// Read the shapes in stacking order, without exposing mutable storage.
    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    /// Resolve a stable ID without scanning drawing order. The index is lazily
    /// built and never determines stacking, serialization or document equality.
    pub fn shape(&self, id: u64) -> Option<&Shape> {
        self.shape_index(id).map(|index| &self.shapes[index])
    }

    fn shape_index(&self, id: u64) -> Option<usize> {
        self.runtime
            .indices(&self.shapes)
            .get(&ObjectId::from(id))
            .copied()
    }

    /// Move selected objects by one stacking step without changing geometry,
    /// payloads, stable IDs or relative order within the selected set.
    pub fn step_stacking(&mut self, ids: &[u64], forward: bool) -> bool {
        let selected: HashSet<_> = ids.iter().copied().collect();
        if selected.is_empty()
            || self
                .shapes
                .iter()
                .filter(|s| selected.contains(&s.id))
                .count()
                != selected.len()
            || self.groups.iter().any(|group| {
                group.iter().any(|id| selected.contains(id))
                    && !group.iter().all(|id| selected.contains(id))
            })
        {
            return false;
        }
        let mut changed = false;
        // Sweep from the destination side: each selected object crosses at
        // most one unselected neighbor, and selected neighbors never swap.
        if forward {
            for i in (0..self.shapes.len().saturating_sub(1)).rev() {
                if selected.contains(&self.shapes[i].id)
                    && !selected.contains(&self.shapes[i + 1].id)
                {
                    self.shapes.swap(i, i + 1);
                    changed = true;
                }
            }
        } else {
            for i in 1..self.shapes.len() {
                if selected.contains(&self.shapes[i].id)
                    && !selected.contains(&self.shapes[i - 1].id)
                {
                    self.shapes.swap(i, i - 1);
                    changed = true;
                }
            }
        }
        if changed {
            self.runtime.invalidate_order();
        }
        changed
    }

    /// Read object appearance without allocating a default entry.
    pub fn style(&self, id: u64) -> ObjectStyle {
        self.styles.get(&id).copied().unwrap_or_default()
    }

    /// Store style by stable identifier; keep defaults sparse and reject invalid commands.
    pub fn set_style(&mut self, id: u64, style: ObjectStyle) -> bool {
        if !style.valid() || self.shape(id).is_none() || self.style(id) == style {
            return false;
        }
        if style == ObjectStyle::default() {
            self.styles.remove(&id);
        } else {
            self.styles.insert(id, style);
        }
        self.runtime.changed(id);
        true
    }

    /// Remove an entire object and all of its associated content, retaining order and stable IDs for survivors.
    pub fn remove_shape(&mut self, id: u64) -> bool {
        let Some(index) = self.shapes.iter().position(|shape| shape.id == id) else {
            return false;
        };
        // Remove the main record before releasing any associated geometry or payload.
        self.shapes.remove(index);
        self.runtime.invalidate_index();
        self.runtime.removed(id);
        self.bends.remove(&id);
        self.pen_strokes.remove(&id);
        self.texts.remove(&id);
        self.wrapped_text.remove(&id);
        self.images.remove(&id);
        self.tables.remove(&id);
        self.styles.remove(&id);
        // A removed member cannot leave a dangling group or singleton group.
        self.remove_group_member(id);
        // Deleting either body detaches its endpoint at the last visible position.
        self.remove_connector_references(id);
        true
    }

    /// Return the topmost shape containing a canvas point (last drawn wins).
    pub fn shape_at(&self, point: Point) -> Option<Shape> {
        self.shape_at_with_metrics(point, transform::SelectionMetrics::default())
    }

    /// Desktop selection uses the same topmost hit logic with a fixed logical
    /// screen distance for open strokes. Default callers retain 100% geometry.
    pub fn shape_at_with_metrics(
        &self,
        point: Point,
        metrics: transform::SelectionMetrics,
    ) -> Option<Shape> {
        let radius = metrics.world_size(5.);
        self.shapes
            .iter()
            .rev()
            // Convert the pointer to the object's local axes before testing its bounds.
            .find(|r| {
                // Shape-specific interior testing happens in the shared local axes.
                // Bent segments use their actual polyline, not the straight chord.
                // Pen objects select by their actual ink using their normalized samples.
                if r.kind == ShapeKind::Pen {
                    self.pen_strokes
                        .get(&r.id)
                        .is_some_and(|stroke| stroke.contains(**r, point, radius))
                } else if r.kind.is_segment() && self.bends.contains_key(&r.id) {
                    let points = self.segment_points(**r);
                    // Deleting both targets freezes their endpoints; an
                    // exactly coincident free arrow must still be pickable at
                    // its stored position, instead of becoming inaccessible.
                    if r.kind == ShapeKind::Arrow
                        && points.len() == 2
                        && self.attachments(r.id) == [None, None]
                        && points[0].distance(points[1]) < 2.
                        && points[0].distance(point) <= radius
                    {
                        return true;
                    }
                    points.windows(2).enumerate().any(|(i, pair)| {
                        let kind = if i + 2 == points.len() {
                            r.kind
                        } else {
                            ShapeKind::Line
                        };
                        Segment {
                            start: pair[0],
                            end: pair[1],
                        }
                        .contains_at_radius(point, kind, radius)
                    })
                } else if r.kind.is_segment() {
                    // Avoid allocating path vertices for an ordinary straight segment.
                    Segment::from_shape(**r).contains_at_radius(point, r.kind, radius)
                } else {
                    r.contains(point)
                }
            })
            .copied()
    }

    /// Read the cells for a table in scene order.
    pub fn table(&self, id: u64) -> Option<&Table> {
        self.tables.get(&id)
    }

    /// Insert a grid as a single object with its own scene identifier.
    pub fn add_table(&mut self, mut table: Table, bounds: Rect) -> Option<Shape> {
        if !valid_bounds(bounds) {
            return None;
        }
        table.initialize(bounds);
        let extent = table.dimensions();
        let bounds = Rect::from_origin_size(Point::new(bounds.x0, bounds.y0), extent);
        let shape = self.add_geometry(ShapeKind::Table, bounds, 0.)?;
        self.tables.insert(shape.id, table);
        Some(shape)
    }

    /// Replace a cell during scene construction, preserving all track geometry.
    /// This deliberately skips font measurement; interactive and CLI editing
    /// must use the measured Engine::edit_table_cell path to reflow tracks.
    pub fn set_cell(&mut self, id: u64, row: usize, col: usize, text: String) -> bool {
        let changed = self
            .tables
            .get_mut(&id)
            .is_some_and(|table| table.set_cell(row, col, text));
        if changed {
            self.runtime.changed(id);
        }
        changed
    }

    /// Apply a content or track change and keep the original rotated top-left corner fixed.
    pub fn update_table(&mut self, id: u64, change: impl FnOnce(&mut Table) -> bool) -> bool {
        let Some(index) = self
            .shape_index(id)
            .filter(|&i| self.shapes[i].kind == ShapeKind::Table)
        else {
            return false;
        };
        let shape = &mut self.shapes[index];
        let Some(table) = self.tables.get_mut(&id) else {
            return false;
        };
        let before = table.clone();
        if !change(table) || !table.valid() {
            *table = before;
            return false;
        }
        let b = shape.bounds;
        let (w, h) = table.dimensions();
        let desired = Rect::from_origin_size(Point::new(b.x0, b.y0), (w, h));
        // Rotation makes the local top-left move when the center changes; compensate in world space.
        let center = transform::rotate_point(desired.center(), b.center(), shape.angle);
        let bounds = desired + (center - desired.center());
        if !valid_bounds(bounds) {
            *table = before;
            return false;
        }
        shape.bounds = bounds;
        self.runtime.changed(id);
        true
    }

    /// Restore a complete table gesture snapshot (including manual widths).
    pub fn restore_table(&mut self, original: Shape, table: Table) -> bool {
        let Some(index) = self.shape_index(original.id) else {
            return false;
        };
        let shape = &mut self.shapes[index];
        let changed = *shape != original || self.tables.get(&original.id) != Some(&table);
        *shape = original;
        self.tables.insert(original.id, table);
        if changed {
            self.runtime.changed(original.id);
        }
        changed
    }

    /// Borrow an image with its original resolution and alpha channel.
    pub fn image(&self, id: u64) -> Option<&ImageAsset> {
        self.images.get(&id)
    }

    /// Add an imported picture using the same ID allocation and stacking as other shapes.
    pub fn add_image(&mut self, asset: ImageAsset, bounds: Rect) -> Option<Shape> {
        let shape = self.add_geometry(ShapeKind::Image, bounds, 0.)?;
        self.images.insert(shape.id, asset);
        Some(shape)
    }

    /// Return the editable text associated with a scene object.
    pub fn text(&self, id: u64) -> Option<&str> {
        self.texts.get(&id).map(String::as_str)
    }

    /// Add a measured, nonempty text object to the shared scene order.
    pub fn add_text(&mut self, text: String, bounds: Rect) -> Option<Shape> {
        if text.trim().is_empty() {
            return None;
        }
        let shape = self.add_geometry(ShapeKind::Text, bounds, 0.)?;
        self.texts.insert(shape.id, text);
        Some(shape)
    }

    /// A text box uses a chosen wrapping width after its first manual horizontal resize.
    pub fn text_wraps(&self, id: u64) -> bool {
        self.wrapped_text.contains(&id)
    }

    /// Set or restore the standalone text width policy without affecting tables.
    pub fn set_text_wrap(&mut self, id: u64, wrapped: bool) -> bool {
        if !self.texts.contains_key(&id) {
            return false;
        }
        let changed = if wrapped {
            self.wrapped_text.insert(id)
        } else {
            self.wrapped_text.remove(&id)
        };
        if changed {
            self.runtime.changed(id);
        }
        changed
    }

    /// Update text and its measured bounds while preserving its identifier and angle.
    pub fn set_text(&mut self, id: u64, text: String, bounds: Rect) -> bool {
        let Some(index) = self
            .shape_index(id)
            .filter(|&i| self.shapes[i].kind == ShapeKind::Text)
        else {
            return false;
        };
        let shape = &mut self.shapes[index];
        // An empty edit removes the whole object through the existing deletion
        // path, including its style, group membership and any other payloads.
        if text.trim().is_empty() {
            return self.remove_shape(id);
        }
        if !valid_bounds(bounds) {
            return false;
        }
        // Remeasurement changes the rotation center. Preserve the displayed
        // origin using the same local-to-world adjustment as formatting.
        let bounds = transform::reflow_bounds(shape.bounds, bounds, shape.angle);
        if !valid_bounds(bounds) {
            return false;
        }
        if shape.bounds == bounds && self.texts.get(&id).map(String::as_str) == Some(text.as_str())
        {
            return false;
        }
        // The existing position/angle and layer order remain intact; only text and measured size change.
        shape.bounds = bounds;
        self.texts.insert(id, text);
        self.runtime.changed(id);
        true
    }

    /// Add a freehand stroke as one object in the existing layer order.
    pub fn add_pen(&mut self, points: Vec<Point>) -> Option<Shape> {
        let (bounds, stroke) = PenStroke::new(points)?;
        let shape = self.add_geometry(ShapeKind::Pen, bounds, 0.)?;
        self.pen_strokes.insert(shape.id, stroke);
        Some(shape)
    }

    /// Retrieve the transformed stroke sample positions for the shared renderer.
    pub fn pen_points(&self, shape: Shape) -> impl Iterator<Item = Point> + '_ {
        self.pen_strokes
            .get(&shape.id)
            .into_iter()
            .flat_map(move |stroke| stroke.canvas_points(shape))
    }

    /// Recover the directed path in canvas coordinates, including all inserted vertices.
    pub fn segment_points(&self, shape: Shape) -> Vec<Point> {
        if let Some(offsets) = self.bends.get(&shape.id) {
            let center = shape.bounds.center();
            offsets
                .iter()
                .map(|offset| transform::rotate_point(center + *offset, center, shape.angle))
                .collect()
        } else {
            let segment = Segment::from_shape(shape);
            vec![segment.start, segment.end]
        }
    }

    /// Replace a path after an insertion or vertex edit, preserving its ID and stacking order.
    pub fn set_polyline(&mut self, id: u64, points: &[Point]) -> bool {
        // Ordinary manual vertex edits retain the existing minimum edge length.
        self.write_polyline(id, points, false)
    }

    /// Materialize attached geometry without losing endpoints when two anchors meet.
    fn write_polyline(&mut self, id: u64, points: &[Point], allow_short: bool) -> bool {
        if points.len() < 2
            || points.iter().any(|p| !p.is_finite())
            || (!allow_short && points.windows(2).any(|p| p[0].distance(p[1]) < 2.))
        {
            return false;
        }
        let Some(original) = self
            .shape(id)
            .filter(|shape| shape.kind.is_segment())
            .copied()
        else {
            return false;
        };
        if self.segment_points(original) == points {
            return false;
        }
        if points.len() == 2 && points[0].distance(points[1]) >= 2. {
            // Straight segments retain the original bounds-and-angle representation.
            return self.set_segment(
                id,
                Segment {
                    start: points[0],
                    end: points[1],
                },
            );
        }
        // A collapsed attached segment keeps its exact endpoints in offset form.
        // A positive enclosure remains necessary for renderer and document validation.
        let bounds = points
            .iter()
            .copied()
            .skip(1)
            .fold(Rect::from_points(points[0], points[0]), |bounds, p| {
                bounds.union_pt(p)
            });
        let center = bounds.center();
        let bounds = Rect::from_center_size(
            center,
            kurbo::Size::new(bounds.width().max(2.), bounds.height().max(2.)),
        );
        if !valid_bounds(bounds) {
            return false;
        }
        let Some(index) = self.shape_index(id) else {
            return false;
        };
        let shape = &mut self.shapes[index];
        shape.bounds = bounds;
        shape.angle = 0.;
        self.bends
            .insert(id, points.iter().map(|point| *point - center).collect());
        self.runtime.changed(id);
        true
    }

    /// Restore an original path exactly on Escape, including its original bounds and angle.
    pub fn restore_polyline(&mut self, original: Shape, points: &[Point]) -> bool {
        let changed = self.set_shape_bounds(original.id, original.bounds)
            | self.set_shape_angle(original.id, original.angle);
        // Only an ordinary two-point segment is represented by bounds/angle.
        // Collapsed connector pairs retain explicit offsets even after
        // detachment; removing them here invents a new two-point arrow on cancel.
        if points.len() == 2 && points[0].distance(points[1]) >= 2. {
            let removed = self.bends.remove(&original.id).is_some();
            if removed {
                self.runtime.changed(original.id);
            }
            removed || changed
        } else {
            let center = original.bounds.center();
            let offsets: Vec<_> = points
                .iter()
                .map(|p| transform::rotate_point(*p, center, -original.angle) - center)
                .collect();
            let path_changed = self.bends.get(&original.id) != Some(&offsets);
            self.bends.insert(original.id, offsets);
            if path_changed {
                self.runtime.changed(original.id);
            }
            changed || path_changed
        }
    }

    /// Preflight an individual geometry update before a compound operation.
    pub fn bounds_valid_for(&self, id: u64, bounds: Rect) -> bool {
        valid_bounds(bounds)
            && self.shape(id).is_some_and(|shape| {
                validation::segment_geometry_valid(
                    Shape { bounds, ..*shape },
                    self.bends.get(&id).map(Vec::as_slice),
                )
            })
    }

    /// Update one object's bounds without changing its identifier or stacking order.
    pub fn set_shape_bounds(&mut self, id: u64, bounds: Rect) -> bool {
        if !valid_bounds(bounds) {
            return false;
        }
        let Some(index) = self.shape_index(id) else {
            return false;
        };
        let rectangle = &mut self.shapes[index];
        if rectangle.bounds == bounds
            || !validation::segment_geometry_valid(
                Shape {
                    bounds,
                    ..*rectangle
                },
                self.bends.get(&id).map(Vec::as_slice),
            )
        {
            return false;
        }
        rectangle.bounds = bounds;
        self.runtime.changed(id);
        true
    }

    /// Apply a collective rigid transform in one scene pass instead of searching
    /// the entire stacking list for every selected object on every pointer sample.
    /// Connected arrows keep their existing endpoint-aware transformation path.
    pub fn transform_unconnected_shapes(
        &mut self,
        originals: &[Shape],
        transform: impl Fn(Shape) -> (Rect, Option<f64>),
    ) -> bool {
        let originals: HashMap<_, _> = originals.iter().map(|s| (s.id, *s)).collect();
        let mut changed = false;
        for shape in &mut self.shapes {
            let Some(original) = originals.get(&shape.id).copied() else {
                continue;
            };
            if self.connectors.contains_key(&shape.id) {
                continue;
            }
            let (bounds, angle) = transform(original);
            // Match the existing individual setters' independent validation and no-op behavior.
            let mut object_changed = false;
            if valid_bounds(bounds)
                && shape.bounds != bounds
                && validation::segment_geometry_valid(
                    Shape { bounds, ..*shape },
                    self.bends.get(&shape.id).map(Vec::as_slice),
                )
            {
                shape.bounds = bounds;
                object_changed = true;
            }
            if let Some(angle) = angle.filter(|a| a.is_finite())
                && shape.angle != angle
                && validation::segment_geometry_valid(
                    Shape { angle, ..*shape },
                    self.bends.get(&shape.id).map(Vec::as_slice),
                )
            {
                shape.angle = angle;
                object_changed = true;
            }
            if object_changed {
                self.runtime.changed(shape.id);
                changed = true;
            }
        }
        changed
    }

    /// Change only the orientation, leaving object ID, center, and dimensions untouched.
    pub fn set_shape_angle(&mut self, id: u64, angle: f64) -> bool {
        if !angle.is_finite() {
            return false;
        }
        let Some(index) = self.shape_index(id) else {
            return false;
        };
        let rectangle = &mut self.shapes[index];
        if rectangle.angle == angle
            || !validation::segment_geometry_valid(
                Shape {
                    angle,
                    ..*rectangle
                },
                self.bends.get(&id).map(Vec::as_slice),
            )
        {
            return false;
        }
        rectangle.angle = angle;
        self.runtime.changed(id);
        true
    }

    /// Store a valid shape; reject non-finite or zero-area geometry.
    pub fn add_shape(&mut self, kind: ShapeKind, bounds: Rect) -> Option<Shape> {
        // Keep area shape creation unchanged; directed tools must provide both endpoints.
        if kind.is_segment()
            || matches!(
                kind,
                ShapeKind::Pen | ShapeKind::Text | ShapeKind::Image | ShapeKind::Table
            )
        {
            // Pen, Text, Image and Table must provide content, not just rectangular bounds.
            return None;
        }
        self.add_geometry(kind, bounds, 0.)
    }

    /// Add a directed segment to the same stacking order as area shapes.
    pub fn add_segment(&mut self, kind: ShapeKind, segment: Segment) -> Option<Shape> {
        if !kind.is_segment() {
            return None;
        }
        let (bounds, angle) = segment.geometry()?;
        self.add_geometry(kind, bounds, angle)
    }

    /// Update the entire segment atomically; invalid endpoint drags leave the object intact.
    pub fn set_segment(&mut self, id: u64, segment: Segment) -> bool {
        let Some((bounds, angle)) = segment.geometry() else {
            return false;
        };
        if !valid_bounds(bounds) || !angle.is_finite() {
            return false;
        }
        let Some(index) = self
            .shape_index(id)
            .filter(|&i| self.shapes[i].kind.is_segment())
        else {
            return false;
        };
        let shape = &mut self.shapes[index];
        // A two-point offset path must be cleared even if its old enclosure matches.
        if shape.bounds == bounds && shape.angle == angle && !self.bends.contains_key(&id) {
            return false;
        }
        shape.bounds = bounds;
        shape.angle = angle;
        // A two-endpoint path has no stored intermediate vertices.
        self.bends.remove(&id);
        self.runtime.changed(id);
        true
    }

    /// Share ID allocation and validation without duplicating scene storage.
    fn add_geometry(&mut self, kind: ShapeKind, bounds: Rect, angle: f64) -> Option<Shape> {
        if !valid_bounds(bounds) || !angle.is_finite() {
            return None;
        }
        let id = self.next_id.checked_add(1)?;
        self.next_id = id;
        // Area shapes start unrotated; segments carry their directed angle from the drag.
        let rectangle = Shape {
            // Record the geometry kind alongside the original ID, bounds and angle.
            kind,
            id,
            bounds,
            angle,
        };
        self.runtime.appended(id, self.shapes.len());
        self.shapes.push(rectangle);
        Some(rectangle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The original rectangle test passes the explicit kind to the shared constructor.
    /// Reject an empty rectangle and assign different IDs to valid objects.
    #[test]
    fn validates_and_identifies_shapes() {
        let mut scene = Scene::default();
        assert!(scene.add_shape(ShapeKind::Rectangle, Rect::ZERO).is_none());
        let first = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(0., 0., 20., 30.))
            .unwrap();
        let second = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(4., 5., 8., 9.))
            .unwrap();
        assert_ne!(first.id, second.id);
        assert_eq!(scene.shapes(), &[first, second]);
    }
}

#[cfg(test)]
mod added_shape_tests {
    use super::*;

    /// Empty corners of the top shape reveal the rectangle underneath, even after rotation.
    #[test]
    fn hit_testing_uses_actual_shape_geometry() {
        for kind in [ShapeKind::Triangle, ShapeKind::Circle] {
            let mut scene = Scene::default();
            let bounds = Rect::new(10., 10., 110., 110.);
            let back = scene.add_shape(ShapeKind::Rectangle, bounds).unwrap();
            let front = scene.add_shape(kind, bounds).unwrap();
            assert_eq!(scene.shape_at(Point::new(15., 15.)).unwrap().id, back.id);
            assert_eq!(scene.shape_at(bounds.center()).unwrap().id, front.id);
            let angle = std::f64::consts::FRAC_PI_4;
            scene.set_shape_angle(front.id, angle);
            let outside = transform::rotate_point(Point::new(15., 15.), bounds.center(), angle);
            assert_ne!(scene.shape_at(outside).map(|s| s.id), Some(front.id));
            assert_eq!(scene.shape_at(bounds.center()).unwrap().id, front.id);
        }
    }
}

#[cfg(test)]
mod stability_empty_text_tests {
    use super::*;

    /// Erasing all content must remove the entire object, not strand style or
    /// persistent group records that would make native validation fail.
    #[test]
    fn empty_text_removes_style_and_group_membership() {
        let mut scene = Scene::default();
        let text = scene
            .add_text("temporary".into(), Rect::new(0., 0., 100., 40.))
            .unwrap();
        let shape = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(130., 0., 180., 50.))
            .unwrap();
        assert!(scene.set_style(
            text.id,
            ObjectStyle {
                opacity: 50,
                ..Default::default()
            }
        ));
        assert!(scene.group_shapes(&[text.id, shape.id]));
        assert!(scene.set_text(text.id, String::new(), text.bounds));
        assert!(scene.text(text.id).is_none());
        assert!(scene.group_of(shape.id).is_none());
        assert!(scene.validate().is_ok());
    }
}

#[cfg(test)]
mod stability_bent_hit_tests {
    use super::*;

    /// Scene-aware hit testing must use stored path vertices, never the phantom chord.
    #[test]
    fn bent_path_uses_scene_owned_geometry() {
        let mut scene = Scene::default();
        let points = [
            Point::new(20., 20.),
            Point::new(60., 20.),
            Point::new(60., 80.),
        ];
        let shape = scene
            .add_segment(
                ShapeKind::Line,
                Segment {
                    start: points[0],
                    end: points[2],
                },
            )
            .unwrap();
        assert!(scene.set_polyline(shape.id, &points));
        assert!(scene.shape_at(Point::new(40., 50.)).is_none());
        assert_eq!(scene.shape_at(Point::new(60., 50.)).unwrap().id, shape.id);
    }
}

#[cfg(test)]
mod indexing_bench {
    use super::*;
    use std::{hint::black_box, time::Instant};

    // Equivalent scene edits and connector refreshes on every revision. Timing
    // excludes fixture construction and evaluates CPU scene work, not UI FPS.
    #[test]
    #[ignore = "opt-in release scene indexing benchmark"]
    fn measure_scene_indexing() {
        let mut scene = Scene::default();
        for i in 0..5000 {
            let x = f64::from(i) * 30.;
            scene
                .add_shape(ShapeKind::Rectangle, Rect::new(x, 0., x + 20., 20.))
                .unwrap();
        }
        let last = scene.shapes().last().unwrap().id;
        assert!(scene.set_shape_angle(last, 0.25));
        let start = Instant::now();
        for i in 0..50_000 {
            assert!(scene.set_shape_angle(black_box(last), if i % 2 == 0 { 0.5 } else { 0.25 }));
        }
        let lookup = start.elapsed();
        let mut pairs = Scene::default();
        let mut targets = Vec::new();
        for i in 0..500 {
            let x = f64::from(i) * 100.;
            let body = pairs
                .add_shape(ShapeKind::Rectangle, Rect::new(x, 0., x + 30., 30.))
                .unwrap();
            let arrow = pairs
                .add_segment(
                    ShapeKind::Arrow,
                    Segment {
                        start: Point::new(x + 30., 15.),
                        end: Point::new(x + 60., 15.),
                    },
                )
                .unwrap();
            assert!(pairs.set_attachments(
                arrow.id,
                [
                    Some(Attachment {
                        target: body.id,
                        anchor: 1,
                        offset: 0.5
                    }),
                    None
                ]
            ));
            targets.push(body.id);
        }
        let target = *targets.last().unwrap();
        let bounds = pairs.shapes()[998].bounds;
        assert!(pairs.validate().is_ok());
        let start = Instant::now();
        for i in 0..500 {
            assert!(pairs.set_shape_bounds(
                target,
                bounds + kurbo::Vec2::new(if i % 2 == 0 { 1. } else { 0. }, 0.)
            ));
            assert!(pairs.refresh_connectors_for(&[target]));
        }
        let connectors = start.elapsed();
        assert!(pairs.validate().is_ok());
        println!(
            "last-of-5000 50000 angle updates: {:.3} ms; 500 moves of one of 500 connector targets: {:.3} ms",
            lookup.as_secs_f64() * 1000.,
            connectors.as_secs_f64() * 1000.
        );
    }
    /// Measure the actual existing hit-test loop, including a worst-case miss
    /// and a hit near the bottom of stacking, before adding a spatial index.
    #[test]
    #[ignore = "opt-in release hit-test benchmark"]
    fn measure_spatial_query_cost() {
        let mut scene = Scene::default();
        for i in 0..5000 {
            let x = f64::from(i) * 30.;
            scene
                .add_shape(ShapeKind::Rectangle, Rect::new(x, 0., x + 20., 20.))
                .unwrap();
        }
        let start = Instant::now();
        for _ in 0..2000 {
            assert!(
                black_box(&scene)
                    .shape_at(black_box(Point::new(-100., -100.)))
                    .is_none()
            );
            assert_eq!(
                black_box(&scene)
                    .shape_at(black_box(Point::new(10., 10.)))
                    .unwrap()
                    .id,
                1
            );
        }
        println!(
            "4000 worst-case hits/misses: {:.3} ms",
            start.elapsed().as_secs_f64() * 1000.
        );
    }
}
