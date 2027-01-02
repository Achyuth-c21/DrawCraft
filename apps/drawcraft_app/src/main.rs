//! Native DrawCraft desktop UI with shared-engine shape drawing.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};
use std::sync::Arc;

mod icons;
// The presentation laser is a temporary, non-document overlay.
mod laser;
// Native file-picker state remains independent of all existing toolbar controls.
mod image_import;
// Native document operations share a background file adapter.
mod document_files;
// The desktop shell owns file-manager requests, separate from the shared scene/storage crates.
mod desktop_open;
// The approved document menu is a separate, theme-aware overlay.
mod document_menu;
use document_files::{DocumentFiles, FileAction, FileResult};
// Keep selected-image and path live rendering independent of the existing shape raster cache.
mod interaction_overlay;
// Renamed the rectangle-only adapter to reflect its shared shape behavior.
mod raster_worker;
mod shape_canvas;
// Shared view transform keeps all document tools in world coordinates.
mod canvas_view;
#[cfg(target_os = "linux")]
mod linux_pinch;
// Native text input is isolated from existing toolbar and transform gestures.
mod text_editor;
// LaTeX suggestions are an independent native input component.
mod latex_autocomplete;
// Plain table-cell editing stays separate from standalone text.
mod table_editor;
// The approved custom color picker is shared by stroke and fill controls.
mod color_picker;
// Contextual object properties dispatch shared engine appearance commands.
mod properties;
// The Library UI owns the shared right-click selection menu and local catalog state.
mod library_panel;
// The approved Export Image dialog routes to the dedicated file exporter.
mod export_panel;
// Reuse the approved shape picker without changing toolbar dimensions.
mod modal_state;
mod native_dialogs;
use native_dialogs::NativeDialogs;
mod shape_picker;
use icons::paint_icon;
use modal_state::ModalState;

// Shared panel metrics in logical screen points, taken from the approved design.
const BUTTON_W: f32 = 56.0;
const BUTTON_H: f32 = 48.0;
const GAP: f32 = 5.0;
const PAD: f32 = 6.0;
const MARGIN: f32 = 24.0;
// At the full-title threshold the filename can collapse to a single menu button.
const TOOLS_WIDTH: f32 = 2.0 * PAD + 12.0 * BUTTON_W + 11.0 * GAP + 12.0;
const TITLE_WIDTH: f32 = 252.0;
const MENU_WIDTH: f32 = 48.0 + 2.0 * PAD;
const UTILITY_WIDTH: f32 = 2.0 * PAD + 4.0 * BUTTON_W + 3.0 * GAP;
// Hide the title only when there is too little room for a useful text fragment.
// Leave enough room for a meaningful name fragment beside the menu icon.
const MIN_TITLE_WITH_TEXT: f32 = 132.0;
// Compact only the horizontal width of the 16 top tool and utility buttons.
// Keep their normal height and the approved gaps; compact icons only below this threshold.
const MIN_BUTTON_W: f32 = 44.0;
const COMPACT_THRESHOLD: f32 = 2.0 * MARGIN + MENU_WIDTH + TOOLS_WIDTH + UTILITY_WIDTH + 2.0 * GAP;
const MIN_WINDOW_WIDTH: f32 = COMPACT_THRESHOLD - 16.0 * (BUTTON_W - MIN_BUTTON_W);

/// Visual icon identifiers shared by the toolbar and other floating controls.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Icon {
    Menu,
    NewDrawing,
    OpenDrawing,
    RecentDrawings,
    SaveDrawing,
    Collaborate,
    Settings,
    Lock,
    Hand,
    Select,
    Rectangle,
    // Identify the triangle artwork in the existing shape slot, not a new toolbar position.
    Triangle,
    Circle,
    Arrow,
    Line,
    Pen,
    Text,
    Image,
    Table,
    Eraser,
    Laser,
    Grid,
    Library,
    Moon,
    Sun,
    Export,
    Minus,
    Plus,
    Undo,
    Redo,
    Trash,
}

// Display order and shortcut hints; tool behavior will be supplied by the engine later.
const TOOLS: [(Icon, &str, &str); 12] = [
    (Icon::Lock, "Lock", "Q"),
    (Icon::Hand, "Hand", "H"),
    (Icon::Select, "Select", "S"),
    (Icon::Rectangle, "Rectangle", "R"),
    (Icon::Arrow, "Arrow", "A"),
    (Icon::Line, "Line", "L"),
    (Icon::Pen, "Pen", "7"),
    (Icon::Text, "Text", "T"),
    (Icon::Image, "Image", "I"),
    (Icon::Table, "Table", "3"),
    (Icon::Eraser, "Eraser", "E"),
    (Icon::Laser, "Laser", "8"),
];

/// The theme tokens shared by canvas, panels, buttons, and labels.
#[derive(Clone, Copy)]
struct Palette {
    // Base drawing surface and the floating panel background.
    canvas: Color32,
    panel: Color32,
    // Normal and selected control treatments.
    border: Color32,
    button: Color32,
    active: Color32,
    active_border: Color32,
    // Primary labels, hints, and unavailable controls.
    text: Color32,
    secondary: Color32,
    disabled: Color32,
    // Subtle canvas guide lines.
    grid: Color32,
}

impl Palette {
    /// Select a complete, consistent palette for the current theme.
    fn new(dark: bool) -> Self {
        let c = Color32::from_rgb;
        if dark {
            Self {
                canvas: c(23, 24, 27),
                panel: c(36, 38, 42),
                border: c(61, 64, 71),
                button: c(48, 50, 55),
                active: c(69, 74, 82),
                active_border: c(125, 137, 152),
                text: c(236, 238, 242),
                secondary: c(172, 176, 186),
                disabled: c(99, 103, 115),
                grid: c(46, 49, 55),
            }
        } else {
            Self {
                canvas: Color32::WHITE,
                panel: Color32::WHITE,
                border: c(227, 228, 233),
                button: c(239, 239, 243),
                active: c(233, 236, 239),
                active_border: c(133, 142, 153),
                text: c(32, 33, 36),
                secondary: c(117, 119, 128),
                disabled: c(165, 167, 173),
                grid: c(233, 234, 237),
            }
        }
    }
}

/// Desktop UI state; drawing data belongs in the engine and scene.
struct DrawCraft {
    // Selected toolbar tool; shape input is forwarded to the shared drawing engine.
    active: Icon,
    // The approved shared shape slot remembers the chosen shape even after Select.
    shape_picker: shape_picker::ShapePicker,
    // Track a pending image dialog/decoding task without blocking the canvas.
    image_import: image_import::ImageImport,
    // Native save/open path, dirty baseline and menu visibility.
    files: DocumentFiles,
    desktop_open: desktop_open::OpenRequests,
    modal: ModalState,
    allow_close: bool,
    // Remember an OS close intent while another modal/worker owns document input.
    pending_close: bool,
    // A successful Save resumes this pending action.
    after_save: Option<FileAction>,
    // Drawing state lives in the shared engine; the adapter handles desktop presentation.
    shape_canvas: shape_canvas::ShapeCanvas,
    properties: properties::PropertiesPanel,
    library: library_panel::LibraryPanel,
    export: export_panel::ExportPanel,
    #[cfg(target_os = "linux")]
    native_pinch: Option<linux_pinch::LinuxPinch>,
    // Preview the two visual settings directly in the blank canvas.
    dark: bool,
    grid: bool,
}
// Start from the same empty, light-mode canvas shown in the base design.
impl Default for DrawCraft {
    fn default() -> Self {
        Self {
            active: Icon::Select,
            // Start with Rectangle displayed and the hover menu closed; Select remains active.
            shape_picker: shape_picker::ShapePicker::default(),
            // No image dialog is open when DrawCraft starts.
            image_import: image_import::ImageImport::default(),
            files: DocumentFiles::default(),
            desktop_open: desktop_open::OpenRequests::default(),
            modal: ModalState::default(),
            allow_close: false,
            pending_close: false,
            after_save: None,
            // Initialize the same shared engine and raster cache under the generalized name.
            shape_canvas: shape_canvas::ShapeCanvas::default(),
            properties: properties::PropertiesPanel::default(),
            library: library_panel::LibraryPanel::default(),
            export: export_panel::ExportPanel::default(),
            #[cfg(target_os = "linux")]
            native_pinch: None,
            dark: false,
            grid: false,
        }
    }
}

/// Draw the consistent outer border and rounded background of a floating panel.
fn panel(p: &egui::Painter, rect: Rect, colors: Palette, scale: f32) {
    // Scale panel chrome consistently with its controls at narrow window widths.
    p.rect(
        rect,
        CornerRadius::same((12.0 * scale).round() as u8),
        colors.panel,
        Stroke::new(scale, colors.border),
        StrokeKind::Inside,
    );
}

/// Paint a shared icon button and return whether the enabled control was clicked.
fn button(
    ui: &mut egui::Ui,
    rect: Rect,
    icon: Icon,
    key: &str,
    name: &str,
    state: (bool, bool),
    colors: Palette,
) -> bool {
    // The pair contains selected and enabled state.
    let (active, enabled) = state;
    // All of a button's visual geometry follows the same scale as its hit area.
    let scale = rect.height() / BUTTON_H;
    // Register the hit area independently of the icon painting. Disabled controls only hover.
    let r = ui.interact(
        rect,
        // The shared shape slot does not change identity when its label/icon changes.
        ui.scope_id().with(if shape_picker::is_shape(icon) {
            "shape-slot"
        } else {
            name
        }),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    // A painted icon is not an accessible button unless the response supplies
    // its real label, enabled and selected state independently of hover text.
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, enabled && ui.is_enabled(), active, name)
    });
    // Use the selected and hover theme tokens consistently across the toolbar.
    let fill = if active || (enabled && r.hovered()) {
        colors.active
    } else {
        colors.button
    };
    ui.painter().rect(
        rect,
        CornerRadius::same((8.0 * scale).round() as u8),
        fill,
        // Keyboard focus must be visible without the pointer hovering.
        if active || (enabled && r.has_focus()) {
            Stroke::new(scale.max(1.), colors.active_border)
        } else {
            Stroke::NONE
        },
        StrokeKind::Inside,
    );
    // Middle and utility icons retain their original size until their button width
    // begins compacting. The hamburger has a distinct 48-point design width.
    let icon_scale = if icon == Icon::Menu {
        scale
    } else {
        scale.min(rect.width() / BUTTON_W)
    };
    paint_icon(
        ui.painter(),
        rect.center(),
        icon,
        icon_scale,
        if enabled {
            colors.text
        } else {
            colors.disabled
        },
    );
    // Shortcut badges are optional on the main drawing tools only.
    if !key.is_empty() {
        ui.painter().text(
            Pos2::new(rect.right() - 13.0 * scale, rect.top() + 40.5 * scale),
            Align2::LEFT_CENTER,
            key,
            FontId::proportional(9.0 * scale),
            colors.secondary,
        );
    }
    // The shape popup supplies its own labels instead of a competing tooltip.
    if shape_picker::is_shape(icon) {
        r.clicked() && enabled
    } else {
        r.on_hover_text(name).clicked() && enabled
    }
}

