//! Native LaTeX parsing and layout, independent of the desktop and document storage.
pub mod completion;
use std::sync::atomic::{AtomicU64, Ordering};
static EQUATION_ID: AtomicU64 = AtomicU64::new(1);
use ratex_layout::{LayoutOptions, layout, to_display_list, validate_layout};
use ratex_types::{
    color::Color,
    display_item::{DisplayItem, DisplayList},
    math_style::MathStyle,
};

/// The sized equation owns a reusable vector display list, not a screenshot of the formula.
#[derive(Debug, Clone)]
pub struct Equation {
    // Runtime identity of immutable layout; clones retain the same identity.
    cache_id: u64,
    content: EquationContent,
    size: f32,
}
/// A checkbox is DrawCraft inline content, not a new RaTeX macro or font glyph.
#[derive(Debug, Clone)]
enum EquationContent {
    Math(DisplayList),
    Checkbox(bool),
}

// Use an internal alpha sentinel only in the cached layout. TeX color syntax
// supplies a nonnegative alpha, so explicit black remains distinct from
// inherited paragraph ink. The sentinel is replaced before SVG output.
const INHERITED_INK: Color = Color::new(0., 0., 0., -1.);

impl Equation {
    /// Invalid or incomplete formulas return None so the original source remains visible/editable.
    pub fn parse(source: &str, display: bool, size: f32) -> Option<Self> {
        if source.trim().is_empty() || !size.is_finite() || size <= 0. {
            return None;
        }
        // Recognize only the exact two chosen commands; ordinary math remains RaTeX's job.
        if let Some(checked) = checkbox_state(source) {
            return Some(Self {
                cache_id: EQUATION_ID.fetch_add(1, Ordering::Relaxed),
                content: EquationContent::Checkbox(checked),
                size,
            });
        }
        let nodes = ratex_parser::parse(source).ok()?;
        let options = LayoutOptions::default()
            .with_style(if display {
                MathStyle::Display
            } else {
                MathStyle::Text
            })
            // RaTeX's color provenance is retained in the cached display list.
            .with_color(INHERITED_INK);
        let math = layout(&nodes, &options);
        // RaTeX validates resource use before flattening untrusted user input into render items.
        validate_layout(&math).ok()?;
        let list = to_display_list(&math);
        if !list.width.is_finite()
            || !list.total_height().is_finite()
            || list.width <= 0.
            || list.total_height() <= 0.
            || list.items.is_empty()
        {
            return None;
        }
        Some(Self {
            cache_id: EQUATION_ID.fetch_add(1, Ordering::Relaxed),
            content: EquationContent::Math(list),
            size,
        })
    }
    /// Runtime cache key; never serialized or used as a document ID.
    pub fn cache_id(&self) -> u64 {
        self.cache_id
    }

    /// Pixel metrics use ordinary text's font size as the em, including both ascent and descent.
    pub fn width(&self) -> f32 {
        match &self.content {
            EquationContent::Math(list) => (list.width * f64::from(self.size)) as f32,
            // Both states have identical metrics so toggling never reflows a paragraph.
            EquationContent::Checkbox(_) => self.size,
        }
    }
    pub fn height(&self) -> f32 {
        match &self.content {
            EquationContent::Math(list) => (list.total_height() * f64::from(self.size)) as f32,
            EquationContent::Checkbox(_) => self.size,
        }
    }
    pub fn baseline(&self) -> f32 {
        match &self.content {
            EquationContent::Math(list) => (list.height * f64::from(self.size)) as f32,
            EquationContent::Checkbox(_) => self.size * 0.8,
        }
    }

