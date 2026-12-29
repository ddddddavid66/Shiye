use super::*;
impl Ui {
    pub fn expand_current(&self) {
        let cfg = self.cfg.borrow();
        let mut dirs = self.expanded.borrow_mut();
        for d in cfg.dir.ancestors().take_while(|p| p.starts_with(&cfg.root)) {
            dirs.insert(d.into());
        }
    }
    pub fn refresh(self: &App) {
        self.workspace.clear();
        clear(&self.tree);
        let c = self.cfg.borrow();
        let root = c.root.clone();
        let dir = c.dir.clone();
        self.rootname.set_text(&name(&root));
        self.rootname
            .set_tooltip_text(Some(&root.to_string_lossy()));
        self.folder.set_text(&format!("{}  /", name(&dir)));
        if let Some(p) = &c.file {
            self.file.set_text(&name(p));
            self.file.set_tooltip_text(Some(&p.to_string_lossy()))
        } else {
            self.file.set_text("新对话");
            self.file.set_tooltip_text(None)
        }
        drop(c);
        if root.is_dir() {
            let home = row_button("user-home-symbolic", "主目录");
            self.workspace.register(&home, &root, true);
            on(&home, self, move |u| u.select_dir(root.clone()));
            self.tree.append(&home);
            let root = self.cfg.borrow().root.clone();
            self.list(&root, 0)
        }
    }
    fn list(self: &App, path: &Path, depth: i32) {
        let entries = match fs::read_dir(path) {
            Ok(d) => d,
            Err(e) => {
                self.error(&format!("无法读取文件夹：{e}"));
                return;
            }
        };
        let mut entries: Vec<_> = entries
            .flatten()
            .filter_map(|entry| {
                let ty = entry.file_type().ok()?;
                let p = entry.path();
                let n = name(&p);
                if n.starts_with('.')
                    || !(ty.is_dir() || ty.is_file() && p.extension()?.eq_ignore_ascii_case("md"))
                {
                    return None;
                }
                Some((!ty.is_dir(), n, p))
            })
            .collect();
        entries.sort();
        for (is_file, n, p) in entries {
            let open = self.expanded.borrow().contains(&p);
            let chosen = if is_file {
                self.cfg.borrow().file.as_ref() == Some(&p)
            } else {
                self.cfg.borrow().dir == p && self.doc.borrow().is_none()
            };
            let ico = match (is_file, chosen, open) {
                (true, true, _) => "user-bookmarks-symbolic",
                (true, _, _) => "text-x-generic-symbolic",
                (_, _, true) => "folder-open-symbolic",
                _ => "folder-symbolic",
            };
            let b = row_button(
                ico,
                if is_file {
                    n.get(..n.len() - 3).unwrap_or(&n)
                } else {
                    &n
                },
            );
            if chosen {
                b.add_css_class("active")
            }
            b.set_margin_start((depth * 14).min(84));
            self.workspace.register(&b, &p, !is_file);
            let dest = p.clone();
            on(&b, self, move |u| {
                if is_file {
                    u.open(dest.clone())
                } else {
                    let mut dirs = u.expanded.borrow_mut();
                    if !dirs.insert(dest.clone()) {
                        dirs.remove(&dest);
                    }
                    drop(dirs);
                    u.select_dir(dest.clone())
                }
            });
            self.tree.append(&b);
            if !is_file && open {
                self.list(&p, depth + 1)
            }
        }
    }
    fn select_dir(self: &App, p: PathBuf) {
        self.remember();
        {
            let mut c = self.cfg.borrow_mut();
            c.dir = p;
            c.file = None
        }
        self.doc.replace(None);
        self.folded.borrow_mut().clear();
        self.refresh();
        self.rebuild(None);
        self.status("已选择文件夹");
        self.save()
    }
    pub fn choose(self: &App, pending: Option<String>) {
        let dialog = gtk::FileDialog::builder()
            .title("选择保存对话的本地文件夹")
            .accept_label("选择此文件夹")
            .build();
        let weak = Rc::downgrade(self);
        dialog.select_folder(Some(&self.win), None::<&gio::Cancellable>, move |r| {
            if let Some(u) = weak.upgrade()
                && let Ok(file) = r
                && let Some(root) = file.path().and_then(|p| p.canonicalize().ok())
            {
                u.remember();
                u.cfg.borrow_mut().root = root.clone();
                u.expanded.borrow_mut().clear();
                u.select_dir(root);
                if let Some(text) = pending {
                    u.insert(text, true)
                }
            }
        })
    }
    pub fn open(self: &App, path: PathBuf) {
        self.remember();
        match Document::open(path.clone()) {
            Ok(doc) => {
                let mut c = self.cfg.borrow_mut();
                c.file = Some(path.clone());
                c.dir = path.parent().unwrap().into();
                self.folded.replace(
                    c.progress
                        .get(&path)
                        .map(|p| p.folded.clone())
                        .unwrap_or_default(),
                );
                drop(c);
                self.doc.replace(Some(doc));
                self.viewport.sections.borrow_mut().clear();
                self.expand_current();
                self.refresh();
                self.rebuild(None);
                self.status("已保存到本地");
                self.save()
            }
            Err(e) => {
                if self.doc.borrow().is_none() {
                    self.cfg.borrow_mut().file = None;
                    self.refresh();
                    self.rebuild(None)
                }
                self.error(&format!("无法打开文件：{e}"))
            }
        }
    }
    pub fn paste(self: &App, new: bool) {
        let w = Rc::downgrade(self);
        let rev = self.revision.get();
        let cb = WidgetExt::clipboard(&self.win);
        glib::spawn_future_local(async move {
            let result = crate::clipboard::read(cb).await;
            if let Some(u) = w.upgrade() {
                if rev != u.revision.get() {
                    u.error("当前页面已变化，请再次粘贴");
                    return;
                }
                match result {
                    Some(s) if !s.trim().is_empty() => u.insert(store::normalize(&s), new),
                    _ => u.error("剪贴板中没有可粘贴的文字"),
                }
            }
        });
    }
    pub fn insert(self: &App, text: String, new: bool) {
        if text.trim().is_empty() {
            self.error("没有可保存的文字");
            return;
        }
        self.remember();
        let dir = self.cfg.borrow().dir.clone();
        if !dir.is_dir() {
            self.choose(Some(text));
            return;
        }
        if new || self.doc.borrow().is_none() {
            match Document::new(&dir, text.clone()) {
                Ok(doc) => {
                    self.cfg.borrow_mut().progress.remove(&doc.path);
                    self.open(doc.path)
                }
                Err(e) => self.recover(text, true, e),
            }
        } else {
            let mut blocks = self.blocks();
            blocks.push(text.clone());
            let i = blocks.len() - 1;
            if let Err(e) = self.commit(blocks, Some(i)) {
                self.recover(text, false, e)
            }
        }
    }
    pub fn blocks(&self) -> Vec<String> {
        self.doc
            .borrow()
            .as_ref()
            .map(|d| d.blocks.clone())
            .unwrap_or_default()
    }
    pub fn commit(self: &App, blocks: Vec<String>, focus: Option<usize>) -> io::Result<()> {
        self.remember();
        let mut doc = self.doc.borrow_mut();
        let d = doc.as_mut().ok_or(io::Error::other("请先打开文件"))?;
        d.commit(blocks)?;
        self.viewport.sections.borrow_mut().clear();
        drop(doc);
        self.rebuild(focus);
        self.status("已保存到本地");
        self.save();
        Ok(())
    }
    fn recover(self: &App, text: String, new: bool, e: io::Error) {
        self.error("粘贴未保存");
        self.prompt(
            "内容未保存",
            &format!("{e}。可复制以下原文，或选择其他文件夹另存。"),
            &text,
            true,
            "重试",
            move |u, t| {
                u.insert(t, new);
                Ok(())
            },
        )
    }
    pub fn prompt(
        self: &App,
        title: &str,
        desc: &str,
        initial: &str,
        multi: bool,
        accept: &str,
        f: impl Fn(&App, String) -> io::Result<()> + 'static,
    ) {
        let win = gtk::Window::builder()
            .transient_for(&self.win)
            .modal(true)
            .destroy_with_parent(true)
            .title(title)
            .default_width(if multi { 660 } else { 390 })
            .default_height(if multi { 465 } else { 140 })
            .build();
        let box_ = panel(Vertical, 12, "dialog-area");
        let inner = panel(Vertical, 12, "");
        inner.set_margin_top(16);
        inner.set_margin_bottom(16);
        inner.set_margin_start(16);
        inner.set_margin_end(16);
        box_.append(&inner);
        win.set_child(Some(&box_));
        let note = label(desc, "");
        note.set_wrap(true);
        note.set_wrap_mode(pango::WrapMode::WordChar);
        inner.append(&note);
        let entry = gtk::Entry::new();
        let view = gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            .left_margin(12)
            .right_margin(12)
            .top_margin(10)
            .bottom_margin(10)
            .build();
        let buf = view.buffer();
        if multi {
            buf.set_text(initial);
            let scroll = gtk::ScrolledWindow::builder()
                .vexpand(true)
                .child(&view)
                .build();
            inner.append(&scroll)
        } else {
            entry.set_text(initial);
            entry.set_activates_default(true);
            inner.append(&entry)
        }
        let buttons = panel(Horizontal, 8, "");
        buttons.set_halign(Align::End);
        inner.append(&buttons);
        let cancel = Button::with_label("取消");
        buttons.append(&cancel);
        if multi {
            let other = Button::with_label("另存为新文件…");
            buttons.append(&other);
            let buffer = buf.clone();
            let dialog = win.downgrade();
            let note_copy = note.clone();
            on(&other, self, move |u| {
                let text = buffer
                    .text(&buffer.start_iter(), &buffer.end_iter(), true)
                    .to_string();
                if text.trim().is_empty() {
                    return;
                }
                let Some(parent) = dialog.upgrade() else {
                    return;
                };
                let label = note_copy.clone();
                let initial = u.cfg.borrow().dir.clone();
                let picker = gtk::FileDialog::builder()
                    .title("选择另存目录")
                    .accept_label("另存到这里")
                    .build();
                if initial.is_dir() {
                    picker.set_initial_folder(Some(&gio::File::for_path(initial)))
                }
                let weak = Rc::downgrade(u);
                let owner = parent.downgrade();
                picker.select_folder(Some(&parent), None::<&gio::Cancellable>, move |result| {
                    let (Some(app), Some(w), Ok(folder)) =
                        (weak.upgrade(), owner.upgrade(), result)
                    else {
                        return;
                    };
                    let Some(dir) = folder.path() else {
                        label.set_text("请选择本地目录");
                        return;
                    };
                    match Document::new(&dir, store::normalize(&text)) {
                        Ok(doc) => {
                            w.close();
                            if doc.path.starts_with(&app.cfg.borrow().root)
                                && !app.cfg.borrow().root.as_os_str().is_empty()
                            {
                                app.open(doc.path)
                            } else {
                                app.status(&format!("已另存到 {}", doc.path.display()))
                            }
                        }
                        Err(e) => label.set_text(&format!("另存失败：{e}")),
                    }
                });
            });
        }
        let ok = Button::with_label(accept);
        ok.add_css_class("primary");
        buttons.append(&ok);
        win.set_default_widget(Some(&ok));
        let weak = win.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.close()
            }
        });
        let weak = win.downgrade();
        on(&ok, self, move |u| {
            let t = if multi {
                buf.text(&buf.start_iter(), &buf.end_iter(), true)
                    .to_string()
            } else {
                entry.text().trim().to_owned()
            };
            if t.trim().is_empty() {
                note.set_text("内容不能为空");
                return;
            }
            match f(u, t) {
                Ok(()) => {
                    if let Some(w) = weak.upgrade() {
                        w.close()
                    }
                }
                Err(e) => note.set_text(&format!("未保存：{e}")),
            }
        });
        win.present();
    }
    pub fn mkdir(self: &App) {
        let dir = self.cfg.borrow().dir.clone();
        if !dir.is_dir() {
            self.choose(None);
            return;
        }
        self.prompt(
            "新建文件夹",
            &format!("保存位置：{}", dir.display()),
            "",
            false,
            "创建",
            move |u, t| {
                if t == "." || t == ".." || t.contains('/') {
                    return Err(io::Error::other("请输入单个文件夹名称"));
                }
                let dest = dir.join(store::filename(&t));
                fs::create_dir(&dest)?;
                u.expanded.borrow_mut().insert(dir.clone());
                u.expanded.borrow_mut().insert(dest.clone());
                u.select_dir(dest);
                Ok(())
            },
        )
    }
    pub fn rename(self: &App, path: PathBuf) {
        let stem = path.file_stem().unwrap().to_string_lossy();
        let src = path.clone();
        self.prompt(
            "重命名对话",
            &format!("重命名「{}」，保留文件扩展名", name(&path)),
            &stem,
            false,
            "重命名",
            move |u, t| {
                if src.file_stem().is_some_and(|v| v == t.as_str()) {
                    return Ok(());
                }
                let stem = Path::new(&t);
                let title = if stem
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("md"))
                {
                    &t[..t.len() - 3]
                } else {
                    &t
                };
                let dest = src.with_file_name(format!(
                    "{}.{}",
                    store::filename(title),
                    src.extension().unwrap().to_string_lossy()
                ));
                u.move_to(&src, dest)
            },
        )
    }
    pub fn move_file(self: &App, path: PathBuf) {
        let root = self.cfg.borrow().root.clone();
        let dialog = gtk::FileDialog::builder()
            .title(format!("将「{}」移到文件夹", name(&path)))
            .initial_folder(&gio::File::for_path(&root))
            .accept_label("移到这里")
            .build();
        let w = Rc::downgrade(self);
        dialog.select_folder(Some(&self.win), None::<&gio::Cancellable>, move |r| {
            let (Some(u), Ok(folder)) = (w.upgrade(), r) else {
                return;
            };
            let Some(dest) = folder.path().and_then(|p| p.canonicalize().ok()) else {
                u.error("请选择本地文件夹");
                return;
            };
            if let Err(e) = u.relocate(&path, &dest) {
                u.error(&format!("未移动：{e}"))
            }
        });
    }
    pub(crate) fn relocate(self: &App, path: &Path, dir: &Path) -> io::Result<()> {
        self.move_to(path, dir.join(path.file_name().unwrap()))
    }
    fn check_source(&self, path: &Path) -> io::Result<bool> {
        let cfg = self.cfg.borrow();
        if !path.is_file()
            || !path.starts_with(&cfg.root)
            || path.canonicalize()? != path
            || !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        {
            return Err(io::Error::other("文件已移动或不在当前资料目录内"));
        }
        let active = cfg.file.as_deref() == Some(path);
        if active {
            self.doc
                .borrow()
                .as_ref()
                .ok_or(io::Error::other("文件已关闭"))?
                .check()?;
        }
        Ok(active)
    }
    fn move_to(self: &App, path: &Path, new: PathBuf) -> io::Result<()> {
        let active = self.check_source(path)?;
        let dir = new.parent().unwrap();
        if !dir.is_dir() || !dir.starts_with(&self.cfg.borrow().root) || dir.canonicalize()? != dir
        {
            return Err(io::Error::other("请选择当前资料目录内的文件夹"));
        }
        if new == path {
            return Ok(());
        }
        if new.try_exists()? || new.is_symlink() {
            return Err(io::Error::other("目标文件夹已有同名文件，未覆盖"));
        }
        if active {
            self.remember()
        }
        gio::File::for_path(path)
            .move_(
                &gio::File::for_path(&new),
                gio::FileCopyFlags::NONE,
                None::<&gio::Cancellable>,
                None,
            )
            .map_err(io::Error::other)?;
        let mut c = self.cfg.borrow_mut();
        c.progress.remove(&new);
        if let Some(pos) = c.progress.remove(path) {
            c.progress.insert(new.clone(), pos);
        }
        if active {
            c.file = Some(new.clone());
            c.dir = dir.into();
            self.doc.borrow_mut().as_mut().unwrap().path = new.clone();
        }
        drop(c);
        self.status(&format!("已保存到 {}", new.display()));
        self.move_chats(path, Some(&new));
        self.expanded.borrow_mut().extend(
            dir.ancestors()
                .take_while(|a| a.starts_with(&self.cfg.borrow().root))
                .map(Path::to_owned),
        );
        self.refresh();
        // Relative Markdown links now resolve against a different directory.
        if active && path.parent() != Some(dir) {
            self.rebuild(None);
        }
        self.save();
        Ok(())
    }
    pub fn trash(self: &App, path: PathBuf) {
        let alert = gtk::AlertDialog::builder()
            .message(format!("将「{}」移到回收站？", name(&path)))
            .detail("此操作会移动整个本地 Markdown 文件。")
            .buttons(["取消", "移到回收站"])
            .cancel_button(0)
            .default_button(0)
            .modal(true)
            .build();
        let weak = Rc::downgrade(self);
        alert.choose(Some(&self.win), None::<&gio::Cancellable>, move |r| {
            if matches!(r, Ok(1))
                && let Some(u) = weak.upgrade()
                && let Err(e) = u.trash_file(&path)
            {
                u.error(&format!("未删除：{e}"));
            }
        })
    }
    pub(crate) fn trash_file(self: &App, path: &Path) -> io::Result<()> {
        let active = self.check_source(path)?;
        gio::File::for_path(path)
            .trash(None::<&gio::Cancellable>)
            .map_err(|e| {
                if e.matches(gio::IOErrorEnum::NotSupported) {
                    io::Error::other("此位置不支持系统回收站，原文件已保留")
                } else {
                    io::Error::other(e)
                }
            })?;
        self.cfg.borrow_mut().progress.remove(path);
        if active {
            self.doc.replace(None);
            self.select_dir(path.parent().unwrap().into());
        } else {
            self.refresh();
            self.save();
        }
        self.status("已移到回收站");
        self.move_chats(path, None);
        Ok(())
    }
}
