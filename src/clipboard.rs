use gtk::{gdk, glib, prelude::*};
use htmd::{Element, HtmlToMarkdown, element_handler::Handlers, options::Options};

fn convert(html: &str) -> Option<String> {
    let converter = HtmlToMarkdown::builder()
        .options(Options {
            bare_pre_as_code_block: true,
            ..Default::default()
        })
        .skip_tags(vec!["script", "style", "svg", "noscript", "iframe"])
        .add_handler(
            vec!["span", "div", "math", "a", "button"],
            |handlers: &dyn Handlers, el: &Element| {
                // File chips may carry their destination only in a tooltip.
                if el.tag != "math" {
                    for key in [
                        "href",
                        "data-file-path",
                        "data-path",
                        "title",
                        "data-tooltip",
                        "aria-label",
                    ] {
                        let Some(attr) = el.node.attr(key) else {
                            continue;
                        };
                        let path = attr.trim();
                        if key == "href"
                            && (path.starts_with("https://") || path.starts_with("http://"))
                        {
                            return handlers.fallback(el);
                        }
                        if (path.starts_with('/') || path.starts_with("file:"))
                            && crate::refs::document(path)
                            && !path.contains(['<', '>', '\n'])
                        {
                            let fallback = path.rsplit('/').next().unwrap_or(path);
                            let label = handlers.walk_children_content(el.node, el.context);
                            let label = if label.trim().is_empty() {
                                fallback
                            } else {
                                label.trim()
                            };
                            return Some(format!("[{label}](<{path}>)").into());
                        }
                    }
                    if el.tag == "button" {
                        let text = handlers.walk_children_content(el.node, el.context);
                        return crate::refs::document(text.trim()).then(|| text.into());
                    }
                }
                let class = el
                    .node
                    .attr("class")
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                let mut names = class.split_ascii_whitespace();
                let display = names.clone().any(|s| s == "katex-display")
                    || el.node.attr("display").is_some_and(|s| &*s == "block");
                if (el.tag == "math" || display || names.any(|s| s == "katex"))
                    && let Some(annotation) = el.node.find(|n| {
                        n.tag_name() == Some("annotation")
                            && n.attr("encoding")
                                .is_some_and(|s| &*s == "application/x-tex")
                    })
                    && let Some(child) = annotation.first_child()
                    && let Some(text) = child.text()
                {
                    let mark = if display { "$$" } else { "$" };
                    // htmd escapes table separators, which turns a TeX absolute
                    // value into a norm. Encode both before serializing the cell.
                    let tex = crate::render::math_bars(text.trim());
                    return Some(format!("{mark}{tex}{mark}").into());
                }
                handlers.fallback(el)
            },
        )
        .build();
    let result = converter.convert(html).ok()?;
    (!result.trim().is_empty()).then_some(result)
}
async fn mime(cb: &gdk::Clipboard, kind: &str) -> Option<String> {
    let (stream, _) = cb
        .read_future(&[kind], glib::Priority::DEFAULT)
        .await
        .ok()?;
    let mut data = Vec::new();
    loop {
        let part = stream
            .read_bytes_future(65536, glib::Priority::DEFAULT)
            .await
            .ok()?;
        if part.is_empty() {
            break;
        }
        if data.len() + part.len() > 8 * 1024 * 1024 {
            return None;
        }
        data.extend_from_slice(&part)
    }
    if data.starts_with(&[255, 254]) || data.starts_with(&[254, 255]) {
        let big = data[0] == 254;
        return String::from_utf16(
            &data[2..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|w| {
                    if big {
                        u16::from_be_bytes([w[0], w[1]])
                    } else {
                        u16::from_le_bytes([w[0], w[1]])
                    }
                })
                .collect::<Vec<_>>(),
        )
        .ok();
    }
    String::from_utf8(data).ok()
}
pub async fn read(cb: gdk::Clipboard) -> Option<String> {
    let formats = cb.formats();
    for kind in ["text/markdown", "text/x-markdown"] {
        if formats.contain_mime_type(kind)
            && let Some(s) = mime(&cb, kind).await
            && !s.trim().is_empty()
        {
            return Some(s);
        }
    }
    let plain = cb
        .read_text_future()
        .await
        .ok()
        .flatten()
        .map(|s| s.to_string());
    if plain.as_deref().is_some_and(|s| {
        s.lines().any(|l| {
            l.starts_with("## ")
                || l.starts_with("# ")
                || l.starts_with("~~~")
                || l.starts_with("\x60\x60\x60")
        })
    }) {
        return plain;
    }
    if formats.contain_mime_type("text/html")
        && let Some(s) = mime(&cb, "text/html").await
        && [
            "<a ",
            "<button",
            "<span",
            "<p",
            "<h",
            "<pre",
            "<table",
            "<li",
            "<strong",
            "<b>",
            "katex",
            "<math",
            "<code",
            "<blockquote",
        ]
        .iter()
        .any(|tag| s.contains(tag))
        && let Some(text) = convert(&s)
    {
        return Some(text);
    }
    plain
}
#[test]
fn from_browser() {
    let html = r#"<h2>粘贴测试</h2><p>一段<strong>粗体</strong>文字</p><pre><code class="language-python">print(1)</code></pre><span class="katex"><math><annotation encoding="application/x-tex">\frac{1}{2}</annotation></math><span>重复</span></span><button>Copy</button>"#;
    let text = convert(html).unwrap();
    assert!(
        text.contains("## 粘贴测试")
            && text.contains("**粗体**")
            && text.contains("print(1)")
            && text.contains(r"$\frac{1}{2}$")
            && !text.contains("重复")
            && !text.contains("Copy"),
        "{text}"
    );
}

#[test]
fn file_chips() {
    let md=convert(r#"<p>阅读 <button title="/home/demo/讲义/第6章线性规划.pptx">第6章线性规划.pptx</button> 和 <button>第7章.pdf</button></p>"#).unwrap();
    assert!(
        md.contains("[第6章线性规划.pptx](</home/demo/讲义/第6章线性规划.pptx>)")
            && md.contains("第7章.pdf"),
        "{md}"
    );
}

#[test]
fn table_absolute_value() {
    let html = r#"<table><tr><th>列</th></tr><tr><td><math><annotation encoding="application/x-tex">|r_i|</annotation></math></td></tr></table>"#;
    let md = convert(html).unwrap();
    assert!(md.contains(r"$\vert r_i\vert$"), "{md}");
}
