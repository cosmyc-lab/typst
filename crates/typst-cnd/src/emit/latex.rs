//! The LaTeX of a formula: the `latex` of a `raw` (spec §4.1, §6.6), what
//! a Markdown reader typesets between dollars.
//!
//! It is read from Typst's math elements, as the linear form is
//! ([`super::linear`]), so a variable, a function or a package has already
//! done its work. It keeps to what `KaTeX` and `MathJax` both read, without a
//! package to load. What LaTeX has no word for is written as the character
//! Typst renders.
//!
//! Spaces follow Typst's rule: one of the source shows beside words and bars
//! only, and only where no operator, relation or delimiter sets its own.
//!
//! What is approximate: a bracket, a parenthesis or a shell over or under a
//! term is drawn as a brace, Greek letters have no upright shape, and the
//! small double-struck, script and Greek double-struck letters depend on the
//! reader's font.

use codex::styling::{MathStyle, MathVariant, to_style};
use typst_library::foundations::{
    Content, ContextElem, PlainText, Resolve, SequenceElem, StyleChain, StyledElem,
    SymbolElem, Value,
};
use typst_library::layout::{Em, HAlignment, HElem, HideElem, Spacing};
use typst_library::math::{
    AccentElem, AlignPointElem, AttachElem, Augment, BinomElem, CancelElem, CasesElem,
    ClassElem, DelimiterPair, EquationElem, FracElem, FracStyle, LimitsElem, LrElem,
    MatElem, MathSize, MidElem, OpElem, OverbraceElem, OverbracketElem, OverlineElem,
    OverparenElem, OvershellElem, PrimesElem, RootElem, ScriptsElem, StretchElem,
    UnderbraceElem, UnderbracketElem, UnderlineElem, UnderparenElem, UndershellElem,
    VecElem,
};
use typst_library::model::{CiteElem, RefElem};
use typst_library::text::{LinebreakElem, SpaceElem, StrikeElem, TextElem};
use typst_utils::default_math_class;
use unicode_math_class::MathClass;

use crate::emit::formula_contexts;

/// The LaTeX of an equation body, without its dollars (see the module
/// documentation). `None` for an empty formula, or one LaTeX cannot write.
pub fn math_latex(body: &Content) -> Option<String> {
    // A bar with a space on each side is the one of "such that".
    // The end of a row is written with the same signs as a space.
    let latex = latex(body, StyleChain::default())
        .split("\\\\")
        .map(|row| row.replace("\\ \\vert\\ ", " \\mid "))
        .collect::<Vec<_>>()
        .join("\\\\");
    (!latex.is_empty() && !latex.contains(UNKNOWN)).then_some(latex)
}

/// Where a row may align with the others, until the whole is read: a tab in
/// an environment, nothing elsewhere.
const ALIGN: char = '\u{e000}';
/// The end of a row, until the whole is read.
const ROW: char = '\u{e001}';
/// What LaTeX has no way to write: the formula keeps its source alone.
const UNKNOWN: char = '\u{e002}';
/// A bar as tall as the delimiters around it, until they are read.
const MIDDLE: char = '\u{e003}';

/// The LaTeX of `content` under `styles`, its rows aligned if it has several.
fn latex(content: &Content, styles: StyleChain) -> String {
    aligned(rows(content, styles)).replace(MIDDLE, "\\mid ")
}

/// `rows` as they stand: aligned where they say, else each centered.
fn aligned(rows: String) -> String {
    if !rows.contains(ROW) {
        return rows.replace(ALIGN, "");
    }
    let name = if rows.contains(ALIGN) { "aligned" } else { "gathered" };
    environment(name, &rows.replace(ALIGN, "&").replace(ROW, "\\\\"))
}

/// The LaTeX of `content`, its alignment points and row ends still marked.
fn rows(content: &Content, styles: StyleChain) -> String {
    let mut line = Line::default();
    line.content(content, styles);
    line.out.trim().to_owned()
}

/// LaTeX being written, token by token.
#[derive(Debug)]
struct Line {
    out: String,
    /// The source has a space here.
    spaced: bool,
    /// The last token is words, which a space of the source sets apart.
    after_words: bool,
    /// A command that takes what follows with it: no space after it.
    glued: bool,
    /// The last token has scripts, which another would double.
    scripted: bool,
    /// The class of the last token, and of the next.
    last: MathClass,
    next: MathClass,
}

impl Default for Line {
    fn default() -> Self {
        Self {
            out: String::new(),
            spaced: false,
            after_words: false,
            glued: false,
            scripted: false,
            last: MathClass::Normal,
            next: MathClass::Normal,
        }
    }
}

impl Line {
    fn token(&mut self, text: &str) {
        self.push(text, false);
    }

    fn push(&mut self, text: &str, words: bool) {
        if text.is_empty() {
            return;
        }
        let spaced = std::mem::take(&mut self.spaced);
        let glued = std::mem::take(&mut self.glued);
        self.scripted = false;
        let last = std::mem::replace(&mut self.last, self.next);
        if spaced && !glued && !self.out.is_empty() {
            let is_shown = words
                || self.after_words
                || last == MathClass::Fence
                || self.next == MathClass::Fence;
            let has_own = spaces_itself(last)
                || spaces_itself(self.next)
                || last == MathClass::Opening
                || self.next == MathClass::Closing;
            self.out.push_str(if is_shown && !has_own { "\\ " } else { " " });
        } else if ends_in_command(&self.out)
            && text.starts_with(|c: char| c.is_ascii_alphabetic())
        {
            self.out.push(' ');
        }
        self.after_words = words;
        self.out.push_str(text);
    }

