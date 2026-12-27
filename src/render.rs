use gtk::{Box as Panel, Orientation::*, gdk, glib, pango, prelude::*};
use latex_rust::{Color, Dim, MathFont, MathStyle, PngOptions};
use pulldown_cmark::{CodeBlockKind, Event::*, Options, Parser, Tag, TagEnd};
use sourceview5::prelude::BufferExt;
use std::cell::OnceCell;

#[derive(Clone, Copy)]
pub struct Style {
    pub size: i32,
    pub theme: usize,
}
fn esc(s: &str) -> String {
    glib::markup_escape_text(s).to_string()
}

thread_local! {static FONT:OnceCell<Option<MathFont>>=const{OnceCell::new()};}
fn formula(src: &str, style: Style, display: bool) -> Option<Vec<u8>> {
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
fn math(s: &str, style: Style, display: bool) -> Option<gdk::Texture> {
    let data = std::panic::catch_unwind(|| formula(s, style, display)).ok()??;
    gdk::Texture::from_bytes(&glib::Bytes::from_owned(data)).ok()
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
    let name = gtk::Label::new(Some(if lang.is_empty() { "代码" } else { lang }));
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
fn normalize_math(text: &str) -> String {
    if !text.contains(r"\[") && !text.contains(r"\(") {
        return text.into();
    }
    let mut s = String::new();
    let mut last = 0;
    for (event, r) in Parser::new(text).into_offset_iter() {
        if matches!(event, Code(_) | Start(Tag::CodeBlock(_))) && r.start >= last {
            s.push_str(&replace_pairs(&text[last..r.start]));
            s.push_str(&text[r.clone()]);
            last = r.end
        }
    }
    s.push_str(&replace_pairs(&text[last..]));
    s
}
fn replace_pairs(s: &str) -> String {
    let mut s = s.to_owned();
    for (a, b, d) in [(r"\[", r"\]", "$$"), (r"\(", r"\)", "$")] {
        let mut t = String::new();
        let mut left = s.as_str();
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
        s = t
    }
    s
}
fn paragraph(markup: &str, pics: &mut Vec<gdk::Texture>, style: Style) -> gtk::Widget {
    if pics.is_empty() {
        let l = label(markup);
        l.add_css_class("prose");
        return l.upcast();
    }
    let v = gtk::TextView::builder()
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
    b.insert_markup(&mut it, markup);
    let mut it = b.start_iter();
    for tex in pics.drain(..) {
        if let Some((mut start, mut end)) =
            it.forward_search("\u{fffc}", gtk::TextSearchFlags::TEXT_ONLY, None)
        {
            b.delete(&mut start, &mut end);
            b.insert_paintable(&mut start, &tex);
            it = start;
        }
    }
    v.upcast()
}
pub fn body(src: &str, style: Style) -> Panel {
    let out = Panel::new(Vertical, 12);
    let text = normalize_math(src);
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_MATH
        | Options::ENABLE_TASKLISTS;
    let mut buf = String::new();
    let mut pics = vec![];
    let mut language = None;
    let mut lists: Vec<Option<u64>> = vec![];
    let mut quoted = 0usize;
    let mut table = gtk::Grid::new();
    let (mut row, mut col) = (0, 0);
    let mut link = false;
    let mut cell = false;
    macro_rules! flush {
        () => {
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
    for e in Parser::new_ext(&text, opts) {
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
                flush!()
            }
            Start(Tag::Emphasis) => buf.push_str("<i>"),
            End(TagEnd::Emphasis) => buf.push_str("</i>"),
            Start(Tag::Strong) => buf.push_str("<b>"),
            End(TagEnd::Strong) => buf.push_str("</b>"),
            Start(Tag::Strikethrough) => buf.push_str("<s>"),
            End(TagEnd::Strikethrough) => buf.push_str("</s>"),
            Start(Tag::Link { dest_url, .. }) => {
                link = pics.is_empty()
                    && (dest_url.starts_with("https://") || dest_url.starts_with("http://"));
                if link {
                    buf.push_str(&format!("<a href=\"{}\">", esc(&dest_url)))
                }
            }
            End(TagEnd::Link) => {
                if link {
                    buf.push_str("</a>");
                    link = false
                }
            }
            Start(Tag::Image { dest_url, .. }) => {
                buf.push_str(&format!("〔图片 {}  ", esc(&dest_url)))
            }
            End(TagEnd::Image) => buf.push('〕'),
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
                flush!()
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
            Start(Tag::Table(_)) => {
                flush!();
                table = gtk::Grid::new();
                table.add_css_class("sheet");
                row = 0;
                col = 0
            }
            Start(Tag::TableCell) => cell = true,
            End(TagEnd::TableCell) => {
                cell = false;
                let w = paragraph(&buf, &mut pics, style);
                w.add_css_class("cell");
                if row == 0 {
                    w.add_css_class("thead")
                }
                w.set_size_request(110, -1);
                table.attach(&w, col, row, 1, 1);
                buf.clear();
                col += 1
            }
            End(TagEnd::TableHead | TagEnd::TableRow) => {
                col = 0;
                row += 1
            }
            End(TagEnd::Table) => out.append(&scroll(&table)),
            InlineMath(s) => {
                if !buf.contains("<a ")
                    && let Some(t) = math(&s, style, false)
                {
                    pics.push(t);
                    buf.push('\u{fffc}')
                } else {
                    buf.push_str(&esc(&format!("{}{s}{}", "$", "$")))
                }
            }
            DisplayMath(s) => {
                if !buf.contains("<a ")
                    && let Some(t) = math(&s, style, true)
                {
                    if !buf.contains('<') && !cell {
                        flush!();
                        let img = gtk::Picture::for_paintable(&t);
                        img.set_can_shrink(false);
                        img.set_halign(gtk::Align::Center);
                        img.set_tooltip_text(Some(&s));
                        out.append(&scroll(&img))
                    } else {
                        pics.push(t);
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
    fn delimiters() {
        assert_eq!(normalize_math(r"\(a\) 与 \[b\]"), "$a$ 与 $$b$$");
    }
}