/// Draw one centered line without clipping into neighboring controls; truncate with an ellipsis.
fn title_label(
    p: &egui::Painter,
    at: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) {
    let fits = |value: &str| {
        p.layout_no_wrap(value.to_owned(), font.clone(), color)
            .size()
            .x
            <= max_width
    };
    let mut label = text.to_owned();
    if !fits(&label) {
        // Pop whole Unicode characters, so truncated filenames remain valid UTF-8.
        while !label.is_empty() && !fits(&format!("{label}…")) {
            label.pop();
        }
        // An ellipsis with no filename characters communicates nothing.
        if label.is_empty() {
            return;
        }
        label.push('…');
    }
    if fits(&label) {
        p.text(at, Align2::CENTER_CENTER, label, font, color);
    }
}

/// Use normal button widths until the left panel and the inter-panel gaps run out of room.
fn toolbar_button_width(width: f32) -> f32 {
    (BUTTON_W - (COMPACT_THRESHOLD - width).max(0.0) / 16.0).max(MIN_BUTTON_W)
}

/// Compute a single top row; the middle and right buttons narrow together only when needed.
fn toolbar_layout(screen: Rect) -> [Rect; 3] {
    // A fixed outer margin consumed all available width at 48 points or less,
    // producing zero/negative font and panel scales. Shrink the margin with the
    // viewport, retaining the original 24pt at normal window sizes.
    let margin = MARGIN
        .min(screen.width() * 0.25)
        .min(screen.height() * 0.25);
    let top = screen.top() + margin;
    let button_width = toolbar_button_width(screen.width());
    let tools_width = 2.0 * PAD + 12.0 * button_width + 11.0 * GAP + 12.0;
    let utility_width = 2.0 * PAD + 4.0 * button_width + 3.0 * GAP;
    // Retain the title's one-row budget so it never expands as the window shrinks.
    let available_title = screen.width() - 2.0 * margin - TOOLS_WIDTH - UTILITY_WIDTH - 2.0 * GAP;
    let title_width = if available_title >= MIN_TITLE_WITH_TEXT {
        available_title.min(TITLE_WIDTH)
    } else {
        MENU_WIDTH
    };
    // A compositor may force less than the native minimum; keep that fallback safe.
    let needed = title_width + tools_width + utility_width + 2.0 * GAP;
    let scale = ((screen.width() - 2.0 * margin) / needed)
        .min((screen.height() - margin) / 60.0)
        .min(1.0);
    let height = 60.0 * scale;
    let title = Rect::from_min_size(
        Pos2::new(screen.left() + margin, top),
        Vec2::new(title_width * scale, height),
    );
    let utility = Rect::from_min_size(
        Pos2::new(screen.right() - margin - utility_width * scale, top),
        Vec2::new(utility_width * scale, height),
    );
    // Stay centered whenever possible; slide toward the collapsed menu only as the right gap closes.
    let width = tools_width * scale;
    let left_min = title.right() + GAP * scale;
    let left_max = utility.left() - GAP * scale - width;
    let left = (screen.center().x - width / 2.0)
        .max(left_min)
        .min(left_max);
    let tools = Rect::from_min_size(Pos2::new(left, top), Vec2::new(width, height));
    [title, tools, utility]
}

/// Bottom controls occupy exactly their visible rectangles; leave the gap as canvas.
fn bottom_panel_rects(screen: Rect) -> [Rect; 2] {
    // The native minimum normally prevents this. If a compositor forces an
    // impossibly small viewport, hide bottom controls rather than drawing
    // clipped buttons over the top toolbar. Keyboard actions still work.
    if screen.width() < 2. * MARGIN + 194. + 12. + 129.
        || screen.height() < 2. * MARGIN + 120. + GAP
    {
        return [Rect::NOTHING; 2];
    }
    let zoom = Rect::from_min_size(
        Pos2::new(screen.left() + MARGIN, screen.bottom() - MARGIN - 60.),
        Vec2::new(194., 60.),
    );
    let history = Rect::from_min_size(
        Pos2::new(zoom.right() + 12., zoom.top()),
        Vec2::new(129., 60.),
    );
    [zoom, history]
}

/// Position a drawing tool without changing its height or the gaps between controls.
fn tool_button_rect(panel: Rect, index: usize, button_width: f32, scale: f32) -> Rect {
    let dividers = [1, 9].into_iter().filter(|&i| i <= index).count();
    let x = PAD + index as f32 * (button_width + GAP) + dividers as f32 * 6.0;
    Rect::from_min_size(
        panel.min + Vec2::new(x, PAD) * scale,
        Vec2::new(button_width, BUTTON_H) * scale,
    )
}

/// Keep both separators aligned with the progressively compacted drawing tools.
fn tool_dividers(panel: Rect, button_width: f32, scale: f32) -> impl Iterator<Item = Pos2> {
    [1, 9].into_iter().map(move |i| {
        let button = tool_button_rect(panel, i, button_width, scale);
        button.min + Vec2::new(-6.0, 6.0) * scale
    })
}

// eframe provides the window and UI frame; the engine owns editing logic.
impl eframe::App for DrawCraft {
    /// Keep the window clear pass consistent with DrawCraft's selected canvas theme.
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        Palette::new(self.dark).canvas.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let colors = Palette::new(self.dark);
        let screen = ui.max_rect();
        // Acquire native handles on this window's UI thread before any action
        // can start a file worker. Never ask a worker for a window handle.
        let dialogs = NativeDialogs::parented(frame);
        self.files.set_dialogs(dialogs.clone());
        self.export.set_dialogs(dialogs);
        // Drain Wayland even when a minimized surface returns early. The factor
        // belongs to this frame, never a later visible or modal-free frame.
        #[cfg(target_os = "linux")]
        let native_factor = self.native_pinch.as_ref().map(|pinch| pinch.factor());
        // Apply completed file operations before drawing the next frame.
        if let Some(result) = self.files.poll() {
            self.apply_file_result(result, ui.ctx());
        }
        // Native file requests use the same asynchronous file loader as the File menu.
        // If this window already contains work, open the requested document separately.
        if !self.files.busy()
            && !self.image_import.busy()
            && !self.export.open()
            && !self.modal.dialog_open()
            && !self.library.naming()
            && let Some(path) = self.desktop_open.take(ui.ctx())
        {
            // Opening a separate window must not finish native input in this one.
            let dirty = self.files.dirty_at(
                self.shape_canvas.document_scene(),
                self.shape_canvas.document_stamp(),
            ) || self.shape_canvas.has_pending_text();
            if self.files.is_named() || dirty {
                if let Err(error) = desktop_open::new_window(&path) {
                    self.modal.show_notice(error);
                }
            } else {
                self.start_file_worker(FileAction::OpenPath(path), ui.ctx());
            }
        }
        // Guard unsaved changes on ordinary operating-system window close.
        self.handle_window_close(ui.input(|i| i.viewport().close_requested()), ui.ctx());
        self.document_shortcuts(ui);
        // Consume the decoded asset once and place it centered in the unchanged canvas.
        if !self.files.busy()
            && let Some(result) = self.image_import.poll(screen)
        {
            match result {
                Ok(Some(image)) => {
                    let bounds = self.shape_canvas.image_placement(&image, screen);
                    self.shape_canvas.add_image(image.asset, bounds);
                    self.active = Icon::Select;
                }
                Ok(None) => {} // The user canceled the picker; no object is created.
                Err(message) => self.modal.show_notice(format!("Image import: {message}")),
            }
        }

        // A minimized/temporarily zero-size surface has no drawable or interactive
        // area. File polling above still completes; never pass invalid geometry to egui.
        if !screen.is_finite() || !screen.is_positive() {
            return;
        }
        // Compute panel placement together so resizing cannot make them overlap.
        let [title_rect, tools_rect, utility_rect] = toolbar_layout(screen);
        let scale = title_rect.height() / 60.0;