    fn content(&mut self, content: &Content, styles: StyleChain) {
        if let Some(sequence) = content.to_packed::<SequenceElem>() {
            for child in &sequence.children {
                self.content(child, styles);
            }
            return;
        }
        self.next = class_of(content);
        if let Some(styled) = content.to_packed::<StyledElem>() {
            let styles = styles.chain(&styled.styles);
            if !styled.styles.has(EquationElem::size) {
                return self.content(&styled.child, styles);
            }
            let body = latex(&styled.child, styles);
            if !body.is_empty() {
                let size = match styles.get(EquationElem::size) {
                    MathSize::Display => "display",
                    MathSize::Text => "text",
                    MathSize::Script => "script",
                    MathSize::ScriptScript => "scriptscript",
                };
                self.token(&format!("{{\\{size}style {body}}}"));
            }
        } else if let Some(equation) = content.to_packed::<EquationElem>() {
            self.content(&equation.body, styles);
        } else if content.is::<HideElem>() {
            // A phantom: the room of an index printed elsewhere.
        } else if content.is::<ContextElem>() {
            if let Some(returned) = formula_contexts::returned_by(content) {
                self.content(&returned, styles);
            }
        } else if content.is::<SpaceElem>() {
            self.spaced = true;
        } else if let Some(h) = content.to_packed::<HElem>() {
            self.space(&h.amount, h.weak.get(styles), styles);
        } else if content.is::<LinebreakElem>() {
            self.spaced = true;
            self.after_words = false;
            self.token(&ROW.to_string());
            // The space after it is the source's alone.
            self.last = MathClass::Opening;
            self.spaced = true;
        } else if content.is::<AlignPointElem>() {
            self.token(&ALIGN.to_string());
        } else if let Some(symbol) = content.to_packed::<SymbolElem>() {
            self.symbol(&symbol.text, styles);
        } else if let Some(text) = content.to_packed::<TextElem>() {
            self.text(&text.text, styles);
        } else if let Some(class) = content.to_packed::<ClassElem>() {
            self.class(class.class, &class.body, styles);
        } else if let Some(lr) = content.to_packed::<LrElem>() {
            self.token(&delimited(&lr.body, styles));
        } else if let Some(attach) = content.to_packed::<AttachElem>() {
            self.token(&attached(attach, styles));
            self.scripted = true;
        } else if let Some(primes) = content.to_packed::<PrimesElem>() {
            // Primes of their own, after a space: not those of what precedes.
            self.token(&format!("{{}}{}", "'".repeat(primes.count)));
        } else if let Some(frac) = content.to_packed::<FracElem>() {
            self.token(&fraction(frac, styles));
        } else if let Some(root) = content.to_packed::<RootElem>() {
            let radicand = latex(&root.radicand, styles);
            self.token(&match root.index.get_cloned(styles) {
                // In braces: an index may hold a bracket.
                Some(index) => {
                    format!("\\sqrt[{{{}}}]{{{radicand}}}", latex(&index, styles))
                }
                None => format!("\\sqrt{{{radicand}}}"),
            });
        } else if let Some(binom) = content.to_packed::<BinomElem>() {
            self.token(&format!(
                "\\binom{{{}}}{{{}}}",
                latex(&binom.upper, styles),
                joined(&binom.lower, ", ", styles)
            ));
        } else if let Some(mat) = content.to_packed::<MatElem>() {
            let rows: Vec<_> =
                mat.rows.iter().map(|row| joined(row, " & ", styles)).collect();
            let columns = mat.rows.iter().map(Vec::len).max().unwrap_or(0);
            self.token(&array(
                mat.delim.get(styles),
                mat.align.get(styles),
                mat.augment.get_cloned(styles).as_ref(),
                columns,
                &rows,
            ));
        } else if let Some(vec) = content.to_packed::<VecElem>() {
            let rows: Vec<_> =
                vec.children.iter().map(|child| latex(child, styles)).collect();
            self.token(&array(
                vec.delim.get(styles),
                vec.align.get(styles),
                None,
                1,
                &rows,
            ));
        } else if let Some(cases) = content.to_packed::<CasesElem>() {
            self.token(&cases_of(cases, styles));
        } else if let Some(cancel) = content.to_packed::<CancelElem>() {
            let command = if cancel.cross.get(styles) {
                "xcancel"
            } else if cancel.inverted.get(styles) {
                "bcancel"
            } else {
                "cancel"
            };
            self.token(&struck(&cancel.body, command, styles));
        } else if let Some(strike) = content.to_packed::<StrikeElem>() {
            self.token(&struck(&strike.body, "cancel", styles));
        } else if let Some(op) = content.to_packed::<OpElem>() {
            self.token(&operator(op, styles));
        } else if let Some(accent) = content.to_packed::<AccentElem>() {
            self.token(&accented(accent, styles));
        } else if let Some(line) = content.to_packed::<OverlineElem>() {
            self.token(&format!("\\overline{{{}}}", latex(&line.body, styles)));
        } else if let Some(line) = content.to_packed::<UnderlineElem>() {
            self.token(&format!("\\underline{{{}}}", latex(&line.body, styles)));
        } else if let Some((body, annotation, over)) = annotated(content, styles) {
            let (brace, mark) =
                if over { ("overbrace", '^') } else { ("underbrace", '_') };
            let mut text = format!("\\{brace}{{{}}}", latex(body, styles));
            if let Some(annotation) = annotation {
                text.push_str(&format!("{mark}{{{}}}", latex(&annotation, styles)));
            }
            self.token(&text);
        } else if let Some(limits) = content.to_packed::<LimitsElem>() {
            // Asked for display alone, they are what an operator does.
            let always = if limits.inline.get(styles) { "\\limits" } else { "" };
            self.token(&format!("\\mathop{{{}}}{always}", latex(&limits.body, styles)));
        } else if let Some(scripts) = content.to_packed::<ScriptsElem>() {
            self.token(&format!(
                "\\mathop{{{}}}\\nolimits",
                latex(&scripts.body, styles)
            ));
        } else if let Some(mid) = content.to_packed::<MidElem>() {
            let bar = lone_char(unwrapped(&mid.body));
            if matches!(bar, Some('|' | '∣')) {
                self.token(&MIDDLE.to_string());
            } else {
                self.token(&format!("\\mathrel{{{}}}", latex(&mid.body, styles)));
            }
        } else if let Some(stretch) = content.to_packed::<StretchElem>() {
            self.content(&stretch.body, styles);
        } else if let Some(reference) = content.to_packed::<RefElem>() {
            self.words(&format!("@{}", reference.target.resolve().as_str()));
        } else if let Some(cite) = content.to_packed::<CiteElem>() {
            self.words(&format!("@{}", cite.key.resolve().as_str()));
        } else if let Some(textable) = content.with::<dyn PlainText>() {
            let mut text = ecow::EcoString::new();
            textable.plain_text(&mut text);
            self.words(text.trim());
        } else {
            for (_, value) in content.fields() {
                self.value(value, styles);
            }
        }
    }

    fn value(&mut self, value: Value, styles: StyleChain) {
        match value {
            Value::Content(content) => self.content(&content, styles),
            Value::Array(array) => {
                for value in array {
                    self.value(value, styles);
                }
            }
            _ => {}
        }
    }

    /// A symbol: a space, or letters and signs.
    fn symbol(&mut self, text: &str, styles: StyleChain) {
        if let Some(space) = lone_space(text) {
            return self.explicit(space);
        }
        // A sign that is a script to LaTeX: on a base of its own, when what
        // precedes has its scripts already.
        let token = letters(text, styles, false);
        if self.scripted && token.starts_with('\'') {
            self.token("{}");
        }
        self.token(&token);
    }

    /// Text of the formula: a number, letters in a style, or words.
    fn text(&mut self, text: &str, styles: StyleChain) {
        if let Some(space) = lone_space(text) {
            return self.explicit(space);
        }
        let is_number = text.chars().all(|c| c.is_ascii_digit() || c == '.');
        let is_letters = text.chars().all(|c| c.is_ascii_alphanumeric());
        let is_styled = styles.get(EquationElem::variant).is_some()
            || styles.get(EquationElem::italic).is_some()
            || styles.get(EquationElem::bold);
        if is_number || (is_letters && is_styled) {
            // A number needs no space beside it, letters are words.
            self.push(&letters(text, styles, true), !is_number);
            return;
        }
        let command = match styles.get(EquationElem::variant) {
            Some(MathVariant::SansSerif) => "textsf",
            Some(MathVariant::Monospace) => "texttt",
            _ if styles.get(EquationElem::bold) => "textbf",
            _ if styles.get(EquationElem::italic) == Some(true) => "textit",
            _ => "text",
        };
        self.push(&words(text, command), true);
    }

    fn words(&mut self, text: &str) {
        self.push(&words(text, "text"), true);
    }

    fn class(&mut self, class: MathClass, body: &Content, styles: StyleChain) {
        let command = match class {
            MathClass::Relation => "mathrel",
            MathClass::Binary | MathClass::Vary => "mathbin",
            MathClass::Large => "mathop",
            MathClass::Opening => "mathopen",
            MathClass::Closing => "mathclose",
            MathClass::Punctuation => "mathpunct",
            _ => {
                self.content(body, styles);
                self.glued = class == MathClass::Unary;
                return;
            }
        };
        self.token(&format!("\\{command}{{{}}}", latex(body, styles)));
    }

    /// Explicit spacing, as the nearest of LaTeX's own.
    fn space(&mut self, amount: &Spacing, weak: bool, styles: StyleChain) {
        // A weak space opens no line and adds to no other.
        if weak && (self.out.is_empty() || self.out.ends_with([ALIGN, ROW])) {
            return;
        }
        let Spacing::Rel(rel) = amount else {
            self.spaced = true;
            return;
        };
        let size = styles.resolve(TextElem::size);
        let em: f64 = rel.abs.resolve(styles).to_pt() / size.to_pt();
        let command = match em {
            em if em < 0.0 => "\\!",
            em if em < 0.01 => return,
            em if em < Em::new(0.2).get() => "\\,",
            em if em < Em::new(0.25).get() => "\\:",
            em if em < Em::new(0.6).get() => "\\;",
            em if em < Em::new(1.5).get() => "\\quad",
            _ => "\\qquad",
        };
        self.explicit(command);
    }

    /// A space of its own, which replaces the one of the source.
    fn explicit(&mut self, command: &str) {
        self.spaced = false;
        self.after_words = false;
        self.next = MathClass::Normal;
        self.token(command);
        // The source's own no longer shows.
        self.last = MathClass::Opening;
        if command.ends_with(char::is_alphabetic) {
            self.spaced = true;
        } else {
            self.glued = true;
        }
    }
}

/// Whether LaTeX, as Typst, sets its own space around this class.
fn spaces_itself(class: MathClass) -> bool {
    matches!(
        class,
        MathClass::Relation
            | MathClass::Binary
            | MathClass::Vary
            | MathClass::Large
            | MathClass::Punctuation
    )
}

/// The class Typst spaces `content` by.
fn class_of(content: &Content) -> MathClass {
    let content = unwrapped(content);
    if let Some(symbol) = content.to_packed::<SymbolElem>() {
        let c = symbol.text.chars().next();
        return c.and_then(default_math_class).unwrap_or(MathClass::Normal);
    }
    if let Some(class) = content.to_packed::<ClassElem>() {
        return class.class;
    }
    if let Some(attach) = content.to_packed::<AttachElem>() {
        return class_of(&attach.base);
    }
    if let Some(stretch) = content.to_packed::<StretchElem>() {
        return class_of(&stretch.body);
    }
    if let Some(limits) = content.to_packed::<LimitsElem>() {
        return class_of(&limits.body);
    }
    if let Some(scripts) = content.to_packed::<ScriptsElem>() {
        return class_of(&scripts.body);
    }
    if content.is::<OpElem>() {
        MathClass::Large
    } else if content.is::<MidElem>() {
        MathClass::Relation
    } else {
        MathClass::Normal
    }
}

