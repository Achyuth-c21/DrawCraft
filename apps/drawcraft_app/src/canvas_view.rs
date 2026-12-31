//! Desktop viewport transforms: document geometry remains in world coordinates.
use drawcraft_scene::{Point, Rect as WorldRect};
use eframe::egui::{self, Pos2, Rect, Vec2};

/// Detect a sparse screen-space pointer segment that crosses a floating control.
/// Endpoints alone miss fast movements; the bounds reject parallel misses and
/// the two opposing rays limit the intersection to the actual finite segment.
pub(super) fn crosses_panel(from: Pos2, to: Pos2, occupied: &[Rect]) -> bool {
    if from == to || !from.is_finite() || !to.is_finite() {
        return false;
    }
    let bounds = Rect::from_two_pos(from, to);
    let direction = (to - from).normalized();
    occupied.iter().any(|rect| {
        rect.is_positive()
            && rect.intersects(bounds)
            && rect.intersects_ray(from, direction)
            && rect.intersects_ray(to, -direction)
    })
}

/// The world coordinate at the viewport's top-left and its logical screen scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Camera {
    pub origin: Point,
    pub zoom: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            origin: Point::ZERO,
            zoom: 1.,
        }
    }
}
impl Camera {
    /// Translate screen drag motion to the inverse world-space camera movement.
    pub fn pan(&mut self, delta: Vec2) {
        if delta.is_finite() {
            self.origin.x -= f64::from(delta.x / self.zoom);
            self.origin.y -= f64::from(delta.y / self.zoom);
        }
    }
    /// Keep the world point under the mouse (or viewport center) stationary during zoom.
    pub fn zoom_at(&mut self, screen: Rect, anchor: Pos2, zoom: f32) {
        if !zoom.is_finite() || !anchor.is_finite() {
            return;
        }
        // A clamped no-op must not recompute the origin or introduce drift.
        let zoom = zoom.clamp(0.1, 5.);
        if self.zoom == zoom {
            return;
        }
        let world = self.view(screen).unproject(anchor);
        self.zoom = zoom;
        let offset = anchor - screen.min;
        self.origin = Point::new(
            world.x - f64::from(offset.x / self.zoom),
            world.y - f64::from(offset.y / self.zoom),
        );
    }
    pub fn view(self, screen: Rect) -> View {
        View {
            screen,
            camera: self,
            live_zoom: false,
        }
    }
}

/// A frozen frame transform for both input and painting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct View {
    pub screen: Rect,
    pub camera: Camera,
    // While zoom is active, scale the existing GPU texture until the view settles.
    pub live_zoom: bool,
}
impl From<Rect> for View {
    /// Identity mapping for ordinary 100% headless canvas tests.
    fn from(screen: Rect) -> Self {
        Camera::default().view(screen)
    }
}
impl View {
    pub fn project(self, p: Point) -> Pos2 {
        self.screen.min
            + egui::vec2(
                (p.x - self.camera.origin.x) as f32 * self.camera.zoom,
                (p.y - self.camera.origin.y) as f32 * self.camera.zoom,
            )
    }
    pub fn unproject(self, p: Pos2) -> Point {
        let d = (p - self.screen.min) / self.camera.zoom;
        Point::new(
            self.camera.origin.x + f64::from(d.x),
            self.camera.origin.y + f64::from(d.y),
        )
    }
    pub fn world_rect(self) -> WorldRect {
        WorldRect::from_points(
            self.unproject(self.screen.min),
            self.unproject(self.screen.max),
        )
    }
    pub fn project_rect(self, r: WorldRect) -> Rect {
        Rect::from_min_max(
            self.project(Point::new(r.x0, r.y0)),
            self.project(Point::new(r.x1, r.y1)),
        )
    }
    /// Base logical lengths scale with zoom; density also includes the operating system scale.
    pub fn length(self, n: f32) -> f32 {
        n * self.camera.zoom
    }
    /// UI adornments use screen points; their world sizes shrink as the camera zooms in.
    pub fn selection_metrics(self) -> drawcraft_scene::transform::SelectionMetrics {
        drawcraft_scene::transform::SelectionMetrics::for_zoom(f64::from(self.camera.zoom))
    }
    pub fn density(self, dpi: f32) -> f32 {
        dpi * self.camera.zoom
    }
}

