//! Approved Toolbar Library panel (frame 1346) and shared selection context menu.
use super::{Palette, panel, shape_canvas::ShapeCanvas, title_label};
use drawcraft_scene::Scene;
use drawcraft_storage::library::{self, LibraryItem};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::{collections::HashMap, path::PathBuf};

/// Local catalog, search, transient naming dialog, and visible thumbnail cache.
pub(super) struct LibraryPanel {
    pub open: bool,
    focus_search: bool,
    path: Result<PathBuf, String>,
    items: Vec<LibraryItem>,
    load_failed: bool,
    notice: Option<String>,
    search: String,
    context: Option<SelectionContext>,
    pending: Option<Scene>,
    name: String,
    thumbnails: HashMap<(usize, Color32), Option<egui::TextureHandle>>,
}

/// A drag owns its editable scene, not an index into a changing library catalog.
struct LibraryDrag {
    scene: Scene,
    thumbnail: Option<egui::TextureHandle>,
}

/// Stable action identity is independent of how many rows are currently visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum SelectionAction {
    Library,
    Group,
    Forward,
    Backward,
    Delete,
}

/// A right-click menu captures the selected fragment and the applicable group action.
struct SelectionContext {
    rect: Rect,
    point: Pos2,
    scene: Scene,
    grouped: Option<bool>,
}

impl Default for LibraryPanel {
    fn default() -> Self {
        let path = library::default_path();
        let loaded = path
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|p| library::load(p));
        let (items, notice, load_failed) = match loaded {
            Ok(items) => (items, None, false),
            Err(e) => (Vec::new(), Some(e), true),
        };
        Self {
            open: false,
            focus_search: false,
            path,
            items,
            load_failed,
            notice,
            search: String::new(),
            context: None,
            pending: None,
            name: String::new(),
            thumbnails: HashMap::new(),
        }
    }
}

// Keep one set of measured dimensions for the shared painting and hit-testing bounds.
const WIDTH: f32 = 420.;
const HEADER: f32 = 105.6;
const CARD_HEIGHT: f32 = 132.;
const GAP: f32 = 6.;
const PAD: f32 = 7.2;
const EMPTY_HEIGHT: f32 = 70.;

impl LibraryPanel {
    /// Request focus exactly once when the panel opens, not during canvas editing.
    pub(super) fn set_open(&mut self, open: bool) {
        if self.open != open {
            self.open = open;
            self.focus_search = open;
        }
    }

    /// Size the panel to the visible rows, not the screen bottom. Only overflow scrolls.
    pub fn bounds(&self, screen: Rect, utility: Rect) -> Rect {
        let right = screen.right() - 24.;
        let top = utility.bottom() + 12.;
        let width = WIDTH.min(screen.width() - 48.);
        let available = screen.bottom() - 24. - top;
        // The existing search and three-column controls need positive usable
        // space. Like the bottom toolbar, hide rather than create invalid
        // rectangles if the compositor forces an impossible viewport.
        if width < 190. || available <= HEADER + PAD {
            return Rect::NOTHING;
        }
        let query = self.search.to_lowercase();
        let count = self
            .items
            .iter()
            .filter(|item| item.name.to_lowercase().contains(&query))
            .count();
        let rows = count.div_ceil(3);
        let content = if rows == 0 {
            EMPTY_HEIGHT
        } else {
            rows as f32 * CARD_HEIGHT + (rows - 1) as f32 * GAP
        };
        let notice = if self.notice.is_some() { 38. } else { 0. };
        let height = (HEADER + content + notice + PAD).min(available);
        Rect::from_min_size(Pos2::new(right - width, top), Vec2::new(width, height))
    }

    /// Keep naming/search keystrokes out of document shortcuts.
    pub fn editing(&self, ctx: &egui::Context) -> bool {
        self.pending.is_some() || (self.open && ctx.egui_wants_keyboard_input())
    }
    pub fn naming(&self) -> bool {
        self.pending.is_some()
    }
    pub fn context_bounds(&self) -> Option<Rect> {
        self.context.as_ref().map(|menu| menu.rect)
    }

