use gtk::{Box as Panel, Orientation::*, gdk, glib, pango, prelude::*};
use latex_rust::{Color, Dim, MathFont, MathStyle, PngOptions};
use pulldown_cmark::{CodeBlockKind, Event::*, Options, Parser, Tag, TagEnd};
use sourceview5::prelude::BufferExt;
use std::{borrow::Cow, cell::OnceCell};

#[derive(Clone, Copy)]
pub struct Style {
    pub size: i32,
    pub theme: usize,
}
fn esc(s: &str) -> String {
    glib::markup_escape_text(s).to_string()
}

thread_local! {static FONT:OnceCell<Option<MathFont>>=const{OnceCell::new()};}
#[cfg(test)]
thread_local! { pub static RENDERS: std::cell::Cell<usize> = const {std::cell::Cell::new(0)}; }
fn formula(src: &str, style: Style, display: bool) -> Option<Vec<u8>> {
    #[cfg(test)]
    RENDERS.set(RENDERS.get() + 1);
    if src.len() > 2048 || src.matches('{').count() > 96 {
        return None;
    }
    FONT.with(|cell| {
        let font = cell
            .get_or_init(|| MathFont::stix_two_math().ok())
            .as_ref()?;
        let ast = latex_rust::parse(src.trim()).ok()?;
        let tree = latex_rust::layout(
            &ast,
            font,
            if display {
                MathStyle::Display
            } else {
                MathStyle::Text
            },
        )
        .ok()?;
        if tree.width > Dim::from_i64(120)
            || tree.height > Dim::from_i64(32)
            || tree.depth > Dim::from_i64(32)
        {
            return None;
        }
        let opts = PngOptions {
            font_size_pt: Dim::from_i64((style.size + if display { 5 } else { 2 }).into()),
            dpi: Dim::from_i64(72),
            color: if style.theme == 2 {
                Color::rgb(220, 224, 231)
            } else {
                Color::rgb(42, 42, 42)
            },
            display,
            ..Default::default()
        };
        latex_rust::render_png(&tree, font, &opts).ok()
    })
}
// Only index live images. A cache entry never owns the texture or its pixel buffer.
type TextureKey = (String, i32, bool, bool);
thread_local! {
    static IMAGES: std::cell::RefCell<std::collections::HashMap<TextureKey,glib::WeakRef<gdk::Texture>>> = Default::default();
}
fn math(s: &str, style: Style, display: bool) -> Option<gdk::Texture> {
    let key = (s.trim().to_owned(), style.size, style.theme == 2, display);
    if let Some(t) = IMAGES.with_borrow(|m| m.get(&key).and_then(|v| v.upgrade())) {
        return Some(t);
    }

    let data = std::panic::catch_unwind(|| formula(s, style, display)).ok()??;
    let t = gdk::Texture::from_bytes(&glib::Bytes::from_owned(data)).ok()?;
    IMAGES.with_borrow_mut(|m| {
        if m.len() >= 128 {
            m.retain(|_, v| v.upgrade().is_some());
        }
        if m.len() < 128 {
            m.insert(key, t.downgrade());
        }
    });
    Some(t)
}
fn label(markup: &str) -> gtk::Label {
    let l = gtk::Label::builder()
        .selectable(true)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .xalign(0.)
        .hexpand(true)
        .build();
    l.set_markup(markup);
    l
}
fn scroll(w: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .vscrollbar_policy(gtk::PolicyType::Never)
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .child(w)
        .build()
}
fn code(lang: &str, code: &str, style: Style) -> Panel {
    let outer = Panel::new(Vertical, 8);
    outer.add_css_class("codebox");
    let top = Panel::new(Horizontal, 4);
    let name = gtk::Label::new(Some(match lang {
        "text" | "plaintext" | "txt" => "纯文本",
        "" => "代码",
        _ => lang,
    }));
    name.set_xalign(0.);
    name.set_hexpand(true);
    name.set_ellipsize(pango::EllipsizeMode::End);
    top.append(&name);
    let copy = gtk::Button::from_icon_name("edit-copy-symbolic");
    copy.set_tooltip_text(Some("复制代码"));
    let fold = gtk::ToggleButton::with_label("收起代码");
    top.append(&copy);
    top.append(&fold);
    top.add_css_class("meta");
    outer.append(&top);
    let l = gtk::Label::builder().selectable(true).xalign(0.).build();
    l.add_css_class("source");
    let id = lang.to_lowercase();
    let id = match id.as_str() {
        "javascript" => "js",
        "ts" => "typescript",
        "py" | "python" => "python3",
        "rs" => "rust",
        "shell" | "bash" | "zsh" => "sh",
        "c++" => "cpp",
        "cs" => "c-sharp",
        "yml" => "yaml",
        "md" => "markdown",
        _ => &id,
    };
    if code.len() < 100_000
        && let Some(lang) = sourceview5::LanguageManager::default().language(id)
    {
        let b = sourceview5::Buffer::with_language(&lang);
        let manager = sourceview5::StyleSchemeManager::default();
        b.set_style_scheme(
            manager
                .scheme(if style.theme == 2 {
                    "Adwaita-dark"
                } else {
                    "Adwaita"
                })
                .as_ref(),
        );
        b.set_text(code);
        let (mut start, mut end) = b.bounds();
        b.ensure_highlight(&start, &end);
        // Remap only the style attributes produced by GtkSourceView. Literal code is escaped.
        let palette = [
            ["#a23928", "#345695", "#256351"],
            ["#7043a0", "#254fa1", "#116159"],
            ["#f6b98c", "#a8c9ff", "#91dac0"],
        ][style.theme];
        let mut markup = b.markup(&mut start, &mut end).to_string();
        for (colors, ink) in [
            (
                &["#c64600ff", "#e01b24ff", "#f66151ff", "#ffa348ff"][..],
                palette[0],
            ),
            (&["#1c71d8ff", "#62a0eaff"][..], palette[1]),
            (&["#218787ff", "#5bc8afff"][..], palette[2]),
        ] {
            for from in colors {
                let attr = format!("color=\"{from}\"");
                if markup.contains(&attr) {
                    markup = markup.replace(&attr, &format!("color=\"{ink}\""));
                }
            }
        }
        l.set_markup(&markup);
    } else {
        l.set_text(code)
    }
    let sw = scroll(&l);
    outer.append(&sw);
    fold.connect_toggled(move |b| {
        sw.set_visible(!b.is_active());
        b.set_label(if b.is_active() {
            "展开代码"
        } else {
            "收起代码"
        })
    });
    copy.connect_clicked(move |b| {
        b.clipboard().set_text(&l.text());
        b.set_icon_name("object-select-symbolic");
        let w = b.downgrade();
        glib::timeout_add_local_once(std::time::Duration::from_secs(1), move || {
            if let Some(b) = w.upgrade() {
                b.set_icon_name("edit-copy-symbolic")
            }
        });
    });
    outer
}
pub fn math_bars(tex: &str) -> String {
    tex.replace(r"\|", r"\Vert ")
        .replace('|', r"\vert ")
        .trim_end()
        .into()
}
// GFM splits cells before it parses inline math. Protect only math spans,
// leaving Markdown separators, escaped pipes and code fragments untouched.
fn normalize_math<'a>(text: impl Into<Cow<'a, str>>) -> Cow<'a, str> {
    let text = normalize_delimiters(text.into());
    if (!text.contains('|') && !text.contains(r"\\[")) || !text.contains('$') {
        return text;
    }
    let mut result = String::new();
    let mut prev = 0;
    for (event, range) in Parser::new_ext(&text, Options::ENABLE_MATH).into_offset_iter() {
        if !matches!(event, InlineMath(_) | DisplayMath(_)) {
            continue;
        }
        let raw = &text[range.clone()];
        let bars = raw.contains('|') && !raw.contains('\n');
        if !bars && !raw.contains(r"\\[") {
            continue;
        }
        result.push_str(&text[prev..range.start]);
        let fixed = default_row_spacing(raw);
        if bars {
            let body = fixed.trim_end_matches('$');
            result.push_str(&math_bars(body));
            result.push_str(&fixed[body.len()..]);
        } else {
            result.push_str(&fixed);
        }
        prev = range.end;
    }
    if prev == 0 {
        return text;
    }
    result.push_str(&text[prev..]);
    result.into()
}
// latex-rust treats optional row spacing as literal matrix entries.
// Use its default spacing for dimensions, preserving actual bracketed values.
fn default_row_spacing(raw: &str) -> String {
    let mut out = String::new();
    for (i, chunk) in raw.split(r"\\").enumerate() {
        if i > 0 {
            out.push_str(r"\\");
            if let Some((size, rest)) = chunk.strip_prefix('[').and_then(|v| v.split_once(']'))
                && ["pt", "em", "ex", "mm", "cm", "in", "px", "mu"]
                    .iter()
                    .any(|unit| {
                        size.trim()
                            .strip_suffix(unit)
                            .is_some_and(|n| n.trim().parse::<f32>().is_ok_and(f32::is_finite))
                    })
            {
                out.push_str(rest);
                continue;
            }
        }
        out.push_str(chunk);
    }
    out
}
fn normalize_delimiters(text: Cow<'_, str>) -> Cow<'_, str> {
    if !text.contains(r"\[") && !text.contains(r"\(") && !text.contains(r"\{") {
        return text;
    }
    let mut s = String::with_capacity(text.len());
    let mut last = 0;
    for (event, r) in Parser::new(&text).into_offset_iter() {
        if matches!(event, Code(_) | Start(Tag::CodeBlock(_))) && r.start >= last {
            s.push_str(&replace_pairs(&text[last..r.start]));
            s.push_str(&text[r.clone()]);
            last = r.end
        }
    }
    s.push_str(&replace_pairs(&text[last..]));
    s.into()
}
fn replace_pairs(s: &str) -> Cow<'_, str> {
    let mut s = Cow::Borrowed(s);
    for (a, b, d) in [(r"\[", r"\]", "$$"), (r"\(", r"\)", "$")] {
        if !s.contains(a) {
            continue;
        }
        let mut t = String::with_capacity(s.len());
        let mut left = s.as_ref();
        while let Some((pre, tail)) = left.split_once(a) {
            let Some((inside, post)) = tail.split_once(b) else {
                break;
            };
            t.push_str(pre);
            t.push_str(d);
            t.push_str(inside.trim());
            t.push_str(d);
            left = post;
        }
        t.push_str(left);
        s = Cow::Owned(t)
    }
    // pulldown-cmark rejects math delimiters at mismatched brace depths.
    // Repair only when the corrected expression actually parses.
    if s.contains(r"\{") {
        let mut last = 0;
        let mut copied = 0;
        let mut repaired = String::new();
        for (i, _) in s.match_indices('$') {
            if last == 0 || i <= last {
                last = i + 1;
                continue;
            }
            let part = &s[last..i];
            if part.len() <= 2048
                && part.contains(r"\{")
                && part.trim_end().ends_with('}')
                && let Some(fixed) = crate::cjk::repair(part.trim_end())
            {
                repaired.push_str(&s[copied..last]);
                copied = i;
                repaired.push_str(&fixed);
                repaired.push_str(&part[part.trim_end().len()..]);
            }
            last = i + 1;
        }
        if !repaired.is_empty() {
            repaired.push_str(&s[copied..]);
            return repaired.into();
        }
    }
    s
}
enum InlineObject {
    Texture(gdk::Texture, String),
    Mixed(gtk::Widget),
}
fn paragraph(markup: &str, pics: &mut Vec<InlineObject>, style: Style) -> gtk::Widget {
    if pics.is_empty() {
        let l = label(markup);
        l.add_css_class("prose");
        return l.upcast();
    }
    let v = gtk::TextView::builder()
        // These read-only formula runs never need preedit or an external IM client.
        .im_module("gtk-im-context-simple")
        .editable(false)
        .cursor_visible(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .pixels_inside_wrap(style.size / 4)
        .pixels_above_lines(3)
        .pixels_below_lines(3)
        .build();
    v.add_css_class("mathline");
    let b = v.buffer();
    let mut it = b.end_iter();
    // TextBuffer accepts Pango markup but not GtkLabel's <a> extension.
    // Embed live link labels at their original positions among the formulas.
    let mut links = Vec::new();
    let mut rest = markup;
    let mut clean = String::new();
    while let Some((before, tail)) = rest.split_once("<a ") {
        let Some((link, after)) = tail.split_once("</a>") else {
            break;
        };
        clean.push_str(before);
        clean.push('\u{fdd0}');
        links.push(label(&format!("<a {link}</a>")));
        rest = after;
    }
    clean.push_str(rest);
    b.insert_markup(&mut it, &clean);
    // Replace each marker exactly once. Searching text after inserting
    // embedded objects can shift offsets because the objects are skipped.
    let mut links = links.into_iter();
    let mut objects = pics.drain(..);
    let mut it = b.start_iter();
    while !it.is_end() {
        let offset = it.offset();
        let mut end = it;
        end.forward_char();
        match it.char() {
            '\u{fdd0}' if links.len() > 0 => {
                let link = links.next().unwrap();
                b.delete(&mut it, &mut end);
                let anchor = b.create_child_anchor(&mut it);
                link.set_hexpand(false);
                link.set_wrap(false);
                v.add_child_at_anchor(&link, &anchor);
            }
            '\u{fffc}' if objects.len() > 0 => {
                b.delete(&mut it, &mut end);
                match objects.next().unwrap() {
                    InlineObject::Texture(tex, src) => {
                        b.insert_paintable(&mut it, &tex);
                        let name = format!("shiye-tex:{src}");
                        if let Some(tag) = b
                            .tag_table()
                            .lookup(&name)
                            .or_else(|| b.create_tag(Some(&name), &[]))
                        {
                            b.apply_tag(&tag, &b.iter_at_offset(offset), &it);
                        }
                    }
                    InlineObject::Mixed(widget) => {
                        let anchor = b.create_child_anchor(&mut it);
                        v.add_child_at_anchor(&widget, &anchor);
                    }
                }
            }
            _ => {
                it = end;
                continue;
            }
        }
        it = b.iter_at_offset(offset + 1);
    }
    // A TextView can report zero height until the first width allocation.
    // Re-measure after mapping so embedded math does not collapse to a blank line.
    v.connect_map(|v| {
        let frame = std::cell::Cell::new(0);
        v.add_tick_callback(move |view, _| {
            frame.set(frame.get() + 1);
            if view.width() > 0 && view.height() == 0 {
                view.queue_resize();
            }
            if frame.get() >= 3 {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    });
    v.upcast()
}
fn math_part(part: &crate::cjk::Part, style: Style) -> Option<gtk::Widget> {
    use crate::cjk::Part;
    let w = match part {
        Part::Text(s) => {
            let l = label(&format!("<span size=\"120%\">{s}</span>"));
            l.set_wrap(false);
            l.set_hexpand(false);
            l.upcast::<gtk::Widget>()
        }
        Part::Tex(s) => {
            let img = gtk::Picture::for_paintable(&math(s, style, true)?);
            img.set_can_shrink(false);
            img.upcast()
        }
        Part::Row(parts) => {
            let row = Panel::new(Horizontal, 3);
            for p in parts {
                row.append(&math_part(p, style)?);
            }
            row.upcast()
        }
        Part::Fraction(a, b) => {
            let frac = Panel::new(Vertical, 2);
            let top = math_part(a, style)?;
            let bottom = math_part(b, style)?;
            top.set_halign(gtk::Align::Center);
            bottom.set_halign(gtk::Align::Center);
            frac.append(&top);
            let bar = gtk::Separator::new(Horizontal);
            bar.add_css_class("fraction-bar");
            frac.append(&bar);
            frac.append(&bottom);
            frac.upcast()
        }
    };
    w.set_valign(gtk::Align::Center);
    Some(w)
}
fn table_view(grid: &gtk::Grid) -> gtk::ScrolledWindow {
    // A vertical Never policy measures wrapped labels at their minimum width.
    // Use the width actually assigned by the horizontal viewport instead.
    let sw = scroll(grid);
    sw.set_vscrollbar_policy(gtk::PolicyType::External);
    grid.set_valign(gtk::Align::Start);
    sw.set_height_request(grid.measure(Vertical, 660).0.max(1));
    let view = sw.downgrade();
    let grid = grid.downgrade();
    sw.hadjustment().connect_page_size_notify(move |_| {
        let view = view.clone();
        let grid = grid.clone();
        glib::idle_add_local_once(move || {
            if let (Some(view), Some(grid)) = (view.upgrade(), grid.upgrade()) {
                let width = grid
                    .width()
                    .max(view.width())
                    .max(grid.measure(Horizontal, -1).0);
                let h = grid.measure(Vertical, width).0;
                if h > 0 && view.height_request() != h {
                    view.set_height_request(h)
                }
            }
        });
    });
    sw
}
pub fn markdown(src: &str) -> (Cow<'_, str>, Options) {
    let text = normalize_math(crate::refs::citations(src));
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_MATH
        | Options::ENABLE_TASKLISTS;
    (text, opts)
}
pub fn body(src: &str, style: Style, dir: &std::path::Path) -> Panel {
    let (text, opts) = markdown(src);
    events(
        &Parser::new_ext(&text, opts).collect::<Vec<_>>(),
        style,
        dir,
    )
}

pub fn events(events: &[pulldown_cmark::Event<'_>], style: Style, dir: &std::path::Path) -> Panel {
    let blue = if style.theme == 2 {
        "#94c6ff"
    } else {
        "#175fb5"
    };
    let out = Panel::new(Vertical, 12);
    let mut buf = String::new();
    let mut pics = vec![];
    let mut language = None;
    let mut lists: Vec<Option<u64>> = vec![];
    let mut quoted = 0usize;
    let mut table = gtk::Grid::new();
    let (mut row, mut col) = (0, 0);
    let mut link = "";
    let mut cell = false;
    let mut alignments = Vec::new();
    let mut scripts: Vec<&str> = Vec::new();
    macro_rules! flush {
        () => {
            while let Some(close) = scripts.pop() {
                buf.push_str(close);
            }
            if !buf.trim().is_empty() {
                let w = paragraph(&buf, &mut pics, style);
                if quoted > 0 {
                    w.add_css_class("quote")
                }
                w.set_margin_start((lists.len().saturating_sub(1).min(12) * 16) as i32);
                out.append(&w);
                buf.clear()
            } else {
                buf.clear();
                pics.clear()
            }
        };
    }
    for (index, e) in events.iter().cloned().enumerate() {
        match e {
            Start(Tag::CodeBlock(kind)) => {
                flush!();
                language = Some(match kind {
                    CodeBlockKind::Fenced(l) => {
                        l.split_whitespace().next().unwrap_or("").to_string()
                    }
                    _ => String::new(),
                })
            }
            End(TagEnd::CodeBlock) => {
                out.append(&code(
                    &language.take().unwrap_or_default(),
                    buf.trim_end_matches('\n'),
                    style,
                ));
                buf.clear()
            }
            Text(t) if language.is_some() => buf.push_str(&t),
            Text(t) if link.is_empty() => buf.push_str(&crate::refs::annotate(&t, blue, true, dir)),
            InlineHtml(t)
                if matches!(t.to_ascii_lowercase().as_str(), "<br>" | "<br/>" | "<br />") =>
            {
                buf.push('\n')
            }
            InlineHtml(t)
                if matches!(t.as_ref(), "<sup>" | "<sub>")
                    && events[index + 1..].iter().any(
                        |e| matches!(e,InlineHtml(end) if end.strip_prefix("</")==Some(&t[1..])),
                    ) =>
            {
                scripts.push(if &*t == "<sup>" { "</sup>" } else { "</sub>" });
                buf.push_str(&t);
            }
            InlineHtml(t) if scripts.last().copied() == Some(t.as_ref()) => {
                scripts.pop();
                buf.push_str(&t);
            }
            Text(t) | Html(t) | InlineHtml(t) => buf.push_str(&esc(&t)),
            SoftBreak | HardBreak => buf.push('\n'),
            Start(Tag::Heading { level, .. }) => {
                flush!();
                buf.push_str(if level as u8 <= 2 {
                    "<span size=\"125%\" weight=\"bold\">"
                } else {
                    "<span size=\"110%\" weight=\"bold\">"
                })
            }
            End(TagEnd::Heading(_)) => {
                buf.push_str("</span>");
                flush!();
                if let Some(w) = out.last_child() {
                    w.add_css_class("section-heading")
                }
            }
            Start(Tag::Emphasis) => buf.push_str("<i>"),
            End(TagEnd::Emphasis) => buf.push_str("</i>"),
            Start(Tag::Strong) => buf.push_str("<b>"),
            End(TagEnd::Strong) => buf.push_str("</b>"),
            Start(Tag::Strikethrough) => buf.push_str("<s>"),
            End(TagEnd::Strikethrough) => buf.push_str("</s>"),
            Start(Tag::Link {
                dest_url, title, ..
            }) => {
                if title.as_ref() == "shiye-file" || crate::refs::presentation(&dest_url) {
                    buf.push_str(crate::refs::icon(&dest_url));
                }
                let (close, open) = crate::refs::start(&dest_url, blue, true, dir);
                link = close;
                buf.push_str(&open);
            }
            End(TagEnd::Link) => {
                buf.push_str(link);
                link = "";
            }
            Start(Tag::Image { dest_url, .. }) => {
                buf.push_str(&format!("〔图片 {}  ", esc(&dest_url)))
            }
            End(TagEnd::Image) => buf.push('〕'),
            Code(t) if !link.is_empty() => buf.push_str(&esc(&t)),
            Code(t) if crate::refs::document(&t) => {
                buf.push_str(&crate::refs::annotate(&t, blue, true, dir))
            }
            Code(t) => {
                let (bg, fg) = [
                    ("#f4f1e9", "#a03922"),
                    ("#eef2f8", "#3059ac"),
                    ("#303743", "#f6bd86"),
                ][style.theme];
                buf.push_str(&format!("<span background=\"{bg}\" foreground=\"{fg}\" font_family=\"monospace\" size=\"93%\"> {} </span>",esc(&t)))
            }
            Start(Tag::List(n)) => {
                flush!();
                lists.push(n)
            }
            End(TagEnd::List(_)) => {
                flush!();
                lists.pop();
            }
            Start(Tag::Item) => {
                flush!();
                if let Some(Some(n)) = lists.last_mut() {
                    buf.push_str(&format!("{}.  ", n));
                    *n += 1
                } else {
                    buf.push_str("•  ")
                }
            }
            End(TagEnd::Item | TagEnd::Paragraph | TagEnd::HtmlBlock) => {
                flush!();
            }
            TaskListMarker(v) => buf.push_str(if v { "☑ " } else { "☐ " }),
            Start(Tag::BlockQuote(_)) => {
                flush!();
                quoted += 1
            }
            End(TagEnd::BlockQuote(_)) => {
                flush!();
                quoted = quoted.saturating_sub(1)
            }
            Rule => {
                flush!();
                out.append(&gtk::Separator::new(Horizontal))
            }
            Start(Tag::Table(a)) => {
                alignments = a;
                flush!();
                table = gtk::Grid::new();
                table.add_css_class("sheet");
                row = 0;
                col = 0
            }
            Start(Tag::TableCell) => cell = true,
            End(TagEnd::TableCell) => {
                cell = false;
                while let Some(close) = scripts.pop() {
                    buf.push_str(close);
                }
                let w = paragraph(&buf, &mut pics, style);
                w.add_css_class("cell");
                if row == 0 {
                    w.add_css_class("thead")
                }
                let align = alignments
                    .get(col as usize)
                    .copied()
                    .unwrap_or(pulldown_cmark::Alignment::None);
                let x = match align {
                    pulldown_cmark::Alignment::Right => 1.,
                    pulldown_cmark::Alignment::Center => 0.5,
                    _ => 0.,
                };
                if let Some(l) = w.downcast_ref::<gtk::Label>() {
                    l.set_xalign(x);
                }
                if let Some(v) = w.downcast_ref::<gtk::TextView>() {
                    v.set_justification(if x == 1. {
                        gtk::Justification::Right
                    } else if x == 0.5 {
                        gtk::Justification::Center
                    } else {
                        gtk::Justification::Left
                    });
                }
                w.set_size_request(
                    if alignments.len() >= 6 {
                        if col == 0 { 100 } else { 48 }
                    } else {
                        110
                    },
                    -1,
                );
                table.attach(&w, col, row, 1, 1);
                buf.clear();
                col += 1
            }
            End(TagEnd::TableHead | TagEnd::TableRow) => {
                col = 0;
                row += 1
            }
            End(TagEnd::Table) => out.append(&table_view(&table)),
            InlineMath(s) => {
                if let Some(m) = crate::cjk::markup(&s) {
                    if link.is_empty() {
                        let w = label(&m);
                        w.set_wrap(false);
                        w.set_hexpand(false);
                        w.set_tooltip_text(Some(&s));
                        pics.push(InlineObject::Mixed(w.upcast()));
                        buf.push('\u{fffc}');
                    } else {
                        buf.push_str(&m);
                    }
                } else if link.is_empty()
                    && let Some(part) = crate::cjk::mixed(&s)
                    && let Some(w) = math_part(
                        &part,
                        Style {
                            size: style.size - 3,
                            ..style
                        },
                    )
                {
                    w.set_tooltip_text(Some(&s));
                    pics.push(InlineObject::Mixed(w));
                    buf.push('\u{fffc}')
                } else if link.is_empty()
                    && let Some(t) = math(&s, style, false)
                {
                    pics.push(InlineObject::Texture(t, format!("{}{}{}", "$", s, "$")));
                    buf.push('\u{fffc}')
                } else {
                    buf.push_str(&esc(&format!("{}{s}{}", "$", "$")))
                }
            }
            DisplayMath(s) => {
                if !cell
                    && !buf.contains('<')
                    && let Some(cases) = crate::cjk::cases(&s)
                {
                    flush!();
                    let grid = gtk::Grid::new();
                    grid.set_column_spacing(12);
                    grid.set_row_spacing(5);
                    grid.set_halign(gtk::Align::Center);
                    grid.add_css_class("formula");
                    grid.set_tooltip_text(Some(&s));
                    let count = cases.rows.len() as i32;
                    let field = |m: &str| {
                        let l = label(&format!("<span size=\"120%\">{m}</span>"));
                        l.set_wrap(false);
                        l
                    };
                    grid.attach(&field(&cases.prefix), 0, 0, 1, count);
                    grid.attach(
                        &label(&format!("<span size=\"{}%\">{{</span>", count * 145)),
                        1,
                        0,
                        1,
                        count,
                    );
                    for (i, row) in cases.rows.iter().enumerate() {
                        for (j, m) in row.iter().enumerate() {
                            let w = math_part(m, style).unwrap_or_else(|| label(&esc(&s)).upcast());
                            grid.attach(&w, j as i32 + 2, i as i32, 1, 1);
                        }
                    }
                    out.append(&scroll(&grid));
                } else if let Some(m) = crate::cjk::markup(&s) {
                    if !buf.contains('<') && !cell {
                        flush!();
                        let l = label(&format!("<span size=\"125%\">{m}</span>"));
                        if s.trim().starts_with(r"\boxed{") {
                            l.add_css_class("boxed-math");
                            l.set_halign(gtk::Align::Center);
                        }
                        l.set_xalign(0.5);
                        l.set_justify(gtk::Justification::Center);
                        l.set_margin_top(12);
                        l.set_margin_bottom(12);
                        l.add_css_class("formula");
                        l.set_tooltip_text(Some(&s));
                        out.append(&l);
                    } else {
                        buf.push_str(&m)
                    }
                } else if link.is_empty()
                    && let Some(part) = crate::cjk::mixed(&s)
                    && let Some(w) = math_part(&part, style)
                {
                    if s.trim().starts_with(r"\boxed{") {
                        w.add_css_class("boxed-math");
                    }
                    w.set_halign(gtk::Align::Center);
                    w.set_tooltip_text(Some(&s));
                    if cell || buf.contains('<') {
                        pics.push(InlineObject::Mixed(w));
                        buf.push('\u{fffc}');
                    } else {
                        flush!();
                        w.add_css_class("formula");
                        w.set_margin_top(6);
                        w.set_margin_bottom(6);
                        out.append(&scroll(&w));
                    }
                } else if link.is_empty()
                    && let Some(t) = math(&s, style, true)
                {
                    if !buf.contains('<') && !cell {
                        flush!();
                        let img = gtk::Picture::for_paintable(&t);
                        img.set_can_shrink(false);
                        img.set_halign(gtk::Align::Center);
                        img.add_css_class("formula");
                        img.set_tooltip_text(Some(&s));
                        out.append(&scroll(&img))
                    } else {
                        pics.push(InlineObject::Texture(t, format!("{}{}{}", "$", s, "$")));
                        buf.push('\u{fffc}')
                    }
                } else {
                    buf.push_str(&esc(&format!("{}{s}{}", "$$", "$$")))
                }
            }
            _ => {}
        }
    }
    flush!();
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn math_render() {
        let s = Style { theme: 0, size: 16 };
        for src in [
            r"\frac{1}{2}",
            r"\sqrt{x^2+1}",
            r"\begin{pmatrix}1&2\\3&4\end{pmatrix}",
        ] {
            assert!(formula(src, s, true).is_some(), "{src}")
        }
        assert!(formula(r"\invalidfoo{", s, true).is_none());
    }
    #[test]
    fn matrix_spacing_and_math_pipes() {
        let src = r"$$\begin{pmatrix}1\\[4pt]2\\[x]\end{pmatrix}$$";
        assert_eq!(
            normalize_math(src),
            r"$$\begin{pmatrix}1\\2\\[x]\end{pmatrix}$$"
        );
        let text = normalize_math("| $|x|$ | $P(A|B)$ |\n|---|---|\n| a | b |");
        let parts = Parser::new_ext(&text, Options::ENABLE_TABLES | Options::ENABLE_MATH)
            .collect::<Vec<_>>();
        assert_eq!(
            parts
                .iter()
                .filter(|p| matches!(p, Start(Tag::TableCell)))
                .count(),
            4
        );
        assert_eq!(
            parts.iter().filter(|p| matches!(p, InlineMath(_))).count(),
            2
        );
    }
    #[test]
    fn delimiters() {
        assert!(matches!(markdown("普通文本，$x$").0, Cow::Borrowed(_)));
        assert_eq!(normalize_math(r"\(a\) 与 \[b\]"), "$a$ 与 $$b$$");
    }
}

#[cfg(test)]
#[test]
#[ignore = "Run with SHIYE_SAMPLE set to a local Markdown file"]
fn audit_sample() {
    let src = std::fs::read_to_string(std::env::var_os("SHIYE_SAMPLE").unwrap()).unwrap();
    let text = normalize_math(crate::refs::citations(&src));
    let mut counts = [0; 5];
    let mut failures = 0;
    for e in Parser::new_ext(
        &text,
        Options::ENABLE_TABLES
            | Options::ENABLE_MATH
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS,
    ) {
        let display = matches!(e, DisplayMath(_));
        match e {
            DisplayMath(s) | InlineMath(s) => {
                counts[display as usize] += 1;
                if crate::cjk::cases(&s).is_none()
                    && crate::cjk::markup(&s).is_none()
                    && crate::cjk::mixed(&s).is_none()
                    && (s.chars().any(|c| ('一'..='龥').contains(&c))
                        || formula(&s, Style { theme: 0, size: 16 }, display).is_none())
                {
                    println!("CHECK {s}");
                    failures += 1;
                }
            }
            Start(Tag::Table(_)) => counts[2] += 1,
            Start(Tag::CodeBlock(_)) => counts[3] += 1,
            Start(Tag::Heading { .. }) => counts[4] += 1,
            Text(t) if t.contains('$') || t.contains("**") => println!("literal {t}"),
            _ => (),
        }
    }
    println!("inline, display, tables, code, headings = {counts:?}");
    if src.trim() == include_str!("../examples/mixed.md").trim() {
        assert_eq!(counts, [22, 11, 4, 1, 7]);
    }
    assert_eq!(failures, 0);
}