/// Overscanned world raster lets hand-drag navigation shift a cached texture instead of
/// repainting the scene per pointer event. Rebuild only when the view exceeds its margin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct RasterRegion {
    pub origin: Point,
    pub size: [u32; 2],
    pub density: f32,
    viewport_size: [u32; 2],
}
impl RasterRegion {
    /// Uniformly fit the viewport to the graphics backend's actual texture
    /// limit. Keep full density whenever only the optional overscan is too big.
    fn fit_scale(screen_size: [u32; 2], limit: u32) -> f32 {
        (limit as f32 / screen_size[0].max(screen_size[1]).max(1) as f32).min(1.)
    }

    pub fn for_view(view: View, dpi: f32, limit: u32) -> Self {
        let limit = limit.max(1);
        let viewport_size = [
            (view.screen.width() * dpi).ceil() as u32,
            (view.screen.height() * dpi).ceil() as u32,
        ];
        let scale = Self::fit_scale(viewport_size, limit);
        let screen_size = viewport_size.map(|n| ((n as f32 * scale).ceil() as u32).clamp(1, limit));
        // During zoom-out a sharp texture can run out of coverage. Fill a broad
        // world region at quarter density so newly visible ink appears immediately
        // without paying for a full-resolution viewport on successive input frames.
        if view.live_zoom {
            let density = view.density(dpi) * scale * 0.25;
            let size = [
                screen_size[0].div_ceil(2).max(1),
                screen_size[1].div_ceil(2).max(1),
            ];
            let center = view.world_rect().center();
            return Self {
                origin: Point::new(
                    center.x - f64::from(size[0]) / (2. * f64::from(density)),
                    center.y - f64::from(size[1]) / (2. * f64::from(density)),
                ),
                size,
                density,
                viewport_size,
            };
        }
        // Overscan is optional. Shrink it first so a viewport that fits at
        // native density stays sharp without overflowing the GPU texture.
        let margin = screen_size.map(|n| (n / 4).min(512).min((limit - n) / 2));
        let density = view.density(dpi) * scale;
        let origin = Point::new(
            view.camera.origin.x - f64::from(margin[0] as f32 / density),
            view.camera.origin.y - f64::from(margin[1] as f32 / density),
        );
        Self {
            origin,
            size: [
                screen_size[0] + 2 * margin[0],
                screen_size[1] + 2 * margin[1],
            ],
            density,
            viewport_size,
        }
    }
    pub fn world_rect(self) -> WorldRect {
        WorldRect::from_origin_size(
            self.origin,
            (
                f64::from(self.size[0]) / f64::from(self.density),
                f64::from(self.size[1]) / f64::from(self.density),
            ),
        )
    }
    pub fn covers(self, view: View, dpi: f32, limit: u32) -> bool {
        let visible = view.world_rect();
        let r = self.world_rect();
        let viewport_size = [
            (view.screen.width() * dpi).ceil() as u32,
            (view.screen.height() * dpi).ceil() as u32,
        ];
        let wanted_density = view.density(dpi) * Self::fit_scale(viewport_size, limit.max(1));
        // Reuse any covering texture during navigation, regardless of zoom ratio.
        // On the first idle frame require the exact density again for crisp ink.
        (self.density == wanted_density || view.live_zoom)
            && self.size.iter().all(|n| *n <= limit.max(1))
            && self.viewport_size == viewport_size
            && visible.x0 >= r.x0 - 1e-4
            && visible.y0 >= r.y0 - 1e-4
            && visible.x1 <= r.x1 + 1e-4
            && visible.y1 <= r.y1 + 1e-4
    }
    pub fn screen_rect(self, view: View) -> Rect {
        view.project_rect(self.world_rect())
    }
}

/// Reference grid: 50 logical screen points per dashed square, five per solid major interval.
const GRID_TILE_POINTS: f64 = 250.;

/// Map one fixed-size screen tile across the viewport. The projected world origin controls
/// the phase so panning still moves the grid, but zoom never changes its spacing or dash size.
fn grid_uv(view: View) -> Rect {
    let zoom = f64::from(view.camera.zoom);
    // Apply zoom only to the origin's screen position, not to the tile dimensions.
    // Wrap the finite world origin before multiplication. Multiplying extreme
    // finite offsets by zoom first overflows and produces NaN texture phases.
    let period = GRID_TILE_POINTS / zoom;
    let u = (view.camera.origin.x.rem_euclid(period) / period) as f32;
    let v = (view.camera.origin.y.rem_euclid(period) / period) as f32;
    Rect::from_min_max(
        Pos2::new(u, v),
        Pos2::new(
            u + (f64::from(view.screen.width()) / GRID_TILE_POINTS) as f32,
            v + (f64::from(view.screen.height()) / GRID_TILE_POINTS) as f32,
        ),
    )
}