    /// A single empty-canvas press closes the panel without consuming the canvas gesture.
    /// Use the same occupied rectangles as all drawing tools, including the Library itself.
    pub fn dismiss_on_empty_canvas(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        canvas: &ShapeCanvas,
    ) {
        if self.open
            && !self.naming()
            && ui.input(|i| {
                i.pointer.primary_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| {
                        screen.contains(p)
                            && !occupied.iter().any(|r| r.contains(p))
                            && canvas.empty_at(screen, p)
                    })
            })
        {
            self.set_open(false);
        }
    }

    /// Right-click on a selected object/set opens the approved contextual action.
    pub fn interact_context(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        enabled: bool,
        canvas: &ShapeCanvas,
    ) {
        if self.pending.is_some() || !enabled {
            self.context = None;
            return;
        }
        // A context menu with fixed controls cannot fit a smaller surface.
        // Also discard a previously visible menu if a window resize clips it.
        let size = Vec2::new(190., 171.);
        if screen.width() < size.x || screen.height() < size.y {
            self.context = None;
            return;
        }
        if self
            .context_bounds()
            .is_some_and(|r| !screen.contains_rect(r))
        {
            self.context = None;
        }
        let (right, primary, escape, pos) = ui.input(|i| {
            (
                i.pointer.secondary_clicked(),
                i.pointer.primary_pressed(),
                i.key_pressed(egui::Key::Escape),
                i.pointer.interact_pos(),
            )
        });
        if escape
            || primary && pos.is_some_and(|p| self.context_bounds().is_some_and(|r| !r.contains(p)))
        {
            self.context = None;
        }
        if right
            && let Some(pos) = pos
            && screen.contains(pos)
            && !occupied.iter().any(|r| r.contains(pos))
        {
            let grouped = canvas.grouping_action();
            // Every selection has Library, stacking and Delete; only a
            // collective selection needs the additional Group/Ungroup row.
            let size = Vec2::new(size.x, if grouped.is_some() { 212. } else { size.y });
            self.context = if screen.width() >= size.x && screen.height() >= size.y {
                canvas.library_selection(screen, pos).ok().map(|scene| {
                    let at = Pos2::new(
                        pos.x.min(screen.right() - size.x),
                        pos.y.min(screen.bottom() - size.y),
                    );
                    SelectionContext {
                        rect: Rect::from_min_size(at, size),
                        point: pos,
                        scene,
                        grouped,
                    }
                })
            } else {
                None
            };
        }
    }

    /// Apply the requested operation to the latest catalog, replacing memory only on success.
    fn store(&mut self, change: impl FnOnce(&mut Vec<LibraryItem>)) -> bool {
        if self.load_failed {
            self.notice = Some("Library could not be loaded; existing file was preserved".into());
            return false;
        }
        match self
            .path
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|p| library::update(p, change))
        {
            Ok(items) => {
                self.items = items;
                self.thumbnails.clear();
                self.notice = None;
                true
            }
            Err(e) => {
                self.notice = Some(e);
                false
            }
        }
    }

    /// Paint the same context surface for Library and grouping actions.
    /// The captured selection is checked again before changing the document:
    /// keyboard/history navigation must not group a different selection.
    pub(super) fn paint_selection_context(
        &mut self,
        ui: &mut egui::Ui,
        screen: Rect,
        colors: Palette,
        canvas: &mut ShapeCanvas,
    ) {
        let Some(menu) = &self.context else { return };
        let mut clicked = None;
        egui::Area::new(egui::Id::unique("library-context"))
            .order(egui::Order::Foreground)
            .fixed_pos(menu.rect.min)
            .movable(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let (r, _) = ui.allocate_exact_size(menu.rect.size(), Sense::hover());
                panel(ui.painter(), r, colors, 1.);
                let labels = [
                    (SelectionAction::Library, Some("Add to Library")),
                    (
                        SelectionAction::Group,
                        menu.grouped
                            .map(|grouped| if grouped { "Ungroup" } else { "Group" }),
                    ),
                    (SelectionAction::Forward, Some("Bring Forward")),
                    (SelectionAction::Backward, Some("Send Backward")),
                    (SelectionAction::Delete, Some("Delete")),
                ];
                // Filter absent actions before numbering to keep all rows contiguous.
                for (index, (action, label)) in labels
                    .into_iter()
                    .filter_map(|(action, label)| label.map(|label| (action, label)))
                    .enumerate()
                {
                    let row = Rect::from_min_size(
                        r.min + Vec2::new(6., 6. + 41. * index as f32),
                        Vec2::new(r.width() - 12., 36.),
                    );
                    let response = ui.interact(
                        row,
                        ui.scope_id().with(("selection-action", action)),
                        Sense::click(),
                    );
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label)
                    });
                    ui.painter().rect_filled(
                        row,
                        8.,
                        if response.hovered() {
                            colors.active
                        } else {
                            colors.button
                        },
                    );
                    ui.painter().text(
                        row.left_center() + Vec2::new(10., 0.),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(14.),
                        colors.text,
                    );
                    if response.has_focus() {
                        ui.painter().rect_stroke(
                            row,
                            8.,
                            Stroke::new(1., colors.active_border),
                            StrokeKind::Inside,
                        );
                    }
                    if response.clicked() {
                        clicked = Some(action);
                    }
                }
            });
        if let Some(action) = clicked
            && let Some(menu) = self.context.take()
        {
            // Close the popup on every action. Before changing the drawing,
            // recheck the captured selection so a stale menu cannot delete
            // or group objects other than the ones originally right-clicked.
            if action == SelectionAction::Library {
                self.pending = Some(menu.scene);
                self.name.clear();
            } else if canvas
                .library_selection(screen, menu.point)
                .is_ok_and(|scene| scene == menu.scene)
            {
                let changed = match action {
                    SelectionAction::Group if canvas.grouping_action() == menu.grouped => {
                        canvas.toggle_group()
                    }
                    SelectionAction::Forward => canvas.step_selection_stacking(true),
                    SelectionAction::Backward => canvas.step_selection_stacking(false),
                    SelectionAction::Delete => canvas.delete_selection(),
                    _ => false,
                };
                if changed {
                    ui.ctx().request_repaint();
                }
            }
        }
    }

    /// The canvas must not start or finish an unrelated gesture during a Library drag.
    pub(super) fn dragging(ctx: &egui::Context) -> bool {
        egui::DragAndDrop::has_payload_of_type::<LibraryDrag>(ctx)
    }

    /// Draw a cached preview, then consume a drop only on an unobstructed canvas.
    /// The caller uses the original fragment and exact pointer position, not the preview pixels.
    pub(super) fn finish_drag(
        &self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        enabled: bool,
    ) -> Option<(Scene, Pos2)> {
        let ctx = ui.ctx();
        let payload = egui::DragAndDrop::payload::<LibraryDrag>(ctx)?;
        let (focused, release, pos, down) = ui.input(|i| {
            let release = i.events.iter().rev().find_map(|event| match event {
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    ..
                } => Some(*pos),
                _ => None,
            });
            (
                i.focused,
                release,
                i.pointer.latest_pos(),
                i.pointer.primary_down(),
            )
        });
        if !enabled || !focused || !self.open || self.naming() {
            egui::DragAndDrop::clear_payload(ctx);
            return None;
        }
        let valid = |p: Pos2| screen.contains(p) && !occupied.iter().any(|r| r.contains(p));
        if let Some(at) = release {
            // Consume even a rejected drop, preventing a later click or stale payload.
            egui::DragAndDrop::clear_payload(ctx);
            return valid(at).then(|| {
                // The plugin has released its Arc; move the fragment when uniquely owned.
                let scene = std::sync::Arc::try_unwrap(payload)
                    .map(|drag| drag.scene)
                    .unwrap_or_else(|drag| drag.scene.clone());
                (scene, at)
            });
        }
        if !down {
            egui::DragAndDrop::clear_payload(ctx);
            return None;
        }
        if let Some(at) = pos {
            ctx.set_cursor_icon(if valid(at) {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::NotAllowed
            });
            if let Some(texture) = &payload.thumbnail {
                // Use the already-rendered Library thumbnail; no per-frame re-rendering.
                let preview = Rect::from_center_size(at, Vec2::new(96., 80.));
                ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    egui::Id::unique("drawcraft-library-drag-preview"),
                ))
                .image(
                    texture.id(),
                    preview,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                    Color32::from_white_alpha(190),
                );
            }
        }
        ctx.request_repaint();
        None
    }

    /// Paint the persistent grid and return an independent insert request, not a document mutation.
    pub fn paint(
        &mut self,
        ui: &mut egui::Ui,
        screen: Rect,
        utility: Rect,
        colors: Palette,
    ) -> Option<Scene> {
        let ctx = ui.ctx().clone();
        let mut insert = None;
        let mut delete = None;
        if !self.open {
            ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique("drawcraft-library-search")));
        }
        // Reuse the same feasible rectangle as input exclusion; an impossible
        // window must not allocate the hidden panel's widgets or textures.
        if let Some(r) = self
            .open
            .then(|| self.bounds(screen, utility))
            .filter(|r| r.is_positive())
        {
            egui::Area::new(egui::Id::unique("drawcraft-library"))
                .order(egui::Order::Foreground)
                .fixed_pos(r.min)
                .movable(false)
                .fade_in(false)
                .show(&ctx, |ui| {
                    let (r, _) = ui.allocate_exact_size(r.size(), Sense::hover());
                    panel(ui.painter(), r, colors, 1.);
                    let title_font =
                        FontId::new(16., egui::FontFamily::Name("Inter SemiBold".into()));
                    ui.painter().text(
                        r.min + Vec2::new(14.4, 20.4),
                        Align2::LEFT_CENTER,
                        "Library",
                        title_font,
                        colors.text,
                    );
                    ui.painter().text(
                        Pos2::new(r.right() - 14., r.top() + 20.4),
                        Align2::RIGHT_CENTER,
                        format!("{} items", self.items.len()),
                        FontId::proportional(12.),
                        colors.secondary,
                    );
                    let search = Rect::from_min_size(
                        r.min + Vec2::new(7.2, 40.8),
                        Vec2::new(r.width() - 14.4, 43.2),
                    );
                    ui.painter().rect(
                        search,
                        8.,
                        colors.panel,
                        Stroke::new(1., colors.border),
                        StrokeKind::Inside,
                    );
                    let c = search.left_center() + Vec2::new(22., -2.);
                    ui.painter()
                        .circle_stroke(c, 6., Stroke::new(1.5, colors.secondary));
                    ui.painter().line_segment(
                        [c + Vec2::new(4., 4.), c + Vec2::new(10., 10.)],
                        Stroke::new(1.5, colors.secondary),
                    );
                    ui.visuals_mut().override_text_color = Some(colors.text);
                    // The text editor owns the full search height. A Center alignment
                    // now centers both the placeholder and typed text vertically.
                    let input = Rect::from_min_max(
                        search.min + Vec2::new(43., 0.),
                        search.max - Vec2::new(7., 0.),
                    );
                    let search_id = egui::Id::unique("drawcraft-library-search");
                    // Request before TextEdit processes input, so the first real
                    // frame accepts typing even after egui's invisible sizing pass.
                    if self.focus_search
                        && ui.is_enabled()
                        && ui.is_visible()
                        && self.pending.is_none()
                    {
                        ctx.memory_mut(|m| m.request_focus(search_id));
                    }
                    let search_response = ui.put(
                        input,
                        egui::TextEdit::singleline(&mut self.search)
                            .id(search_id)
                            .hint_text("Search library…")
                            .frame(egui::Frame::NONE)
                            .min_size(input.size())
                            .margin(egui::Margin::ZERO)
                            .align(Align2::LEFT_CENTER)
                            .font(FontId::proportional(14.)),
                    );
                    // Retain a pending focus request through an undersized or
                    // disabled panel, and never overwrite later intentional focus.
                    if self.focus_search && search_response.has_focus() && ui.is_visible() {
                        self.focus_search = false;
                    }
                    ui.painter().line_segment(
                        [
                            r.min + Vec2::new(7.2, 95.),
                            Pos2::new(r.right() - 7.2, r.top() + 95.),
                        ],
                        Stroke::new(1., colors.border),
                    );
                    let rows = Rect::from_min_max(
                        r.min + Vec2::new(PAD, HEADER),
                        r.max - Vec2::splat(PAD),
                    );
                    let query = self.search.to_lowercase();
                    let filtered: Vec<_> = self
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(_, item)| item.name.to_lowercase().contains(&query))
                        .map(|(i, _)| i)
                        .collect();
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rows), |ui| {
                        ui.set_clip_rect(ui.clip_rect().intersect(rows));
                        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
                        // Reserve the full hover width so animation never changes card spacing.
                        // The default floating scrollbar fades and inherits white strokes, so
                        // explicitly keep it opaque and use the DrawCraft theme's own colors.
                        ui.spacing_mut().scroll = egui::style::ScrollStyle {
                            floating: true,
                            floating_width: 6.,
                            floating_allocated_width: 13.,
                            bar_width: 9.,
                            bar_inner_margin: 4.,
                            foreground_color: true,
                            dormant_handle_opacity: 1.,
                            active_handle_opacity: 1.,
                            interact_handle_opacity: 1.,
                            dormant_background_opacity: 1.,
                            active_background_opacity: 1.,
                            interact_background_opacity: 1.,
                            ..egui::style::ScrollStyle::solid()
                        };
                        let visuals = ui.visuals_mut();
                        visuals.extreme_bg_color = colors.button;
                        visuals.widgets.inactive.fg_stroke.color = colors.text;
                        // Hover and drag make the thumb more prominent in either theme.
                        let highlighted = if colors.canvas == Color32::WHITE {
                            Color32::BLACK
                        } else {
                            Color32::WHITE
                        };
                        visuals.widgets.hovered.fg_stroke.color = highlighted;
                        visuals.widgets.active.fg_stroke.color = highlighted;
                        if let Some(notice) = &self.notice {
                            ui.colored_label(colors.text, notice);
                        }
                        if filtered.is_empty() {
                            // The empty state names its condition without adding usage instructions.
                            ui.painter().text(
                                rows.center(),
                                Align2::CENTER_CENTER,
                                if self.items.is_empty() {
                                    "Empty library"
                                } else {
                                    "No matching items"
                                },
                                FontId::proportional(14.),
                                colors.secondary,
                            );
                            return;
                        }
                        egui::ScrollArea::vertical()
                            .max_height(rows.height())
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let w = (ui.available_width() - 12.) / 3.;
                                for chunk in filtered.chunks(3) {
                                    ui.horizontal(|ui| {
                                        for &i in chunk {
                                            let item = &self.items[i];
                                            let (card, response) = ui.allocate_exact_size(
                                                Vec2::new(w, CARD_HEIGHT),
                                                Sense::click_and_drag(),
                                            );
                                            // Library cards are insert actions, not unlabeled images.
                                            // Keep the delete control available for keyboard focus
                                            // as well as mouse hover, retaining the same layout.
                                            response.widget_info(|| {
                                                egui::WidgetInfo::labeled(
                                                    egui::Role::Button,
                                                    ui.is_enabled(),
                                                    format!("Insert {}", item.name),
                                                )
                                            });
                                            let delete_id =
                                                ui.scope_id().with(("delete-library", i));
                                            let delete_focused =
                                                ui.memory(|m| m.has_focus(delete_id));
                                            let hovered = response.hovered()
                                                || ui.rect_contains_pointer(card)
                                                || response.has_focus()
                                                || delete_focused;
                                            ui.painter().rect(
                                                card,
                                                8.,
                                                if hovered {
                                                    colors.active
                                                } else {
                                                    colors.button
                                                },
                                                if response.has_focus() {
                                                    Stroke::new(1., colors.active_border)
                                                } else {
                                                    Stroke::NONE
                                                },
                                                StrokeKind::Inside,
                                            );
                                            let preview = Rect::from_min_size(
                                                card.min + Vec2::splat(7.2),
                                                Vec2::new(w - 14.4, CARD_HEIGHT - 30.),
                                            );
                                            ui.painter().rect_filled(preview, 6., colors.panel);
                                            if ui.is_rect_visible(card) {
                                                let texture = self
                                                    .thumbnails
                                                    .entry((i, colors.text))
                                                    .or_insert_with(|| {
                                                        thumbnail(&ctx, &item.scene, colors.text, i)
                                                    });
                                                if let Some(tex) = texture {
                                                    ui.painter().image(
                                                        tex.id(),
                                                        Rect::from_center_size(
                                                            preview.center(),
                                                            tex.resolution_vec2()
                                                                * (preview.width()
                                                                    / tex.resolution_vec2().x)
                                                                    .min(
                                                                        preview.height()
                                                                            / tex
                                                                                .resolution_vec2()
                                                                                .y,
                                                                    ),
                                                        ),
                                                        Rect::from_min_max(
                                                            Pos2::ZERO,
                                                            Pos2::new(1., 1.),
                                                        ),
                                                        Color32::WHITE,
                                                    );
                                                }
                                            }
                                            let trash = Rect::from_min_size(
                                                card.right_bottom() - Vec2::new(25., 25.),
                                                Vec2::splat(23.),
                                            );
                                            let label_width =
                                                card.width() - if hovered { 29. } else { 8. };
                                            title_label(
                                                ui.painter(),
                                                Pos2::new(
                                                    card.left() + 4. + label_width / 2.,
                                                    card.bottom() - 13.,
                                                ),
                                                &item.name,
                                                FontId::proportional(12.5),
                                                colors.text,
                                                label_width,
                                            );
                                            if hovered {
                                                // Only the icon appears on hover; no extra border around it.
                                                let del =
                                                    ui.interact(trash, delete_id, Sense::click_and_drag());
                                                del.widget_info(|| {
                                                    egui::WidgetInfo::labeled(
                                                        egui::Role::Button,
                                                        ui.is_enabled(),
                                                        format!(
                                                            "Delete {} from Library",
                                                            item.name
                                                        ),
                                                    )
                                                });
                                                if del.has_focus() {
                                                    ui.painter().rect_stroke(
                                                        trash,
                                                        4.,
                                                        Stroke::new(1., colors.active_border),
                                                        StrokeKind::Inside,
                                                    );
                                                }
                                                // Use the approved refined trash lid, handle and slot geometry;
                                                // the old rectangle and line did not read as a trash can.
                                                super::paint_icon(
                                                    ui.painter(),
                                                    trash.center(),
                                                    super::Icon::Trash,
                                                    1.,
                                                    colors.text,
                                                );
                                                if del.clicked() {
                                                    delete = Some(i);
                                                }
                                            }
                                            // A card drag carries the actual editable fragment.
                                            // The cached texture is only a visual preview; no scene
                                            // is cloned until a deliberate primary-button drag starts.
                                            if response
                                                .drag_started_by(egui::PointerButton::Primary)
                                                // The delete icon overlaps the card; inspect the original press,
                                                // not the current pointer after it has moved off the icon.
                                                && !ui.input(|i| i.pointer.press_origin().is_some_and(|p| trash.contains(p)))
                                            {
                                                let thumbnail = self
                                                    .thumbnails
                                                    .get(&(i, colors.text))
                                                    .and_then(Clone::clone);
                                                egui::DragAndDrop::set_payload(
                                                    &ctx,
                                                    LibraryDrag {
                                                        scene: item.scene.clone(),
                                                        thumbnail,
                                                    },
                                                );
                                            }
                                            if response.clicked()
                                                && !ui.rect_contains_pointer(trash)
                                            {
                                                insert = Some(item.scene.clone());
                                                // Mouse insertion leaves the Library ready to search
                                                // again; keyboard activation retains card focus.
                                                if response.clicked_by(egui::PointerButton::Primary)
                                                {
                                                    search_response.request_focus();
                                                }
                                            }
                                            response.on_hover_text(&item.name);
                                        }
                                    });
                                }
                            });
                    });
                });
        }
        if let Some(i) = delete {
            // A stale index may identify a different item in the current catalog.
            // Match the selected entry itself, removing at most one identical entry.
            let selected = self.items[i].clone();
            self.store(move |items| {
                if let Some(index) = items.iter().position(|item| *item == selected) {
                    items.remove(index);
                }
            });
        }
        if self.pending.is_some() {
            let mut save = false;
            let mut cancel = false;
            egui::Window::new("Add to Library")
                .collapsible(false)
                .resizable(false)
                .frame(
                    egui::Frame::NONE
                        .inner_margin(12.)
                        .fill(colors.panel)
                        .stroke(Stroke::new(1., colors.border))
                        .corner_radius(12.),
                )
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(&ctx, |ui| {
                    ui.visuals_mut().override_text_color = Some(colors.text);
                    ui.visuals_mut().widgets.inactive.bg_fill = colors.button;
                    ui.visuals_mut().widgets.hovered.bg_fill = colors.active;
                    ui.visuals_mut().widgets.active.bg_fill = colors.active;
                    ui.label("Name");
                    let edit =
                        ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("Item name"));
                    if self.name.is_empty() {
                        edit.request_focus();
                    }
                    save = ui
                        .add_enabled(!self.name.trim().is_empty(), egui::Button::new("Save"))
                        .clicked()
                        || (edit.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            && !self.name.trim().is_empty());
                    cancel = ui.button("Cancel").clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Escape));
                });
            if save && let Some(scene) = self.pending.clone() {
                let item = LibraryItem {
                    name: self.name.trim().into(),
                    scene,
                };
                // A busy or failed transaction must not discard the user's pending item.
                if self.store(move |items| items.push(item)) {
                    self.pending = None;
                    self.set_open(true);
                    // Saving while the Library was already open still returns to Search.
                    self.focus_search = true;
                }
            } else if cancel {
                self.pending = None;
            }
        }
        insert
    }
}

