//! Native LaTeX parsing and layout, independent of the desktop and document storage.
pub mod completion;
use ratex_layout::{LayoutOptions, layout, to_display_list, validate_layout};
use ratex_types::{
    color::Color,
    display_item::{DisplayItem, DisplayList},
    math_style::MathStyle,
};

/// The sized equation owns a reusable vector display list, not a screenshot of the formula.
#[derive(Debug, Clone)]
pub struct Equation {
    list: DisplayList,
    size: f32,
}
impl Equation {
    /// Invalid or incomplete formulas return None so the original source remains visible/editable.
    pub fn parse(source: &str, display: bool, size: f32) -> Option<Self> {
        if source.trim().is_empty() || !size.is_finite() || size <= 0. {
            return None;
        }
        let nodes = ratex_parser::parse(source).ok()?;
        let options = LayoutOptions::default().with_style(if display {
            MathStyle::Display
        } else {
            MathStyle::Text
        });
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
        Some(Self { list, size })
    }
    /// Pixel metrics use ordinary text's font size as the em, including both ascent and descent.
    pub fn width(&self) -> f32 {
        (self.list.width * f64::from(self.size)) as f32
    }
    pub fn height(&self) -> f32 {
        (self.list.total_height() * f64::from(self.size)) as f32
    }
    pub fn baseline(&self) -> f32 {
        (self.list.height * f64::from(self.size)) as f32
    }

    /// Generate self-contained vector glyphs using the embedded KaTeX font outlines.
    /// Use the surrounding text ink for default-color glyphs and preserve explicit TeX colors.
    pub fn svg(&self, rgba: [f32; 4]) -> String {
        let mut list = self.list.clone();
        let ink = Color::new(rgba[0], rgba[1], rgba[2], rgba[3]);
        for item in &mut list.items {
            let color = match item {
                DisplayItem::GlyphPath { color, .. }
                | DisplayItem::Line { color, .. }
                | DisplayItem::Rect { color, .. }
                | DisplayItem::Path { color, .. } => color,
            };
            if *color == Color::BLACK {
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
                if double == display {
                    closing = Some(end);
                    break;
                }
                if double {
                    end += 1;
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