        // Preserve the two actual painted panels, not one union that makes the
        // transparent 12-point canvas gap unclickable.
        let [zoom_rect, history_rect] = bottom_panel_rects(screen);
        // Replace the inline panel array with one shared list so drawing and selection
        // both exclude the exact same control areas from gesture starts.
        // A visible hover popup must also block canvas presses, so choosing a shape never
        // starts a draft or clears an existing selection beneath the popup.
        let button_width = toolbar_button_width(screen.width());
        // The shape slot is the fourth toolbar button, so use its exact existing hit area.
        let anchor = tool_button_rect(tools_rect, 3, button_width, scale);
        let popup = if self.canvas_modal_open() || self.image_import.busy() {
            // Modal surfaces own input; stale hover/keyboard popup state cannot consume their keys.
            self.shape_picker.close();
            None
        } else {
            self.shape_picker.occupied_rect(ui, anchor, tools_rect)
        };
        // The properties panel follows the selected object and shares its input exclusion rectangle.
        let props = self.shape_canvas.selected_properties(screen);
        let props_rect = self.properties.panel_bounds(
            title_rect,
            self.shape_canvas.view(screen),
            props,
            ui.input(|i| i.pointer.hover_pos()),
            egui::Popup::is_any_open(ui.ctx()),
        );
        // Share the exact Library/context-menu bounds with canvas gesture routing.
        let library_rect = self
            .library
            .open
            .then(|| self.library.bounds(screen, utility_rect));
        // One registry for the visible control geometry. The final slot
        // is populated after the context menu processes this frame's input.
        const PROPERTIES_SLOT: usize = 6;
        const CONTEXT_SLOT: usize = 8;
        let mut occupied = [
            title_rect,
            tools_rect,
            utility_rect,
            zoom_rect,
            history_rect,
            popup.unwrap_or(Rect::NOTHING),
            props_rect.unwrap_or(Rect::NOTHING),
            library_rect.unwrap_or(Rect::NOTHING),
            Rect::NOTHING,
        ];
        self.library.interact_context(
            ui,
            screen,
            &occupied[..CONTEXT_SLOT],
            // Context menu and canvas gesture routing share the same modal policy.
            self.active == Icon::Select
                && !library_panel::LibraryPanel::dragging(ui.ctx())
                && !self.canvas_modal_open()
                && !self.image_import.busy()
                && !self.property_popup_open(ui.ctx()),
            &self.shape_canvas,
        );
        occupied[CONTEXT_SLOT] = self.library.context_bounds().unwrap_or(Rect::NOTHING);
        // A blank canvas click dismisses Library only when no popup owns that click.
        if !self.modal.is_open() && !self.property_popup_open(ui.ctx()) && !self.files.busy() {
            self.library
                .dismiss_on_empty_canvas(ui, screen, &occupied, &self.shape_canvas);
        }
        // Navigation owns its gesture before editing tools receive pointer events.
        let blocked = self.canvas_modal_open();
        // The custom picker owns canvas input while its floating surface is open.
        let property_popup = self.property_popup_open(ui.ctx());
        // Read context geometry before entering the input lock. The picker
        // uses the same content rectangle when painting its foreground area.
        let picker_screen = ui.ctx().content_rect();
        // An outside press on actual blank canvas dismisses both contextual
        // panels in this frame. Preserve the existing popup gate for the rest
        // of the press, so it cannot also select, draw or start a marquee.
        if !blocked
            && !egui::Popup::is_any_open(ui.ctx())
            && self.properties.picker_open()
            && let (Some(selected), Some(rect)) = (props, props_rect)
            && ui.input(|i| {
                i.pointer.primary_pressed()
                    && i.pointer.interact_pos().is_some_and(|pos| {
                        screen.contains(pos)
                            && !occupied.iter().any(|r| r.contains(pos))
                            && !self.properties.picker_contains(rect, picker_screen, pos)
                            && self.shape_canvas.empty_at(screen, pos)
                    })
            })
        {
            let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if let Some(style) = self.properties.finish_picker(selected.style, cancel) {
                self.shape_canvas
                    .apply_property(selected.id, properties::PropertyAction::Style(style));
            }
            self.shape_canvas.clear_selection();
            ui.ctx().request_repaint();
        }
        // A Library drag owns the pointer, including the release frame.
        let library_dragging = library_panel::LibraryPanel::dragging(ui.ctx());
        // Native Wayland bypasses egui's modal event handling, so apply the same
        // gate as navigation before forwarding any gesture into the canvas.
        #[cfg(target_os = "linux")]
        if let Some(factor) = native_factor {
            self.shape_canvas
                .add_native_pinch(factor, blocked || property_popup || library_dragging);
        }
        let navigation = !blocked
            && !property_popup
            && !library_dragging
            && self.shape_canvas.interact_navigation(
                ui,
                screen,
                &occupied,
                self.active == Icon::Hand,
            );
        // Keep a paint-only canvas layer below the existing controls. This
        // lets controls process the current input before the scene is painted,
        // without drawing ink over widgets or changing their hit-test layer.
        let control_layer = ui.layer_id();
        let canvas_layer =
            egui::LayerId::new(control_layer.order, control_layer.id.with("canvas-ink"));
        ui.ctx().set_sublayer(canvas_layer, control_layer);
        let canvas_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("canvas-ink")
                .layer_id(canvas_layer)
                .max_rect(screen),
        );
        // Grid and content use the transform after this frame's navigation events.
        self.paint_canvas(&canvas_ui, screen, colors);
        if blocked || navigation || property_popup || library_dragging {
            // No stale eraser cursor should remain underneath a modal or Library drag.
            self.shape_canvas.clear_eraser_cursor();
            // No document changes during file dialogs or camera-only navigation.
        } else if self.shape_canvas.interact_laser(
            ui,
            screen,
            &occupied,
            self.active == Icon::Laser,
        ) {
            // Keep the presentation tool active.
            // Erasing consumes its own canvas gesture and stays active for consecutive objects.
        } else if self.shape_canvas.interact_eraser(
            ui,
            screen,
            &occupied,
            self.active == Icon::Eraser,
        ) {
            // The eraser remains selected until the user chooses another tool.
            // Text clicks and keyboard editing take priority over drawing or selecting beneath them.
        } else if self.shape_canvas.interact_table(
            ui,
            screen,
            &occupied,
            self.active == Icon::Select,
        ) || self.shape_canvas.interact_text(
            ui,
            screen,
            &occupied,
            self.active == Icon::Text,
            self.active == Icon::Select,
        ) {
            self.active = Icon::Select;
        } else if self
            .shape_canvas
            // Map the shape, path, Pen and table tools to the shared canvas gesture handler.
            .interact(
                ui,
                screen,
                &occupied,
                match self.active {
                    Icon::Rectangle => Some(drawcraft_scene::ShapeKind::Rectangle),
                    Icon::Triangle => Some(drawcraft_scene::ShapeKind::Triangle),
                    Icon::Circle => Some(drawcraft_scene::ShapeKind::Circle),
                    // Wire the existing toolbar buttons to the shared directed shape gesture.
                    Icon::Line => Some(drawcraft_scene::ShapeKind::Line),
                    Icon::Arrow => Some(drawcraft_scene::ShapeKind::Arrow),
                    // Connect the existing Pen button without adding or redesigning controls.
                    Icon::Pen => Some(drawcraft_scene::ShapeKind::Pen),
                    // Table placement uses the shared shape gesture and scene.
                    Icon::Table => Some(drawcraft_scene::ShapeKind::Table),
                    // Other tools must not begin a drawing gesture.
                    _ => None,
                },
            )
        {
            // Shape tools return to Select after a successful drawing gesture.
            self.active = Icon::Select;
        } else {
            // Only Select handles movement; creating a shape consumes its release event.
            self.shape_canvas.interact_selection(
                ui,
                screen,
                &occupied,
                self.active == Icon::Select,
            );
        }
        // Finish editor transitions before rendering; otherwise the old
        // hidden-content texture survives for one blank frame after close.
        if !blocked {
            self.shape_canvas
                .prepare_text_editor(ui, screen, &[history_rect, title_rect]);
            self.shape_canvas.prepare_table_editor(
                ui,
                screen,
                &[history_rect, title_rect],
                &occupied,
            );
        }
        // Overlay native text editing on the canvas before painting the unchanged floating panels.
        // An active file/menu/modal surface owns input, including presses that
        // would otherwise commit a text draft behind the confirmation.
        ui.scope(|ui| {
            if blocked {
                ui.disable();
            }
            self.shape_canvas.paint_text_editor(ui, screen, colors.text);
            self.shape_canvas
                .paint_table_editor(ui, screen, colors.text);
        });

        // Disable control activation while a native document dialog owns the input.
        if self.export.open() || self.files.busy() || self.modal.dialog_open() {
            ui.disable();
        }
        // Reuse the width calculated for popup hit testing above.
        self.paint_title_panel(ui, title_rect, colors, scale);
        // Resolve current-frame property edits before painting the scene; the engine owns committed geometry.
        let selected = self.shape_canvas.selected_properties(screen);
        let view = self.shape_canvas.view(screen);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let props_rect = self.properties.panel_bounds(
            title_rect,
            view,
            selected,
            pointer,
            egui::Popup::is_any_open(ui.ctx()),
        );
        occupied[PROPERTIES_SLOT] = props_rect.unwrap_or(Rect::NOTHING);
        if let (Some(selected), Some(r)) = (selected, props_rect) {
            // A compositor-forced tiny viewport may have no feasible panel.
            if r.is_positive() {
                if let Some(action) = self.properties.paint(ui, r, colors, selected) {
                    // Retain the rectangle that actually received a font-size step
                    // before engine reflow changes the selected object's bounds.
                    self.properties
                        .remember_font_step(selected, &action, view, r, pointer);
                    self.shape_canvas.apply_property(selected.id, action);
                    ui.ctx().request_repaint();
                }
            } else {
                self.properties.close_picker();
            }
        } else {
            // Never retain the picker after a document change or deselection.
            self.properties.close_picker();
        }
        // Paint the current gesture's draft, not the previous frame's value.
        // The draft remains render-only and release still records one edit.
        let property_preview = self
            .shape_canvas
            .selected_properties(screen)
            .and_then(|selected| self.properties.preview_style(selected));
        self.shape_canvas.set_property_preview(property_preview);
        self.shape_canvas.paint(&canvas_ui, screen, colors.text);
        self.shape_canvas
            .paint_selection_box(&canvas_ui, screen, colors.active_border);
        self.shape_canvas
            .paint_table_guide(&canvas_ui, screen, colors.text);
        self.shape_canvas
            .paint_eraser_cursor(&canvas_ui, screen, colors.text);
        self.shape_canvas.paint_laser(&canvas_ui, screen);
        self.paint_tools_panel(ui, tools_rect, colors, button_width, scale, frame);
        self.paint_utility_panel(ui, utility_rect, colors, button_width, scale);
        if zoom_rect.is_positive() {
            self.paint_bottom_panels(ui, screen, colors, zoom_rect, history_rect);
        }
        // The right-click menu owns both Library and collective selection actions.
        if !self.export.open() {
            self.library
                .paint_selection_context(ui, screen, colors, &mut self.shape_canvas);
        }
        // Paint the approved Library on top of the canvas and dispatch insertion through the engine.
        if !self.export.open()
            && let Some(fragment) = self.library.paint(ui, screen, utility_rect, colors)
        {
            // Place click-insertions in the uncovered canvas, not underneath the
            // right Library panel or top/bottom toolbar. Drop positions remain exact.
            let right = self.library.bounds(screen, utility_rect).left() - 12.;
            let available = Rect::from_min_max(
                Pos2::new(
                    screen.left() + 12.,
                    title_rect
                        .bottom()
                        .max(tools_rect.bottom())
                        .max(utility_rect.bottom())
                        + 12.,
                ),
                Pos2::new(
                    right.min(screen.right() - 12.),
                    zoom_rect.top().min(history_rect.top()) - 12.,
                ),
            );
            let available = if available.is_positive() {
                available
            } else {
                screen
            };
            if let Err(message) = self
                .shape_canvas
                .insert_library(&fragment, screen, available)
            {
                self.modal.show_notice(message);
            } else {
                self.active = Icon::Select;
            }
            ui.ctx().request_repaint();
        }
        // Library paints after the canvas, so the same-frame drag payload is
        // available here. Only a release outside every overlay becomes a drop.
        if let Some((fragment, at)) = self.library.finish_drag(
            ui,
            screen,
            &occupied,
            !blocked
                && !property_popup
                && !self.image_import.busy()
                && !self.canvas_modal_open()
                && !self.property_popup_open(ui.ctx()),
        ) {
            if let Err(message) = self.shape_canvas.insert_library_at(&fragment, screen, at) {
                self.modal.show_notice(message);
            } else {
                self.active = Icon::Select;
            }
            ui.ctx().request_repaint();
        }
        self.export.paint(ui, screen, colors);
        // Unsaved-change confirmation is inside DrawCraft, never hidden behind the desktop window.
        if let Some(action) = self.modal.confirmation() {
            // Escape cancels without choosing a destructive action.
            let mut choice = ui
                .ctx()
                .input(|i| i.key_pressed(egui::Key::Escape))
                .then_some(3);
            let overwrite = match action {
                FileAction::SaveTo(path) => Some(path.display().to_string()),
                _ => None,
            };
            egui::Window::new(if overwrite.is_some() {
                "Replace drawing?"
            } else {
                "Unsaved drawing"
            })
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ui.ctx(), |ui| {
                if let Some(path) = overwrite {
                    ui.label(format!("Replace {path}?"));
                    ui.horizontal(|ui| {
                        if ui.button("Replace").clicked() {
                            choice = Some(1);
                        }
                        if ui.button("Cancel").clicked() {
                            choice = Some(3);
                        }
                    });
                } else {
                    ui.label("Save changes before leaving this drawing?");
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            choice = Some(1);
                        }
                        if ui.button("Discard changes").clicked() {
                            choice = Some(2);
                        }
                        if ui.button("Cancel").clicked() {
                            choice = Some(3);
                        }
                    });
                }
            });
            if let Some(choice) = choice {
                self.resolve_file_confirmation(choice, ui.ctx());
            }
        }
        // In-app feedback avoids native error dialogs appearing behind the main window.
        if let Some(message) = self.modal.notice().map(str::to_owned) {
            egui::Window::new("Drawing file")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ui.ctx(), |ui| {
                    ui.set_max_width(420.);
                    ui.label(message);
                    if ui.button("OK").clicked() {
                        self.modal.dismiss_notice();
                    }
                });
        }
    }
}

