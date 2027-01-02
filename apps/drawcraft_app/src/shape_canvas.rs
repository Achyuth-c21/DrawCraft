//! Desktop adapter for shape gestures and CPU-rendered scene presentation.
//! All document object types share the engine and canvas interaction adapter.

use super::canvas_view::{Camera, RasterRegion, View};
use super::interaction_overlay::{
    InteractionOverlay, NavigationOverlay, paint_area, paint_handles, paint_pen, paint_segment,
    paint_segment_handles,
};
use super::table_editor::TableEditor;
use super::text_editor::{EditAction, TextEditor};
use drawcraft_engine::Engine;
use drawcraft_scene::{Point, ShapeKind};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};

/// The raster cache is reused until drawing, size, scale, or theme changes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct RasterKey {
    revision: u64,
    size: [u32; 2],
    origin: [u64; 2],
    density: u32,
    color: Color32,
    // Rebuild once when saved text is temporarily hidden for native editing.
    hidden_text: Option<u64>,
    // Only the edited table cell is hidden under the native widget.
    hidden_cell: Option<(u64, usize, usize)>,
}

// egui exposes text clipboard transport, not arbitrary native MIME bytes.
// Use compact base64 for new data; the previous hexadecimal prefix stays readable.
const CLIPBOARD_PREFIX: &str = "DrawCraft-CBOR-2:";
const LEGACY_CLIPBOARD_PREFIX: &str = "DrawCraft-CBOR-1:";

fn encode_clipboard(scene: &drawcraft_scene::Scene) -> Result<String, String> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let bytes = drawcraft_storage::encode(scene)?;
    let mut text = String::from(CLIPBOARD_PREFIX);
    let needed = base64::encoded_len(bytes.len(), true).ok_or("Clipboard too large")?;
    text.try_reserve_exact(needed)
        .map_err(|_| "Not enough memory for clipboard".to_owned())?;
    STANDARD.encode_string(&bytes, &mut text);
    Ok(text)
}

/// Unrelated clipboard text isn't a drawing. Both supported transports must
/// pass native decoding, including the version-two integrity checksum.
fn decode_clipboard(text: &str) -> Result<Option<drawcraft_scene::Scene>, String> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let bytes = if let Some(payload) = text.strip_prefix(CLIPBOARD_PREFIX) {
        let maximum = (payload.len() / 4)
            .checked_add(1)
            .and_then(|n| n.checked_mul(3))
            .ok_or("Clipboard too large")?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(maximum)
            .map_err(|_| "Not enough memory for clipboard".to_owned())?;
        STANDARD
            .decode_vec(payload, &mut bytes)
            .map_err(|_| "Invalid DrawCraft clipboard data".to_owned())?;
        bytes
    } else if let Some(payload) = text.strip_prefix(LEGACY_CLIPBOARD_PREFIX) {
        if !payload.len().is_multiple_of(2) {
            return Err("Invalid DrawCraft clipboard data".into());
        }
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(payload.len() / 2)
            .map_err(|_| "Not enough memory for clipboard".to_owned())?;
        for pair in payload.as_bytes().as_chunks::<2>().0 {
            let high = (pair[0] as char)
                .to_digit(16)
                .ok_or("Invalid DrawCraft clipboard data")?;
            let low = (pair[1] as char)
                .to_digit(16)
                .ok_or("Invalid DrawCraft clipboard data")?;
            bytes.push((high * 16 + low) as u8);
        }
        bytes
    } else {
        return Ok(None);
    };
    drawcraft_storage::decode(&bytes).map(Some)
}

/// Rotated object bounds projected into the current canvas view. Groups remain
/// intact because their visual bounds are the union of their member shapes.
fn library_visual_bounds(
    scene: &drawcraft_scene::Scene,
    shape: &drawcraft_scene::Shape,
    view: View,
) -> Rect {
    let center = shape.bounds.center();
    let (sin, cos) = shape.angle.sin_cos();
    let half_w = shape.bounds.width() * 0.5;
    let half_h = shape.bounds.height() * 0.5;
    let ext_x = half_w * cos.abs() + half_h * sin.abs();
    let ext_y = half_w * sin.abs() + half_h * cos.abs();
    let mut bounds = drawcraft_scene::Rect::new(
        center.x - ext_x,
        center.y - ext_y,
        center.x + ext_x,
        center.y + ext_y,
    );
    // Open paths may extend outside the area enclosure (especially arrowheads).
    if shape.kind.is_segment() {
        let mut points = scene.segment_points(*shape);
        if shape.kind == ShapeKind::Arrow && points.len() >= 2 {
            let n = points.len();
            points.extend(
                drawcraft_scene::segment::Segment {
                    start: points[n - 2],
                    end: points[n - 1],
                }
                .arrow_wings(),
            );
        }
        for point in points {
            bounds = bounds.union_pt(point);
        }
    } else if shape.kind == ShapeKind::Pen {
        for point in scene.pen_points(*shape) {
            bounds = bounds.union_pt(point);
        }
    }
    let style = scene.style(shape.id);
    // The old 12-point gap measured geometric edges only; two thick strokes
    // could still overlap. Include visible stroke ink (mitered triangles need extra room).
    let ink = if style.ink([0, 0, 0, 255], 1.)[3] > 0 {
        view.length(style.width)
            * if shape.kind == ShapeKind::Triangle {
                2.
            } else {
                0.5
            }
    } else {
        0.
    };
    view.project_rect(bounds).expand(ink)
}

/// Find an unoccupied position in the actual unobstructed canvas area.
/// A crowded view can place the item beside its neighbors, then reveal it by panning.
fn library_click_position(
    fragment: &drawcraft_scene::Scene,
    existing: &drawcraft_scene::Scene,
    view: View,
    available: Rect,
) -> Pos2 {
    const GAP: f32 = 12.;
    let center = available.center();
    let Some(raw) = fragment
        .shapes()
        .iter()
        .map(|s| s.bounds)
        .reduce(|a, b| a.union(b))
    else {
        return center;
    };
    let Some(visual) = fragment
        .shapes()
        .iter()
        .map(|s| library_visual_bounds(fragment, s, view))
        .reduce(|a, b| a.union(b))
    else {
        return center;
    };
    // append_fragment centers the original, unrotated union.
    let candidate = visual.translate(center - view.project(raw.center()));
    if !candidate.is_finite() || !candidate.is_positive() {
        return center;
    }
    let obstacles: Vec<Rect> = existing
        .shapes()
        .iter()
        .map(|s| library_visual_bounds(existing, s, view).expand(GAP * 0.5))
        .filter(|r| r.is_finite() && r.is_positive())
        .collect();
    let free = |offset: Vec2| {
        let bounds = candidate.translate(offset).expand(GAP * 0.5);
        !obstacles.iter().any(|r| r.intersects(bounds))
    };
    // An oversized fragment cannot fully fit; allow it to straddle the available
    // viewport as long as its center is visible and all existing objects are avoided.
    let visible = |offset: Vec2| {
        let r = candidate.translate(offset);
        available.contains_rect(r)
            || ((r.width() > available.width() || r.height() > available.height())
                && available.contains(r.center()))
    };
    if free(Vec2::ZERO) && visible(Vec2::ZERO) {
        return center;
    }
    let step = candidate.size() + Vec2::splat(GAP + 0.5);
    for ring in 1_i32..=8 {
        let mut best: Option<Vec2> = None;
        for x in (-ring..=ring).rev() {
            for y in -ring..=ring {
                if x.abs().max(y.abs()) != ring {
                    continue;
                }
                let delta = Vec2::new(x as f32 * step.x, y as f32 * step.y);
                if visible(delta)
                    && free(delta)
                    && best.is_none_or(|p| delta.length_sq() < p.length_sq())
                {
                    best = Some(delta);
                }
            }
        }
        if let Some(delta) = best {
            return center + delta;
        }
    }
    let Some(envelope) = obstacles.iter().copied().reduce(|a, b| a.union(b)) else {
        return center;
    };
    let gap = GAP * 0.5 + 0.5;
    [
        Vec2::new(envelope.right() - candidate.left() + gap, 0.),
        Vec2::new(envelope.left() - candidate.right() - gap, 0.),
        Vec2::new(0., envelope.bottom() - candidate.top() + gap),
        Vec2::new(0., envelope.top() - candidate.bottom() - gap),
    ]
    .into_iter()
    .filter(|d| d.is_finite() && free(*d))
    .min_by(|a, b| a.length_sq().total_cmp(&b.length_sq()))
    .map(|delta| center + delta)
    .unwrap_or(center)
}

/// Owns the shared engine and the desktop-only GPU texture for the canvas.
#[derive(Default)]
pub(super) struct ShapeCanvas {
    engine: Engine,
    // Transient appearance for the selected object; never stored or undoable.
    property_preview: Option<(u64, drawcraft_scene::ObjectStyle)>,
    // Camera never changes the saved drawing or undo history.
    camera: Camera,
    raster_region: Option<RasterRegion>,
    pan_drag: Option<(egui::PointerButton, Pos2)>,
    // Retain the viewport texture throughout rapid zoom input, then sharpen after idle.
    zoom_until: f64,
    live_zoom: bool,
    // Accumulate independent native pinch deltas until the next UI frame.
    native_pinch: Option<f32>,
    texture: Option<egui::TextureHandle>,
    key: Option<RasterKey>,
    raster_worker: Option<super::raster_worker::RasterWorker>,
    background_render_enabled: bool,
    // Selected objects share cached surrounding scene layers.
    interaction_overlay: InteractionOverlay,
    // Camera navigation paints all vector objects directly in their stacking order.
    navigation_overlay: NavigationOverlay,
    // The editor holds only a draft; saved text remains in the shared scene.
    text_editor: Option<TextEditor>,
    table_editor: Option<TableEditor>,
    // Hover-only geometry is painted by egui, without rebuilding the cached raster.
    table_guide: Option<[Point; 2]>,
    // Only two actual clicks on the same midpoint may insert a vertex.
    previous_midpoint_click: Option<(u64, usize)>,
    // Desktop-only eraser cursor geometry, independent of the raster cache.
    eraser_cursor: Option<(Pos2, bool)>,
    // Presentation laser overlay is separate from permanent canvas objects.
    laser: super::laser::LaserTrail,
}

impl ShapeCanvas {
    /// Native presentation can keep processing input during settled raster work.
    /// Headless callers can opt in explicitly for deterministic worker tests.
    pub(super) fn enable_background_render(&mut self) {
        self.background_render_enabled = true;
    }

    fn cancel_background_render(&mut self) {
        if let Some(worker) = &mut self.raster_worker {
            worker.cancel();
        }
    }

    fn install_raster(&mut self, ui: &egui::Ui, key: RasterKey, image: Option<egui::ColorImage>) {
        self.texture = image.map(|image| match self.texture.take() {
            Some(mut texture) => {
                texture.set(image, egui::TextureOptions::LINEAR);
                texture
            }
            None => ui.ctx().load_texture(
                "drawcraft.canvas.shapes",
                image,
                egui::TextureOptions::LINEAR,
            ),
        });
        self.key = Some(key);
    }

    /// Use the same world-space hit testing as selection to distinguish blank canvas.
    pub(super) fn empty_at(&self, screen: Rect, pos: Pos2) -> bool {
        let point = self.view(screen).unproject(pos);
        self.engine.shape_at(point).is_none()
            && self.engine.resize_target_at(point).is_none()
            && !self.engine.endpoint_handle_at(point)
            && !self.engine.rotation_handle_at(point)
            && self.engine.table_divider_at(point).is_none()
            && self
                .engine
                .multi_selection_box()
                .is_none_or(|r| !r.contains(point))
    }

    /// Dismiss contextual selection chrome without starting a canvas gesture.
    pub(super) fn clear_selection(&mut self) {
        self.engine.clear_selection();
    }

    /// A saved Library fragment comes from the committed selected objects, not UI pixels.
    pub(super) fn library_selection(
        &self,
        screen: Rect,
        pos: Pos2,
    ) -> Result<drawcraft_scene::Scene, String> {
        if self.text_editor.is_some() || self.table_editor.is_some() {
            return Err("Finish editing before adding to the Library".into());
        }
        if !self
            .engine
            .library_selection_contains(self.view(screen).unproject(pos))
        {
            return Err("Right-click a selected object".into());
        }
        self.engine.selected_fragment()
    }

    /// Click-to-add prefers the center, then a nearby free position with a small
    /// screen-space gap. Explicit drag/drop never uses this placement rule.
    pub(super) fn insert_library(
        &mut self,
        scene: &drawcraft_scene::Scene,
        screen: Rect,
        available: Rect,
    ) -> Result<(), String> {
        self.finish_document_input();
        let view = self.view(screen);
        let at = library_click_position(scene, self.engine.scene(), view, available);
        self.engine.insert_fragment(scene, view.unproject(at))?;
        // If a crowded/zoomed canvas required an offscreen placement, reveal
        // the new object without changing any saved scene coordinates.
        if !available.contains(at) {
            self.camera.pan(available.center() - at);
        }
        Ok(())
    }

    /// Library drops reuse the same engine operation as clicks, with a live canvas point.
    pub(super) fn insert_library_at(
        &mut self,
        scene: &drawcraft_scene::Scene,
        screen: Rect,
        at: Pos2,
    ) -> Result<(), String> {
        self.finish_document_input();
        self.engine
            .insert_fragment(scene, self.view(screen).unproject(at))
    }

    /// Only a completed collective selection has a Group or Ungroup menu row.
    pub(super) fn grouping_action(&self) -> Option<bool> {
        if self.text_editor.is_some()
            || self.table_editor.is_some()
            || self.engine.marquee().is_some()
            || self.engine.multi_selected().len() < 2
        {
            return None;
        }
        Some(self.engine.selection_is_group())
    }

    /// Dispatch the right-click action to the shared engine and document history.
    pub(super) fn toggle_group(&mut self) -> bool {
        self.engine.toggle_group()
    }

    /// Remove the captured selection through the shared undoable engine command.
    pub(super) fn delete_selection(&mut self) -> bool {
        self.engine.delete_selection()
    }

    /// Reuse the same shared selection and history for stacking changes.
    pub(super) fn step_selection_stacking(&mut self, forward: bool) -> bool {
        self.engine.step_selection_stacking(forward)
    }

    /// Read selected style and table dimensions from the shared scene.
    pub(super) fn selected_properties(
        &self,
        screen: Rect,
    ) -> Option<super::properties::SelectedProperties> {
        if self.text_editor.is_some() || self.table_editor.is_some() {
            return None;
        }
        let id = self.engine.selected()?;
        let scene = self.engine.scene();
        let shape = scene.shapes().iter().find(|s| s.id == id)?;
        // Compute an accurate screen-space anchor even for a rotated or bent selected object.
        let view = self.view(screen);
        let b = shape.bounds;
        let points = if shape.kind.is_segment() {
            scene.segment_points(*shape)
        } else {
            [
                Point::new(b.x0, b.y0),
                Point::new(b.x1, b.y0),
                Point::new(b.x1, b.y1),
                Point::new(b.x0, b.y1),
            ]
            .into_iter()
            .map(|p| drawcraft_scene::transform::rotate_point(p, b.center(), shape.angle))
            .collect()
        };
        let anchor = points
            .into_iter()
            .map(|p| view.project(p))
            .fold(Rect::NOTHING, |r, p| r.union(Rect::from_min_max(p, p)))
            .expand(8.);
        Some(super::properties::SelectedProperties {
            anchor,
            id,
            kind: shape.kind,
            style: scene.style(id),
            table: scene.table(id).map(|t| (t.rows(), t.columns())),
        })
    }

    /// Display a draft appearance without mutating the scene or history.
    pub(super) fn set_property_preview(
        &mut self,
        preview: Option<(u64, drawcraft_scene::ObjectStyle)>,
    ) {
        self.property_preview = preview;
    }

    /// Property actions follow the same shared editing and history paths as gestures.
    pub(super) fn apply_property(&mut self, id: u64, action: super::properties::PropertyAction) {
        use drawcraft_engine::DocumentCommand;
        let command = match action {
            super::properties::PropertyAction::Style(style) => DocumentCommand::Style { id, style },
            super::properties::PropertyAction::Dimensions(rows, columns) => {
                DocumentCommand::TableDimensions { id, rows, columns }
            }
        };
        // UI controls and CLI style changes dispatch the same validated operation.
        let _ = self
            .engine
            .execute_command(command, &drawcraft_render::RenderTextMeasurer);
    }

    /// View state is independent of drawing commands and native storage.
    pub(super) fn view(&self, screen: Rect) -> View {
        let mut view = self.camera.view(screen);
        view.live_zoom = self.live_zoom;
        view
    }
    pub(super) fn zoom_percent(&self) -> i32 {
        (self.camera.zoom * 100.).round() as i32
    }
    /// Hold a live zoom preview for keyboard, button and pinch input alike.
    fn begin_zoom_preview(&mut self, now: f64) {
        self.live_zoom = true;
        self.zoom_until = now + 0.25;
    }

    pub(super) fn zoom_step(&mut self, screen: Rect, delta: i32, now: f64) {
        let previous = self.camera.zoom;
        self.camera.zoom_at(
            screen,
            screen.center(),
            (self.zoom_percent() + delta) as f32 / 100.,
        );
        // At the limit there is no new scale to preview or settle.
        if self.camera.zoom != previous {
            self.begin_zoom_preview(now);
        }
    }
    /// Place imported media at the center of the visible world, not the original screen origin.
    pub(super) fn image_placement(
        &self,
        image: &drawcraft_render::ImportedImage,
        screen: Rect,
    ) -> drawcraft_scene::Rect {
        let world = self.view(screen).world_rect();
        let local = Rect::from_min_size(Pos2::ZERO, screen.size() / self.camera.zoom);
        super::image_import::placement(image, local) + (world.origin() - Point::ZERO)
    }

    /// Receive a Wayland pinch delta only when canvas input is allowed; blocked
    /// gestures must be discarded, not accumulated for the next modal-free frame.
    pub(super) fn add_native_pinch(&mut self, factor: f32, blocked: bool) {
        if blocked {
            self.native_pinch = None;
            return;
        }
        if factor.is_finite() && (factor - 1.).abs() > 1e-6 {
            self.native_pinch = Some(self.native_pinch.unwrap_or(1.) * factor);
        }
    }