/// The LaTeX of a text that is one space, or several.
fn lone_space(text: &str) -> Option<&'static str> {
    if text.is_empty() || !text.chars().all(char::is_whitespace) {
        return None;
    }
    Some(match text {
        "\u{2003}" => "\\quad",
        "\u{2003}\u{2003}" => "\\qquad",
        "\u{2006}" | "\u{2009}" | "\u{200a}" | "\u{202f}" => "\\,",
        "\u{205f}" => "\\:",
        "\u{2002}" => "\\;\\,",
        // Not `\ `, which a reader that trims the formula would break.
        _ => "~",
    })
}

/// Whether `out` ends in the name of a command, which a letter would extend.
fn ends_in_command(out: &str) -> bool {
    let name = out.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    name.len() < out.len()
        && name.ends_with('\\')
        // Not the `\\` that ends a row.
        && !name.ends_with("\\\\")
}

/// The LaTeX of each of `items`, joined by `separator`: cells of a row, rows
/// of a vector. Their own alignment points have no column to go to.
fn joined(items: &[Content], separator: &str, styles: StyleChain) -> String {
    items
        .iter()
        .map(|item| latex(item, styles))
        .collect::<Vec<_>>()
        .join(separator)
}

/// Cases, whose alignment points part the value from its condition. LaTeX has
/// an environment for the usual ones: a brace on the left, two columns.
fn cases_of(cases: &CasesElem, styles: StyleChain) -> String {
    let mut columns = 1;
    let rows: Vec<_> = cases
        .children
        .iter()
        .map(|case| {
            let row = rows(case, styles);
            if row.contains(ROW) {
                return latex(case, styles);
            }
            columns = columns.max(row.matches(ALIGN).count() + 1);
            // The gap between the columns stands for the source's space.
            row.replace(&format!("{ALIGN}\\ "), &ALIGN.to_string())
                .replace(ALIGN, "& ")
                .replace(MIDDLE, "\\mid ")
        })
        .collect();
    let delim = cases.delim.get(styles);
    let is_reverse = cases.reverse.get(styles);
    let body = guarded(&rows.join(" \\\\ "));
    if delim.open() == Some('{') && !is_reverse && columns <= 2 {
        return environment("cases", &body);
    }
    let body =
        format!("\\begin{{array}}{{{}}} {body} \\end{{array}}", "l".repeat(columns));
    if is_reverse {
        fenced(None, delim.close(), &body)
    } else {
        fenced(delim.open(), None, &body)
    }
}

fn environment(name: &str, body: &str) -> String {
    format!("\\begin{{{name}}} {} \\end{{{name}}}", guarded(body))
}

/// `rows` where a bracket that opens one is not the option of what is before.
fn guarded(rows: &str) -> String {
    let start = if rows.starts_with('[') { "{}" } else { "" };
    format!("{start}{}", rows.replace("\\\\ [", "\\\\ {}["))
}

/// `body` between delimiters as tall as it.
fn fenced(open: Option<char>, close: Option<char>, body: &str) -> String {
    let side =
        |c: Option<char>, opens| c.and_then(|c| delimiter(c, opens)).unwrap_or(".");
    format!("\\left{} {body} \\right{}", side(open, true), side(close, false))
}

/// A matrix or a vector: an environment of its own when its columns are
/// centered and no line parts them.
fn array(
    delim: DelimiterPair,
    align: HAlignment,
    augment: Option<&Augment>,
    columns: usize,
    rows: &[String],
) -> String {
    let column = match align {
        HAlignment::Left | HAlignment::Start => "l",
        HAlignment::Right | HAlignment::End => "r",
        HAlignment::Center => "c",
    };
    if augment.is_none() && column == "c" {
        return matrix(delim, &rows.join(" \\\\ "));
    }
    // An offset counts from the start, or from the end when negative.
    let is_ruled = |offsets: &[isize], at: usize, count: usize| {
        offsets.iter().any(|&offset| {
            let offset = if offset < 0 { offset + count as isize } else { offset };
            offset == at as isize
        })
    };
    let vlines = augment.map_or(&[][..], |augment| &augment.vline.0);
    let hlines = augment.map_or(&[][..], |augment| &augment.hline.0);
    let mut spec = String::new();
    for at in 0..=columns {
        if is_ruled(vlines, at, columns) {
            spec.push('|');
        }
        if at < columns {
            spec.push_str(column);
        }
    }
    let mut body = String::new();
    for at in 0..=rows.len() {
        if at > 0 && (at < rows.len() || is_ruled(hlines, at, rows.len())) {
            body.push_str(" \\\\ ");
        }
        if is_ruled(hlines, at, rows.len()) {
            body.push_str("\\hline ");
        }
        body.push_str(rows.get(at).map_or("", String::as_str));
    }
    let body =
        format!("\\begin{{array}}{{{spec}}} {} \\end{{array}}", guarded(body.trim_end()));
    if delim.open().is_none() && delim.close().is_none() {
        body
    } else {
        fenced(delim.open(), delim.close(), &body)
    }
}

fn matrix(delim: DelimiterPair, body: &str) -> String {
    let name = match (delim.open(), delim.close()) {
        (Some('('), Some(')')) => "pmatrix",
        (Some('['), Some(']')) => "bmatrix",
        (Some('{'), Some('}')) => "Bmatrix",
        (Some('|'), Some('|')) => "vmatrix",
        (Some('‖'), Some('‖')) => "Vmatrix",
        (None, None) => "matrix",
        (open, close) => return fenced(open, close, &environment("matrix", body)),
    };
    environment(name, body)
}

fn fraction(frac: &FracElem, styles: StyleChain) -> String {
    let num = latex(&frac.num, styles);
    let denom = latex(&frac.denom, styles);
    match frac.style.get(styles) {
        FracStyle::Vertical => format!("\\frac{{{num}}}{{{denom}}}"),
        FracStyle::Skewed => format!("{{}}^{{{num}}}\\!/_{{{denom}}}"),
        FracStyle::Horizontal => {
            // Typst keeps the parentheses it takes off the other fractions.
            let side = |text: String, wrapped: bool| {
                if wrapped { format!("({text})") } else { format!("{{{text}}}") }
            };
            format!(
                "{}/{}",
                side(num, frac.num_deparenthesized.get(styles)),
                side(denom, frac.denom_deparenthesized.get(styles))
            )
        }
    }
}

/// What a line strikes out: an `h` with a bar is Planck's reduced constant,
/// drawn so by packages.
fn struck(body: &Content, command: &str, styles: StyleChain) -> String {
    match latex(body, styles).as_str() {
        "h" | "\\text{h}" | "\\mathrm{h}" => "\\hbar".into(),
        body => format!("\\{command}{{{body}}}"),
    }
}

