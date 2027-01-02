//! Shared text layout and vector glyph rendering, independent of desktop widgets.

use drawcraft_scene::{
    Shape,
    style::{TextAlign, TextFamily, TextFormat},
};
use parley::{FontContext, Layout, LayoutContext, PositionedLayoutItem, StyleProperty};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlinePen},
};
use std::{borrow::Cow, cell::RefCell, collections::VecDeque, sync::Arc};
use tiny_skia::{FillRule, Mask, Paint, PathBuilder, Pixmap, Transform};

/// Default canvas text size in logical points, also used by the desktop editor.
pub const TEXT_SIZE: f32 = 20.;

/// Reuse font discovery and layout scratch space on each rendering thread.
struct TextLayout {
    fonts: FontContext,
    context: LayoutContext<()>,
    // Reuse a bounded set of shaped paragraphs, not just the most recent one.
    reflow: VecDeque<CachedReflow>,
    // Cell measurement and immediate paint share an identical plain layout.
    plain: Option<PlainLayout>,
}
struct PlainLayout {
    text: String,
    width: Option<f32>,
    layout: Layout<()>,
}

/// Reuse a shaped standalone paragraph while its width changes.
struct CachedReflow {
    text: String,
    layout: Layout<()>,
    width: Option<f32>,
    format: TextFormat,
    // Equation boxes retain their display lists across successive wrap widths.
    equations: Vec<drawcraft_math::InlineEquation>,
}
impl TextLayout {
    /// Initialize the reusable font database and scratch layout resources.
    fn new() -> Self {
        let mut fonts = FontContext::new();
        // Register the existing bundled Inter font instead of requiring a machine-local install.
        fonts.collection.register_fonts(
            parley::fontique::Blob::new(Arc::new(
                include_bytes!("../../../assets/fonts/inter/Inter-Regular.ttf").as_slice(),
            )),
            None,
        );
        // Bundle Rouge Script for identical rendering on every supported machine.
        fonts.collection.register_fonts(
            parley::fontique::Blob::new(Arc::new(
                include_bytes!("../../../assets/fonts/rouge-script/RougeScript-Regular.ttf")
                    .as_slice(),
            )),
            None,
        );
        // Register the original bundled display faces for offline shaping/export.
        for bytes in [
            include_bytes!("../../../assets/fonts/agbalumo/Agbalumo-Regular.ttf").as_slice(),
            include_bytes!("../../../assets/fonts/chewy/Chewy-Regular.ttf").as_slice(),
            include_bytes!("../../../assets/fonts/montez/Montez-Regular.ttf").as_slice(),
            // The original variable font's default weight is Regular (400),
            // matching the desktop editor and saved layout's normal weight.
            include_bytes!("../../../assets/fonts/playwrite-es/PlaywriteES[wght].ttf").as_slice(),
        ] {
            fonts
                .collection
                .register_fonts(parley::fontique::Blob::new(Arc::new(bytes)), None);
        }
        Self {
            fonts,
            context: LayoutContext::new(),
            reflow: VecDeque::new(),
            plain: None,
        }
    }

    /// Shape once with the same font and emergency wrapping policy.
    fn shape(&mut self, text: &str, wrap: bool) -> Layout<()> {
        self.shape_format(text, wrap, TextFormat::default())
    }
    fn shape_format(&mut self, text: &str, wrap: bool, format: TextFormat) -> Layout<()> {
        self.shape_with_equations(text, wrap, format, &[])
    }

    /// Shape prose and reserve true inline boxes for laid-out equations using their baselines.
    fn shape_with_equations(
        &mut self,
        text: &str,
        wrap: bool,
        format: TextFormat,
        equations: &[drawcraft_math::InlineEquation],
    ) -> Layout<()> {
        // A tab is spacing, not an outline glyph. Parley's shaper can give
        // it a missing-glyph advance/outline, unlike the native editor's
        // four-space tab. Shape a single space at the same byte index and
        // add three spaces of the actual configured font's advance.
        // This keeps source, equation box indices and reflow ranges intact.
        let tab_extra = text.contains('\t').then(|| {
            let mut space = self.shape_with_equations(" ", false, format, &[]);
            space.break_all_lines(None);
            space.full_width() * 3.
        });
        let shaped_text = if tab_extra.is_some() {
            Cow::Owned(text.replace('\t', " "))
        } else {
            Cow::Borrowed(text)
        };
        let mut builder = self
            .context
            .ranged_builder(&mut self.fonts, &shaped_text, 1., true);
        builder.push_default(StyleProperty::FontFamily(parley::FontFamily::Source(
            Cow::Borrowed(match format.family {
                TextFamily::Inter => "Inter, sans-serif",
                TextFamily::Serif => "serif",
                TextFamily::Monospace => "monospace",
                TextFamily::RougeScript => "Rouge Script, Inter, sans-serif",
                // Unsupported characters use the same bundled Inter fallback as the native editor.
                TextFamily::Agbalumo => "Agbalumo, Inter, sans-serif",
                TextFamily::Chewy => "Chewy, Inter, sans-serif",
                TextFamily::Montez => "Montez, Inter, sans-serif",
                TextFamily::PlaywriteEs => "Playwrite ES, Inter, sans-serif",
            }),
        )));
        builder.push_default(StyleProperty::FontSize(format.size));
        if let Some(spacing) = format.spacing {
            builder.push_default(StyleProperty::LineHeight(
                parley::LineHeight::FontSizeRelative(spacing),
            ));
        }
        if wrap {
            builder.push_default(StyleProperty::OverflowWrap(parley::OverflowWrap::Anywhere));
        }
        if let Some(extra) = tab_extra {
            // The normalized byte ranges are identical to the source ranges.
            for (index, _) in text.match_indices('\t') {
                builder.push(StyleProperty::WordSpacing(extra), index..index + 1);
            }
        }
        for (id, item) in equations.iter().enumerate() {
            builder.push_inline_box(parley::InlineBox {
                id: id as u64,
                index: item.index,
                width: item.equation.width(),
                height: item.equation.height(),
                baseline: Some(item.equation.baseline()),
                vertical_align: Default::default(),
            });
        }
        builder.build(&shaped_text)
    }