    /// Pan with Hand, Space+drag or middle mouse. Scroll pans, Ctrl+wheel or pinch zooms about the cursor.
    /// Consume navigation gestures before any document editing tool can see them.
    pub(super) fn interact_navigation(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        hand: bool,
    ) -> bool {
        let now = ui.input(|i| i.time);
        self.live_zoom = now < self.zoom_until;
        // Search and other text controls own Space while typing. Keep explicit
        // Hand/middle-button navigation independent from keyboard focus.
        let keyboard_free = !ui.ctx().egui_wants_keyboard_input();
        if self.text_editor.is_some() || self.table_editor.is_some() {
            self.pan_drag = None;
            self.native_pinch = None;
            return false;
        }
        // Hand may retain a selection for navigation. Idle Escape should
        // dismiss its chrome, without changing selection on a tool switch or
        // interrupting a held pan gesture.
        if hand
            && self.pan_drag.is_none()
            && ui.input(|i| i.focused && !i.pointer.any_down() && i.key_pressed(egui::Key::Escape))
        {
            self.engine.escape_selection();
        }
        // Consume exactly the shortcuts previously handled by egui's global interface zoom.
        let (plus, minus, reset) = ui.input_mut(|i| {
            let plus = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Plus)
                || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Equals);
            let minus = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Minus);
            let reset = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Num0);
            (plus, minus, reset)
        });
        let previous = self.camera;
        if reset {
            self.camera.zoom_at(screen, screen.center(), 1.);
            // Reset is also a no-op when already at 100%.
            if self.camera.zoom != previous.zoom {
                self.begin_zoom_preview(now);
            }
        } else if plus {
            self.zoom_step(screen, 10, now);
        } else if minus {
            self.zoom_step(screen, -10, now);
        }
        let native = self.native_pinch.take();
        let mut consumed = self.pan_drag.is_some() || hand || plus || minus || reset;
        let allowed = |p: Pos2| screen.contains(p) && !occupied.iter().any(|r| r.contains(p));
        ui.input(|i| {
            if !i.focused {
                self.pan_drag = None;
                return;
            }
            // Native pinch and keyboard zoom can always zoom the document, not the panels.
            // Normal scrolling still pans only when the pointer is over the canvas.
            let hover = i.pointer.hover_pos();
            let factor = native.unwrap_or_else(|| i.zoom_delta());
            if (factor - 1.).abs() > 1e-6 {
                let zoom_before = self.camera.zoom;
                self.camera.zoom_at(
                    screen,
                    hover.filter(|p| allowed(*p)).unwrap_or(screen.center()),
                    self.camera.zoom * factor,
                );
                // A pinch beyond either clamp cannot restart the preview timer.
                if self.camera.zoom != zoom_before {
                    self.begin_zoom_preview(now);
                }
                consumed = true;
            } else if hover.is_some_and(allowed) && i.smooth_scroll_delta != Vec2::ZERO {
                self.camera.pan(i.smooth_scroll_delta);
                consumed = true;
            }
            for event in &i.events {
                match event {
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed: true,
                        ..
                    } if allowed(*pos)
                        && (*button == egui::PointerButton::Middle
                            || (*button == egui::PointerButton::Primary
                                && (hand || (keyboard_free && i.key_down(egui::Key::Space))))) =>
                    {
                        self.engine.cancel_shape();
                        self.engine.cancel_selection_drag();
                        self.engine.cancel_erase();
                        self.pan_drag = Some((*button, *pos));
                        consumed = true;
                    }
                    egui::Event::PointerMoved(pos) => {
                        if let Some((button, last)) = self.pan_drag {
                            self.camera.pan(*pos - last);
                            self.pan_drag = Some((button, *pos));
                            consumed = true;
                        }
                    }
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed: false,
                        ..
                    } => {
                        if let Some((active, last)) = self.pan_drag
                            && active == *button
                        {
                            self.camera.pan(*pos - last);
                            self.pan_drag = None;
                            consumed = true;
                        }
                    }
                    _ => {}
                }
            }
            if self
                .pan_drag
                .is_some_and(|(button, _)| !i.pointer.button_down(button))
            {
                self.pan_drag = None;
            }
        });
        if self.pan_drag.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if (hand || (keyboard_free && ui.input(|i| i.key_down(egui::Key::Space))))
            && ui.input(|i| i.pointer.hover_pos().is_some_and(allowed))
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            // Idle Space-hover owns the canvas cursor. Do not steal an
            // already-started selection drag or its release from the engine.
            consumed |= ui.input(|i| {
                !i.pointer.primary_down()
                    && !i.pointer.button_released(egui::PointerButton::Primary)
            });
        }
        // Camera movement also includes hand and scroll panning. Keep the existing
        // navigation painter active through the gesture and settle once movement stops.
        if self.camera != previous && self.camera.zoom == previous.zoom {
            self.begin_zoom_preview(now);
        }
        if self.camera != previous {
            ui.ctx().request_repaint();
        }
        consumed
    }

    /// Place the decoded image via the shared engine, keeping the same selected-object behavior.
    pub(super) fn add_image(
        &mut self,
        asset: drawcraft_scene::ImageAsset,
        bounds: drawcraft_scene::Rect,
    ) {
        // A delayed image decode must not be folded into an open cell session.
        if let Some(editor) = self.table_editor.take() {
            editor.close(&mut self.engine, true);
        }
        if let Some(editor) = self.text_editor.take() {
            editor.commit(&mut self.engine);
        }
        self.engine.cancel_shape();
        let _ = self.engine.execute_command(
            drawcraft_engine::DocumentCommand::Image { asset, bounds },
            &drawcraft_render::RenderTextMeasurer,
        );
    }

    /// Export is available only for a selected object or selected set, not the entire document.
    pub(super) fn can_export_selection(&self) -> bool {
        self.engine.selected().is_some() || !self.engine.multi_selected().is_empty()
    }

    /// Capture committed selected objects, including group membership and all object payloads.
    pub(super) fn export_selection(&mut self) -> Result<drawcraft_scene::Scene, String> {
        self.finish_document_input();
        // Reuse the engine fragment path used by Library instead of cloning the entire document.
        self.engine.selected_fragment()
    }

    /// Finish native input and cancel unfinished pointer gestures before taking either snapshot.
    fn finish_document_input(&mut self) {
        if let Some(editor) = self.table_editor.take() {
            editor.close(&mut self.engine, true);
        }
        if let Some(editor) = self.text_editor.take() {
            editor.commit(&mut self.engine);
        }
        self.engine.cancel_shape();
        self.engine.cancel_selection_drag();
        self.engine.cancel_erase();
    }

    /// Read the current document without ending an editor or pointer gesture.
    pub(super) fn document_scene(&self) -> &drawcraft_scene::Scene {
        self.engine.scene()
    }

    pub(super) fn document_stamp(&self) -> drawcraft_engine::DocumentStamp {
        self.engine.document_stamp()
    }

    /// The live table editor already changes the scene; standalone text is a
    /// separate draft, so unsaved-change checks must include it explicitly.
    pub(super) fn has_pending_text(&self) -> bool {
        self.text_editor
            .as_ref()
            .is_some_and(|editor| editor.has_changes(self.engine.scene()))
    }

    /// Save the full document, unlike export which uses only the current selection.
    pub(super) fn document_snapshot(&mut self) -> drawcraft_scene::Scene {
        self.finish_document_input();
        self.engine.scene().clone()
    }

    /// Install an opened document and invalidate every desktop canvas cache.
    pub(super) fn open_document(&mut self, scene: drawcraft_scene::Scene) -> Result<(), String> {
        self.engine.open_scene(scene)?;
        self.property_preview = None;
        self.camera = Camera::default();
        self.raster_region = None;
        self.pan_drag = None;
        self.live_zoom = false;
        self.zoom_until = 0.;
        self.text_editor = None;
        self.table_editor = None;
        self.cancel_background_render();
        self.texture = None;
        self.key = None;
        self.interaction_overlay = InteractionOverlay::default();
        self.navigation_overlay.clear();
        self.table_guide = None;
        self.previous_midpoint_click = None;
        self.eraser_cursor = None;
        self.laser = Default::default();
        Ok(())
    }

    /// Native editor keystrokes remain local to the editor rather than undoing the document.
    pub(super) fn history_shortcuts(&mut self, ui: &egui::Ui) {
        if self.text_editor.is_some() || self.table_editor.is_some() {
            return;
        }
        // Ctrl/Command+Z undoes; Shift+Z or Y redoes.
        // Consume the more specific Shift shortcut first: egui's logical
        // modifier matching permits extra Shift for ordinary key shortcuts.
        let (undo, redo) = ui.input_mut(|i| {
            let redo = i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::Z,
            ) || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y);
            let undo = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z);
            (undo, redo)
        });
        if (redo && self.engine.redo()) || (undo && self.engine.undo()) {
            ui.ctx().request_repaint();
        }
    }

    /// Handle canvas-only selection commands and platform clipboard events.
    /// Native egui emits Copy/Cut/Paste instead of C/X/V key events; keep those
    /// events untouched when editing text or a table cell. The clipboard carries
    /// the validated native fragment, so independent DrawCraft windows can paste it.
    pub(super) fn selection_shortcuts(&mut self, ui: &egui::Ui) -> Result<bool, String> {
        if self.text_editor.is_some()
            || self.table_editor.is_some()
            || self.engine.selection_transform_active()
            || self.engine.marquee().is_some()
            || self.engine.preview().is_some()
            || self.engine.pen_preview().is_some()
            || self.engine.erase_anchor().is_some()
            || self.pan_drag.is_some()
        {
            return Ok(false);
        }
        let (all, duplicate, group, ungroup, delete, events) = ui.input_mut(|i| {
            // Consume the more specific shortcut first, just as for redo.
            let ungroup = i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::G,
            );
            let group = !ungroup && i.consume_key(egui::Modifiers::COMMAND, egui::Key::G);
            let all = i.consume_key(egui::Modifiers::COMMAND, egui::Key::A);
            let duplicate = i.consume_key(egui::Modifiers::COMMAND, egui::Key::D);
            // Both plain deletion keys share the context-menu action. Modified
            // keys and native editors retain their normal behavior.
            let delete = i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                | i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace);
            let mut events = Vec::new();
            // Move clipboard payloads instead of cloning potentially large image-containing scenes.
            i.events.retain_mut(|event| {
                if matches!(
                    event,
                    egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)
                ) {
                    events.push(std::mem::replace(event, egui::Event::Copy));
                    false
                } else {
                    true
                }
            });
            (all, duplicate, group, ungroup, delete, events)
        });
        let mut select_tool = all;
        if all {
            self.engine.select_all();
        }
        if let Some(is_group) = self.grouping_action()
            && ((group && !is_group) || (ungroup && is_group))
        {
            self.toggle_group();
        }
        if duplicate && let Ok(fragment) = self.engine.selected_fragment() {
            // Duplicate just beside the original at a screen-sized offset, independent of zoom.
            let bounds = fragment
                .shapes()
                .iter()
                .map(|s| s.bounds)
                .reduce(|a, b| a.union(b))
                .ok_or("Empty selection")?;
            let offset = 24. / f64::from(self.camera.zoom);
            self.engine.insert_fragment(
                &fragment,
                Point::new(bounds.center().x + offset, bounds.center().y + offset),
            )?;
            select_tool = true;
        }
        for event in events {
            match event {
                egui::Event::Copy | egui::Event::Cut => {
                    if let Ok(fragment) = self.engine.selected_fragment() {
                        // Cut removes objects only after the clipboard payload was successfully encoded.
                        ui.ctx().copy_text(encode_clipboard(&fragment)?);
                        if matches!(event, egui::Event::Cut) {
                            self.engine.delete_selection();
                        }
                    }
                }
                egui::Event::Paste(text) => {
                    if let Some(fragment) = decode_clipboard(&text)? {
                        // Paste near the pointer or viewport center, never replacing the original objects.
                        let screen = ui.max_rect();
                        if screen.is_finite() && screen.is_positive() {
                            let target = ui
                                .input(|i| i.pointer.hover_pos())
                                .filter(|pos| screen.contains(*pos))
                                .unwrap_or(screen.center());
                            self.engine
                                .insert_fragment(&fragment, self.view(screen).unproject(target))?;
                            select_tool = true;
                        }
                    }
                }
                _ => {}
            }
        }
        // Deleting a grouped or temporary selection is one undoable edit.
        let deleted = delete && self.engine.delete_selection();
        if select_tool || group || ungroup || deleted {
            ui.ctx().request_repaint();
        }
        Ok(select_tool)
    }

    /// Document history is unavailable during editing, as with the keyboard shortcuts.
    pub(super) fn can_history(&self, redo: bool) -> bool {
        // Committing a draft before checking redo destroyed the existing redo stack.
        if self.text_editor.is_some() || self.table_editor.is_some() {
            return false;
        }
        if redo {
            self.engine.can_redo()
        } else {
            self.engine.can_undo()
        }
    }

    /// Apply document history only when no text/cell editor owns the transaction.
    pub(super) fn history_action(&mut self, redo: bool) {
        // The keyboard and toolbar now share the same scope; neither commits an
        // editor just to execute an unavailable history action.
        if !self.can_history(redo) {
            return;
        }
        if redo {
            self.engine.redo();
        } else {
            self.engine.undo();
        }
    }

    /// A double click in Select opens exactly the addressed table cell.
    pub(super) fn interact_table(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        enabled: bool,
    ) -> bool {
        let view = self.view(screen);
        // Match the engine's grab radius to the camera before routing any handle input.
        self.engine.set_selection_zoom(f64::from(view.camera.zoom));
        self.table_guide = None;
        if self.table_editor.is_some() {
            // The editor lets presses on dividers finish the text session and start a drag.
            if let Some(pos) = ui.input(|i| i.pointer.hover_pos())
                && !occupied.iter().any(|r| r.contains(pos))
            {
                self.update_table_guide(ui, view.unproject(pos));
            }
            return true;
        }
        // The collective selection owns pointer input until deselected; no cell editor steals the release.
        if !enabled || self.text_editor.is_some() || !self.engine.multi_selected().is_empty() {
            return false;
        }
        let Some(pos) = ui.input(|i| {
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary)
                .then(|| i.pointer.interact_pos())
                .flatten()
        }) else {
            return false;
        };
        if !screen.contains(pos) || occupied.iter().any(|r| r.contains(pos)) {
            return false;
        }
        let point = view.unproject(pos);
        // A double-click on a divider should not unexpectedly enter a cell editor.
        if self.engine.table_divider_at(point).is_some() {
            return false;
        }
        let Some(shape) = self
            .engine
            .shape_at(point)
            .filter(|s| s.kind == ShapeKind::Table && self.engine.scene().group_of(s.id).is_none())
        else {
            return false;
        };
        self.engine.cancel_selection_drag();
        self.table_editor = TableEditor::new(&self.engine, shape, point, view);
        if self.table_editor.is_some() {
            self.engine.begin_table_edit();
        }
        self.table_editor.is_some()
    }

    /// Resolve cell commit/cancel before painting the scene's hidden-cell texture.
    pub(super) fn prepare_table_editor(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        protected_controls: &[Rect],
        occupied: &[Rect],
    ) {
        let view = self.view(screen);
        // Match the engine's grab radius to the camera before routing any handle input.
        self.engine.set_selection_zoom(f64::from(view.camera.zoom));
        let Some(editor) = &mut self.table_editor else {
            return;
        };
        // Draw the disabled editor but do not route a modal's pointer/keyboard
        // events through the native cell transaction.
        if !ui.is_enabled() {
            return;
        }
        // History is disabled during editing; the title/menu may lead to a
        // canceled file action. Neither press should commit the cell or grab a divider.
        if ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| protected_controls.iter().any(|r| r.contains(p)))
        }) {
            return;
        }
        // The widened divider target must also win over the text editor when it overlaps the cell interior.
        let divider_press = ui
            .input(|i| {
                i.pointer
                    .button_pressed(egui::PointerButton::Primary)
                    .then(|| i.pointer.interact_pos())
                    .flatten()
            })
            // Use the same occupied screen rectangles as other canvas gestures.
            // Committing a cell on an outside click must not also grab a divider
            // hidden by a toolbar or floating panel at that screen position.
            .filter(|p| !occupied.iter().any(|r| r.contains(*p)))
            .map(|p| view.unproject(p))
            .filter(|p| self.engine.table_divider_at(*p).is_some());
        if let Some(save) = if divider_press.is_some() {
            Some(true)
        } else {
            editor.finish(&self.engine, ui, view)
        } {
            if let Some(editor) = self.table_editor.take() {
                editor.close(&mut self.engine, save);
            }
            // Pass the same press into the resize engine rather than requiring a second click.
            if save && let Some(point) = divider_press {
                self.engine.begin_selection(point);
            }
            ui.ctx().request_repaint();
        }
    }

    /// Draw only a still-active cell editor after the document ink.
    pub(super) fn paint_table_editor(&mut self, ui: &mut egui::Ui, screen: Rect, color: Color32) {
        let view = self.view(screen);
        if let Some(editor) = &mut self.table_editor {
            editor.paint(&mut self.engine, ui, color, view);
        }
    }

    /// Route a Text-tool click or a double-click on existing text before normal canvas gestures.
    pub(super) fn interact_text(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        text_enabled: bool,
        select_enabled: bool,
    ) -> bool {
        let view = self.view(screen);
        if self.text_editor.is_some() {
            return true;
        }
        // A single Text click creates text; Select only opens an existing text object on double-click.
        let click = ui.input(|input| {
            if (text_enabled && input.pointer.button_clicked(egui::PointerButton::Primary))
                // An individual text editor is not a collective selection action.
                || (select_enabled && self.engine.multi_selected().is_empty()
                    && input
                        .pointer
                        .button_double_clicked(egui::PointerButton::Primary))
            {
                input.pointer.interact_pos()
            } else {
                None
            }
        });
        let Some(pos) = click else {
            return false;
        };
        if !screen.contains(pos) || occupied.iter().any(|rect| rect.contains(pos)) {
            return false;
        }
        let point = view.unproject(pos);
        if let Some(shape) = self
            .engine
            .shape_at(point)
            .filter(|s| s.kind == ShapeKind::Text && self.engine.scene().group_of(s.id).is_none())
            && let Some(content) = self.engine.scene().text(shape.id)
        {
            self.text_editor = Some(
                TextEditor::existing(shape, content, self.engine.scene().text_wraps(shape.id))
                    .with_format(self.engine.scene().style(shape.id)),
            );
        } else if text_enabled {
            self.text_editor = Some(TextEditor::new(point));
        } else {
            return false;
        }
        // Cancel any prior selection/drawing gesture and let native keyboard input take over.
        self.engine.cancel_shape();
        self.engine.clear_selection();
        true
    }

    /// Resolve text commit/cancel before painting the hidden-text scene layer.
    pub(super) fn prepare_text_editor(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        protected_controls: &[Rect],
    ) {
        let view = self.view(screen);
        // Match the engine's grab radius to the camera before routing any handle input.
        self.engine.set_selection_zoom(f64::from(view.camera.zoom));
        let Some(editor) = &mut self.text_editor else {
            return;
        };
        // A modal owns input; do not let its outside click commit the draft.
        if !ui.is_enabled() {
            return;
        }
        // Keep the edit alive for history and title/menu presses. Neither is
        // a blank-canvas click: committing here destroys redo or the active
        // draft before the user can cancel a file action.
        if ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| protected_controls.iter().any(|r| r.contains(p)))
        }) {
            return;
        }
        match editor.action(ui, view) {
            EditAction::Continue => {}
            action => {
                if let Some(editor) = self.text_editor.take()
                    && matches!(
                        action,
                        EditAction::Commit
                            | EditAction::CommitAndDeselect
                            | EditAction::Transform(_)
                    )
                {
                    editor.commit(&mut self.engine);
                    // The requested outside click dismisses the box, while Ctrl+Enter keeps it selected.
                    if matches!(action, EditAction::CommitAndDeselect) {
                        self.engine.clear_selection();
                    } else if let EditAction::Transform(point) = action {
                        // The press was on a real transform handle; future drag events use the unchanged engine.
                        self.engine.begin_selection(point);
                    }
                }
                // The following scene paint sees the new editor/scene state in this frame.
                ui.ctx().request_repaint();
            }
        }
    }

    /// Draw only a still-active standalone editor after the document ink.
    pub(super) fn paint_text_editor(&mut self, ui: &mut egui::Ui, screen: Rect, color: Color32) {
        let view = self.view(screen);
        if let Some(editor) = &mut self.text_editor {
            editor.paint(ui, view, color);
        }
    }

    /// Route the laser tool without touching the shared scene or raster revision.
    pub(super) fn interact_laser(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        enabled: bool,
    ) -> bool {
        if enabled && self.text_editor.is_none() && self.table_editor.is_none() {
            self.engine.cancel_erase();
            self.eraser_cursor = None;
            self.table_guide = None;
            // Escape first clears active/fading laser ink; a later idle
            // Escape dismisses selection just as the Select tool does.
            if !self.laser.has_trail()
                && ui.input(|i| {
                    i.focused && !i.pointer.any_down() && i.key_pressed(egui::Key::Escape)
                })
            {
                self.engine.escape_selection();
            }
            return self.laser.interact(ui, screen, occupied, true);
        }
        self.laser.interact(ui, screen, occupied, false);
        false
    }

    /// Paint the temporary light above the permanent drawing but below floating controls.
    pub(super) fn paint_laser(&self, ui: &egui::Ui, screen: Rect) {
        self.laser.paint(ui, screen);
    }

    /// Consume pointer events for the Eraser tool only, using the shared whole-object engine commands.
    pub(super) fn interact_eraser(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        enabled: bool,
    ) -> bool {
        let view = self.view(screen);
        self.eraser_cursor = None;
        if !enabled {
            self.engine.cancel_erase();
            return false;
        }
        self.table_guide = None;
        // Same logical screen hit tolerance and interpolation scale as Select.
        self.engine.set_selection_zoom(f64::from(view.camera.zoom));
        // Finish an open editor before allowing its backing scene object to be erased.
        if self.text_editor.is_some() || self.table_editor.is_some() {
            return false;
        }
        if !ui.input(|input| input.focused)
            || ui.input(|input| input.key_pressed(egui::Key::Escape))
        {
            self.engine.cancel_erase();
            return true;
        }
        let allowed = |p: Pos2| screen.contains(p) && !occupied.iter().any(|rect| rect.contains(p));
        // A panel can lie between two allowed samples; break the engine's
        // interpolation before forwarding the new point, including release.
        let erase_to = |engine: &mut Engine, pos: Pos2| {
            if engine.erase_anchor().is_some_and(|start| {
                super::canvas_view::crosses_panel(view.project(start), pos, occupied)
            }) {
                engine.pause_erase();
            }
            engine.erase_to(view.unproject(pos));
        };
        ui.input(|input| {
            for event in &input.events {
                match event {
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        ..
                    } if allowed(*pos) => self.engine.begin_erase(view.unproject(*pos)),
                    egui::Event::PointerMoved(pos) if allowed(*pos) => {
                        erase_to(&mut self.engine, *pos)
                    }
                    egui::Event::PointerMoved(_) => self.engine.pause_erase(),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } => {
                        if allowed(*pos) {
                            erase_to(&mut self.engine, *pos);
                        }
                        self.engine.finish_erase();
                    }
                    _ => {}
                }
            }
            if !input.pointer.primary_down() {
                self.engine.cancel_erase();
            }
        });
        // Set the cursor outside the input read to avoid nested context locking.
        self.eraser_cursor = ui.input(|input| {
            input
                .pointer
                .hover_pos()
                .filter(|p| allowed(*p))
                .map(|p| (p, input.pointer.primary_down()))
        });
        if self.eraser_cursor.is_some() {
            // Use only the small eraser ball over the canvas; panels keep their own cursors.
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        }
        true
    }

    /// The eraser's visible contact ring is drawn independently of scene rendering.
    pub(super) fn clear_eraser_cursor(&mut self) {
        self.eraser_cursor = None;
    }

    pub(super) fn paint_eraser_cursor(&self, ui: &egui::Ui, screen: Rect, color: Color32) {
        if let Some((pos, pressed)) = self.eraser_cursor {
            let painter = ui.painter().with_clip_rect(screen);
            let fill = if pressed {
                color.gamma_multiply(0.20)
            } else {
                Color32::TRANSPARENT
            };
            painter.circle(pos, 10., fill, egui::Stroke::new(1.5, color));
        }
    }

    /// Forward canvas-origin gestures; return true when a one-shot tool should return to Select.
    pub(super) fn interact(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        // None means the selected tool is not a drawing shape.
        kind: Option<ShapeKind>,
    ) -> bool {
        let view = self.view(screen);
        // Keep arrow snapping in fixed screen points during the drawing gesture, even after zooming.
        self.engine.set_selection_zoom(f64::from(view.camera.zoom));
        // Non-shape tools cancel any transient shape draft.
        let Some(kind) = kind else {
            self.engine.cancel_shape();
            return false;
        };
        if !ui.input(|i| i.focused) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.engine.cancel_shape();
            return false;
        }
        ui.input(|input| {
            // Read actual press/release positions, keeping a drag anchored to its first point.
            for (index, event) in input.events.iter().enumerate() {
                match event {
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        ..
                    } if screen.contains(*pos) && !occupied.iter().any(|r| r.contains(*pos)) => {
                        // Forward the chosen shape kind with the same starting canvas point.
                        self.engine.begin_shape(kind, view.unproject(*pos));
                    }
                    // The same draft update handles every pointer-drawn shape.
                    egui::Event::PointerMoved(pos) => {
                        self.engine.update_shape(view.unproject(*pos))
                    }
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } => {
                        self.engine.update_shape(view.unproject(*pos));
                        // Resolve a pen click versus a drawn stroke before choosing the next tool.
                        if self.finish_pointer_gesture(kind) {
                            // The tool switches immediately after this release.
                            // Route only later events through Select; replaying
                            // the whole frame would duplicate the drawing press.
                            if index + 1 < input.events.len() {
                                self.selection_events(
                                    input,
                                    &input.events[index + 1..],
                                    view,
                                    occupied,
                                );
                            }
                            return true;
                        }
                    }
                    _ => {}
                }
            }
            // Avoid a stale draft when the window misses the release outside its surface.
            if !input.pointer.primary_down() {
                self.engine.cancel_shape();
            }
            false
        })
    }

    /// Finish a canvas gesture and report whether the active tool should return to Select.
    fn finish_pointer_gesture(&mut self, kind: ShapeKind) -> bool {
        // A plain canvas click (including tiny pointer jitter) exits Pen without leaving a dot.
        // Check the actual draft to avoid switching tools when a toolbar button is clicked.
        if kind == ShapeKind::Pen
            && self.engine.pen_preview().is_some_and(|points| {
                points
                    .first()
                    .is_some_and(|first| points.iter().all(|point| first.distance(*point) < 2.))
            })
        {
            self.engine.cancel_shape();
            return true;
        }
        // Area shapes need an intentional desktop drag, not sub-two-point
        // pointer jitter. Measure it in logical screen units so zoom does not
        // change the threshold; exact headless/CLI geometry remains unaffected.
        if matches!(
            kind,
            ShapeKind::Rectangle | ShapeKind::Triangle | ShapeKind::Circle
        ) && self.engine.preview().is_some_and(|(_, bounds, _)| {
            bounds.width().hypot(bounds.height()) * f64::from(self.camera.zoom) < 2.
        }) {
            self.engine.cancel_shape();
            return false;
        }
        // Keep Pen active after a genuine stroke, and preserve the existing one-shot shape tools.
        self.engine.finish_shape().is_some() && kind != ShapeKind::Pen
    }

    /// Route Select-tool clicks, movement and resizing without changing toolbar hit areas.
    pub(super) fn interact_selection(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        enabled: bool,
    ) {
        let view = self.view(screen);
        // Match the engine's grab radius to the camera before routing any handle input.
        self.engine.set_selection_zoom(f64::from(view.camera.zoom));
        if !enabled || !ui.input(|i| i.focused) {
            // Cancel either a move or resize, not just movement.
            self.previous_midpoint_click = None;
            self.engine.cancel_selection_drag();
            return;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            // Cancel the current drag without losing the selected handles.
            // A second Escape while idle performs ordinary deselection.
            self.previous_midpoint_click = None;
            self.engine.escape_selection();
            return;
        }
        ui.input(|input| self.selection_events(input, &input.events, view, occupied));
        // A canvas-owned transform continues across occupied panels. Its
        // cursor must follow the active gesture until release, while an idle
        // canvas leaves normal panel hover and cursor ownership alone.
        let active_transform =
            self.engine.selection_transform_active() && ui.input(|i| i.pointer.primary_down());
        if let Some(pos) = ui.input(|i| i.pointer.hover_pos())
            && (active_transform
                || (screen.contains(pos) && !occupied.iter().any(|r| r.contains(pos))))
        {
            let point = view.unproject(pos);
            // Use exactly the same collective box for its hover cursor and drag hit test.
            if !self.engine.multi_selected().is_empty() {
                // The shared dot advertises the same grab cursor as ordinary rotation.
                if self.engine.rotation_handle_at(point) {
                    ui.ctx()
                        .set_cursor_icon(if ui.input(|i| i.pointer.primary_down()) {
                            egui::CursorIcon::Grabbing
                        } else {
                            egui::CursorIcon::Grab
                        });
                } else if self
                    .engine
                    .multi_selection_box()
                    .is_some_and(|bounds| bounds.contains(point))
                {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
                }
            // Path vertices and midpoint insertion handles do not use rectangular resize axes.
            } else if self.update_table_guide(ui, point) {
                // The highlighted line and native cursor both identify the actual drag target.
            } else if self.engine.endpoint_handle_at(point) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
            } else if self.engine.rotation_handle_at(point) {
                // The formerly inactive top dot now shows a grab cursor while rotating.
                ui.ctx()
                    .set_cursor_icon(if ui.input(|i| i.pointer.primary_down()) {
                        egui::CursorIcon::Grabbing
                    } else {
                        egui::CursorIcon::Grab
                    });
            } else if let Some(target) = self.engine.resize_target_at(point) {
                // Adjust the previous fixed resize arrows according to the selected object's angle.
                ui.ctx()
                    .set_cursor_icon(resize_cursor(target, self.engine.selected_angle()));
            }
        }
    }

    /// Process Select events once, including the tail of a frame in which a
    /// one-shot drawing tool returned to Select. Keep the same gesture and
    /// undo dispatch for both full frames and remaining events.
    fn selection_events(
        &mut self,
        input: &egui::InputState,
        events: &[egui::Event],
        view: View,
        occupied: &[Rect],
    ) {
        let screen = view.screen;
        // Text reflow is anchor-relative: process only the final motion per frame.
        let mut text_motion = None;
        let mut matching_midpoint_clicks = false;
        for event in events {
            match event {
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    ..
                } if screen.contains(*pos) && !occupied.iter().any(|r| r.contains(*pos)) => {
                    self.engine.begin_selection(view.unproject(*pos));
                }
                // Use the shared selection dispatcher instead of movement alone.
                egui::Event::PointerMoved(pos) => {
                    if self.engine.is_text_resizing() {
                        text_motion = Some(view.unproject(*pos));
                    } else {
                        self.engine.update_selection_with_table(
                            view.unproject(*pos),
                            drawcraft_render::measure_text,
                        );
                    }
                }
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    ..
                } => {
                    text_motion = None;
                    if self.engine.is_text_resizing() {
                        self.engine.update_formatted_text_resize(
                            view.unproject(*pos),
                            drawcraft_render::measure_styled_text,
                        );
                    } else {
                        self.engine.update_selection_with_table(
                            view.unproject(*pos),
                            drawcraft_render::measure_text,
                        );
                    }
                    // Record the actual unmoved midpoint press, not just the
                    // shape selected after release. A missed click or drag
                    // invalidates the previous midpoint candidate.
                    let click = self
                        .engine
                        .pending_midpoint_click()
                        .filter(|_| input.pointer.button_clicked(egui::PointerButton::Primary));
                    matching_midpoint_clicks =
                        click.is_some() && click == self.previous_midpoint_click;
                    self.previous_midpoint_click = click;
                    // Finish the active gesture, whether it moves or resizes the shape.
                    self.engine.finish_selection_drag();
                }
                _ => {}
            }
        }
        if let Some(point) = text_motion {
            self.engine
                .update_formatted_text_resize(point, drawcraft_render::measure_styled_text);
        }
        // A double-click on a path midpoint inserts a vertex only after the release.
        // Respect the same panel exclusions as ordinary drawing/selection.
        if matching_midpoint_clicks
            && input
                .pointer
                .button_double_clicked(egui::PointerButton::Primary)
            && let Some(pos) = input.pointer.interact_pos()
            && screen.contains(pos)
            && !occupied.iter().any(|r| r.contains(pos))
        {
            self.engine.insert_path_vertex_at(view.unproject(pos));
            self.previous_midpoint_click = None;
        }
        // Losing the release must not leave a movement gesture stuck to the pointer.
        if !input.pointer.primary_down() {
            // Cancel either a move or resize, not just movement.
            self.engine.cancel_selection_drag();
        }
    }

    /// Cache only ephemeral line endpoints, and choose the native resize cursor at that angle.
    fn update_table_guide(&mut self, ui: &egui::Ui, point: Point) -> bool {
        let Some((divider, segment, angle)) = self.engine.table_divider_guide(point) else {
            return false;
        };
        self.table_guide = Some(segment);
        let edge = match divider {
            drawcraft_scene::table::Divider::Left | drawcraft_scene::table::Divider::Column(_) => {
                drawcraft_scene::transform::Edge::Right
            }
            drawcraft_scene::table::Divider::Top | drawcraft_scene::table::Divider::Row(_) => {
                drawcraft_scene::transform::Edge::Bottom
            }
        };
        ui.ctx().set_cursor_icon(resize_cursor(
            drawcraft_scene::transform::ResizeTarget::Edge(edge),
            angle,
        ));
        true
    }

    /// Paint the hovered or dragged line without modifying the saved grid or raster cache.
    pub(super) fn paint_table_guide(&self, ui: &egui::Ui, screen: Rect, color: Color32) {
        let view = self.view(screen);
        if let Some(segment) = self.table_guide {
            let points = segment.map(|p| view.project(p));
            let painter = ui.painter().with_clip_rect(screen);
            painter.line_segment(points, egui::Stroke::new(8., color.gamma_multiply(0.24)));
            painter.line_segment(points, egui::Stroke::new(3., color));
        }
    }

    /// Draw only the transient selection chrome using the same world-space rectangle as hit testing.
    pub(super) fn paint_selection_box(&self, ui: &egui::Ui, screen: Rect, color: Color32) {
        let view = self.view(screen);
        let painter = ui.painter().with_clip_rect(screen);
        if let Some(rect) = self.engine.marquee() {
            // A translucent marquee keeps the candidate objects visible while dragging.
            painter.rect(
                view.project_rect(rect),
                0.,
                color.gamma_multiply(0.08),
                egui::Stroke::new(1., color),
                egui::StrokeKind::Inside,
            );
        } else if let Some(rect) = self.engine.multi_selection_box() {
            // Temporary selections show their separate units, but a persistent group
            // must look and behave like one object. The old per-member loop flooded
            // complex grouped art with thousands of unnecessary internal outlines.
            if !self.engine.selection_is_group() {
                for unit in self.engine.multi_selection_outline_boxes() {
                    if unit != rect {
                        painter.rect_stroke(
                            view.project_rect(unit),
                            0.,
                            egui::Stroke::new(1., color),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
            }
            painter.rect_stroke(
                view.project_rect(rect),
                0.,
                egui::Stroke::new(1., color),
                egui::StrokeKind::Inside,
            );
            // One screen-sized rotation dot for the collective selection, not one per member.
            if let Some(handle) = self.engine.collective_rotation_handle() {
                let surface = Color32::from_gray(if color.r() > 128 { 23 } else { 255 });
                painter.circle(
                    view.project(handle),
                    drawcraft_scene::transform::HANDLE_RADIUS as f32,
                    surface,
                    egui::Stroke::new(1., color),
                );
            }
        }
    }

    /// Paint the transparent drawing layer between the background and floating panels.
    pub(super) fn paint(&mut self, ui: &egui::Ui, screen: Rect, color: Color32) {
        // Settling belongs to rendering: editor/modal input can bypass the
        // navigation handler, which previously stranded the preview density.
        let now = ui.input(|i| i.time);
        self.live_zoom &= now < self.zoom_until;
        if self.live_zoom {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(
                    (self.zoom_until - now).max(0.001),
                ));
        }
        let mut view = self.view(screen);
        // Native editors use the committed raster, not the live navigation
        // painter. They need sharp pixels immediately, not quarter-density ink.
        if self.text_editor.is_some() || self.table_editor.is_some() {
            view.live_zoom = false;
        }
        // Simple geometry is already supported by the existing vector painter. Previously
        // cold selection, deselection and first draft rebuilt viewport-sized CPU textures
        // despite the document ink being unchanged. Keep these scenes vector-only through
        // editing and navigation; mixed content retains its established rendering paths.
        let vector_only = self.engine.scene().shapes().iter().all(|shape| {
            matches!(
                shape.kind,
                ShapeKind::Rectangle
                    | ShapeKind::Triangle
                    | ShapeKind::Circle
                    | ShapeKind::Line
                    | ShapeKind::Arrow
                    | ShapeKind::Pen
            )
        });
        // Collective translation and rotation reuse the same ordered navigation painter:
        // the local content pixels are unchanged while positions and angles move.
        let preview = self
            .property_preview
            .filter(|(id, _)| self.engine.selected() == Some(*id));
        // In a mixed drawing, preview the single selected object through its
        // existing live layer, rather than rebuilding other content textures.
        let navigation = preview.is_none()
            && (view.live_zoom
                || self.pan_drag.is_some()
                || self.engine.collective_move_revision().is_some()
                || self.navigation_overlay.can_keep(
                    &self.engine,
                    color,
                    ui.input(|i| u32::try_from(i.max_texture_side).unwrap_or(u32::MAX)),
                    // Retain navigation pixels only at the same display density.
                    ui.ctx().pixels_per_point(),
                ));
        // Erase marks only change temporary opacity. The ordered live painter
        // retains unmarked content and refreshes the local raster of a newly
        // faded text/table instead of repeatedly uploading the canvas.
        if (vector_only
            || self.engine.erase_preview_revision().is_some()
            || (navigation && !self.engine.is_shape_drawing()))
            && self.text_editor.is_none()
            && self.table_editor.is_none()
        {
            self.cancel_background_render();
            self.interaction_overlay.clear();
            self.navigation_overlay.preview_style = preview;
            self.navigation_overlay.paint(ui, view, color, &self.engine);
            // Draft and pen ink stay above the committed scene via the same existing preview.
            self.paint_draft(ui, view, color);
            return;
        }
        // Keep the existing navigation density while a background settle is
        // pending: a second local texture upload would defeat the fast frame.
        let settling_navigation = self.navigation_overlay.was_active();
        // Selected objects use live rendering; neighboring layers retain their stacking
        // order without re-rasterizing the whole canvas on each transform.
        if let Some(shape) = self
            .engine
            .scene()
            .shapes()
            .iter()
            .find(|shape| Some(shape.id) == self.engine.selected())
            .copied()
            && self.text_editor.is_none()
            && self.table_editor.is_none()
            && self.engine.erase_marks().is_empty()
        {
            self.cancel_background_render();
            self.navigation_overlay.leave();
            self.interaction_overlay.preview_style = preview.map(|(_, style)| style);
            self.interaction_overlay
                .paint(ui, view, color, &self.engine, shape);
            return;
        }
        // Drop the interaction caches when leaving live object selection; ordinary rendering is unchanged.
        self.interaction_overlay.clear();
        // The same committed key is valid before, during and after a transient draft.
        let dpi = ui.ctx().pixels_per_point();
        // Respect the texture capacity reported by this backend, including headless tests.
        let limit = ui.input(|i| u32::try_from(i.max_texture_side).unwrap_or(u32::MAX));
        let region = match self.raster_region {
            Some(region) if region.covers(view, dpi, limit) => region,
            _ => RasterRegion::for_view(view, dpi, limit),
        };
        self.raster_region = Some(region);
        let density = region.density;
        let size = region.size;
        let key = RasterKey {
            // Only committed ink changes the background revision; draft geometry
            // is painted separately and cannot force a cache-key switch.
            revision: self.engine.revision(),
            size,
            origin: [region.origin.x.to_bits(), region.origin.y.to_bits()],
            density: density.to_bits(),
            color,
            // The original remains in the scene but is omitted from the texture during editing.
            hidden_text: self.text_editor.as_ref().and_then(TextEditor::hidden_id),
            hidden_cell: self.table_editor.as_ref().map(|e| (e.id, e.row, e.col)),
        };
        // Re-render only if the scene revision (including selection), viewport size,
        // display density, or theme color changed; otherwise reuse the previous texture.
        if self.key != Some(key) {
            let viewport = drawcraft_render::RenderViewport {
                width: size[0],
                height: size[1],
                pixels_per_point: density,
                origin: region.origin,
            };
            // Only settled, committed ink goes to the background. Native input
            // (hidden text/cell), active selection and erasing stay synchronous.
            // During settlement the ordered live painter keeps current geometry
            // visible; never show a raster for the wrong scene or camera.
            let waiting = self
                .raster_worker
                .as_ref()
                .is_some_and(|worker| worker.is_pending());
            let async_settle = self.background_render_enabled
                && (settling_navigation || waiting)
                && key.hidden_text.is_none()
                && key.hidden_cell.is_none()
                && self.text_editor.is_none()
                && self.table_editor.is_none()
                && self.engine.erase_marks().is_empty();
            if async_settle {
                if self.raster_worker.is_none() {
                    self.raster_worker = super::raster_worker::RasterWorker::new();
                }
                if let Some(worker) = &mut self.raster_worker {
                    worker.request(
                        key,
                        self.engine.scene(),
                        viewport,
                        color.to_array(),
                        ui.ctx(),
                    );
                    if let Some(image) = worker.take(key) {
                        self.install_raster(ui, key, image);
                    } else {
                        self.navigation_overlay.preview_style = None;
                        self.navigation_overlay.paint(ui, view, color, &self.engine);
                        self.paint_draft(ui, view, color);
                        return;
                    }
                }
            }
            if self.key != Some(key) {
                self.cancel_background_render();
                let image = drawcraft_render::render_scene_view(
                    self.engine.scene(),
                    key.hidden_text
                        .map(drawcraft_render::Preview::HideText)
                        .or_else(|| {
                            key.hidden_cell.map(|(id, row, col)| {
                                drawcraft_render::Preview::HideCell { id, row, col }
                            })
                        })
                        .or_else(|| {
                            (!self.engine.erase_marks().is_empty()).then_some(
                                drawcraft_render::Preview::Erase(self.engine.erase_marks()),
                            )
                        }),
                    None,
                    viewport,
                    color.to_array(),
                )
                .map(|pixmap| {
                    egui::ColorImage::from_rgba_premultiplied(
                        [size[0] as usize, size[1] as usize],
                        pixmap.data(),
                    )
                });
                self.install_raster(ui, key, image);
            }
        } else {
            self.cancel_background_render();
        }
        self.navigation_overlay.leave();
        if let Some(texture) = &self.texture {
            ui.painter().with_clip_rect(screen).image(
                texture.id(),
                region.screen_rect(view),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                Color32::WHITE,
            );
        }
        // When native table editing or erasing uses a cached raster, selection chrome must
        // still remain screen-sized. The live text editor draws its own identical handles.
        if self.text_editor.is_none()
            && let Some(shape) = self
                .engine
                .scene()
                .shapes()
                .iter()
                .find(|s| Some(s.id) == self.engine.selected())
                .copied()
        {
            let painter = ui.painter().with_clip_rect(screen);
            if shape.kind.is_segment() {
                paint_segment_handles(
                    &painter,
                    view,
                    &self.engine.scene().segment_points(shape),
                    color,
                );
            } else {
                paint_handles(
                    &painter,
                    shape,
                    view,
                    color,
                    self.engine.scene().style(shape.id),
                );
            }
        }
        self.paint_draft(ui, view, color);
    }

    /// Share the exact existing live draft between raster and vector canvas paths.
    fn paint_draft(&self, ui: &egui::Ui, view: View, color: Color32) {
        let screen = view.screen;
        // Direct vector preview for every draft leaves the committed canvas texture untouched.
        if let Some((kind, bounds, angle)) = self.engine.preview() {
            let shape = drawcraft_scene::Shape {
                id: 0,
                kind,
                bounds,
                angle,
            };
            let painter = ui.painter().with_clip_rect(screen);
            if kind.is_segment() {
                let segment = drawcraft_scene::segment::Segment::from_shape(shape);
                paint_segment(&painter, view, kind, &[segment.start, segment.end], color);
            } else {
                paint_area(&painter, view, shape, color);
            }
        }
        // Paint the current stroke directly over the cached scene and beneath the floating panels.
        // Egui already presents this vector geometry with the frame, so no full-size texture upload.
        if let Some(points) = self.engine.pen_preview() {
            paint_live_pen(ui, view, points, color);
        }
    }
}

/// Paint the active freehand stroke with the same logical width as the committed ink.
fn paint_live_pen(ui: &egui::Ui, view: View, points: &[Point], color: Color32) {
    paint_pen(
        &ui.painter().with_clip_rect(view.screen),
        view,
        points.iter().copied(),
        color,
    );
}

/// Quantize the rotated resize axis to the nearest native double-arrow cursor.
fn resize_cursor(target: drawcraft_scene::transform::ResizeTarget, angle: f64) -> egui::CursorIcon {
    use drawcraft_scene::transform::{Corner, Edge, ResizeTarget};
    let axis = match target {
        ResizeTarget::Corner(Corner::TopLeft | Corner::BottomRight) => std::f64::consts::FRAC_PI_4,
        ResizeTarget::Corner(Corner::TopRight | Corner::BottomLeft) => -std::f64::consts::FRAC_PI_4,
        ResizeTarget::Edge(Edge::Left | Edge::Right) => 0.,
        ResizeTarget::Edge(Edge::Top | Edge::Bottom) => std::f64::consts::FRAC_PI_2,
    };
    match (((axis + angle) / std::f64::consts::FRAC_PI_4).round() as i32).rem_euclid(4) {
        0 => egui::CursorIcon::ResizeHorizontal,
        1 => egui::CursorIcon::ResizeNwSe,
        2 => egui::CursorIcon::ResizeVertical,
        _ => egui::CursorIcon::ResizeNeSw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawcraft_scene::transform::{Edge, ResizeTarget};
    /// An open right-hand panel and thick strokes must not hide or overlap click inserts.
    #[test]
    fn library_placement_respects_ink_and_reveals_oversized_copies() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.));
        let available = Rect::from_min_max(Pos2::new(12., 100.), Pos2::new(560., 700.));
        let mut fragment = drawcraft_scene::Scene::default();
        let shape = fragment
            .add_shape(
                ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(0., 0., 60., 60.),
            )
            .unwrap();
        assert!(fragment.set_style(
            shape.id,
            drawcraft_scene::ObjectStyle {
                width: 32.,
                ..Default::default()
            }
        ));
        let mut canvas = ShapeCanvas::default();
        for _ in 0..4 {
            canvas.insert_library(&fragment, screen, available).unwrap();
        }
        let scene = canvas.document_scene();
        let view = canvas.view(screen);
        let ink: Vec<_> = scene
            .shapes()
            .iter()
            .map(|s| library_visual_bounds(scene, s, view))
            .collect();
        for (i, r) in ink.iter().enumerate() {
            assert!(available.contains_rect(*r));
            assert!(
                ink[..i]
                    .iter()
                    .all(|p| !p.expand(5.).intersects(r.expand(5.)))
            );
        }
        let mut large = drawcraft_scene::Scene::default();
        large
            .add_shape(
                ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(0., 0., 1500., 1300.),
            )
            .unwrap();
        canvas.insert_library(&large, screen, available).unwrap();
        let first = *canvas.document_scene().shapes().last().unwrap();
        assert!(available.contains(canvas.view(screen).project(first.bounds.center())));
        canvas.insert_library(&large, screen, available).unwrap();
        let second = *canvas.document_scene().shapes().last().unwrap();
        assert!(available.contains(canvas.view(screen).project(second.bounds.center())));
        assert!(first.bounds.intersect(second.bounds).area() <= 0.);
    }

    /// Typing Space in the Library search must not start canvas panning.
    #[test]
    fn focused_text_field_owns_space_instead_of_canvas_pan() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut canvas = ShapeCanvas::default();
        let mut query = String::new();
        let id = egui::Id::unique("review-search-focus");
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.add(egui::TextEdit::singleline(&mut query).id(id))
                        .request_focus();
                    assert!(ui.ctx().egui_wants_keyboard_input());
                    canvas.interact_navigation(ui, screen, &[], false);
                },
            );
            out.textures_delta.clear();
        };
        frame(vec![]);
        let at = Pos2::new(300., 300.);
        frame(vec![
            egui::Event::Key {
                key: egui::Key::Space,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        frame(vec![egui::Event::PointerMoved(at + Vec2::new(80., 40.))]);
        assert_eq!(canvas.camera, Camera::default());
        assert!(canvas.pan_drag.is_none());
    }

    /// Reproducible headless CPU-frame benchmark; excludes display compositor/GPU latency.
    #[test]
    #[ignore = "explicit performance measurement"]
    fn measure_interaction_frames() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 800.));
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        for i in 0..30 {
            let start = Point::new(60. + f64::from(i % 6) * 170., 70. + f64::from(i / 6) * 130.);
            canvas.engine.begin_shape(ShapeKind::Rectangle, start);
            canvas
                .engine
                .update_shape(Point::new(start.x + 105., start.y + 75.));
            canvas.engine.finish_shape().unwrap();
        }
        canvas.engine.clear_selection();
        let frame = |canvas: &mut ShapeCanvas| {
            let start = std::time::Instant::now();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    ..Default::default()
                },
                |ui| canvas.paint(ui, screen, Color32::BLACK),
            );
            let pixels = output
                .textures_delta
                .set
                .values()
                .flat_map(|deltas| deltas.iter())
                .map(|delta| {
                    let [w, h] = delta.image.resolution();
                    w * h
                })
                .sum::<usize>();
            // The headless test counts uploads; no GPU device receives them.
            output.textures_delta.clear();
            let _ = ctx.tessellate(output.shapes, output.pixels_per_point);
            (start.elapsed().as_secs_f64() * 1000., pixels)
        };
        let _ = frame(&mut canvas);
        // Rotate through different objects to reproduce cold selection and canvas deselection.
        let mut selection = Vec::new();
        for i in 0..18 {
            let p = Point::new(
                110. + f64::from(i % 6) * 170.,
                100. + f64::from(i / 6) * 130.,
            );
            canvas.engine.begin_selection(p);
            canvas.engine.finish_selection_drag();
            selection.push(frame(&mut canvas));
            canvas.engine.clear_selection();
            selection.push(frame(&mut canvas));
        }
        // Capture first-preview cost separately from subsequent live mouse samples.
        let mut drawing = Vec::new();
        for i in 0..8 {
            canvas
                .engine
                .begin_shape(ShapeKind::Line, Point::new(10., 20.));
            canvas
                .engine
                .update_shape(Point::new(30. + f64::from(i), 60.));
            drawing.push(frame(&mut canvas));
            canvas.engine.cancel_shape();
            let _ = frame(&mut canvas);
        }
        // Pan far enough to cross cached raster boundaries on each sample.
        let mut pan = Vec::new();
        for _ in 0..12 {
            canvas.camera.pan(Vec2::new(400., 0.));
            pan.push(frame(&mut canvas));
        }
        for (name, samples) in [
            ("selection", selection),
            ("first draft", drawing),
            ("pan", pan),
        ] {
            let mean = samples.iter().map(|s| s.0).sum::<f64>() / samples.len() as f64;
            let max = samples.iter().map(|s| s.0).fold(0., f64::max);
            let pixels = samples.iter().map(|s| s.1).sum::<usize>();
            println!(
                "{name}: mean {mean:.2} ms, max {max:.2} ms, uploaded {pixels} pixels over {} frames",
                samples.len()
            );
        }
    }

    /// Profile actual large drawings through the desktop painter and selection engine.
    /// The supplied path keeps these optional measurements independent of personal files.
    #[test]
    #[ignore = "explicit performance measurement with DRAWCRAFT_BENCH_DOCUMENT"]
    fn measure_large_document_frames() {
        let path = std::env::var_os("DRAWCRAFT_BENCH_DOCUMENT").expect("drawing path");
        let started = std::time::Instant::now();
        let scene = drawcraft_storage::load(std::path::Path::new(&path)).unwrap();
        println!(
            "native decode + validation {:.2} ms",
            started.elapsed().as_secs_f64() * 1000.
        );
        let count = scene.shapes().len();
        let mut canvas = ShapeCanvas::default();
        let background = std::env::var_os("DRAWCRAFT_BENCH_ASYNC_SETTLE").is_some();
        if background {
            canvas.enable_background_render();
        }
        let copy = scene.clone();
        let started = std::time::Instant::now();
        canvas.open_document(copy).unwrap();
        println!(
            "install in canvas {:.2} ms",
            started.elapsed().as_secs_f64() * 1000.
        );
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 900.));
        let ctx = egui::Context::default();
        let frame = |canvas: &mut ShapeCanvas| {
            let start = std::time::Instant::now();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    canvas.paint(ui, screen, Color32::BLACK);
                    canvas.paint_selection_box(ui, screen, Color32::BLUE);
                },
            );
            let uploaded = output
                .textures_delta
                .set
                .values()
                .flatten()
                .map(|d| {
                    let [w, h] = d.image.resolution();
                    w * h
                })
                .sum::<usize>();
            output.textures_delta.clear();
            let _ = ctx.tessellate(output.shapes, output.pixels_per_point);
            (start.elapsed().as_secs_f64() * 1000., uploaded)
        };
        let report = |label: &str, samples: &[(f64, usize)]| {
            let mean = samples.iter().map(|s| s.0).sum::<f64>() / samples.len() as f64;
            let max = samples.iter().map(|s| s.0).fold(0., f64::max);
            println!(
                "{label}: mean {mean:.2} ms max {max:.2} ms upload {} pixels",
                samples.iter().map(|s| s.1).sum::<usize>()
            );
        };
        println!("Document objects: {count}");
        report("cold", &[frame(&mut canvas)]);
        report(
            "idle",
            &(0..5).map(|_| frame(&mut canvas)).collect::<Vec<_>>(),
        );
        canvas.live_zoom = true;
        canvas.zoom_until = 10_000.;
        report(
            "zoom",
            &(0..8)
                .map(|i| {
                    canvas
                        .camera
                        .zoom_at(screen, screen.center(), 0.8 + i as f32 * 0.05);
                    frame(&mut canvas)
                })
                .collect::<Vec<_>>(),
        );
        canvas.live_zoom = false;
        let settle_start = std::time::Instant::now();
        report("settle first frame", &[frame(&mut canvas)]);
        if background {
            let mut followups = Vec::new();
            while canvas
                .raster_worker
                .as_ref()
                .is_some_and(|w| w.is_pending())
            {
                assert!(
                    settle_start.elapsed().as_secs() < 20,
                    "settled raster did not arrive"
                );
                std::thread::sleep(std::time::Duration::from_millis(1));
                followups.push(frame(&mut canvas));
            }
            if !followups.is_empty() {
                report("settle waiting frames", &followups);
            }
        }
        println!(
            "settle total {:.2} ms",
            settle_start.elapsed().as_secs_f64() * 1000.
        );
        canvas.engine.select_all();
        report(
            "selected",
            &(0..5).map(|_| frame(&mut canvas)).collect::<Vec<_>>(),
        );
        let anchor = canvas.engine.multi_selection_box().unwrap().center();
        let start = std::time::Instant::now();
        canvas.engine.begin_selection(anchor);
        println!("press {:.2} ms", start.elapsed().as_secs_f64() * 1000.);
        let mut motions = Vec::new();
        let mut frames = Vec::new();
        for i in 1..=8 {
            let start = std::time::Instant::now();
            canvas.engine.update_selection_drag(
                anchor + drawcraft_scene::Point::new(i as f64 * 3., i as f64 * 2.).to_vec2(),
            );
            motions.push((start.elapsed().as_secs_f64() * 1000., 0));
            frames.push(frame(&mut canvas));
        }
        report("move engine", &motions);
        report("move frame", &frames);
        canvas.engine.finish_selection_drag();
        report("release", &[frame(&mut canvas)]);
        assert!(canvas.engine.undo());
        assert_eq!(canvas.engine.scene(), &scene);
        // Measure real library insertion and capture, including the first displayed frame.
        let mut blank = ShapeCanvas::default();
        let started = std::time::Instant::now();
        blank
            .insert_library_at(&scene, screen, screen.center())
            .unwrap();
        println!(
            "library insertion {:.2} ms",
            started.elapsed().as_secs_f64() * 1000.
        );
        report("insert first paint", &[frame(&mut blank)]);
        let started = std::time::Instant::now();
        let fragment = blank.engine.selected_fragment().unwrap();
        println!(
            "capture editable group {:.2} ms",
            started.elapsed().as_secs_f64() * 1000.
        );
        assert_eq!(fragment.shapes().len(), count);
        if let Some(path) = std::env::var_os("DRAWCRAFT_BENCH_LIBRARY") {
            let started = std::time::Instant::now();
            let items = drawcraft_storage::library::load(std::path::Path::new(&path)).unwrap();
            println!(
                "library catalog {} items {:.2} ms",
                items.len(),
                started.elapsed().as_secs_f64() * 1000.
            );
        }
        if let Some(path) = std::env::var_os("DRAWCRAFT_BENCH_SVG") {
            for _ in 0..3 {
                let started = std::time::Instant::now();
                let image = drawcraft_render::load_image(std::path::Path::new(&path)).unwrap();
                println!(
                    "SVG decode {}x{} {:.2} ms",
                    image.asset.width(),
                    image.asset.height(),
                    started.elapsed().as_secs_f64() * 1000.
                );
            }
        }
    }

    /// Compare eraser paint CPU time on identical whole-object sweeps.
    #[test]
    #[ignore = "explicit performance measurement"]
    fn measure_eraser_frames() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 800.));
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        for i in 0..30 {
            let start = Point::new(
                20. + f64::from(i % 10) * 100.,
                80. + f64::from(i / 10) * 150.,
            );
            canvas.engine.begin_shape(ShapeKind::Rectangle, start);
            canvas
                .engine
                .update_shape(Point::new(start.x + 65., start.y + 70.));
            canvas.engine.finish_shape().unwrap();
        }
        canvas.engine.clear_selection();
        let original = canvas.engine.scene().clone();
        let frame = |canvas: &mut ShapeCanvas| {
            let start = std::time::Instant::now();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    ..Default::default()
                },
                |ui| canvas.paint(ui, screen, Color32::BLACK),
            );
            let pixels = output
                .textures_delta
                .set
                .values()
                .flat_map(|deltas| deltas.iter())
                .map(|delta| {
                    let [w, h] = delta.image.resolution();
                    w * h
                })
                .sum::<usize>();
            output.textures_delta.clear();
            let _ = ctx.tessellate(output.shapes, output.pixels_per_point);
            (start.elapsed().as_secs_f64() * 1000., pixels)
        };
        let _ = frame(&mut canvas);
        canvas.engine.begin_erase(Point::new(40., 100.));
        let mut samples = vec![frame(&mut canvas)];
        for i in 1..10 {
            canvas
                .engine
                .erase_to(Point::new(40. + f64::from(i) * 100., 100.));
            samples.push(frame(&mut canvas));
        }
        assert_eq!(canvas.engine.erase_marks().len(), 10);
        assert_eq!(
            canvas.engine.scene(),
            &original,
            "preview must not remove objects"
        );
        let mean = samples.iter().map(|s| s.0).sum::<f64>() / samples.len() as f64;
        let pixels = samples.iter().map(|s| s.1).sum::<usize>();
        println!(
            "eraser paint: mean {mean:.2} ms, {pixels} uploaded pixels over {} frames",
            samples.len()
        );
        canvas.engine.finish_erase();
        assert_eq!(canvas.engine.scene().shapes().len(), 20);
        assert!(canvas.engine.undo());
        assert_eq!(canvas.engine.scene(), &original);
    }

    /// Exercise the native canvas pointer path: only the arrow tip moves as
    /// it crosses the fixed screen-point snap threshold, at every zoom.
    /// A rectangle containing an ellipse must show both selected members,
    /// rather than a single outline that looks like only the rectangle is selected.
    #[test]
    fn nested_multi_selection_paints_both_outlines() {
        let mut scene = drawcraft_scene::Scene::default();
        let outer = scene
            .add_shape(
                ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(100., 100., 300., 300.),
            )
            .unwrap();
        let inner = scene
            .add_shape(
                ShapeKind::Circle,
                drawcraft_scene::Rect::new(150., 150., 250., 250.),
            )
            .unwrap();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene).unwrap();
        canvas.engine.begin_selection(Point::new(80., 80.));
        canvas.engine.update_selection_drag(Point::new(320., 320.));
        canvas.engine.finish_selection_drag();
        assert_eq!(canvas.engine.multi_selected(), &[outer.id, inner.id]);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let ctx = egui::Context::default();
        let outlines = |canvas: &ShapeCanvas| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| canvas.paint_selection_box(ui, screen, Color32::BLUE),
            );
            // Only the vector overlay is inspected; there is no font texture upload.
            output.textures_delta.clear();
            let boxes: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Rect(r) if r.stroke.color == Color32::BLUE => Some(r.rect),
                    _ => None,
                })
                .collect();
            let dots = output.shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.stroke.color == Color32::BLUE)).count();
            assert_eq!(dots, 1, "one shared rotation dot for either selection");
            boxes
        };
        let separate = outlines(&canvas);
        assert_eq!(separate.len(), 2);
        assert!(
            separate
                .iter()
                .any(|r| r.contains_rect(separate[0]) && r.contains_rect(separate[1]))
        );
        // Grouping changes only metadata, not which objects are selected.
        assert!(canvas.engine.toggle_group());
        assert!(canvas.engine.selection_is_group());
        assert_eq!(canvas.engine.multi_selected(), &[outer.id, inner.id]);
        assert_eq!(
            outlines(&canvas).len(),
            1,
            "persistent group must not reveal member boxes"
        );
        assert!(canvas.engine.toggle_group());
        assert_eq!(
            outlines(&canvas),
            separate,
            "ungroup restores each visible outline"
        );
    }

    /// The collective rotation dot is visible, screen-sized and actually
    /// rotates the selected objects through the native pointer route.
    #[test]
    fn collective_rotation_handle_dispatches_pointer_rotation() {
        let mut scene = drawcraft_scene::Scene::default();
        let first = scene
            .add_shape(
                ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(100., 150., 160., 210.),
            )
            .unwrap();
        scene
            .add_shape(
                ShapeKind::Circle,
                drawcraft_scene::Rect::new(240., 150., 300., 210.),
            )
            .unwrap();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene.clone()).unwrap();
        canvas.engine.begin_selection(Point::new(80., 120.));
        canvas.engine.update_selection_drag(Point::new(320., 240.));
        canvas.engine.finish_selection_drag();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let ctx = egui::Context::default();
        let run = |canvas: &mut ShapeCanvas, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    canvas.interact_selection(ui, screen, &[], true);
                    canvas.paint_selection_box(ui, screen, Color32::BLUE);
                },
            );
            output.textures_delta.clear();
            output
        };
        let center = canvas.engine.multi_selection_box().unwrap().center();
        let handle = canvas.engine.collective_rotation_handle().unwrap();
        let pos = canvas.view(screen).project(handle);
        let output = run(&mut canvas, vec![egui::Event::PointerMoved(pos)]);
        assert!(output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.center.distance(pos) < 0.001 && (c.radius - 4.).abs() < 0.001)));
        assert_eq!(output.platform_output.cursor_icon, egui::CursorIcon::Grab);
        let target = canvas
            .view(screen)
            .project(drawcraft_scene::transform::rotate_point(
                handle,
                center,
                std::f64::consts::FRAC_PI_2,
            ));
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run(
            &mut canvas,
            vec![
                button(pos, true),
                egui::Event::PointerMoved(target),
                button(target, false),
            ],
        );
        let rotated = canvas.engine.scene().shapes()[0];
        assert!((rotated.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-6);
        assert!(
            rotated
                .bounds
                .center()
                .distance(drawcraft_scene::transform::rotate_point(
                    first.bounds.center(),
                    center,
                    std::f64::consts::FRAC_PI_2
                ))
                < 1e-6
        );
        assert!(canvas.engine.undo());
        assert_eq!(canvas.engine.scene(), &scene);
    }

    #[test]
    fn magnetic_arrow_preview_jumps_to_edge_and_releases() {
        use drawcraft_scene::{Shape, segment::Segment};
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        for zoom in [0.5, 1., 2.] {
            let ctx = egui::Context::default();
            let mut canvas = ShapeCanvas::default();
            canvas
                .engine
                .begin_shape(ShapeKind::Rectangle, Point::new(50., 50.));
            canvas.engine.update_shape(Point::new(150., 150.));
            let target = canvas.engine.finish_shape().unwrap();
            canvas.camera.zoom_at(screen, screen.min, zoom);
            let view = canvas.view(screen);
            let start = view.project(Point::new(300., 75.));
            let edge = view.project(Point::new(150., 75.));
            let near = edge + Vec2::new(6., 0.);
            let far = edge + Vec2::new(20., 0.);
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            let run = |canvas: &mut ShapeCanvas, events| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        focused: true,
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        canvas.interact(ui, screen, &[], Some(ShapeKind::Arrow));
                    },
                );
                // The pointer test only needs the engine geometry, not font textures.
                out.textures_delta.clear();
            };
            let preview_tip = |canvas: &ShapeCanvas| {
                let (kind, bounds, angle) = canvas.engine.preview().unwrap();
                canvas.view(screen).project(
                    Segment::from_shape(Shape {
                        kind,
                        bounds,
                        angle,
                        id: 0,
                    })
                    .end,
                )
            };
            // Start outside both snap radii, then move in, out, and back in.
            run(
                &mut canvas,
                vec![button(start, true), egui::Event::PointerMoved(far)],
            );
            assert!(preview_tip(&canvas).distance(far) < 0.01);
            run(&mut canvas, vec![egui::Event::PointerMoved(near)]);
            assert!(preview_tip(&canvas).distance(edge) < 0.01);
            run(&mut canvas, vec![egui::Event::PointerMoved(far)]);
            assert!(preview_tip(&canvas).distance(far) < 0.01);
            run(
                &mut canvas,
                vec![egui::Event::PointerMoved(near), button(near, false)],
            );
            // The magnetic preview and the saved endpoint must agree on release.
            let scene = canvas.engine.scene();
            let arrow = *scene.shapes().last().unwrap();
            assert_eq!(scene.attachments(arrow.id)[1].unwrap().target, target.id);
            assert!(
                canvas
                    .view(screen)
                    .project(Segment::from_shape(arrow).end)
                    .distance(edge)
                    < 0.01
            );
        }
    }

    /// Canvas shortcuts and both native and egui pinch events never scale the GUI.
    #[test]
    fn zoom_shortcuts_and_native_pinch_are_canvas_only() {
        let ctx = egui::Context::default();
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut canvas = ShapeCanvas::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mods = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: mods,
        };
        let run = |canvas: &mut ShapeCanvas, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    canvas.interact_navigation(ui, screen, &[], false);
                },
            );
            output.textures_delta.clear();
            assert_eq!(ctx.zoom_factor(), 1.);
        };
        run(&mut canvas, vec![key(egui::Key::Plus)]);
        assert_eq!(canvas.zoom_percent(), 110);
        run(&mut canvas, vec![key(egui::Key::Minus)]);
        assert_eq!(canvas.zoom_percent(), 100);
        // A burst during a modal must not zoom the canvas on dismissal.
        for _ in 0..5 {
            canvas.add_native_pinch(1.2, true);
        }
        run(&mut canvas, vec![]);
        assert_eq!(canvas.zoom_percent(), 100);
        // The next allowed gesture still applies normally.
        canvas.add_native_pinch(1.5, false);
        run(&mut canvas, vec![]);
        assert_eq!(canvas.zoom_percent(), 150);
        run(&mut canvas, vec![egui::Event::Zoom(2.)]);
        assert_eq!(canvas.zoom_percent(), 300);
        run(&mut canvas, vec![key(egui::Key::Num0)]);
        assert_eq!(canvas.zoom_percent(), 100);
    }

    /// Space hovering over an actual resize handle owns the hand-tool cursor.
    #[test]
    fn space_hover_keeps_hand_cursor() {
        use drawcraft_scene::transform::{Corner, corner_handle};
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut canvas = ShapeCanvas::default();
        canvas
            .engine
            .begin_shape(ShapeKind::Rectangle, Point::new(100., 100.));
        canvas.engine.update_shape(Point::new(200., 200.));
        let shape = canvas.engine.finish_shape().unwrap();
        let pos = canvas
            .view(screen)
            .project(corner_handle(shape.bounds, Corner::BottomRight));
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                focused: true,
                events: vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::Key {
                        key: egui::Key::Space,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                if !canvas.interact_navigation(ui, screen, &[], false) {
                    canvas.interact_selection(ui, screen, &[], true);
                }
            },
        );
        out.textures_delta.clear();
        assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::Grab);
    }

    /// Zoom at the limit is a no-op, never a fresh low-density preview.
    #[test]
    fn clamped_zoom_does_not_restart_preview() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut canvas = ShapeCanvas::default();
        canvas.camera.zoom = 5.;
        let previous = canvas.camera;
        canvas.zoom_step(screen, 10, 1.);
        assert_eq!(canvas.camera, previous);
        assert!(!canvas.live_zoom);
        canvas.zoom_step(screen, -10, 2.);
        assert_eq!(canvas.zoom_percent(), 490);
        assert!(canvas.live_zoom);
    }

    /// Real mouse navigation changes only camera state, then drawing and selection use world coordinates.
    #[test]
    fn pan_zoom_then_draw_and_move() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut canvas = ShapeCanvas::default();
        let pointer = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let run = |canvas: &mut ShapeCanvas, events: Vec<egui::Event>, mode: u8| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| match mode {
                    0 => {
                        canvas.interact_navigation(ui, screen, &[], true);
                    }
                    1 => {
                        canvas.interact(ui, screen, &[], Some(ShapeKind::Rectangle));
                    }
                    _ => canvas.interact_selection(ui, screen, &[], true),
                },
            );
            output.textures_delta.clear();
        };
        let press = Pos2::new(300., 300.);
        let release = Pos2::new(380., 340.);
        run(
            &mut canvas,
            vec![
                pointer(press, true),
                egui::Event::PointerMoved(release),
                pointer(release, false),
            ],
            0,
        );
        assert_eq!(canvas.camera.origin, Point::new(-80., -40.));
        assert!(canvas.engine.scene().shapes().is_empty());
        assert!(!canvas.engine.can_undo());
        canvas.camera.zoom_at(screen, screen.min, 2.);
        let view = canvas.view(screen);
        let world_a = Point::new(20., 35.);
        let world_b = Point::new(120., 85.);
        let start = view.project(world_a);
        let end = view.project(world_b);
        run(
            &mut canvas,
            vec![
                pointer(start, true),
                egui::Event::PointerMoved(end),
                pointer(end, false),
            ],
            1,
        );
        let original = canvas.engine.scene().shapes()[0];
        assert_eq!(
            original.bounds,
            drawcraft_scene::Rect::from_points(world_a, world_b)
        );
        let center = canvas.view(screen).project(original.bounds.center());
        let moved = center + egui::vec2(80., 40.);
        run(
            &mut canvas,
            vec![
                pointer(center, true),
                egui::Event::PointerMoved(moved),
                pointer(moved, false),
            ],
            2,
        );
        assert_eq!(
            canvas.engine.scene().shapes()[0].bounds,
            original.bounds + drawcraft_scene::Point::new(40., 20.).to_vec2()
        );
        // Camera gestures are never document history.
        canvas.engine.undo();
        assert_eq!(canvas.engine.scene().shapes(), &[original]);
        assert_eq!(canvas.zoom_percent(), 200);
    }

    /// Reproduce the reported mixed selection with the real desktop input entry points.
    /// Every press must keep the selection, whether it lands on ink, image, table or an empty gap.
    #[test]
    fn mixed_marquee_moves_from_any_point_in_selection_box() {
        use drawcraft_scene::{
            ImageAsset, Rect as WorldRect, Scene, segment::Segment, table::Table,
        };
        let mut scene = Scene::default();
        for (kind, x) in [
            (ShapeKind::Rectangle, 40.),
            (ShapeKind::Triangle, 140.),
            (ShapeKind::Circle, 300.),
        ] {
            scene
                .add_shape(kind, WorldRect::new(x, 80., x + 50., 130.))
                .unwrap();
        }
        scene
            .add_segment(
                ShapeKind::Line,
                Segment {
                    start: Point::new(225., 80.),
                    end: Point::new(270., 120.),
                },
            )
            .unwrap();
        scene
            .add_segment(
                ShapeKind::Arrow,
                Segment {
                    start: Point::new(370., 80.),
                    end: Point::new(420., 120.),
                },
            )
            .unwrap();
        scene
            .add_pen(vec![
                Point::new(440., 85.),
                Point::new(465., 105.),
                Point::new(480., 90.),
            ])
            .unwrap();
        scene
            .add_text("test text".into(), WorldRect::new(510., 80., 570., 120.))
            .unwrap();
        scene
            .add_image(
                ImageAsset::from_rgba(1, 1, vec![255, 128, 64, 255]).unwrap(),
                WorldRect::new(610., 80., 670., 130.),
            )
            .unwrap();
        let table = scene
            .add_table(
                Table::new(3, 3).unwrap(),
                WorldRect::new(40., 210., 260., 330.),
            )
            .unwrap();
        assert!(scene.set_cell(table.id, 0, 0, "retained".into()));
        let ids: Vec<_> = scene.shapes().iter().map(|shape| shape.id).collect();
        let original = scene.clone();
        let mut expected = scene.clone();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene).unwrap();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
        let ctx = egui::Context::default();
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let run = |canvas: &mut ShapeCanvas, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    // Follow the same input precedence as the main window.
                    if !canvas.interact_table(ui, screen, &[], true)
                        && !canvas.interact_text(ui, screen, &[], false, true)
                    {
                        canvas.interact_selection(ui, screen, &[], true);
                    }
                    canvas.paint_selection_box(ui, screen, Color32::BLUE);
                },
            );
            output.textures_delta.clear();
            output.shapes
        };
        let start = Pos2::new(700., 360.);
        let end = Pos2::new(15., 50.);
        run(&mut canvas, vec![button(start, true)]);
        let outlines = run(&mut canvas, vec![egui::Event::PointerMoved(end)]);
        let rect = Rect::from_two_pos(start, end);
        assert!(
            outlines
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Rect(r) if r.rect.contains_rect(rect)))
        );
        assert_eq!(canvas.engine.scene(), &original);
        run(&mut canvas, vec![button(end, false)]);
        assert_eq!(canvas.engine.multi_selected(), ids.as_slice());
        // Exercise actual selected ink, blank corners/gaps, text, image and a table cell.
        // Each sample is a separate normal press, movement, release (no double-click required).
        let mut total = Vec2::ZERO;
        for base in [
            (60., 100.),
            (143., 85.),
            (110., 175.),
            (245., 98.),
            (465., 105.),
            (540., 100.),
            (640., 100.),
            (65., 235.),
        ] {
            let from = Pos2::new(base.0, base.1) + total;
            let delta = Vec2::new(5., 4.);
            let to = from + delta;
            run(
                &mut canvas,
                vec![egui::Event::PointerMoved(from), button(from, true)],
            );
            assert_eq!(canvas.engine.multi_selected(), ids.as_slice());
            run(&mut canvas, vec![egui::Event::PointerMoved(to)]);
            // Movement must already have happened before release.
            for shape in expected.shapes().to_vec() {
                assert!(
                    expected
                        .set_shape_bounds(shape.id, shape.bounds + Point::new(5., 4.).to_vec2())
                );
            }
            assert_eq!(canvas.engine.scene(), &expected);
            run(&mut canvas, vec![button(to, false)]);
            assert_eq!(canvas.engine.scene(), &expected);
            assert_eq!(canvas.engine.multi_selected(), ids.as_slice());
            total += delta;
        }
        // A single click outside the box clears selection; each completed drag has one undo.
        let empty = Pos2::new(850., 550.);
        run(&mut canvas, vec![button(empty, true), button(empty, false)]);
        assert!(canvas.engine.multi_selected().is_empty());
        for _ in 0..8 {
            assert!(canvas.engine.undo());
        }
        assert_eq!(canvas.engine.scene(), &original);
        assert!(!canvas.engine.can_undo());
    }

    /// A small pan keeps a GPU texture; crossing the bounded cache rebuilds just once.
    #[test]
    fn pan_reuses_overscanned_canvas_texture() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut canvas = ShapeCanvas::default();
        canvas
            .engine
            .begin_shape(ShapeKind::Rectangle, Point::new(20., 20.));
        canvas.engine.update_shape(Point::new(100., 100.));
        canvas.engine.finish_shape().unwrap();
        // Mixed content still uses the existing overscanned raster outside live navigation.
        canvas.add_image(
            drawcraft_scene::ImageAsset::from_rgba(2, 2, vec![255; 16]).unwrap(),
            drawcraft_scene::Rect::new(130., 130., 180., 180.),
        );
        canvas.engine.clear_selection();
        let paint = |canvas: &mut ShapeCanvas| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| canvas.paint(ui, screen, Color32::BLACK),
            );
            let uploads = out.textures_delta.set.len();
            out.textures_delta.clear();
            uploads
        };
        assert!(paint(&mut canvas) > 0);
        let key = canvas.key;
        for _ in 0..40 {
            canvas.camera.pan(egui::vec2(1., 1.));
            assert_eq!(paint(&mut canvas), 0);
            assert!(canvas.key == key);
        }
        canvas.camera.pan(egui::vec2(500., 500.));
        assert!(paint(&mut canvas) > 0);
        assert!(canvas.key != key);
    }

    /// Continuous zoom draws vectors without raster uploads at every scale and
    /// retains the final-quality vector rendering after the gesture stops.
    #[test]
    fn zoom_reuses_texture_and_sharpens_after_idle() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut canvas = ShapeCanvas::default();
        canvas
            .engine
            .begin_shape(ShapeKind::Rectangle, Point::new(20., 20.));
        canvas.engine.update_shape(Point::new(100., 100.));
        canvas.engine.finish_shape().unwrap();
        canvas.engine.clear_selection();
        let paint = |canvas: &mut ShapeCanvas| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| canvas.paint(ui, screen, Color32::BLACK),
            );
            // Egui always initializes its font/white-pixel atlas (Managed(0)). Count document textures only.
            let uploads = out
                .textures_delta
                .set
                .iter()
                .filter(|(id, _)| **id != egui::TextureId::Managed(0))
                .count();
            out.textures_delta.clear();
            uploads
        };
        assert_eq!(paint(&mut canvas), 0);
        assert!(
            canvas.texture.is_none(),
            "vector-only drawings must never allocate a canvas texture"
        );
        let initial = canvas.key;
        canvas.begin_zoom_preview(0.);
        // A substantial zoom-in paints vector paths instead of scaling the canvas texture.
        for i in 1..=40 {
            canvas
                .camera
                .zoom_at(screen, screen.center(), 1. + i as f32 * 0.05);
            assert_eq!(paint(&mut canvas), 0);
            assert!(canvas.key == initial);
        }
        // Wider views show all newly visible vectors immediately without rasterization.
        let mut uploads = 0;
        for i in 1..=40 {
            canvas
                .camera
                .zoom_at(screen, screen.center(), 3. - i as f32 * 0.0625);
            uploads += paint(&mut canvas);
        }
        assert_eq!(uploads, 0, "zoom-out uploaded textures");
        assert!(canvas.key == initial);
        // No idle-frame full-canvas upload: vectors are already sharp.
        canvas.live_zoom = false;
        assert_eq!(paint(&mut canvas), 0);
        assert!(canvas.key == initial);
        // Adding geometry still uses vectors; no first-edit raster rebuild.
        canvas
            .engine
            .begin_shape(ShapeKind::Rectangle, Point::new(30., 20.));
        canvas.engine.update_shape(Point::new(90., 100.));
        canvas.engine.finish_shape().unwrap();
        canvas.engine.clear_selection();
        assert_eq!(paint(&mut canvas), 0);
        assert!(
            canvas.texture.is_none(),
            "vector-only drawings must never allocate a canvas texture"
        );
    }

    /// Verify the live zoom painter emits real line geometry rather than a scaled
    /// canvas image, including a mixed scene with an original image texture.
    #[test]
    fn live_zoom_paints_pen_and_lines_as_vectors_with_images() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut scene = drawcraft_scene::Scene::default();
        scene
            .add_pen(vec![Point::new(30., 30.), Point::new(60., 80.)])
            .unwrap();
        let image = drawcraft_scene::ImageAsset::from_rgba(1, 1, vec![255, 0, 0, 255]).unwrap();
        scene
            .add_image(image, drawcraft_scene::Rect::new(20., 20., 80., 100.))
            .unwrap();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene).unwrap();
        canvas
            .engine
            .begin_shape(ShapeKind::Line, Point::new(20., 20.));
        canvas.engine.update_shape(Point::new(80., 100.));
        canvas.engine.finish_shape().unwrap();
        canvas.begin_zoom_preview(0.);
        for zoom in [1., 1.5, 2.] {
            canvas.camera.zoom_at(screen, screen.min, zoom);
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| canvas.paint(ui, screen, Color32::BLACK),
            );
            // Both pen and line remain vector paths and carry the zoomed logical width.
            let paths = out.shapes.iter().filter(|s| {
                matches!(&s.shape,
                egui::Shape::Path(p) if (p.stroke.width - 2. * zoom).abs() < 0.001)
            });
            assert!(paths.count() >= 2);
            // Only the first frame uploads original image pixels.
            if zoom > 1. {
                assert!(out.textures_delta.set.is_empty());
            }
            out.textures_delta.clear();
        }
    }

    /// Document shortcuts reach the engine through the real canvas adapter.
    #[test]
    fn history_keyboard_shortcuts() {
        let mut canvas = ShapeCanvas::default();
        canvas
            .engine
            .begin_shape(ShapeKind::Rectangle, Point::new(20., 20.));
        canvas.engine.update_shape(Point::new(80., 80.));
        canvas.engine.finish_shape().unwrap();
        let ctx = egui::Context::default();
        for (key, shift, count) in [
            (egui::Key::Z, false, 0),
            (egui::Key::Z, true, 1),
            (egui::Key::Z, false, 0),
            (egui::Key::Y, false, 1),
        ] {
            let modifiers = egui::Modifiers {
                ctrl: true,
                command: true,
                shift,
                ..Default::default()
            };
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| canvas.history_shortcuts(ui));
            // This headless test does not upload font textures.
            output.textures_delta.clear();
            assert_eq!(canvas.engine.scene().shapes().len(), count);
        }
    }

    /// Exercise actual egui clipboard events, not C/X/V key events that winit never forwards.
    #[test]
    fn canvas_selection_clipboard_shortcuts_preserve_editable_groups_and_history() {
        let mut original = drawcraft_scene::Scene::default();
        let a = original
            .add_shape(
                ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(10., 10., 80., 60.),
            )
            .unwrap();
        let b = original
            .add_text(
                "Voltage $V=IR$".into(),
                drawcraft_scene::Rect::new(100., 10., 240., 40.),
            )
            .unwrap();
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(original.clone()).unwrap();
        let key = |key, shift| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                command: true,
                ctrl: true,
                shift,
                ..Default::default()
            },
        };
        let frame = |canvas: &mut ShapeCanvas, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    canvas.selection_shortcuts(ui).unwrap();
                },
            );
            out.textures_delta.clear();
            out.platform_output
                .commands
                .into_iter()
                .find_map(|command| {
                    if let egui::OutputCommand::CopyText(text) = command {
                        Some(text)
                    } else {
                        None
                    }
                })
        };
        frame(&mut canvas, vec![key(egui::Key::A, false)]);
        assert_eq!(canvas.engine.multi_selected(), &[a.id, b.id]);
        assert!(!canvas.engine.can_undo());
        frame(&mut canvas, vec![key(egui::Key::G, false)]);
        assert!(canvas.engine.selection_is_group());
        let grouped = canvas.engine.scene().clone();
        let copied = frame(&mut canvas, vec![egui::Event::Copy]).unwrap();
        assert_eq!(canvas.engine.scene(), &grouped);
        // Paste across a separate document as well as in the originating document.
        let mut separate = ShapeCanvas::default();
        frame(&mut separate, vec![egui::Event::Paste(copied.clone())]);
        assert_eq!(separate.engine.scene().shapes().len(), 2);
        assert!(separate.engine.selection_is_group());
        let cut = frame(&mut canvas, vec![egui::Event::Cut]).unwrap();
        assert!(canvas.engine.scene().shapes().is_empty());
        assert!(canvas.engine.undo());
        assert_eq!(canvas.engine.scene(), &grouped);
        assert!(canvas.engine.redo());
        assert!(canvas.engine.scene().shapes().is_empty());
        frame(&mut canvas, vec![egui::Event::Paste(cut)]);
        assert_eq!(canvas.engine.scene().shapes().len(), 2);
        assert!(canvas.engine.selection_is_group());
        let text_id = canvas.engine.multi_selected()[1];
        assert_eq!(canvas.engine.scene().text(text_id), Some("Voltage $V=IR$"));
        let before_duplicate = canvas.engine.scene().clone();
        frame(&mut canvas, vec![key(egui::Key::D, false)]);
        assert_eq!(canvas.engine.scene().shapes().len(), 4);
        assert!(canvas.engine.selection_is_group());
        assert!(canvas.engine.undo());
        assert_eq!(canvas.engine.scene(), &before_duplicate);
        frame(&mut canvas, vec![key(egui::Key::A, false)]);
        frame(&mut canvas, vec![key(egui::Key::G, true)]);
        assert!(!canvas.engine.selection_is_group());
        assert!(
            decode_clipboard("ordinary clipboard text")
                .unwrap()
                .is_none()
        );
        assert!(decode_clipboard("DrawCraft-CBOR-1:zz").is_err());
        assert!(decode_clipboard("DrawCraft-CBOR-1:00").is_err());
    }

    #[test]
    fn compact_clipboard_reads_real_legacy_hex_and_rejects_corruption() {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let legacy =
            include_bytes!("../../../crates/drawcraft_storage/tests/fixtures/legacy-v1.drawcraft");
        let hex = legacy
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let old = format!("{LEGACY_CLIPBOARD_PREFIX}{hex}");
        let scene = decode_clipboard(&old).unwrap().unwrap();
        assert_eq!(scene, drawcraft_storage::decode(legacy).unwrap());
        let new = encode_clipboard(&scene).unwrap();
        assert!(new.starts_with(CLIPBOARD_PREFIX));
        assert_eq!(decode_clipboard(&new).unwrap().unwrap(), scene);
        let payload = new.strip_prefix(CLIPBOARD_PREFIX).unwrap();
        let mut bytes = STANDARD.decode(payload).unwrap();
        assert!(payload.len() < bytes.len() * 2);
        *bytes.last_mut().unwrap() ^= 1;
        assert!(
            decode_clipboard(&format!("{CLIPBOARD_PREFIX}{}", STANDARD.encode(bytes))).is_err()
        );
        assert!(decode_clipboard("DrawCraft-CBOR-2:!").is_err());
    }

    /// Both deletion keys use the same group-aware history command as the context menu.
    #[test]
    fn delete_and_backspace_remove_selection_and_undo() {
        let mut scene = drawcraft_scene::Scene::default();
        let a = scene
            .add_shape(
                ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(10., 10., 80., 60.),
            )
            .unwrap();
        let b = scene
            .add_shape(
                ShapeKind::Circle,
                drawcraft_scene::Rect::new(100., 10., 180., 60.),
            )
            .unwrap();
        assert!(scene.group_shapes(&[a.id, b.id]));
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene.clone()).unwrap();
        for key in [egui::Key::Delete, egui::Key::Backspace] {
            canvas.engine.select_all();
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ui| {
                    canvas.selection_shortcuts(ui).unwrap();
                },
            );
            out.textures_delta.clear();
            assert!(canvas.engine.scene().shapes().is_empty());
            assert!(canvas.engine.undo());
            assert_eq!(canvas.engine.scene(), &scene);
            assert!(canvas.engine.redo());
            assert!(canvas.engine.scene().shapes().is_empty());
            assert!(canvas.engine.undo());
        }
    }

    /// A native text editor must receive clipboard events unmodified, not cut canvas objects.
    #[test]
    fn editing_text_owns_canvas_clipboard_shortcuts() {
        let mut canvas = ShapeCanvas {
            text_editor: Some(TextEditor::new(Point::new(10., 10.))),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Cut, egui::Event::Paste("normal text".into())],
                ..Default::default()
            },
            |ui| {
                assert!(!canvas.selection_shortcuts(ui).unwrap());
                assert!(ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Cut))));
                assert!(ui.input(|i| {
                    i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Paste(t) if t == "normal text"))
                }));
            },
        );
        out.textures_delta.clear();
    }

    /// Open a real native file and render it through the desktop canvas. The optional
    /// user-supplied path remains read-only; normal CI generates a disposable fixture
    /// rather than silently reporting success without any assertions.
    #[test]
    fn native_open_smoke_test() {
        let scene = if let Ok(path) = std::env::var("DRAWCRAFT_TEST_OPEN") {
            drawcraft_storage::load(std::path::Path::new(&path)).unwrap()
        } else {
            let mut original = drawcraft_scene::Scene::default();
            original
                .add_text(
                    "Voltage $V=IR$".into(),
                    drawcraft_scene::Rect::new(20., 20., 200., 60.),
                )
                .unwrap();
            let folder =
                std::env::temp_dir().join(format!("drawcraft-canvas-smoke-{}", std::process::id()));
            std::fs::create_dir(&folder).unwrap();
            let path = folder.join("fixture.drawcraft");
            drawcraft_storage::save(&path, &original).unwrap();
            let loaded = drawcraft_storage::load(&path);
            std::fs::remove_file(&path).unwrap();
            std::fs::remove_dir(&folder).unwrap();
            let loaded = loaded.unwrap();
            assert_eq!(loaded, original);
            loaded
        };
        let count = scene.shapes().len();
        assert!(count > 0);
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene.clone()).unwrap();
        assert_eq!(canvas.engine.scene(), &scene);
        assert!(!canvas.engine.can_undo());
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1600., 900.))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| canvas.paint(ui, ui.max_rect(), Color32::BLACK));
        assert!(canvas.texture.is_some());
        output.textures_delta.clear();
        println!("Opened {count} objects and rendered the loaded scene.");
    }

    /// A horizontal local resize becomes vertical when the rectangle turns 90 degrees.
    #[test]
    fn resize_cursor_rotates_with_object() {
        assert_eq!(
            resize_cursor(ResizeTarget::Edge(Edge::Right), 0.),
            egui::CursorIcon::ResizeHorizontal
        );
        assert_eq!(
            resize_cursor(ResizeTarget::Edge(Edge::Right), std::f64::consts::FRAC_PI_2),
            egui::CursorIcon::ResizeVertical
        );
    }

    /// Consecutive pen drags remain active; a plain click switches back without extra ink.
    #[test]
    fn pen_click_returns_to_select_without_adding_ink() {
        let mut canvas = ShapeCanvas::default();
        for x in [20., 40.] {
            canvas
                .engine
                .begin_shape(ShapeKind::Pen, Point::new(x, 20.));
            canvas.engine.update_shape(Point::new(x + 10., 40.));
            assert!(!canvas.finish_pointer_gesture(ShapeKind::Pen));
        }
        assert_eq!(canvas.engine.scene().shapes().len(), 2);
        canvas
            .engine
            .begin_shape(ShapeKind::Pen, Point::new(100., 100.));
        canvas.engine.update_shape(Point::new(100.5, 100.5));
        assert!(canvas.finish_pointer_gesture(ShapeKind::Pen));
        assert!(canvas.engine.pen_preview().is_none());
        assert_eq!(canvas.engine.scene().shapes().len(), 2);
        // A release from a press on a toolbar or no active draft must not exit Pen.
        assert!(!canvas.finish_pointer_gesture(ShapeKind::Pen));
    }

    /// Drive the actual native Pen preview and its vector mesh instead of
    /// comparing only CPU-raster snapshots. Cancel and focus loss leave no ink.
    #[test]
    fn native_pen_preview_preserves_samples_and_cancels() {
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let points = [
            Pos2::new(100., 100.),
            Pos2::new(140., 130.),
            Pos2::new(160., 180.),
        ];
        let click = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let frame = |canvas: &mut ShapeCanvas, focused, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused,
                    events,
                    ..Default::default()
                },
                |ui| {
                    canvas.interact(ui, screen, &[], Some(ShapeKind::Pen));
                    canvas.paint(ui, screen, Color32::BLACK);
                },
            );
            let matches = out.shapes.iter().any(
                |shape| matches!(&shape.shape, egui::Shape::Path(path) if path.points == points),
            );
            let meshes = ctx.tessellate(out.shapes, out.pixels_per_point);
            let finite = meshes.iter().all(|primitive| match &primitive.primitive {
                egui::epaint::Primitive::Mesh(mesh) => mesh
                    .vertices
                    .iter()
                    .all(|v| v.pos.x.is_finite() && v.pos.y.is_finite()),
                _ => true,
            });
            out.textures_delta.clear();
            assert!(finite);
            matches
        };
        let start = || {
            vec![
                egui::Event::PointerMoved(points[0]),
                click(points[0], true),
                egui::Event::PointerMoved(points[1]),
                egui::Event::PointerMoved(points[2]),
            ]
        };
        assert!(frame(&mut canvas, true, start()));
        assert!(canvas.engine.scene().shapes().is_empty());
        assert!(!frame(
            &mut canvas,
            true,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE
            }]
        ));
        assert!(canvas.engine.pen_preview().is_none());
        frame(&mut canvas, true, vec![click(points[2], false)]);
        assert!(frame(&mut canvas, true, start()));
        assert!(!frame(&mut canvas, false, vec![]));
        assert!(canvas.engine.scene().shapes().is_empty());
        frame(&mut canvas, true, vec![click(points[2], false)]);
        assert!(frame(&mut canvas, true, start()));
        assert!(frame(&mut canvas, true, vec![click(points[2], false)]));
        let shape = canvas.engine.scene().shapes()[0];
        assert_eq!(
            canvas.engine.scene().pen_points(shape).collect::<Vec<_>>(),
            points.map(|p| Point::new(f64::from(p.x), f64::from(p.y)))
        );
        assert!(canvas.engine.undo());
        assert!(canvas.engine.scene().shapes().is_empty());
    }

    /// An editor suppresses vector navigation, so its stationary background
    /// must render sharply even if the previous zoom gesture has not settled.
    #[test]
    fn editor_background_does_not_keep_low_density_zoom_preview() {
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let text = canvas
            .engine
            .add_text(
                "Note".into(),
                drawcraft_scene::Rect::new(100., 100., 180., 130.),
            )
            .unwrap();
        canvas.zoom_step(screen, 50, 0.);
        canvas.text_editor = Some(TextEditor::existing(text, "Note", false));
        let frame = |canvas: &mut ShapeCanvas, time| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| canvas.paint(ui, screen, Color32::BLACK),
            );
            out.textures_delta.clear();
            canvas.raster_region.unwrap().density
        };
        assert_eq!(frame(&mut canvas, 0.05), 1.5);
        assert_eq!(frame(&mut canvas, 0.3), 1.5);
        // Painting can occur while navigation input is blocked; settling must
        // not depend on the navigation handler being invoked.
        assert!(!canvas.live_zoom);
    }

    /// Exercise placement and independent cell input through actual native pointer and text events.
    #[test]
    fn table_place_and_type_in_two_cells() {
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut placing = true;
        let click = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut time = 0.;
        let mut frame = |mut events: Vec<egui::Event>| {
            time += 0.05;
            let modifiers = events
                .iter()
                .find_map(|e| match e {
                    egui::Event::Key { modifiers, .. } => Some(*modifiers),
                    _ => None,
                })
                .unwrap_or_default();
            events.insert(0, egui::Event::ModifiersChanged(modifiers));
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    if !canvas.interact_table(ui, screen, &[], !placing) {
                        if placing {
                            if canvas.interact(ui, screen, &[], Some(ShapeKind::Table)) {
                                placing = false;
                            }
                        } else {
                            canvas.interact_selection(ui, screen, &[], true);
                        }
                    }
                    canvas.paint(ui, screen, Color32::BLACK);
                    canvas.prepare_table_editor(ui, screen, &[], &[]);
                    canvas.paint_table_editor(ui, screen, Color32::BLACK);
                },
            );
            output.textures_delta.clear();
            canvas.table_editor.is_some()
        };
        let start = Pos2::new(100., 100.);
        frame(vec![egui::Event::PointerMoved(start), click(start, true)]);
        frame(vec![click(start, false)]);
        let first = Pos2::new(130., 120.);
        let second = Pos2::new(210., 120.);
        let enter = egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        for (point, text) in [(first, "Alpha"), (second, "Beta")] {
            // Separate the placement and previous editing session from this double click.
            for _ in 0..10 {
                frame(vec![]);
            }
            frame(vec![egui::Event::PointerMoved(point), click(point, true)]);
            frame(vec![click(point, false)]);
            frame(vec![click(point, true)]);
            assert!(
                frame(vec![click(point, false)]),
                "double-click opens the cell editor for {text}"
            );
            frame(vec![egui::Event::Text(text.into())]);
            if text == "Alpha" {
                let newline = egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                };
                assert!(frame(vec![newline]), "plain Enter stays in the cell editor");
                frame(vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]);
                frame(vec![egui::Event::Text("Next".into())]);
            }
            assert!(!frame(vec![enter.clone()]));
            frame(vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        let shape = canvas.engine.scene().shapes()[0];
        let table = canvas.engine.scene().table(shape.id).unwrap();
        assert_eq!(table.cell(0, 0), Some("Alpha\nNext"));
        assert_eq!(table.cell(0, 1), Some("Beta"));
        assert_eq!(table.cell(0, 2), Some(""));
        assert_eq!(shape.bounds.width(), 240.);
        // Use the real engine with renderer metrics to verify the same selected column divider drag.
        let id = shape.id;
        canvas.engine.edit_table_cell(
            id,
            0,
            0,
            "Very long text that should grow its column".into(),
            drawcraft_render::measure_text,
        );
        let grown = canvas.engine.scene().shapes()[0];
        assert!(grown.bounds.width() > shape.bounds.width());
        let cell = canvas
            .engine
            .scene()
            .table(id)
            .unwrap()
            .cell_bounds(grown.bounds, 0, 0)
            .unwrap();
        let divider = Point::new(cell.x1, cell.center().y);
        canvas.engine.begin_selection(divider);
        canvas.engine.update_selection_with_table(
            Point::new(divider.x - cell.width() + 50., divider.y),
            drawcraft_render::measure_text,
        );
        canvas.engine.finish_selection_drag();
        let narrowed = canvas.engine.scene().shapes()[0];
        assert!(narrowed.bounds.width() < grown.bounds.width());
        assert!(narrowed.bounds.height() > grown.bounds.height());
        canvas
            .engine
            .edit_table_cell(id, 0, 0, "Short".into(), drawcraft_render::measure_text);
        assert!(canvas.engine.scene().shapes()[0].bounds.height() < narrowed.bounds.height());
    }

    /// A real mouse can grab either divider several points away from the visible line.
    #[test]
    fn table_divider_mouse_grab_is_forgiving() {
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        let shape = canvas
            .engine
            .add_table(3, 3, drawcraft_scene::Rect::new(100., 100., 340., 205.))
            .unwrap();
        canvas.engine.clear_selection();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let click = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut frame = |events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    if !canvas.interact_table(ui, screen, &[], true) {
                        canvas.interact_selection(ui, screen, &[], true);
                    }
                    canvas.paint(ui, screen, Color32::BLACK);
                    canvas.paint_table_guide(ui, screen, Color32::BLACK);
                },
            );
            output.textures_delta.clear();
            (
                canvas.engine.scene().shapes()[0].bounds,
                canvas.table_guide.is_some(),
            )
        };
        let start = Pos2::new(189., 117.); // Nine points to the right of x=180.
        let end = Pos2::new(219., 117.);
        assert!(frame(vec![egui::Event::PointerMoved(start)]).1);
        frame(vec![click(start, true)]);
        frame(vec![egui::Event::PointerMoved(end)]);
        let (b, _) = frame(vec![click(end, false)]);
        assert_eq!(b.x0, shape.bounds.x0);
        assert_eq!(b.width(), 270.);
        let start = Pos2::new(130., 144.); // Nine points below y=135.
        let end = Pos2::new(130., 164.);
        assert!(frame(vec![egui::Event::PointerMoved(start)]).1);
        frame(vec![click(start, true)]);
        frame(vec![egui::Event::PointerMoved(end)]);
        let (b, _) = frame(vec![click(end, false)]);
        assert_eq!(b.y0, shape.bounds.y0);
        assert_eq!(b.height(), 125.);
    }

    /// The four outer grid lines resize just their adjacent tracks, not the entire grid.
    #[test]
    fn table_outer_borders_keep_other_grid_lines_fixed() {
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        let shape = canvas
            .engine
            .add_table(3, 3, drawcraft_scene::Rect::new(100., 100., 340., 205.))
            .unwrap();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let click = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut frame = |events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    if !canvas.interact_table(ui, screen, &[], true) {
                        canvas.interact_selection(ui, screen, &[], true);
                    }
                    canvas.paint(ui, screen, Color32::BLACK);
                    canvas.paint_table_guide(ui, screen, Color32::BLACK);
                },
            );
            output.textures_delta.clear();
            let b = canvas.engine.scene().shapes()[0].bounds;
            let t = canvas.engine.scene().table(shape.id).unwrap();
            (b, t.cell_bounds(b, 1, 1).unwrap())
        };
        let (_, middle) = frame(vec![]);
        // Drag each outer border sequentially; the central cell should never move or resize.
        for (start, end) in [
            (Pos2::new(100., 117.), Pos2::new(120., 117.)),
            (Pos2::new(340., 117.), Pos2::new(360., 117.)),
            (Pos2::new(150., 100.), Pos2::new(150., 80.)),
            (Pos2::new(150., 205.), Pos2::new(150., 225.)),
        ] {
            frame(vec![egui::Event::PointerMoved(start), click(start, true)]);
            frame(vec![egui::Event::PointerMoved(end)]);
            let (_, current) = frame(vec![click(end, false)]);
            assert_eq!(current, middle);
        }
        let (b, _) = frame(vec![]);
        assert_eq!(b, drawcraft_scene::Rect::new(120., 80., 360., 225.));
    }

    /// Actual canvas mouse events erase objects on a drag, not on hover or a toolbar press.
    #[test]
    fn eraser_tool_click_and_sweep_via_pointer_events() {
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        for x in [120., 160., 200., 400.] {
            canvas
                .engine
                .begin_shape(ShapeKind::Rectangle, Point::new(x, 100.));
            canvas.engine.update_shape(Point::new(x + 20., 140.));
            canvas.engine.finish_shape();
        }
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let occupied = [
            Rect::from_min_max(Pos2::new(0., 0.), Pos2::new(100., 60.)),
            Rect::from_min_max(Pos2::new(395., 90.), Pos2::new(425., 150.)),
        ];
        let click = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut frame = |events: Vec<egui::Event>, enabled| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    canvas.interact_eraser(ui, screen, &occupied, enabled);
                    canvas.paint(ui, screen, Color32::BLACK);
                },
            );
            output.textures_delta.clear();
            (
                canvas.engine.scene().shapes().len(),
                canvas.engine.erase_marks().len(),
            )
        };
        let top = Pos2::new(40., 20.);
        let a = Pos2::new(130., 120.);
        assert_eq!(frame(vec![egui::Event::PointerMoved(a)], true), (4, 0));
        // A press that began on a floating panel cannot erase on a later drag over the canvas.
        frame(vec![egui::Event::PointerMoved(top), click(top, true)], true);
        assert_eq!(
            frame(vec![egui::Event::PointerMoved(a), click(a, false)], true),
            (4, 0)
        );
        assert_eq!(frame(vec![click(a, true)], true), (4, 1));
        assert_eq!(frame(vec![click(a, false)], true), (3, 0));
        let start = Pos2::new(150., 120.);
        let end = Pos2::new(230., 120.);
        frame(
            vec![egui::Event::PointerMoved(start), click(start, true)],
            true,
        );
        assert_eq!(frame(vec![egui::Event::PointerMoved(end)], true), (3, 2));
        assert_eq!(frame(vec![click(end, false)], true), (1, 0));
        assert_eq!(
            frame(vec![egui::Event::PointerMoved(Pos2::new(410., 120.))], true),
            (1, 0)
        );
        // A single fast motion across a floating panel must not erase the hidden object.
        let start = Pos2::new(380., 120.);
        let end = Pos2::new(440., 120.);
        frame(
            vec![egui::Event::PointerMoved(start), click(start, true)],
            true,
        );
        assert_eq!(frame(vec![egui::Event::PointerMoved(end)], true), (1, 0));
        assert_eq!(frame(vec![click(end, false)], true), (1, 0));
        // Switching away from the eraser cannot leave a live gesture.
        assert_eq!(
            frame(vec![click(Pos2::new(410., 120.), true)], false),
            (1, 0)
        );
    }

    /// Escape, focus loss and tool change cancel a mixed eraser sweep without
    /// deleting any scene content. Release still erases atomically and can be undone.
    #[test]
    fn mixed_eraser_cancel_and_focus_loss_preserve_scene() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut canvas = ShapeCanvas::default();
        canvas
            .engine
            .add_text(
                "notes".into(),
                drawcraft_scene::Rect::new(100., 100., 150., 140.),
            )
            .unwrap();
        canvas
            .engine
            .add_image(
                drawcraft_scene::ImageAsset::from_rgba(1, 1, vec![255; 4]).unwrap(),
                drawcraft_scene::Rect::new(180., 100., 220., 140.),
            )
            .unwrap();
        canvas
            .engine
            .begin_shape(ShapeKind::Pen, Point::new(250., 120.));
        canvas.engine.update_shape(Point::new(290., 120.));
        canvas.engine.finish_shape().unwrap();
        let original = canvas.engine.scene().clone();
        let start = Pos2::new(125., 120.);
        let end = Pos2::new(270., 120.);
        let click = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut frame = |events, focused, enabled| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    focused,
                    ..Default::default()
                },
                |ui| {
                    canvas.interact_eraser(ui, screen, &[], enabled);
                    canvas.paint(ui, screen, Color32::BLACK);
                },
            );
            out.textures_delta.clear();
            (
                canvas.engine.scene().clone(),
                canvas.engine.erase_marks().len(),
            )
        };
        let press = || {
            vec![
                egui::Event::PointerMoved(start),
                click(start, true),
                egui::Event::PointerMoved(end),
            ]
        };
        let escape = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        assert_eq!(frame(press(), true, true), (original.clone(), 3));
        assert_eq!(frame(vec![escape], true, true), (original.clone(), 0));
        frame(vec![click(end, false)], true, true);
        assert_eq!(frame(press(), true, true), (original.clone(), 3));
        assert_eq!(frame(vec![], false, true), (original.clone(), 0));
        frame(vec![click(end, false)], true, true);
        assert_eq!(frame(press(), true, true), (original.clone(), 3));
        assert_eq!(frame(vec![], true, false), (original.clone(), 0));
        frame(vec![click(end, false)], true, true);
        assert_eq!(frame(press(), true, true), (original.clone(), 3));
        let (deleted, marks) = frame(vec![click(end, false)], true, true);
        assert!(deleted.shapes().is_empty());
        assert_eq!(marks, 0);
        assert!(canvas.engine.undo());
        assert_eq!(*canvas.engine.scene(), original);
    }

    /// Exercise real egui pointer and text events through the desktop canvas and editor.
    #[test]
    fn text_click_type_and_commit_via_ui_events() {
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        let mut text_enabled = true;
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut frame = |events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    // Reproduce the same order as the actual desktop canvas: input, drawing, text overlay.
                    if canvas.interact_text(ui, screen, &[], text_enabled, !text_enabled) {
                        text_enabled = false;
                    } else {
                        // Match the real app: Select can regain the saved object's handles.
                        canvas.interact_selection(ui, screen, &[], !text_enabled);
                    }
                    canvas.paint(ui, screen, Color32::BLACK);
                    canvas.prepare_text_editor(ui, screen, &[]);
                    canvas.paint_text_editor(ui, screen, Color32::BLACK);
                },
            );
            // A headless test has no GPU surface; explicitly discard texture updates.
            // Confirm a real stroke rectangle is emitted while the text editor is visible.
            let outlines = output.shapes.iter().filter(|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.stroke.width == 1. && rect.stroke.color == Color32::BLACK)).count();
            let rotation = output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Circle(dot) if dot.stroke.width == 1. && dot.stroke.color == Color32::BLACK));
            let outline = outlines >= 5 && rotation;
            output.textures_delta.clear();
            (
                canvas.text_editor.is_some(),
                ctx.memory(|m| m.focused()),
                outline,
            )
        };
        let point = Pos2::new(100., 100.);
        let click = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        assert!(!frame(vec![egui::Event::PointerMoved(point), click(point, true)]).0);
        let (open, _, outlined) = frame(vec![click(point, false)]);
        assert!(
            open && outlined,
            "selection box, four corners and rotation handle should appear immediately when editing starts"
        );
        // A typing event immediately after creation must be captured even if the opening click cleared focus.
        let (open, focus, outlined) = frame(vec![egui::Event::Text("Hello DrawCraft".into())]);
        assert!(open && focus.is_some() && outlined);
        let outside = Pos2::new(400., 400.);
        frame(vec![
            egui::Event::PointerMoved(outside),
            click(outside, true),
        ]);
        frame(vec![click(outside, false)]);
        assert_eq!(
            canvas.engine.scene().shapes().len(),
            1,
            "clicking and typing should commit one text object"
        );
        let shape = canvas.engine.scene().shapes()[0];
        assert_eq!(
            canvas.engine.scene().text(shape.id),
            Some("Hello DrawCraft")
        );
        // Clicking outside finishes the text and deselects. Selecting it again shows its normal box.
        assert_eq!(canvas.engine.selected(), None);
        canvas.engine.begin_selection(shape.bounds.center());
        canvas.engine.finish_selection_drag();
        assert_eq!(canvas.engine.selected(), Some(shape.id));
        let image = drawcraft_render::render_shapes(
            canvas.engine.scene(),
            None,
            canvas.engine.selected(),
            800,
            600,
            1.,
            [32, 33, 36, 255],
        )
        .unwrap();
        let border_x = (shape.bounds.x0 - drawcraft_scene::transform::SELECTION_PADDING) as u32;
        let border_y = shape.bounds.center().y as u32;
        assert!(image.pixel(border_x, border_y).unwrap().alpha() > 0);
    }

    /// Completing an asynchronous image import during a text edit must commit
    /// the draft separately and keep the imported image selected.
    #[test]
    fn image_import_finishes_text_before_selecting_image() {
        let mut canvas = ShapeCanvas::default();
        let note = canvas
            .engine
            .add_text(
                "Original".into(),
                drawcraft_scene::Rect::new(100., 100., 250., 130.),
            )
            .unwrap();
        canvas.text_editor = Some(super::TextEditor::existing(note, "Edited", false));
        let asset = drawcraft_scene::ImageAsset::from_rgba(1, 1, vec![255; 4]).unwrap();
        canvas.add_image(asset, drawcraft_scene::Rect::new(300., 300., 340., 340.));
        assert!(canvas.text_editor.is_none());
        assert_eq!(canvas.engine.scene().text(note.id), Some("Edited"));
        let selected = canvas.engine.selected().unwrap();
        assert!(canvas.engine.scene().image(selected).is_some());
        assert!(canvas.engine.undo());
        assert!(canvas.engine.scene().image(selected).is_none());
        assert_eq!(canvas.engine.scene().text(note.id), Some("Edited"));
        assert!(canvas.engine.undo());
        assert_eq!(canvas.engine.scene().text(note.id), Some("Original"));
        assert!(canvas.engine.redo() && canvas.engine.redo());
        assert!(canvas.engine.scene().image(selected).is_some());
    }

    /// Completing a delayed image import must also finish an active table
    /// transaction so undoing the image cannot discard a cell edit.
    #[test]
    fn image_import_finishes_table_transaction() {
        let mut canvas = ShapeCanvas::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let shape = canvas
            .engine
            .add_table(2, 2, drawcraft_scene::Rect::new(100., 100., 260., 190.))
            .unwrap();
        let cell = canvas
            .engine
            .scene()
            .table(shape.id)
            .unwrap()
            .cell_bounds(shape.bounds, 0, 0)
            .unwrap();
        canvas.table_editor =
            TableEditor::new(&canvas.engine, shape, cell.center(), canvas.view(screen));
        assert!(canvas.table_editor.is_some());
        canvas.engine.begin_table_edit();
        assert!(canvas.engine.edit_table_cell(
            shape.id,
            0,
            0,
            "Cell".into(),
            drawcraft_render::measure_text
        ));
        let asset = drawcraft_scene::ImageAsset::from_rgba(1, 1, vec![255; 4]).unwrap();
        canvas.add_image(asset, drawcraft_scene::Rect::new(300., 300., 340., 340.));
        assert!(canvas.table_editor.is_none());
        let selected = canvas.engine.selected().unwrap();
        assert!(canvas.engine.scene().image(selected).is_some());
        assert!(canvas.engine.undo());
        assert!(canvas.engine.scene().image(selected).is_none());
        assert_eq!(
            canvas.engine.scene().table(shape.id).unwrap().cell(0, 0),
            Some("Cell")
        );
        assert!(canvas.engine.undo());
        assert_eq!(
            canvas.engine.scene().table(shape.id).unwrap().cell(0, 0),
            Some("")
        );
    }

    /// A one-shot drawing may finish before the last pointer events of a
    /// frame. The following Select gesture must move the new object, not vanish.
    #[test]
    fn one_shot_drawing_dispatches_remaining_selection_events() {
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let button = |x, y, pressed| egui::Event::PointerButton {
            pos: Pos2::new(x, y),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut result = false;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                focused: true,
                events: vec![
                    button(100., 100., true),
                    egui::Event::PointerMoved(Pos2::new(200., 200.)),
                    button(200., 200., false),
                    button(150., 150., true),
                    egui::Event::PointerMoved(Pos2::new(190., 170.)),
                    button(190., 170., false),
                ],
                ..Default::default()
            },
            |ui| result = canvas.interact(ui, screen, &[], Some(ShapeKind::Rectangle)),
        );
        out.textures_delta.clear();
        assert!(result);
        assert_eq!(canvas.engine.scene().shapes().len(), 1);
        let shape = canvas.engine.scene().shapes()[0];
        assert_eq!(
            shape.bounds,
            drawcraft_scene::Rect::new(140., 120., 240., 220.)
        );
        assert!(canvas.engine.undo());
        assert_eq!(
            canvas.engine.scene().shapes()[0].bounds,
            drawcraft_scene::Rect::new(100., 100., 200., 200.)
        );
        assert!(canvas.engine.undo());
        assert!(canvas.engine.scene().shapes().is_empty());
    }

    /// Idle Escape dismisses selection even while a presentation/navigation
    /// tool is active, but Escape first cancels a live laser trail.
    /// Presentation ink is not a document gesture. Focus loss, a tool switch
    /// and Escape release its trail without changing scene/history/revision.
    #[test]
    fn laser_lifecycle_never_writes_the_scene() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut scene = drawcraft_scene::Scene::default();
        scene
            .add_shape(
                ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(100., 100., 200., 200.),
            )
            .unwrap();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene.clone()).unwrap();
        let revision = canvas.engine.revision();
        let a = Pos2::new(300., 300.);
        let mut time = 0.;
        let mut frame = |canvas: &mut ShapeCanvas, enabled, focused, events| {
            time += 0.01;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    focused,
                    events,
                    ..Default::default()
                },
                |ui| {
                    canvas.interact_laser(ui, screen, &[], enabled);
                    canvas.paint_laser(ui, screen);
                },
            );
            out.textures_delta.clear();
            assert_eq!(canvas.engine.scene(), &scene);
            assert_eq!(canvas.engine.revision(), revision);
            assert!(!canvas.engine.can_undo() && !canvas.engine.can_redo());
        };
        let button = |pressed| egui::Event::PointerButton {
            pos: a,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for (enabled, focused, cancel) in [
            (true, false, false),
            (false, true, false),
            (true, true, true),
        ] {
            frame(
                &mut canvas,
                true,
                true,
                vec![
                    button(false),
                    egui::Event::PointerMoved(a),
                    button(true),
                    egui::Event::PointerMoved(Pos2::new(340., 310.)),
                ],
            );
            assert!(canvas.laser.has_trail());
            let events = if cancel {
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]
            } else {
                vec![]
            };
            frame(&mut canvas, enabled, focused, events);
            assert!(!canvas.laser.has_trail());
        }
    }

    #[test]
    fn idle_escape_clears_selection_in_hand_and_laser() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let escape = || egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut results = Vec::new();
        for hand in [true, false] {
            let ctx = egui::Context::default();
            let mut canvas = ShapeCanvas::default();
            canvas
                .engine
                .begin_shape(ShapeKind::Rectangle, Point::new(100., 100.));
            canvas.engine.update_shape(Point::new(200., 200.));
            let shape = canvas.engine.finish_shape().unwrap();
            let frame = |canvas: &mut ShapeCanvas, events| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        focused: true,
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        if hand {
                            canvas.interact_navigation(ui, screen, &[], true);
                        } else {
                            canvas.interact_laser(ui, screen, &[], true);
                        }
                    },
                );
                out.textures_delta.clear();
            };
            frame(&mut canvas, vec![]);
            assert_eq!(canvas.engine.selected(), Some(shape.id));
            if !hand {
                let p = Pos2::new(300., 300.);
                let button = |pressed| egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                frame(
                    &mut canvas,
                    vec![egui::Event::PointerMoved(p), button(true)],
                );
                frame(&mut canvas, vec![escape()]);
                assert_eq!(
                    canvas.engine.selected(),
                    Some(shape.id),
                    "first Escape cancels active laser"
                );
                frame(&mut canvas, vec![button(false)]);
            }
            frame(&mut canvas, vec![escape()]);
            results.push(canvas.engine.selected());
        }
        assert_eq!(results, vec![None, None]);
    }

    /// A resize owned by the canvas keeps its cursor while crossing an
    /// occupied panel; after release the panel must own hover again.
    #[test]
    fn active_resize_keeps_cursor_across_panel() {
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let panel = Rect::from_min_size(Pos2::new(300., 100.), egui::vec2(100., 120.));
        canvas
            .engine
            .begin_shape(ShapeKind::Rectangle, Point::new(100., 100.));
        canvas.engine.update_shape(Point::new(200., 200.));
        let shape = canvas.engine.finish_shape().unwrap();
        let handle = Pos2::new(
            drawcraft_scene::transform::selection_bounds(shape.bounds).x1 as f32,
            150.,
        );
        let target = Pos2::new(350., 150.);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let frame = |canvas: &mut ShapeCanvas, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| canvas.interact_selection(ui, screen, &[panel], true),
            );
            out.textures_delta.clear();
            out.platform_output.cursor_icon
        };
        assert_eq!(
            frame(
                &mut canvas,
                vec![egui::Event::PointerMoved(handle), button(handle, true)]
            ),
            egui::CursorIcon::ResizeHorizontal
        );
        assert_eq!(
            frame(&mut canvas, vec![egui::Event::PointerMoved(target)]),
            egui::CursorIcon::ResizeHorizontal
        );
        assert_eq!(
            frame(&mut canvas, vec![button(target, false)]),
            egui::CursorIcon::Default
        );
        assert!(canvas.engine.scene().shapes()[0].bounds.width() > 100.);
    }

    /// All ordinary shape previews keep the same background texture during a drag.
    #[test]
    fn area_drafts_reuse_canvas_texture() {
        for kind in [
            ShapeKind::Rectangle,
            ShapeKind::Triangle,
            ShapeKind::Circle,
            ShapeKind::Table,
        ] {
            let ctx = egui::Context::default();
            let mut canvas = ShapeCanvas::default();
            let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
            canvas.add_image(
                drawcraft_scene::ImageAsset::from_rgba(2, 2, vec![255; 16]).unwrap(),
                drawcraft_scene::Rect::new(20., 20., 300., 250.),
            );
            canvas.engine.begin_shape(kind, Point::new(100., 100.));
            let draw = |canvas: &mut ShapeCanvas| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ui| canvas.paint(ui, screen, Color32::BLACK),
                );
                let uploads = output.textures_delta.set.len();
                output.textures_delta.clear();
                uploads
            };
            assert!(draw(&mut canvas) > 0);
            for offset in 1..=100 {
                canvas
                    .engine
                    .update_shape(Point::new(100. + f64::from(offset), 160.));
                assert_eq!(
                    draw(&mut canvas),
                    0,
                    "{kind:?} live draft must not upload canvas"
                );
            }
            assert!(canvas.engine.finish_shape().is_some());
        }
    }

    /// Drawing a line over an existing image must leave the stationary canvas texture untouched.
    #[test]
    fn live_segment_drawing_reuses_canvas_texture() {
        let ctx = egui::Context::default();
        let mut canvas = ShapeCanvas::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        canvas.add_image(
            drawcraft_scene::ImageAsset::from_rgba(2, 2, vec![255; 16]).unwrap(),
            drawcraft_scene::Rect::new(20., 20., 300., 250.),
        );
        // Warm the ordinary committed mixed-scene texture before the draft starts.
        canvas.engine.clear_selection();
        let draw = |canvas: &mut ShapeCanvas| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| canvas.paint(ui, screen, Color32::BLACK),
            );
            let uploads = output.textures_delta.set.len();
            output.textures_delta.clear();
            uploads
        };
        assert!(draw(&mut canvas) > 0);
        canvas
            .engine
            .begin_shape(ShapeKind::Arrow, Point::new(100., 100.));
        assert_eq!(
            draw(&mut canvas),
            0,
            "starting a draft changes no committed ink"
        );
        for offset in 1..=100 {
            canvas
                .engine
                .update_shape(Point::new(100. + f64::from(offset), 160.));
            assert_eq!(
                draw(&mut canvas),
                0,
                "draft path must not upload a new canvas texture"
            );
        }
        // Cancel and an invalid tap are also pure overlay changes.
        canvas.engine.cancel_shape();
        assert_eq!(draw(&mut canvas), 0, "cancel changes no committed ink");
        canvas
            .engine
            .begin_shape(ShapeKind::Line, Point::new(100., 100.));
        assert_eq!(draw(&mut canvas), 0);
        assert!(canvas.engine.finish_shape().is_none());
        assert_eq!(
            draw(&mut canvas),
            0,
            "a rejected tap changes no committed ink"
        );
        // A completed arrow must still invalidate the committed texture.
        canvas
            .engine
            .begin_shape(ShapeKind::Arrow, Point::new(100., 100.));
        canvas.engine.update_shape(Point::new(500., 350.));
        assert!(canvas.engine.finish_shape().is_some());
        canvas.engine.clear_selection();
        assert!(draw(&mut canvas) > 0, "committed ink must render");
    }

    /// Right-click actions share the selection menu and never start a marquee.
    #[test]
    fn selection_context_menu_groups_ungroups_and_keeps_library_action() {
        use drawcraft_scene::{Rect as WorldRect, Scene};
        let mut scene = Scene::default();
        let a = scene
            .add_shape(ShapeKind::Rectangle, WorldRect::new(140., 160., 185., 205.))
            .unwrap();
        let b = scene
            .add_shape(ShapeKind::Circle, WorldRect::new(230., 160., 275., 205.))
            .unwrap();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene).unwrap();
        let mut library = super::super::library_panel::LibraryPanel::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
        let ctx = egui::Context::default();
        let button = |pos, button, pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let primary = egui::PointerButton::Primary;
        let secondary = egui::PointerButton::Secondary;
        let run = |canvas: &mut ShapeCanvas,
                   library: &mut super::super::library_panel::LibraryPanel,
                   events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    library.interact_context(ui, screen, &[], true, canvas);
                    let occupied = [library.context_bounds().unwrap_or(Rect::NOTHING)];
                    canvas.interact_selection(ui, screen, &occupied, true);
                    library.paint_selection_context(
                        ui,
                        screen,
                        super::super::Palette::new(false),
                        canvas,
                    );
                },
            );
            output.textures_delta.clear();
        };
        let click = |canvas: &mut ShapeCanvas,
                     library: &mut super::super::library_panel::LibraryPanel,
                     p,
                     kind| {
            run(
                canvas,
                library,
                vec![egui::Event::PointerMoved(p), button(p, kind, true)],
            );
            run(canvas, library, vec![button(p, kind, false)]);
        };
        // A single object has only Add to Library and Delete.
        let single = canvas.view(screen).project(Point::new(160., 180.));
        click(&mut canvas, &mut library, single, primary);
        click(&mut canvas, &mut library, single, secondary);
        let single_menu = library.context_bounds().unwrap();
        assert_eq!(single_menu.size(), Vec2::new(190., 171.));
        // The first two stacking actions cross exactly one object and retain
        // the active selection so both actions can be performed consecutively.
        let bring = single_menu.min + Vec2::new(95., 65.);
        run(
            &mut canvas,
            &mut library,
            vec![egui::Event::PointerMoved(bring)],
        );
        click(&mut canvas, &mut library, bring, primary);
        assert_eq!(canvas.document_scene().shapes(), &[b, a]);
        click(&mut canvas, &mut library, single, secondary);
        let back = library.context_bounds().unwrap().min + Vec2::new(95., 106.);
        run(
            &mut canvas,
            &mut library,
            vec![egui::Event::PointerMoved(back)],
        );
        click(&mut canvas, &mut library, back, primary);
        assert_eq!(canvas.document_scene().shapes(), &[a, b]);
        assert!(canvas.engine.undo());
        assert_eq!(canvas.document_scene().shapes(), &[b, a]);
        assert!(canvas.engine.redo());
        assert_eq!(canvas.document_scene().shapes(), &[a, b]);
        click(&mut canvas, &mut library, single, primary);
        click(&mut canvas, &mut library, single, secondary);
        let single_menu = library.context_bounds().unwrap();
        let single_delete = single_menu.min + Vec2::new(95., 147.);
        run(
            &mut canvas,
            &mut library,
            vec![egui::Event::PointerMoved(single_delete)],
        );
        click(&mut canvas, &mut library, single_delete, primary);
        assert_eq!(canvas.document_scene().shapes(), &[b]);
        assert!(canvas.engine.undo());
        assert_eq!(canvas.document_scene().shapes(), &[a, b]);
        let start = canvas.view(screen).project(Point::new(120., 140.));
        let end = canvas.view(screen).project(Point::new(295., 225.));
        run(
            &mut canvas,
            &mut library,
            vec![
                egui::Event::PointerMoved(start),
                button(start, primary, true),
            ],
        );
        run(
            &mut canvas,
            &mut library,
            vec![egui::Event::PointerMoved(end)],
        );
        run(&mut canvas, &mut library, vec![button(end, primary, false)]);
        assert_eq!(canvas.engine.multi_selected(), &[a.id, b.id]);
        assert!(
            library.context_bounds().is_none(),
            "selection alone must not show an action menu"
        );
        let selected = canvas.view(screen).project(Point::new(160., 180.));
        for grouped in [true, false] {
            click(&mut canvas, &mut library, selected, secondary);
            let rect = library
                .context_bounds()
                .expect("right-click selection menu");
            assert_eq!(rect.size(), Vec2::new(190., 212.));
            let group_row = rect.min + Vec2::new(95., 65.);
            // Moving into a newly opened native Area lets its layout settle
            // before the actual pointer press, like a physical mouse.
            run(
                &mut canvas,
                &mut library,
                vec![egui::Event::PointerMoved(group_row)],
            );
            click(&mut canvas, &mut library, group_row, primary);
            assert_eq!(canvas.engine.selection_is_group(), grouped);
            assert_eq!(canvas.engine.multi_selected(), &[a.id, b.id]);
            assert!(library.context_bounds().is_none());
        }
        // Delete an entire selection as one history transaction, retaining
        // the exact prior scene when Undo restores it.
        assert!(canvas.toggle_group());
        let before = canvas.document_scene().clone();
        click(&mut canvas, &mut library, selected, secondary);
        let delete_row = library.context_bounds().unwrap().min + Vec2::new(95., 188.);
        run(
            &mut canvas,
            &mut library,
            vec![egui::Event::PointerMoved(delete_row)],
        );
        click(&mut canvas, &mut library, delete_row, primary);
        assert!(canvas.document_scene().shapes().is_empty());
        assert!(canvas.engine.undo());
        assert_eq!(canvas.document_scene(), &before);
        assert!(canvas.engine.redo());
        assert!(canvas.document_scene().shapes().is_empty());
        assert!(canvas.engine.undo());
        run(
            &mut canvas,
            &mut library,
            vec![
                egui::Event::PointerMoved(start),
                button(start, primary, true),
            ],
        );
        run(
            &mut canvas,
            &mut library,
            vec![egui::Event::PointerMoved(end)],
        );
        run(&mut canvas, &mut library, vec![button(end, primary, false)]);
        assert_eq!(canvas.engine.multi_selected(), &[a.id, b.id]);
        // The original action still captures the selected fragment and opens naming.
        click(&mut canvas, &mut library, selected, secondary);
        let r = library.context_bounds().unwrap();
        click(
            &mut canvas,
            &mut library,
            r.min + Vec2::new(95., 24.),
            primary,
        );
        assert!(library.naming());
        assert_eq!(canvas.engine.multi_selected(), &[a.id, b.id]);
    }
}