/// An attachment: the prescripts, the base, its primes, then its scripts.
fn attached(attach: &AttachElem, styles: StyleChain) -> String {
    let read = |field: Option<Content>| {
        // An empty script raises or lowers nothing.
        field
            .map(|content| latex(&content, styles))
            .filter(|text| !text.is_empty())
    };
    let script = |mark: char, text: Option<String>| {
        text.map(|text| format!("{mark}{}", script_group(&text)))
            .unwrap_or_default()
    };
    let (primes, tr) = match attach.tr.get_cloned(styles) {
        Some(tr) => match tr.to_packed::<PrimesElem>() {
            Some(primes) => ("'".repeat(primes.count), None),
            None => (String::new(), read(Some(tr))),
        },
        None => (String::new(), None),
    };
    let (t, b) = (read(attach.t.get_cloned(styles)), read(attach.b.get_cloned(styles)));
    let br = read(attach.br.get_cloned(styles));
    let mut pre = [
        script('_', read(attach.bl.get_cloned(styles))),
        script('^', read(attach.tl.get_cloned(styles))),
    ]
    .concat();
    if !pre.is_empty() {
        pre.insert_str(0, "{}");
    }
    let cornered = |text: String, br: Option<String>, tr: Option<String>| {
        let corner = [primes.clone(), script('_', br), script('^', tr)].concat();
        let text = if corner.is_empty() { text } else { format!("{{{text}}}{corner}") };
        format!("{pre}{text}")
    };

    // An arrow stretched over its label.
    if let Some(stretch) = attach.base.to_packed::<StretchElem>()
        && let Some(arrow) = stretched_arrow(&latex(&stretch.body, styles))
    {
        let below = b.map(|b| format!("[{{{b}}}]")).unwrap_or_default();
        let arrow = format!("{arrow}{below}{{{}}}", t.unwrap_or_default());
        return cornered(arrow, br, tr);
    }

    // What Typst sets over and under a relation, an arrow above all.
    let is_relation = class_of(&attach.base) == MathClass::Relation
        && !holds::<ScriptsElem>(&attach.base)
        && !holds::<LimitsElem>(&attach.base);
    if is_relation && (t.is_some() || b.is_some()) && primes.is_empty() {
        let base = latex(&attach.base, styles);
        let mut text = base.clone();
        if let Some(b) = b {
            text = format!("\\underset{{{b}}}{{{text}}}");
        }
        if let Some(t) = t {
            text = format!("\\overset{{{t}}}{{{text}}}");
        }
        // What is stacked on more than one sign is no longer a relation.
        let is_one = is_command(&base) || base.chars().count() == 1;
        if !is_one {
            text = format!("\\mathrel{{{text}}}");
        }
        return cornered(text, br, tr);
    }

    let mut base = grouped(&attach.base, styles);
    if let Some(op) = unwrapped(&attach.base).to_packed::<OpElem>()
        && !op.limits.get(styles)
        && base.starts_with("\\mathop")
    {
        base.push_str("\\nolimits");
    }
    // Corner scripts stay beside what would take the others over and under.
    let has_corner = tr.is_some() || br.is_some() || !primes.is_empty();
    let is_beside = has_corner && t.is_none() && b.is_none();
    if is_beside {
        if let Some(limits) = unwrapped(&attach.base).to_packed::<LimitsElem>() {
            base = grouped(&limits.body, styles);
        }
        if takes_limits(&attach.base, styles) {
            if is_command(&base) {
                base.push_str("\\nolimits");
            } else if !base.starts_with('{') {
                base = format!("{{{base}}}");
            }
        }
    }
    // One script of each kind per base: the corner ones go around the rest.
    let is_double = (t.is_some() && (tr.is_some() || !primes.is_empty()) && br.is_some())
        || (b.is_some() && br.is_some())
        || (t.is_some() && tr.is_some())
        || (has_corner && !is_beside && holds::<LimitsElem>(&attach.base));
    // They do so too beside an operator that has some over or under.
    if !is_beside && has_corner && takes_limits(&attach.base, styles) {
        let inner = [base, script('_', b), script('^', t)].concat();
        let corner = [primes, script('_', br), script('^', tr)].concat();
        return format!("{pre}\\mathop{{{inner}}}\\nolimits{corner}");
    }
    // LaTeX reads primes and the superscript after them as one script.
    let inner = if primes.is_empty() {
        [base, script('_', b), script('^', t)].concat()
    } else {
        [base, primes, script('^', t), script('_', b)].concat()
    };
    let corner = [script('_', br), script('^', tr)].concat();
    if is_double {
        format!("{pre}{{{inner}}}{corner}")
    } else {
        format!("{pre}{inner}{corner}")
    }
}

/// A script: alone when it is one digit or letter, else in braces.
fn script_group(text: &str) -> String {
    if text.len() == 1 && text.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        text.to_owned()
    } else {
        format!("{{{text}}}")
    }
}

/// What scripts attach to, in braces unless LaTeX takes it whole.
fn grouped(base: &Content, styles: StyleChain) -> String {
    let text = latex(base, styles);
    let is_whole = text.chars().count() == 1
        || is_command(&text)
        || holds::<LrElem>(base)
        || holds::<OpElem>(base)
        || holds::<LimitsElem>(base)
        || holds::<ScriptsElem>(base)
        // Braces would part a large operator from its limits.
        || (is_operator(&text) && class_of(base) == MathClass::Large)
        || annotated(unwrapped(base), styles).is_some();
    if is_whole { text } else { format!("{{{text}}}") }
}

/// Whether LaTeX sets the scripts of `base` over and under it when displayed.
fn takes_limits(base: &Content, styles: StyleChain) -> bool {
    let base = unwrapped(base);
    if let Some(limits) = base.to_packed::<LimitsElem>() {
        return takes_limits(&limits.body, styles);
    }
    if let Some(op) = base.to_packed::<OpElem>() {
        return op.limits.get(styles);
    }
    let is_integral =
        |c: char| matches!(c, '\u{222B}'..='\u{2233}' | '\u{2A0B}'..='\u{2A1C}');
    class_of(base) == MathClass::Large
        && !base.is::<ScriptsElem>()
        && !base.plain_text().chars().any(is_integral)
}

/// Whether `text` is one operator LaTeX is told of, without scripts yet.
fn is_operator(text: &str) -> bool {
    let Some(body) = text.strip_prefix("\\mathop{") else { return false };
    let mut depth = 1;
    let mut chars = body.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            // The next one is a sign.
            '\\' => _ = chars.next(),
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return matches!(&body[at + 1..], "" | "\\limits" | "\\nolimits");
        }
    }
    false
}

/// Whether `text` is one command and no more.
fn is_command(text: &str) -> bool {
    text.strip_prefix('\\').is_some_and(|name| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic())
    })
}

fn holds<T: typst_library::foundations::NativeElement>(content: &Content) -> bool {
    unwrapped(content).is::<T>()
}

/// `content` without what holds one element and adds nothing.
fn unwrapped(content: &Content) -> &Content {
    if let Some(styled) = content.to_packed::<StyledElem>() {
        return unwrapped(&styled.child);
    }
    if let Some(sequence) = content.to_packed::<SequenceElem>() {
        let mut kept = sequence.children.iter().filter(|child| !child.is::<SpaceElem>());
        if let (Some(only), None) = (kept.next(), kept.next()) {
            return unwrapped(only);
        }
    }
    content
}

/// The arrow that grows with its label, for those both readers have. The
/// others are relations with something over them.
fn stretched_arrow(arrow: &str) -> Option<&'static str> {
    Some(match arrow {
        "\\to" | "\\longrightarrow" => "\\xrightarrow",
        "\\leftarrow" | "\\longleftarrow" => "\\xleftarrow",
        "\\mapsto" => "\\xmapsto",
        "=" => "\\xlongequal",
        _ => return None,
    })
}

fn operator(op: &OpElem, styles: StyleChain) -> String {
    /// The operators LaTeX has under the same name.
    const KNOWN: &[&str] = &[
        "arccos", "arcsin", "arctan", "arg", "cos", "cosh", "cot", "coth", "csc", "deg",
        "det", "dim", "exp", "gcd", "hom", "inf", "ker", "lg", "lim", "ln", "log", "max",
        "min", "Pr", "sec", "sin", "sinh", "sup", "tan", "tanh",
    ];
    let limits = op.limits.get(styles);
    if let Some(text) = unwrapped(&op.text).to_packed::<TextElem>() {
        // Typst puts a thin space in `lim inf` and `lim sup`.
        let name: String = text.text.chars().filter(|c| !c.is_whitespace()).collect();
        if KNOWN.contains(&name.as_str()) || matches!(&*name, "liminf" | "limsup") {
            return format!("\\{name}");
        }
        let star = if limits { "*" } else { "" };
        if name.chars().all(|c| c.is_ascii_alphanumeric())
            && name.len() == text.text.len()
        {
            return format!("\\operatorname{star}{{{name}}}");
        }
        return format!("\\operatorname{star}{{{}}}", words(&text.text, "text"));
    }
    // Alone, it has its limits where a displayed formula has them ([`attached`]
    // takes them from the others).
    format!("\\mathop{{{}}}", latex(&op.text, styles))
}

fn accented(accent: &AccentElem, styles: StyleChain) -> String {
    let base = latex(&accent.base, styles);
    let is_wide = {
        let text = unwrapped(&accent.base);
        !(text.is::<SymbolElem>() || base.chars().count() == 1)
    };
    let command = match (accent.accent.0, is_wide) {
        ('\u{300}', _) => "grave",
        ('\u{301}', _) => "acute",
        ('\u{302}', false) => "hat",
        ('\u{302}', true) => "widehat",
        ('\u{303}', false) => "tilde",
        ('\u{303}', true) => "widetilde",
        ('\u{304}', false) => "bar",
        ('\u{304}', true) | ('\u{305}', _) => "overline",
        ('\u{306}', _) => "breve",
        ('\u{307}', _) => "dot",
        ('\u{308}', _) => "ddot",
        ('\u{30a}', _) => "mathring",
        ('\u{30c}', _) => "check",
        ('\u{20d7}', false) => "vec",
        ('\u{20d7}', true) => "overrightarrow",
        ('\u{20d6}', _) => "overleftarrow",
        ('\u{20e1}', _) => "overleftrightarrow",
        ('\u{330}', _) => return format!("\\underset{{\\sim}}{{{base}}}"),
        ('\u{331}' | '\u{332}', _) => "underline",
        ('\u{20ee}', _) => "underleftarrow",
        ('\u{20ef}', _) => "underrightarrow",
        ('\u{323}', _) => return format!("\\underset{{\\cdot}}{{{base}}}"),
        (mark, _) => {
            // `\overset` draws what LaTeX has no accent for.
            let mark = match mark {
                '\u{20db}' => "\\cdots".into(),
                '\u{20dc}' => "\\cdots\\cdot".into(),
                '\u{20d1}' => "\\rightharpoonup".into(),
                '\u{20d0}' => "\\leftharpoonup".into(),
                '\u{30b}' => "''".into(),
                // A mark that draws nothing alone.
                '\u{300}'..='\u{36f}' | '\u{20d0}'..='\u{20ff}' => UNKNOWN.into(),
                mark => symbol(mark),
            };
            return format!("\\overset{{{mark}}}{{{base}}}");
        }
    };
    format!("\\{command}{{{base}}}")
}