impl DrawCraft {
    /// Modal owners blocking document gestures. Image decoding has a separate
    /// worker lifetime: the existing interaction gate may still allow the canvas
    /// after its native chooser closes.
    fn canvas_modal_open(&self) -> bool {
        self.export.open() || self.library.naming() || self.files.busy() || self.modal.is_open()
    }

    /// Native menus and the custom color picker both own pointer/keyboard input.
    fn property_popup_open(&self, ctx: &egui::Context) -> bool {
        egui::Popup::is_any_open(ctx) || self.properties.picker_open()
    }

    /// Paint the canvas background and optional visual grid.
    fn paint_canvas(&self, ui: &egui::Ui, screen: Rect, colors: Palette) {
        // Fill the full viewport before drawing floating controls on top.
        ui.painter().rect_filled(screen, 0, colors.canvas);

        // The reference grid follows canvas panning but retains its screen spacing at every zoom.
        if self.grid {
            canvas_view::paint_grid(ui.painter(), self.shape_canvas.view(screen), colors.grid);
        }
    }

    /// Retain a close request until the existing document coordinator can accept it.
    fn handle_window_close(&mut self, requested: bool, ctx: &egui::Context) {
        if requested && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            // A repeated OS request during its own save/confirmation does not
            // create a second close intent after the user cancels that decision.
            if !self.modal.confirming_close() && !matches!(self.after_save, Some(FileAction::Close))
            {
                self.pending_close = true;
            }
        }
        // The old handler canceled the OS event and then discarded Close if
        // a worker or dialog was busy. Clear only after the action is accepted.
        if self.pending_close
            && !self.allow_close
            && !self.export.open()
            && !self.library.naming()
            && self.start_file_action(FileAction::Close, ctx)
        {
            self.pending_close = false;
        }
    }

    /// Route document-level keyboard actions independently from platform window events.
    fn document_shortcuts(&mut self, ui: &egui::Ui) {
        // Both native combo popups and the custom picker own their keyboard
        // input. File/history actions must not appear behind either surface.
        if !self.export.open()
            && !self.files.busy()
            && !self.modal.dialog_open()
            && !self.property_popup_open(ui.ctx())
        {
            // Consume the more specific Save As shortcut before the ordinary Save shortcut.
            let action = ui.input_mut(|i| {
                if i.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::S,
                ) {
                    Some(FileAction::SaveAs)
                } else if i.consume_key(egui::Modifiers::COMMAND, egui::Key::S) {
                    Some(FileAction::Save)
                } else if i.consume_key(egui::Modifiers::COMMAND, egui::Key::O) {
                    Some(FileAction::Open)
                } else if i.consume_key(egui::Modifiers::COMMAND, egui::Key::N) {
                    Some(FileAction::New)
                } else {
                    None
                }
            });
            if let Some(action) = action {
                self.start_file_action(action, ui.ctx());
            }
            // File actions can start a dialog in this frame; don't forward undo
            // after opening one, or while the Library's own text input is active.
            if !self.files.busy() && !self.modal.is_open() && !self.library.editing(ui.ctx()) {
                self.shape_canvas.history_shortcuts(ui);
                // Object commands share the same modal and Library focus gate as history.
                // Select/Paste/Duplicate return to Select so the handles are immediately usable.
                if !self.image_import.busy() && self.library.context_bounds().is_none() {
                    match self.shape_canvas.selection_shortcuts(ui) {
                        Ok(true) => self.active = Icon::Select,
                        Ok(false) => {}
                        Err(error) => self.modal.show_notice(error),
                    }
                }
            }
        }
    }

    /// Capture completed edits and start one native document operation.
    /// Return whether the coordinator accepted the request.
    fn start_file_action(&mut self, action: FileAction, ctx: &egui::Context) -> bool {
        if self.files.busy() || self.image_import.busy() || self.modal.dialog_open() {
            return false;
        }
        self.modal.close_menu();
        // Check dirty state before committing any editor. A Cancel or failed Open
        // must leave the live text draft exactly where the user was typing.
        let leaving = matches!(
            action,
            FileAction::New | FileAction::Open | FileAction::OpenPath(_) | FileAction::Close
        );
        if leaving
            && (self.files.dirty_at(
                self.shape_canvas.document_scene(),
                self.shape_canvas.document_stamp(),
            ) || self.shape_canvas.has_pending_text())
        {
            self.modal = ModalState::Confirm(action);
        } else {
            self.start_file_worker(action, ctx);
        }
        true
    }

    /// Resolve the existing Save/Discard/Cancel dialog without committing a draft on discard.
    fn resolve_file_confirmation(&mut self, choice: u8, ctx: &egui::Context) {
        let Some(action) = self.modal.take_confirmation() else {
            return;
        };
        if matches!(action, FileAction::SaveTo(_)) {
            if choice == 1 {
                self.start_file_worker(action, ctx);
            } else {
                // Canceling a normalized replacement leaves the old file and
                // the live text draft untouched, including a pending leave.
                self.after_save = None;
            }
            return;
        }
        if choice == 1 {
            self.after_save = Some(action);
            self.start_file_action(FileAction::Save, ctx);
        } else if choice == 2 {
            // Discard applies only after successful replacement. Use the same
            // snapshot policy as a clean Open; the worker doesn't need old ink.
            self.start_file_worker(action, ctx);
        }
    }

    /// All accepted file operations share one snapshot policy, including
    /// desktop-open requests, confirmed discard, and the Save As second stage.
    fn start_file_worker(&mut self, action: FileAction, ctx: &egui::Context) {
        let scene = self.file_action_scene(&action);
        self.files.start(action, scene, ctx);
    }

    /// Apply a worker result only after it has succeeded; keep the saved
    /// baseline and current document unchanged on cancellation or failure.
    fn apply_file_result(
        &mut self,
        result: Result<Option<FileResult>, String>,
        ctx: &egui::Context,
    ) {
        match result {
            Ok(Some(FileResult::ConfirmSaveDestination(path))) => {
                self.modal = ModalState::Confirm(FileAction::SaveTo(path));
            }
            Ok(Some(FileResult::SaveDestination(path))) => {
                // A confirmed chooser result is the first time we commit
                // the editor and capture pixels/data for the write worker.
                let action = FileAction::SaveTo(path);
                self.start_file_worker(action, ctx);
            }
            Ok(Some(FileResult::Saved(path, scene))) => {
                self.files.saved(path, scene);
                if let Some(action) = self.after_save.take() {
                    self.start_file_action(action, ctx);
                }
            }
            Ok(Some(FileResult::Opened(path, scene, baseline))) => {
                match self.shape_canvas.open_document(scene) {
                    Ok(()) => {
                        self.files.saved(path, *baseline);
                        self.active = Icon::Select;
                    }
                    Err(message) => self.modal.show_notice(message),
                }
            }
            Ok(Some(FileResult::New)) => {
                match self
                    .shape_canvas
                    .open_document(drawcraft_scene::Scene::default())
                {
                    Ok(()) => {
                        self.files.new_document();
                        self.active = Icon::Select;
                    }
                    Err(message) => self.modal.show_notice(message),
                }
            }
            Ok(Some(FileResult::Close)) => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Ok(None) => {
                self.after_save = None;
            }
            Err(message) => {
                self.after_save = None;
                self.modal.show_notice(message);
            }
        }
    }

    /// Capture the current document input for the requested file operation.
    fn file_action_scene(&mut self, action: &FileAction) -> drawcraft_scene::Scene {
        match action {
            // Choosing a destination consumes no document snapshot. Previously
            // opening a canceled Save As committed the text/cell draft anyway.
            FileAction::SaveAs => drawcraft_scene::Scene::default(),
            FileAction::Save if !self.files.is_named() => drawcraft_scene::Scene::default(),
            FileAction::Save | FileAction::SaveTo(_) => self.shape_canvas.document_snapshot(),
            // Open/New/Close never use the current scene in the worker. Keep
            // the live document untouched until the operation succeeds, without
            // cloning a potentially huge drawing just to discard that clone.
            _ => drawcraft_scene::Scene::default(),
        }
    }

    /// Paint the menu and available filename/folder text within the title panel.
    fn paint_title_panel(
        &mut self,
        ui: &mut egui::Ui,
        title_rect: Rect,
        colors: Palette,
        scale: f32,
    ) {
        let top = title_rect.top();
        let p = ui.painter().clone();
        // Title panel: hamburger menu plus the current document name and folder.
        panel(&p, title_rect, colors, scale);
        let menu = Rect::from_min_size(
            title_rect.min + Vec2::splat(PAD) * scale,
            Vec2::new(48., BUTTON_H) * scale,
        );
        if button(
            ui,
            menu,
            Icon::Menu,
            "",
            "Menu",
            (self.modal.menu_open(), !self.files.busy()),
            colors,
        ) {
            self.modal.toggle_menu();
        }
        // Draw the exact approved 190-by-265 menu below the full title panel.
        if self.modal.menu_open() {
            let mut open = true;
            let action = document_menu::paint(ui, title_rect, colors, scale, &mut open);
            if !open {
                self.modal.close_menu();
            }
            if let Some(action) = action {
                self.start_file_action(action, ui.ctx());
            }
        }
        // Show the title and folder whenever the allocated panel has space to do so.
        if title_rect.width() / scale >= MIN_TITLE_WITH_TEXT - 0.01 {
            let x = title_rect.left() + 78. * scale;
            p.line_segment(
                [
                    Pos2::new(x - 15. * scale, top + 16. * scale),
                    Pos2::new(x - 15. * scale, top + 44. * scale),
                ],
                Stroke::new(1., colors.border),
            );
            let label_width = title_rect.right() - x - PAD * scale;
            // Center the two labels within the space reserved for text, not the menu.
            let label_x = x + label_width / 2.;
            // Center both labels as one compact text block beside the menu button.
            let label_center = title_rect.center().y;
            title_label(
                &p,
                Pos2::new(label_x, label_center - 8. * scale),
                &self.files.title(),
                FontId::new(16. * scale, egui::FontFamily::Name("Inter SemiBold".into())),
                colors.text,
                label_width,
            );
            title_label(
                &p,
                Pos2::new(label_x, label_center + 8. * scale),
                &self.files.folder(),
                FontId::proportional(11.5 * scale),
                colors.secondary,
                label_width,
            );
        }
    }

    /// Paint the drawing tools and update the selected tool when clicked.
    fn paint_tools_panel(
        &mut self,
        ui: &mut egui::Ui,
        tools_rect: Rect,
        colors: Palette,
        button_width: f32,
        scale: f32,
        frame: &eframe::Frame,
    ) {
        let p = ui.painter().clone();
        // Main toolbar: maintain equal button sizes and five-point spacing.
        panel(&p, tools_rect, colors, scale);
        // At narrow widths, reduce only horizontal button size; never create another row.
        for at in tool_dividers(tools_rect, button_width, scale) {
            p.rect_filled(
                Rect::from_min_size(at, Vec2::new(1.0, 36.0) * scale),
                0,
                colors.border,
            );
        }
        for (i, (icon, name, key)) in TOOLS.iter().enumerate() {
            let rect = tool_button_rect(tools_rect, i, button_width, scale);
            // The Rectangle slot now represents the current shape; other buttons are unchanged.
            if *icon == Icon::Rectangle {
                let shape = self.shape_picker.chosen;
                // Preserve the original rectangle shortcut hint; popup rows show names only.
                if button(
                    ui,
                    rect,
                    shape,
                    if shape == Icon::Rectangle { key } else { "" },
                    shape_picker::shape_name(shape),
                    // Highlight the shared slot for any active shape; keep it clickable.
                    (shape_picker::is_shape(self.active), true),
                    colors,
                ) {
                    // Clicking the displayed icon activates that shape for the next canvas drag.
                    self.active = shape;
                }
            } else if button(
                ui,
                rect,
                *icon,
                key,
                name,
                (self.active == *icon, true),
                colors,
            ) {
                // Clicking Image opens the system file picker instead of starting a shape drag.
                if *icon == Icon::Image {
                    self.image_import.open(ui.ctx(), frame);
                    self.active = Icon::Select;
                } else {
                    self.active = *icon;
                }
            }
        }
        // Append the popup beneath the original slot, without allocating any new toolbar space.
        if let Some(shape) = self.shape_picker.show(ui, colors) {
            // Selecting a popup row activates that shape without creating an object yet.
            self.active = shape;
        }
    }

    /// Paint the right panel and handle the preview-only grid and theme toggles.
    fn paint_utility_panel(
        &mut self,
        ui: &mut egui::Ui,
        utility_rect: Rect,
        colors: Palette,
        button_width: f32,
        scale: f32,
    ) {
        let p = ui.painter().clone();
        // Utilities retain their original order. Grid and theme are local preview toggles.
        panel(&p, utility_rect, colors, scale);
        for (i, (icon, name, active)) in [
            (Icon::Grid, "Grid", self.grid),
            (Icon::Library, "Library", self.library.open),
            (
                if self.dark { Icon::Sun } else { Icon::Moon },
                if self.dark { "Light mode" } else { "Dark mode" },
                self.dark,
            ),
            (Icon::Export, "Export", self.export.open()),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::from_min_size(
                utility_rect.min + Vec2::new(PAD + i as f32 * (button_width + GAP), PAD) * scale,
                Vec2::new(button_width, BUTTON_H) * scale,
            );
            // Export must not open with an empty selection; other utility buttons remain enabled.
            let enabled = icon != Icon::Export || self.shape_canvas.can_export_selection();
            if button(ui, rect, icon, "", name, (active, enabled), colors) {
                match icon {
                    Icon::Grid => self.grid = !self.grid,
                    Icon::Library => self.library.set_open(!self.library.open),
                    Icon::Export => {
                        // Full-document snapshots included unrelated objects. The shared selection
                        // fragment drives preview, PNG, SVG and embedded scene identically.
                        match self.shape_canvas.export_selection() {
                            Ok(scene) => {
                                self.library.set_open(false);
                                self.export.show(scene, self.files.title());
                            }
                            Err(message) => self.modal.show_notice(message),
                        }
                    }

                    Icon::Sun | Icon::Moon => {
                        self.dark = !self.dark;
                        // Native popups, tooltips and editors follow the app's
                        // chosen theme instead of an unrelated system default.
                        ui.ctx().set_theme(if self.dark {
                            egui::Theme::Dark
                        } else {
                            egui::Theme::Light
                        });
                    }
                    _ => {}
                }
            }
        }
    }

    /// Paint the zoom and live history controls along the bottom-left edge.
    fn paint_bottom_panels(
        &mut self,
        ui: &mut egui::Ui,
        screen: Rect,
        colors: Palette,
        zoom_rect: Rect,
        history_rect: Rect,
    ) {
        let p = ui.painter().clone();
        // Reuse the two rectangles already used for canvas input.
        panel(&p, zoom_rect, colors, 1.0);
        let minus = Rect::from_min_size(
            zoom_rect.min + Vec2::splat(PAD),
            Vec2::new(BUTTON_W, BUTTON_H),
        );
        let value = Rect::from_min_size(
            minus.min + Vec2::new(BUTTON_W + GAP, 0.),
            Vec2::new(60., BUTTON_H),
        );
        let plus = Rect::from_min_size(
            value.min + Vec2::new(60. + GAP, 0.),
            Vec2::new(BUTTON_W, BUTTON_H),
        );
        // Zoom buttons change the real viewport about its center, within 10–500%.
        if button(
            ui,
            minus,
            Icon::Minus,
            "",
            "Zoom out",
            (false, true),
            colors,
        ) {
            self.shape_canvas
                .zoom_step(screen, -10, ui.input(|i| i.time));
            ui.ctx().request_repaint();
        }
        p.rect_filled(value, CornerRadius::same(8), colors.button);
        p.text(
            value.center(),
            Align2::CENTER_CENTER,
            format!("{}%", self.shape_canvas.zoom_percent()),
            FontId::new(13., egui::FontFamily::Name("Inter Medium".into())),
            colors.text,
        );
        if button(ui, plus, Icon::Plus, "", "Zoom in", (false, true), colors) {
            self.shape_canvas
                .zoom_step(screen, 10, ui.input(|i| i.time));
            ui.ctx().request_repaint();
        }
        // History buttons retain the approved design, enabled only when available.
        panel(&p, history_rect, colors, 1.0);
        for (i, (icon, name)) in [(Icon::Undo, "Undo"), (Icon::Redo, "Redo")]
            .into_iter()
            .enumerate()
        {
            let r = Rect::from_min_size(
                history_rect.min + Vec2::new(PAD + i as f32 * (BUTTON_W + GAP), PAD),
                Vec2::new(BUTTON_W, BUTTON_H),
            );
            let redo = i == 1;
            let enabled = self.shape_canvas.can_history(redo);
            if button(ui, r, icon, "", name, (false, enabled), colors) {
                self.shape_canvas.history_action(redo);
                ui.ctx().request_repaint();
            }
        }
    }
}

