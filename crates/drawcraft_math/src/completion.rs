//! Editable LaTeX completion templates, independent of the desktop widget.

/// A discoverable command with a valid example for both insertion and rendering.
#[derive(Clone, Copy, Debug)]
pub struct Completion {
    pub command: &'static str,
    pub label: &'static str,
    pub example: &'static str,
}

/// Common engineering equations and symbols. Each example is checked against RaTeX in tests.
const ENTRIES: &[Completion] = &[
    Completion {
        command: "int",
        label: "Definite integral",
        example: r"\int_{0}^{\pi}",
    },
    Completion {
        command: "int",
        label: "Integral",
        example: r"\int",
    },
    Completion {
        command: "iint",
        label: "Double integral",
        example: r"\iint",
    },
    Completion {
        command: "iiint",
        label: "Triple integral",
        example: r"\iiint",
    },
    Completion {
        command: "oint",
        label: "Contour integral",
        example: r"\oint",
    },
    Completion {
        command: "frac",
        label: "Fraction",
        example: r"\frac{a}{b}",
    },
    Completion {
        command: "sqrt",
        label: "Square root",
        example: r"\sqrt{x}",
    },
    Completion {
        command: "sqrt",
        label: "Nth root",
        example: r"\sqrt[n]{x}",
    },
    Completion {
        command: "sum",
        label: "Summation",
        example: r"\sum_{n=1}^{N}",
    },
    Completion {
        command: "prod",
        label: "Product",
        example: r"\prod_{i=1}^{N}",
    },
    Completion {
        command: "lim",
        label: "Limit",
        example: r"\lim_{x\to 0}",
    },
    Completion {
        command: "partial",
        label: "Partial derivative",
        example: r"\frac{\partial f}{\partial x}",
    },
    Completion {
        command: "frac",
        label: "Derivative",
        example: r"\frac{df}{dx}",
    },
    Completion {
        command: "binom",
        label: "Binomial coefficient",
        example: r"\binom{n}{k}",
    },
    Completion {
        command: "vec",
        label: "Vector",
        example: r"\vec{v}",
    },
    Completion {
        command: "hat",
        label: "Hat",
        example: r"\hat{x}",
    },
    Completion {
        command: "bar",
        label: "Overbar",
        example: r"\bar{x}",
    },
    Completion {
        command: "overline",
        label: "Overline",
        example: r"\overline{AB}",
    },
    Completion {
        command: "underline",
        label: "Underline",
        example: r"\underline{x}",
    },
    Completion {
        command: "dot",
        label: "Time derivative",
        example: r"\dot{x}",
    },
    Completion {
        command: "ddot",
        label: "Second derivative",
        example: r"\ddot{x}",
    },
    Completion {
        command: "overbrace",
        label: "Overbrace",
        example: r"\overbrace{a+b}^{n}",
    },
    Completion {
        command: "underbrace",
        label: "Underbrace",
        example: r"\underbrace{a+b}_{n}",
    },
    Completion {
        command: "left",
        label: "Parentheses",
        example: r"\left(x\right)",
    },
    Completion {
        command: "left",
        label: "Absolute value",
        example: r"\left|x\right|",
    },
    Completion {
        command: "left",
        label: "Brackets",
        example: r"\left[x\right]",
    },
    Completion {
        command: "left",
        label: "Braces",
        example: r"\left\{x\right\}",
    },
    Completion {
        command: "begin",
        label: "Matrix",
        example: r"\begin{pmatrix}a&b\\c&d\end{pmatrix}",
    },
    Completion {
        command: "begin",
        label: "Determinant",
        example: r"\begin{vmatrix}a&b\\c&d\end{vmatrix}",
    },
    Completion {
        command: "begin",
        label: "Piecewise function",
        example: r"\begin{cases}x&x\geq0\\-x&x<0\end{cases}",
    },
    Completion {
        command: "begin",
        label: "Aligned equations",
        example: r"\begin{aligned}a&=b\\c&=d\end{aligned}",
    },
    Completion {
        command: "sin",
        label: "Sine",
        example: r"\sin",
    },
    Completion {
        command: "cos",
        label: "Cosine",
        example: r"\cos",
    },
    Completion {
        command: "tan",
        label: "Tangent",
        example: r"\tan",
    },
    Completion {
        command: "ln",
        label: "Natural logarithm",
        example: r"\ln",
    },
    Completion {
        command: "log",
        label: "Logarithm",
        example: r"\log",
    },
    Completion {
        command: "exp",
        label: "Exponential",
        example: r"\exp",
    },
    Completion {
        command: "infty",
        label: "Infinity",
        example: r"\infty",
    },
    Completion {
        command: "nabla",
        label: "Nabla",
        example: r"\nabla",
    },
    Completion {
        command: "pm",
        label: "Plus or minus",
        example: r"\pm",
    },
    Completion {
        command: "mp",
        label: "Minus or plus",
        example: r"\mp",
    },
    Completion {
        command: "times",
        label: "Multiplication",
        example: r"\times",
    },
    Completion {
        command: "cdot",
        label: "Dot product",
        example: r"\cdot",
    },
    Completion {
        command: "div",
        label: "Division",
        example: r"\div",
    },
    Completion {
        command: "leq",
        label: "Less than or equal",
        example: r"\leq",
    },
    Completion {
        command: "geq",
        label: "Greater than or equal",
        example: r"\geq",
    },
    Completion {
        command: "neq",
        label: "Not equal",
        example: r"\neq",
    },
    Completion {
        command: "approx",
        label: "Approximately equal",
        example: r"\approx",
    },
    Completion {
        command: "equiv",
        label: "Equivalent",
        example: r"\equiv",
    },
    Completion {
        command: "propto",
        label: "Proportional",
        example: r"\propto",
    },
    Completion {
        command: "to",
        label: "Right arrow",
        example: r"\to",
    },
    Completion {
        command: "leftarrow",
        label: "Left arrow",
        example: r"\leftarrow",
    },
    Completion {
        command: "rightarrow",
        label: "Right arrow",
        example: r"\rightarrow",
    },
    Completion {
        command: "leftrightarrow",
        label: "Two-way arrow",
        example: r"\leftrightarrow",
    },
    Completion {
        command: "Rightarrow",
        label: "Implies",
        example: r"\Rightarrow",
    },
    Completion {
        command: "Leftrightarrow",
        label: "If and only if",
        example: r"\Leftrightarrow",
    },
    Completion {
        command: "in",
        label: "Element of",
        example: r"\in",
    },
    Completion {
        command: "notin",
        label: "Not an element",
        example: r"\notin",
    },
    Completion {
        command: "subset",
        label: "Subset",
        example: r"\subset",
    },
    Completion {
        command: "subseteq",
        label: "Subset or equal",
        example: r"\subseteq",
    },
    Completion {
        command: "cup",
        label: "Union",
        example: r"\cup",
    },
    Completion {
        command: "cap",
        label: "Intersection",
        example: r"\cap",
    },
    Completion {
        command: "emptyset",
        label: "Empty set",
        example: r"\emptyset",
    },
    Completion {
        command: "forall",
        label: "For all",
        example: r"\forall",
    },
    Completion {
        command: "exists",
        label: "Exists",
        example: r"\exists",
    },
    Completion {
        command: "land",
        label: "Logical AND",
        example: r"\land",
    },
    Completion {
        command: "lor",
        label: "Logical OR",
        example: r"\lor",
    },
    Completion {
        command: "neg",
        label: "Logical NOT",
        example: r"\neg",
    },
    Completion {
        command: "angle",
        label: "Angle",
        example: r"\angle",
    },
    Completion {
        command: "perp",
        label: "Perpendicular",
        example: r"\perp",
    },
    Completion {
        command: "parallel",
        label: "Parallel",
        example: r"\parallel",
    },
    Completion {
        command: "therefore",
        label: "Therefore",
        example: r"\therefore",
    },
    Completion {
        command: "because",
        label: "Because",
        example: r"\because",
    },
    Completion {
        command: "ldots",
        label: "Ellipsis",
        example: r"\ldots",
    },
    Completion {
        command: "cdots",
        label: "Centered dots",
        example: r"\cdots",
    },
    Completion {
        command: "alpha",
        label: "alpha",
        example: r"\alpha",
    },
    Completion {
        command: "beta",
        label: "beta",
        example: r"\beta",
    },
    Completion {
        command: "gamma",
        label: "gamma",
        example: r"\gamma",
    },
    Completion {
        command: "delta",
        label: "delta",
        example: r"\delta",
    },
    Completion {
        command: "epsilon",
        label: "epsilon",
        example: r"\epsilon",
    },
    Completion {
        command: "varepsilon",
        label: "varepsilon",
        example: r"\varepsilon",
    },
    Completion {
        command: "zeta",
        label: "zeta",
        example: r"\zeta",
    },
    Completion {
        command: "eta",
        label: "eta",
        example: r"\eta",
    },
    Completion {
        command: "theta",
        label: "theta",
        example: r"\theta",
    },
    Completion {
        command: "vartheta",
        label: "vartheta",
        example: r"\vartheta",
    },
    Completion {
        command: "iota",
        label: "iota",
        example: r"\iota",
    },
    Completion {
        command: "kappa",
        label: "kappa",
        example: r"\kappa",
    },
    Completion {
        command: "lambda",
        label: "lambda",
        example: r"\lambda",
    },
    Completion {
        command: "mu",
        label: "mu",
        example: r"\mu",
    },
    Completion {
        command: "nu",
        label: "nu",
        example: r"\nu",
    },
    Completion {
        command: "xi",
        label: "xi",
        example: r"\xi",
    },
    Completion {
        command: "pi",
        label: "pi",
        example: r"\pi",
    },
    Completion {
        command: "varpi",
        label: "varpi",
        example: r"\varpi",
    },
    Completion {
        command: "rho",
        label: "rho",
        example: r"\rho",
    },
    Completion {
        command: "varrho",
        label: "varrho",
        example: r"\varrho",
    },
    Completion {
        command: "sigma",
        label: "sigma",
        example: r"\sigma",
    },
    Completion {
        command: "varsigma",
        label: "varsigma",
        example: r"\varsigma",
    },
    Completion {
        command: "tau",
        label: "tau",
        example: r"\tau",
    },
    Completion {
        command: "upsilon",
        label: "upsilon",
        example: r"\upsilon",
    },
    Completion {
        command: "phi",
        label: "phi",
        example: r"\phi",
    },
    Completion {
        command: "varphi",
        label: "varphi",
        example: r"\varphi",
    },
    Completion {
        command: "chi",
        label: "chi",
        example: r"\chi",
    },
    Completion {
        command: "psi",
        label: "psi",
        example: r"\psi",
    },
    Completion {
        command: "omega",
        label: "omega",
        example: r"\omega",
    },
    Completion {
        command: "Gamma",
        label: "Capital Gamma",
        example: r"\Gamma",
    },
    Completion {
        command: "Delta",
        label: "Capital Delta",
        example: r"\Delta",
    },
    Completion {
        command: "Theta",
        label: "Capital Theta",
        example: r"\Theta",
    },
    Completion {
        command: "Lambda",
        label: "Capital Lambda",
        example: r"\Lambda",
    },
    Completion {
        command: "Xi",
        label: "Capital Xi",
        example: r"\Xi",
    },
    Completion {
        command: "Pi",
        label: "Capital Pi",
        example: r"\Pi",
    },
    Completion {
        command: "Sigma",
        label: "Capital Sigma",
        example: r"\Sigma",
    },
    Completion {
        command: "Upsilon",
        label: "Capital Upsilon",
        example: r"\Upsilon",
    },
    Completion {
        command: "Phi",
        label: "Capital Phi",
        example: r"\Phi",
    },
    Completion {
        command: "Psi",
        label: "Capital Psi",
        example: r"\Psi",
    },
    Completion {
        command: "Omega",
        label: "Capital Omega",
        example: r"\Omega",
    },
    // Keep the ordinary command order for bare/single-letter searches.
    // Exact cb queries still rank both DrawCraft checkbox state templates first.
    Completion {
        command: "cb",
        label: "Unchecked checkbox",
        example: r"\cb{0}",
    },
    Completion {
        command: "cb",
        label: "Checked checkbox",
        example: r"\cb{1}",
    },
];