    /// Measure and paint a table cell using the same shaped plain layout.
    /// The exact wrap key preserves the existing fitting/line break behavior.
    fn plain_layout(&mut self, text: &str, wrap: Option<f64>) -> &Layout<()> {
        let width = wrap.map(|w| w.max(1.) as f32);
        if !self
            .plain
            .as_ref()
            .is_some_and(|c| c.text == text && c.width == width)
        {
            let mut layout = self.shape(text, width.is_some());
            layout.break_all_lines(width);
            self.plain = Some(PlainLayout {
                text: text.to_owned(),
                width,
                layout,
            });
        }
        &self
            .plain
            .as_ref()
            .expect("plain layout initialized")
            .layout
    }

    /// Only line breaking changes during standalone resize, not font discovery or shaping.
    fn reflow(&mut self, text: &str, wrap: Option<f64>) -> &Layout<()> {
        &self.reflow_format(text, wrap, TextFormat::default()).layout
    }
    fn reflow_format(
        &mut self,
        text: &str,
        wrap: Option<f64>,
        format: TextFormat,
    ) -> &CachedReflow {
        let width = wrap.map(|w| w.max(1.) as f32);
        let matches = |c: &CachedReflow| {
            c.text == text && c.width.is_some() == width.is_some() && c.format == format
        };
        if !self.reflow.back().is_some_and(matches) {
            if let Some(index) = self.reflow.iter().position(matches) {
                let cached = self
                    .reflow
                    .remove(index)
                    .expect("matched existing paragraph");
                self.reflow.push_back(cached);
            } else {
                let prepared = drawcraft_math::paragraph(text, format.size);
                let mut layout = self.shape_with_equations(
                    &prepared.text,
                    width.is_some(),
                    format,
                    &prepared.equations,
                );
                // Parley aligns during line breaking; preserve the old policy.
                apply_alignment(&mut layout, format);
                layout.break_all_lines(math_wrap_width(width, &prepared.equations));
                self.reflow.push_back(CachedReflow {
                    text: text.to_owned(),
                    layout,
                    width,
                    format,
                    equations: prepared.equations,
                });
            }
            // Bound retained source/layout entries per rendering thread. A
            // single exceptionally large active paragraph may exceed the source
            // budget, but is never rejected or kept alongside other entries.
            const MAX_ENTRIES: usize = 128;
            const MAX_SOURCE_BYTES: usize = 256 * 1024;
            let mut bytes = self.reflow.iter().map(|c| c.text.len()).sum::<usize>();
            while self.reflow.len() > 1
                && (self.reflow.len() > MAX_ENTRIES || bytes > MAX_SOURCE_BYTES)
            {
                if let Some(old) = self.reflow.pop_front() {
                    bytes = bytes.saturating_sub(old.text.len());
                }
            }
        }
        let cached = self.reflow.back_mut().expect("paragraph initialized");
        if cached.width != width {
            // Reflow must retain the same alignment policy before line breaking.
            apply_alignment(&mut cached.layout, format);
            cached
                .layout
                .break_all_lines(math_wrap_width(width, &cached.equations));
            cached.width = width;
        }
        cached
    }
}

/// An equation is an atomic inline item, so its minimum width prevents clipped fractions and radicals.
fn math_wrap_width(
    width: Option<f32>,
    equations: &[drawcraft_math::InlineEquation],
) -> Option<f32> {
    width.map(|w| equations.iter().fold(w, |w, e| w.max(e.equation.width())))
}

/// Align every line to the same container without changing its wrap width.
fn apply_alignment(layout: &mut Layout<()>, format: TextFormat) {
    layout.set_alignment(
        match format.align {
            TextAlign::Left => parley::Alignment::Left,
            TextAlign::Center => parley::Alignment::Center,
            TextAlign::Right => parley::Alignment::Right,
        },
        parley::AlignmentOptions::default(),
    );
}

thread_local! {
    // Font discovery stays cached on the renderer thread instead of repeating per text object.
    static LAYOUT: RefCell<TextLayout> = RefCell::new(TextLayout::new());
}

/// Resolve the primary face using the same system font selection as saved
/// text. The desktop can borrow the shareable bytes for native source editing
/// without bundling another font or duplicating the renderer's font discovery.
pub fn resolve_text_face(family: TextFamily) -> Option<parley::FontData> {
    LAYOUT.with(|ctx| {
        let mut layout = ctx.borrow_mut().shape_format(
            "Aa",
            false,
            TextFormat {
                family,
                ..Default::default()
            },
        );
        layout.break_all_lines(None);
        layout.lines().find_map(|line| {
            line.items().find_map(|item| match item {
                PositionedLayoutItem::GlyphRun(run) => Some(run.run().font().clone()),
                PositionedLayoutItem::InlineBox(_) => None,
            })
        })
    })
}

/// Resolve real font faces for characters missing from the native editor's
/// current family. Share the existing system font bytes without adding fonts
/// for unsupported characters or reparsing on every cursor/paint frame.
pub fn resolve_native_fallback_faces(text: &str, format: TextFormat) -> Vec<parley::FontData> {
    LAYOUT.with(|ctx| {
        let mut layout = ctx.borrow_mut().shape_format(text, false, format);
        layout.break_all_lines(None);
        let mut faces = Vec::<parley::FontData>::new();
        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let face = run.run().font();
                if faces.iter().any(|existing| {
                    existing.data.id() == face.data.id() && existing.index == face.index
                }) {
                    continue;
                }
                // A missing-glyph fallback run is not proof that this font
                // contains the requested characters. Check its actual cmap.
                if let Ok(font) = FontRef::from_index(face.data.as_ref(), face.index)
                    && text.chars().any(|c| font.charmap().map(c).is_some())
                {
                    faces.push(face.clone());
                }
            }
        }
        faces
    })
}

/// Measure the natural text extent in the same layout used for drawing and selection.
pub fn text_size(text: &str) -> (f64, f64) {
    measure_text(text, None)
}

