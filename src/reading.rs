use super::*;

fn split_heading(s: &str) -> (String, &str) {
    let s = s.trim_start_matches('\n');
    let line = s.lines().next().unwrap_or_default();
    let raw = line.trim_start_matches('#');
    if (1..=6).contains(&(line.len() - raw.len())) && raw.starts_with(' ') && !raw.trim().is_empty()
    {
        return (
            raw.trim().trim_matches('*').into(),
            s[line.len()..].trim_start_matches(['\n', '\r']),
        );
    }
    if line.starts_with("**") && line.ends_with("**") && line.len() > 4 {
        return (
            line.trim_matches('*').into(),
            s[line.len()..].trim_start_matches(['\n', '\r']),
        );
    }
    (String::new(), s)
}

impl Ui {
    fn point(&self) -> (usize, f64) {
        let y = self.scroll.vadjustment().value();
        let rows = self.rows.borrow();
        for (i, w) in rows.iter().enumerate() {
            let top = w.compute_bounds(&self.page).map_or(0., |a| a.y() as f64);
            let h = f64::from(w.height().max(1));
            if top + h > y {
                return (i, ((y - top) / h).clamp(0., 1.));
            }
        }
        (rows.len().saturating_sub(1), 0.)
    }
    pub fn remember(&self) {
        if self.restoring.get() {
            return;
        }
        let Some(path) = self.doc.borrow().as_ref().map(|d| d.path.clone()) else {
            return;
        };
        let (index, fraction) = self.point();
        let p = Position {
            index,
            fraction,
            folded: self.folded.borrow().clone(),
        };
        self.cfg.borrow_mut().progress.insert(path, p);
    }
    pub fn restore_position(self: &App, focus: Option<usize>) {
        let rev = self.revision.get();
        let weak = Rc::downgrade(self);
        let pos = self
            .cfg
            .borrow()
            .file
            .as_ref()
            .and_then(|p| self.cfg.borrow().progress.get(p).cloned())
            .unwrap_or_default();
        let i = focus
            .unwrap_or(pos.index)
            .min(self.rows.borrow().len().saturating_sub(1));
        let frac = if focus.is_some() { 0. } else { pos.fraction };
        self.restoring.set(true);
        self.materialize(i, i);
        let frames = Cell::new(0);
        self.page.add_tick_callback(move |_, _| {
            let Some(u) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if rev != u.revision.get() {
                return glib::ControlFlow::Break;
            }
            frames.set(frames.get() + 1);
            let frames = frames.get();
            if frames > 1 {
                let pos = u
                    .rows
                    .borrow()
                    .get(i)
                    .map(|w| {
                        w.compute_bounds(&u.page)
                            .map_or(0., |a| a.y() as f64 + frac * a.height() as f64)
                    })
                    .unwrap_or(0.);
                u.scroll.vadjustment().set_value(pos);
            }
            if frames >= 4 {
                u.restoring.set(false);
                u.remember();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }
    pub fn rebuild(self: &App, focus: Option<usize>) {
        self.revision.set(self.revision.get() + 1);
        self.restoring.set(true);
        self.rows.borrow_mut().clear();
        clear(&self.page);
        let n = self.doc.borrow().as_ref().map_or(0, |d| d.blocks.len());
        self.count.set_text(&format!("{n} 个内容块"));
        if n == 0 {
            let empty = panel(Vertical, 16, "empty");
            empty.set_margin_top(135);
            empty.set_halign(Align::Center);
            let first = !self.cfg.borrow().root.is_dir();
            let heading = label(
                if first {
                    "选择本地文件夹"
                } else {
                    "粘贴第一条回答"
                },
                "title",
            );
            heading.set_halign(Align::Center);
            empty.append(&heading);
            let sub = label(
                if first {
                    "对话会以 Markdown 文件保存在这里，随时可以更换目录。"
                } else {
                    "复制 GPT 回答后按 Ctrl+V，内容会自动保存。"
                },
                "",
            );
            sub.set_wrap(true);
            sub.set_justify(gtk::Justification::Center);
            sub.set_halign(Align::Center);
            empty.append(&sub);
            let b = Button::with_label(if first {
                "选择文件夹…"
            } else {
                "从剪贴板粘贴"
            });
            b.set_halign(Align::Center);
            b.add_css_class("primary");
            on(&b, self, move |u| {
                if first {
                    u.choose(None)
                } else {
                    u.paste(false)
                }
            });
            empty.append(&b);
            self.page.append(&empty);
            self.restoring.set(false);
            return;
        }
        let mut rows = self.rows.borrow_mut();
        for _ in 0..n {
            let p = panel(Vertical, 0, "");
            p.set_height_request(190);
            self.page.append(&p);
            rows.push(p)
        }
        drop(rows);
        self.restore_position(focus)
    }
    // Keep section heights as placeholders when scrolling far away from an answer.
    pub fn materialize(self: &App, first: usize, last: usize) {
        let rows = self.rows.borrow();
        let n = rows.len();
        for (i, p) in rows.iter().enumerate() {
            if n <= 16 || (i >= first.saturating_sub(3) && i <= last + 5) {
                if p.first_child().is_none() {
                    p.set_height_request(-1);
                    p.append(&self.answer(i, n))
                }
            } else if p.first_child().is_some()
                && (i + 8 < first || i > last + 10)
                && p.height() > 0
            {
                let h = p.height();
                p.set_height_request(h);
                clear(p)
            }
        }
    }
    pub fn scrolled(self: &App) {
        if self.restoring.get() || self.rows.borrow().len() <= 16 {
            return;
        }
        let (first, _) = self.point();
        let a = self.scroll.vadjustment();
        let bottom = a.value() + a.page_size();
        let last = self
            .rows
            .borrow()
            .iter()
            .enumerate()
            .skip(first)
            .find(|(_, p)| {
                p.compute_bounds(&self.page)
                    .is_some_and(|a| a.y() as f64 > bottom)
            })
            .map_or(self.rows.borrow().len(), |(i, _)| i);
        self.materialize(first, last);
    }
    fn answer(self: &App, i: usize, n: usize) -> Panel {
        let doc = self.doc.borrow();
        let src = &doc.as_ref().unwrap().blocks[i];
        let (mut title, body) = split_heading(src);
        let folded = self.folded.borrow().contains(&i);
        let bare = title.is_empty();
        if bare {
            title = if folded {
                store::title(src)
            } else {
                format!("回答 {}", i + 1)
            }
        }
        let outer = panel(Vertical, 12, "answer");
        let header = panel(Horizontal, 2, "");
        outer.append(&header);
        let arrow = icon(
            if folded {
                "pan-end-symbolic"
            } else {
                "pan-down-symbolic"
            },
            "折叠或展开回答",
        );
        header.append(&arrow);
        let heading = Button::new();
        heading.add_css_class("heading");
        let l = label(&title, if bare { "quiet" } else { "title" });
        l.set_wrap(true);
        l.set_wrap_mode(pango::WrapMode::WordChar);
        l.set_hexpand(true);
        heading.set_child(Some(&l));
        heading.set_hexpand(true);
        header.append(&heading);
        for b in [&arrow, &heading] {
            on(b, self, move |u| {
                u.remember();
                let mut f = u.folded.borrow_mut();
                if f.contains(&i) {
                    f.retain(|v| *v != i)
                } else {
                    f.push(i)
                }
                drop(f);
                u.remember();
                u.rebuild(None)
            })
        }
        let actions = panel(Horizontal, 0, "actions");
        header.append(&actions);
        let copy = icon("edit-copy-symbolic", "复制这条回答的 Markdown");
        on(&copy, self, move |u| {
            if let Some(d) = u.doc.borrow().as_ref() {
                WidgetExt::clipboard(&u.win).set_text(&d.blocks[i]);
                u.status("已复制回答")
            }
        });
        actions.append(&copy);
        let edit = icon("document-edit-symbolic", "编辑回答");
        on(&edit, self, move |u| u.edit(i));
        actions.append(&edit);
        if n > 1 {
            for (symbol, hint, j) in [
                ("go-up-symbolic", "上移", i.checked_sub(1)),
                ("go-down-symbolic", "下移", (i + 1 < n).then_some(i + 1)),
            ] {
                if let Some(j) = j {
                    let b = icon(symbol, hint);
                    on(&b, self, move |u| u.reorder(i, Some(j)));
                    actions.append(&b)
                }
            }
        }
        let del = icon("edit-delete-symbolic", "删除回答");
        on(&del, self, move |u| u.remove(i));
        actions.append(&del);
        if !folded && !body.is_empty() {
            let content = render::body(
                body,
                self.style(),
                doc.as_ref().unwrap().path.parent().unwrap(),
            );
            content.set_margin_start(31);
            outer.append(&content)
        }
        outer
    }
    fn edit(self: &App, i: usize) {
        let initial = self.doc.borrow().as_ref().unwrap().blocks[i].clone();
        self.prompt(
            "编辑回答",
            "Markdown 源文",
            &initial,
            true,
            "保存",
            move |u, t| {
                let mut b = u.blocks();
                b[i] = store::normalize(&t);
                u.commit(b, None)
            },
        )
    }
    fn remove(self: &App, i: usize) {
        let alert = gtk::AlertDialog::builder()
            .message("删除这条回答？")
            .detail("将同时更新本地 Markdown 文件，其他回答会保留。")
            .buttons(["取消", "删除"])
            .cancel_button(0)
            .default_button(0)
            .modal(true)
            .build();
        let rev = self.revision.get();
        let w = Rc::downgrade(self);
        alert.choose(Some(&self.win), None::<&gio::Cancellable>, move |r| {
            if matches!(r, Ok(1))
                && let Some(u) = w.upgrade()
                && u.revision.get() == rev
            {
                u.reorder(i, None)
            }
        });
    }
    fn reorder(self: &App, i: usize, other: Option<usize>) {
        let mut b = self.blocks();
        let old = self.folded.borrow().clone();
        let mut f = old.clone();
        if let Some(j) = other {
            b.swap(i, j);
            for idx in &mut f {
                if *idx == i {
                    *idx = j
                } else if *idx == j {
                    *idx = i
                }
            }
        } else {
            b.remove(i);
            f.retain(|v| *v != i);
            for idx in &mut f {
                if *idx > i {
                    *idx -= 1
                }
            }
        }
        self.folded.replace(f);
        if let Err(e) = self.commit(b, Some(other.unwrap_or(i))) {
            self.folded.replace(old);
            self.remember();
            self.error(&e.to_string())
        }
    }
}