    /// Generate self-contained vector glyphs using the embedded KaTeX font outlines.
    /// Use the surrounding text ink for default-color glyphs and preserve explicit TeX colors.
    pub fn svg(&self, rgba: [f32; 4]) -> String {
        let mut list = match &self.content {
            EquationContent::Math(list) => list.clone(),
            // Draw the chosen FigCraft filled design, using the surrounding ink as its fill.
            EquationContent::Checkbox(checked) => return checkbox_svg(*checked, rgba),
        };
        let ink = Color::new(rgba[0], rgba[1], rgba[2], rgba[3]);
        for item in &mut list.items {
            let color = match item {
                DisplayItem::GlyphPath { color, .. }
                | DisplayItem::Line { color, .. }
                | DisplayItem::Rect { color, .. }
                | DisplayItem::Path { color, .. } => color,
            };
            if *color == INHERITED_INK {
                *color = ink;
            } else {
                color.a *= ink.a;
            }
        }
        ratex_svg::render_to_svg(
            &list,
            &ratex_svg::SvgOptions {
                font_size: f64::from(self.size),
                padding: 0.,
                embed_glyphs: true,
                ..Default::default()
            },
        )
    }
}

/// Only exact commands are interactive; malformed or ordinary TeX stays untouched.
fn checkbox_state(source: &str) -> Option<bool> {
    match source {
        r"\cb{0}" => Some(false),
        r"\cb{1}" => Some(true),
        _ => None,
    }
}

/// Render the C/D design with a rounded outline or solid fill and a contrasting tick.
/// The fixed vector view box keeps small and large text equally sharp.
fn checkbox_svg(checked: bool, rgba: [f32; 4]) -> String {
    let [r, g, b, alpha] = rgba;
    let rgb = [r, g, b].map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
    let ink = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
    let tick = if 0.299 * r + 0.587 * g + 0.114 * b > 0.55 {
        "#202124"
    } else {
        "#ffffff"
    };
    let fill = if checked { ink.as_str() } else { "none" };
    let mark = if checked {
        format!(
            r#"<path d="M 7 16 L 13 22 L 25 10" fill="none" stroke="{tick}" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/>"#
        )
    } else {
        String::new()
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><g opacity="{alpha}"><rect x="1.5" y="1.5" width="29" height="29" rx="5" fill="{fill}" stroke="{ink}" stroke-width="2"/>{mark}</g></svg>"#
    )
}

/// A private layout-only string with one object replacement character per valid equation.
/// The caller retains the unchanged original LaTeX source in the scene.
#[derive(Debug, Clone)]
pub struct MathParagraph {
    pub text: String,
    pub equations: Vec<InlineEquation>,
}

/// Byte offset into the layout-only string and the corresponding sized equation.
#[derive(Debug, Clone)]
pub struct InlineEquation {
    pub index: usize,
    pub equation: Equation,
}

/// True only when the dollar is not escaped by an odd number of backslashes.
fn unescaped(bytes: &[u8], index: usize) -> bool {
    bytes[..index]
        .iter()
        .rev()
        .take_while(|b| **b == b'\\')
        .count()
        % 2
        == 0
}