/// Load the approved Inter faces before the first frame is presented.
fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    // The named Inter faces need the same fallback chain as native proportional
    // text, so unsupported characters do not become missing glyphs in labels.
    let fallback = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (name, bytes) in [
        (
            "Inter Regular",
            include_bytes!("../../../assets/fonts/inter/Inter-Regular.ttf").as_slice(),
        ),
        (
            "Inter Medium",
            include_bytes!("../../../assets/fonts/inter/Inter-Medium.ttf").as_slice(),
        ),
        (
            "Inter SemiBold",
            include_bytes!("../../../assets/fonts/inter/Inter-SemiBold.ttf").as_slice(),
        ),
    ] {
        fonts.font_data.insert(
            name.to_owned(),
            Arc::new(egui::FontData::from_static(bytes)),
        );
        let mut family = vec![name.to_owned()];
        family.extend(fallback.iter().cloned());
        fonts
            .families
            .insert(egui::FontFamily::Name(name.into()), family);
    }
    // Native Serif/Monospace editing used egui's unrelated default faces.
    // Resolve the same primary system faces as the renderer, sharing their
    // existing font bytes. Keep fallback chains if a system face is unavailable.
    for (kind, name, fallback_kind) in [
        (
            drawcraft_scene::style::TextFamily::Serif,
            "DrawCraft Serif",
            egui::FontFamily::Proportional,
        ),
        (
            drawcraft_scene::style::TextFamily::Monospace,
            "DrawCraft Monospace",
            egui::FontFamily::Monospace,
        ),
        // Use the same bundled face as committed text, rather than a system font.
        (
            drawcraft_scene::style::TextFamily::RougeScript,
            "DrawCraft Rouge Script",
            egui::FontFamily::Proportional,
        ),
        (
            drawcraft_scene::style::TextFamily::Agbalumo,
            "DrawCraft Agbalumo",
            egui::FontFamily::Proportional,
        ),
        (
            drawcraft_scene::style::TextFamily::Chewy,
            "DrawCraft Chewy",
            egui::FontFamily::Proportional,
        ),
        (
            drawcraft_scene::style::TextFamily::Montez,
            "DrawCraft Montez",
            egui::FontFamily::Proportional,
        ),
        (
            drawcraft_scene::style::TextFamily::PlaywriteEs,
            "DrawCraft Playwrite ES",
            egui::FontFamily::Proportional,
        ),
    ] {
        let mut family = fonts
            .families
            .get(&fallback_kind)
            .cloned()
            .unwrap_or_default();
        // Match the committed display fonts' Inter fallback for unsupported
        // glyphs before default egui faces so live text does not jump.
        if matches!(
            kind,
            drawcraft_scene::style::TextFamily::RougeScript
                | drawcraft_scene::style::TextFamily::Agbalumo
                | drawcraft_scene::style::TextFamily::Chewy
                | drawcraft_scene::style::TextFamily::Montez
                | drawcraft_scene::style::TextFamily::PlaywriteEs
        ) {
            family.insert(0, "Inter Regular".into());
        }
        if let Some(face) = drawcraft_render::resolve_text_face(kind) {
            fonts.font_data.insert(
                name.to_owned(),
                Arc::new(egui::FontData::from_blob(Arc::new(face.data), face.index)),
            );
            family.insert(0, name.to_owned());
        }
        fonts
            .families
            .insert(egui::FontFamily::Name(name.into()), family);
    }
    // Put Inter first while keeping egui's fallback fonts for unsupported glyphs.
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "Inter Regular".into());
    ctx.set_fonts(fonts);
}