/// Draw one repeating reference grid tile on the GPU, leaving document rendering untouched.
pub(super) fn paint_grid(painter: &egui::Painter, view: View, color: egui::Color32) {
    // No grid texture or mesh is useful for an invalid/zero-size surface.
    if !view.screen.is_finite()
        || !view.screen.is_positive()
        || !view.camera.origin.is_finite()
        || !view.camera.zoom.is_finite()
        || view.camera.zoom <= 0.
    {
        return;
    }
    let uv = grid_uv(view);
    if !uv.is_finite() {
        return;
    }
    let id = egui::Id::unique("drawcraft.fixed-grid.tile");
    // Rasterize the unchanged logical pattern at actual display density,
    // rather than bilinearly enlarging a fixed 200-pixel tile at every DPI.
    let max_side = painter.ctx().input(|i| i.max_texture_side).clamp(1, 2048);
    let size = ((GRID_TILE_POINTS * f64::from(painter.ctx().pixels_per_point())).round() as usize)
        .clamp(1, max_side);
    let cached = painter
        .ctx()
        .data_mut(|data| data.get_temp::<(egui::Color32, usize, egui::TextureHandle)>(id));
    let texture = match cached {
        Some((stored, stored_size, texture)) if stored == color && stored_size == size => texture,
        _ => {
            let texture = painter.ctx().load_texture(
                "DrawCraft approved grid",
                grid_tile(color, size),
                egui::TextureOptions::LINEAR_REPEAT,
            );
            painter
                .ctx()
                .data_mut(|data| data.insert_temp(id, (color, size, texture.clone())));
            texture
        }
    };
    // The tile is reused at every camera zoom; the mesh changes only its phase and visible coverage.
    painter
        .with_clip_rect(view.screen)
        .image(texture.id(), view.screen, uv, egui::Color32::WHITE);
}