/// A brace, bracket, parenthesis or shell over or under a body: the body,
/// the annotation, and whether it is over.
fn annotated<'a>(
    content: &'a Content,
    styles: StyleChain,
) -> Option<(&'a Content, Option<Content>, bool)> {
    macro_rules! annotated {
        ($($elem:ty => $over:literal),* $(,)?) => {
            $(if let Some(elem) = content.to_packed::<$elem>() {
                return Some((&elem.body, elem.annotation.get_cloned(styles), $over));
            })*
        };
    }
    annotated!(
        UnderbraceElem => false,
        UnderbracketElem => false,
        UnderparenElem => false,
        UndershellElem => false,
        OverbraceElem => true,
        OverbracketElem => true,
        OverparenElem => true,
        OvershellElem => true,
    );
    None
}

/// A delimited group, whose delimiters grow only when what they hold does.
fn delimited(body: &Content, styles: StyleChain) -> String {
    let children = body.to_packed::<SequenceElem>().map(|seq| seq.children.as_slice());
    if let Some([open, middle @ .., close]) = children
        && let Some(open) = lone_char(open)
        && let Some(close) = lone_char(close)
        && let Some(left) = delimiter(open, true)
        && let Some(right) = delimiter(close, false)
    {
        let middle = rows(&Content::sequence(middle.iter().cloned()), styles);
        // A bar grows with the delimiters of its own row only.
        let grows = middle.contains(MIDDLE) && !middle.contains(ROW);
        let middle = aligned(middle);
        let is_tall =
            ["\\frac", "\\binom", "\\begin", "\\sum", "\\prod", "\\int", "brace"]
                .iter()
                .any(|tall| middle.contains(tall));
        let (l, r) = if is_tall { ("\\left", "\\right") } else { ("", "") };
        let middle = if grows && is_tall {
            middle.replace(MIDDLE, "\\;\\middle\\vert\\;")
        } else {
            middle.replace(MIDDLE, "\\mid ")
        };
        // A command must not run into the letter after it.
        let gap = if is_tall || ends_in_command(left) { " " } else { "" };
        let end = if is_tall || ends_in_command(&middle) { " " } else { "" };
        return format!("{l}{left}{gap}{middle}{end}{r}{right}");
    }
    latex(body, styles)
}

fn lone_char(content: &Content) -> Option<char> {
    let symbol = content.to_packed::<SymbolElem>()?;
    let mut chars = symbol.text.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

/// A delimiter LaTeX can grow.
fn delimiter(c: char, opens: bool) -> Option<&'static str> {
    Some(match (c, opens) {
        ('(', _) => "(",
        (')', _) => ")",
        ('[', _) => "[",
        (']', _) => "]",
        ('{', _) => "\\{",
        ('}', _) => "\\}",
        // Never the character: it would part the cells of a Markdown table.
        ('|' | '∣', true) => "\\lvert",
        ('|' | '∣', false) => "\\rvert",
        ('‖' | '∥', true) => "\\lVert",
        ('‖' | '∥', false) => "\\rVert",
        ('⟨', _) => "\\langle",
        ('⟩', _) => "\\rangle",
        ('⌊', _) => "\\lfloor",
        ('⌋', _) => "\\rfloor",
        ('⌈', _) => "\\lceil",
        ('⌉', _) => "\\rceil",
        _ => return None,
    })
}

/// `text` as words, in the text mode `command` opens. A sign with a command
/// of its own leaves it: one reader takes no such command there, the other no
/// such character.
fn words(text: &str, command: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    let flush = |out: &mut String, run: &mut String| {
        if !run.is_empty() {
            out.push_str(&format!("\\{command}{{{run}}}"));
            run.clear();
        }
    };
    for c in text.chars() {
        match c {
            '{' | '}' | '$' => run.extend(['\\', c]),
            '‘' | '’' | '“' | '”' | '…' | '°' | '·' | '†' | '‡' | '§' => {
                run.push(c);
            }
            c if is_default_ignorable(c) => {}
            c if c.is_whitespace() => run.push(' '),
            c if c.is_ascii()
                && !matches!(c, '\\' | '~' | '^' | '|' | '&' | '#' | '%' | '_') =>
            {
                run.push(c);
            }
            // Greek reads as it is among words: `μm`.
            'α'..='ω' | 'Α'..='Ω' | 'µ' => run.push(c),
            '\u{2212}' => {
                flush(&mut out, &mut run);
                out.push_str("{-}");
            }
            c => {
                let sign = symbol(c);
                if sign.starts_with('\\') {
                    flush(&mut out, &mut run);
                    // In braces: without the space of an operator.
                    if sign.len() == 2 || c.is_alphanumeric() {
                        out.push_str(&sign);
                    } else {
                        out.push_str(&format!("{{{sign}}}"));
                    }
                } else {
                    run.push_str(&sign);
                }
            }
        }
    }
    flush(&mut out, &mut run);
    out
}

/// Zero-width space, word joiner, variation selectors: for the layout.
fn is_default_ignorable(c: char) -> bool {
    matches!(c, '\u{200b}' | '\u{2060}' | '\u{fe00}'..='\u{fe0f}')
}

/// The letters or symbols of `text`, in the font the styles select. Those of
/// a text are upright unless told otherwise, those of a symbol italic.
fn letters(text: &str, styles: StyleChain, is_text: bool) -> String {
    let mut plain = String::new();
    for c in text.chars().filter(|&c| !is_default_ignorable(c)) {
        let token = symbol(c);
        if ends_in_command(&plain) && token.starts_with(|c: char| c.is_ascii_alphabetic())
        {
            plain.push(' ');
        }
        plain.push_str(&token);
    }
    // A font is for letters and digits; a sign has one shape.
    if !text.chars().any(char::is_alphanumeric) {
        return plain;
    }
    let bold = styles.get(EquationElem::bold);
    let italic = styles.get(EquationElem::italic).or(is_text.then_some(false));
    let variant = styles.get(EquationElem::variant);
    // A character without that shape stays as it is.
    let shaped = |variant| {
        text.chars()
            .flat_map(|c| to_style(c, MathStyle::select(c, variant, false, italic)))
            .collect::<String>()
    };
    let font = match variant {
        Some(MathVariant::DoubleStruck) => Some("mathbb"),
        Some(MathVariant::Chancery) => Some("mathcal"),
        Some(MathVariant::Roundhand) => Some("mathscr"),
        Some(MathVariant::Fraktur) => Some("mathfrak"),
        Some(MathVariant::SansSerif) => Some("mathsf"),
        Some(MathVariant::Monospace) => Some("mathtt"),
        _ => None,
    };
    if let Some(font) = font
        && shaped(variant) != shaped(None)
    {
        let text = format!("\\{font}{{{plain}}}");
        // `\boldsymbol` would keep only one of the two in KaTeX.
        return if bold { format!("\\pmb{{{text}}}") } else { text };
    }
    let is_latin = text.chars().all(|c| c.is_ascii_alphanumeric());
    let is_number = text.chars().all(|c| c.is_ascii_digit());
    let is_capital_greek = text.chars().all(|c| matches!(c, 'Α'..='Ω'));
    match italic {
        Some(false) if is_latin && !is_number => {
            format!("\\{}{{{plain}}}", if bold { "mathbf" } else { "mathrm" })
        }
        Some(true)
            if !bold && (is_capital_greek || is_text && is_latin && !is_number) =>
        {
            format!("\\mathit{{{plain}}}")
        }
        _ if bold => format!("\\boldsymbol{{{plain}}}"),
        _ => plain,
    }
}

