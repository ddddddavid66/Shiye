// STIX Two Math has no Han glyphs. Use Pango's system font fallback for
// expressions that can be represented faithfully with inline markup.
use gtk::glib::markup_escape_text as escape;
use latex_rust::{Delimiter, MathNode as N, TextItem};

fn delim(d: &Delimiter) -> Option<String> {
    match d {
        Delimiter::Empty => Some(String::new()),
        Delimiter::Char(c) => Some(escape(&c.to_string()).into()),
        Delimiter::Named(n) if n.len() == 1 => Some(escape(n).into()),
        Delimiter::Named(n) => symbol(n),
    }
}
fn symbol(n: &str) -> Option<String> {
    let entry = latex_rust::lookup(&format!("\\{n}"))?;
    Some(escape(entry.glyph).into())
}
fn render(n: &N, depth: usize) -> Option<String> {
    if depth > 48 {
        return None;
    }
    let child = |n: &N| render(n, depth + 1);
    Some(match n {
        N::Atom(',', _) => ", ".into(),
        N::Atom(c, _) => escape(&c.to_string()).into(),
        N::Operator(s, _) => format!("<span font_family=\"serif\">{}</span>", escape(s)),
        N::Symbol(s) => symbol(s)?,
        N::Accent(body, latex_rust::AccentKind::Boxed) => child(body)?,
        N::Row(kids) => kids.iter().map(child).collect::<Option<String>>()?,
        N::Text(run, _) => {
            let mut s = String::new();
            for item in run.items() {
                match item {
                    TextItem::Str(t) => s.push_str(&escape(t)),
                    TextItem::Space | TextItem::ControlSpace | TextItem::NoBreakSpace => {
                        s.push(' ')
                    }
                    TextItem::Math(m) => s.push_str(&child(m)?),
                    _ => return None,
                }
            }
            s
        }
        N::Space(_) => " ".into(),
        N::Delimited(a, m, b) => format!("{}{}{}", delim(a)?, child(m)?, delim(b)?),
        N::SizedDelim(d, ..) => delim(d)?,
        N::Subscript(a, b) => format!("{}<sub>{}</sub>", child(a)?, child(b)?),
        N::Superscript(a, b) => format!("{}<sup>{}</sup>", child(a)?, child(b)?),
        _ => return None,
    })
}
pub fn markup(src: &str) -> Option<String> {
    let s = src.trim();
    if s.len() > 2048 || s.matches('{').count() > 96 || !has_han(s) {
        return None;
    }
    let parsed = latex_rust::parse(s).ok()?;
    render(&parsed, 0)
}

pub fn repair(s: &str) -> Option<String> {
    let prefix = s.strip_suffix('}')?;
    if prefix.ends_with('\\')
        || prefix.matches(r"\{").count() != 1
        || prefix.contains(r"\}")
        || latex_rust::parse(s).is_ok()
    {
        return None;
    }
    let fixed = format!("{prefix}\\}}");
    markup(&fixed)?;
    Some(fixed)
}

#[test]
fn knapsack() {
    for src in [
        r"\max\{不拿的价值,拿了之后的价值}",
        r"\max\{不拿的价值,拿了之后的价值\}",
        r"\max\left\{\text{不拿的价值},\text{拿了之后的价值}\right\}",
    ] {
        let fixed = repair(src);
        let m = markup(fixed.as_deref().unwrap_or(src)).unwrap();
        assert!(
            m.contains("max") && m.contains("{不拿的价值, 拿了之后的价值}"),
            "{m}"
        );
    }
    assert!(markup(r"中文\times x_2").unwrap().contains("×"));
    assert!(markup(r"\unknown{中文}").is_none());
}

// Keep each condition in its own column, using the system font for Han text.
// Compose bilingual equations from Pango text, stacked fractions and
// contiguous TeX runs. The math font never has to draw Chinese characters.
#[derive(Debug)]
pub enum Part {
    Text(String),
    Tex(String),
    Row(Vec<Part>),
    Fraction(Box<Part>, Box<Part>),
}
fn part(n: &N, depth: usize) -> Option<Part> {
    if depth > 32 {
        return None;
    }
    if let Some(s) = render(n, depth) {
        return Some(Part::Text(s));
    }
    let src = n.to_latex();
    if !has_han(&src) {
        return Some(Part::Tex(src));
    }
    match n {
        N::Accent(body, latex_rust::AccentKind::Boxed) => part(body, depth + 1),
        N::Fraction(_, a, b) => Some(Part::Fraction(
            Box::new(part(a, depth + 1)?),
            Box::new(part(b, depth + 1)?),
        )),
        N::Row(nodes) => {
            let mut pieces = Vec::new();
            let mut run = String::new();
            for node in nodes {
                let tex = node.to_latex();
                if !has_han(&tex) {
                    run.push_str(&tex);
                    run.push(' ');
                    continue;
                }
                if !run.is_empty() {
                    pieces.push(Part::Tex(std::mem::take(&mut run)));
                }
                pieces.push(part(node, depth + 1)?);
            }
            if !run.is_empty() {
                pieces.push(Part::Tex(run));
            }
            Some(Part::Row(pieces))
        }
        _ => None,
    }
}
pub fn mixed(src: &str) -> Option<Part> {
    if src.len() > 2048 || src.matches('{').count() > 96 || !has_han(src) {
        return None;
    }
    part(&latex_rust::parse(src.trim()).ok()?, 0)
}
pub struct Cases {
    pub prefix: String,
    pub rows: Vec<Vec<Part>>,
}
pub fn cases(src: &str) -> Option<Cases> {
    if !src.contains(r"\begin{cases}")
        || !has_han(src)
        || src.len() > 2048
        || src.matches('{').count() > 96
    {
        return None;
    }
    let ast = latex_rust::parse(src.trim()).ok()?;
    let nodes = match &ast {
        N::Row(nodes) => nodes.as_slice(),
        n => std::slice::from_ref(n),
    };
    let (N::Matrix(latex_rust::MatrixStyle::Cases, _, rows), before) = nodes.split_last()? else {
        return None;
    };
    let prefix = before
        .iter()
        .map(|n| render(n, 0))
        .collect::<Option<String>>()?;
    let rows = rows
        .iter()
        .map(|row| {
            let latex_rust::EnvRow::Cells { cells, .. } = row else {
                return None;
            };
            cells.iter().map(|n| part(n, 0)).collect::<Option<Vec<_>>>()
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Cases { prefix, rows })
}
fn has_han(s: &str) -> bool {
    s.chars().any(|c| matches!(c, '\u{3400}'..='\u{9fff}'))
}

#[test]
fn chinese_display() {
    assert!(
        markup(r"\boxed{时间复杂度=O(nm^2)}")
            .unwrap()
            .contains("nm<sup>2</sup>")
    );
    let m = cases(r"c=\begin{cases}0 & i=0\text{ 或 }j=0\\ 1 & i=j\end{cases}").unwrap();
    assert_eq!(m.prefix, "c=");
    assert!(matches!(&m.rows[0][1], Part::Text(t) if t=="i=0 或 j=0"));
    assert_eq!(m.rows.len(), 2);
}