#[cfg(test)]
mod stability_history_tests {
    use super::*;

    /// Reproduce the dirty editor with redo available, including an actual outside
    /// pointer press on the disabled panel; the draft and previous redo must survive.
    #[test]
    fn disabled_history_does_not_commit_text_or_lose_redo() {
        let mut scene = drawcraft_scene::Scene::default();
        let text = scene
            .add_text(
                "original".into(),
                drawcraft_scene::Rect::new(60., 60., 200., 100.),
            )
            .unwrap();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene).unwrap();
        canvas
            .engine
            .begin_shape(ShapeKind::Rectangle, Point::new(300., 300.));
        canvas.engine.update_shape(Point::new(350., 350.));
        let rect = canvas.engine.finish_shape().unwrap();
        assert!(canvas.engine.undo());
        assert!(canvas.can_history(true));
        canvas.text_editor = Some(super::TextEditor::existing(text, "edited", false));
        assert!(!canvas.can_history(true));
        assert!(!canvas.can_history(false));
        // A direct history action cannot bypass the disabled toolbar state.
        canvas.history_action(true);
        canvas.history_action(false);
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let history = Rect::from_min_size(Pos2::new(230., 510.), Vec2::new(129., 60.));
        let pos = history.center();
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    canvas.prepare_text_editor(ui, screen, &[history]);
                    canvas.paint_text_editor(ui, screen, Color32::BLACK);
                },
            );
            output.textures_delta.clear();
        };
        frame(vec![]);
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        assert!(canvas.text_editor.is_some());
        assert_eq!(canvas.engine.scene().text(text.id), Some("original"));
        assert!(canvas.engine.can_redo());
        // Explicitly discarding the draft restores the normal document-history scope.
        canvas.text_editor = None;
        canvas.history_action(true);
        assert!(
            canvas
                .engine
                .scene()
                .shapes()
                .iter()
                .any(|s| s.id == rect.id)
        );
    }
}