/// Recognize single-dollar inline and double-dollar display math, preserving invalid fragments.
/// Display blocks introduce line boundaries only in the layout, never in stored source.
pub fn paragraph(source: &str, size: f32) -> MathParagraph {
    let bytes = source.as_bytes();
    let mut result = MathParagraph {
        text: String::with_capacity(source.len()),
        equations: Vec::new(),
    };
    let mut cursor = 0;
    let mut copied = 0;
    while cursor < bytes.len() {
        if bytes[cursor] != b'$' || !unescaped(bytes, cursor) {
            cursor += 1;
            continue;
        }
        let display = bytes.get(cursor + 1) == Some(&b'$');
        let count = if display { 2 } else { 1 };
        let start = cursor + count;
        let mut end = start;
        let mut closing = None;
        while end < bytes.len() {
            if !display && bytes[end] == b'\n' {
                break;
            }
            if bytes[end] == b'$' && unescaped(bytes, end) {
                let double = bytes.get(end + 1) == Some(&b'$');
                // An inline expression closes at the first unescaped dollar.
                // A second adjacent dollar may open the next expression; only
                // display math requires both dollars in its closing delimiter.
                if !display || double {
                    closing = Some(end);
                    break;
                }
            }
            end += 1;
        }
        let Some(end) = closing else {
            cursor = start;
            continue;
        };
        let raw_end = end + count;
        if let Some(equation) = Equation::parse(&source[start..end], display, size) {
            result.text.push_str(&source[copied..cursor]);
            if display && !result.text.is_empty() && !result.text.ends_with('\n') {
                result.text.push('\n');
            }
            let index = result.text.len();
            result.text.push('\u{fffc}');
            result.equations.push(InlineEquation { index, equation });
            if display && raw_end < bytes.len() && bytes[raw_end] != b'\n' {
                result.text.push('\n');
            }
            copied = raw_end;
        }
        cursor = raw_end;
    }
    result.text.push_str(&source[copied..]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Checkboxes share identical metrics and coexist with ordinary math and prose.
    /// The user changes the source digit; no separate interactive state is stored.
    #[test]
    fn checkbox_commands_preserve_layout() {
        let source = r"α $\cb{0}$ math $x^2$ $\cb{1}$";
        let p = paragraph(source, 20.);
        assert_eq!(p.equations.len(), 3);
        let a = &p.equations[0].equation;
        let b = &p.equations[2].equation;
        assert_eq!(
            (a.width(), a.height(), a.baseline()),
            (b.width(), b.height(), b.baseline())
        );
        assert!(!a.svg([0., 0., 0., 1.]).contains("<path"));
        assert!(b.svg([0., 0., 0., 1.]).contains("<path"));
        assert_eq!(paragraph(r"$\cb{2}$", 20.).text, r"$\cb{2}$");
        assert_eq!(paragraph(r"\cb{0}", 20.).text, r"\cb{0}");
    }
    #[test]
    fn prose_inline_display_and_invalid_source() {
        let p = paragraph(
            r"NAND output: $Y=\overline{A\cdot B}$ when powered by $V_{DD}$.",
            20.,
        );
        assert_eq!(p.equations.len(), 2);
        assert_eq!(p.text.matches('\u{fffc}').count(), 2);
        assert!(p.equations[1].equation.baseline() > 0.);
        assert!(
            p.equations[0]
                .equation
                .svg([0., 0., 0., 1.])
                .contains("<path")
        );
        let p = paragraph(r"Before $$\frac{1}{2}$$ after", 20.);
        assert_eq!(p.text, "Before \n\u{fffc}\n after");
        let incomplete = r"Keep $\frac{a";
        assert_eq!(paragraph(incomplete, 20.).text, incomplete);
        let invalid = r"Keep $\notARealCommand$ visible";
        assert_eq!(paragraph(invalid, 20.).text, invalid);
        let escaped = r"Price \$5";
        assert_eq!(paragraph(escaped, 20.).text, escaped);
    }
}

#[cfg(test)]
mod stability_color_provenance_tests {
    use super::*;

    /// Explicit TeX black must remain black, unlike inherited paragraph ink.
    #[test]
    fn explicit_black_is_not_recolored_with_paragraph() {
        let ink = [0., 1., 0., 0.5];
        let plain = Equation::parse("x", false, 20.).unwrap().svg(ink);
        let explicit = Equation::parse(r"\textcolor{black}{x}", false, 20.)
            .unwrap()
            .svg(ink);
        let red = Equation::parse(r"\textcolor{red}{x}", false, 20.)
            .unwrap()
            .svg(ink);
        assert!(plain.contains("rgba(0,255,0,0.5)"), "{plain}");
        assert!(explicit.contains("rgba(0,0,0,0.5)"), "{explicit}");
        assert!(red.contains("rgba(255,0,0,0.5)"), "{red}");
    }
}

#[cfg(test)]
mod stability_adjacent_formula_tests {
    use super::*;
    #[test]
    fn consecutive_inline_equations_preserve_both_boxes() {
        let p = paragraph("$x$$y$", 20.);
        assert_eq!(p.equations.len(), 2);
        assert_eq!(p.text, "\u{fffc}\u{fffc}");
        let p = paragraph("$x$$$y$$", 20.);
        assert_eq!(p.equations.len(), 2);
    }
}