/// Match only at an unfinished math command, retaining the text before the last backslash.
/// The widget supplies character indices, so Unicode prose never becomes a byte offset.
pub fn matches(text: &str, word: &str, start: usize, end: usize) -> Vec<(String, Completion)> {
    let Some(slash) = word.rfind('\\') else {
        return Vec::new();
    };
    let prefix = &word[slash + 1..];
    // A suffix continuing this command would be duplicated by the editor's prefix replacement.
    if text
        .chars()
        .nth(end)
        .is_some_and(|c| c.is_ascii_alphabetic())
        || word[..slash].ends_with('\\')
    {
        return Vec::new();
    }
    let before: String = text
        .chars()
        .take(start + word[..slash].chars().count())
        .collect();
    if !in_math(&before) {
        return Vec::new();
    }
    // With an existing argument or script after the caret, completion should
    // edit only the control word. Inserting a full example there duplicates the
    // user's already-written TeX arguments.
    let has_arguments = text
        .chars()
        .skip(end)
        .find(|c| !c.is_whitespace())
        .is_some_and(|c| matches!(c, '{' | '_' | '^'));
    let lower = prefix.to_ascii_lowercase();
    let mut result: Vec<_> = ENTRIES
        .iter()
        .copied()
        .filter(|entry| {
            // A first letter means command prefix, not an unrelated label
            // containing that letter. Longer queries retain descriptive search.
            entry.command.starts_with(prefix)
                || (prefix.len() > 1 && entry.label.to_ascii_lowercase().contains(&lower))
        })
        .collect();
    // Exact command matches first, then prefixes, then descriptive searches, preserving template order.
    result.sort_by_key(|entry| {
        if entry.command == prefix {
            0
        } else if entry.command.starts_with(prefix) {
            1
        } else {
            2
        }
    });
    result
        .into_iter()
        .map(|entry| {
            if has_arguments {
                return (format!("{}\\{}", &word[..slash], entry.command), entry);
            }
            // A space terminates a bare control word so typing the next variable cannot turn it into
            // an unknown command; TeX ignores this separator during rendering.
            let suffix = if entry.example.ends_with(|c: char| c.is_ascii_alphabetic()) {
                " "
            } else {
                ""
            };
            (
                format!("{}{}{}", &word[..slash], entry.example, suffix),
                entry,
            )
        })
        .collect()
}