#[cfg(test)]
mod stability_metadata_paint_tests {
    use super::*;

    /// Exercise the disabled history panel with a live table cell, not just
    /// a separate text object. A canceled cell edit must preserve prior redo.
    #[test]
    fn disabled_history_preserves_active_table_edit_and_redo() {
        let mut canvas = ShapeCanvas::default();
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let history = Rect::from_min_size(Pos2::new(230., 510.), egui::vec2(129., 60.));
        let table = canvas
            .engine
            .add_table(2, 2, drawcraft_scene::Rect::new(100., 100., 260., 190.))
            .unwrap();
        canvas
            .engine
            .begin_shape(ShapeKind::Rectangle, Point::new(300., 300.));
        canvas.engine.update_shape(Point::new(350., 350.));
        let rect = canvas.engine.finish_shape().unwrap();
        assert!(canvas.engine.undo());
        let cell = canvas
            .engine
            .scene()
            .table(table.id)
            .unwrap()
            .cell_bounds(table.bounds, 0, 0)
            .unwrap();
        canvas.table_editor =
            TableEditor::new(&canvas.engine, table, cell.center(), canvas.view(screen));
        canvas.engine.begin_table_edit();
        let frame = |canvas: &mut ShapeCanvas, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    canvas.prepare_table_editor(ui, screen, &[history], &[]);
                    canvas.paint_table_editor(ui, screen, Color32::BLACK);
                },
            );
            out.textures_delta.clear();
        };
        frame(&mut canvas, vec![]);
        frame(&mut canvas, vec![egui::Event::Text("cell draft".into())]);
        assert_eq!(
            canvas.engine.scene().table(table.id).unwrap().cell(0, 0),
            Some("cell draft")
        );
        assert!(canvas.engine.can_redo());
        assert!(!canvas.can_history(true) && !canvas.can_history(false));
        canvas.history_action(true);
        canvas.history_action(false);
        let pos = history.center();
        for pressed in [true, false] {
            frame(
                &mut canvas,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(canvas.table_editor.is_some() && canvas.engine.can_redo());
        assert_eq!(
            canvas.engine.scene().table(table.id).unwrap().cell(0, 0),
            Some("cell draft")
        );
        frame(
            &mut canvas,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(canvas.table_editor.is_none());
        assert_eq!(
            canvas.engine.scene().table(table.id).unwrap().cell(0, 0),
            Some("")
        );
        assert!(canvas.engine.can_redo());
        canvas.history_action(true);
        assert!(
            canvas
                .engine
                .scene()
                .shapes()
                .iter()
                .any(|s| s.id == rect.id)
        );
    }

    /// Mixed drawings use the raster cache. Selection and group metadata change
    /// only overlay lines, not the saved ink, and must not upload canvas pixels.
    #[test]
    fn mixed_marquee_group_and_deselect_keep_committed_texture() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 800.));
        let mut scene = drawcraft_scene::Scene::default();
        scene
            .add_shape(
                ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(100., 100., 250., 200.),
            )
            .unwrap();
        scene
            .add_text(
                "Math $V=IR$".into(),
                drawcraft_scene::Rect::new(300., 100., 500., 150.),
            )
            .unwrap();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene).unwrap();
        let frame = |canvas: &mut ShapeCanvas| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| canvas.paint(ui, screen, Color32::BLACK),
            );
            let uploads = out
                .textures_delta
                .set
                .values()
                .flat_map(|d| d.iter())
                .map(|d| {
                    let [w, h] = d.image.resolution();
                    w * h
                })
                .sum::<usize>();
            out.textures_delta.clear();
            uploads
        };
        assert!(frame(&mut canvas) > 0);
        canvas.engine.begin_selection(Point::new(60., 60.));
        canvas.engine.update_selection_drag(Point::new(550., 250.));
        canvas.engine.finish_selection_drag();
        assert_eq!(canvas.engine.multi_selected().len(), 2);
        let selection = frame(&mut canvas);
        assert!(canvas.toggle_group());
        let group = frame(&mut canvas);
        assert!(canvas.toggle_group());
        let ungroup = frame(&mut canvas);
        canvas.engine.clear_selection();
        let deselect = frame(&mut canvas);
        assert_eq!([selection, group, ungroup, deselect], [0; 4]);
    }
}