/// Measure natural or wrapped text with the exact same font and shaping as rasterization.
pub fn measure_text(text: &str, wrap: Option<f64>) -> (f64, f64) {
    LAYOUT.with(|ctx| {
        let mut ctx = ctx.borrow_mut();
        let layout = ctx.plain_layout(text, wrap);
        (
            f64::from(layout.width().max(2.)),
            f64::from(layout.height().max(TEXT_SIZE)),
        )
    })
}

/// Measure standalone text through the cached shaped paragraph.
pub fn measure_reflow_text(text: &str, wrap: Option<f64>) -> (f64, f64) {
    LAYOUT.with(|ctx| {
        let mut ctx = ctx.borrow_mut();
        let layout = ctx.reflow(text, wrap);
        (
            f64::from(layout.width().max(2.)),
            f64::from(layout.height().max(TEXT_SIZE)),
        )
    })
}

/// Measure a formatted standalone paragraph, retaining its selected wrap width.
pub fn measure_styled_text(text: &str, wrap: Option<f64>, format: TextFormat) -> (f64, f64) {
    LAYOUT.with(|ctx| {
        let mut ctx = ctx.borrow_mut();
        let cached = ctx.reflow_format(text, wrap, format);
        // Report the max of measured paragraph and atomic equation width to the shared resize logic.
        let layout = &cached.layout;
        let width = math_wrap_width(wrap.map(|w| w as f32), &cached.equations)
            .map_or(layout.width(), |w| layout.width().max(w));
        (
            f64::from(width.max(2.)),
            f64::from(layout.height().max(format.size)),
        )
    })
}

/// Measure editable source, not substituted equations, while the native text editor owns the caret.
pub fn measure_source_text(text: &str, wrap: Option<f64>, format: TextFormat) -> (f64, f64) {
    LAYOUT.with(|ctx| {
        let mut ctx = ctx.borrow_mut();
        let mut layout = ctx.shape_format(text, wrap.is_some(), format);
        layout.break_all_lines(wrap.map(|w| w.max(1.) as f32));
        (
            f64::from(layout.width().max(2.)),
            f64::from(layout.height().max(format.size)),
        )
    })
}

/// The desktop paints these exact Parley line breaks using its cached GPU font atlas.
pub struct ReflowLine {
    pub range: std::ops::Range<usize>,
    pub baseline: f32,
    pub left: f32,
    pub top: f32,
    pub bottom: f32,
}

/// Read actual line ranges and baselines without reconstructing the paragraph.
pub fn text_reflow_lines(text: &str, width: f64) -> Vec<ReflowLine> {
    LAYOUT.with(|ctx| {
        let mut ctx = ctx.borrow_mut();
        ctx.reflow(text, Some(width))
            .lines()
            .map(|line| {
                let m = line.metrics();
                ReflowLine {
                    range: line.text_range(),
                    baseline: m.baseline,
                    left: m.offset,
                    top: m.block_min_coord,
                    bottom: m.block_max_coord,
                }
            })
            .collect()
    })
}

/// Convert font-coordinate outlines (Y up) into the paragraph's canvas coordinates (Y down).
struct GlyphPen<'a> {
    // Append outlines to one paragraph path for a single fill operation.
    path: &'a mut PathBuilder,
    x: f32,
    baseline: f32,
}
impl OutlinePen for GlyphPen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.x + x, self.baseline - y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.x + x, self.baseline - y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.path.quad_to(
            self.x + cx,
            self.baseline - cy,
            self.x + x,
            self.baseline - y,
        );
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.path.cubic_to(
            self.x + cx0,
            self.baseline - cy0,
            self.x + cx1,
            self.baseline - cy1,
            self.x + x,
            self.baseline - y,
        );
    }
    fn close(&mut self) {
        self.path.close();
    }
}

/// Detect actual parsed equations, not currency, escaped or unmatched dollars.
/// Reuse the shaped paragraph cache with the caller's wrap and formatting policy.
pub fn contains_rendered_equations(text: &str, wrap: Option<f64>, format: TextFormat) -> bool {
    text.contains('$')
        && LAYOUT.with(|ctx| {
            !ctx.borrow_mut()
                .reflow_format(text, wrap, format)
                .equations
                .is_empty()
        })
}

/// The temporary native line-galley resize is suitable for ordinary text,
/// not equation boxes, RTL runs or non-ASCII graphemes with complex shaping.
/// Inspect the already-shaped paragraph rather than guessing by language.
pub fn native_reflow_compatible(text: &str, width: f64, format: TextFormat) -> bool {
    if text.is_ascii() && !text.contains('$') {
        return true;
    }
    LAYOUT.with(|ctx| {
        let mut ctx = ctx.borrow_mut();
        let cached = ctx.reflow_format(text, Some(width), format);
        if !cached.equations.is_empty() {
            return false;
        }
        if text.is_ascii() {
            return true;
        }
        cached.layout.lines().all(|line| {
            line.items().all(|item| {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    return false;
                };
                !run.run().is_rtl()
                    && run.run().clusters().all(|cluster| {
                        let Some(source) = text.get(cluster.text_range()) else {
                            return false;
                        };
                        // Ordinary ASCII ligatures retain the existing fast preview.
                        // Complex Unicode graphemes need the actual shaped glyphs.
                        source.is_ascii()
                            || (source.chars().count() == 1 && cluster.glyphs().count() == 1)
                    })
            })
        })
    })
}

/// Select the shared standalone layout policy for both raster and SVG.
pub(super) fn uses_paragraph_layout(text: &str, wrapped: bool, format: TextFormat) -> bool {
    wrapped || format != TextFormat::default() || contains_rendered_equations(text, None, format)
}