/// One character of a formula. What has no word here is itself: readers take
/// the Unicode of mathematics.
fn symbol(c: char) -> String {
    let word = match c {
        '{' => "\\{",
        '}' => "\\}",
        '$' => "\\$",
        '&' => "\\&",
        '#' => "\\#",
        '%' => "\\%",
        '_' => "\\_",
        '\\' => "\\setminus",
        '^' => "\\hat{}",
        '~' | '∼' => "\\sim",
        '|' => "\\vert",
        '∣' => "\\mid",
        '‖' => "\\Vert",
        '∥' => "\\parallel",
        '\u{2212}' => "-",
        '∗' => "\\ast",
        '′' => "'",
        '″' => "''",
        '‴' => "'''",
        // Greek. Capitals shaped as Latin ones have no name of their own.
        'α' => "\\alpha",
        'β' => "\\beta",
        'γ' => "\\gamma",
        'δ' => "\\delta",
        'ε' => "\\varepsilon",
        'ϵ' => "\\epsilon",
        'ζ' => "\\zeta",
        'η' => "\\eta",
        'θ' => "\\theta",
        'ϑ' => "\\vartheta",
        'ι' => "\\iota",
        'κ' => "\\kappa",
        'λ' => "\\lambda",
        'μ' | 'µ' => "\\mu",
        'ν' => "\\nu",
        'ξ' => "\\xi",
        'π' => "\\pi",
        'ϖ' => "\\varpi",
        'ρ' => "\\rho",
        'ϱ' => "\\varrho",
        'σ' => "\\sigma",
        'ς' => "\\varsigma",
        'τ' => "\\tau",
        'υ' => "\\upsilon",
        'φ' => "\\varphi",
        'ϕ' => "\\phi",
        'χ' => "\\chi",
        'ψ' => "\\psi",
        'ω' => "\\omega",
        'Γ' => "\\Gamma",
        'Δ' | '∆' => "\\Delta",
        'Θ' => "\\Theta",
        'Λ' => "\\Lambda",
        'Ξ' => "\\Xi",
        'Π' => "\\Pi",
        'Σ' => "\\Sigma",
        'Υ' => "\\Upsilon",
        'Φ' => "\\Phi",
        'Ψ' => "\\Psi",
        'Ω' => "\\Omega",
        // Letters.
        'ℝ' => "\\mathbb{R}",
        'ℕ' => "\\mathbb{N}",
        'ℤ' => "\\mathbb{Z}",
        'ℚ' => "\\mathbb{Q}",
        'ℂ' => "\\mathbb{C}",
        'ℙ' => "\\mathbb{P}",
        'ℍ' => "\\mathbb{H}",
        '𝐀'..='𝚣' | '𝟎'..='𝟿' => return drawn(c),
        'ℎ' => "h",
        'ℏ' | 'ħ' => "\\hbar",
        'ℓ' => "\\ell",
        'ℜ' => "\\Re",
        'ℑ' => "\\Im",
        'ℵ' | 'א' => "\\aleph",
        'ℶ' | 'ב' => "\\beth",
        'ℷ' | 'ג' => "\\gimel",
        'ℸ' | 'ד' => "\\daleth",
        '℘' => "\\wp",
        'ϝ' => "\\digamma",
        'ı' | '𝚤' => "\\imath",
        'ȷ' | '𝚥' => "\\jmath",
        '∂' => "\\partial",
        '∇' => "\\nabla",
        '∞' => "\\infty",
        '∅' => "\\varnothing",
        // Large operators.
        '⨆' => "\\bigsqcup",
        '⨄' => "\\biguplus",
        '⨀' => "\\bigodot",
        '∑' => "\\sum",
        '∏' => "\\prod",
        '∐' => "\\coprod",
        '∫' => "\\int",
        '∬' => "\\iint",
        '∭' => "\\iiint",
        '∮' => "\\oint",
        '⋃' => "\\bigcup",
        '⋂' => "\\bigcap",
        '⨁' => "\\bigoplus",
        '⨂' => "\\bigotimes",
        '⋁' => "\\bigvee",
        '⋀' => "\\bigwedge",
        // Binary operators.
        '⊔' => "\\sqcup",
        '⊓' => "\\sqcap",
        '⊎' => "\\uplus",
        '⊞' => "\\boxplus",
        '⊟' => "\\boxminus",
        '⊠' => "\\boxtimes",
        '⊡' => "\\boxdot",
        '⋉' => "\\ltimes",
        '⋊' => "\\rtimes",
        '◁' => "\\triangleleft",
        '▷' => "\\triangleright",
        '⋄' => "\\diamond",
        '∔' => "\\dotplus",
        '⋏' => "\\curlywedge",
        '⋎' => "\\curlyvee",
        '⊻' => "\\veebar",
        '⊘' => "\\oslash",
        '⊛' => "\\circledast",
        '⊚' => "\\circledcirc",
        '⨿' => "\\amalg",
        '≀' => "\\wr",
        '⊺' => "\\intercal",
        '±' => "\\pm",
        '∓' => "\\mp",
        '×' => "\\times",
        '÷' => "\\div",
        '⋅' | '·' => "\\cdot",
        '∘' => "\\circ",
        '•' | '∙' => "\\bullet",
        '⊕' => "\\oplus",
        '⊖' => "\\ominus",
        '⊗' => "\\otimes",
        '⊙' => "\\odot",
        '∧' => "\\wedge",
        '∨' => "\\vee",
        '¬' => "\\neg",
        '∩' => "\\cap",
        '∪' => "\\cup",
        '∖' => "\\setminus",
        '⋆' => "\\star",
        '†' => "\\dagger",
        '‡' => "\\ddagger",
        // Relations.
        '⊧' => "\\models",
        '⊤' => "\\top",
        '⊥' => "\\bot",
        '⩽' => "\\leqslant",
        '⩾' => "\\geqslant",
        '⊑' => "\\sqsubseteq",
        '⊒' => "\\sqsupseteq",
        '⊏' => "\\sqsubset",
        '⊐' => "\\sqsupset",
        '⊩' => "\\Vdash",
        '⊮' => "\\nVdash",
        '⊬' => "\\nvdash",
        '⊭' => "\\nvDash",
        '⊣' => "\\dashv",
        '⊪' => "\\Vvdash",
        '⊋' => "\\supsetneq",
        '⊈' => "\\nsubseteq",
        '⊉' => "\\nsupseteq",
        '⋈' | '⨝' => "\\bowtie",
        '≁' => "\\nsim",
        '≮' => "\\nless",
        '≯' => "\\ngtr",
        '≰' => "\\nleq",
        '≱' => "\\ngeq",
        '∤' => "\\nmid",
        '∦' => "\\nparallel",
        '≲' => "\\lesssim",
        '≳' => "\\gtrsim",
        '⋘' => "\\lll",
        '⋙' => "\\ggg",
        '≜' => "\\triangleq",
        '≐' => "\\doteq",
        '≗' => "\\circeq",
        '≍' => "\\asymp",
        '≼' => "\\preccurlyeq",
        '≽' => "\\succcurlyeq",
        '≾' => "\\precsim",
        '≿' => "\\succsim",
        '≊' => "\\approxeq",
        '≦' => "\\leqq",
        '≧' => "\\geqq",
        '⊴' => "\\trianglelefteq",
        '⊵' => "\\trianglerighteq",
        '⊲' => "\\vartriangleleft",
        '⊳' => "\\vartriangleright",
        '⋐' => "\\Subset",
        '⋑' => "\\Supset",
        '⋔' => "\\pitchfork",
        '⌢' => "\\frown",
        '⌣' => "\\smile",
        '⊄' => "\\not\\subset",
        '⊅' => "\\not\\supset",
        '∌' => "\\not\\ni",
        '≢' => "\\not\\equiv",
        '≉' => "\\not\\approx",
        '≟' => "\\overset{?}{=}",
        '≛' => "\\overset{\\ast}{=}",
        '≤' => "\\le",
        '≥' => "\\ge",
        '≠' => "\\ne",
        '≈' => "\\approx",
        '≃' => "\\simeq",
        '≅' => "\\cong",
        '≡' => "\\equiv",
        '≪' => "\\ll",
        '≫' => "\\gg",
        '∝' => "\\propto",
        '≔' => ":=",
        '≕' => "=:",
        '⩴' => "::=",
        '≺' => "\\prec",
        '≻' => "\\succ",
        '⪯' => "\\preceq",
        '⪰' => "\\succeq",
        '∈' => "\\in",
        '∉' => "\\notin",
        '∋' => "\\ni",
        '⊂' => "\\subset",
        '⊃' => "\\supset",
        '⊆' => "\\subseteq",
        '⊇' => "\\supseteq",
        '⊊' => "\\subsetneq",
        '⟂' => "\\perp",
        '⊢' => "\\vdash",
        '⊨' => "\\vDash",
        '∀' => "\\forall",
        '∃' => "\\exists",
        '∄' => "\\nexists",
        '∴' => "\\therefore",
        '∵' => "\\because",
        // Arrows.
        '⟷' => "\\longleftrightarrow",
        '⟸' => "\\Longleftarrow",
        '⇏' => "\\nRightarrow",
        '⇍' => "\\nLeftarrow",
        '↛' => "\\nrightarrow",
        '↚' => "\\nleftarrow",
        '⇎' => "\\nLeftrightarrow",
        '↮' => "\\nleftrightarrow",
        '⇆' => "\\leftrightarrows",
        '⇄' => "\\rightleftarrows",
        '⇋' => "\\leftrightharpoons",
        '↣' => "\\rightarrowtail",
        '⇑' => "\\Uparrow",
        '⇓' => "\\Downarrow",
        '↕' => "\\updownarrow",
        '⇕' => "\\Updownarrow",
        '↗' => "\\nearrow",
        '↘' => "\\searrow",
        '↙' => "\\swarrow",
        '↖' => "\\nwarrow",
        '↼' => "\\leftharpoonup",
        '⇁' => "\\rightharpoondown",
        '↽' => "\\leftharpoondown",
        '↞' => "\\twoheadleftarrow",
        '↬' => "\\looparrowright",
        '↫' => "\\looparrowleft",
        '⇛' => "\\Rrightarrow",
        '⇚' => "\\Lleftarrow",
        '⇉' => "\\rightrightarrows",
        '⊸' => "\\multimap",
        '↺' => "\\circlearrowleft",
        '↻' => "\\circlearrowright",
        '↶' => "\\curvearrowleft",
        '↷' => "\\curvearrowright",
        '→' => "\\to",
        '←' => "\\leftarrow",
        '↔' => "\\leftrightarrow",
        '⇒' => "\\Rightarrow",
        '⇐' => "\\Leftarrow",
        '⇔' => "\\Leftrightarrow",
        '⟶' => "\\longrightarrow",
        '⟵' => "\\longleftarrow",
        '⟹' => "\\implies",
        '⟺' => "\\iff",
        '↦' => "\\mapsto",
        '⟼' => "\\longmapsto",
        '↪' => "\\hookrightarrow",
        '↩' => "\\hookleftarrow",
        '↑' => "\\uparrow",
        '↓' => "\\downarrow",
        '⇀' => "\\rightharpoonup",
        '⇌' => "\\rightleftharpoons",
        '↠' => "\\twoheadrightarrow",
        '⇝' => "\\rightsquigarrow",
        // Delimiters on their own.
        '⟨' => "\\langle",
        '⟩' => "\\rangle",
        '⌊' => "\\lfloor",
        '⌋' => "\\rfloor",
        '⌈' => "\\lceil",
        '⌉' => "\\rceil",
        // Dots.
        '…' => "\\ldots",
        '⋯' => "\\cdots",
        '⋮' => "\\vdots",
        '⋱' => "\\ddots",
        '∎' => "\\blacksquare",
        '□' => "\\square",
        '△' => "\\triangle",
        '∠' => "\\angle",
        '∁' => "\\complement",
        '∢' => "\\sphericalangle",
        '∡' => "\\measuredangle",
        '⌜' => "\\ulcorner",
        '⌝' => "\\urcorner",
        '⌞' => "\\llcorner",
        '⌟' => "\\lrcorner",
        '♯' => "\\sharp",
        '♭' => "\\flat",
        '♮' => "\\natural",
        '♠' => "\\spadesuit",
        '♣' => "\\clubsuit",
        '♡' => "\\heartsuit",
        '♢' => "\\diamondsuit",
        '■' => "\\blacksquare",
        '◻' => "\\square",
        '▲' => "\\blacktriangle",
        '▽' => "\\triangledown",
        '◊' => "\\lozenge",
        '★' => "\\bigstar",
        '√' => "\\surd",
        '✓' => "\\checkmark",
        // The space around it is still the one of its class.
        c if !c.is_ascii() => {
            return match default_math_class(c) {
                Some(MathClass::Relation) => format!("\\mathrel{{{c}}}"),
                Some(MathClass::Binary) => format!("\\mathbin{{{c}}}"),
                Some(MathClass::Large) => format!("\\mathop{{{c}}}"),
                _ => c.into(),
            };
        }
        c => return c.into(),
    };
    word.into()
}