#[cfg(test)]
mod stability_collective_paint_tests {
    use super::*;
    use drawcraft_scene::{ImageAsset, Rect as WorldRect, Scene, table::Table};

    /// Marking mixed content during an eraser sweep should not rebuild and
    /// upload the entire viewport for every newly faded object.
    #[test]
    fn mixed_eraser_marks_only_refresh_local_content() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 800.));
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, WorldRect::new(100., 100., 170., 170.))
            .unwrap();
        scene
            .add_text("Note $V=IR$".into(), WorldRect::new(250., 100., 420., 150.))
            .unwrap();
        let table = scene
            .add_table(
                Table::new(2, 2).unwrap(),
                WorldRect::new(500., 100., 700., 180.),
            )
            .unwrap();
        scene.set_cell(table.id, 0, 0, "text".into());
        scene
            .add_image(
                ImageAsset::from_rgba(16, 16, vec![255; 1024]).unwrap(),
                WorldRect::new(800., 100., 900., 170.),
            )
            .unwrap();
        let original = scene.clone();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene).unwrap();
        let frame = |canvas: &mut ShapeCanvas| {
            let start = std::time::Instant::now();
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| canvas.paint(ui, screen, Color32::BLACK),
            );
            let pixels = out
                .textures_delta
                .set
                .values()
                .flat_map(|values| values.iter())
                .map(|delta| {
                    let [w, h] = delta.image.resolution();
                    w * h
                })
                .sum::<usize>();
            out.textures_delta.clear();
            let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
            (start.elapsed().as_secs_f64() * 1000., pixels)
        };
        let _ = frame(&mut canvas);
        canvas.engine.begin_erase(Point::new(130., 130.));
        let warm = frame(&mut canvas);
        let mut samples = Vec::new();
        for point in [
            Point::new(300., 125.),
            Point::new(550., 120.),
            Point::new(850., 125.),
        ] {
            canvas.engine.pause_erase();
            canvas.engine.erase_to(point);
            samples.push(frame(&mut canvas));
        }
        assert_eq!(canvas.engine.erase_marks().len(), 4);
        assert_eq!(canvas.engine.scene(), &original);
        println!("mixed eraser warmup {warm:?}, subsequent marks {samples:?}");
        assert!(
            samples.iter().all(|(_, pixels)| *pixels < 1280 * 800),
            "marked object must not upload a viewport-sized raster"
        );
        canvas.engine.finish_erase();
        assert!(canvas.engine.scene().shapes().is_empty());
        assert!(canvas.engine.undo());
        assert_eq!(canvas.engine.scene(), &original);
    }

    /// A rigid collective move cannot change individual text/table/image content dimensions.
    /// The existing per-object textures should upload once when the live painter starts,
    /// not on each move sample. Record CPU time separately from display FPS.
    #[test]
    fn mixed_collective_motion_reuses_content() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 800.));
        let mut scene = Scene::default();
        for i in 0..15 {
            let x = 60. + f64::from(i % 5) * 170.;
            let y = 70. + f64::from(i / 5) * 130.;
            scene
                .add_shape(
                    ShapeKind::Rectangle,
                    WorldRect::new(x, y, x + 105., y + 75.),
                )
                .unwrap();
        }
        scene
            .add_text(
                "Ohm's law $V=IR$ and $\\frac{a}{b}$".into(),
                WorldRect::new(60., 460., 360., 510.),
            )
            .unwrap();
        let table = scene
            .add_table(
                Table::new(3, 3).unwrap(),
                WorldRect::new(450., 460., 650., 580.),
            )
            .unwrap();
        scene.set_cell(table.id, 0, 0, "note $x^2$".into());
        scene
            .add_image(
                ImageAsset::from_rgba(16, 16, vec![255; 1024]).unwrap(),
                WorldRect::new(750., 460., 850., 560.),
            )
            .unwrap();
        let original = scene.clone();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene).unwrap();
        let frame = |canvas: &mut ShapeCanvas| {
            let start = std::time::Instant::now();
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    ..Default::default()
                },
                |ui| canvas.paint(ui, screen, Color32::BLACK),
            );
            let px = out
                .textures_delta
                .set
                .values()
                .flat_map(|d| d.iter())
                .map(|d| {
                    let [w, h] = d.image.resolution();
                    w * h
                })
                .sum::<usize>();
            out.textures_delta.clear();
            let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
            (start.elapsed().as_secs_f64() * 1000., px)
        };
        let _ = frame(&mut canvas);
        canvas.engine.begin_selection(Point::new(10., 20.));
        canvas.engine.update_selection_drag(Point::new(1000., 700.));
        canvas.engine.finish_selection_drag();
        assert_eq!(canvas.engine.multi_selected().len(), 18);
        let _ = frame(&mut canvas);
        canvas.engine.begin_selection(Point::new(80., 100.));
        let warmup = frame(&mut canvas);
        let mut samples = vec![];
        for i in 1..=5 {
            canvas
                .engine
                .update_selection_drag(Point::new(80. + f64::from(i) * 2., 100.));
            samples.push(frame(&mut canvas));
        }
        canvas.engine.finish_selection_drag();
        let final_frame = frame(&mut canvas);
        assert_ne!(canvas.engine.scene(), &original);
        assert!(canvas.engine.undo());
        assert_eq!(canvas.engine.scene(), &original);
        println!(
            "collective warmup {warmup:?}, five move samples {samples:?}, release {final_frame:?}"
        );
        assert_eq!(samples.iter().map(|s| s.1).sum::<usize>(), 0);
    }
}