/// Derive symmetric local texture padding from the actual script-font ink,
/// including overhanging descenders, swashes and any inline equation boxes.
/// Use the same shaped outlines as the committed renderer, not a guessed font multiplier.
pub(super) fn script_ink_padding(
    text: &str,
    mut shape: Shape,
    wrapped: bool,
    format: TextFormat,
) -> f64 {
    let w = shape.bounds.width();
    let h = shape.bounds.height();
    shape.bounds = drawcraft_scene::Rect::new(0., 0., w, h);
    shape.angle = 0.;
    let mut overhang = 0_f64;
    visit_layout(
        text,
        shape,
        1.,
        wrapped.then_some(w),
        false,
        format,
        [0., 0., 0., 1.],
        |part| {
            let bounds = match part {
                TextVector::Glyphs(path, matrix) => path.transform(matrix).map(|p| p.bounds()),
                TextVector::Equation {
                    tree, transform, ..
                } => tiny_skia::Rect::from_xywh(0., 0., tree.size().width(), tree.size().height())
                    .and_then(|b| b.transform(transform)),
            };
            if let Some(b) = bounds {
                overhang = overhang
                    .max(-f64::from(b.left()))
                    .max(-f64::from(b.top()))
                    .max(f64::from(b.right()) - w)
                    .max(f64::from(b.bottom()) - h);
            }
        },
    );
    // Two logical points of existing antialias padding on both sides.
    2. * (overhang.ceil() + 2.)
}

/// Render a standalone text box. Constrained boxes reflow at their fixed width without glyph scaling.
pub(super) fn paint(
    pixmap: &mut Pixmap,
    text: &str,
    shape: Shape,
    paint: &Paint<'_>,
    density: f32,
    wrapped: bool,
    format: TextFormat,
) {
    // Actual math uses reflow even for an unconstrained, default-format box.
    if uses_paragraph_layout(text, wrapped, format) {
        paint_layout(
            pixmap,
            text,
            shape,
            paint,
            density,
            PaintLayout {
                mask: None,
                wrap: wrapped.then_some(shape.bounds.width()),
                fit: false,
                format,
            },
        );
    } else {
        // Keep the natural-size behavior of files created before width constraints existed.
        paint_with_clip(pixmap, text, shape, paint, density, None, None);
    }
}

/// Draw cell text through the unchanged table layout and clipping path.
pub(super) fn paint_with_clip(
    pixmap: &mut Pixmap,
    text: &str,
    shape: Shape,
    paint: &Paint<'_>,
    density: f32,
    mask: Option<&Mask>,
    wrap: Option<f64>,
) {
    paint_layout(
        pixmap,
        text,
        shape,
        paint,
        density,
        PaintLayout {
            mask,
            wrap,
            fit: true,
            format: TextFormat::default(),
        },
    );
}

/// Layout options distinguish the existing table fitting path from a fixed-width paragraph.
struct PaintLayout<'a> {
    mask: Option<&'a Mask>,
    wrap: Option<f64>,
    fit: bool,
    format: TextFormat,
}

/// Fit natural glyphs only when requested; wrapping uses a fixed font and a real line width.
fn paint_layout(
    pixmap: &mut Pixmap,
    text: &str,
    shape: Shape,
    paint: &Paint<'_>,
    density: f32,
    options: PaintLayout<'_>,
) {
    let rgba = if let tiny_skia::Shader::SolidColor(color) = &paint.shader {
        [color.red(), color.green(), color.blue(), color.alpha()]
    } else {
        [0., 0., 0., 1.]
    };
    let mask = options.mask;
    visit_layout(
        text,
        shape,
        density,
        options.wrap,
        options.fit,
        options.format,
        rgba,
        |part| match part {
            TextVector::Glyphs(path, transform) => {
                pixmap.fill_path(&path, paint, FillRule::Winding, transform, mask)
            }
            TextVector::Equation {
                tree, transform, ..
            } => resvg::render(tree, transform, &mut pixmap.as_mut()),
        },
    );
}

/// The shared shaped text output: ordinary glyph paths and self-contained equation vectors.
pub(super) enum TextVector<'a> {
    Glyphs(tiny_skia::Path, Transform),
    Equation {
        svg: &'a str,
        tree: &'a resvg::usvg::Tree,
        transform: Transform,
    },
}

struct EquationPaint {
    key: (u64, [u32; 4]),
    svg: String,
    tree: resvg::usvg::Tree,
}
thread_local! {
    static EQUATION_PAINT: RefCell<VecDeque<EquationPaint>> = const { RefCell::new(VecDeque::new()) };
}
fn with_equation_paint(
    equation: &drawcraft_math::Equation,
    rgba: [f32; 4],
    emit: impl FnOnce(&str, &resvg::usvg::Tree),
) {
    EQUATION_PAINT.with(|cache| {
        let mut cache = cache.borrow_mut();
        let key = (equation.cache_id(), rgba.map(f32::to_bits));
        if let Some(index) = cache.iter().position(|entry| entry.key == key) {
            let entry = cache.remove(index).expect("matched equation");
            cache.push_back(entry);
        } else {
            let svg = equation.svg(rgba);
            let Ok(tree) = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default())
            else {
                return;
            };
            const MAX_SVG_BYTES: usize = 4 * 1024 * 1024;
            if svg.len() > MAX_SVG_BYTES {
                // Render a large valid equation, but do not retain its tree.
                emit(&svg, &tree);
                return;
            }
            let mut bytes = cache.iter().map(|entry| entry.svg.len()).sum::<usize>() + svg.len();
            while cache.len() >= 256 || bytes > MAX_SVG_BYTES {
                if let Some(entry) = cache.pop_front() {
                    bytes -= entry.svg.len();
                } else {
                    break;
                }
            }
            cache.push_back(EquationPaint { key, svg, tree });
        }
        if let Some(entry) = cache.back() {
            emit(&entry.svg, &entry.tree);
        }
    });
}