/// Track the same single-line inline and multi-line display delimiters as the paragraph parser.
fn in_math(before: &str) -> bool {
    let bytes = before.as_bytes();
    let mut mode = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\n' && mode == 1 {
            mode = 0;
        }
        if bytes[i] == b'$' && super::unescaped(bytes, i) {
            // Match paragraph parsing: an inline close consumes one dollar,
            // even if the next dollar begins a new inline/display expression.
            if mode == 1 {
                mode = 0;
                i += 1;
                continue;
            }
            let count = if bytes.get(i + 1) == Some(&b'$') {
                2
            } else {
                1
            };
            if mode == count {
                mode = 0;
            } else if mode == 0 {
                mode = count;
            }
            i += count;
        } else {
            i += 1;
        }
    }
    mode != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every suggested example must actually render with the selected math engine.
    #[test]
    fn templates_parse() {
        for entry in ENTRIES {
            assert!(
                crate::Equation::parse(entry.example, true, 20.).is_some(),
                "{}",
                entry.example
            );
        }
    }

    /// Both checkbox templates appear for the exact command and preserve math context.
    #[test]
    fn checkbox_completion_offers_both_states() {
        let suggestions = matches(r"$\cb", r"\cb", 1, 4);
        let states = suggestions
            .iter()
            .filter(|(_, e)| e.command == "cb")
            .map(|(insertion, _)| insertion.as_str())
            .collect::<Vec<_>>();
        assert_eq!(states, [r"\cb{0}", r"\cb{1}"]);
        assert!(matches(r"\cb", r"\cb", 0, 3).is_empty());
    }

    /// Only math commands are completed, including Unicode and descriptive search.
    #[test]
    fn math_context_and_prefix() {
        let query = |text: &str, word: &str| {
            matches(
                text,
                word,
                text.chars().count() - word.chars().count(),
                text.chars().count(),
            )
        };
        assert!(query(r"prose \int", r"\int").is_empty());
        assert!(query(r"price \$20 \int", r"\int").is_empty());
        let list = query(r"∫: $\int", r"\int");
        assert_eq!(list[0].0, r"\int_{0}^{\pi}");
        assert!(
            query(r"$$\integral", r"\integral")
                .iter()
                .any(|(_, e)| e.command == "int")
        );
        assert_eq!(query(r"$\sin\fr", r"\sin\fr")[0].0, r"\sin\frac{a}{b}");
        assert!(query(r"$x$ \int", r"\int").is_empty());
        assert!(matches(r"$\fraction", r"\fr", 1, 4).is_empty());
    }
}