#[cfg(test)]
mod stability_pointer_threshold_tests {
    use super::*;

    /// The desktop's accidental pointer jitter is measured in logical screen
    /// points, regardless of zoom. CLI geometry is not constrained by UI slop.
    #[test]
    fn area_click_jitter_does_not_create_specks() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        for zoom in [0.5, 1., 2.] {
            let ctx = egui::Context::default();
            let mut canvas = ShapeCanvas::default();
            canvas.camera.zoom_at(screen, screen.min, zoom);
            let start = Pos2::new(100., 100.);
            let press = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            for kind in [ShapeKind::Rectangle, ShapeKind::Triangle, ShapeKind::Circle] {
                let mut frame = |events| {
                    let mut out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(screen),
                            focused: true,
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            canvas.interact(ui, screen, &[], Some(kind));
                        },
                    );
                    out.textures_delta.clear();
                };
                frame(vec![
                    press(start, true),
                    egui::Event::PointerMoved(start + Vec2::new(0.5, 0.5)),
                ]);
                frame(vec![press(start + Vec2::new(0.5, 0.5), false)]);
            }
            assert!(canvas.engine.scene().shapes().is_empty(), "zoom {zoom}");
            assert!(!canvas.engine.can_undo());
        }
    }
}

#[cfg(test)]
mod stability_covered_divider_tests {
    use super::*;