/// Render thumbnails from the *same* scene renderer, rather than storing a fake icon or bitmap as the item.
fn thumbnail(
    ctx: &egui::Context,
    scene: &Scene,
    color: Color32,
    index: usize,
) -> Option<egui::TextureHandle> {
    let b = scene
        .shapes()
        .iter()
        .map(|s| s.bounds)
        .reduce(|a, b| a.union(b))?;
    let scale = (156. / b.width().max(1.))
        .min(126. / b.height().max(1.))
        .min(8.) as f32;
    let center = b.center();
    let origin = drawcraft_scene::Point::new(
        center.x - 96. / f64::from(scale),
        center.y - 80. / f64::from(scale),
    );
    let pix = drawcraft_render::render_scene_view(
        scene,
        None,
        None,
        drawcraft_render::RenderViewport {
            width: 192,
            height: 160,
            pixels_per_point: scale,
            origin,
        },
        color.to_srgba_unmultiplied(),
    )?;
    Some(ctx.load_texture(
        format!("library-preview-{index}"),
        egui::ColorImage::from_rgba_premultiplied([192, 160], pix.data()),
        egui::TextureOptions::LINEAR,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The compositor can force a surface below the normal application minimum.
    #[test]
    fn library_never_exceeds_forced_small_viewport() {
        let panel = LibraryPanel::default();
        for (width, height) in [
            (1., 600.),
            (40., 600.),
            (480., 100.),
            (480., 250.),
            (960., 600.),
        ] {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, height));
            let utility = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 60.));
            let r = panel.bounds(screen, utility);
            assert!(
                r == Rect::NOTHING || (r.is_positive() && screen.contains_rect(r)),
                "{width}×{height}: {r:?}"
            );
        }
    }
    use drawcraft_scene::{Rect as WorldRect, ShapeKind};

    /// Exercise the actual card press, movement and release, including grouping,
    /// camera projection, cancellation and one-step undo/redo.
    #[test]
    fn library_card_drag_places_group_at_cursor_and_rejects_blocked_drops() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1100., 720.));
        let utility = Rect::from_min_size(Pos2::new(800., 24.), Vec2::new(276., 60.));
        let mut scene = Scene::default();
        let a = scene
            .add_shape(ShapeKind::Rectangle, WorldRect::new(0., 0., 50., 50.))
            .unwrap();
        let b = scene
            .add_shape(ShapeKind::Circle, WorldRect::new(80., 20., 110., 50.))
            .unwrap();
        assert!(scene.group_shapes(&[a.id, b.id]));
        let mut library = LibraryPanel {
            open: true,
            focus_search: false,
            path: Err("test does not access the real Library".into()),
            items: vec![LibraryItem {
                name: "Grouped symbols".into(),
                scene,
            }],
            load_failed: false,
            notice: None,
            search: String::new(),
            context: None,
            pending: None,
            name: String::new(),
            thumbnails: HashMap::new(),
        };
        let mut canvas = ShapeCanvas::default();
        canvas.zoom_step(screen, 2, 0.);
        let overlay = Rect::from_min_size(Pos2::new(0., 0.), Vec2::new(200., 100.));
        let run = |library: &mut LibraryPanel, canvas: &mut ShapeCanvas, events, enabled| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    let occupied = [library.bounds(screen, utility), overlay];
                    // A click follows the existing center path; a drag must never count as a click.
                    if let Some(fragment) = library.paint(ui, screen, utility, Palette::new(false))
                    {
                        canvas.insert_library(&fragment, screen, screen).unwrap();
                    }
                    if let Some((fragment, at)) =
                        library.finish_drag(ui, screen, &occupied, enabled)
                    {
                        canvas.insert_library_at(&fragment, screen, at).unwrap();
                    }
                },
            );
            output.textures_delta.clear();
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run(&mut library, &mut canvas, vec![], true);
        run(&mut library, &mut canvas, vec![], true);
        let panel = library.bounds(screen, utility);
        let start = panel.min + Vec2::new(40., 143.);
        let at = Pos2::new(360., 410.);
        let expected = canvas.view(screen).unproject(at);
        let begin = |library: &mut LibraryPanel, canvas: &mut ShapeCanvas, dest| {
            run(
                library,
                canvas,
                vec![egui::Event::PointerMoved(start)],
                true,
            );
            run(library, canvas, vec![button(start, true)], true);
            run(library, canvas, vec![egui::Event::PointerMoved(dest)], true);
            assert!(LibraryPanel::dragging(&ctx));
        };
        // Dragging off the overlapping trash button must cancel deletion,
        // not initiate a card payload or insert a component.
        let trash = panel.min
            + Vec2::new(
                PAD + (panel.width() - 2. * PAD - 12.) / 3. - 13.5,
                HEADER + CARD_HEIGHT - 13.5,
            );
        run(
            &mut library,
            &mut canvas,
            vec![egui::Event::PointerMoved(trash)],
            true,
        );
        run(&mut library, &mut canvas, vec![button(trash, true)], true);
        run(
            &mut library,
            &mut canvas,
            vec![egui::Event::PointerMoved(at)],
            true,
        );
        assert!(
            !LibraryPanel::dragging(&ctx),
            "trash press started a card drag"
        );
        run(&mut library, &mut canvas, vec![button(at, false)], true);
        assert_eq!(library.items.len(), 1);
        assert!(canvas.document_scene().shapes().is_empty());
        begin(&mut library, &mut canvas, at);
        assert!(canvas.document_scene().shapes().is_empty());
        run(&mut library, &mut canvas, vec![button(at, false)], true);
        let shapes = canvas.document_scene().shapes();
        assert_eq!(shapes.len(), 2);
        let center = shapes[0].bounds.union(shapes[1].bounds).center();
        assert!((center.x - expected.x).abs() < 0.001 && (center.y - expected.y).abs() < 0.001);
        assert_eq!(
            canvas
                .document_scene()
                .group_of(shapes[0].id)
                .unwrap()
                .len(),
            2
        );
        canvas.history_action(false);
        assert!(canvas.document_scene().shapes().is_empty());
        canvas.history_action(true);
        assert_eq!(canvas.document_scene().shapes().len(), 2);
        // Releasing on a panel, outside the viewport, or after Escape must do nothing.
        for dest in [overlay.center(), start, Pos2::new(-5., 410.)] {
            // Move to a canvas point first, ensuring a real drag even when returning to the card.
            begin(&mut library, &mut canvas, at);
            run(
                &mut library,
                &mut canvas,
                vec![egui::Event::PointerMoved(dest)],
                true,
            );
            run(&mut library, &mut canvas, vec![button(dest, false)], true);
            assert_eq!(canvas.document_scene().shapes().len(), 2);
            assert!(!LibraryPanel::dragging(&ctx));
        }
        begin(&mut library, &mut canvas, at);
        run(
            &mut library,
            &mut canvas,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            true,
        );
        run(&mut library, &mut canvas, vec![button(at, false)], true);
        assert_eq!(canvas.document_scene().shapes().len(), 2);
        begin(&mut library, &mut canvas, at);
        run(&mut library, &mut canvas, vec![button(at, false)], false);
        assert_eq!(canvas.document_scene().shapes().len(), 2);
    }

    /// Opening and re-opening request focus once. Pointer insertion keeps search usable.
    #[test]
    fn library_search_focus_on_open_and_after_pointer_insert() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 700.));
        let utility = Rect::from_min_size(Pos2::new(700., 24.), Vec2::new(276., 60.));
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, WorldRect::new(0., 0., 50., 50.))
            .unwrap();
        let mut panel = LibraryPanel {
            open: false,
            focus_search: false,
            path: Err("test does not access the real Library".into()),
            items: vec![LibraryItem {
                name: "Rectangle".into(),
                scene,
            }],
            load_failed: false,
            notice: None,
            search: String::new(),
            context: None,
            pending: None,
            name: String::new(),
            thumbnails: HashMap::new(),
        };
        let frame = |panel: &mut LibraryPanel, events| {
            let mut inserted = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| inserted = panel.paint(ui, screen, utility, Palette::new(false)),
            );
            output.textures_delta.clear();
            inserted
        };
        let id = egui::Id::unique("drawcraft-library-search");
        panel.set_open(true);
        frame(&mut panel, vec![]);
        // The initial invisible area sizing pass must not lose the pending focus.
        frame(&mut panel, vec![egui::Event::Text("Rect".into())]);
        assert!(ctx.memory(|m| m.has_focus(id)));
        assert_eq!(panel.search, "Rect");
        let at = panel.bounds(screen, utility).min + Vec2::new(40., 143.);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut panel, vec![egui::Event::PointerMoved(at)]);
        frame(&mut panel, vec![button(true)]);
        assert!(frame(&mut panel, vec![button(false)]).is_some());
        frame(&mut panel, vec![egui::Event::Text("a".into())]);
        assert_eq!(panel.search, "Recta");
        // A deliberate focus change should not be overridden every paint.
        ctx.memory_mut(|m| m.surrender_focus(id));
        frame(&mut panel, vec![]);
        assert!(!ctx.memory(|m| m.has_focus(id)));
        panel.set_open(false);
        frame(&mut panel, vec![]);
        panel.set_open(true);
        frame(&mut panel, vec![]);
        assert!(ctx.memory(|m| m.has_focus(id)));
    }

    /// Repeated and mixed click placement avoids overlap at both normal and zoomed views,
    /// leaving individual inserts editable and undoable.
    #[test]
    fn library_click_inserts_nearby_without_stacking() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 800.));
        let mut small = Scene::default();
        small
            .add_shape(ShapeKind::Rectangle, WorldRect::new(10., 10., 55., 55.))
            .unwrap();
        let mut large = Scene::default();
        let a = large
            .add_shape(ShapeKind::Circle, WorldRect::new(0., 0., 60., 50.))
            .unwrap();
        let b = large
            .add_shape(ShapeKind::Rectangle, WorldRect::new(70., 0., 105., 55.))
            .unwrap();
        assert!(large.group_shapes(&[a.id, b.id]));
        for zoom in [0, 2] {
            let mut canvas = ShapeCanvas::default();
            if zoom != 0 {
                canvas.zoom_step(screen, zoom, 0.);
            }
            let mut placed: Vec<Rect> = Vec::new();
            for fragment in [&small, &small, &large, &small, &large, &small] {
                let start = canvas.document_scene().shapes().len();
                canvas.insert_library(fragment, screen, screen).unwrap();
                let view = canvas.view(screen);
                let new_shapes = &canvas.document_scene().shapes()[start..];
                let bounds = new_shapes
                    .iter()
                    .map(|s| view.project_rect(s.bounds))
                    .reduce(|a, b| a.union(b))
                    .unwrap();
                if placed.is_empty() {
                    assert!(bounds.center().distance(screen.center()) < 0.5);
                }
                assert!(screen.contains_rect(bounds));
                assert!(
                    placed
                        .iter()
                        .all(|previous| !previous.expand(5.).intersects(bounds.expand(5.)))
                );
                if new_shapes.len() > 1 {
                    assert!(canvas.document_scene().group_of(new_shapes[0].id).is_some());
                }
                placed.push(bounds);
            }
            let before = canvas.document_scene().shapes().len();
            canvas.history_action(false);
            assert_eq!(canvas.document_scene().shapes().len(), before - 1);
            canvas.history_action(true);
            assert_eq!(canvas.document_scene().shapes().len(), before);
        }
    }

    /// Real press/release on the approved grid inserts the stored scene, not a thumbnail.
    #[test]
    fn library_grid_inserts_saved_item_and_preserves_panel_geometry() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 700.));
        let utility = Rect::from_min_size(Pos2::new(700., 24.), Vec2::new(276., 60.));
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, WorldRect::new(0., 0., 50., 50.))
            .unwrap();
        let mut library = LibraryPanel {
            open: true,
            focus_search: false,
            path: Err("test does not access the real Library".into()),
            items: vec![LibraryItem {
                name: "Rectangle".into(),
                scene: scene.clone(),
            }],
            load_failed: false,
            notice: None,
            search: String::new(),
            context: None,
            pending: None,
            name: String::new(),
            thumbnails: HashMap::new(),
        };
        let frame = |library: &mut LibraryPanel, events: Vec<egui::Event>| {
            let mut inserted = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    inserted = library.paint(ui, screen, utility, Palette::new(false));
                },
            );
            output.textures_delta.clear();
            inserted
        };
        frame(&mut library, vec![]);
        frame(&mut library, vec![]);
        let panel = ctx
            .memory(|m| m.area_rect(egui::Id::unique("drawcraft-library")))
            .unwrap();
        assert!((panel.width() - WIDTH).abs() < 1.);
        assert!(screen.contains_rect(panel));
        assert!((panel.height() - (HEADER + CARD_HEIGHT + PAD)).abs() < 1.);
        assert!(panel.bottom() < screen.bottom() - 100.);
        let at = panel.min + Vec2::new(40., 143.);
        let click = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut library, vec![egui::Event::PointerMoved(at)]);
        frame(&mut library, vec![click(true)]);
        assert_eq!(frame(&mut library, vec![click(false)]), Some(scene));
        assert_eq!(library.items.len(), 1);
        library.items.clear();
        frame(&mut library, vec![]);
        assert!(
            (library.bounds(screen, utility).height() - (HEADER + EMPTY_HEIGHT + PAD)).abs() < 1.
        );
        library.items = (0..30)
            .map(|i| LibraryItem {
                name: format!("Item {i}"),
                scene: Scene::default(),
            })
            .collect();
        assert_eq!(
            library.bounds(screen, utility).bottom(),
            screen.bottom() - 24.
        );
        // An overflowing collection must paint the actual narrow, opaque dark thumb.
        let paint = |library: &mut LibraryPanel, events: Vec<egui::Event>| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    library.paint(ui, screen, utility, Palette::new(false));
                },
            )
        };
        // Headless painter tests intentionally do not upload GPU texture deltas.
        // Let the native scrollbar appearance animation settle before checking its final width.
        for _ in 0..30 {
            paint(&mut library, vec![]).textures_delta.clear();
        }
        let mut output = paint(&mut library, vec![]);
        output.textures_delta.clear();
        let thumb = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Rect(r)
                    if r.fill == Palette::new(false).text
                        && (r.rect.width() - 6.).abs() < 1.
                        && r.rect.height() > 12. =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("Overflow must paint a dark six-point scrollbar thumb");
        // Move onto the thumb and verify actual animated paint, including the darker color.
        paint(
            &mut library,
            vec![egui::Event::PointerMoved(thumb.center())],
        )
        .textures_delta
        .clear();
        for _ in 0..30 {
            paint(&mut library, vec![]).textures_delta.clear();
        }
        let mut output = paint(&mut library, vec![]);
        output.textures_delta.clear();
        assert!(
            output.shapes.iter().any(|s| match &s.shape {
                egui::Shape::Rect(r) =>
                    r.fill == Color32::BLACK
                        && (r.rect.width() - 9.).abs() < 1.
                        && r.rect.height() > 12.,
                _ => false,
            }),
            "Hovered scrollbar must be wider and black"
        );
        let canvas = ShapeCanvas::default();
        let occupied = [library.bounds(screen, utility), utility];
        let dismiss = |library: &mut LibraryPanel, pos: Pos2| {
            let _out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events: vec![
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: egui::Modifiers::NONE,
                        },
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ui| library.dismiss_on_empty_canvas(ui, screen, &occupied, &canvas),
            );
        };
        dismiss(&mut library, occupied[0].center());
        assert!(library.open, "Library clicks must stay open");
        dismiss(&mut library, Pos2::new(100., 400.));
        assert!(
            !library.open,
            "Single blank canvas click must close Library"
        );
    }
}