/// Visit the same outlines and positioned inline math for raster and vector drawing exports.
#[allow(clippy::too_many_arguments)]
pub(super) fn visit_layout(
    text: &str,
    shape: Shape,
    density: f32,
    wrap: Option<f64>,
    fit: bool,
    format: TextFormat,
    rgba: [f32; 4],
    mut emit: impl FnMut(TextVector<'_>),
) {
    LAYOUT.with(|ctx| {
        let mut ctx = ctx.borrow_mut();
        let (layout, equations) = if fit {
            (ctx.plain_layout(text, wrap), &[][..])
        } else {
            let cached = ctx.reflow_format(text, wrap, format);
            (&cached.layout, cached.equations.as_slice())
        };
        let width = layout.width().max(2.);
        let height = layout.height().max(format.size);
        // Compose one common world-to-device transform for both ordinary and mathematical glyphs.
        let bounds = shape.bounds;
        let center = bounds.center();
        let (sx, sy) = if fit {
            (
                bounds.width() as f32 / width,
                bounds.height() as f32 / height,
            )
        } else {
            (1., 1.)
        };
        let transform = Transform::from_scale(sx, sy)
            .post_translate(bounds.x0 as f32, bounds.y0 as f32)
            .post_concat(Transform::from_rotate_at(
                shape.angle.to_degrees() as f32,
                center.x as f32,
                center.y as f32,
            ))
            .post_scale(density, density);
        let mut path = PathBuilder::new();
        for line in layout.lines() {
            for item in line.items() {
                let run = match item {
                    PositionedLayoutItem::InlineBox(b) => {
                        // Draw RaTeX's self-contained vector SVG at Parley's exact positioned inline box.
                        if let Some(item) = equations.get(b.id as usize) {
                            with_equation_paint(&item.equation, rgba, |svg, tree| {
                                // RaTeX SVG uses pt units; normalize to the measured pixel box.
                                let local = Transform::from_scale(
                                    b.width / tree.size().width(),
                                    b.height / tree.size().height(),
                                )
                                .post_translate(b.x, b.y)
                                .post_concat(transform);
                                emit(TextVector::Equation {
                                    svg,
                                    tree,
                                    transform: local,
                                });
                            });
                        }
                        continue;
                    }
                    PositionedLayoutItem::GlyphRun(run) => run,
                };
                let font = run.run().font();
                let Ok(font_ref) = FontRef::from_index(font.data.as_ref(), font.index) else {
                    continue;
                };
                let outlines = font_ref.outline_glyphs();
                for glyph in run.positioned_glyphs() {
                    if let Some(outline) = outlines.get(GlyphId::new(glyph.id)) {
                        let mut pen = GlyphPen {
                            path: &mut path,
                            x: glyph.x,
                            baseline: glyph.y,
                        };
                        let settings = DrawSettings::unhinted(
                            Size::new(run.run().font_size()),
                            LocationRef::default(),
                        );
                        // Missing or non-outline glyphs are skipped rather than panicking.
                        let _ = outline.draw(settings, &mut pen);
                    }
                }
            }
        }
        if let Some(path) = path.finish() {
            emit(TextVector::Glyphs(path, transform));
        }
    });
}

/// Rasterize a bounded, transparent equation preview using the paragraph's RaTeX vector path.
/// Fixed dimensions avoid reallocating the suggestion menu for differently sized symbols.
pub fn math_preview(source: &str, ink: [u8; 4]) -> Option<tiny_skia::Pixmap> {
    let equation = drawcraft_math::Equation::parse(source, true, 48.)?;
    let svg = equation.svg(ink.map(|component| f32::from(component) / 255.));
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(104, 64)?;
    let size = tree.size();
    let scale = (100. / size.width()).min(60. / size.height()).min(1.);
    // Center the actual equation ink on a consistent preview surface.
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(
        (104. - size.width() * scale) / 2.,
        (64. - size.height() * scale) / 2.,
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(pixmap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Preview, render_scene};
    use drawcraft_scene::{Rect, Scene};

    /// Verify both states actually paint through the shared scene renderer,
    /// with equal paragraph dimensions and a larger filled area for the checked icon.
    #[test]
    fn checkbox_states_render_with_identical_layout() {
        let unchecked = r"$\cb{0}$";
        let checked = r"$\cb{1}$";
        let (w, h) = measure_styled_text(unchecked, None, TextFormat::default());
        assert_eq!(
            (w, h),
            measure_styled_text(checked, None, TextFormat::default())
        );
        let colored_pixels = |source: &str| {
            let mut scene = Scene::default();
            scene
                .add_text(source.into(), Rect::new(10., 10., 10. + w, 10. + h))
                .unwrap();
            let rendered =
                render_scene(&scene, None, None, 80, 80, 1., [85, 127, 186, 255]).unwrap();
            // RGBA pixels are fixed four-byte slices; count actual colored ink.
            rendered
                .data()
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| pixel[3] > 127 && pixel[2] > pixel[0])
                .count()
        };
        let empty = colored_pixels(unchecked);
        let filled = colored_pixels(checked);
        assert!(empty > 0);
        assert!(filled > empty);
    }

    /// Rebreaking cached shaped text exactly matches independently shaped reference layouts.
    #[test]
    fn cached_reflow_matches_reference() {
        use std::time::Instant;
        let text = "DrawCraft wraps long text, including Unicode αβ and explicitly broken lines.\n"
            .repeat(40);
        let widths: Vec<_> = (0..50).map(|i| Some(100. + i as f64 * 9.)).collect();
        let start = Instant::now();
        let reference: Vec<_> = widths.iter().map(|w| measure_text(&text, *w)).collect();
        let fresh = start.elapsed();
        let start = Instant::now();
        let cached: Vec<_> = widths
            .iter()
            .map(|w| measure_reflow_text(&text, *w))
            .collect();
        let reused = start.elapsed();
        assert_eq!(reference, cached);
        for width in [200., 350., 120., 500.] {
            let lines = text_reflow_lines(&text, width);
            assert!(!lines.is_empty());
            assert!(lines.iter().all(|l| text.get(l.range.clone()).is_some()));
            assert_eq!(
                measure_reflow_text(&text, Some(width)),
                measure_text(&text, Some(width))
            );
        }
        eprintln!("50 widths: fresh shaping {fresh:?}; cached reflow {reused:?}");
    }

    /// Bundled display families must select the exact offline face and render real glyphs.
    #[test]
    fn bundled_display_fonts_resolve_and_export() {
        use drawcraft_scene::{Point, Rect, Scene};
        let fonts = [
            (
                TextFamily::RougeScript,
                include_bytes!("../../../assets/fonts/rouge-script/RougeScript-Regular.ttf")
                    .as_slice(),
            ),
            (
                TextFamily::Agbalumo,
                include_bytes!("../../../assets/fonts/agbalumo/Agbalumo-Regular.ttf").as_slice(),
            ),
            (
                TextFamily::Chewy,
                include_bytes!("../../../assets/fonts/chewy/Chewy-Regular.ttf").as_slice(),
            ),
            (
                TextFamily::Montez,
                include_bytes!("../../../assets/fonts/montez/Montez-Regular.ttf").as_slice(),
            ),
            (
                TextFamily::PlaywriteEs,
                include_bytes!("../../../assets/fonts/playwrite-es/PlaywriteES[wght].ttf")
                    .as_slice(),
            ),
        ];
        let text = "love you";
        let draw = |family| {
            let format = TextFormat {
                family,
                size: 72.,
                ..Default::default()
            };
            let (w, h) = measure_styled_text(text, None, format);
            let mut scene = Scene::default();
            let shape = scene
                .add_text(
                    text.into(),
                    Rect::from_origin_size(Point::new(16., 16.), (w, h)),
                )
                .unwrap();
            assert!(scene.set_style(
                shape.id,
                drawcraft_scene::ObjectStyle {
                    text: format,
                    ..Default::default()
                }
            ));
            let pix =
                crate::render_scene(&scene, None, None, 480, 180, 1., [0, 0, 0, 255]).unwrap();
            let svg = crate::render_svg_elements(&scene, [0, 0, 0, 255]).unwrap();
            assert!(pix.data().as_chunks::<4>().0.iter().any(|px| px[3] > 0));
            (pix, svg)
        };
        let (inter, inter_svg) = draw(TextFamily::Inter);
        let mut rendered = Vec::new();
        for (family, expected) in fonts {
            let face = resolve_text_face(family).unwrap();
            assert_eq!(face.data.as_ref(), expected, "{family:?}");
            let (pixels, svg) = draw(family);
            assert_ne!(pixels.data(), inter.data(), "{family:?}");
            assert_ne!(svg, inter_svg, "{family:?}");
            // Two selectable names must not silently resolve to identical outlines.
            assert!(!rendered.contains(&svg), "{family:?}");
            rendered.push(svg);
        }
    }

    /// A literal tab must advance as whitespace like the existing four-space
    /// desktop editor tab policy, not paint a missing-glyph rectangle.
    #[test]
    fn tab_spacing_matches_editor_without_fallback_ink() {
        for family in [TextFamily::Inter, TextFamily::Serif, TextFamily::Monospace] {
            let format = TextFormat {
                family,
                ..TextFormat::default()
            };
            // Inline-box and source byte indices must survive preceding tabs.
            for source in ["A\tB", "A\t$V=IR$\tB"] {
                let expanded = source.replace('\t', "    ");
                let make = |text: &str| {
                    let (w, h) = measure_styled_text(text, None, format);
                    let mut scene = Scene::default();
                    let shape = scene
                        .add_text(text.into(), Rect::new(20., 20., 20. + w, 20. + h))
                        .unwrap();
                    scene.set_style(
                        shape.id,
                        drawcraft_scene::ObjectStyle {
                            text: format,
                            ..Default::default()
                        },
                    );
                    // Default Inter is a no-op style update; verify state, not a mutation flag.
                    assert_eq!(scene.style(shape.id).text, format);
                    assert_eq!(
                        scene.text(shape.id),
                        Some(text),
                        "layout must not replace saved tabs"
                    );
                    let image =
                        render_scene(&scene, None, None, 320, 100, 1., [0, 0, 0, 255]).unwrap();
                    let svg =
                        crate::vector_export::render_svg_elements(&scene, [0, 0, 0, 255]).unwrap();
                    ((w, h), image, svg)
                };
                let (actual_size, actual, actual_svg) = make(source);
                let (expected_size, expected, expected_svg) = make(&expanded);
                println!(
                    "{family:?} {source:?}: tab size {actual_size:?}, four spaces {expected_size:?}"
                );
                assert!((actual_size.0 - expected_size.0).abs() < 0.1);
                assert_eq!(actual_size.1, expected_size.1);
                assert_eq!(
                    actual.data(),
                    expected.data(),
                    "tab must have the same visible whitespace"
                );
                // Different run boundaries may round serialized float coordinates
                // by a few millionths. Compare the exported SVG's rendered pixels,
                // not the irrelevant string spelling of those floating values.
                let svg_pixels = |elements: &str| {
                    let svg = format!(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="100">{elements}</svg>"#
                    );
                    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default())
                        .unwrap();
                    let mut pixmap = tiny_skia::Pixmap::new(320, 100).unwrap();
                    resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());
                    pixmap
                };
                assert_eq!(
                    svg_pixels(&actual_svg).data(),
                    svg_pixels(&expected_svg).data(),
                    "tab layout must match in exported SVG pixels"
                );
            }
        }
        // A wrapped paragraph still returns ranges into the original text.
        let source = "A\tB then more ordinary text";
        assert!(
            text_reflow_lines(source, 40.)
                .iter()
                .all(|line| source.get(line.range.clone()).is_some())
        );
    }

    /// Confirm a narrow standalone text box draws real additional lines, not squashed glyphs.
    #[test]
    fn wrapped_standalone_text_paints_multiple_lines() {
        let text = "DrawCraft wraps text without shrinking its letters";
        let (natural_w, natural_h) = text_size(text);
        let width = natural_w * 0.35;
        let (_, height) = measure_text(text, Some(width));
        assert!(height > natural_h);
        let mut scene = Scene::default();
        let shape = scene
            .add_text(text.into(), Rect::new(20., 20., 20. + width, 20. + height))
            .unwrap();
        assert!(scene.set_text_wrap(shape.id, true));
        let raster = render_scene(&scene, None, None, 800, 400, 1., [32, 33, 36, 255]).unwrap();
        let second_line = ((20. + natural_h).ceil() as usize..400).any(|y| {
            raster.data()[y * 800 * 4..(y + 1) * 800 * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] > 0)
        });
        assert!(
            second_line,
            "soft-wrapped glyphs must paint below the first line"
        );
        let outside = ((20. + width + 3.).ceil() as usize..800)
            .any(|x| (0..400).any(|y| raster.data()[(y * 800 + x) * 4 + 3] > 0));
        assert!(!outside, "wrapped text stays inside the selected width");
    }

    /// Shared layout measures multiline content and shared rasterization actually paints glyphs.
    #[test]
    fn measured_text_produces_ink_and_hides_while_editing() {
        let text = "DrawCraft
Text";
        let (width, height) = text_size(text);
        assert!(width > 20. && height > TEXT_SIZE as f64);
        let mut scene = Scene::default();
        let shape = scene
            .add_text(text.into(), Rect::new(10., 10., 10. + width, 10. + height))
            .unwrap();
        let color = [32, 33, 36, 255];
        let image = render_scene(&scene, None, None, 250, 140, 1., color).unwrap();
        assert!(
            image
                .data()
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| pixel[3] > 0)
                .count()
                > 100
        );
        // The editor hides only the original text; the scene content stays intact.
        let hidden = render_scene(
            &scene,
            Some(Preview::HideText(shape.id)),
            None,
            250,
            140,
            1.,
            color,
        )
        .unwrap();
        assert!(hidden.data().iter().all(|v| *v == 0));
        assert_eq!(scene.text(shape.id), Some(text));
        // Rotation must produce differently positioned glyph pixels through the shared renderer.
        scene.set_shape_angle(shape.id, std::f64::consts::FRAC_PI_2);
        let rotated = render_scene(&scene, None, None, 250, 140, 1., color).unwrap();
        assert_ne!(rotated.data(), image.data());
    }

    /// Check Parley's positioned inline boxes, measured baselines and real rendered math pixels.
    #[test]
    fn latex_inline_layout_and_display_rasterization() {
        let source = r"NAND output: $Y=\overline{A\cdot B}$ when powered by $V_{DD}$.";
        let format = TextFormat::default();
        let (width, height) = measure_styled_text(source, None, format);
        LAYOUT.with(|ctx| {
            let mut ctx = ctx.borrow_mut();
            let cached = ctx.reflow_format(source, None, format);
            assert_eq!(cached.equations.len(), 2);
            assert_eq!(cached.layout.lines().count(), 1);
            let line = cached.layout.lines().next().unwrap();
            let baseline = line.metrics().baseline;
            let boxes: Vec<_> = line
                .items()
                .filter_map(|item| match item {
                    PositionedLayoutItem::InlineBox(b) => Some(b),
                    _ => None,
                })
                .collect();
            assert_eq!(boxes.len(), 2);
            for b in boxes {
                assert!((b.y + b.baseline.unwrap() - baseline).abs() < 0.02);
            }
        });
        let (_, narrow_height) = measure_styled_text(source, Some(width * 0.4), format);
        assert!(narrow_height > height);
        let math = r"$$\frac{a}{b}+\sqrt{x}$$";
        let (mw, mh) = measure_styled_text(math, None, format);
        assert!(mh > f64::from(format.size));
        let mut scene = Scene::default();
        let shape = scene
            .add_text(math.into(), Rect::new(10., 10., 10. + mw, 10. + mh))
            .unwrap();
        let raster = render_scene(&scene, None, None, 320, 200, 1., [25, 90, 200, 255]).unwrap();
        let ink = raster
            .pixels()
            .iter()
            .filter(|p| p.alpha() > 100 && p.blue() > p.red())
            .count();
        assert!(
            ink > 20,
            "formula-only text must paint colored vector ink, not just an empty box"
        );
        assert_eq!(scene.text(shape.id), Some(math));
        let (required, _) = measure_styled_text(math, Some(16.), format);
        assert!(
            required >= mw - 0.1,
            "an oversized equation must retain its width"
        );
    }
}