/// A letter or a digit written as the character of its shape (`𝔸`, `𝑥`, `𝟙`).
fn drawn(c: char) -> String {
    let at = |start: char, count: u32| {
        let offset = c as u32 - start as u32;
        (offset / count, offset % count)
    };
    if c >= '𝟎' {
        let (font, digit) = at('𝟎', 10);
        let font = ["mathbf", "mathbb", "mathsf", "mathsf", "mathtt"][font as usize];
        return format!("\\{font}{{{digit}}}");
    }
    let (font, letter) = at('𝐀', 52);
    let first = if letter < 26 { b'A' } else { b'a' };
    let letter = char::from(first + (letter % 26) as u8);
    match font {
        1 => letter.into(),
        0 => format!("\\mathbf{{{letter}}}"),
        2 => format!("\\boldsymbol{{{letter}}}"),
        3 => format!("\\mathscr{{{letter}}}"),
        4 => format!("\\pmb{{\\mathscr{{{letter}}}}}"),
        5 => format!("\\mathfrak{{{letter}}}"),
        6 => format!("\\mathbb{{{letter}}}"),
        7 => format!("\\pmb{{\\mathfrak{{{letter}}}}}"),
        8 | 10 => format!("\\mathsf{{{letter}}}"),
        9 | 11 => format!("\\pmb{{\\mathsf{{{letter}}}}}"),
        _ => format!("\\mathtt{{{letter}}}"),
    }
}

#[cfg(test)]
mod tests {
    use typst_library::foundations::{Dict, NativeElement};
    use typst_library::introspection::Introspector;
    use typst_library::math::EquationElem;

    use super::math_latex;
    use crate::world::CndWorld;

    /// The LaTeX of every equation in `source`, in document order.
    fn forms(source: &str) -> Vec<String> {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("main.typ");
        std::fs::write(&path, source).expect("write the source");
        let world =
            CndWorld::new_with_options(&path, Dict::default(), false).expect("a world");
        let document = crate::compile(&world)
            .output
            .unwrap_or_else(|errors| panic!("{source:?} does not compile: {errors:?}"));
        document
            .introspector()
            .query(&EquationElem::ELEM.select())
            .iter()
            .filter_map(|equation| {
                math_latex(&equation.to_packed::<EquationElem>().expect("equation").body)
            })
            .collect()
    }

    /// Each formula, written between `$`, has the given LaTeX.
    #[track_caller]
    fn assert_latex(cases: &[(&str, &str)]) {
        let source: String =
            cases.iter().map(|(src, _)| format!("${src}$\n\n")).collect();
        let actual = forms(&source);
        let sources = || cases.iter().map(|(src, _)| *src);
        let actual: Vec<_> = sources().zip(actual.iter().map(String::as_str)).collect();
        assert_eq!(actual, cases);
    }

    #[test]
    fn symbols_letters_and_words() {
        assert_latex(&[
            ("alpha x <= y", r"\alpha x \le y"),
            ("x in RR", r"x \in \mathbb{R}"),
            ("3.14 - oo", r"3.14 - \infty"),
            ("x \"if\" y", r"x\ \text{if}\ y"),
            ("\"50% of a_b\"", r"\text{50}\%\text{ of a}\_\text{b}"),
            ("a quad b", r"a\quad b"),
            ("bb(E) cal(L) frak(g)", r"\mathbb{E} \mathcal{L} \mathfrak{g}"),
            ("bold(x) upright(d)", r"\boldsymbol{x} \mathrm{d}"),
        ]);
    }

    #[test]
    fn scripts_and_primes() {
        assert_latex(&[
            ("x_1^2", "x_1^2"),
            ("x^(2n)", "x^{2n}"),
            ("sum_(i=1)^n i", r"\sum_{i=1}^n i"),
            ("f''(x)", "f''(x)"),
            ("f'^2", "f'^2"),
            ("f'_n^2", "f'^2_n"),
            ("(a+b)^2", "(a+b)^2"),
            ("lim_(x->0) f", r"\lim_{x\to0} f"),
            ("attach(X, tl: a, br: b)", "{}^aX_b"),
            ("attach(X, b: a, br: b)", "{X_a}_b"),
        ]);
    }

    #[test]
    fn fractions_roots_and_delimiters() {
        assert_latex(&[
            ("v = d / t", r"v = \frac{d}{t}"),
            ("sqrt(x) root(3, x)", r"\sqrt{x} \sqrt[{3}]{x}"),
            ("binom(n, k)", r"\binom{n}{k}"),
            ("(1/2)", r"\left( \frac{1}{2} \right)"),
            ("abs(x) norm(alpha)", r"\lvert x\rvert \lVert \alpha \rVert"),
            ("floor(x)", r"\lfloor x\rfloor"),
            ("{a}", r"\{a\}"),
        ]);
    }

