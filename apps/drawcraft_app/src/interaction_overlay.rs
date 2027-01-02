//! Low-latency live object rendering, preserving scene stacking order.

use super::canvas_view::{RasterRegion, View};
use drawcraft_engine::Engine;
use drawcraft_scene::{
    ObjectStyle, Point, Rect as CanvasRect, Shape, ShapeKind,
    segment::Segment,
    style::{
        FillPattern, LineStyle, Roughness, area_outline_projected, area_polygon,
        ellipse_sketch_paths, hatch_segments, rough_path,
    },
    table::Table,
    transform,
};
use eframe::egui::{self, Color32, Pos2, Rect};

/// Static layers depend on the selected identity, other scene edits, viewport and theme.
#[derive(Clone, Copy, PartialEq, Eq)]
struct LayerKey {
    id: u64,
    revision: u64,
    size: [u32; 2],
    origin: [u64; 2],
    density: u32,
    color: Color32,
}

/// Local raster key excludes translation and rotation; table contents are compared separately.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ContentKey {
    id: u64,
    kind: ShapeKind,
    // Quantize only floating-point noise from position changes, not the live geometry.
    width: u64,
    height: u64,
    revision: u64,
    density: u32,
    color: Color32,
    // Local raster resolution must also respect the active backend.
    limit: u32,
}

/// A selected text or table texture and the layout used to produce it.
struct LocalContent {
    key: ContentKey,
    // Temporary color/opacity changes invalidate only the selected content.
    style: ObjectStyle,
    table: Option<Table>,
    extent: (f64, f64),
    texture: egui::TextureHandle,
}

/// Convert only the display copy when an image exceeds the hardware texture
/// limit. Both selection and navigation use the same original asset pixels.
fn image_texture_pixels(
    asset: &drawcraft_scene::ImageAsset,
    limit: u32,
) -> Option<egui::ColorImage> {
    if asset.width() <= limit && asset.height() <= limit {
        return Some(egui::ColorImage::from_rgba_premultiplied(
            [asset.width() as usize, asset.height() as usize],
            asset.pixels(),
        ));
    }
    drawcraft_render::image_preview(asset, limit).map(|pixmap| {
        egui::ColorImage::from_rgba_premultiplied(
            [pixmap.width() as usize, pixmap.height() as usize],
            pixmap.data(),
        )
    })
}

/// One opaque alpha mask for a translucent arrow's complete stroke. The
/// shared CPU geometry unions shaft and head before applying the object's
/// actual color/opacity, instead of repeatedly blending their intersection.
struct ArrowMask {
    points: Vec<Point>,
    geometry: ObjectStyle,
    density: f32,
    dpi: f32,
    limit: u32,
    bounds: CanvasRect,
    texture: egui::TextureHandle,
    last_used: u64,
}

#[derive(Default)]
struct ArrowMasks {
    entries: std::collections::HashMap<u64, ArrowMask>,
    clock: u64,
}

impl ArrowMasks {
    /// Preserve opaque arrows on the existing zero-upload vector path.
    /// A local mask is needed only when their overlapping strokes have alpha.
    fn paint(
        &mut self,
        ui: &egui::Ui,
        view: View,
        id: u64,
        points: &[Point],
        style: ObjectStyle,
        theme: Color32,
    ) -> bool {
        self.clock = self.clock.wrapping_add(1);
        let ink = style.ink(theme.to_srgba_unmultiplied(), 1.);
        if ink[3] == 255 || ink[3] == 0 {
            self.entries.remove(&id);
            return ink[3] == 0;
        }
        let Some(&origin) = points.first() else {
            return true;
        };
        // Translation and tint are applied by the quad, not by rasterization.
        // Reuse the same coverage pixels throughout a rigid drag or color edit.
        let geometry = ObjectStyle {
            width: style.width,
            line: style.line,
            roughness: style.roughness,
            rounded: style.rounded,
            ..Default::default()
        };
        let limit = ui.input(|i| u32::try_from(i.max_texture_side).unwrap_or(u32::MAX));
        let dpi = ui.ctx().pixels_per_point();
        let current_density = view.density(dpi);
        let density = if view.live_zoom {
            self.entries
                .get(&id)
                .filter(|mask| mask.dpi == dpi && mask.limit == limit)
                .map_or(current_density, |mask| mask.density)
        } else {
            current_density
        };
        if !self.entries.get(&id).is_some_and(|mask| {
            mask.geometry == geometry
                && mask.density == density
                && mask.dpi == dpi
                && mask.limit == limit
                && mask.points.len() == points.len()
                && mask.points.iter().zip(points).all(|(local, world)| {
                    // Match tiny-skia's actual coordinate precision. Rigid
                    // fractional movement can change only the lost f64 bits.
                    local.x as f32 == (world.x - origin.x) as f32
                        && local.y as f32 == (world.y - origin.y) as f32
                })
        }) {
            // Allocate relative points only when geometry really changes.
            let relative: Vec<_> = points
                .iter()
                .map(|p| Point::new(p.x - origin.x, p.y - origin.y))
                .collect();
            let Some((pixmap, bounds)) =
                drawcraft_render::render_arrow_mask(&relative, geometry, density, limit)
            else {
                self.entries.remove(&id);
                return false;
            };
            let pixels = egui::ColorImage::from_rgba_premultiplied(
                [pixmap.width() as usize, pixmap.height() as usize],
                pixmap.data(),
            );
            let texture = if let Some(mut previous) = self.entries.remove(&id) {
                // Change geometry pixels without creating a fresh handle.
                previous.texture.set(pixels, egui::TextureOptions::LINEAR);
                previous.texture
            } else {
                ui.ctx().load_texture(
                    "drawcraft.arrow-coverage",
                    pixels,
                    egui::TextureOptions::LINEAR,
                )
            };
            self.entries.insert(
                id,
                ArrowMask {
                    points: relative,
                    geometry,
                    density,
                    dpi,
                    limit,
                    bounds,
                    texture,
                    last_used: self.clock,
                },
            );
        }
        if let Some(mask) = self.entries.get_mut(&id) {
            mask.last_used = self.clock;
            let bounds = mask.bounds + (origin - Point::ZERO);
            let min = view.project(Point::new(bounds.x0, bounds.y0));
            let max = view.project(Point::new(bounds.x1, bounds.y1));
            if min.is_finite() && max.is_finite() {
                // One quad multiplies the union coverage by the requested
                // premultiplied color, so shaft/head overlap cannot darken it.
                ui.painter().with_clip_rect(view.screen).image(
                    mask.texture.id(),
                    Rect::from_min_max(min, max),
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                    rgba(ink),
                );
            }
            return true;
        }
        false
    }

    /// Bound retained coverage pixels across long navigation sessions.
    fn trim_cache(&mut self) {
        const MAX_BYTES: usize = 32 * 1024 * 1024;
        let bytes = |mask: &ArrowMask| {
            let [w, h] = mask.texture.resolution();
            w.saturating_mul(h).saturating_mul(4)
        };
        let mut total = self.entries.values().map(bytes).sum::<usize>();
        if total <= MAX_BYTES {
            return;
        }
        let mut order: Vec<_> = self
            .entries
            .iter()
            .map(|(&id, mask)| (mask.last_used, id))
            .collect();
        order.sort_unstable();
        for (_, id) in order {
            if total <= MAX_BYTES {
                break;
            }
            if let Some(mask) = self.entries.remove(&id) {
                total = total.saturating_sub(bytes(&mask));
            }
        }
    }

    /// Keep only masks for objects still in the current scene.
    fn retain_scene(&mut self, scene: &drawcraft_scene::Scene) {
        if !self.entries.is_empty() {
            let ids: std::collections::HashSet<_> =
                scene.shapes().iter().map(|shape| shape.id).collect();
            self.entries.retain(|id, _| ids.contains(id));
        }
    }
}

/// Reuse stationary layers for a selected object; an image additionally retains its pixel texture.
#[derive(Default)]
pub(super) struct InteractionOverlay {
    pub(super) preview_style: Option<ObjectStyle>,
    key: Option<LayerKey>,
    region: Option<RasterRegion>,
    image: Option<(u64, egui::TextureHandle)>,
    // Effective longest side: a device limit change above source resolution
    // does not require new pixels, but a smaller display copy can recover.
    image_limit: u32,
    content: Option<LocalContent>,
    // Translucent arrow heads share one object coverage mask.
    arrow_masks: ArrowMasks,
    // During one horizontal resize, source text and font family stay constant.
    native_reflow: Option<(u64, bool)>,
    below: Option<egui::TextureHandle>,
    above: Option<egui::TextureHandle>,
}

impl InteractionOverlay {
    /// Release interaction-only textures when the live object is deselected.
    pub(super) fn clear(&mut self) {
        if self.key.is_some() {
            *self = Self::default();
        }
    }

