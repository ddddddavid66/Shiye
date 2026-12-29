//! One ephemeral Pi RPC process per operation. The reader owns all history.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Model {
    pub provider: String,
    pub id: String,
}
impl Model {
    pub fn configured() -> Option<Self> {
        let dir = std::env::var_os("PI_CODING_AGENT_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| gtk::glib::home_dir().join(".pi/agent"));
        let v: Value =
            serde_json::from_slice(&std::fs::read(dir.join("settings.json")).ok()?).ok()?;
        Some(Self {
            provider: v["defaultProvider"].as_str()?.into(),
            id: v["defaultModel"].as_str()?.into(),
        })
    }
}
pub enum Request {
    List,
    Select(Model),
    Levels(Option<Model>),
    Ask(Option<Model>, String, Option<String>),
}
pub enum Event {
    Models(Option<Model>, Vec<Model>),
    Selected(Model),
    Levels(String, Vec<String>),
    Started(Model),
    Text(String),
    Answer(String, Model),
    Error(String),
}
pub struct Job {
    pub events: Receiver<Event>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release)
    }
}
pub fn start(request: Request) -> Job {
    let home = gtk::glib::home_dir();
    let path = [home.join(".local/bin/pi"), home.join(".pi/agent/bin/pi")]
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or_else(|| "pi".into());
    launch(Command::new(path), request)
}
pub(crate) fn launch(mut cmd: Command, request: Request) -> Job {
    let (tx, events) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    thread::spawn(move || {
        let result = run(&mut cmd, request, &flag, &tx);
        let _ = tx.send(result.unwrap_or_else(|e| Event::Error(e.to_string())));
    });
    Job { events, cancel }
}

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn parse_model(v: &Value) -> Option<Model> {
    serde_json::from_value::<Model>(v.clone())
        .ok()
        .filter(|m| !m.id.is_empty() && m.id != "unknown" && !m.provider.is_empty())
}
fn run(
    cmd: &mut Command,
    request: Request,
    cancel: &AtomicBool,
    tx: &Sender<Event>,
) -> io::Result<Event> {
    let tmp = tempfile::tempdir()?;
    let mut child = Process(
        cmd.current_dir(tmp.path())
            .args([
                "--mode",
                "rpc",
                "--no-session",
                "--no-tools",
                "--no-extensions",
                "--no-mcp",
                "--no-skills",
                "--no-prompt-templates",
                "--no-context-files",
                "--no-approve",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| io::Error::other(format!("无法启动 Pi，请检查安装：{e}")))?,
    );
    let mut input = child.0.stdin.take().unwrap();
    let output = child.0.stdout.take().unwrap();
    let (lines, rx) = mpsc::sync_channel(64);
    thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            if lines.send(line).is_err() {
                break;
            }
        }
    });
    let mut write = |v: Value| writeln!(input, "{v}");
    let next = |timeout: u64| -> io::Result<Value> {
        let start = Instant::now();
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err(io::Error::other("已停止"));
            }
            match rx.recv_timeout(Duration::from_millis(80)) {
                Ok(line) => return Ok(serde_json::from_str(&line?)?),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::other(
                        "Pi 已退出，请检查安装、登录状态或模型配置",
                    ));
                }
                _ if start.elapsed().as_secs() > timeout => {
                    return Err(io::Error::other("Pi 响应超时，请重试"));
                }
                _ => {}
            }
        }
    };
    let mut rpc = |cmd: Value| -> io::Result<Value> {
        write(cmd.clone())?;
        loop {
            let v = next(20)?;
            if v["type"] == "response" && v["command"] == cmd["type"] {
                check(&v)?;
                return Ok(v["data"].clone());
            }
        }
    };
    let state = rpc(json!({"type":"get_state"}))?;
    let mut active = parse_model(&state["model"]);
    if matches!(request, Request::List) {
        let data = rpc(json!({"type":"get_available_models"}))?;
        let models: Vec<_> = data["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(parse_model)
            .collect();
        if models.is_empty() {
            return Err(io::Error::other(
                "Pi 没有可用模型，请先在 Pi 登录或配置模型",
            ));
        }
        return Ok(Event::Models(active, models));
    }
    if let Request::Select(m) | Request::Levels(Some(m)) | Request::Ask(Some(m), ..) = &request {
        let data = rpc(json!({"type":"set_model","provider":m.provider,"modelId":m.id}))?;
        active = parse_model(&data);
        if active.as_ref() != Some(m) {
            return Err(io::Error::other("Pi 未确认所选模型，请重新选择"));
        }
    }
    let mut model = active.ok_or_else(|| io::Error::other("Pi 未设置可用模型，请先在 Pi 登录"))?;
    if matches!(request, Request::Levels(_)) {
        let state = rpc(json!({"type":"get_state"}))?;
        let data = rpc(json!({"type":"get_available_thinking_levels"}))?;
        return Ok(Event::Levels(
            serde_json::from_value(state["thinkingLevel"].clone())?,
            serde_json::from_value(data["levels"].clone())?,
        ));
    }
    let Request::Ask(_, prompt, level) = request else {
        return Ok(Event::Selected(model));
    };
    if cancel.load(Ordering::Acquire) {
        return Err(io::Error::other("已停止"));
    }
    if let Some(level) = level {
        rpc(json!({"type":"set_thinking_level","level":level}))?;
        if rpc(json!({"type":"get_state"}))?["thinkingLevel"] != level {
            return Err(io::Error::other("当前模型不支持此思考强度，请重新选择"));
        }
    }
    let _ = tx.send(Event::Started(model.clone()));
    write(json!({"type":"prompt","message":prompt}))?;
    let mut answer = String::new();
    loop {
        let v = next(180)?;
        match v["type"].as_str() {
            Some("response") => {
                check(&v)?;
                if v["data"]["disposition"] == "handled" {
                    return Err(io::Error::other("Pi 未启动回答"));
                }
            }
            Some("message_update") if v["assistantMessageEvent"]["type"] == "text_delta" => {
                if let Some(text) = v["assistantMessageEvent"]["delta"].as_str() {
                    let _ = tx.send(Event::Text(text.to_owned()));
                }
            }
            Some("message_end") if v["message"]["role"] == "assistant" => {
                let msg = &v["message"];
                if matches!(
                    msg["stopReason"].as_str(),
                    Some("aborted" | "error" | "length")
                ) {
                    return Err(io::Error::other(
                        msg["errorMessage"]
                            .as_str()
                            .unwrap_or("回答中断，请缩短问题后重试")
                            .chars()
                            .take(240)
                            .collect::<String>(),
                    ));
                }
                if let Some(id) = msg["model"].as_str() {
                    model.id = id.into()
                }
                if let Some(p) = msg["provider"].as_str() {
                    model.provider = p.into()
                }
                answer = msg["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|c| c["type"] == "text")
                    .filter_map(|c| c["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
            }
            Some("agent_settled") => {
                if v["aborted"] == true || answer.trim().is_empty() {
                    return Err(io::Error::other("Pi 未返回完整回答，请重试"));
                }
                return Ok(Event::Answer(answer, model));
            }
            _ => {}
        }
    }
}
fn check(v: &Value) -> io::Result<()> {
    if v["success"] != true {
        return Err(io::Error::other(
            v["error"]
                .as_str()
                .unwrap_or("Pi 请求失败")
                .chars()
                .take(240)
                .collect::<String>(),
        ));
    }
    Ok(())
}