    /// An occupied floating panel can cover a divider. Clicking that panel
    /// while editing a cell must not initiate a hidden resize gesture.
    #[test]
    fn covered_divider_press_does_not_resize_table() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut scene = drawcraft_scene::Scene::default();
        let shape = scene
            .add_table(
                drawcraft_scene::table::Table::new(2, 2).unwrap(),
                drawcraft_scene::Rect::new(100., 100., 340., 240.),
            )
            .unwrap();
        let cell = scene
            .table(shape.id)
            .unwrap()
            .cell_bounds(shape.bounds, 0, 0)
            .unwrap();
        let divider = Point::new(cell.x1, cell.center().y);
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene.clone()).unwrap();
        let view = canvas.view(screen);
        canvas.table_editor = TableEditor::new(&canvas.engine, shape, cell.center(), view);
        assert!(canvas.table_editor.is_some());
        canvas.engine.begin_table_edit();
        let pos = view.project(divider);
        let covered = Rect::from_center_size(pos, Vec2::new(40., 40.));
        assert!(covered.contains(pos));
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                focused: true,
                events: vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                canvas.prepare_table_editor(ui, screen, &[], &[covered]);
                canvas.paint_table_editor(ui, screen, Color32::BLACK);
            },
        );
        out.textures_delta.clear();
        canvas.engine.update_selection_with_table(
            Point::new(divider.x + 50., divider.y),
            drawcraft_render::measure_text,
        );
        assert_eq!(canvas.engine.scene(), &scene);
    }
}