    #[test]
    fn operators_and_differentials() {
        assert_latex(&[
            ("sin x", r"\sin x"),
            ("op(\"rank\") A", r"\operatorname{rank} A"),
            ("op(\"argmax\", limits: #true)_x", r"\operatorname*{argmax}_x"),
            ("integral_0^1 x dif x", r"\int_0^1 x\,\mathrm{d}x"),
            ("op(I)(x)", r"\mathop{I}(x)"),
            ("op(I)_1", r"\mathop{I}\nolimits_1"),
            ("limits(A)_1", r"\mathop{A}\limits_1"),
            ("limits(A, inline: #false)_1", r"\mathop{A}_1"),
            ("attach(limits(\"NH\"), br: 4)", r"{\text{NH}}_4"),
            ("attach(sum, br: 4)", r"\sum\nolimits_4"),
            ("sum'_(i) a", r"\mathop{\sum_i}\nolimits' a"),
            ("attach(sum, t: n, br: 4)", r"\mathop{\sum^n}\nolimits_4"),
            (
                "attach(limits(\"Fe\"), t: \"II\", br: 2)",
                r"{\mathop{\text{Fe}}\limits^{\text{II}}}_2",
            ),
            ("sum' a", r"\sum\nolimits' a"),
            ("integral' a", r"\int' a"),
            ("lim' a", r"\lim\nolimits' a"),
            ("log' a", r"\log' a"),
            ("op(I, limits: #true)_1", r"\mathop{I}_1"),
            ("tack.t tack.b", r"\bot \top"),
        ]);
    }

    #[test]
    fn matrices_cases_and_aligned_rows() {
        assert_latex(&[
            ("mat(1, 2; 3, 4)", r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}"),
            ("vec(1, 2, delim: \"[\")", r"\begin{bmatrix} 1 \\ 2 \end{bmatrix}"),
            (
                "cases(x &\"if\" x > 0, 0 &\"else\")",
                r"\begin{cases} x & \text{if}\ x > 0 \\ 0 & \text{else} \end{cases}",
            ),
            ("a &= b", "a = b"),
            ("a &= b \\ &= c", r"\begin{aligned} a &= b \\ &= c \end{aligned}"),
        ]);
    }

    #[test]
    fn accents_lines_and_braces() {
        assert_latex(&[
            ("hat(x) arrow(A B)", r"\hat{x} \overrightarrow{A B}"),
            (r"accent(x, \u{323})", r"\underset{\cdot}{x}"),
            ("overline(z)", r"\overline{z}"),
            ("underbrace(a + b, n)", r"\underbrace{a + b}_{n}"),
            ("cancel(x)", r"\cancel{x}"),
            ("x stretch(->)^\"f\" y", r"x \xrightarrow{\text{f}} y"),
        ]);
    }

    #[test]
    fn a_dollar_or_a_bar_does_not_end_the_formula_or_its_cell() {
        assert_latex(&[("\\$ 5", r"\$ 5"), ("a | b", r"a \mid b"), ("a|b", r"a\vert b")]);
    }

    #[test]
    fn a_bar_that_opens_a_row_stays_in_it() {
        assert_latex(&[
            ("a \\ \\| b", r"\begin{gathered} a \\ \vert\ b \end{gathered}"),
            ("mat(a; | b)", r"\begin{pmatrix} a \\ \vert\ b \end{pmatrix}"),
            (
                "(a mid(|) 1/2 \\ b)",
                r"\left( \begin{gathered} a \mid  \frac{1}{2} \\ b \end{gathered} \right)",
            ),
        ]);
    }

    #[test]
    fn every_corner_of_an_attachment_is_said_once() {
        assert_latex(&[
            ("attach(->, t: \"f\", bl: 2)", r"{}_2\overset{\text{f}}{\to}"),
            ("attach(=, t: \"def\", tl: a)", r"{}^a\overset{\text{def}}{=}"),
            ("attach(stretch(->), t: \"f\", br: 2)", r"{\xrightarrow{\text{f}}}_2"),
            ("attach(op(I)_1, b: 2)", r"{\mathop{I}\nolimits_1}_2"),
        ]);
    }

    #[test]
    fn a_mark_latex_lacks_leaves_the_source_alone() {
        assert!(forms(r"$accent(x, \u{32d}) + 1$").is_empty());
    }

    #[test]
    fn a_space_beside_words_shows_where_typst_shows_it() {
        assert_latex(&[
            ("x in \"dom\"(f)", r"x \in \text{dom}(f)"),
            ("x, \"MP\"", r"x, \text{MP}"),
            ("mod \"lcm\"", r"\operatorname{mod} \text{lcm}"),
            ("x \"if\" y", r"x\ \text{if}\ y"),
            ("a space b", "a~b"),
            ("x \"  \" y", "x~y"),
            ("\"s.t. \"x", r"\text{s.t. }x"),
            ("a space", "a~"),
        ]);
    }

    #[test]
    fn words_keep_no_sign_a_reader_refuses() {
        assert_latex(&[
            ("\"a → b\"", r"\text{a }{\to}\text{ b}"),
            ("\"a|b\"", r"\text{a}{\vert}\text{b}"),
            ("\"≠ ∫\"", r"{\ne}\text{ }{\int}"),
            ("\"−5\"", r"{-}\text{5}"),
            ("\"μm, 5 °C\"", r"\text{μm, 5 °C}"),
        ]);
    }

    #[test]
    fn what_a_relation_carries_goes_over_and_under_it() {
        assert_latex(&[
            ("a =^\"def\" b", r"a \overset{\text{def}}{=} b"),
            ("a ->_n b", r"a \underset{n}{\to} b"),
            ("a :=^n b", r"a \mathrel{\overset{n}{:=}} b"),
            ("a scripts(=)^n b", r"a \mathop{=}\nolimits^n b"),
            ("a stretch(=>)^n b", r"a \overset{n}{\Rightarrow} b"),
        ]);
    }

    #[test]
    fn letters_in_the_style_typst_draws() {
        assert_latex(&[
            ("bold(\"A\")", r"\mathbf{A}"),
            ("bold(\"A\") bold(\"B\")", r"\mathbf{A}\ \mathbf{B}"),
            ("bold(\"a b\")", r"\textbf{a b}"),
            ("italic(\"rank\")", r"\mathit{rank}"),
            ("bold(cal(A))", r"\pmb{\mathcal{A}}"),
            ("cal(x_1)", r"{\mathcal{x}}_1"),
            ("𝟙 𝐵 𝒜", r"\mathbb{1}\ B \mathscr{A}"),
        ]);
    }

    #[test]
    fn a_size_of_its_own() {
        assert_latex(&[("display(1/2)", r"{\displaystyle \frac{1}{2}}")]);
    }

    #[test]
    fn matrices_with_lines_and_cases_with_other_delimiters() {
        assert_latex(&[
            (
                "mat(1, 2; 3, 4; augment: #1)",
                r"\left( \begin{array}{c|c} 1 & 2 \\ 3 & 4 \end{array} \right)",
            ),
            (
                "mat(1, 2; 3, 4; augment: #(hline: -1), delim: \"[\")",
                r"\left[ \begin{array}{cc} 1 & 2 \\ \hline 3 & 4 \end{array} \right]",
            ),
            (
                "mat(1; 2; align: #right)",
                r"\left( \begin{array}{r} 1 \\ 2 \end{array} \right)",
            ),
            (
                "cases(a, b, delim: \"[\")",
                r"\left[ \begin{array}{l} a \\ b \end{array} \right.",
            ),
            (
                "cases(a, b, reverse: #true)",
                r"\left. \begin{array}{l} a \\ b \end{array} \right\}",
            ),
        ]);
    }

    #[test]
    fn rows_without_a_point_to_align_are_centered() {
        assert_latex(&[
            ("a \\ b", r"\begin{gathered} a \\ b \end{gathered}"),
            ("[a] \\ [b]", r"\begin{gathered} {}[a] \\ {}[b] \end{gathered}"),
        ]);
    }

    #[test]
    fn a_bar_between_delimiters_is_as_tall() {
        assert_latex(&[
            ("lr({x mid(|) 1/2})", r"\left\{ x \;\middle\vert\; \frac{1}{2} \right\}"),
            ("{x mid(|) y}", r"\{x \mid  y\}"),
        ]);
    }

    #[test]
    fn symbols_both_readers_have() {
        assert_latex(&[
            ("a := b", "a := b"),
            ("30 degree", "30 °"),
            ("a models b divides c", r"a \models b \mid c"),
            ("x_i prime", "x_i {}'"),
            ("A ⨾ B", r"A \mathbin{⨾} B"),
            ("a ⩐ b", r"a \mathbin{⩐} b"),
        ]);
    }

    #[test]
    fn what_code_makes_is_read_as_made() {
        assert_eq!(
            forms("#let speed(a) = $#a / t$\n$v = speed(d)$"),
            [r"v = \frac{d}{t}"]
        );
    }
}
