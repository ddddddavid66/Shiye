use super::*;
use crate::{pi::Model, select::Quote};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
pub struct Library {
    pub model: Option<Model>,
    pub thinking: Option<String>,
    pub threads: Vec<Thread>,
    pub reviews: std::collections::BTreeMap<PathBuf, Review>,
}
#[derive(Serialize, Deserialize)]
pub struct Thread {
    pub path: PathBuf,
    pub turns: Vec<Turn>,
    pub draft: String,
    pub quotes: Vec<Quote>,
}
#[derive(Serialize, Deserialize)]
pub struct Turn {
    pub question: String,
    pub quotes: Vec<Quote>,
    pub answer: String,
    #[serde(default)]
    pub interrupted: bool,
    pub model: Model,
}
#[derive(Serialize, Deserialize)]
pub struct Review {
    pub model: Model,
    pub items: Vec<(usize, String)>,
}

fn material(question: &str, quotes: &[Quote]) -> serde_json::Value {
    serde_json::json!({"引文":quotes.iter().map(|q|&q.text).collect::<Vec<_>>(),"问题":question})
}
impl Thread {
    pub fn title(&self) -> String {
        self.turns
            .first()
            .map(|t| t.question.clone())
            .unwrap_or_else(|| {
                format!(
                    "草稿 · {}",
                    if self.draft.is_empty() {
                        self.quotes.first().map_or("新提问", |q| &q.text)
                    } else {
                        &self.draft
                    }
                )
            })
    }
    pub fn matches(&self, key: &str) -> bool {
        let includes = |s: &str| s.to_lowercase().contains(key);
        let quoted = |v: &[Quote]| v.iter().any(|q| includes(&q.text));
        key.is_empty()
            || includes(&name(&self.path))
            || includes(&self.draft)
            || quoted(&self.quotes)
            || self
                .turns
                .iter()
                .any(|t| includes(&t.question) || includes(&t.answer) || quoted(&t.quotes))
    }
    fn conversation(&self) -> Vec<serde_json::Value> {
        self.turns
            .iter()
            .map(|t| {
                let mut v = material(&t.question, &t.quotes);
                v["回答"] = t.answer.as_str().into();
                v
            })
            .collect()
    }
    pub fn prompt(&self) -> String {
        let mut text = String::new();
        if !self.turns.is_empty() {
            text.push_str(&format!(
                "历史：{}\n",
                serde_json::Value::Array(self.conversation())
            ));
        }
        for q in &self.quotes {
            for line in q.text.lines() {
                text.push_str("> ");
                text.push_str(line);
                text.push('\n');
            }
            text.push('\n');
        }
        text.push_str(&self.draft);
        text
    }
    pub fn markdown(&self) -> String {
        self.turns
            .iter()
            .map(|t| {
                let quotes = t
                    .quotes
                    .iter()
                    .flat_map(|q| q.text.lines())
                    .map(|l| format!("> {l}\n"))
                    .collect::<String>();
                format!("{quotes}{}\n\n{}", t.question, t.answer)
            })
            .collect::<Vec<_>>()
            .join("\n\n---\n\n")
    }
}
impl Library {
    pub fn review_prompt(&self, path: &Path) -> Option<String> {
        let rows: Vec<_> = self
            .threads
            .iter()
            .enumerate()
            .filter(|(_, t)| t.path == path && !t.turns.is_empty())
            .map(|(i, t)| serde_json::json!({"id":i,"问答":t.conversation()}))
            .collect();
        if rows.is_empty() {
            return None;
        }
        Some(format!(
            r#"为每条对话分别整理简明的复习要点和易错点。只输出 JSON 数组，按原 id 返回，每项形如 {{"id":0,"text":"复习要点"}}。对话：{}"#,
            serde_json::Value::Array(rows)
        ))
    }
    pub fn parse_review(&self, path: &Path, s: &str) -> Option<Vec<(usize, String)>> {
        #[derive(Deserialize)]
        struct Item {
            id: usize,
            text: String,
        }
        let list: Vec<Item> = serde_json::from_str(s.get(s.find('[')?..=s.rfind(']')?)?).ok()?;
        let mut items = vec![];
        for it in list {
            let t = self.threads.get(it.id)?;
            if t.path != path
                || t.turns.is_empty()
                || it.text.trim().is_empty()
                || items.iter().any(|(i, _)| *i == it.id)
            {
                return None;
            }
            items.push((it.id, it.text))
        }
        (items.len()
            == self
                .threads
                .iter()
                .filter(|t| t.path == path && !t.turns.is_empty())
                .count()
            && !items.is_empty())
        .then_some(items)
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
            Ok(data) => Ok(serde_json::from_slice(&data)?),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example(file: &str, text: &str) -> Thread {
        Thread {
            path: PathBuf::from(file),
            turns: vec![Turn {
                question: text.into(),
                quotes: vec![],
                answer: "已回答".into(),
                interrupted: false,
                model: Model {
                    provider: "test".into(),
                    id: "local".into(),
                },
            }],
            draft: "下一次追问".into(),
            quotes: vec![],
        }
    }
    #[test]
    fn isolate_context() {
        let library = Library {
            threads: vec![
                example("a.md", "矩阵"),
                example("b.md", "太阳"),
                example("a.md", "动态规划"),
            ],
            ..Default::default()
        };
        let first = library.threads[0].prompt();
        assert!(
            first.contains("矩阵") && first.contains("下一次追问") && !first.contains("动态规划")
        );
        let summary = library.review_prompt(Path::new("a.md")).unwrap();
        assert!(
            summary.contains("矩阵")
                && summary.contains("动态规划")
                && !summary.contains("太阳")
                && !summary.contains("下一次追问")
        );
        assert!(library.threads[0].matches("矩阵"));
        assert!(!library.threads[0].matches("太阳"));
    }
    #[test]
    fn reject_unrelated_review_sources() {
        let library = Library {
            threads: vec![example("a.md", "矩阵"), example("b.md", "太阳")],
            ..Default::default()
        };
        let file = Path::new("a.md");
        for s in [
            "[]",
            r#"[{"id":1,"text":"错误来源"}]"#,
            r#"[{"id":0,"text":"重复"},{"id":0,"text":"重复"}]"#,
        ] {
            assert!(library.parse_review(file, s).is_none())
        }
        assert_eq!(
            library
                .parse_review(file, r#"[{"id":0,"text":"正确"}]"#)
                .unwrap(),
            vec![(0, "正确".into())]
        );
    }
}