#[cfg(test)]
mod stability_alignment_tests {
    use super::*;
    #[test]
    fn paragraph_alignment_changes_the_short_line_position() {
        // Compare actual positioned line geometry for both a constrained
        // paragraph and an unwrapped multiline paragraph, including reflow.
        let source = "abcdefghijklmnop\na";
        for wrap in [None, Some(240.)] {
            let mut layout = TextLayout::new();
            let positions: Vec<_> = [TextAlign::Left, TextAlign::Center, TextAlign::Right]
                .into_iter()
                .map(|align| {
                    let format = TextFormat {
                        align,
                        ..Default::default()
                    };
                    layout
                        .reflow_format(source, wrap, format)
                        .layout
                        .lines()
                        .last()
                        .unwrap()
                        .metrics()
                        .offset
                })
                .collect();
            assert!(
                positions[0] < positions[1] && positions[1] < positions[2],
                "{positions:?} wrap={wrap:?}"
            );
            let format = TextFormat {
                align: TextAlign::Right,
                ..Default::default()
            };
            let wider = layout
                .reflow_format(source, Some(350.), format)
                .layout
                .lines()
                .last()
                .unwrap()
                .metrics()
                .offset;
            assert!(wider > positions[2]);
        }
    }
}

#[cfg(test)]
mod stability_literal_dollar_tests {
    use super::*;