/// Launch the native preview using the approved logo and wgpu presentation backend.
fn main() -> eframe::Result<()> {
    // Handle terminal information requests before initializing the windowing
    // backend. File-manager launches still pass native, potentially non-UTF8 paths.
    use std::io::Write;
    let mut args = std::env::args_os().skip(1).peekable();
    match args.peek().and_then(|arg| arg.to_str()) {
        Some("--version" | "-V") => {
            // A closed output pipe must not start the GUI or panic.
            let _ = writeln!(
                std::io::stdout().lock(),
                "DrawCraft {}",
                env!("CARGO_PKG_VERSION")
            );
            return Ok(());
        }
        Some("--help" | "-h") => {
            let _ = writeln!(
                std::io::stdout().lock(),
                "DrawCraft {}\nUsage: drawcraft [FILE.drawcraft ...]\n\n  -V, --version  Print version and exit\n  -h, --help     Print help and exit\n\nUse drawcraft-cli --help for headless drawing commands.",
                env!("CARGO_PKG_VERSION")
            );
            return Ok(());
        }
        // A filename explicitly following -- is never treated as an option.
        Some("--") => {
            args.next();
        }
        _ => {}
    }
    let open_requests = desktop_open::OpenRequests::from_args(args);
    // Native drawing, file actions and image export are wired; networking remains deferred.
    let icon = eframe::icon_data::from_png_bytes(include_bytes!(
        "../../../assets/logo/png/app_icon_256.png"
    ))
    .ok()
    .map(Arc::new);
    // Open the preview maximized so the canvas and floating panels can be inspected.
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("DrawCraft")
        .with_app_id("com.github.achyuth_c21.drawcraft")
        .with_inner_size([1440., 900.])
        // Allow shorter tiling layouts; the controls keep their original height.
        .with_min_inner_size([MIN_WINDOW_WIDTH, 360.])
        .with_maximized(true);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    // The desktop shell presents the CPU-rendered canvas and floating controls.
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "DrawCraft",
        options,
        Box::new(move |cc| {
            configure_fonts(&cc.egui_ctx);
            // DrawCraft starts in its approved light theme, including native widgets.
            cc.egui_ctx.set_theme(egui::Theme::Light);
            // Ctrl+plus/minus/zero belongs to the canvas, never the floating interface.
            cc.egui_ctx
                .options_mut(|options| options.zoom_with_keyboard = false);
            cc.egui_ctx.set_zoom_factor(1.);
            #[cfg(target_os = "linux")]
            let mut app = DrawCraft {
                native_pinch: linux_pinch::LinuxPinch::new(cc),
                ..Default::default()
            };
            #[cfg(not(target_os = "linux"))]
            let mut app = DrawCraft::default();
            // No args means a truly blank startup. Explicit opened files are queued for the UI.
            app.desktop_open = open_requests;
            app.shape_canvas.enable_background_render();
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The actual theme button keeps native widget visuals and the window
    /// clear pass in sync with the app palette in both directions.
    #[test]
    fn theme_button_synchronizes_native_widgets_and_clear_color() {
        let ctx = egui::Context::default();
        ctx.set_theme(egui::Theme::Light);
        let mut app = DrawCraft::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let rect = Rect::from_min_size(Pos2::new(500., 20.), Vec2::new(UTILITY_WIDTH, 60.));
        let point = rect.min
            + Vec2::new(
                PAD + 2. * (BUTTON_W + GAP) + BUTTON_W / 2.,
                PAD + BUTTON_H / 2.,
            );
        let run = |app: &mut DrawCraft, events: Vec<egui::Event>| {
            let mut visuals = None;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.paint_utility_panel(ui, rect, Palette::new(app.dark), BUTTON_W, 1.);
                    visuals = Some(ui.visuals().clone());
                },
            );
            out.textures_delta.clear();
            visuals.unwrap()
        };
        let click = |pressed| {
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        for dark in [false, true, false] {
            if dark != app.dark {
                run(&mut app, click(true));
                run(&mut app, click(false));
            }
            let visuals = run(&mut app, vec![]);
            assert_eq!(app.dark, dark);
            assert_eq!(
                ctx.theme(),
                if dark {
                    egui::Theme::Dark
                } else {
                    egui::Theme::Light
                }
            );
            assert_eq!(visuals.dark_mode, dark);
            assert_eq!(
                eframe::App::clear_color(&app, &visuals),
                Palette::new(dark).canvas.to_normalized_gamma_f32()
            );
        }
    }

    /// Check every native width, plus a forced smaller viewport, for clipping or collisions.
    #[test]
    fn top_panels_never_overlap() {
        for width in (MIN_WINDOW_WIDTH as u32..=1920).chain([800]) {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width as f32, 360.0));
            let panels = toolbar_layout(screen);
            let scale = panels[0].height() / 60.0;
            let button_width = toolbar_button_width(width as f32);
            for (i, panel) in panels.iter().enumerate() {
                assert!(screen.contains_rect(*panel));
                assert!((panel.top() - panels[0].top()).abs() < 0.01);
                assert!((panel.height() - panels[0].height()).abs() < 0.01);
                for other in &panels[i + 1..] {
                    assert!(!panel.intersects(*other));
                }
            }
            let buttons: Vec<_> = (0..TOOLS.len())
                .map(|i| tool_button_rect(panels[1], i, button_width, scale))
                .collect();
            for (i, button) in buttons.iter().enumerate() {
                assert!(panels[1].contains_rect(*button));
                for other in &buttons[i + 1..] {
                    assert!(!button.intersects(*other));
                }
            }
            if width >= MIN_WINDOW_WIDTH as u32 {
                assert!((panels[0].height() - 60.0).abs() < 0.01);
            }
        }
    }

    /// Native button widths change monotonically; the title never expands while narrowing.
    #[test]
    fn compact_width_and_title_are_monotonic() {
        let mut last_width = 0.0;
        let mut last_title = 0.0;
        for width in MIN_WINDOW_WIDTH as u32..=1920 {
            let panels = toolbar_layout(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(width as f32, 360.0),
            ));
            let button_width = toolbar_button_width(width as f32);
            assert!(button_width >= last_width);
            assert!(panels[0].width() + 0.01 >= last_title);
            last_width = button_width;
            last_title = panels[0].width();
        }
        assert_eq!(toolbar_button_width(960.0), 46.0);
        assert_eq!(toolbar_button_width(COMPACT_THRESHOLD), BUTTON_W);
        assert_eq!(toolbar_button_width(MIN_WINDOW_WIDTH), MIN_BUTTON_W);
    }
}

#[cfg(test)]
mod stability_layout_tests {
    use super::*;

    /// Even compositor-forced tiny positive viewports must produce valid contained panels.
    #[test]
    fn tiny_toolbar_layout_uses_positive_scale() {
        for width in [1., 16., 32., 48., 49., 80.] {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 200.));
            for panel in toolbar_layout(screen) {
                assert!(
                    panel.is_positive() && screen.contains_rect(panel),
                    "width {width}: {panel:?}"
                );
            }
        }
    }
}

#[cfg(test)]
mod stability_shortcut_tests {
    use super::*;

    /// An open native popup owns keyboard input. A dirty drawing must not
    /// start New until the popup is dismissed and a fresh shortcut is pressed.
    #[test]
    fn file_shortcuts_wait_for_popup_dismissal() {
        let ctx = egui::Context::default();
        let mut app = DrawCraft::default();
        let mut scene = drawcraft_scene::Scene::default();
        scene
            .add_shape(
                drawcraft_scene::ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(100., 100., 200., 200.),
            )
            .unwrap();
        app.shape_canvas.open_document(scene).unwrap();
        assert!(app.files.dirty(app.shape_canvas.document_scene()));
        let id = egui::Id::unique("test-property-popup");
        let key = |pressed| egui::Event::Key {
            key: egui::Key::N,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers {
                command: true,
                ctrl: true,
                ..Default::default()
            },
        };
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.document_shortcuts(ui);
                },
            );
            out.textures_delta.clear();
            app.modal.confirmation().is_some()
        };
        egui::Popup::open_id(&ctx, id);
        assert!(
            !frame(vec![key(true)]),
            "popup must not start a file action"
        );
        egui::Popup::close_id(&ctx, id);
        frame(vec![key(false)]);
        assert!(frame(vec![key(true)]), "ordinary shortcuts must still work");
    }
}

#[cfg(test)]
mod stability_close_tests {
    use super::*;

    /// A close blocked by an error notice must survive until it can start;
    /// it must not bypass the existing document-close coordinator.
    #[test]
    fn close_request_survives_busy_modal() {
        let ctx = egui::Context::default();
        let mut app = DrawCraft {
            modal: ModalState::Notice {
                message: "test notice".into(),
                resume: None,
            },
            ..Default::default()
        };
        app.handle_window_close(true, &ctx);
        assert!(app.pending_close);
        assert!(!app.files.busy());
        app.modal.dismiss_notice();
        app.handle_window_close(false, &ctx);
        assert!(!app.pending_close);
        assert!(app.files.busy());
        // Poll only the test's no-op Close worker; never close a real window.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            if let Some(result) = app.files.poll() {
                assert!(matches!(result, Ok(Some(FileResult::Close))));
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
    }
}

#[cfg(test)]
mod stability_cancel_file_tests {
    use super::*;

    /// A dirty text draft triggers confirmation without modifying the scene.
    /// Canceling that confirmation must leave both editor and draft active.
    #[test]
    fn canceled_new_preserves_uncommitted_text() {
        let ctx = egui::Context::default();
        let mut app = DrawCraft::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let pos = Pos2::new(200., 200.);
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.shape_canvas.interact_text(ui, screen, &[], true, false);
                    app.shape_canvas.prepare_text_editor(ui, screen, &[]);
                    app.shape_canvas
                        .paint_text_editor(ui, screen, Color32::BLACK);
                },
            );
            out.textures_delta.clear();
        };
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(pos), button(true)]);
        frame(vec![button(false)]);
        frame(vec![egui::Event::Text("draft to preserve".into())]);
        assert!(app.shape_canvas.has_pending_text());
        assert!(app.shape_canvas.document_scene().shapes().is_empty());
        let title = Rect::from_min_size(Pos2::new(24., 24.), Vec2::new(220., 60.));
        let menu = title.center();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                focused: true,
                events: vec![
                    egui::Event::PointerMoved(menu),
                    egui::Event::PointerButton {
                        pos: menu,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                app.shape_canvas.prepare_text_editor(ui, screen, &[title]);
                app.shape_canvas
                    .paint_text_editor(ui, screen, Color32::BLACK);
            },
        );
        out.textures_delta.clear();
        assert!(app.shape_canvas.has_pending_text());
        assert!(app.shape_canvas.document_scene().shapes().is_empty());
        assert!(app.start_file_action(FileAction::New, &ctx));
        assert!(matches!(app.modal.confirmation(), Some(FileAction::New)));
        assert!(app.shape_canvas.document_scene().shapes().is_empty());
        // The actual modal-click frame must not commit the draft behind the panel.
        let outside = Pos2::new(400., 350.);
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                focused: true,
                events: vec![
                    egui::Event::PointerMoved(outside),
                    egui::Event::PointerButton {
                        pos: outside,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                ui.disable();
                app.shape_canvas.prepare_text_editor(ui, screen, &[]);
                app.shape_canvas
                    .paint_text_editor(ui, screen, Color32::BLACK);
            },
        );
        out.textures_delta.clear();
        assert!(app.shape_canvas.document_scene().shapes().is_empty());
        // The real Cancel branch clears the confirmation without starting a file worker.
        app.resolve_file_confirmation(3, &ctx);
        assert!(app.shape_canvas.has_pending_text());
        assert!(!app.files.busy());
    }
}