#[cfg(test)]
mod stability_escape_selection_tests {
    use super::*;

    /// Escape during a real selected-object drag restores geometry while keeping
    /// selection; an idle second Escape then dismisses the handles.
    #[test]
    fn escape_cancels_drag_before_deselecting() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut scene = drawcraft_scene::Scene::default();
        let shape = scene
            .add_shape(
                ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(100., 100., 200., 180.),
            )
            .unwrap();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene.clone()).unwrap();
        let pos = Pos2::new(150., 140.);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let escape = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let frame = |canvas: &mut ShapeCanvas, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    canvas.interact_selection(ui, screen, &[], true);
                },
            );
            out.textures_delta.clear();
        };
        frame(
            &mut canvas,
            vec![egui::Event::PointerMoved(pos), button(true)],
        );
        frame(
            &mut canvas,
            vec![egui::Event::PointerMoved(pos + Vec2::new(50., 30.))],
        );
        assert_ne!(canvas.engine.scene(), &scene);
        frame(&mut canvas, vec![escape.clone()]);
        assert_eq!(canvas.engine.scene(), &scene);
        assert_eq!(canvas.engine.selected(), Some(shape.id));
        frame(
            &mut canvas,
            vec![
                button(false),
                egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        frame(&mut canvas, vec![escape]);
        assert_eq!(canvas.engine.selected(), None);
    }
}

#[cfg(test)]
mod stability_midpoint_click_tests {
    use super::*;

    /// A first miss must not be treated as a midpoint click just because the
    /// next press selects the line and egui classifies the pair as a double click.
    #[test]
    fn first_miss_then_click_does_not_insert_midpoint() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut canvas = ShapeCanvas::default();
        canvas
            .engine
            .begin_shape(ShapeKind::Line, Point::new(100., 100.));
        canvas.engine.update_shape(Point::new(300., 100.));
        let line = canvas.engine.finish_shape().unwrap();
        canvas.engine.clear_selection();
        let mut time = 0.;
        let mut click = |canvas: &mut ShapeCanvas, pos: Pos2| {
            for pressed in [true, false] {
                time += 0.05;
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        focused: true,
                        time: Some(time),
                        events: vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ],
                        ..Default::default()
                    },
                    |ui| canvas.interact_selection(ui, screen, &[], true),
                );
                out.textures_delta.clear();
            }
        };
        click(&mut canvas, Pos2::new(200., 105.5));
        assert!(canvas.engine.selected().is_none());
        click(&mut canvas, Pos2::new(200., 100.));
        assert_eq!(canvas.engine.selected(), Some(line.id));
        assert_eq!(canvas.engine.scene().segment_points(line).len(), 2);
    }
}

#[cfg(test)]
mod stability_midpoint_jitter_tests {
    use super::*;

    /// Slight movement within egui's click slop on the first click does not
    /// insert a displaced vertex; a real same-midpoint double-click inserts once.
    #[test]
    fn midpoint_double_click_with_jitter_inserts_exact_center_once() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut canvas = ShapeCanvas::default();
        canvas
            .engine
            .begin_shape(ShapeKind::Line, Point::new(100., 100.));
        canvas.engine.update_shape(Point::new(300., 100.));
        let line = canvas.engine.finish_shape().unwrap();
        let mut time = 0.;
        let mut event = |canvas: &mut ShapeCanvas, pos: Pos2, pressed| {
            time += 0.05;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    time: Some(time),
                    events: vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ui| canvas.interact_selection(ui, screen, &[], true),
            );
            out.textures_delta.clear();
        };
        event(&mut canvas, Pos2::new(200., 100.), true);
        event(&mut canvas, Pos2::new(200., 103.), false);
        assert_eq!(canvas.engine.scene().segment_points(line).len(), 2);
        event(&mut canvas, Pos2::new(200., 100.), true);
        event(&mut canvas, Pos2::new(200., 100.), false);
        let actual = canvas.engine.scene().shapes()[0];
        assert_eq!(
            canvas.engine.scene().segment_points(actual),
            vec![
                Point::new(100., 100.),
                Point::new(200., 100.),
                Point::new(300., 100.)
            ]
        );
    }
}

#[cfg(test)]
mod stability_editor_close_frame_tests {
    use super::*;

    /// Canceling an existing text editor must reveal saved text in the same
    /// rendered frame, not retain the old hidden-text cache until the next one.
    #[test]
    fn text_cancel_frame_reveals_saved_text() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut scene = drawcraft_scene::Scene::default();
        let shape = scene
            .add_text(
                "saved text".into(),
                drawcraft_scene::Rect::new(100., 100., 250., 140.),
            )
            .unwrap();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene.clone()).unwrap();
        canvas.text_editor = Some(TextEditor::existing(shape, "changed draft", false));
        let frame = |canvas: &mut ShapeCanvas, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    canvas.prepare_text_editor(ui, screen, &[]);
                    canvas.paint(ui, screen, Color32::BLACK);
                    canvas.paint_text_editor(ui, screen, Color32::BLACK);
                },
            );
            out.textures_delta.clear();
        };
        frame(&mut canvas, vec![]);
        assert_eq!(canvas.key.unwrap().hidden_text, Some(shape.id));
        frame(
            &mut canvas,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(canvas.text_editor.is_none());
        assert_eq!(canvas.engine.scene(), &scene);
        assert_eq!(canvas.key.unwrap().hidden_text, None);
    }
}

#[cfg(test)]
mod stability_cell_close_frame_tests {
    use super::*;

    /// The same frame-order guarantee applies to an active table cell.
    #[test]
    fn cell_cancel_frame_reveals_saved_cell() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut scene = drawcraft_scene::Scene::default();
        let shape = scene
            .add_table(
                drawcraft_scene::table::Table::new(2, 2).unwrap(),
                drawcraft_scene::Rect::new(100., 100., 340., 240.),
            )
            .unwrap();
        scene.set_cell(shape.id, 0, 0, "saved cell".into());
        let point = scene
            .table(shape.id)
            .unwrap()
            .cell_bounds(shape.bounds, 0, 0)
            .unwrap()
            .center();
        let mut canvas = ShapeCanvas::default();
        canvas.open_document(scene.clone()).unwrap();
        canvas.table_editor = TableEditor::new(&canvas.engine, shape, point, canvas.view(screen));
        canvas.engine.begin_table_edit();
        let frame = |canvas: &mut ShapeCanvas, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    canvas.prepare_table_editor(ui, screen, &[], &[]);
                    canvas.paint(ui, screen, Color32::BLACK);
                    canvas.paint_table_editor(ui, screen, Color32::BLACK);
                },
            );
            out.textures_delta.clear();
        };
        frame(&mut canvas, vec![]);
        assert_eq!(canvas.key.unwrap().hidden_cell, Some((shape.id, 0, 0)));
        frame(
            &mut canvas,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(canvas.table_editor.is_none());
        assert_eq!(canvas.engine.scene(), &scene);
        assert_eq!(canvas.key.unwrap().hidden_cell, None);
    }
}

#[cfg(test)]
mod background_raster_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn latest_worker_result_matches_synchronous_pixels_and_cancel_discards() {
        let mut scene = drawcraft_scene::Scene::default();
        scene
            .add_text(
                "Mixed $x^2$".into(),
                drawcraft_scene::Rect::new(10., 10., 180., 40.),
            )
            .unwrap();
        scene
            .add_shape(
                ShapeKind::Circle,
                drawcraft_scene::Rect::new(25., 25., 100., 100.),
            )
            .unwrap();
        let mut worker = super::super::raster_worker::RasterWorker::new().unwrap();
        let context = egui::Context::default();
        let viewport = drawcraft_render::RenderViewport {
            width: 256,
            height: 256,
            pixels_per_point: 1.,
            origin: Point::ZERO,
        };
        let a = RasterKey {
            revision: 1,
            size: [256, 256],
            origin: [0, 0],
            density: 1f32.to_bits(),
            color: Color32::BLACK,
            hidden_text: None,
            hidden_cell: None,
        };
        let b = RasterKey {
            revision: 2,
            color: Color32::RED,
            ..a
        };
        worker.request(a, &scene, viewport, a.color.to_array(), &context);
        worker.request(b, &scene, viewport, b.color.to_array(), &context);
        assert!(worker.take(a).is_none());
        let expected =
            drawcraft_render::render_scene_view(&scene, None, None, viewport, b.color.to_array())
                .unwrap();
        let expected = egui::ColorImage::from_rgba_premultiplied([256, 256], expected.data());
        let deadline = Instant::now() + Duration::from_secs(10);
        let actual = loop {
            if let Some(result) = worker.take(b) {
                break result.unwrap();
            }
            assert!(
                Instant::now() < deadline,
                "background render never completed"
            );
            std::thread::sleep(Duration::from_millis(2));
        };
        assert_eq!(actual, expected);
        worker.request(a, &scene, viewport, a.color.to_array(), &context);
        worker.cancel();
        assert!(!worker.is_pending());
        assert!(worker.take(a).is_none());
    }

    #[test]
    fn real_canvas_settles_on_worker_and_never_installs_wrong_document() {
        let context = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut canvas = ShapeCanvas::default();
        canvas.enable_background_render();
        let mut scene = drawcraft_scene::Scene::default();
        scene
            .add_text(
                "Equation $x^2$".into(),
                drawcraft_scene::Rect::new(10., 10., 200., 50.),
            )
            .unwrap();
        canvas.open_document(scene).unwrap();
        canvas.live_zoom = true;
        canvas.zoom_until = 10.;
        let frame = |canvas: &mut ShapeCanvas, time| {
            let mut out = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| canvas.paint(ui, screen, Color32::BLACK),
            );
            out.textures_delta.clear();
        };
        frame(&mut canvas, 1.);
        assert!(canvas.navigation_overlay.was_active());
        frame(&mut canvas, 11.);
        // Scheduling is not a timing assertion: a tiny fixture may finish
        // before the first frame polls the worker.
        assert!(canvas.raster_worker.is_some());
        let deadline = Instant::now() + Duration::from_secs(10);
        while canvas.key.is_none() {
            assert!(Instant::now() < deadline, "canvas never settled");
            std::thread::sleep(Duration::from_millis(2));
            frame(&mut canvas, 11.1);
        }
        assert_eq!(canvas.key.unwrap().revision, canvas.engine.revision());
        canvas
            .open_document(drawcraft_scene::Scene::default())
            .unwrap();
        assert!(canvas.key.is_none());
        assert!(canvas.texture.is_none());
        assert!(
            !canvas
                .raster_worker
                .as_ref()
                .is_some_and(|w| w.is_pending())
        );
    }
}