    /// A currency dollar in a legacy unwrapped box is ordinary fitted text,
    /// not a reason to switch away from its existing geometry policy.
    #[test]
    fn literal_dollar_keeps_legacy_fitting() {
        let mut scene = drawcraft_scene::Scene::default();
        let source = "Price $5";
        let shape = scene
            .add_text(
                source.into(),
                drawcraft_scene::Rect::new(20., 20., 300., 100.),
            )
            .unwrap();
        let mut actual = Pixmap::new(350, 140).unwrap();
        let mut expected = Pixmap::new(350, 140).unwrap();
        let mut ink = Paint::default();
        ink.set_color_rgba8(20, 20, 20, 255);
        paint(
            &mut actual,
            source,
            shape,
            &ink,
            1.,
            false,
            TextFormat::default(),
        );
        paint_with_clip(&mut expected, source, shape, &ink, 1., None, None);
        assert!(
            actual.data() == expected.data(),
            "literal dollar changed legacy fitted pixels"
        );
    }
}

#[cfg(test)]
mod bounded_cache_tests {
    use super::*;
    use drawcraft_scene::{Point, Rect, Scene, ShapeKind};

    #[test]
    fn paragraph_cache_reuses_shaping_and_evicts_old_layouts() {
        let mut ctx = TextLayout::new();
        let source = r"Example $\frac{x^2}{3}$ and $\cb{1}$";
        let first = ctx
            .reflow_format(source, Some(240.), TextFormat::default())
            .equations[0]
            .equation
            .cache_id();
        ctx.reflow_format("another paragraph", None, TextFormat::default());
        let resized = ctx.reflow_format(source, Some(100.), TextFormat::default());
        assert_eq!(resized.equations[0].equation.cache_id(), first);
        assert_eq!(resized.width, Some(100.));
        let changed = TextFormat {
            size: 40.,
            ..Default::default()
        };
        assert_ne!(
            ctx.reflow_format(source, Some(100.), changed).equations[0]
                .equation
                .cache_id(),
            first
        );
        for i in 0..140 {
            ctx.reflow_format(&format!("Paragraph {i}"), None, TextFormat::default());
        }
        assert!(ctx.reflow.len() <= 128);
        assert!(!ctx.reflow.iter().any(|entry| entry.text == source));
    }