#[cfg(test)]
mod stability_toolbar_focus_tests {
    use super::*;

    /// Inspect the real desktop frame's accessibility tree, including inactive
    /// history controls that must be named but not actionable.
    #[test]
    fn toolbar_accessibility_tree_exposes_roles_and_history_state() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        configure_fonts(&ctx);
        let mut app = DrawCraft::default();
        let mut frame = eframe::Frame::_new_kittest();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 800.));
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                focused: true,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        out.textures_delta.clear();
        let tree = out
            .platform_output
            .accesskit_update
            .expect("accessibility tree");
        let node = |name| {
            tree.nodes
                .iter()
                .find(|(_, node)| node.label() == Some(name))
                .map(|(_, node)| node)
                .unwrap_or_else(|| panic!("missing accessible {name}"))
        };
        for name in ["Select", "Rectangle", "Undo", "Redo"] {
            assert_eq!(node(name).role(), egui::accesskit::Role::Button);
        }
        assert_eq!(
            node("Select").toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        assert!(node("Rectangle").supports_action(egui::accesskit::Action::Click));
        for name in ["Undo", "Redo"] {
            assert!(
                node(name).is_disabled(),
                "{name} must expose disabled state"
            );
            assert!(!node(name).supports_action(egui::accesskit::Action::Click));
        }
    }

    /// Actual Tab traversal displays the focused toolbar control's outline
    /// and never focuses the disabled Export button.
    #[test]
    fn tab_traversal_moves_visible_focus_and_skips_disabled_controls() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let colors = Palette::new(false);
        let rects = [100., 165., 230.]
            .map(|x| Rect::from_min_size(Pos2::new(x, 100.), Vec2::new(BUTTON_W, BUTTON_H)));
        let ids = std::cell::Cell::new([egui::Id::NULL; 3]);
        let run = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    ids.set([
                        ui.scope_id().with("Grid"),
                        ui.scope_id().with("shape-slot"),
                        ui.scope_id().with("Export"),
                    ]);
                    button(ui, rects[0], Icon::Grid, "", "Grid", (false, true), colors);
                    button(
                        ui,
                        rects[1],
                        Icon::Rectangle,
                        "",
                        "Rectangle",
                        (false, true),
                        colors,
                    );
                    button(
                        ui,
                        rects[2],
                        Icon::Export,
                        "",
                        "Export",
                        (false, false),
                        colors,
                    );
                },
            );
            out.textures_delta.clear();
            out.shapes
        };
        let tab = |pressed| egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        run(vec![]);
        let mut visited = [false; 2];
        for _ in 0..6 {
            run(vec![tab(true), tab(false)]);
            let shapes = run(vec![]);
            let focused = ctx.memory(|m| m.focused());
            let ids = ids.get();
            assert_ne!(focused, Some(ids[2]));
            for i in 0..2 {
                if focused == Some(ids[i]) {
                    visited[i] = true;
                    assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect == rects[i] && r.stroke.width > 0. && r.stroke.color == colors.active_border)));
                }
            }
        }
        assert_eq!(visited, [true, true]);
    }

    /// The shared shape slot has one identity even when its displayed icon changes.
    /// A keyboard-focused toolbar button must visibly expose that focus.
    #[test]
    fn shape_slot_keeps_keyboard_focus_and_draws_outline() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let rect = Rect::from_min_size(Pos2::new(100., 100.), Vec2::new(BUTTON_W, BUTTON_H));
        let colors = Palette::new(false);
        let slot = std::cell::Cell::new(None);
        let frame = |icon, name, request| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    let id = ui.scope_id().with("shape-slot");
                    slot.set(Some(id));
                    if request {
                        ui.memory_mut(|m| m.request_focus(id));
                    }
                    button(ui, rect, icon, "", name, (false, true), colors);
                },
            );
            output.textures_delta.clear();
            output
        };
        frame(Icon::Rectangle, "Rectangle", false);
        frame(Icon::Rectangle, "Rectangle", true);
        let output = frame(Icon::Triangle, "Triangle", false);
        assert!(ctx.memory(|m| m.has_focus(slot.get().unwrap())));
        assert!(output.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Rect(r) if r.rect==rect && r.stroke.width>0. && r.stroke.color==colors.active_border)));
    }
}

#[cfg(test)]
mod stability_bottom_gap_tests {
    use super::*;

    /// The transparent space between separate panels remains ordinary canvas.
    #[test]
    fn bottom_control_gap_is_not_occupied() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let panels = bottom_panel_rects(screen);
        let point = Pos2::new(
            (panels[0].right() + panels[1].left()) / 2.,
            panels[0].center().y,
        );
        assert_eq!(panels[1].left() - panels[0].right(), 12.);
        assert!(!panels.iter().any(|r| r.contains(point)));
        assert!(panels[0].union(panels[1]).contains(point));
    }
}

#[cfg(test)]
mod stability_ui_consistency_tests {
    use super::*;