    /// Composite lower layers, the live object, upper layers, and selection handles.
    pub(super) fn paint(
        &mut self,
        ui: &egui::Ui,
        view: impl Into<View>,
        color: Color32,
        engine: &Engine,
        shape: Shape,
    ) {
        let view = view.into();
        let screen = view.screen;
        let dpi = ui.ctx().pixels_per_point();
        // Respect the texture capacity reported by this backend, including headless tests.
        let limit = ui.input(|i| u32::try_from(i.max_texture_side).unwrap_or(u32::MAX));
        let region = match self.region {
            Some(region) if region.covers(view, dpi, limit) => region,
            _ => RasterRegion::for_view(view, dpi, limit),
        };
        self.region = Some(region);
        let size = region.size;
        let density = region.density;
        let key = LayerKey {
            id: shape.id,
            revision: engine.interaction_layer_revision(),
            size,
            origin: [region.origin.x.to_bits(), region.origin.y.to_bits()],
            density: density.to_bits(),
            color,
        };
        // Retain decoded-resolution pixels when the backend supports them;
        // use a smaller display copy only when required, never on geometry changes.
        if shape.kind == ShapeKind::Image
            && let Some(asset) = engine.scene().image(shape.id)
        {
            let effective_limit = limit.min(asset.width().max(asset.height()));
            // A previously reduced image still fits a larger device, but
            // should recover its highest supported resolution instead of staying blurry.
            if !self
                .image
                .as_ref()
                .is_some_and(|(id, _)| *id == shape.id && self.image_limit == effective_limit)
            {
                let previous = self.image.take();
                self.image = image_texture_pixels(asset, limit).map(|pixels| {
                    let texture = if let Some((_, mut texture)) =
                        previous.filter(|(id, _)| *id == shape.id)
                    {
                        texture.set(pixels, egui::TextureOptions::LINEAR);
                        texture
                    } else {
                        ui.ctx().load_texture(
                            "drawcraft.selected-image",
                            pixels,
                            egui::TextureOptions::LINEAR,
                        )
                    };
                    (shape.id, texture)
                });
                self.image_limit = effective_limit;
            }
        }
        if self.key != Some(key) {
            // Split by scene order so overlap with existing shapes remains identical during dragging.
            let layer = |slot: &mut Option<egui::TextureHandle>, above| {
                let rendered = drawcraft_render::render_scene_view(
                    engine.scene(),
                    Some(drawcraft_render::Preview::InteractionLayer {
                        id: shape.id,
                        above,
                    }),
                    None,
                    drawcraft_render::RenderViewport {
                        width: size[0],
                        height: size[1],
                        pixels_per_point: density,
                        origin: region.origin,
                    },
                    color.to_array(),
                );
                if let Some(pixmap) = rendered {
                    let image = egui::ColorImage::from_rgba_premultiplied(
                        [size[0] as usize, size[1] as usize],
                        pixmap.data(),
                    );
                    // A changed region needs fresh pixels but can keep its
                    // texture identity, including when dimensions change.
                    if let Some(texture) = slot.as_mut() {
                        texture.set(image, egui::TextureOptions::LINEAR);
                    } else {
                        *slot = Some(ui.ctx().load_texture(
                            if above {
                                "drawcraft.live-above"
                            } else {
                                "drawcraft.live-below"
                            },
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                } else {
                    // Empty layers must not retain or display stale pixels.
                    *slot = None;
                }
            };
            layer(&mut self.below, false);
            layer(&mut self.above, true);
            self.key = Some(key);
        }
        let painter = ui.painter().with_clip_rect(screen);
        let draw_layer = |texture: &Option<egui::TextureHandle>| {
            if let Some(texture) = texture {
                painter.image(
                    texture.id(),
                    region.screen_rect(view),
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                    Color32::WHITE,
                );
            }
        };
        draw_layer(&self.below);
        let style = self
            .preview_style
            .unwrap_or_else(|| engine.scene().style(shape.id));
        // Use the fast native line preview only when it can represent the
        // source glyphs. Check once per resize rather than scanning on every sample.
        let fast_text_resize = if shape.kind == ShapeKind::Text
            && engine.is_text_resizing()
            && engine.scene().text_wraps(shape.id)
            && style.text == drawcraft_scene::style::TextFormat::default()
            && let Some(text) = engine.scene().text(shape.id)
        {
            if let Some((_, compatible)) = self.native_reflow.filter(|(id, _)| *id == shape.id) {
                compatible
            } else {
                let compatible = drawcraft_render::native_reflow_compatible(
                    text,
                    shape.bounds.width(),
                    style.text,
                ) && (text.is_ascii()
                    || ui.fonts_mut(|fonts| {
                        let font =
                            egui::FontId::proportional(view.length(drawcraft_render::TEXT_SIZE));
                        text.chars()
                            .filter(|c| !c.is_ascii() && !c.is_control() && !c.is_whitespace())
                            .all(|c| fonts.has_glyph(&font, c))
                    }));
                self.native_reflow = Some((shape.id, compatible));
                compatible
            }
        } else {
            self.native_reflow = None;
            false
        };
        // Direct GPU vectors for simple objects and bounded local textures for content.
        self.arrow_masks.entries.retain(|id, _| *id == shape.id);
        if shape.kind.is_segment() {
            self.image = None;
            self.content = None;
            let points = engine.scene().segment_points(shape);
            if shape.kind != ShapeKind::Arrow
                || !self
                    .arrow_masks
                    .paint(ui, view, shape.id, &points, style, color)
            {
                paint_segment_styled(&painter, view, shape.kind, &points, color, style);
            }
            draw_layer(&self.above);
            paint_segment_handles(&painter, view, &points, color);
        } else {
            match shape.kind {
                ShapeKind::Image => {
                    self.content = None;
                    if let Some((_, texture)) = &self.image {
                        painter.add(tinted_image_mesh(shape, view, texture.id(), f32::from(style.opacity) / 100.));
                    }
                }
                ShapeKind::Text
                    // The temporary galley avoids per-width rasterization only
                    // during an actual resize. Once settled, use Parley's shared
                    // glyph raster so selection/movement cannot change fallback
                    // fonts, measured advances, or the visible text layout.
                    if fast_text_resize =>
                {
                    // Reflowed text uses the native GPU font atlas instead of creating a bitmap per width.
                    self.image = None;
                    self.content = None;
                    if let Some(text) = engine.scene().text(shape.id) {
                        paint_reflowed_text(&painter, view, shape, text, style_color(style, color));
                    }
                }
                ShapeKind::Text | ShapeKind::Table => {
                    self.image = None;
                    self.paint_content(ui, view, color, engine, shape, style);
                }
                ShapeKind::Pen => {
                    self.image = None;
                    self.content = None;
                    paint_pen_styled(
                        &painter,
                        view,
                        engine.scene().pen_points(shape),
                        color,
                        style,
                    );
                }
                _ => {
                    self.image = None;
                    self.content = None;
                    paint_area_styled(&painter, view, shape, color, style);
                }
            }
            draw_layer(&self.above);
            paint_handles(&painter, shape, view, color, engine.scene().style(shape.id));
        }
    }
    /// Repaint only changed text/table content, not every object behind it.
    fn paint_content(
        &mut self,
        ui: &egui::Ui,
        view: View,
        color: Color32,
        engine: &Engine,
        shape: Shape,
        style: ObjectStyle,
    ) {
        let current_density = view.density(ui.ctx().pixels_per_point());
        let limit = ui.input(|i| u32::try_from(i.max_texture_side).unwrap_or(u32::MAX));
        // During a zoom gesture, move the existing local texture; redraw at native density on settle.
        let density = if view.live_zoom {
            self.content
                .as_ref()
                .filter(|c| c.key.id == shape.id)
                .map_or(current_density, |c| f32::from_bits(c.key.density))
        } else {
            current_density
        };
        let key = ContentKey {
            id: shape.id,
            kind: shape.kind,
            width: (shape.bounds.width() * 256.).round().to_bits(),
            height: (shape.bounds.height() * 256.).round().to_bits(),
            revision: engine.interaction_layer_revision(),
            density: density.to_bits(),
            color,
            limit,
        };
        let table = engine.scene().table(shape.id);
        if !self
            .content
            .as_ref()
            .is_some_and(|c| c.key == key && c.style == style && c.table.as_ref() == table)
        {
            // A changed layout needs new pixels, not a new texture identity.
            // Preserve the handle for the same object so resizing avoids repeated
            // texture registration and disposal while keeping the raster accurate.
            let previous = self.content.take();
            self.content = drawcraft_render::render_local_content_styled(
                engine.scene(),
                shape,
                style,
                density,
                color.to_array(),
                limit,
            )
            .map(|(pixmap, extent)| {
                let image = egui::ColorImage::from_rgba_premultiplied(
                    [pixmap.width() as usize, pixmap.height() as usize],
                    pixmap.data(),
                );
                let texture = if let Some(mut content) =
                    previous.filter(|c| c.key.id == key.id && c.key.kind == key.kind)
                {
                    content.texture.set(image, egui::TextureOptions::LINEAR);
                    content.texture
                } else {
                    ui.ctx().load_texture(
                        "drawcraft.live-content",
                        image,
                        egui::TextureOptions::LINEAR,
                    )
                };
                LocalContent {
                    key,
                    style,
                    table: table.cloned(),
                    extent,
                    texture,
                }
            });
        }
        if let Some(content) = &self.content {
            let padded = Shape {
                bounds: CanvasRect::from_center_size(shape.bounds.center(), content.extent),
                ..shape
            };
            ui.painter().with_clip_rect(view.screen).add(image_mesh(
                padded,
                view,
                content.texture.id(),
            ));
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct NavigationContentKey {
    revision: drawcraft_scene::ObjectRevision,
    style: ObjectStyle,
    size: (u64, u64),
    color: Color32,
    density: u32,
    limit: u32,
    collective: Option<u64>,
}
impl NavigationContentKey {
    fn reusable(self, other: Self) -> bool {
        // One rigid gesture changes world position/angle, not local pixels.
        self.style == other.style
            && self.size == other.size
            && self.color == other.color
            && self.density == other.density
            && self.limit == other.limit
            && (self.revision == other.revision
                || (self.collective.is_some() && self.collective == other.collective))
    }
}

struct NavigationTexture {
    texture: egui::TextureHandle,
    extent: (f64, f64),
    faded: bool,
    key: NavigationContentKey,
    last_used: u64,
}
impl NavigationTexture {
    fn bytes(&self) -> usize {
        let [w, h] = self.texture.resolution();
        w.saturating_mul(h).saturating_mul(4)
    }
}

/// Camera-only rendering keeps ink as vectors, retaining per-object textures for
/// content that already needs pixels. The scene's stacking order is unchanged.
#[derive(Default)]
pub(super) struct NavigationOverlay {
    // For simple vector-only scenes, a color drag only changes vertex colors.
    pub(super) preview_style: Option<(u64, ObjectStyle)>,
    // Rigid collective moves share their press-time local content. The boolean
    // distinguishes this gesture from ordinary navigation at the same revision.
    // Display DPI (unlike camera zoom) can change mid-gesture and must refresh local pixels.
    key: Option<(u64, Color32, bool, bool, u32, u32)>,
    // Text/table entries remember whether their local pixels contain erase fade.
    textures: std::collections::HashMap<u64, NavigationTexture>,
    // Freeze density during one gesture, just as the previous full cache did.
    gesture_density: f32,
    frame: u64,
    arrow_masks: ArrowMasks,
}

impl NavigationOverlay {
    pub(super) fn was_active(&self) -> bool {
        self.key.is_some()
    }

    /// End a gesture without discarding bounded, still-valid local content.
    pub(super) fn leave(&mut self) {
        self.key = None;
    }

    /// Document replacement must discard every old texture and gesture key.
    pub(super) fn clear(&mut self) {
        self.textures.clear();
        self.arrow_masks.entries.clear();
        self.key = None;
    }

    /// Bound retained GPU content between gestures. Texture frees are emitted
    /// after the current frame's draw data; least-recently used entries go first.
    fn trim_cache(&mut self) {
        const MAX_BYTES: usize = 64 * 1024 * 1024;
        let mut bytes = self
            .textures
            .values()
            .map(NavigationTexture::bytes)
            .sum::<usize>();
        if bytes <= MAX_BYTES {
            return;
        }
        let mut order: Vec<_> = self
            .textures
            .iter()
            .map(|(&id, entry)| (entry.last_used, id))
            .collect();
        order.sort_unstable();
        for (_, id) in order {
            if bytes <= MAX_BYTES {
                break;
            }
            if let Some(entry) = self.textures.remove(&id) {
                bytes = bytes.saturating_sub(entry.bytes());
            }
        }
    }

    /// Vector/image-only navigation is already final-quality, so do not fall back
    /// to an expensive full-canvas repaint just because the user's fingers stopped.
    pub(super) fn can_keep(&self, engine: &Engine, color: Color32, limit: u32, dpi: f32) -> bool {
        self.key == Some((engine.revision(), color, false, false, limit, dpi.to_bits()))
            && engine
                .scene()
                .shapes()
                .iter()
                .all(|s| !matches!(s.kind, ShapeKind::Text | ShapeKind::Table))
    }

    /// Render current geometry directly instead of enlarging an old canvas bitmap.
    pub(super) fn paint(&mut self, ui: &egui::Ui, view: View, color: Color32, engine: &Engine) {
        let scene = engine.scene();
        // Moving or rotating a group leaves local text/table/image pixels unchanged.
        // Vector paths (including refreshed connectors) use current geometry each frame.
        let collective = engine.collective_move_revision();
        let erasing = engine.erase_preview_revision();
        // A backend limit or display-density change invalidates temporary pixels.
        // Do not key on camera zoom: those textures intentionally survive each
        // navigation gesture, but the previous key missed OS DPI changes entirely.
        let limit = ui.input(|i| u32::try_from(i.max_texture_side).unwrap_or(u32::MAX));
        let dpi = ui.ctx().pixels_per_point();
        let key = (
            collective.or(erasing).unwrap_or_else(|| engine.revision()),
            color,
            collective.is_some(),
            erasing.is_some(),
            limit,
            dpi.to_bits(),
        );
        if self.key != Some(key) {
            self.gesture_density = (view.density(dpi) * 1.5).max(1.);
            // Scene replacement or deletion cannot leave a stale object entry.
            self.textures.retain(|id, _| scene.shape(*id).is_some());
            // Unlike text layout, the arrow mask key uses relative geometry,
            // so a scene revision alone does not invalidate unchanged pixels.
            self.arrow_masks.retain_scene(scene);
            self.key = Some(key);
        }
        self.frame = self.frame.wrapping_add(1);
        let painter = ui.painter().with_clip_rect(view.screen);
        let visible = view.world_rect();
        for shape in scene.shapes().iter().copied() {
            // Conservative rotated bounds also allow for arrowheads and stroke caps.
            let b = shape.bounds;
            let radius = b.width().hypot(b.height()) * 0.5 + 32.;
            let extent = CanvasRect::from_center_size(b.center(), (radius * 2., radius * 2.));
            if visible.intersect(extent).area() <= 0. {
                continue;
            }
            let mut style = self
                .preview_style
                .filter(|(id, _)| *id == shape.id)
                .map_or_else(|| scene.style(shape.id), |(_, style)| style);
            // The raster eraser fades marked objects to 30% until release. Resolve
            // the same stroke and fill alpha exactly once in this temporary style
            // so live geometry can fade without touching scene data or undo history.
            let marked = engine.erase_marks().contains(&shape.id);
            let image_opacity = f32::from(style.opacity) / 100. * if marked { 0.3 } else { 1. };
            if marked {
                style.stroke = Some(style.ink(color.to_srgba_unmultiplied(), 0.3));
                style.fill = style.background(0.3);
                style.opacity = 100;
            }
            match shape.kind {
                ShapeKind::Pen => {
                    paint_pen_styled(&painter, view, scene.pen_points(shape), color, style)
                }
                ShapeKind::Line | ShapeKind::Arrow => {
                    let points = scene.segment_points(shape);
                    if shape.kind != ShapeKind::Arrow
                        || !self
                            .arrow_masks
                            .paint(ui, view, shape.id, &points, style, color)
                    {
                        paint_segment_styled(&painter, view, shape.kind, &points, color, style);
                    }
                }
                ShapeKind::Rectangle | ShapeKind::Triangle | ShapeKind::Circle => {
                    paint_area_styled(&painter, view, shape, color, style);
                }
                ShapeKind::Image | ShapeKind::Text | ShapeKind::Table => {
                    // Images retain original pixels; text and table textures are bounded
                    // per object, never a full-canvas allocation per scroll event.
                    let Some(revision) = scene.object_revision(shape.id) else {
                        continue;
                    };
                    let entry_key = NavigationContentKey {
                        revision,
                        style,
                        // Local pixels depend on exact measured dimensions; tiny rigid
                        // translation rounding is already tolerated by the old gesture.
                        size: (
                            (b.width() * 256.).round().to_bits(),
                            (b.height() * 256.).round().to_bits(),
                        ),
                        color,
                        density: if shape.kind == ShapeKind::Image {
                            0
                        } else {
                            self.gesture_density.to_bits()
                        },
                        limit,
                        collective,
                    };
                    let refresh = self.textures.get(&shape.id).is_none_or(|entry| {
                        !entry.key.reusable(entry_key)
                            || (shape.kind != ShapeKind::Image && entry.faded != marked)
                    });
                    if refresh {
                        let content = if shape.kind == ShapeKind::Image {
                            scene
                                .image(shape.id)
                                .and_then(|asset| image_texture_pixels(asset, limit))
                                .map(|image| (image, (b.width(), b.height())))
                        } else {
                            // Modest supersampling keeps nearby content readable during the gesture.
                            let density = self.gesture_density;
                            drawcraft_render::render_local_content_styled(
                                scene,
                                shape,
                                style,
                                density,
                                color.to_array(),
                                limit,
                            )
                            .map(|(pixmap, extent)| {
                                let image = egui::ColorImage::from_rgba_premultiplied(
                                    [pixmap.width() as usize, pixmap.height() as usize],
                                    pixmap.data(),
                                );
                                (image, extent)
                            })
                        };
                        if let Some((image, extent)) = content {
                            if let Some(entry) = self.textures.get_mut(&shape.id) {
                                // Preserve the handle when only this object's pixels change.
                                entry.texture.set(image, egui::TextureOptions::LINEAR);
                                entry.extent = extent;
                                entry.faded = marked;
                                entry.key = entry_key;
                                entry.last_used = self.frame;
                            } else {
                                self.textures.insert(
                                    shape.id,
                                    NavigationTexture {
                                        texture: ui.ctx().load_texture(
                                            "drawcraft.navigation-content",
                                            image,
                                            egui::TextureOptions::LINEAR,
                                        ),
                                        extent,
                                        faded: marked,
                                        key: entry_key,
                                        last_used: self.frame,
                                    },
                                );
                            }
                        } else {
                            // Never paint old content if regeneration failed.
                            self.textures.remove(&shape.id);
                        }
                    }
                    if let Some(entry) = self.textures.get_mut(&shape.id) {
                        entry.last_used = self.frame;
                        entry.key = entry_key;
                        let padded = Shape {
                            bounds: CanvasRect::from_center_size(b.center(), entry.extent),
                            ..shape
                        };
                        let opacity = if shape.kind == ShapeKind::Image {
                            image_opacity
                        } else {
                            1.
                        };
                        painter.add(tinted_image_mesh(padded, view, entry.texture.id(), opacity));
                    }
                }
            }
        }
        self.trim_cache();
        self.arrow_masks.trim_cache();
        // Selection handles remain interactive and vector-sharp above all document layers.
        if let Some(shape) = scene
            .shapes()
            .iter()
            .find(|s| Some(s.id) == engine.selected())
            .copied()
        {
            if shape.kind.is_segment() {
                paint_segment_handles(&painter, view, &scene.segment_points(shape), color);
            } else {
                paint_handles(&painter, shape, view, color, engine.scene().style(shape.id));
            }
        }
    }
}

/// Paint Parley's exact line ranges and baselines using reusable egui glyph meshes.
/// Only visible lines get a galley, so narrowing a long paragraph cannot create a giant bitmap.
fn paint_reflowed_text(
    painter: &egui::Painter,
    view: View,
    shape: Shape,
    text: &str,
    color: Color32,
) {
    let bounds = shape.bounds;
    for line in drawcraft_render::text_reflow_lines(text, bounds.width()) {
        if shape.angle.abs() < 1e-9
            && (view
                .project(Point::new(bounds.x0, bounds.y0 + f64::from(line.bottom)))
                .y
                < view.screen.top()
                || view
                    .project(Point::new(bounds.x0, bounds.y0 + f64::from(line.top)))
                    .y
                    > view.screen.bottom())
        {
            continue;
        }
        let Some(line_text) = text.get(line.range.clone()) else {
            continue;
        };
        let line_text = line_text.trim_end_matches(['\r', '\n']);
        if line_text.is_empty() {
            continue;
        }
        let galley = painter.layout_no_wrap(
            line_text.to_owned(),
            egui::FontId::proportional(view.length(drawcraft_render::TEXT_SIZE)),
            color,
        );
        // Align baseline with Parley's actual line metrics, including explicit line breaks.
        let baseline = galley
            .rows
            .first()
            .and_then(|r| r.glyphs.first().map(|g| r.pos.y + g.pos.y))
            .unwrap_or(0.);
        let pos = screen_point(
            shape,
            view,
            Point::new(
                bounds.x0 + f64::from(line.left),
                bounds.y0 + f64::from(line.baseline - baseline / view.camera.zoom),
            ),
        );
        painter
            .add(egui::epaint::TextShape::new(pos, galley, color).with_angle(shape.angle as f32));
    }
}

/// Draw simple shapes directly using the same local geometry and rotation as the renderer.
pub(super) fn paint_area(painter: &egui::Painter, view: View, shape: Shape, color: Color32) {
    paint_area_styled(painter, view, shape, color, ObjectStyle::default());
}

fn paint_area_styled(
    painter: &egui::Painter,
    view: View,
    shape: Shape,
    color: Color32,
    style: ObjectStyle,
) {
    let b = shape.bounds;
    let p = |x, y| screen_point(shape, view, Point::new(x, y));
    let stroke = egui::Stroke::new(view.length(style.width), style_color(style, color));
    if b.width() <= 0.
        || b.height() <= 0.
        || (stroke.color.a() == 0 && style.background(1.).is_none_or(|fill| fill[3] == 0))
    {
        return;
    }
    let samples = ((b.width().max(b.height()) * 0.5 * f64::from(view.camera.zoom)).sqrt() * 8.)
        .ceil()
        .clamp(32., 256.) as usize;
    let outline = if shape.kind == ShapeKind::Table {
        Shape {
            kind: ShapeKind::Rectangle,
            ..shape
        }
    } else {
        shape
    };
    let points = area_outline_projected(outline, samples, |point| screen_point(shape, view, point));
    let custom = style.rounded || style.roughness != Roughness::Architect;
    let polygon = if style.rounded
        || style.roughness != Roughness::Architect
        || style.pattern != FillPattern::Solid
    {
        area_polygon(shape, style.rounded)
    } else {
        Vec::new()
    };
    let mut points = if custom && !polygon.is_empty() {
        polygon
            .iter()
            .map(|p| screen_point(shape, view, *p))
            .collect()
    } else {
        points
    };
    // Finite f64 document coordinates may still overflow the GPU's f32
    // projection. Discard only unrepresentable projected geometry, preserving
    // stored coordinates; neighboring ordinary shapes still render.
    if points.iter().any(|p| !p.is_finite()) {
        return;
    }
    points.dedup();
    if points.len() < 2 {
        return;
    }
    // A valid, tiny area can project to a line in f32. A closed loop then
    // reverses its normal at each end, causing egui's miter division by zero.
    // Render its one remaining visible span as an open stroke, with no fill;
    // leave the exact world bounds untouched for selection, save and zoom.
    let first = points[0];
    let second = points[1];
    let dx = f64::from(second.x) - f64::from(first.x);
    let dy = f64::from(second.y) - f64::from(first.y);
    if points.iter().all(|p| {
        dx * (f64::from(p.y) - f64::from(first.y)) == dy * (f64::from(p.x) - f64::from(first.x))
    }) {
        let axis = |p: &Pos2| if dx.abs() >= dy.abs() { p.x } else { p.y };
        // The extrema are initialized from the already-validated first point;
        // no empty-iterator unwrap is needed even for a degenerate projection.
        let (start, end) = points.iter().fold((first, first), |(min, max), &p| {
            (
                if axis(&p) < axis(&min) { p } else { min },
                if axis(&p) > axis(&max) { p } else { max },
            )
        });
        points.clear();
        points.extend([start, end]);
        // A degenerate projected fill has no area; never tessellate an invisible stroke.
        if stroke.color.a() > 0 {
            styled_path(painter, points, stroke, style.line);
        }
        return;
    }
    if let Some(fill) = style.background(1.) {
        if style.pattern == FillPattern::Solid && points.len() >= 3 {
            painter.add(egui::Shape::convex_polygon(
                points.clone(),
                rgba(fill),
                egui::Stroke::NONE,
            ));
        } else if style.pattern != FillPattern::Solid {
            for [a, b] in hatch_segments(&polygon, style.pattern) {
                let a = screen_point(shape, view, a);
                let b = screen_point(shape, view, b);
                if a.is_finite() && b.is_finite() && a != b {
                    painter.line_segment([a, b], egui::Stroke::new(view.length(1.5), rgba(fill)));
                }
            }
        }
    }
    // Invisible strokes create no pixels. Avoid building their tessellation
    // geometry during live navigation (common on detailed filled board artwork).
    if stroke.color.a() == 0 {
        return;
    }
    // Project exactly the same world-space traces as the raster renderer so selection,
    // dragging and zooming do not change the apparent sketchiness of the ellipse.
    if shape.kind == ShapeKind::Circle && style.roughness != Roughness::Architect {
        for trace in ellipse_sketch_paths(shape, style.roughness) {
            styled_path(
                painter,
                trace
                    .into_iter()
                    .map(|p| screen_point(shape, view, p))
                    .collect(),
                stroke,
                style.line,
            );
        }
    } else if style.roughness != Roughness::Architect && !polygon.is_empty() {
        let mut closed = polygon;
        closed.push(closed[0]);
        styled_path(
            painter,
            rough_path(&closed, style.roughness)
                .into_iter()
                .map(|p| screen_point(shape, view, p))
                .collect(),
            stroke,
            style.line,
        );
    } else if style.line == LineStyle::Solid {
        painter.add(egui::Shape::closed_line(points, stroke));
    } else {
        let mut points = points;
        points.push(points[0]);
        styled_path(painter, points, stroke, style.line);
    }
    // Only unsaved default table drafts use this vector branch; real tables retain shared layout.
    if shape.kind == ShapeKind::Table {
        for col in 1..Table::DEFAULT_COLUMNS {
            let x = b.x0 + b.width() * col as f64 / Table::DEFAULT_COLUMNS as f64;
            painter.line_segment([p(x, b.y0), p(x, b.y1)], stroke);
        }
        for row in 1..Table::DEFAULT_ROWS {
            let y = b.y0 + b.height() * row as f64 / Table::DEFAULT_ROWS as f64;
            painter.line_segment([p(b.x0, y), p(b.x1, y)], stroke);
        }
    }
}

/// Draw selected freehand ink directly from the same transformed samples used by hit testing.
pub(super) fn paint_pen(
    painter: &egui::Painter,
    view: View,
    points: impl Iterator<Item = Point>,
    color: Color32,
) {
    paint_pen_styled(painter, view, points, color, ObjectStyle::default());
}
fn paint_pen_styled(
    painter: &egui::Painter,
    view: View,
    points: impl Iterator<Item = Point>,
    color: Color32,
    style: ObjectStyle,
) {
    let color = style_color(style, color);
    // No need to project or tessellate an invisible pen.
    if color.a() == 0 {
        return;
    }
    let width = view.length(style.width);
    let positions: Vec<_> = points.map(|p| view.project(p)).collect();
    // The endpoint caps bypass styled_path, so keep nonfinite screen coordinates
    // out of the same tessellator here as well.
    if positions
        .iter()
        .any(|p| !p.x.is_finite() || !p.y.is_finite())
    {
        return;
    }
    if let (Some(first), Some(last)) = (positions.first().copied(), positions.last().copied()) {
        if positions.len() > 1 {
            styled_path(
                painter,
                positions,
                egui::Stroke::new(width, color),
                style.line,
            );
        }
        if style.line == LineStyle::Solid || first == last {
            painter.circle_filled(first, width * 0.5, color);
            if last != first {
                painter.circle_filled(last, width * 0.5, color);
            }
        }
    }
}

/// Paint a live line/arrow using the same ordered points and final arrowhead as the CPU renderer.
pub(super) fn paint_segment(
    painter: &egui::Painter,
    view: View,
    kind: ShapeKind,
    points: &[Point],
    color: Color32,
) {
    paint_segment_styled(painter, view, kind, points, color, ObjectStyle::default());
}
fn paint_segment_styled(
    painter: &egui::Painter,
    view: View,
    kind: ShapeKind,
    points: &[Point],
    color: Color32,
    style: ObjectStyle,
) {
    let project = |point: Point| view.project(point);
    let stroke = egui::Stroke::new(view.length(style.width), style_color(style, color));
    // An invisible shaft and head cannot contribute any canvas pixels.
    if stroke.color.a() == 0 {
        return;
    }
    if points.len() >= 2 {
        let rough = if kind == ShapeKind::Arrow && style.roughness != Roughness::Architect {
            let mut p = rough_path(&points[..points.len() - 1], style.roughness);
            p.push(*points.last().unwrap());
            p
        } else {
            rough_path(points, style.roughness)
        };
        styled_path(
            painter,
            rough.into_iter().map(project).collect(),
            stroke,
            style.line,
        );
        if kind == ShapeKind::Arrow {
            let segment = Segment {
                start: points[points.len() - 2],
                end: points[points.len() - 1],
            };
            let [a, b] = segment.arrow_wings();
            // Arrowheads are solid, but still need the shared projected-point
            // validation: a frozen collapsed connector has three equal vertices.
            styled_path(
                painter,
                vec![project(a), project(segment.end), project(b)],
                stroke,
                LineStyle::Solid,
            );
        }
    }
}

/// Convert straight RGBA to egui's premultiplied color.
fn rgba(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}
fn style_color(style: ObjectStyle, theme: Color32) -> Color32 {
    rgba(style.ink(theme.to_srgba_unmultiplied(), 1.))
}
/// Preserve the same style ratios as the CPU painter while zooming or transforming.
fn styled_path(
    painter: &egui::Painter,
    mut points: Vec<Pos2>,
    stroke: egui::Stroke,
    line: LineStyle,
) {
    // World points that differ in f64 may project to the same f32 screen point.
    // Only discard consecutive zero-length segments at the tessellation boundary,
    // leaving the stored path and meaningful nearby samples unchanged.
    points.dedup();
    if points.len() < 2 || points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return;
    }
    match line {
        LineStyle::Solid => {
            painter.add(egui::Shape::line(points, stroke));
        }
        LineStyle::Dashed => {
            let [dash, gap] = line.dash_lengths(stroke.width).unwrap_or_default();
            painter.extend(egui::Shape::dashed_line(&points, stroke, dash, gap));
        }
        LineStyle::Dotted => {
            let [_, gap] = line.dash_lengths(stroke.width).unwrap_or_default();
            painter.extend(egui::Shape::dotted_line(
                &points,
                stroke.color,
                gap,
                stroke.width * 0.5,
            ));
        }
    }
}

/// Midpoint and vertex dots follow the real path, retaining the approved hollow handle style.
pub(super) fn paint_segment_handles(
    painter: &egui::Painter,
    view: View,
    points: &[Point],
    color: Color32,
) {
    let project = |point: Point| view.project(point);
    // Draw UI dots in logical screen points rather than magnifying them with canvas ink.
    let stroke = egui::Stroke::new(1., color);
    let fill = Color32::from_gray(if color.r() > 128 { 23 } else { 255 });
    // Draw small midpoints first, then actual vertices so they remain visually distinct.
    for pair in points.windows(2) {
        let pos = project(pair[0].midpoint(pair[1]));
        if pos.is_finite() {
            painter.circle(pos, 3., fill, stroke);
        }
    }
    for point in points {
        let pos = project(*point);
        if pos.is_finite() {
            painter.circle(pos, transform::HANDLE_RADIUS as f32, fill, stroke);
        }
    }
}

/// Convert shared canvas geometry to rotated logical screen positions.
fn screen_point(shape: Shape, view: View, p: Point) -> Pos2 {
    let point = transform::rotate_point(p, shape.bounds.center(), shape.angle);
    view.project(point)
}

/// A four-corner textured quad is enough to update the entire image transform on the GPU.
fn image_mesh(shape: Shape, view: impl Into<View>, texture: egui::TextureId) -> egui::Mesh {
    let view = view.into();
    let b = shape.bounds;
    let corners = [
        (Point::new(b.x0, b.y0), Pos2::new(0., 0.)),
        (Point::new(b.x1, b.y0), Pos2::new(1., 0.)),
        (Point::new(b.x1, b.y1), Pos2::new(1., 1.)),
        (Point::new(b.x0, b.y1), Pos2::new(0., 1.)),
    ];
    let mut mesh = egui::Mesh::with_texture(texture);
    mesh.vertices
        .extend(corners.map(|(point, uv)| egui::epaint::Vertex {
            pos: screen_point(shape, view, point),
            uv,
            color: Color32::WHITE,
        }));
    // A texture must never be submitted with nonfinite screen coordinates.
    // Empty the unrepresentable quad without touching the saved image asset.
    if mesh.vertices.iter().any(|vertex| !vertex.pos.is_finite()) {
        mesh.vertices.clear();
    } else {
        mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    }
    mesh
}

/// Apply image opacity to a GPU quad without rewriting its source pixels.
fn tinted_image_mesh(
    shape: Shape,
    view: View,
    texture: egui::TextureId,
    opacity: f32,
) -> egui::Mesh {
    let mut mesh = image_mesh(shape, view, texture);
    for vertex in &mut mesh.vertices {
        vertex.color = Color32::WHITE.gamma_multiply(opacity);
    }
    mesh
}

/// Reproduce the shared selection geometry with vector drawing rather than rasterizing the canvas.
pub(super) fn paint_handles(
    painter: &egui::Painter,
    shape: Shape,
    view: View,
    color: Color32,
    style: ObjectStyle,
) {
    // Convert the fixed screen padding and rotated square handle dimensions back to world units.
    let metrics = view.selection_metrics().with_ink(shape.kind, style);
    let b = metrics.selection_bounds(shape.bounds);
    let project = |p| screen_point(shape, view, p);
    let stroke = egui::Stroke::new(1., color);
    let fill = Color32::from_gray(if color.r() > 128 { 23 } else { 255 });
    let outline = [
        Point::new(b.x0, b.y0),
        Point::new(b.x1, b.y0),
        Point::new(b.x1, b.y1),
        Point::new(b.x0, b.y1),
    ];
    let mut outline = outline.into_iter().map(project).collect::<Vec<_>>();
    outline.dedup();
    if outline.len() >= 3 && outline.iter().all(|p| p.is_finite()) {
        painter.add(egui::Shape::closed_line(outline, stroke));
    }
    let radius = metrics.world_size(transform::HANDLE_RADIUS);
    for corner in transform::Corner::ALL {
        let p = metrics.corner_handle(shape.bounds, corner);
        // Generate the same rounded square shape in rotated local coordinates.
        let b = CanvasRect::new(p.x - radius, p.y - radius, p.x + radius, p.y + radius);
        let q = metrics.world_size(1.5);
        let mut points = Vec::with_capacity(16);
        for (center, start) in [
            (Point::new(b.x1 - q, b.y0 + q), -std::f64::consts::FRAC_PI_2),
            (Point::new(b.x1 - q, b.y1 - q), 0.),
            (Point::new(b.x0 + q, b.y1 - q), std::f64::consts::FRAC_PI_2),
            (Point::new(b.x0 + q, b.y0 + q), std::f64::consts::PI),
        ] {
            for i in 0..=3 {
                let angle = start + std::f64::consts::FRAC_PI_2 * f64::from(i) / 3.;
                points.push(project(Point::new(
                    center.x + q * angle.cos(),
                    center.y + q * angle.sin(),
                )));
            }
        }
        points.dedup();
        if points.len() >= 3 && points.iter().all(|p| p.is_finite()) {
            painter.add(egui::Shape::convex_polygon(points, fill, stroke));
        }
    }
    // The same unconnected rotation dot follows the object angle.
    let rotation = project(metrics.rotation_handle(shape.bounds));
    if rotation.is_finite() {
        painter.circle(rotation, transform::HANDLE_RADIUS as f32, fill, stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Transparent fill-free paths must emit no vector primitives, even when
    /// their geometry collapses at a distant zoom level.
    #[test]
    fn invisible_geometry_emits_no_canvas_primitives() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::Vec2::new(800., 600.));
        let style = ObjectStyle {
            stroke: Some([0, 0, 0, 0]),
            ..Default::default()
        };
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let painter = ui.painter();
                let shape = Shape {
                    id: 1,
                    kind: ShapeKind::Rectangle,
                    bounds: CanvasRect::new(100., 100., 100.0001, 105.),
                    angle: 0.,
                };
                paint_area_styled(painter, screen.into(), shape, Color32::BLACK, style);
                paint_pen_styled(
                    painter,
                    screen.into(),
                    [Point::new(10., 10.), Point::new(20., 30.)].into_iter(),
                    Color32::BLACK,
                    style,
                );
                paint_segment_styled(
                    painter,
                    screen.into(),
                    ShapeKind::Arrow,
                    &[Point::new(10., 10.), Point::new(20., 30.)],
                    Color32::BLACK,
                    style,
                );
            },
        );
        out.textures_delta.clear();
        assert!(
            !out.shapes
                .iter()
                .any(|s| matches!(s.shape, egui::Shape::Path(_) | egui::Shape::Circle(_))),
            "invisible object emitted geometry"
        );
    }
    use drawcraft_scene::{ImageAsset, ShapeKind};

    /// The live painter submits the same ellipse trace points as shared world geometry.
    #[test]
    fn live_ellipse_sketch_matches_shared_paths() {
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let view = View::from(screen);
        let shape = Shape {
            id: 7,
            kind: ShapeKind::Circle,
            bounds: CanvasRect::new(100., 100., 500., 300.),
            angle: 0.2,
        };
        for roughness in [Roughness::Artist, Roughness::Cartoonist] {
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    paint_area_styled(
                        ui.painter(),
                        view,
                        shape,
                        Color32::BLACK,
                        ObjectStyle {
                            roughness,
                            ..Default::default()
                        },
                    );
                },
            );
            let rendered: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Path(path) => Some(&path.points),
                    _ => None,
                })
                .collect();
            let expected = ellipse_sketch_paths(shape, roughness);
            assert_eq!(rendered.len(), expected.len());
            for (actual, trace) in rendered.iter().zip(expected) {
                // Include rotation in the comparison; no texture is needed for these vector paths.
                let expected: Vec<_> = trace
                    .into_iter()
                    .map(|p| screen_point(shape, view, p))
                    .collect();
                assert_eq!(**actual, expected);
            }
            output.textures_delta.clear();
        }
    }

    /// Compare the actual vector primitives, not just calculated handle metrics, at three zooms.
    #[test]
    fn selection_dots_and_corner_squares_remain_screen_sized() {
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1800., 1200.));
        let shape = Shape {
            id: 1,
            kind: ShapeKind::Rectangle,
            bounds: CanvasRect::new(20., 20., 180., 140.),
            angle: 0.,
        };
        let points = [Point::new(220., 20.), Point::new(320., 60.)];
        for zoom in [0.25, 1., 5.] {
            let cam = super::super::canvas_view::Camera {
                origin: Point::ZERO,
                zoom,
            };
            let view = cam.view(screen);
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    paint_handles(
                        ui.painter(),
                        shape,
                        view,
                        Color32::BLACK,
                        ObjectStyle::default(),
                    );
                    paint_segment_handles(ui.painter(), view, &points, Color32::BLACK);
                },
            );
            // Compare the actual projected selection path to the visible stroke edge.
            // The gap grows with zoom, while the corner and rotation dots stay fixed.
            let outline = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Path(p) if p.closed && p.fill == Color32::TRANSPARENT => {
                        Some(Rect::from_points(&p.points))
                    }
                    _ => None,
                })
                .expect("selection outline");
            let ink_left = view.project(shape.bounds.origin()).x
                - view.length(ObjectStyle::default().width) / 2.;
            let expected = (transform::SELECTION_PADDING as f32 * zoom)
                .max(transform::MIN_SELECTION_GAP as f32);
            assert!((ink_left - outline.min.x - expected).abs() < 0.001);
            let circles: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Circle(c) => Some(c),
                    _ => None,
                })
                .collect();
            // Rotation, midpoint and two endpoints are all fixed-size screen circles.
            assert_eq!(circles.len(), 4);
            assert_eq!(
                circles.iter().map(|c| c.radius).collect::<Vec<_>>(),
                vec![4., 3., 4., 4.]
            );
            assert!(circles.iter().all(|c| c.stroke.width == 1.));
            let squares: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Path(p) if p.fill != Color32::TRANSPARENT => Some(p),
                    _ => None,
                })
                .collect();
            assert_eq!(squares.len(), 4);
            for square in squares {
                let bounds = Rect::from_points(&square.points);
                assert!(
                    (bounds.width() - 8.).abs() < 0.001 && (bounds.height() - 8.).abs() < 0.001
                );
                assert_eq!(square.stroke.width, 1.);
            }
            // Headless primitive inspection does not upload the font atlas.
            output.textures_delta.clear();
        }
    }

    /// Growing beyond raster overscan needs new pixels, not new texture IDs.
    #[test]
    fn surrounding_layers_reuse_texture_handles_when_viewport_grows() {
        let ctx = egui::Context::default();
        let mut engine = Engine::default();
        for (start, end) in [
            (Point::new(20., 20.), Point::new(80., 80.)),
            (Point::new(100., 100.), Point::new(200., 160.)),
            (Point::new(160., 120.), Point::new(230., 190.)),
        ] {
            engine.begin_shape(ShapeKind::Rectangle, start);
            engine.update_shape(end);
            engine.finish_shape().unwrap();
        }
        let selected = engine.scene().shapes()[1];
        let mut overlay = InteractionOverlay::default();
        let mut previous: Option<([egui::TextureId; 2], [usize; 2])> = None;
        for (w, h) in [(400., 300.), (1100., 900.)] {
            let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(w, h));
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    max_texture_side: Some(2048),
                    ..Default::default()
                },
                |ui| overlay.paint(ui, screen, Color32::BLACK, &engine, selected),
            );
            let updated: Vec<_> = out.textures_delta.set.keys().copied().collect();
            let freed = out.textures_delta.free.clone();
            out.textures_delta.clear();
            let below = overlay.below.as_ref().unwrap();
            let above = overlay.above.as_ref().unwrap();
            let ids = [below.id(), above.id()];
            let size = below.resolution();
            let uploaded = ids.iter().all(|id| updated.contains(id));
            assert!(uploaded);
            assert_eq!(size, above.resolution());
            if let Some((old_ids, old_size)) = previous {
                assert_ne!(size, old_size, "test must exceed cached region");
                assert_eq!(ids, old_ids, "changed pixels should not discard handles");
                assert!(old_ids.iter().all(|id| !freed.contains(id)));
            }
            previous = Some((ids, size));
        }
    }

    /// A selected image keeps the same texture and cached scene layers throughout live movement.
    #[test]
    fn image_drag_reuses_gpu_textures() {
        let ctx = egui::Context::default();
        let mut engine = Engine::default();
        let mut overlay = InteractionOverlay::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        // Add an earlier shape so a real surrounding layer must be cached too.
        engine.begin_shape(ShapeKind::Rectangle, Point::new(20., 20.));
        engine.update_shape(Point::new(80., 80.));
        engine.finish_shape().unwrap();
        let image = engine
            .add_image(
                ImageAsset::from_rgba(2, 2, vec![255; 16]).unwrap(),
                CanvasRect::new(100., 100., 300., 200.),
            )
            .unwrap();
        let paint = |overlay: &mut InteractionOverlay, engine: &Engine, shape: Shape| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| overlay.paint(ui, screen, Color32::BLACK, engine, shape),
            );
            let uploads = output.textures_delta.set.len();
            // No GPU surface exists in this test; explicitly discard the queued texture changes.
            output.textures_delta.clear();
            uploads
        };
        assert!(paint(&mut overlay, &engine, image) >= 2);
        let first_texture = overlay.image.as_ref().unwrap().1.id();
        let first_layer = overlay.below.as_ref().unwrap().id();
        let key = overlay.key;
        engine.begin_selection(image.bounds.center());
        for offset in 1..=100 {
            engine.update_selection_drag(Point::new(200. + f64::from(offset), 150.));
            let shape = engine.scene().shapes()[1];
            assert_eq!(
                paint(&mut overlay, &engine, shape),
                0,
                "no full-canvas or image uploads during drag"
            );
            assert_eq!(overlay.image.as_ref().unwrap().1.id(), first_texture);
            assert_eq!(overlay.below.as_ref().unwrap().id(), first_layer);
            assert!(overlay.key == key);
        }
        engine.finish_selection_drag();
    }

    /// All ordinary selected objects reuse stationary textures for a hundred move events.
    #[test]
    fn normal_object_drags_do_not_upload_canvas() {
        for kind in [
            ShapeKind::Rectangle,
            ShapeKind::Triangle,
            ShapeKind::Circle,
            ShapeKind::Pen,
            ShapeKind::Text,
            ShapeKind::Table,
        ] {
            let ctx = egui::Context::default();
            let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
            let mut engine = Engine::default();
            engine.begin_shape(ShapeKind::Rectangle, Point::new(15., 15.));
            engine.update_shape(Point::new(70., 70.));
            engine.finish_shape().unwrap();
            let bounds = CanvasRect::new(100., 100., 300., 240.);
            let shape = match kind {
                ShapeKind::Text => engine.add_text("Editable text".into(), bounds).unwrap(),
                ShapeKind::Table => engine.add_table(2, 2, bounds).unwrap(),
                _ => {
                    engine.begin_shape(kind, Point::new(100., 100.));
                    engine.update_shape(Point::new(300., 240.));
                    engine.finish_shape().unwrap()
                }
            };
            let anchor = if kind == ShapeKind::Table {
                Point::new(150., 135.)
            } else {
                shape.bounds.center()
            };
            engine.begin_selection(anchor);
            assert_eq!(engine.selected(), Some(shape.id));
            let mut overlay = InteractionOverlay::default();
            let paint = |overlay: &mut InteractionOverlay, engine: &Engine, shape: Shape| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ui| overlay.paint(ui, screen, Color32::BLACK, engine, shape),
                );
                let uploads = output.textures_delta.set.len();
                output.textures_delta.clear();
                uploads
            };
            assert!(paint(&mut overlay, &engine, shape) > 0);
            let key = overlay.key;
            let layer = overlay.below.as_ref().unwrap().id();
            for step in 1..=100 {
                engine.update_selection_with_table(
                    Point::new(anchor.x + f64::from(step), anchor.y + f64::from(step) / 2.),
                    drawcraft_render::measure_text,
                );
                let moved = engine.scene().shapes()[1];
                assert_eq!(
                    paint(&mut overlay, &engine, moved),
                    0,
                    "{kind:?} move must not upload textures"
                );
                assert!(overlay.key == key);
                assert_eq!(overlay.below.as_ref().unwrap().id(), layer);
            }
            engine.finish_selection_drag();
            assert_ne!(engine.scene().shapes()[1].bounds, shape.bounds);
        }
    }

    /// A selected path between lower and upper objects must remain sandwiched
    /// between the same cached layers throughout drag and cancel, then free them.
    #[test]
    fn selected_path_layer_order_and_lifetime() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(70., 70.));
        engine.update_shape(Point::new(220., 220.));
        engine.finish_shape().unwrap();
        engine.begin_shape(ShapeKind::Line, Point::new(90., 100.));
        engine.update_shape(Point::new(300., 100.));
        let original = engine.finish_shape().unwrap();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(200., 70.));
        engine.update_shape(Point::new(280., 150.));
        engine.finish_shape().unwrap();
        engine.begin_selection(Point::new(120., 100.));
        assert_eq!(engine.selected(), Some(original.id));
        let mut overlay = InteractionOverlay::default();
        let paint = |overlay: &mut InteractionOverlay, engine: &Engine| {
            let selected = engine.scene().shapes()[1];
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| overlay.paint(ui, screen, Color32::BLACK, engine, selected),
            );
            let below = overlay.below.as_ref().unwrap().id();
            let above = overlay.above.as_ref().unwrap().id();
            let positions = out.shapes.iter().map(|s| &s.shape).collect::<Vec<_>>();
            let lower = positions
                .iter()
                .position(|s| matches!(s, egui::Shape::Mesh(m) if m.texture_id == below));
            let path = positions
                .iter()
                .position(|s| matches!(s, egui::Shape::Path(p) if p.points.len() == 2));
            let upper = positions
                .iter()
                .position(|s| matches!(s, egui::Shape::Mesh(m) if m.texture_id == above));
            let uploads = out.textures_delta.set.len();
            let ordered = lower
                .zip(path)
                .zip(upper)
                .is_some_and(|((l, p), u)| l < p && p < u);
            out.textures_delta.clear();
            assert!(
                ordered,
                "selected path must remain between its lower and upper layers"
            );
            (below, above, uploads)
        };
        let (below, above, uploads) = paint(&mut overlay, &engine);
        assert!(uploads >= 2);
        for offset in 1..=20 {
            engine.update_move(Point::new(120. + f64::from(offset), 100.));
            assert_eq!(paint(&mut overlay, &engine), (below, above, 0));
        }
        engine.cancel_selection_drag();
        assert_eq!(engine.scene().shapes()[1], original);
        assert_eq!(paint(&mut overlay, &engine), (below, above, 0));
        engine.clear_selection();
        overlay.clear();
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        let freed = out.textures_delta.free.clone();
        out.textures_delta.clear();
        assert!(freed.contains(&below) && freed.contains(&above));
    }

    /// A mixed scene's selected math text uses its local preview texture.
    /// Neighboring layer identities and pixels stay unchanged during color drags.
    #[test]
    fn selected_math_color_preview_only_updates_local_texture() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut scene = drawcraft_scene::Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, CanvasRect::new(20., 20., 80., 80.))
            .unwrap();
        let text = "Text $V=IR$";
        let (w, h) = drawcraft_render::measure_styled_text(text, None, Default::default());
        let shape = scene
            .add_text(
                text.into(),
                CanvasRect::from_origin_size(Point::new(100., 100.), (w, h)),
            )
            .unwrap();
        scene
            .add_shape(
                ShapeKind::Rectangle,
                CanvasRect::new(300., 150., 380., 250.),
            )
            .unwrap();
        let original = scene.clone();
        let mut engine = Engine::default();
        engine.open_scene(scene).unwrap();
        let mut overlay = InteractionOverlay::default();
        let paint = |overlay: &mut InteractionOverlay| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| overlay.paint(ui, screen, Color32::BLACK, &engine, shape),
            )
        };
        let mut out = paint(&mut overlay);
        out.textures_delta.clear();
        let ids = [
            overlay.below.as_ref().unwrap().id(),
            overlay.above.as_ref().unwrap().id(),
            overlay.content.as_ref().unwrap().texture.id(),
        ];
        for rgba in [[255, 0, 0, 255], [0, 0, 255, 128]] {
            let style = ObjectStyle {
                stroke: Some(rgba),
                ..Default::default()
            };
            overlay.preview_style = Some(style);
            let mut out = paint(&mut overlay);
            let updated: Vec<_> = out.textures_delta.set.keys().copied().collect();
            let uploaded = out
                .textures_delta
                .set
                .get(&ids[2])
                .and_then(|d| d.last())
                .map(|d| d.image.clone());
            let freed = out.textures_delta.free.clone();
            out.textures_delta.clear();
            assert_eq!(
                updated,
                vec![ids[2]],
                "only selected local texture may upload"
            );
            assert!(freed.is_empty());
            assert_eq!(overlay.below.as_ref().unwrap().id(), ids[0]);
            assert_eq!(overlay.above.as_ref().unwrap().id(), ids[1]);
            let egui::ImageData::Color(actual) = uploaded.unwrap();
            let (expected, _) = drawcraft_render::render_local_content_styled(
                engine.scene(),
                shape,
                style,
                1.,
                Color32::BLACK.to_array(),
                2048,
            )
            .unwrap();
            assert_eq!(
                *actual,
                egui::ColorImage::from_rgba_premultiplied(
                    [expected.width() as usize, expected.height() as usize],
                    expected.data()
                )
            );
            assert_eq!(engine.scene(), &original);
        }
    }

    /// After release, selected wrapped text must use the same shaped raster as
    /// saved content instead of laying Parley line ranges out with a second font.
    #[test]
    fn settled_wrapped_text_uses_shared_renderer() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut scene = drawcraft_scene::Scene::default();
        let text = "Hello తెలుగు wide Unicode text";
        let width = 75.;
        let (_, height) = drawcraft_render::measure_reflow_text(text, Some(width));
        let shape = scene
            .add_text(
                text.into(),
                CanvasRect::from_origin_size(Point::new(100., 100.), (width, height)),
            )
            .unwrap();
        assert!(scene.set_text_wrap(shape.id, true));
        let mut engine = Engine::default();
        engine.open_scene(scene).unwrap();
        engine.begin_selection(shape.bounds.center());
        engine.finish_selection_drag();
        assert_eq!(engine.selected(), Some(shape.id));
        let mut overlay = InteractionOverlay::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                overlay.paint(ui, screen, Color32::BLACK, &engine, shape);
            },
        );
        let texture = overlay.content.as_ref().map(|c| c.texture.id());
        let uploaded = texture
            .and_then(|tex| out.textures_delta.set.get(&tex))
            .and_then(|updates| updates.last())
            .map(|d| d.image.clone());
        out.textures_delta.clear();
        let actual = uploaded.expect("settled wrapped text needs the shared raster");
        let (expected, _) = drawcraft_render::render_local_content(
            engine.scene(),
            shape,
            1.,
            Color32::BLACK.to_array(),
            2048,
        )
        .unwrap();
        let egui::ImageData::Color(actual) = actual;
        assert_eq!(
            *actual,
            egui::ColorImage::from_rgba_premultiplied(
                [expected.width() as usize, expected.height() as usize],
                expected.data()
            )
        );
    }

    /// Active resize of a complex-script paragraph must keep the shared
    /// shaped glyphs rather than switch to incompatible native line galleys.
    #[test]
    fn complex_text_resize_preserves_shared_glyph_raster() {
        let ctx = egui::Context::default();
        crate::configure_fonts(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut engine = Engine::default();
        let text = "Telugu తెలుగు పదాలు".repeat(4);
        let (w, h) = drawcraft_render::text_size(&text);
        let original = engine
            .add_text(
                text,
                CanvasRect::from_origin_size(Point::new(100., 100.), (w, h)),
            )
            .unwrap();
        let outline = transform::selection_bounds(original.bounds);
        let anchor = Point::new(outline.x1, outline.center().y);
        engine.begin_selection(anchor);
        let mut overlay = InteractionOverlay::default();
        let mut prior = None;
        for width in [120., 170.] {
            engine.update_selection_with_table(
                Point::new(anchor.x + width - w, anchor.y),
                drawcraft_render::measure_reflow_text,
            );
            assert!(engine.is_text_resizing());
            let shape = engine.scene().shapes()[0];
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| overlay.paint(ui, screen, Color32::BLACK, &engine, shape),
            );
            let texture = overlay.content.as_ref().map(|content| content.texture.id());
            let uploaded = texture
                .and_then(|id| out.textures_delta.set.get(&id))
                .and_then(|d| d.last())
                .map(|d| d.image.clone());
            out.textures_delta.clear();
            let texture = texture.expect("complex text requires shared local raster during resize");
            let egui::ImageData::Color(actual) = uploaded.unwrap();
            let (expected, _) = drawcraft_render::render_local_content(
                engine.scene(),
                shape,
                1.,
                Color32::BLACK.to_array(),
                2048,
            )
            .unwrap();
            assert_eq!(
                *actual,
                egui::ColorImage::from_rgba_premultiplied(
                    [expected.width() as usize, expected.height() as usize],
                    expected.data()
                )
            );
            if let Some(old) = prior {
                assert_eq!(texture, old);
            }
            prior = Some(texture);
        }
    }

    /// Long wrapped paragraphs reflow through GPU font galleys, without any paragraph raster.
    #[test]
    fn text_resize_uses_cached_layers_and_no_paragraph_texture() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(15., 15.));
        engine.update_shape(Point::new(70., 70.));
        engine.finish_shape().unwrap();
        let text = "A long test paragraph with words and Unicode αβ. ".repeat(45) + "Price $5";
        let (w, h) = drawcraft_render::text_size(&text);
        let original = engine
            .add_text(
                text,
                CanvasRect::from_origin_size(Point::new(100., 100.), (w, h)),
            )
            .unwrap();
        let outline = transform::selection_bounds(original.bounds);
        let anchor = Point::new(outline.x1, outline.center().y);
        engine.begin_selection(anchor);
        let mut overlay = InteractionOverlay::default();
        let start = std::time::Instant::now();
        let mut layer = None;
        for step in 0..60 {
            let width = 150. + step as f64 * 7.;
            engine.update_selection_with_table(
                Point::new(anchor.x + width - w, anchor.y),
                drawcraft_render::measure_reflow_text,
            );
            let shape = engine.scene().shapes()[1];
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| overlay.paint(ui, screen, Color32::BLACK, &engine, shape),
            );
            out.textures_delta.clear();
            assert!(engine.scene().text_wraps(shape.id));
            assert!(
                overlay.content.is_none(),
                "wrapped text must not create a local bitmap"
            );
            let id = overlay.below.as_ref().unwrap().id();
            if let Some(old) = layer {
                assert_eq!(id, old);
            }
            layer = Some(id);
        }
        eprintln!("60 long text resize/paint frames: {:?}", start.elapsed());
        engine.finish_selection_drag();
    }

    /// Resizing math content must update the existing local texture, not allocate
    /// a fresh texture identity on every pointer sample.
    #[test]
    fn math_resize_retains_local_texture_identity() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut engine = Engine::default();
        let text = r"Math $\frac{1}{2}$ with more text".to_owned();
        let (w, h) = drawcraft_render::text_size(&text);
        let original = engine
            .add_text(
                text,
                CanvasRect::from_origin_size(Point::new(100., 100.), (w, h)),
            )
            .unwrap();
        let outline = transform::selection_bounds(original.bounds);
        let anchor = Point::new(outline.x1, outline.center().y);
        engine.begin_selection(anchor);
        let mut overlay = InteractionOverlay::default();
        let mut previous = None;
        for width in [120., 150., 180.] {
            engine.update_selection_with_table(
                Point::new(anchor.x + width - w, anchor.y),
                drawcraft_render::measure_reflow_text,
            );
            let shape = engine.scene().shapes()[0];
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| overlay.paint(ui, screen, Color32::BLACK, &engine, shape),
            );
            let id = overlay.content.as_ref().unwrap().texture.id();
            let uploaded = out
                .textures_delta
                .set
                .iter()
                .any(|(texture, _)| *texture == id);
            let freed = out.textures_delta.free.clone();
            out.textures_delta.clear();
            // Each changed layout still needs pixels, but must reuse its texture.
            assert!(uploaded);
            if let Some(old) = previous {
                assert_eq!(id, old);
                assert!(!freed.contains(&old));
            }
            previous = Some(id);
        }
        engine.finish_selection_drag();
    }

    /// Selecting a valid high-resolution image on a small texture backend must
    /// downsample only the preview and retain source pixels.
    #[test]
    fn large_image_preview_fits_backend() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut engine = Engine::default();
        let asset =
            drawcraft_scene::ImageAsset::from_rgba(3000, 2, vec![255; 3000 * 2 * 4]).unwrap();
        let shape = engine
            .add_image(asset.clone(), CanvasRect::new(10., 10., 610., 110.))
            .unwrap();
        let mut overlay = InteractionOverlay::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                max_texture_side: Some(2048),
                ..Default::default()
            },
            |ui| {
                overlay.paint(ui, screen, Color32::BLACK, &engine, shape);
            },
        );
        out.textures_delta.clear();
        assert!(overlay.image.as_ref().unwrap().1.resolution()[0] <= 2048);
        let texture_id = overlay.image.as_ref().unwrap().1.id();
        // A more capable graphics backend must recover the original pixels,
        // not keep the reduced image indefinitely while it remains selected.
        for (index, limit) in [4096, 1024, 4096, 4096].into_iter().enumerate() {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    max_texture_side: Some(limit),
                    ..Default::default()
                },
                |ui| overlay.paint(ui, screen, Color32::BLACK, &engine, shape),
            );
            let uploaded = out.textures_delta.set.contains_key(&texture_id);
            out.textures_delta.clear();
            let image = &overlay.image.as_ref().unwrap().1;
            assert_eq!(image.resolution()[0], 3000_usize.min(limit));
            assert_eq!(image.id(), texture_id, "reuse the selected image handle");
            assert_eq!(
                uploaded,
                index < 3,
                "only upload when effective size changes"
            );
        }
        // Navigation uses the same bounded preview path, without touching source data.
        let mut navigation = NavigationOverlay::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                max_texture_side: Some(2048),
                ..Default::default()
            },
            |ui| navigation.paint(ui, screen.into(), Color32::BLACK, &engine),
        );
        out.textures_delta.clear();
        assert!(
            navigation
                .textures
                .get(&shape.id)
                .unwrap()
                .texture
                .resolution()
                .iter()
                .all(|n| *n <= 2048)
        );
        assert_eq!(engine.scene().image(shape.id), Some(&asset));
    }

    /// The text/table raster must use the reported backend limit as well.
    #[test]
    fn large_text_preview_fits_backend() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut engine = Engine::default();
        let shape = engine
            .add_text("Wide text".into(), CanvasRect::new(10., 10., 3010., 110.))
            .unwrap();
        let mut overlay = InteractionOverlay::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                max_texture_side: Some(2048),
                ..Default::default()
            },
            |ui| {
                overlay.paint(ui, screen, Color32::BLACK, &engine, shape);
            },
        );
        out.textures_delta.clear();
        assert!(overlay.content.as_ref().unwrap().texture.resolution()[0] <= 2048);
        // Navigation uses the same bounded preview path, without touching source data.
        let mut navigation = NavigationOverlay::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                max_texture_side: Some(2048),
                ..Default::default()
            },
            |ui| navigation.paint(ui, screen.into(), Color32::BLACK, &engine),
        );
        out.textures_delta.clear();
        assert!(
            navigation
                .textures
                .get(&shape.id)
                .unwrap()
                .texture
                .resolution()
                .iter()
                .all(|n| *n <= 2048)
        );
        assert_eq!(engine.scene().shapes()[0], shape);
    }

    /// Mixed erase previews preserve the image's existing opacity multiplied
    /// by the fade, and newly marked text gets only a local faded raster.
    #[test]
    fn mixed_erase_preview_preserves_fade_and_cancels_without_document_change() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let view = View::from(screen);
        let mut scene = drawcraft_scene::Scene::default();
        let image = scene
            .add_image(
                ImageAsset::from_rgba(4, 4, vec![255; 64]).unwrap(),
                CanvasRect::new(100., 100., 200., 200.),
            )
            .unwrap();
        let text = scene
            .add_text(
                "Note $V=IR$".into(),
                CanvasRect::new(300., 100., 450., 150.),
            )
            .unwrap();
        scene.set_style(
            image.id,
            ObjectStyle {
                opacity: 50,
                ..Default::default()
            },
        );
        let original_style = ObjectStyle {
            stroke: Some([200, 30, 60, 255]),
            opacity: 70,
            ..Default::default()
        };
        scene.set_style(text.id, original_style);
        let mut engine = Engine::default();
        engine.open_scene(scene.clone()).unwrap();
        let mut overlay = NavigationOverlay::default();
        let paint = |engine: &Engine, overlay: &mut NavigationOverlay| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| overlay.paint(ui, view, Color32::BLACK, engine),
            )
        };
        engine.begin_erase(Point::new(150., 150.));
        let mut out = paint(&engine, &mut overlay);
        let image_id = overlay.textures[&image.id].texture.id();
        let text_id = overlay.textures[&text.id].texture.id();
        let expected_opacity = Color32::WHITE.gamma_multiply(0.15);
        let actual_tint = out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == image_id && mesh.vertices.iter().all(|v| v.color == expected_opacity)));
        out.textures_delta.clear();
        assert!(
            actual_tint,
            "50 percent image opacity multiplied by 30 percent fade"
        );
        engine.pause_erase();
        engine.erase_to(Point::new(350., 125.));
        let mut out = paint(&engine, &mut overlay);
        let updates: Vec<_> = out.textures_delta.set.keys().copied().collect();
        let actual = out
            .textures_delta
            .set
            .get(&text_id)
            .and_then(|d| d.last())
            .map(|d| d.image.clone());
        out.textures_delta.clear();
        assert_eq!(updates, vec![text_id]);
        let faded_style = ObjectStyle {
            stroke: Some(original_style.ink(Color32::BLACK.to_srgba_unmultiplied(), 0.3)),
            fill: original_style.background(0.3),
            opacity: 100,
            ..original_style
        };
        let (expected, _) = drawcraft_render::render_local_content_styled(
            engine.scene(),
            text,
            faded_style,
            1.5,
            Color32::BLACK.to_array(),
            2048,
        )
        .unwrap();
        let egui::ImageData::Color(actual) = actual.unwrap();
        assert_eq!(
            *actual,
            egui::ColorImage::from_rgba_premultiplied(
                [expected.width() as usize, expected.height() as usize],
                expected.data()
            )
        );
        engine.cancel_erase();
        assert_eq!(engine.scene(), &scene);
        assert!(engine.erase_marks().is_empty());
        assert!(engine.erase_preview_revision().is_none());
        assert!(!engine.can_undo());
        let mut out = paint(&engine, &mut overlay);
        let image_id = overlay.textures[&image.id].texture.id();
        let restored_tint = out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == image_id && mesh.vertices.iter().all(|v| v.color == Color32::WHITE.gamma_multiply(0.5))));
        out.textures_delta.clear();
        assert!(restored_tint);
    }

    /// Moving a window between display densities during navigation must refresh
    /// the text raster, without reallocating it on unchanged frames.
    #[test]
    fn navigation_content_follows_display_density() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut engine = Engine::default();
        let shape = engine
            .add_text("Density test".into(), CanvasRect::new(10., 10., 200., 50.))
            .unwrap();
        let mut overlay = NavigationOverlay::default();
        let mut paint = |dpi| {
            let mut input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(dpi);
            let mut out = ctx.run_ui(input, |ui| {
                assert_eq!(ui.ctx().pixels_per_point(), dpi);
                overlay.paint(ui, screen.into(), Color32::BLACK, &engine);
            });
            let texture = &overlay.textures.get(&shape.id).unwrap().texture;
            let id = texture.id();
            let size = texture.resolution();
            let uploaded = out.textures_delta.set.iter().any(|(tex, _)| *tex == id);
            out.textures_delta.clear();
            (id, size, uploaded)
        };
        let first = paint(1.);
        assert!(first.2);
        let unchanged = paint(1.);
        assert_eq!(unchanged.0, first.0);
        assert!(!unchanged.2);
        let higher = paint(2.);
        assert!(higher.1[0] > first.1[0]);
        assert!(higher.2);
        let stable = paint(2.);
        assert_eq!(stable.0, higher.0);
        assert!(!stable.2);
    }

    #[test]
    fn navigation_retains_unrelated_textures_and_invalidates_content() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut engine = Engine::default();
        let a = engine
            .add_text("first".into(), CanvasRect::new(10., 10., 150., 50.))
            .unwrap();
        let b = engine
            .add_text("second".into(), CanvasRect::new(200., 10., 350., 50.))
            .unwrap();
        let mut overlay = NavigationOverlay::default();
        let paint = |overlay: &mut NavigationOverlay, engine: &Engine| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    overlay.paint(ui, screen.into(), Color32::BLACK, engine);
                },
            );
            let uploads = out.textures_delta.set.keys().copied().collect::<Vec<_>>();
            out.textures_delta.clear();
            uploads
        };
        paint(&mut overlay, &engine);
        let first = overlay.textures[&a.id].texture.id();
        let second = overlay.textures[&b.id].texture.id();
        overlay.leave();
        assert!(engine.edit_text(a.id, "changed".into(), a.bounds));
        let uploads = paint(&mut overlay, &engine);
        assert!(uploads.contains(&first));
        assert!(!uploads.contains(&second));
        assert_eq!(overlay.textures[&b.id].texture.id(), second);
        overlay.leave();
        assert!(engine.delete_object(a.id));
        let uploads = paint(&mut overlay, &engine);
        assert!(!overlay.textures.contains_key(&a.id));
        assert!(!uploads.contains(&second));
    }

    /// Mesh corner positions and original texture coordinates match the shared rotation geometry.
    #[test]
    fn gpu_image_mesh_matches_rotated_bounds() {
        let shape = Shape {
            id: 1,
            kind: ShapeKind::Image,
            bounds: CanvasRect::new(10., 20., 50., 40.),
            angle: std::f64::consts::FRAC_PI_2,
        };
        let screen = Rect::from_min_size(Pos2::new(5., 10.), egui::vec2(600., 400.));
        let mesh = image_mesh(shape, screen, egui::TextureId::Managed(1));
        assert_eq!(mesh.vertices.len(), 4);
        assert_eq!(mesh.vertices[0].pos, Pos2::new(45., 20.));
        assert_eq!(mesh.vertices[0].uv, Pos2::ZERO);
        assert_eq!(mesh.vertices[2].uv, Pos2::new(1., 1.));
        assert_eq!(mesh.indices.len(), 6);
    }

    /// Reshaping a selected arrow above an imported image does not rebuild either static layer.
    #[test]
    fn selected_path_reshaping_reuses_layers() {
        let ctx = egui::Context::default();
        let mut engine = Engine::default();
        let mut overlay = InteractionOverlay::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        engine
            .add_image(
                ImageAsset::from_rgba(2, 2, vec![255; 16]).unwrap(),
                CanvasRect::new(20., 20., 300., 240.),
            )
            .unwrap();
        engine.begin_shape(ShapeKind::Arrow, Point::new(100., 100.));
        engine.update_shape(Point::new(500., 100.));
        let arrow = engine.finish_shape().unwrap();
        let draw = |overlay: &mut InteractionOverlay, engine: &Engine, shape: Shape| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| overlay.paint(ui, screen, Color32::BLACK, engine, shape),
            );
            let uploads = output.textures_delta.set.len();
            output.textures_delta.clear();
            uploads
        };
        assert!(draw(&mut overlay, &engine, arrow) > 0);
        let key = overlay.key;
        let layer = overlay.below.as_ref().unwrap().id();
        engine.begin_selection(Point::new(300., 100.));
        for offset in 1..=100 {
            engine.update_selection_drag(Point::new(300., 100. + f64::from(offset)));
            let shape = engine.scene().shapes()[1];
            assert_eq!(draw(&mut overlay, &engine, shape), 0);
            assert!(overlay.key == key);
            assert_eq!(overlay.below.as_ref().unwrap().id(), layer);
        }
        engine.finish_selection_drag();
        assert_eq!(
            engine
                .scene()
                .segment_points(engine.scene().shapes()[1])
                .len(),
            3
        );
    }
}