#[cfg(test)]
mod stability_completion_tests {
    use super::*;

    /// An already written argument list or script stays intact when completing
    /// the control word immediately before it.
    #[test]
    fn completion_keeps_existing_arguments() {
        for (source, word, end, command) in [
            (r"$\frac{a}{b}$", r"\frac", 6, "frac"),
            (r"$\fr{a}{b}$", r"\fr", 4, "frac"),
            (r"$\int_{0}^{1}$", r"\int", 5, "int"),
        ] {
            let results = matches(source, word, 1, end);
            let (insertion, _) = results
                .iter()
                .find(|(_, entry)| entry.command == command)
                .unwrap();
            assert_eq!(insertion, &format!("\\{command}"));
        }
        assert_eq!(matches(r"$\fr", r"\fr", 1, 4)[0].0, r"\frac{a}{b}");
    }
}

#[cfg(test)]
mod stability_completion_order_tests {
    use super::*;

    #[test]
    fn bare_and_single_letter_queries_follow_command_order() {
        let bare = matches(r"$\", r"\", 1, 2);
        assert_ne!(bare[0].1.command, "cb");
        let c = matches(r"$\c", r"\c", 1, 3);
        assert!(c.iter().all(|(_, entry)| entry.command.starts_with('c')));
        assert_ne!(c[0].1.command, "cb");
        let exact = matches(r"$\cb", r"\cb", 1, 4);
        assert_eq!(exact[0].1.command, "cb");
        assert_eq!(exact[1].1.command, "cb");
    }
}