    /// The snapshot chosen before the Save As picker must not finish the
    /// editor. The chooser can be canceled without saving anything.
    #[test]
    fn save_as_destination_selection_preserves_live_text() {
        let ctx = egui::Context::default();
        let mut app = DrawCraft::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let pos = Pos2::new(100., 100.);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.shape_canvas.interact_text(ui, screen, &[], true, false);
                    app.shape_canvas.prepare_text_editor(ui, screen, &[]);
                    app.shape_canvas
                        .paint_text_editor(ui, screen, Color32::BLACK);
                },
            );
            out.textures_delta.clear();
        };
        frame(vec![egui::Event::PointerMoved(pos), button(true)]);
        frame(vec![button(false)]);
        frame(vec![egui::Event::Text("Unsaved draft".into())]);
        assert!(app.shape_canvas.has_pending_text());
        let scene = app.file_action_scene(&FileAction::SaveAs);
        assert!(
            app.shape_canvas.has_pending_text(),
            "opening picker must not commit draft"
        );
        assert!(app.shape_canvas.document_scene().shapes().is_empty());
        assert!(scene.shapes().is_empty());
        // Unnamed Save uses the same chooser. Confirming a destination, not
        // opening either chooser, creates the real snapshot and one undo step.
        assert!(app.file_action_scene(&FileAction::Save).shapes().is_empty());
        assert!(app.shape_canvas.has_pending_text());
        let confirmed = app.file_action_scene(&FileAction::SaveTo(std::path::PathBuf::from(
            "unused.drawcraft",
        )));
        assert!(!app.shape_canvas.has_pending_text());
        assert_eq!(confirmed.shapes().len(), 1);
        assert_eq!(
            confirmed.text(confirmed.shapes()[0].id),
            Some("Unsaved draft")
        );
    }

    /// Opening or leaving a drawing needs no snapshot of the document being replaced.
    #[test]
    fn non_save_file_actions_do_not_clone_current_drawing() {
        let mut app = DrawCraft::default();
        let mut scene = drawcraft_scene::Scene::default();
        scene
            .add_shape(
                drawcraft_scene::ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(1., 2., 100., 100.),
            )
            .unwrap();
        app.shape_canvas.open_document(scene.clone()).unwrap();
        for action in [
            FileAction::Open,
            FileAction::OpenPath("next.drawcraft".into()),
            FileAction::New,
            FileAction::Close,
        ] {
            assert!(app.file_action_scene(&action).shapes().is_empty());
            assert_eq!(app.shape_canvas.document_scene(), &scene);
        }
    }

    /// Wait for the real native worker, then let the caller apply the result
    /// through the desktop's completion path. Bound waits in tests only.
    fn wait_file_worker(app: &mut DrawCraft) -> Result<Option<FileResult>, String> {
        let started = std::time::Instant::now();
        loop {
            if let Some(result) = app.files.poll() {
                return result;
            }
            assert!(started.elapsed() < std::time::Duration::from_secs(60));
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// Test-owned directory, removed on normal return and assertion failure.
    struct NativeOpenTestDir(std::path::PathBuf);
    impl NativeOpenTestDir {
        fn new(label: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("drawcraft-native-{label}-{}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for NativeOpenTestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn marker_scene() -> drawcraft_scene::Scene {
        let mut scene = drawcraft_scene::Scene::default();
        scene
            .add_shape(
                drawcraft_scene::ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(1., 2., 100., 100.),
            )
            .unwrap();
        scene
    }

    fn edit_open_document(app: &mut DrawCraft) {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        app.shape_canvas
            .insert_library_at(&marker_scene(), screen, screen.center())
            .unwrap();
    }

    #[test]
    fn normalized_save_requires_explicit_replacement_and_preserves_cancelled_work() {
        let dir = NativeOpenTestDir::new("normalized-save");
        let path = dir.0.join("chosen.drawcraft");
        let old = marker_scene();
        drawcraft_storage::save(&path, &old).unwrap();
        assert!(native_dialogs::needs_replace_confirmation(
            &dir.0.join("chosen"),
            &path
        ));
        let ctx = egui::Context::default();
        let mut app = DrawCraft::default();
        app.shape_canvas.open_document(old.clone()).unwrap();
        app.files.saved(path.clone(), old.clone());
        edit_open_document(&mut app);
        let edited = app.shape_canvas.document_scene().clone();
        app.after_save = Some(FileAction::New);
        app.apply_file_result(
            Ok(Some(FileResult::ConfirmSaveDestination(path.clone()))),
            &ctx,
        );
        assert!(matches!(app.modal.confirmation(), Some(FileAction::SaveTo(p)) if p == &path));
        assert_eq!(drawcraft_storage::load(&path).unwrap(), old);
        app.resolve_file_confirmation(3, &ctx);
        assert!(!app.files.busy() && app.after_save.is_none());
        assert_eq!(app.shape_canvas.document_scene(), &edited);
        assert_eq!(drawcraft_storage::load(&path).unwrap(), old);
        app.apply_file_result(
            Ok(Some(FileResult::ConfirmSaveDestination(path.clone()))),
            &ctx,
        );
        app.resolve_file_confirmation(1, &ctx);
        let result = wait_file_worker(&mut app);
        app.apply_file_result(result, &ctx);
        assert_eq!(drawcraft_storage::load(&path).unwrap(), edited);
        assert!(!app.files.dirty(app.shape_canvas.document_scene()));
    }

    /// A dirty, named drawing remains editable if the user cancels or the
    /// chosen file is missing. Successful replacement resets history and baseline.
    #[test]
    fn dirty_discard_open_keeps_state_until_success_and_tracks_undo() {
        let dir = NativeOpenTestDir::new("discard");
        let old_path = dir.0.join("old.drawcraft");
        let next_path = dir.0.join("next.drawcraft");
        let old = marker_scene();
        let mut next = drawcraft_scene::Scene::default();
        next.add_shape(
            drawcraft_scene::ShapeKind::Circle,
            drawcraft_scene::Rect::new(10., 20., 60., 70.),
        )
        .unwrap();
        drawcraft_storage::save(&old_path, &old).unwrap();
        drawcraft_storage::save(&next_path, &next).unwrap();
        let mut app = DrawCraft::default();
        let ctx = egui::Context::default();
        app.shape_canvas.open_document(old.clone()).unwrap();
        app.files.saved(old_path, old.clone());
        edit_open_document(&mut app);
        let edited = app.shape_canvas.document_scene().clone();
        assert!(app.files.dirty(&edited));
        assert!(app.start_file_action(FileAction::OpenPath(next_path.clone()), &ctx));
        app.resolve_file_confirmation(3, &ctx);
        assert!(!app.files.busy());
        assert_eq!(app.shape_canvas.document_scene(), &edited);
        // Exercise the actual Cancel result from the picker and a failed worker load.
        app.apply_file_result(Ok(None), &ctx);
        assert_eq!(app.files.title(), "old.drawcraft");
        assert!(app.start_file_action(FileAction::OpenPath(dir.0.join("missing.drawcraft")), &ctx));
        app.resolve_file_confirmation(2, &ctx);
        assert_eq!(app.shape_canvas.document_scene(), &edited);
        let result = wait_file_worker(&mut app);
        assert!(result.is_err());
        app.apply_file_result(result, &ctx);
        assert_eq!(app.files.title(), "old.drawcraft");
        assert_eq!(app.shape_canvas.document_scene(), &edited);
        assert!(app.files.dirty(&edited));
        app.shape_canvas.history_action(false);
        assert_eq!(app.shape_canvas.document_scene(), &old);
        assert!(!app.files.dirty(&old));
        app.shape_canvas.history_action(true);
        assert_eq!(app.shape_canvas.document_scene(), &edited);
        app.modal.dismiss_notice();
        assert!(app.start_file_action(FileAction::OpenPath(next_path), &ctx));
        assert!(app.modal.confirmation().is_some());
        app.resolve_file_confirmation(2, &ctx);
        assert_eq!(app.shape_canvas.document_scene(), &edited);
        let result = wait_file_worker(&mut app);
        app.apply_file_result(result, &ctx);
        assert_eq!(app.files.title(), "next.drawcraft");
        assert_eq!(app.shape_canvas.document_scene(), &next);
        assert!(!app.files.dirty(&next));
        assert!(!app.shape_canvas.can_history(false));
        edit_open_document(&mut app);
        assert!(app.files.dirty(app.shape_canvas.document_scene()));
        app.shape_canvas.history_action(false);
        assert_eq!(app.shape_canvas.document_scene(), &next);
        assert!(!app.files.dirty(&next));
    }

    /// New and Close use the same confirmed-discard route, not a scene clone.
    #[test]
    fn dirty_discard_new_and_close_keep_document_until_completion() {
        let ctx = egui::Context::default();
        for action in [FileAction::New, FileAction::Close] {
            let expected_close = matches!(action, FileAction::Close);
            let mut app = DrawCraft::default();
            let old = marker_scene();
            app.shape_canvas.open_document(old.clone()).unwrap();
            assert!(app.start_file_action(action, &ctx));
            assert!(app.modal.confirmation().is_some());
            app.resolve_file_confirmation(2, &ctx);
            assert_eq!(app.shape_canvas.document_scene(), &old);
            let result = wait_file_worker(&mut app);
            app.apply_file_result(result, &ctx);
            assert_eq!(app.allow_close, expected_close);
            if expected_close {
                assert_eq!(app.shape_canvas.document_scene(), &old);
            } else {
                assert!(app.shape_canvas.document_scene().shapes().is_empty());
                assert!(!app.files.dirty(app.shape_canvas.document_scene()));
            }
        }
    }

    /// Measure identical real native-open phases for empty, clean replacement,
    /// and dirty-discard replacement. No synthetic clone comparison or paint/FPS claim.
    #[test]
    #[ignore = "explicit native opening measurement with DRAWCRAFT_BENCH_DOCUMENT"]
    fn measure_native_open_preparation() {
        use std::time::Instant;
        let source_path = std::env::var_os("DRAWCRAFT_BENCH_DOCUMENT").expect("drawing path");
        let source = drawcraft_storage::load(std::path::Path::new(&source_path)).unwrap();
        let mut large = drawcraft_scene::Scene::default();
        for i in 0..20 {
            large
                .append_fragment(
                    &source,
                    drawcraft_scene::Point::new(f64::from(i % 5) * 1200., f64::from(i / 5) * 1200.),
                )
                .unwrap();
        }
        let dir = NativeOpenTestDir::new("bench");
        let path = dir.0.join("large.drawcraft");
        drawcraft_storage::save(&path, &large).unwrap();
        println!(
            "{} objects; {} bytes; 5 runs per scenario; excludes first paint",
            large.shapes().len(),
            path.metadata().unwrap().len()
        );
        let ctx = egui::Context::default();
        let labels = [
            "empty",
            "clean replacement",
            "dirty discard (75655f3 path replay)",
            "dirty discard (fixed)",
        ];
        let mut samples: [Vec<[f64; 4]>; 4] = std::array::from_fn(|_| Vec::with_capacity(5));
        // Alternate scenario order to reduce systematic cache/allocator bias.
        // The legacy replay differs only at the reviewed discard call site;
        // the same worker and installation code run for both variants.
        for i in 0..5 {
            for offset in 0..labels.len() {
                let scenario = (offset + i) % labels.len();
                let mut app = DrawCraft::default();
                if scenario != 0 {
                    app.shape_canvas.open_document(large.clone()).unwrap();
                    app.files.saved(path.clone(), large.clone());
                    if scenario >= 2 {
                        edit_open_document(&mut app);
                    }
                }
                let started = Instant::now();
                assert!(app.start_file_action(FileAction::OpenPath(path.clone()), &ctx));
                if scenario >= 2 {
                    assert!(app.modal.confirmation().is_some());
                    // No artificial delay for the user's Discard click. Replay the
                    // exact former call only for the comparison, never in production.
                    if scenario == 2 {
                        let action = app.modal.take_confirmation().unwrap();
                        app.files
                            .start(action, app.shape_canvas.document_scene().clone(), &ctx);
                    } else {
                        app.resolve_file_confirmation(2, &ctx);
                    }
                }
                let request_end = Instant::now();
                let result = wait_file_worker(&mut app);
                let worker_end = Instant::now();
                app.apply_file_result(result, &ctx);
                let end = Instant::now();
                assert!(app.modal.notice().is_none());
                assert_eq!(app.shape_canvas.document_scene(), &large);
                assert!(!app.files.dirty(app.shape_canvas.document_scene()));
                samples[scenario].push([
                    (request_end - started).as_secs_f64() * 1000.,
                    (worker_end - request_end).as_secs_f64() * 1000.,
                    (end - worker_end).as_secs_f64() * 1000.,
                    (end - started).as_secs_f64() * 1000.,
                ]);
            }
        }
        for (label, runs) in labels.into_iter().zip(samples) {
            let median = |phase: usize| {
                let mut values: Vec<_> = runs.iter().map(|run| run[phase]).collect();
                values.sort_by(f64::total_cmp);
                values[values.len() / 2]
            };
            println!(
                "{label}: request {:.3} ms, worker {:.3} ms, install {:.3} ms, total {:.3} ms (medians)",
                median(0),
                median(1),
                median(2),
                median(3)
            );
        }
    }

    #[test]
    fn named_inter_families_retain_glyph_fallbacks() {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.fonts(|f| {
                for name in ["Inter Regular", "Inter Medium", "Inter SemiBold"] {
                    let family = f
                        .definitions()
                        .families
                        .get(&egui::FontFamily::Name(name.into()))
                        .unwrap();
                    assert_eq!(family.first().unwrap(), name);
                    assert!(family.len() > 1, "{name} has no fallback");
                }
            });
        });
        out.textures_delta.clear();
    }

    /// Run the complete desktop frame at compositor-forced viewport sizes,
    /// with a real selected object and contextual controls, not only layout math.
    #[test]
    fn complete_app_frame_survives_tiny_viewports() {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        let mut app = DrawCraft::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 800.));
        let start = Pos2::new(200., 200.);
        let end = Pos2::new(400., 350.);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                focused: true,
                events: vec![
                    button(start, true),
                    egui::Event::PointerMoved(end),
                    button(end, false),
                ],
                ..Default::default()
            },
            |ui| {
                assert!(app.shape_canvas.interact(
                    ui,
                    screen,
                    &[],
                    Some(drawcraft_scene::ShapeKind::Rectangle)
                ));
            },
        );
        out.textures_delta.clear();
        app.active = Icon::Select;
        let saved = app.shape_canvas.document_scene().clone();
        let mut frame = eframe::Frame::_new_kittest();
        for (width, height) in [
            (1., 1.),
            (16., 16.),
            (32., 48.),
            (80., 80.),
            (340., 360.),
            (928., 150.),
            (1200., 800.),
        ] {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, height));
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    max_texture_side: Some(2048),
                    ..Default::default()
                },
                |ui| {
                    eframe::App::ui(&mut app, ui, &mut frame);
                },
            );
            let meshes = ctx.tessellate(out.shapes, out.pixels_per_point);
            out.textures_delta.clear();
            assert!(
                meshes.iter().all(|p| match &p.primitive {
                    egui::epaint::Primitive::Mesh(mesh) =>
                        mesh.vertices
                            .iter()
                            .all(|v| v.pos.x.is_finite() && v.pos.y.is_finite()),
                    _ => true,
                }),
                "non-finite UI mesh at {width}×{height}"
            );
            assert_eq!(app.shape_canvas.document_scene(), &saved);
        }
    }

    #[test]
    fn forced_tiny_bottom_panels_do_not_overlap_or_clip() {
        for (w, h) in [(340., 360.), (928., 150.)] {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h));
            let panels = bottom_panel_rects(screen);
            let top = toolbar_layout(screen);
            assert!(panels.iter().all(|p| !p.is_positive()
                || (screen.contains_rect(*p) && top.iter().all(|t| !p.intersects(*t)))));
        }
    }

    #[test]
    fn title_never_paints_a_bare_ellipsis() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            title_label(
                ui.painter(),
                Pos2::new(100., 100.),
                "Untitled",
                FontId::proportional(16.),
                Color32::BLACK,
                20.,
            );
        });
        out.textures_delta.clear();
        assert!(
            !out.shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="…"))
        );
    }
}