    #[test]
    fn equation_cache_keys_exact_ink_and_layout_identity() {
        EQUATION_PAINT.with(|cache| cache.borrow_mut().clear());
        let equation = drawcraft_math::Equation::parse(r"\frac{x^2}{3}", false, 20.).unwrap();
        for rgba in [[0., 0., 0., 1.], [1., 0., 0., 0.6], [0., 0., 0., 1.]] {
            let expected = equation.svg(rgba);
            with_equation_paint(&equation, rgba, |svg, _| assert_eq!(svg, expected));
        }
        EQUATION_PAINT.with(|cache| {
            let cache = cache.borrow();
            assert_eq!(cache.len(), 2);
            assert_eq!(
                cache.back().unwrap().key,
                (equation.cache_id(), [0f32, 0., 0., 1.].map(f32::to_bits))
            );
        });
    }

    #[test]
    fn warm_layout_and_equation_cache_preserve_exact_raster_and_svg_output() {
        let mut scene = Scene::default();
        let text = scene
            .add_text(
                r"Mixed $\frac{x^2}{3}$, $\cb{1}$ and tabs".into(),
                Rect::new(10., 10., 320., 100.),
            )
            .unwrap();
        scene.set_text_wrap(text.id, true);
        let table = scene
            .add_table(
                drawcraft_scene::table::Table::new(2, 2).unwrap(),
                Rect::new(10., 140., 350., 250.),
            )
            .unwrap();
        scene.set_cell(table.id, 0, 0, "unicode Ω".into());
        scene.set_cell(table.id, 1, 1, "a\tb".into());
        let viewport = crate::RenderViewport {
            width: 400,
            height: 300,
            pixels_per_point: 1.25,
            origin: Point::ZERO,
        };
        let ink = [12, 34, 56, 200];
        let clear = || {
            LAYOUT.with(|ctx| {
                let mut ctx = ctx.borrow_mut();
                ctx.reflow.clear();
                ctx.plain = None;
            });
            EQUATION_PAINT.with(|cache| cache.borrow_mut().clear());
        };
        clear();
        let cold = crate::render_scene_view(&scene, None, None, viewport, ink).unwrap();
        let cold_svg = crate::render_svg_elements(&scene, ink).unwrap();
        let warm = crate::render_scene_view(&scene, None, None, viewport, ink).unwrap();
        assert_eq!(warm.data(), cold.data());
        assert_eq!(crate::render_svg_elements(&scene, ink).unwrap(), cold_svg);
        clear();
        assert_eq!(
            crate::render_scene_view(&scene, None, None, viewport, ink)
                .unwrap()
                .data(),
            cold.data()
        );
        assert_eq!(scene.shape(text.id).unwrap().kind, ShapeKind::Text);
    }
}

#[cfg(test)]
mod glyph_cache_evaluation {
    use super::*;
    /// A favorable repeated single-glyph experiment, excluding shaping and
    /// raster fill. Evaluate a cached origin path before adding production cache.
    #[test]
    #[ignore = "opt-in glyph-outline evaluation"]
    fn measure_glyph_outline_prototype() {
        let font = FontRef::from_index(
            include_bytes!("../../../assets/fonts/inter/Inter-Regular.ttf"),
            0,
        )
        .unwrap();
        let glyph = font.charmap().map('A').unwrap();
        let outlines = font.outline_glyphs();
        let outline = outlines.get(glyph).unwrap();
        let settings = || DrawSettings::unhinted(Size::new(20.), LocationRef::default());
        let mut origin = PathBuilder::new();
        outline
            .draw(
                settings(),
                &mut GlyphPen {
                    path: &mut origin,
                    x: 0.,
                    baseline: 0.,
                },
            )
            .unwrap();
        let origin = origin.finish().unwrap();
        let make = |cached: bool| {
            let mut path = PathBuilder::new();
            for i in 0..20_000 {
                let x = (i % 100) as f32 * 17.25;
                let y = (i / 100) as f32 * 24.5;
                if cached {
                    let transformed = origin
                        .clone()
                        .transform(Transform::from_translate(x, y))
                        .unwrap();
                    path.push_path(&transformed);
                } else {
                    outline
                        .draw(
                            settings(),
                            &mut GlyphPen {
                                path: &mut path,
                                x,
                                baseline: y,
                            },
                        )
                        .unwrap();
                }
            }
            path.finish().unwrap()
        };
        let start = std::time::Instant::now();
        let direct = make(false);
        let direct_time = start.elapsed();
        let start = std::time::Instant::now();
        let cached = make(true);
        let cached_time = start.elapsed();
        let differences = direct
            .points()
            .iter()
            .zip(cached.points())
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(direct.verbs(), cached.verbs());
        println!(
            "20k repeated glyph outlines direct {:.3} ms; cached transform+append {:.3} ms; differing points {}",
            direct_time.as_secs_f64() * 1000.,
            cached_time.as_secs_f64() * 1000.,
            differences
        );
    }
}