#[cfg(test)]
mod stability_mesh_tests {
    use super::*;

    /// Valid f64 geometry can still exceed f32 GPU projection. Never submit
    /// infinite image vertices, filled paths or off-screen selection handles.
    #[test]
    fn unrepresentable_screen_geometry_does_not_make_invalid_mesh() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let huge = Shape {
            id: 1,
            kind: ShapeKind::Rectangle,
            bounds: CanvasRect::new(-1e200, -1e200, 1e200, 1e200),
            angle: 0.,
        };
        let image = image_mesh(
            Shape {
                kind: ShapeKind::Image,
                ..huge
            },
            screen,
            egui::TextureId::Managed(0),
        );
        assert!(
            image.vertices.iter().all(|v| v.pos.is_finite()),
            "nonfinite image quad"
        );
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let style = ObjectStyle {
                    fill: Some([255, 0, 0, 255]),
                    ..Default::default()
                };
                paint_area_styled(ui.painter(), screen.into(), huge, Color32::BLACK, style);
                paint_handles(
                    ui.painter(),
                    huge,
                    screen.into(),
                    Color32::BLACK,
                    ObjectStyle::default(),
                );
                paint_segment_handles(
                    ui.painter(),
                    screen.into(),
                    &[Point::new(-1e200, 0.), Point::new(1e200, 0.)],
                    Color32::BLACK,
                );
                paint_area_styled(
                    ui.painter(),
                    screen.into(),
                    Shape {
                        bounds: CanvasRect::new(100., 100., 200., 200.),
                        ..huge
                    },
                    Color32::BLACK,
                    style,
                );
            },
        );
        out.textures_delta.clear();
        let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
        assert!(!primitives.is_empty());
        assert!(primitives.iter().all(|p| match &p.primitive {
            egui::epaint::Primitive::Mesh(mesh) => mesh.vertices.iter().all(|v| v.pos.is_finite()),
            _ => true,
        }));
    }

    /// Actual live translucency uses one bounded texture quad, and a rigid
    /// translation or color change must not upload fresh coverage pixels.
    #[test]
    fn translucent_arrow_mask_reuses_pixels_during_move_and_tint() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut masks = ArrowMasks::default();
        let points = [Point::new(20.1, 50.3), Point::new(100.4, 50.3)];
        let style = ObjectStyle {
            stroke: Some([0, 0, 255, 255]),
            width: 12.,
            opacity: 50,
            ..Default::default()
        };
        let mut frame = |points: &[Point], style: ObjectStyle| {
            let out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| assert!(masks.paint(ui, screen.into(), 1, points, style, Color32::BLACK)),
            );
            (out, masks.entries[&1].texture.id())
        };
        let (mut first, id) = frame(&points, style);
        let uploads = first
            .textures_delta
            .set
            .get(&id)
            .expect("first arrow mask upload");
        assert_eq!(uploads.len(), 1);
        let egui::ImageData::Color(image) = &uploads[0].image;
        assert!(image.resolution()[0] < 150 && image.resolution()[1] < 50);
        assert!(image.pixels().iter().any(|p| p.a() == 255));
        assert!(
            image
                .pixels()
                .iter()
                .all(|p| p.r() == p.a() && p.g() == p.a() && p.b() == p.a())
        );
        assert!(first.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh)
            if mesh.texture_id == id && mesh.vertices.iter().all(|v| v.color == rgba(style.ink([0,0,0,255],1.))))));
        first.textures_delta.clear();
        // Real pointer deltas are fractional; translating the points can change
        // low bits of their f64 differences without changing the f32 ink.
        let moved = points.map(|p| Point::new(p.x + 20.1, p.y + 15.2));
        let (mut translated, moved_id) = frame(&moved, style);
        assert_eq!(id, moved_id);
        let translated_upload = translated.textures_delta.set.contains_key(&id);
        translated.textures_delta.clear();
        assert!(!translated_upload);
        let tint = ObjectStyle {
            opacity: 30,
            ..style
        };
        let (mut recolored, tint_id) = frame(&moved, tint);
        assert_eq!(id, tint_id);
        assert!(!recolored.textures_delta.set.contains_key(&id));
        recolored.textures_delta.clear();
        let changed = [moved[0], Point::new(145., 80.)];
        let (mut resized, resized_id) = frame(&changed, tint);
        assert_eq!(id, resized_id);
        assert!(resized.textures_delta.set.contains_key(&id));
        resized.textures_delta.clear();
    }

    /// Valid thin world geometry can become a collinear closed polygon when
    /// projected into f32 screen coordinates; all submitted vertices stay finite.
    #[test]
    fn collapsed_projected_areas_have_finite_mesh() {
        for kind in [ShapeKind::Rectangle, ShapeKind::Triangle, ShapeKind::Circle] {
            let ctx = egui::Context::default();
            let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    paint_area_styled(
                        ui.painter(),
                        screen.into(),
                        Shape {
                            id: 1,
                            kind,
                            bounds: CanvasRect::new(100., 100., 100. + 1e-8, 200.),
                            angle: 0.,
                        },
                        Color32::BLACK,
                        ObjectStyle::default(),
                    );
                },
            );
            out.textures_delta.clear();
            let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
            assert!(
                !primitives.is_empty(),
                "{kind:?} retains visible collapsed outline"
            );
            assert!(
                primitives.iter().all(|p| match &p.primitive {
                    egui::epaint::Primitive::Mesh(mesh) =>
                        mesh.vertices.iter().all(|v| v.pos.is_finite()),
                    _ => true,
                }),
                "{kind:?} has invalid mesh vertices"
            );
        }
    }

    /// A frozen detached connector may have coincident endpoints. Its invisible
    /// head must not generate invalid vertices in the live GPU tessellation.
    #[test]
    fn collapsed_arrow_head_has_finite_mesh() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let point = Point::new(100., 100.);
                paint_segment(
                    ui.painter(),
                    screen.into(),
                    ShapeKind::Arrow,
                    &[point, point],
                    Color32::BLACK,
                );
                paint_segment(
                    ui.painter(),
                    screen.into(),
                    ShapeKind::Arrow,
                    &[Point::new(200., 200.), Point::new(300., 200.)],
                    Color32::BLACK,
                );
            },
        );
        out.textures_delta.clear();
        let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
        assert!(!primitives.is_empty(), "ordinary arrow remains visible");
        assert!(primitives.iter().all(|p| match &p.primitive {
            egui::epaint::Primitive::Mesh(mesh) => mesh.vertices.iter().all(|v| v.pos.is_finite()),
            _ => true,
        }));
    }

    /// Distinct world f64 samples can round to an identical projected f32 point.
    /// The screen path must not hand zero-length segments to egui's tessellator.
    #[test]
    fn projected_duplicate_path_has_no_nonfinite_mesh_vertices() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let same = Pos2::new(100., 100.);
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                styled_path(
                    ui.painter(),
                    vec![same, same, same],
                    egui::Stroke::new(2., Color32::BLACK),
                    LineStyle::Solid,
                );
                // A valid nonzero segment adjacent to repeated points remains visible.
                styled_path(
                    ui.painter(),
                    vec![same, same, Pos2::new(150., 120.), Pos2::new(150., 120.)],
                    egui::Stroke::new(2., Color32::BLACK),
                    LineStyle::Solid,
                );
            },
        );
        out.textures_delta.clear();
        let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
        assert!(!primitives.is_empty(), "valid segment must still render");
        assert!(primitives.iter().all(|p| {
            match &p.primitive {
                egui::epaint::Primitive::Mesh(mesh) => mesh
                    .vertices
                    .iter()
                    .all(|v| v.pos.x.is_finite() && v.pos.y.is_finite()),
                _ => true,
            }
        }));
    }
}
