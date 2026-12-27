use gtk::glib;
use std::path::{Path, PathBuf};

pub fn document(s: &str) -> bool {
    let Some((stem, ext)) = s.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && matches!(
            ext.to_ascii_lowercase().as_str(),
            "ppt"
                | "pptx"
                | "pdf"
                | "doc"
                | "docx"
                | "xls"
                | "xlsx"
                | "csv"
                | "txt"
                | "md"
                | "odt"
                | "ods"
                | "odp"
                | "rtf"
                | "epub"
                | "png"
                | "jpg"
                | "jpeg"
                | "webp"
                | "svg"
                | "gif"
                | "mp4"
                | "mp3"
                | "wav"
                | "zip"
                | "json"
                | "ipynb"
                | "py"
                | "rs"
                | "tex"
        )
}
pub fn target(raw: &str, dir: &Path) -> Option<String> {
    let raw = raw.trim();
    if raw.starts_with("https://") || raw.starts_with("http://") {
        return Some(raw.into());
    }
    let path = if raw.starts_with("file:") {
        let (p, host) = glib::filename_from_uri(raw).ok()?;
        if host.is_some_and(|s| s != "localhost" && !s.is_empty()) {
            return None;
        }
        p
    } else {
        let raw = raw.strip_prefix("sandbox:").unwrap_or(raw);
        if raw.contains("://") {
            return None;
        }
        let decoded = glib::Uri::unescape_string(raw, None::<&str>)?;
        let p = PathBuf::from(decoded.as_str());
        if p.is_absolute() { p } else { dir.join(p) }
    };
    if !document(path.to_str()?) || !path.is_file() {
        return None;
    }
    glib::filename_to_uri(path, None)
        .ok()
        .map(|s| s.to_string())
}
fn escape(s: &str) -> String {
    glib::markup_escape_text(s).into()
}
pub fn start(url: &str, blue: &str, click: bool, dir: &Path) -> (&'static str, String) {
    if click && let Some(uri) = target(url, dir) {
        let title = glib::filename_from_uri(&uri)
            .ok()
            .map(|(p, _)| p.display().to_string())
            .unwrap_or_else(|| uri.clone());
        return (
            "</a>",
            format!("<a href=\"{}\" title=\"{}\">", escape(&uri), escape(&title)),
        );
    }
    (
        "</span>",
        format!("<span foreground=\"{blue}\" weight=\"medium\">"),
    )
}
pub fn annotate(text: &str, blue: &str, click: bool, dir: &Path) -> String {
    if !text.contains('.') {
        return escape(text);
    }
    let mut out = String::new();
    for part in text.split_inclusive(|c: char| {
        c.is_whitespace() || "，。；：、！？（）【】《》“”‘’[]()<>「」,;:!?\"'".contains(c)
    }) {
        let end = part
            .trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
            .len();
        let token = &part[..end];
        if !document(token) {
            out.push_str(&escape(part));
            continue;
        }
        let mut offset = token
            .find('/')
            .filter(|&i| i > 0 && !token[..i].is_ascii())
            .unwrap_or(0);
        if offset == 0 && !token.contains('/') {
            if let Some(idx) = token.rfind('第') {
                offset = idx
            } else {
                for prefix in ["你的", "附件", "打开", "查看", "文件名为", "文件名是"]
                {
                    if let Some((pre, _)) = token.rsplit_once(prefix) {
                        offset = offset.max(pre.len() + prefix.len())
                    }
                }
            }
        }
        let file = &token[offset..];
        let (close, open) = start(file, blue, click, dir);
        out.push_str(&escape(&part[..offset]));
        if presentation(file) {
            out.push_str(icon(file));
        }
        out.push_str(&open);
        out.push_str(&escape(file));
        out.push_str(close);
        out.push_str(&escape(&part[end..]));
    }
    out
}
#[test]
fn references() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let name = "第6章线性规划.pptx";
    assert!(annotate(name, "blue", true, dir).contains("foreground="));
    std::fs::write(dir.join(name), "").unwrap();
    assert!(annotate(name, "blue", true, dir).contains("href=\"file:///"));
    assert!(target("https://example.org/a", dir).is_some());
    assert!(target("javascript:alert(1)", dir).is_none());
}

// Convert only for display. Keep the original directive intact on disk.
pub fn citations(src: &str) -> std::borrow::Cow<'_, str> {
    use pulldown_cmark::{Event, Options, Parser, Tag};
    const PREFIX: &str = ":codex-file-citation{";
    if !src.contains(PREFIX) {
        return src.into();
    }
    let mut result = String::new();
    let mut last = 0;
    for (event, range) in Parser::new_ext(src, Options::ENABLE_MATH).into_offset_iter() {
        if range.start < last
            || !matches!(
                event,
                Event::Code(_)
                    | Event::InlineMath(_)
                    | Event::DisplayMath(_)
                    | Event::Start(Tag::CodeBlock(_))
                    | Event::Start(Tag::Link { .. })
            )
        {
            continue;
        }
        expand(&src[last..range.start], &mut result);
        result.push_str(&src[range.clone()]);
        last = range.end;
    }
    expand(&src[last..], &mut result);
    return result.into();

    fn expand(mut text: &str, out: &mut String) {
        while let Some((before, tail)) = text.split_once(PREFIX) {
            out.push_str(before);
            text = tail;
            let Some((attrs, after)) = tail.split_once('}') else {
                out.push_str(PREFIX);
                break;
            };
            let Some(raw) = attrs
                .trim()
                .strip_prefix("path=\"")
                .and_then(|s| s.split_once('"'))
                .map(|(s, _)| s)
                .filter(|s| !s.contains(['\n', '\r', '<', '>']) && document(s))
                .filter(|s| s.starts_with('/') || s.starts_with("file:") || !s.contains(':'))
            else {
                out.push_str(PREFIX);
                continue;
            };
            let name = raw.rsplit('/').next().unwrap_or(raw);
            let name = glib::Uri::unescape_string(name, None::<&str>);
            let Some(name) = name.filter(|s| !s.contains(['\n', '\r'])) else {
                out.push_str(PREFIX);
                continue;
            };
            out.push('[');
            for c in name.chars() {
                if c.is_ascii_punctuation() {
                    out.push('\\')
                }
                out.push(c);
            }
            out.push_str("](<");
            out.push_str(&raw.replace('&', "&amp;"));
            out.push_str("> \"shiye-file\")");
            text = after;
        }
        out.push_str(text);
    }
}

pub fn presentation(path: &str) -> bool {
    path.split(['?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit_once('.')
        .is_some_and(|(_, ext)| {
            ["ppt", "pptx", "odp"]
                .iter()
                .any(|e| ext.eq_ignore_ascii_case(e))
        })
}
pub fn icon(path: &str) -> &'static str {
    match path
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "ppt" | "pptx" | "odp" => "<span foreground=\"#e4543e\" weight=\"bold\">🅟</span> ",
        "pdf" => "<span foreground=\"#e4543e\" weight=\"bold\" size=\"small\">PDF</span> ",
        _ => "📄 ",
    }
}

#[test]
fn codex_files() {
    let raw = r#":codex-file-citation{path="/tmp/第3章 动态规划.pptx" purpose="source"}"#;
    let md = citations(raw);
    assert!(md.contains("shiye-file"));
    for protected in [format!("`{raw}`"), format!("~~~\n{raw}\n~~~")] {
        assert_eq!(citations(&protected), protected);
    }
    assert_eq!(
        citations("课件：:codex-file-citation{path=\"abc"),
        "课件：:codex-file-citation{path=\"abc"
    );
}
