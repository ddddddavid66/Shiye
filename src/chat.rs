use super::*;
use crate::{
    history::*,
    pi::{self, Event, Model, Request},
    select::Quote,
};
use std::time::Duration;
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum View {
    #[default]
    Closed,
    Chat(usize),
    Page,
    All,
    Review,
}
fn strength(level: &str) -> &str {
    match level {
        "off" => "关闭",
        "minimal" => "最低",
        "low" => "低",
        "medium" => "中",
        "high" => "高",
        "xhigh" => "极高",
        "max" => "最高",
        _ => level,
    }
}
pub struct Side {
    copy: Button,
    thinking: gtk::MenuButton,
    levels: Panel,
    streaming: Cell<bool>,
    queued: Cell<bool>,
    pub panel: Panel,
    pub collapsed: Cell<bool>,
    history: Button,
    heading: Label,
    back: Button,
    close: Button,
    tabs: Panel,
    choices: Vec<Button>,
    find: gtk::SearchEntry,
    scroll: gtk::ScrolledWindow,
    pub(crate) body: Panel,
    composer: Panel,
    quotes: Panel,
    input: gtk::TextView,
    placeholder: Label,
    clip: gtk::ScrolledWindow,
    model: gtk::MenuButton,
    menu: Panel,
    pop: gtk::Popover,
    send: Button,
    note: Label,
    live: Label,
    stop: Button,
    run: Panel,
    current: RefCell<Option<PathBuf>>,
    view: Cell<View>,
    previous: Cell<Option<usize>>,
    book: RefCell<Library>,
    path: PathBuf,
    loaded: Cell<bool>,
    dirty: Cell<bool>,
    pending: RefCell<Option<pi::Job>>,
    serial: Cell<u64>,
    updating: Cell<bool>,
}
fn wrap(s: &str, class: &str) -> Label {
    let l = label(s, class);
    l.set_wrap(true);
    l.set_wrap_mode(pango::WrapMode::WordChar);
    l.set_max_width_chars(22);
    l.set_hexpand(true);
    l
}
fn preview(s: &str) -> String {
    let mut v = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((end, _)) = v.char_indices().nth(100) {
        v.truncate(end);
        v.push('…')
    }
    v
}
impl Side {
    pub fn new(history: Button, config: &Path) -> Self {
        let path = config.with_file_name("side-chats.json");
        let book = RefCell::new(Library::default());
        let side = panel(Vertical, 8, "chat");
        side.set_width_request(350);
        side.set_hexpand(false);
        side.set_visible(false);
        let head = panel(Horizontal, 4, "chat-head");
        let heading = label("侧边聊天", "chat-title");
        flexible(&heading);
        let back = Button::with_label("记录");
        let close = icon("window-close-symbolic", "收起侧边聊天");
        head.append(&heading);
        let copy = icon("edit-copy-symbolic", "复制整段对话（Markdown）");
        head.append(&copy);
        head.append(&back);
        head.append(&close);
        side.append(&head);
        let tabs = panel(Horizontal, 5, "chat-tabs");
        let choices = ["本篇", "全部文件", "复习要点"]
            .into_iter()
            .map(|s| {
                let b = Button::with_label(s);
                tabs.append(&b);
                b
            })
            .collect();
        side.append(&tabs);
        let find = gtk::SearchEntry::new();
        find.set_placeholder_text(Some("搜索文件、引文或问答"));
        side.append(&find);
        let body = panel(Vertical, 12, "chat-body");
        let scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&body)
            .build();
        side.append(&scroll);
        let live = wrap("", "prose");
        live.set_selectable(true);
        let note = wrap("", "quiet");
        note.set_selectable(true);
        let stop = Button::with_label("停止");
        let run = panel(Horizontal, 5, "");
        run.append(&note);
        run.append(&stop);
        run.set_visible(false);
        side.append(&run);
        let composer = panel(Vertical, 6, "composer");
        let quotes = panel(Vertical, 4, "");
        let clip = gtk::ScrolledWindow::builder()
            .max_content_height(117)
            .propagate_natural_height(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&quotes)
            .build();
        clip.set_visible(false);
        composer.append(&clip);
        let input = gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            .accepts_tab(false)
            .build();
        input.set_tooltip_text(Some("Enter 发送，Shift+Enter 换行"));
        let area = gtk::ScrolledWindow::builder()
            .min_content_height(55)
            .max_content_height(145)
            .propagate_natural_height(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&input)
            .build();
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&area));
        let placeholder = label("输入问题…", "placeholder");
        placeholder.set_can_target(false);
        placeholder.set_halign(Align::Start);
        placeholder.set_valign(Align::Start);
        overlay.add_overlay(&placeholder);
        composer.append(&overlay);
        let foot = panel(Horizontal, 6, "");
        let model = gtk::MenuButton::builder()
            .always_show_arrow(true)
            .can_shrink(true)
            .tooltip_text("切换模型")
            .build();
        model.set_halign(Align::Start);
        model.set_hexpand(true);
        let pop = gtk::Popover::new();
        let menu = panel(Vertical, 2, "");
        let list = gtk::ScrolledWindow::builder()
            // With horizontal scrolling disabled GTK ignores min_content_width.
            .width_request(286)
            .max_content_height(390)
            .propagate_natural_height(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&menu)
            .build();
        pop.set_child(Some(&list));
        model.set_popover(Some(&pop));
        foot.append(&model);
        let thinking = gtk::MenuButton::builder()
            .label("思考")
            .always_show_arrow(true)
            .tooltip_text("思考强度 · 默认跟随 Pi")
            .build();
        let options = gtk::Popover::new();
        let levels = panel(Vertical, 2, "");
        options.set_child(Some(&levels));
        thinking.set_popover(Some(&options));
        foot.append(&thinking);
        let send = Button::with_label("发送");
        send.add_css_class("send");
        foot.append(&send);
        composer.append(&foot);
        side.append(&composer);
        Self {
            copy,
            thinking,
            levels,
            streaming: Cell::default(),
            queued: Cell::default(),
            panel: side,
            collapsed: Cell::default(),
            history,
            heading,
            back,
            close,
            tabs,
            choices,
            find,
            scroll,
            body,
            composer,
            quotes,
            input,
            placeholder,
            clip,
            model,
            menu,
            pop,
            send,
            note,
            live,
            stop,
            run,
            current: RefCell::default(),
            view: Cell::default(),
            previous: Cell::default(),
            book,
            path,
            loaded: Cell::new(false),
            dirty: Cell::default(),
            pending: RefCell::default(),
            serial: Cell::default(),
            updating: Cell::default(),
        }
    }
    fn set_model(&self, m: Option<&Model>) {
        self.model.set_label(m.map_or("选择模型", |m| &m.id));
        self.model
            .set_tooltip_text(Some(&m.map_or("选择模型".into(), |m| {
                format!("{} / {}", m.provider, m.id)
            })));
    }
    fn message(&self, text: &str) {
        self.note.set_text(text);
        self.stop.set_visible(self.pending.borrow().is_some());
        self.run.set_visible(!text.is_empty());
    }
    fn load(&self) -> bool {
        if self.loaded.get() {
            return true;
        }
        let Ok(book) = Library::load(&self.path) else {
            return false;
        };
        self.set_model(book.model.as_ref().or(Model::configured().as_ref()));
        self.thinking
            .set_label(book.thinking.as_deref().map_or("思考", strength));
        self.book.replace(book);
        self.loaded.set(true);
        true
    }
    fn save(&self) {
        if !self.loaded.get() || !self.dirty.get() {
            return;
        }
        let result = (|| -> io::Result<()> {
            fs::create_dir_all(self.path.parent().unwrap())?;
            store::atomic(
                &self.path,
                &serde_json::to_vec(&*self.book.borrow())?,
                false,
            )
        })();
        if let Err(e) = result {
            self.message(&format!("聊天未保存：{e}"))
        } else {
            self.dirty.set(false)
        }
    }
    fn changed(&self) {
        self.dirty.set(true);
        self.save()
    }
    fn busy(&self) -> bool {
        self.pending.borrow().is_some()
    }
    pub(crate) fn transcript(&self) -> String {
        let View::Chat(i) = self.view.get() else {
            return String::new();
        };
        let mut s = self.book.borrow().threads[i].markdown();
        if self.streaming.get() {
            s.push_str(&self.live.text())
        }
        s
    }
    fn unqueue_edit(&self) {
        if self.queued.replace(false) {
            self.send.set_label("追加");
            self.message("已修改，请重新点击追加");
        }
    }
    fn cancel(&self) {
        if self.streaming.replace(false)
            && let View::Chat(i) = self.view.get()
        {
            let mut book = self.book.borrow_mut();
            let t = &mut book.threads[i];
            let last = t.turns.last_mut().unwrap();
            last.answer = self.live.text().into();
            if last.answer.is_empty() && t.draft.is_empty() && t.quotes.is_empty() {
                let turn = t.turns.pop().unwrap();
                t.draft = turn.question;
                t.quotes = turn.quotes;
            }
            drop(book);
            self.changed();
        }
        self.queued.set(false);
        self.send.set_label("发送");
        self.thinking.set_sensitive(true);
        self.pending.take();
        self.serial.set(self.serial.get() + 1);

        self.close.set_tooltip_text(Some("收起侧边聊天"));

        self.send.set_sensitive(true);
        self.model.set_sensitive(true);
        self.message("");
    }
}
impl Ui {
    pub fn chat_setup(self: &App) {
        let c = &self.chat;
        on(&c.history, self, |u| {
            if u.chat.view.get() != View::Closed && !u.chat.panel.is_visible() {
                u.show_chat_panel(true);
                u.restore_position(None);
                if u.chat_active() {
                    u.chat_bottom()
                }
            } else if u.chat.panel.is_visible() {
                u.show_chat_panel(false);
                u.restore_position(None);
            } else {
                u.view(View::Page)
            }
        });
        on(&c.close, self, |u| u.view(View::Closed));
        on(&c.back, self, |u| {
            u.view(if u.chat_active() {
                View::Page
            } else {
                u.chat.previous.get().map_or(View::Page, View::Chat)
            })
        });
        for (b, v) in c.choices.iter().zip([View::Page, View::All, View::Review]) {
            on(b, self, move |u| u.view(v));
        }
        on(&c.copy, self, |u| {
            WidgetExt::clipboard(&u.win).set_text(&u.chat.transcript())
        });
        let w = Rc::downgrade(self);
        c.thinking.popover().unwrap().connect_show(move |_| {
            if let Some(u) = w.upgrade()
                && !u.chat.busy()
            {
                clear(&u.chat.levels);
                u.chat.levels.append(&label("正在读取思考强度…", "quiet"));
                let m = u
                    .chat
                    .book
                    .borrow()
                    .model
                    .clone()
                    .or_else(Model::configured);
                u.launch_pi(Request::Levels(m));
            }
        });
        on(&c.send, self, |u| u.send_chat());
        on(&c.stop, self, |u| {
            u.chat.cancel();
            u.draw_chat();
            u.chat.message("已停止，内容已保留")
        });
        let w = Rc::downgrade(self);
        c.find.connect_search_changed(move |_| {
            if let Some(u) = w.upgrade()
                && u.chat.view.get() == View::All
            {
                u.draw_chat()
            }
        });
        let w = Rc::downgrade(self);
        c.input.buffer().connect_changed(move |buf| {
            let Some(u) = w.upgrade() else { return };
            let c = &u.chat;
            c.placeholder.set_visible(buf.char_count() == 0);
            if c.updating.get() {
                return;
            }
            if let View::Chat(i) = c.view.get() {
                c.unqueue_edit();
                let (a, b) = buf.bounds();
                c.book.borrow_mut().threads[i].draft = buf.text(&a, &b, true).into();
                if !c.dirty.replace(true) {
                    let w = Rc::downgrade(&u);
                    glib::timeout_add_local_once(Duration::from_millis(450), move || {
                        if let Some(u) = w.upgrade() {
                            u.chat.save()
                        }
                    });
                }
            }
        });
        let key = gtk::EventControllerKey::new();
        let w = Rc::downgrade(self);
        key.connect_key_pressed(move |controller, key, _, mods| {
            if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
                && !mods.contains(gdk::ModifierType::SHIFT_MASK)
                && let Some(u) = w.upgrade()
            {
                // Let the input method commit a Chinese candidate before sending.
                if !controller
                    .current_event()
                    .is_some_and(|e| u.chat.input.im_context_filter_keypress(e))
                {
                    u.send_chat();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        key.set_propagation_phase(gtk::PropagationPhase::Capture);
        c.input.add_controller(key);
        let w = Rc::downgrade(self);
        c.pop.connect_show(move |_| {
            if let Some(u) = w.upgrade()
                && !u.chat.busy()
            {
                clear(&u.chat.menu);
                u.chat.menu.append(&label("正在读取模型…", "quiet"));
                u.launch_pi(Request::List);
            }
        });
    }
    pub fn editing_chat(&self) -> bool {
        self.chat.panel.is_visible()
            && gtk::prelude::GtkWindowExt::focus(&self.win)
                .is_some_and(|w| w.is_ancestor(&self.chat.panel))
    }
    pub fn close_chat(&self) {
        self.chat.cancel();
        self.chat.save()
    }
    pub fn chat_active(&self) -> bool {
        matches!(self.chat.view.get(), View::Chat(_))
    }
    pub fn sync_chat(self: &App) {
        let path = self.cfg.borrow().file.clone();
        if *self.chat.current.borrow() != path {
            self.chat.previous.set(None);
            self.chat.current.replace(path);
            if self.chat.view.get() != View::Closed {
                self.close_chat();
                self.chat.view.set(View::Closed);
                self.chat.panel.set_visible(false);
                self.chat.history.remove_css_class("active");
                self.chat.collapsed.set(false);
                self.show_side();
                self.draw_chat();
            }
        }
    }
    pub fn move_chats(&self, old: &Path, new: Option<&Path>) {
        let c = &self.chat;
        if c.current.borrow().as_deref() == Some(old) {
            c.current.replace(new.map(Path::to_owned));
        }
        if !c.load() {
            self.error("侧聊记录未能关联到新的路径");
            return;
        }
        let mut book = c.book.borrow_mut();
        let dest = new.map(Path::to_owned).unwrap_or_else(|| {
            self.config_path
                .with_file_name(format!("trashed-{}", glib::real_time()))
                .join(name(old))
        });
        let mut changed = false;
        for t in &mut book.threads {
            if t.path == old {
                t.path = dest.clone();
                changed = true
            }
        }
        if let Some(summary) = book.reviews.remove(old) {
            book.reviews.insert(dest.clone(), summary);
            changed = true
        }
        drop(book);
        if changed {
            c.changed();
            if c.dirty.get() {
                self.error("文件已移动，侧聊记录保存失败")
            }
        }
    }
    pub fn quote(self: &App, q: Quote, add: bool) {
        let c = &self.chat;
        let Some(path) = self.cfg.borrow().file.clone() else {
            return;
        };
        if !c.load() {
            self.error("无法读取侧聊文件，请先检查 side-chats.json");
            return;
        }
        if c.busy() && !c.panel.is_visible() {
            self.show_chat_panel(true);
            self.restore_position(None);
        }
        if c.busy() && !(add && c.streaming.get()) {
            c.message("请等待当前请求完成或点击停止");
            return;
        }
        let mut book = c.book.borrow_mut();
        let idx = if let (true, View::Chat(i)) = (add, c.view.get()) {
            c.unqueue_edit();
            book.threads[i].quotes.push(q);
            i
        } else {
            book.threads.push(Thread {
                path,
                turns: vec![],
                draft: String::new(),
                quotes: vec![q],
            });
            book.threads.len() - 1
        };
        drop(book);
        if c.streaming.get() {
            self.draw_chat();
            c.input.grab_focus();
        } else {
            self.view(View::Chat(idx));
        }
        c.changed();
    }
    fn view(self: &App, v: View) {
        let c = &self.chat;
        if v != View::Closed && !c.load() {
            self.error("无法读取侧聊文件，已保留原文件");
            return;
        }
        if c.busy() && v != View::Closed {
            c.message("正在生成，请等待完成或点击停止");
            return;
        }
        self.selection.hide();
        c.cancel();
        c.save();
        c.pop.popdown();
        c.thinking.popdown();
        if let View::Chat(i) = v {
            c.previous.set(Some(i))
        }
        if c.panel.is_visible() != (v != View::Closed) {
            self.show_chat_panel(v != View::Closed);
            self.restore_position(None);
        }
        c.view.set(v);
        self.draw_chat();
        if self.chat_active() {
            c.input.grab_focus();
            self.chat_bottom()
        } else {
            c.scroll.vadjustment().set_value(0.)
        }
    }
    // Switching panels only changes visibility. The conversation and its Pi job stay alive.
    pub(crate) fn show_chat_panel(self: &App, visible: bool) {
        self.remember();
        self.selection.hide();
        let c = &self.chat;
        c.collapsed.set(visible && self.win.width() < 1190);
        if visible {
            c.history.add_css_class("active");
            c.panel
                .set_width_request((self.win.width() / 3).clamp(302, 435));
        } else {
            c.history.remove_css_class("active");
            c.pop.popdown();
            c.thinking.popdown();
        }
        c.panel.set_visible(visible);
        self.show_side();
        self.show_outline();
    }
    fn chat_bottom(&self) {
        if !self.chat.panel.is_visible() {
            return;
        }
        let a = self.chat.scroll.vadjustment();
        let n = Cell::new(0);
        self.chat.scroll.add_tick_callback(move |_, _| {
            a.set_value(a.upper());
            n.set(n.get() + 1);
            if n.get() > 5 {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }
}
impl Ui {
    pub fn draw_chat(self: &App) {
        let c = &self.chat;
        let view = c.view.get();
        clear(&c.body);
        clear(&c.quotes);
        if view == View::Closed {
            return;
        }
        let chat = self.chat_active();
        c.heading
            .set_text(if chat { "侧边聊天" } else { "提问记录" });
        c.back.set_label(if chat { "记录" } else { "返回聊天" });
        c.back.set_visible(chat || c.previous.get().is_some());
        c.tabs.set_visible(!chat);
        c.find.set_visible(view == View::All);
        c.composer.set_visible(chat);
        c.copy.set_visible(chat);
        for (b, v) in c.choices.iter().zip([View::Page, View::All, View::Review]) {
            if v == view {
                b.add_css_class("active")
            } else {
                b.remove_css_class("active")
            }
        }
        let book = c.book.borrow();
        let cfg = self.cfg.borrow();
        let path = cfg.file.as_deref();
        let dir = path.and_then(Path::parent).unwrap_or(&cfg.root);
        let style = Style {
            size: (cfg.size - 1).max(14),
            theme: cfg.theme,
        };
        match view {
            View::Chat(i) => {
                let t = &book.threads[i];
                for (index, turn) in t.turns.iter().enumerate() {
                    for q in &turn.quotes {
                        let button = Button::new();
                        button.add_css_class("citation");
                        let sub = panel(Vertical, 3, "");
                        sub.append(&label(&format!("回答 {}　·　定位原文", q.block + 1), "ask"));
                        if q.text.contains('$')
                            && q.text.chars().count() < 145
                            && !q.text.contains(['\t', '\n'])
                        {
                            let content = render::body(&q.text, Style { size: 13, ..style }, dir);
                            content.set_can_target(false);
                            content.add_css_class("quiet");
                            sub.append(&content);
                        } else {
                            let l = wrap(&preview(&q.text), "quiet");
                            l.set_lines(3);
                            l.set_ellipsize(pango::EllipsizeMode::End);
                            sub.append(&l);
                        }
                        button.set_child(Some(&sub));
                        let q = q.clone();
                        on(&button, self, move |u| u.locate(&q));
                        c.body.append(&button);
                    }
                    let question = wrap(&turn.question, "chat-question");
                    question.set_selectable(true);
                    c.body.append(&question);
                    let active = c.streaming.get() && index + 1 == t.turns.len();
                    let meta = panel(Horizontal, 4, "");
                    let model_label = label(&turn.model.id, "quiet");
                    flexible(&model_label);
                    meta.append(&model_label);
                    if turn.interrupted && !active {
                        meta.append(&label("已中断", "quiet"));
                    }
                    let copy = icon("edit-copy-symbolic", "复制完整回答（Markdown）");
                    on(&copy, self, move |u| {
                        let c = &u.chat;
                        let book = c.book.borrow();
                        let turns = &book.threads[i].turns;
                        let text = if c.streaming.get() && index + 1 == turns.len() {
                            c.live.text().to_string()
                        } else {
                            turns[index].answer.clone()
                        };
                        WidgetExt::clipboard(&u.win).set_text(&text);
                    });
                    meta.append(&copy);
                    c.body.append(&meta);
                    if active {
                        c.body.append(&c.live);
                    } else {
                        c.body.append(&render::body(&turn.answer, style, dir));
                        c.body.append(&gtk::Separator::new(Horizontal));
                    }
                }
                if t.turns.is_empty() {
                    c.heading.set_text("新侧边聊天");
                    let hint = wrap("可以继续从正文添加引文，或直接输入问题。", "quiet");
                    c.body.append(&hint);
                }
                for (j, q) in t.quotes.iter().enumerate() {
                    let row = panel(Horizontal, 3, "chip");
                    let l = wrap(&preview(&q.text), "");
                    l.set_lines(2);
                    l.set_ellipsize(pango::EllipsizeMode::End);
                    l.set_tooltip_text(Some(&q.text));
                    row.append(&l);
                    let del = icon("window-close-symbolic", "移除引文");
                    row.append(&del);
                    on(&del, self, move |u| {
                        u.chat.unqueue_edit();
                        u.chat.book.borrow_mut().threads[i].quotes.remove(j);
                        u.chat.changed();
                        u.draw_chat();
                        u.chat.input.grab_focus();
                    });
                    c.quotes.append(&row)
                }
                c.clip.set_visible(!t.quotes.is_empty());
                c.placeholder.set_text(if c.streaming.get() {
                    "可追加问题，回答结束后发送…"
                } else if t.turns.is_empty() {
                    "输入问题…"
                } else {
                    "继续追问…"
                });
                c.placeholder.set_visible(t.draft.is_empty());
                c.updating.set(true);
                c.input.buffer().set_text(&t.draft);
                c.updating.set(false);
            }
            View::Page | View::All => {
                let key = if view == View::All {
                    c.find.text().trim().to_lowercase()
                } else {
                    String::new()
                };
                let mut n = 0;
                for (i, t) in book.threads.iter().enumerate().rev() {
                    if (if view == View::Page {
                        Some(t.path.as_path()) != path
                    } else {
                        !t.path.starts_with(&cfg.root)
                    }) || !t.matches(&key)
                    {
                        continue;
                    }
                    let b = Button::new();
                    let line = panel(Vertical, 5, "");
                    let l = wrap(&preview(&t.title()), "chat-question");
                    l.set_lines(2);
                    l.set_ellipsize(pango::EllipsizeMode::End);
                    line.append(&l);
                    if view == View::All {
                        line.append(&wrap(
                            &t.path
                                .strip_prefix(&cfg.root)
                                .unwrap_or(&t.path)
                                .to_string_lossy(),
                            "quiet",
                        ))
                    }
                    if let Some(q) = t
                        .turns
                        .first()
                        .and_then(|a| a.quotes.first())
                        .or(t.quotes.first())
                    {
                        let l = label(&preview(&q.text), "quiet");
                        flexible(&l);
                        line.append(&l)
                    }
                    b.set_child(Some(&line));
                    on(&b, self, move |u| u.open_chat(i));
                    c.body.append(&b);
                    n += 1;
                }
                if n == 0 {
                    c.body.append(&wrap(
                        if !key.is_empty() {
                            "没有匹配的提问。"
                        } else if path.is_none() && view == View::Page {
                            "打开一篇 Markdown 查看提问。"
                        } else {
                            "选中正文，点击「在侧边聊天中提问」。"
                        },
                        "quiet",
                    ))
                }
            }
            View::Review => {
                let review = path.and_then(|p| book.reviews.get(p));
                let update = Button::with_label(if review.is_some() {
                    "更新本篇复习要点"
                } else {
                    "生成本篇复习要点"
                });
                update.add_css_class("primary");
                on(&update, self, |u| u.review());
                c.body.append(&update);
                c.body
                    .append(&wrap("通过当前模型整理本篇已完成的问答和引文。", "quiet"));
                if let Some(review) = review {
                    c.body.append(&label(&review.model.id, "quiet"));
                    for (i, md) in &review.items {
                        let i = *i;
                        if let Some(t) = book.threads.get(i)
                            && Some(t.path.as_path()) == path
                        {
                            c.body.append(&render::body(md, style, dir));
                            let source = row_button("go-jump-symbolic", &preview(&t.title()));
                            source.add_css_class("ask");
                            on(&source, self, move |u| u.open_chat(i));
                            c.body.append(&source);
                            c.body.append(&gtk::Separator::new(Horizontal));
                        }
                    }
                }
            }
            View::Closed => {}
        }
    }
    fn open_chat(self: &App, i: usize) {
        let path = self.chat.book.borrow().threads[i].path.clone();
        if self.cfg.borrow().file.as_ref() != Some(&path) {
            if !path
                .canonicalize()
                .is_ok_and(|p| p.starts_with(&self.cfg.borrow().root))
            {
                self.chat.message("原文件已移动或不可用");
                return;
            }
            self.open(path.clone());
            if self.cfg.borrow().file.as_ref() != Some(&path) {
                return;
            }
        }
        self.view(View::Chat(i))
    }
    fn send_chat(self: &App) {
        let c = &self.chat;
        if c.streaming.get() {
            let ready = c.input.buffer().char_count() > 0;
            let queue = ready && !c.queued.get();
            c.queued.set(queue);
            c.send.set_label(if queue { "取消排队" } else { "追加" });
            c.message(if queue {
                "已排队，本轮结束后发送输入框中的内容"
            } else {
                "正在回答…"
            });
            return;
        }
        if c.busy() {
            return;
        }
        let View::Chat(i) = c.view.get() else { return };
        let book = c.book.borrow();
        let t = &book.threads[i];
        if t.draft.trim().is_empty() {
            c.message("请输入问题");
            return;
        }
        let prompt = t.prompt();
        drop(book);
        self.ask_pi(prompt)
    }
    fn review(self: &App) {
        let c = &self.chat;
        if c.busy() {
            return;
        }
        let prompt = self
            .cfg
            .borrow()
            .file
            .as_ref()
            .and_then(|p| c.book.borrow().review_prompt(p));
        if let Some(p) = prompt {
            self.ask_pi(p)
        } else {
            c.message("本篇还没有已完成的问答")
        }
    }
    fn ask_pi(self: &App, prompt: String) {
        let c = &self.chat;
        if prompt.len() > 1_000_000 {
            c.message("内容过长，请减少引文或新开侧聊");
            return;
        }
        c.save();
        if c.dirty.get() {
            return;
        }
        let model = c.book.borrow().model.clone().or_else(Model::configured);
        let thinking = c.book.borrow().thinking.clone();
        if let View::Chat(i) = c.view.get() {
            let mut book = c.book.borrow_mut();
            let t = &mut book.threads[i];
            t.turns.push(Turn {
                question: std::mem::take(&mut t.draft),
                quotes: std::mem::take(&mut t.quotes),
                model: model.clone().unwrap_or(Model {
                    provider: String::new(),
                    id: "Pi".into(),
                }),
                answer: String::new(),
                interrupted: true,
            });
            drop(book);
            c.streaming.set(true);
            c.changed();
            if c.dirty.get() {
                c.cancel();
                return;
            }
        }
        self.launch_pi(Request::Ask(model, prompt, thinking))
    }
    fn launch_pi(self: &App, request: Request) {
        let c = &self.chat;
        if c.busy() {
            return;
        }
        let levels = matches!(request, Request::Levels(_));
        let list = matches!(request, Request::List) || levels;
        c.thinking.set_sensitive(levels);
        c.model.set_sensitive(list && !levels);
        c.send.set_sensitive(c.streaming.get());
        let ask = matches!(request, Request::Ask(..));
        c.pending.replace(Some(pi::start(request)));
        if ask {
            c.live.set_text("");
            c.send.set_label("追加");
            c.close.set_tooltip_text(Some("停止生成并收起侧聊"));
            self.draw_chat();
            if c.streaming.get() && c.panel.is_visible() {
                c.input.grab_focus();
            }
            self.chat_bottom();
        }

        c.message(if levels {
            "正在读取思考强度…"
        } else if list {
            "正在读取模型…"
        } else if ask && c.view.get() == View::Review {
            "正在整理本篇问答…"
        } else if ask {
            "正在回答…"
        } else {
            "正在切换模型…"
        });
        let w = Rc::downgrade(self);
        let serial = c.serial.get();
        glib::timeout_add_local(Duration::from_millis(50), move || {
            let Some(u) = w.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let c = &u.chat;
            if serial != c.serial.get() {
                return glib::ControlFlow::Break;
            }
            let mut chunk = String::new();
            loop {
                let event = c.pending.borrow().as_ref().unwrap().events.try_recv();
                match event {
                    Ok(Event::Started(model)) => {
                        if let View::Chat(i) = c.view.get() {
                            c.book.borrow_mut().threads[i]
                                .turns
                                .last_mut()
                                .unwrap()
                                .model = model.clone();
                            c.set_model(Some(&model));
                        }
                    }
                    Ok(Event::Text(s)) => chunk.push_str(&s),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    v => {
                        let success = matches!(v, Ok(Event::Answer(..)));
                        let queued = success && c.queued.get();
                        if success {
                            c.streaming.set(false);
                        } else if !chunk.is_empty() {
                            c.live.set_text(&format!("{}{}", c.live.text(), chunk));
                        }
                        c.cancel();
                        u.pi_done(
                            v.unwrap_or_else(|_| Event::Error("Pi 连接已中断".into())),
                            list,
                            ask,
                        );
                        if queued && !c.dirty.get() && c.input.buffer().char_count() > 0 {
                            u.send_chat();
                        }
                        return glib::ControlFlow::Break;
                    }
                }
            }
            if !chunk.is_empty() && u.chat_active() {
                let a = c.scroll.vadjustment();
                let follow = a.upper() - a.page_size() - a.value() < 55.;
                let mut text = c.live.text().to_string();
                text.push_str(&chunk);
                c.live.set_text(&text);
                if follow {
                    u.chat_bottom()
                }
            }
            glib::ControlFlow::Continue
        });
    }
    fn pi_done(self: &App, event: Event, list: bool, ask: bool) {
        let c = &self.chat;
        match event {
            Event::Models(active, models) => {
                clear(&c.menu);
                let book = c.book.borrow();
                let selected = book.model.as_ref().or(active.as_ref());
                c.set_model(selected);
                for m in models {
                    let b = row_button(
                        if Some(&m) == selected {
                            "object-select-symbolic"
                        } else {
                            "go-next-symbolic"
                        },
                        &m.id,
                    );
                    b.set_tooltip_text(Some(&format!("{} / {}", m.provider, m.id)));
                    if Some(&m) == selected {
                        b.add_css_class("active")
                    }
                    on(&b, self, move |u| {
                        u.chat.pop.popdown();
                        u.launch_pi(Request::Select(m.clone()))
                    });
                    c.menu.append(&b)
                }
            }
            Event::Started(_) => {}
            Event::Levels(current, levels) => {
                clear(&c.levels);
                let selected = c.book.borrow().thinking.clone();
                for choice in std::iter::once(None).chain(levels.into_iter().map(Some)) {
                    let title = choice.as_deref().map_or_else(
                        || format!("跟随 Pi（{}）", strength(&current)),
                        |l| format!("{} · {}", strength(l), l),
                    );
                    let b = Button::with_label(&title);
                    if choice == selected {
                        b.add_css_class("active");
                    }
                    on(&b, self, move |u| {
                        let c = &u.chat;
                        c.thinking.popdown();
                        c.thinking
                            .set_label(choice.as_deref().map_or("思考", strength));
                        c.book.borrow_mut().thinking = choice.clone();
                        c.changed();
                    });
                    c.levels.append(&b);
                }
            }
            Event::Selected(m) => {
                if c.book.borrow().model.as_ref() != Some(&m) {
                    c.book.borrow_mut().thinking = None;
                    c.thinking.set_label("思考");
                }
                c.set_model(Some(&m));
                c.book.borrow_mut().model = Some(m);
                c.changed()
            }
            Event::Error(e) => {
                if list {
                    c.thinking.popdown();
                    c.pop.popdown()
                }
                if ask {
                    self.draw_chat()
                }
                c.message(&e)
            }
            Event::Answer(answer, model) => {
                let mut book = c.book.borrow_mut();
                match c.view.get() {
                    View::Chat(i) => {
                        let t = &mut book.threads[i];
                        let turn = t.turns.last_mut().unwrap();
                        turn.answer = answer;
                        turn.model = model;
                        turn.interrupted = false;
                    }
                    View::Review => {
                        let Some(path) = self.cfg.borrow().file.clone() else {
                            return;
                        };
                        let Some(items) = book.parse_review(&path, &answer) else {
                            drop(book);
                            self.draw_chat();
                            c.message("模型未按来源返回完整要点，请重试");
                            return;
                        };
                        book.reviews.insert(path, Review { items, model });
                    }
                    _ => return,
                }
                drop(book);
                c.changed();
                self.draw_chat();
                if self.chat_active() && c.panel.is_visible() {
                    c.input.grab_focus();
                    self.chat_bottom()
                } else {
                    c.scroll.vadjustment().set_value(0.)
                }
            }
            Event::Text(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::smoke::{snapshot, wait};
    fn finish(c: &Side) {
        for _ in 0..30 {
            wait();
            if !c.busy() {
                return;
            }
        }
        panic!("Pi timed out")
    }
    #[test]
    #[ignore = "Requires isolated X11, Pi and the loopback test provider"]
    fn side_chat() {
        assert_eq!(
            std::env::var("DISPLAY").unwrap(),
            std::env::var("SHIYE_ISOLATED_DISPLAY").unwrap()
        );
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        let shots = PathBuf::from(std::env::var_os("SHIYE_SHOTS").unwrap());
        assert_eq!(
            PathBuf::from(std::env::var_os("PI_CODING_AGENT_DIR").unwrap()),
            shots.join("pi")
        );
        assert_eq!(Model::configured().unwrap().provider, "shiye-local-test");
        gtk::init().unwrap();
        let app = gtk::Application::builder()
            .application_id("io.local.Shiye.ChatTest")
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gio::Cancellable>).unwrap();
        let path = root.join("动态规划.md");
        let src = r#"## 矩阵连乘

这份 PPT 一开始就讲矩阵连乘，对初学者来说有一定难度。我们先用一个简单的例子入门，再回到 PPT。

## 一、这一章到底在学什么？

| 页码 | 内容 | 需要掌握的知识 |
|---|---|---|
| 1～3 | 动态规划基本思想 | 为什么需要动态规划 |
| 4～15 | 矩阵连乘问题 | 如何划分子问题、寻找最小值 |
| 16～18 | 动态规划基本要素 | 最优子结构、重叠子问题、备忘录 |

## 二、从三个矩阵开始

若矩阵 $A$、$B$、$C$ 的尺寸分别为 $10 \times 30$、$30 \times 5$、$5 \times 60$，改变括号会影响哪些计算？

$$T = 10 \times 30 \times 5$$

其他段落保持私密。"#;
        fs::write(&path, src).unwrap();
        let config = root.join("preferences.json");
        let u = Ui::build(
            &app,
            Config {
                root: root.clone(),
                dir: root.clone(),
                file: Some(path.clone()),
                ..Default::default()
            },
            config.clone(),
        );
        wait();
        let c = &u.chat;
        let body = u.rows.borrow()[0]
            .first_child()
            .unwrap()
            .last_child()
            .unwrap();
        let first = body.first_child().unwrap().downcast::<Label>().unwrap();
        let xy = first.compute_bounds(&u.win).unwrap();
        fs::write(
            shots.join("drag"),
            format!("{} {}", xy.x() as i32 + 22, xy.y() as i32 + 22),
        )
        .unwrap();
        for _ in 0..12 {
            wait();
            if u.selection.bar.is_visible() {
                break;
            }
        }
        snapshot(&u, "selection.png");
        assert!(
            u.selection.bar.is_visible(),
            "Actual mouse drag did not open the two actions"
        );
        let ask = u
            .selection
            .bar
            .last_child()
            .unwrap()
            .downcast::<Button>()
            .unwrap();
        let add = u
            .selection
            .bar
            .first_child()
            .unwrap()
            .downcast::<Button>()
            .unwrap();
        ask.emit_clicked();
        wait();
        assert!(c.view.get() == View::Chat(0));
        assert!(!c.book.borrow().threads[0].quotes[0].text.is_empty());
        c.input.buffer().set_text("为什么改变括号会更快？");
        assert!(u.editing_chat());
        let choose = |w: &gtk::Widget| {
            let pos = w.compute_bounds(&u.page).unwrap();
            let p = gtk::graphene::Point::new(pos.x() + 4., pos.y() + 10.);
            u.selected(p, p);
            assert!(u.selection.bar.is_visible());
        };
        let formula = body
            .last_child()
            .unwrap()
            .prev_sibling()
            .unwrap()
            .first_child()
            .unwrap()
            .first_child()
            .unwrap();
        choose(&formula);
        add.emit_clicked();
        wait();
        assert_eq!(c.book.borrow().threads[0].quotes.len(), 2);
        assert!(c.book.borrow().threads[0].quotes[1].text.contains("times"));
        let math = formula
            .ancestor(gtk::ScrolledWindow::static_type())
            .unwrap()
            .prev_sibling()
            .unwrap()
            .downcast::<gtk::TextView>()
            .unwrap();
        let buf = math.buffer();
        buf.select_range(&buf.start_iter(), &buf.end_iter());
        choose(math.upcast_ref());
        add.emit_clicked();
        assert!(
            c.book.borrow().threads[0].quotes[2]
                .text
                .contains("10 \\times 30")
        );
        c.model.popup();
        finish(c);
        wait();
        assert!(c.menu.width() >= 250, "model menu collapsed");
        snapshot(&u, "models.png");
        assert_eq!(c.menu.observe_children().n_items(), 2, "{}", c.note.text());
        let b = c.menu.last_child().unwrap().downcast::<Button>().unwrap();
        let name = b
            .child()
            .unwrap()
            .last_child()
            .unwrap()
            .downcast::<Label>()
            .unwrap();
        assert!(!name.layout().is_ellipsized());
        b.emit_clicked();
        finish(c);
        assert_eq!(c.model.label().unwrap(), "model-b");
        c.input.grab_focus();
        wait();
        c.thinking.popup();
        finish(c);
        assert!(
            c.levels.observe_children().n_items() >= 2,
            "{}",
            c.note.text()
        );
        c.levels
            .last_child()
            .unwrap()
            .downcast::<Button>()
            .unwrap()
            .emit_clicked();
        assert!(c.book.borrow().thinking.is_some());
        wait();
        snapshot(&u, "draft.png");
        c.send.emit_clicked();
        finish(c);
        assert_eq!(
            c.book.borrow().threads[0].turns.len(),
            1,
            "{}",
            c.note.text()
        );
        assert_eq!(c.book.borrow().threads[0].turns[0].model.id, "model-b");
        assert!(c.book.borrow().threads[0].turns[0].answer.contains("27000"));
        wait();
        let last = c.body.last_child().unwrap().prev_sibling().unwrap();
        let answer = last.last_child().unwrap();
        answer.grab_focus();
        assert!(u.copy_key(gdk::Key::a) && u.copy_key(gdk::Key::c));
        let read = || {
            glib::MainContext::default()
                .block_on(WidgetExt::clipboard(&u.win).read_text_future())
                .unwrap()
                .unwrap()
        };
        assert!(read().contains("为什么改变括号") && read().contains("27000"));
        last.prev_sibling()
            .unwrap()
            .last_child()
            .unwrap()
            .downcast::<Button>()
            .unwrap()
            .emit_clicked();
        assert_eq!(read().as_str(), c.book.borrow().threads[0].turns[0].answer);
        c.input.buffer().set_text("保留这句草稿");
        first.select_region(0, 8);
        choose(first.upcast_ref());
        wait();
        let w = c
            .body
            .last_child()
            .unwrap()
            .prev_sibling()
            .unwrap()
            .last_child()
            .unwrap();
        let v = w.downcast_ref::<gtk::TextView>().unwrap();
        assert!(
            v.height() > 0,
            "Reply with inline math must have a visible height"
        );
        assert!(c.panel.width() < u.win.width() / 2);
        snapshot(&u, "conversation.png");
        ask.emit_clicked();
        wait();
        assert_eq!(c.book.borrow().threads.len(), 2);
        assert!(c.book.borrow().threads[1].draft.is_empty());
        c.input.buffer().set_text("取消测试");
        c.send.emit_clicked();
        wait();
        wait();
        c.stop.emit_clicked();
        assert_eq!(c.book.borrow().threads[1].draft, "取消测试");
        c.input.buffer().set_text("出错测试");
        c.send.emit_clicked();
        finish(c);
        assert!(c.book.borrow().threads[1].turns.is_empty());
        assert!(c.note.text().contains("模拟失败"), "{}", c.note.text());
        c.back.emit_clicked();
        wait();
        snapshot(&u, "records.png");
        u.open_chat(0);
        wait();
        assert_eq!(c.book.borrow().threads[0].draft, "保留这句草稿");
        c.input.buffer().set_text("再举一例");
        c.send.emit_clicked();
        finish(c);
        assert_eq!(
            c.book.borrow().threads[0].turns.len(),
            2,
            "{}",
            c.note.text()
        );
        u.view(View::Review);
        u.review();
        finish(c);
        assert!(
            c.book.borrow().reviews.contains_key(&path),
            "{}",
            c.note.text()
        );
        wait();
        snapshot(&u, "review.png");
        u.appearance(0, Some(2));
        u.open_chat(0);
        wait();
        snapshot(&u, "side-night.png");
        u.view(View::Closed);
        wait();
        assert!(u.sidebar.is_visible());
        assert_eq!(fs::read_to_string(&path).unwrap(), src);
        let book = Library::load(&c.path).unwrap();
        assert_eq!(book.threads[1].draft, "出错测试");
        assert_eq!(book.threads[0].turns.len(), 2);
        let second = root.join("别的笔记.md");
        fs::write(&second, "保持独立").unwrap();
        u.open(second);
        u.view(View::All);
        c.find.set_text("括号");
        wait();
        assert_eq!(c.body.observe_children().n_items(), 1);
        c.body
            .first_child()
            .unwrap()
            .downcast::<Button>()
            .unwrap()
            .emit_clicked();
        wait();
        assert_eq!(u.cfg.borrow().file.as_ref(), Some(&path));
        assert!(u.chat_active());
        let q = c.book.borrow().threads[0].turns[0].quotes[1].clone();
        u.locate(&q);
        wait();
        let active = u.rows.borrow()[0]
            .first_child()
            .unwrap()
            .last_child()
            .unwrap();
        let eq = active
            .last_child()
            .unwrap()
            .prev_sibling()
            .unwrap()
            .first_child()
            .unwrap()
            .first_child()
            .unwrap();
        assert!(eq.has_css_class("referenced"));
        let grid = active
            .first_child()
            .unwrap()
            .next_sibling()
            .unwrap()
            .next_sibling()
            .unwrap()
            .first_child()
            .unwrap()
            .first_child()
            .unwrap()
            .downcast::<gtk::Grid>()
            .unwrap();
        let a = grid
            .child_at(0, 1)
            .unwrap()
            .compute_bounds(&u.page)
            .unwrap();
        let b = grid
            .child_at(2, 2)
            .unwrap()
            .compute_bounds(&u.page)
            .unwrap();
        u.selected(
            gtk::graphene::Point::new(a.x() + 1., a.y() + 5.),
            gtk::graphene::Point::new(b.x() + b.width() - 2., b.y() + 6.),
        );
        add.emit_clicked();
        let text = c.book.borrow().threads[0]
            .quotes
            .first()
            .expect("table quote")
            .text
            .clone();
        assert!(
            text.contains("1～3\t动态规划基本思想\t为什么需要动态规划\n4～15\t矩阵连乘问题"),
            "{text}"
        );
        c.input.buffer().set_text("流式保留测试");
        c.send.emit_clicked();
        assert!(c.composer.is_visible() && c.input.is_editable());
        c.input.buffer().set_text("我的追问");
        c.send.emit_clicked();
        assert!(c.queued.get());
        c.input.buffer().set_text("未发送草稿");
        assert!(!c.queued.get());
        for _ in 0..25 {
            wait();
            if !c.live.text().is_empty() {
                break;
            }
        }
        assert!(
            !c.live.text().is_empty() && c.streaming.get(),
            "{}",
            c.note.text()
        );
        u.outline.toggle.emit_clicked();
        wait();
        assert!(u.outline.panel.is_visible() && !c.panel.is_visible());
        assert!(c.streaming.get() && c.busy());
        let other = root.join("其他文件.md");
        fs::write(&other, "# 示例").unwrap();
        let dest = root.join("新文件夹");
        fs::create_dir(&dest).unwrap();
        u.relocate(&other, &dest).unwrap();
        assert_eq!(c.current.borrow().as_ref(), Some(&path));
        c.history.emit_clicked();
        wait();
        assert!(!u.outline.panel.is_visible() && c.panel.is_visible());
        assert!(c.streaming.get() && c.busy());
        assert_eq!(c.book.borrow().threads[0].draft, "未发送草稿");
        c.stop.emit_clicked();
        let saved = Library::load(&c.path).unwrap();
        let t = &saved.threads[0];
        assert_eq!(t.draft, "未发送草稿");
        let partial = t.turns.last().unwrap();
        assert!(partial.interrupted && partial.answer.contains("结合律"));
        wait();
        snapshot(&u, "stopped.png");
        u.view(View::Closed);
        wait();
        let dir = root.join("移动");
        fs::create_dir(&dir).unwrap();
        u.relocate(&path, &dir).unwrap();
        wait();
        let moved = dir.join("动态规划.md");
        assert!(c.book.borrow().reviews.contains_key(&moved));
        assert_eq!(c.book.borrow().threads[0].path, moved);
        assert_eq!(fs::read_to_string(&moved).unwrap(), src);
        u.win.close()
    }
}
