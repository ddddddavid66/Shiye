use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const BOUNDARY: &str = "\n\n---\n\n<!-- shiye:answer -->\n\n";
#[derive(Debug, Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Position {
    pub index: usize,
    pub fraction: f64,
    pub segment: Option<(usize, f64)>,
    pub folded: Vec<usize>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub root: PathBuf,
    pub dir: PathBuf,
    pub file: Option<PathBuf>,
    pub theme: usize,
    pub size: i32,
    pub sidebar: bool,
    pub outline: bool,
    pub outline_width: i32,
    pub width: i32,
    pub height: i32,
    pub progress: BTreeMap<PathBuf, Position>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            root: PathBuf::new(),
            dir: PathBuf::new(),
            file: None,
            theme: 0,
            size: 16,
            sidebar: true,
            outline: true,
            outline_width: 214,
            width: 1110,
            height: 790,
            progress: BTreeMap::new(),
        }
    }
}
impl Config {
    pub fn read(p: &Path) -> io::Result<Self> {
        let json = match fs::read(p) {
            Ok(v) => v,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let mut c: Self = serde_json::from_slice(&json)?;
        c.theme = c.theme.min(2);
        c.size = c.size.clamp(14, 24);
        if !c.dir.is_dir() || !c.dir.starts_with(&c.root) {
            c.dir = c.root.clone()
        }
        Ok(c)
    }
    pub fn save(&self, p: &Path) -> io::Result<()> {
        fs::create_dir_all(p.parent().unwrap())?;
        atomic(p, &serde_json::to_vec_pretty(self)?, false)
    }
}
pub(crate) fn atomic(path: &Path, data: &[u8], new: bool) -> io::Result<()> {
    let mut tmp = NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(data)?;
    if !new && let Ok(m) = path.metadata() {
        tmp.as_file().set_permissions(m.permissions())?
    }
    tmp.as_file().sync_all()?;
    if new {
        tmp.persist_noclobber(path)?;
    } else {
        tmp.persist(path)?;
    }
    Ok(())
}
pub fn normalize(raw: &str) -> String {
    raw.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\0', "")
        .trim_matches('\n')
        .to_string()
}
pub fn title(s: &str) -> String {
    let s = s.trim();
    let first = s
        .lines()
        .find(|l| !l.trim().is_empty() && !l.starts_with("<!--"))
        .unwrap_or("");
    let heading = pulldown_cmark::Parser::new(s)
        .into_offset_iter()
        .find_map(|(event, r)| {
            if matches!(
                event,
                pulldown_cmark::Event::Start(pulldown_cmark::Tag::Heading { .. })
            ) {
                s[r].lines().next()
            } else {
                None
            }
        });
    let l = heading.unwrap_or_else(|| {
        if first.starts_with("\x60\x60\x60") || first.starts_with("~~~") {
            "代码片段"
        } else {
            first
        }
    });
    let l = l
        .trim_start_matches('#')
        .trim()
        .trim_matches(&['*', '`', '_'][..])
        .trim();
    let t: String = l
        .chars()
        .take_while(|c| !matches!(c, '。' | '！' | '？'))
        .take(48)
        .collect();
    if t.is_empty() {
        "未命名对话".into()
    } else {
        t
    }
}
pub fn filename(s: &str) -> String {
    let n: String = s
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if "/\\:*?\"<>|".contains(c) { '－' } else { c })
        .take(60)
        .collect();
    let n = n.trim_matches(['.', ' ']);
    if n.is_empty() {
        "未命名对话".into()
    } else {
        n.into()
    }
}
pub struct Document {
    pub path: PathBuf,
    pub blocks: Vec<String>,
    original: String,
}
impl Document {
    pub fn open(path: PathBuf) -> io::Result<Self> {
        if !path.is_file() || path.is_symlink() {
            return Err(io::Error::other("文件不可用或已移动"));
        }
        let original = fs::read_to_string(&path)?;
        let blocks = if original.trim().is_empty() {
            vec![]
        } else {
            original.split(BOUNDARY).map(str::to_owned).collect()
        };
        Ok(Self {
            path,
            blocks,
            original,
        })
    }
    pub fn new(dir: &Path, text: String) -> io::Result<Self> {
        if text.trim().is_empty() {
            return Err(io::Error::other("内容为空"));
        }
        let stem = filename(&title(&text));
        for i in 1..=99999 {
            let path = dir.join(if i == 1 {
                format!("{stem}.md")
            } else {
                format!("{stem} ({i}).md")
            });
            match atomic(&path, text.as_bytes(), true) {
                Ok(()) => {
                    return Ok(Self {
                        path,
                        blocks: vec![text.clone()],
                        original: text,
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("同名文件过多"))
    }
    pub fn check(&self) -> io::Result<()> {
        if self.path.is_symlink()
            || !self.path.is_file()
            || fs::read_to_string(&self.path)? != self.original
        {
            return Err(io::Error::other(
                "文件已被其他程序修改、移动或删除，请先另存或重新打开",
            ));
        }
        Ok(())
    }
    pub fn commit(&mut self, blocks: Vec<String>) -> io::Result<()> {
        self.check()?;
        let s = blocks.join(BOUNDARY);
        atomic(&self.path, s.as_bytes(), false)?;
        self.original = s;
        self.blocks = blocks;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auto_title() {
        assert_eq!(title("下面是示例。\n\n## 网络基础\n正文"), "网络基础");
        assert_eq!(title("~~~python\n# 注释\n~~~"), "代码片段");
    }
    #[test]
    fn storage() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let s = "# 周末 / 随记\n\n正文\n\n---\n\n结束".to_owned();
        let mut a = Document::new(d, s.clone()).unwrap();
        let b = Document::new(d, s.clone()).unwrap();
        assert_eq!(b.path.file_name().unwrap(), "周末 － 随记 (2).md");
        a.commit(vec!["开头".into(), s.clone()]).unwrap();
        let new = Document::open(a.path.clone()).unwrap();
        assert_eq!(new.blocks, ["开头", &s]);
        fs::write(&a.path, "外部编辑").unwrap();
        assert!(a.commit(vec!["覆盖".into()]).is_err());
        assert_eq!(fs::read_to_string(&a.path).unwrap(), "外部编辑");
        fs::remove_file(&a.path).unwrap();
        assert!(a.commit(vec![]).is_err());
    }
    #[test]
    fn prefs() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("pref.json");
        let mut c = Config {
            theme: 2,
            size: 18,
            sidebar: false,
            root: dir.path().into(),
            ..Default::default()
        };
        c.progress.insert(
            p.clone(),
            Position {
                index: 3,
                fraction: 0.31,
                segment: None,
                folded: vec![1],
            },
        );
        c.save(&p).unwrap();
        let d = Config::read(&p).unwrap();
        assert_eq!(d.size, 18);
        assert_eq!(d.theme, 2);
        assert!(!d.sidebar);
        assert_eq!(d.progress[&p].fraction, 0.31);
    }
}