/// Preserve the approved FigCraft dashed/solid pattern. Present this tile at 250 screen points,
/// matching the reference screenshot at roughly 250% of the former world-grid scale.
fn grid_tile(theme: egui::Color32, size: usize) -> egui::ColorImage {
    let light = theme.r() > 128;
    // Use the caller's palette instead of overriding light minor grid ink.
    let minor = theme;
    let major = if light {
        egui::Color32::from_gray(221)
    } else {
        egui::Color32::from_rgb(61, 64, 71)
    };
    let mut pixels = Vec::with_capacity(size * size);
    // The reference coordinates remain 0–100 regardless of texture density,
    // preserving the approved 50-point squares and dash/gap proportions.
    let scale = 100. / size as f64;
    for y in 0..size {
        for x in 0..size {
            let x = (x as f64 + 0.5) * scale;
            let y = (y as f64 + 0.5) * scale;
            let major_line = x.min(100. - x) < 0.5 || y.min(100. - y) < 0.5;
            let minor_vertical =
                (1..5).any(|i| (x - (20. * i as f64 + 0.5)).abs() < 0.5) && y % 6. < 3.;
            let minor_horizontal =
                (1..5).any(|i| (y - (20. * i as f64 + 0.5)).abs() < 0.5) && x % 6. < 3.;
            pixels.push(if major_line {
                major
            } else if minor_vertical || minor_horizontal {
                minor
            } else {
                egui::Color32::TRANSPARENT
            });
        }
    }
    egui::ColorImage::new([size, size], pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The light theme's concrete palette color must reach minor guide lines.
    #[test]
    fn grid_uses_theme_minor_ink() {
        let ink = egui::Color32::from_rgb(233, 234, 237);
        for size in [200, 250, 500] {
            let tile = grid_tile(ink, size);
            assert_eq!(tile.resolution(), [size, size]);
            assert!(tile.pixels().contains(&ink));
            // A point near the first minor line, inside its first dash.
            let x = (0.205 * size as f64).floor() as usize;
            let y = (0.015 * size as f64).floor() as usize;
            assert_eq!(tile.pixels()[y * size + x], ink);
        }
    }

    /// A major line is continuous, a minor line has the original three-on/three-off pattern.
    #[test]
    fn approved_dashed_grid_tile() {
        let tile = grid_tile(egui::Color32::from_gray(229), 200);
        let pixel = |x: usize, y: usize| tile.pixels()[y * 200 + x];
        assert_ne!(pixel(0, 9).a(), 0);
        assert_ne!(pixel(0, 19).a(), 0);
        assert_ne!(pixel(40, 1).a(), 0);
        assert_eq!(pixel(40, 9).a(), 0);
        assert_eq!(pixel(15, 15).a(), 0);
    }

    /// Grid spacing stays fixed even while actual canvas geometry scales; panning shifts the phase.
    #[test]
    fn grid_matches_reference_spacing_at_all_zoom_levels() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 750.));
        for zoom in [0.1, 0.25, 1., 2.52, 5.] {
            let mut camera = Camera {
                origin: Point::new(-83., 47.),
                zoom,
            };
            let view = camera.view(screen);
            let uv = grid_uv(view);
            // Four major tiles across 1000 points, with five dashed squares per tile.
            assert!((uv.width() - 4.).abs() < 1e-5 && (uv.height() - 3.).abs() < 1e-5);
            assert!((screen.width() / uv.width() / 5. - 50.).abs() < 1e-4);
            let object = WorldRect::new(20., 30., 120., 90.);
            assert!((view.project_rect(object).width() - 100. * zoom).abs() < 1e-3);
            // Panning by a single square moves the repeat phase by exactly one fifth of a tile.
            camera.pan(Vec2::new(50., -50.));
            let panned = grid_uv(camera.view(screen));
            let normalize = |v: f32| (v + 0.5).rem_euclid(1.) - 0.5;
            assert!((normalize(panned.min.x - uv.min.x) + 0.2).abs() < 1e-5);
            assert!((normalize(panned.min.y - uv.min.y) - 0.2).abs() < 1e-5);
        }
    }

    #[test]
    fn zoom_anchor_and_pan_are_invertible() {
        let screen = Rect::from_min_size(Pos2::new(10., 20.), Vec2::new(800., 600.));
        let mut c = Camera::default();
        let anchor = Pos2::new(320., 300.);
        let world = c.view(screen).unproject(anchor);
        c.zoom_at(screen, anchor, 2.);
        assert!(c.view(screen).project(world).distance(anchor) < 0.001);
        c.pan(Vec2::new(50., -20.));
        assert!(
            c.view(screen)
                .project(world)
                .distance(anchor + Vec2::new(50., -20.))
                < 0.001
        );
    }
    /// Fractional DPI raster projection must reflect the actual texel extent,
    /// not stretch a ceil-rounded raster across the smaller logical viewport.
    #[test]
    fn fractional_dpi_raster_mapping_preserves_texel_scale() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(801.3, 602.7));
        let view = Camera::default().view(screen);
        let region = RasterRegion::for_view(view, 1.25, 4096);
        let projected = region.screen_rect(view);
        assert!((projected.width() * 1.25 - region.size[0] as f32).abs() < 0.001);
        assert!((projected.height() * 1.25 - region.size[1] as f32).abs() < 0.001);
    }

    /// A real limited backend must fit both an oversized margin and a
    /// viewport larger than its hardware limit while covering the world view.
    #[test]
    fn raster_region_respects_backend_texture_limit() {
        for (width, height) in [(1600., 900.), (3000., 1800.)] {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, height));
            let view = Camera::default().view(screen);
            let region = RasterRegion::for_view(view, 1., 2048);
            assert!(region.size.iter().all(|n| *n <= 2048));
            assert!(region.covers(view, 1., 2048), "{region:?}");
            if width <= 2048. {
                assert_eq!(region.density, 1.);
            } else {
                assert!(region.density < 1.);
            }
        }
    }

    #[test]
    fn overscan_reuses_region_during_small_pan() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut c = Camera::default();
        let region = RasterRegion::for_view(c.view(screen), 1., 2048);
        c.pan(Vec2::new(50., 50.));
        assert!(region.covers(c.view(screen), 1., 2048));
        c.pan(Vec2::new(500., 500.));
        assert!(!region.covers(c.view(screen), 1., 2048));
    }
}

#[cfg(test)]
mod stability_grid_uv_tests {
    use super::*;
    #[test]
    fn extreme_finite_origin_keeps_grid_uv_finite() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let camera = Camera {
            origin: Point::new(1e308, -1e308),
            zoom: 5.,
        };
        assert!(grid_uv(camera.view(screen)).is_finite());
    }

    #[test]
    fn empty_viewport_does_not_allocate_grid() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let empty = Rect::from_min_size(Pos2::ZERO, Vec2::ZERO);
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                paint_grid(
                    ui.painter(),
                    Camera::default().view(empty),
                    egui::Color32::WHITE,
                );
            },
        );
        out.textures_delta.clear();
        let id = egui::Id::unique("drawcraft.fixed-grid.tile");
        assert!(
            ctx.data_mut(|d| d.get_temp::<(egui::Color32, egui::TextureHandle)>(id))
                .is_none()
        );
    }
}
