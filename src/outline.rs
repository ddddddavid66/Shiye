use super::*;
use pulldown_cmark::{Event, Parser, Tag, TagEnd};

struct Heading {
    block: usize,
    header: bool,
    segment: usize,
    level: u8,
    text: String,
}
// Keep the navigation labels textual. Do not rasterize equations in unloaded blocks.
fn math_label(src: &str) -> String {
    let s = src.trim();
    for (cmd, mark) in [
        (r"\hat", '\u{302}'),
        (r"\bar", '\u{304}'),
        (r"\vec", '\u{20d7}'),
        (r"\dot", '\u{307}'),
    ] {
        if let Some(arg) = s.strip_prefix(cmd).filter(|v| v.starts_with([' ', '{'])) {
            let arg = arg.trim();
            let arg = arg
                .strip_prefix('{')
                .and_then(|v| v.strip_suffix('}'))
                .unwrap_or(arg);
            if arg.chars().count() == 1 {
                return format!("{arg}{mark}");
            }
        }
    }
    s.into()
}

fn inline(text: &mut String, e: Event<'_>) {
    match e {
        Event::Text(t) | Event::Code(t) => text.push_str(&t),
        Event::InlineMath(t) | Event::DisplayMath(t) => text.push_str(&math_label(&t)),
        Event::SoftBreak | Event::HardBreak => text.push(' '),
        _ => {}
    }
}

fn headings(blocks: &[String], sections: &[viewport::Section]) -> Vec<Heading> {
    let mut all = vec![];
    for (block, src) in blocks.iter().enumerate() {
        let (title, _) = reading::split_heading(src);
        if !title.is_empty() {
            let level = src
                .trim_start()
                .bytes()
                .take_while(|c| *c == b'#')
                .count()
                .max(1) as u8;
            let (line, opts) =
                render::markdown(src.trim_start().lines().next().unwrap_or_default());
            let mut plain = String::new();
            for e in Parser::new_ext(&line, opts) {
                inline(&mut plain, e)
            }
            all.push(Heading {
                block,
                header: true,
                segment: 0,
                level,
                text: if plain.is_empty() { title } else { plain },
            });
        }
        let mut title = None;
        let sec = &sections[block];
        for (idx, e) in sec.events.iter().enumerate() {
            match e {
                Event::Start(Tag::Heading { level, .. }) => {
                    title = Some(Heading {
                        block,
                        header: false,
                        segment: sec.pieces.partition_point(|p| p.events.end <= idx),
                        level: *level as u8,
                        text: String::new(),
                    })
                }
                Event::End(TagEnd::Heading(_)) => {
                    if let Some(mut h) = title.take() {
                        h.text = h.text.split_whitespace().collect::<Vec<_>>().join(" ");
                        if h.text.is_empty() {
                            h.text = "无标题".into()
                        }
                        all.push(h);
                    }
                }
                event => {
                    if let Some(h) = &mut title {
                        inline(&mut h.text, event.clone())
                    }
                }
            }
        }
    }
    all
}

struct Entry {
    block: usize,
    header: bool,
    segment: usize,
    anchor: glib::WeakRef<gtk::Widget>,
    button: Button,
}
pub struct Outline {
    pub toggle: Button,
    pub panel: Panel,
    grip: Panel,
    list: Panel,
    scroll: gtk::ScrolledWindow,
    entries: RefCell<Vec<Entry>>,
    active: Cell<Option<usize>>,
}
impl Outline {
    pub fn new() -> Self {
        let toggle = Button::with_label("大纲");
        toggle.set_tooltip_text(Some("显示或收起本篇大纲"));
        let rail = panel(Horizontal, 0, "outline");
        rail.set_hexpand(false);
        let grip = panel(Vertical, 0, "grip");
        grip.set_width_request(11);
        grip.set_cursor_from_name(Some("ew-resize"));
        grip.set_tooltip_text(Some("左右拖动调宽，拖到最右侧收起"));
        let mark = panel(Vertical, 0, "");
        mark.set_size_request(4, 36);
        mark.set_vexpand(true);
        mark.set_valign(Align::Center);
        mark.set_halign(Align::Center);
        grip.append(&mark);
        rail.append(&grip);
        let list = panel(Vertical, 3, "");
        list.set_margin_start(6);
        list.set_margin_end(12);
        list.set_margin_top(20);
        list.set_margin_bottom(20);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vexpand(true)
            .child(&list)
            .build();
        rail.append(&scroll);
        Self {
            toggle,
            panel: rail,
            grip,
            list,
            scroll,
            entries: RefCell::default(),
            active: Cell::default(),
        }
    }
    pub fn segment(&self, k: usize) -> Option<usize> {
        self.entries
            .borrow()
            .get(k)
            .filter(|e| !e.header)
            .map(|e| e.segment)
    }
    pub fn attach(&self, block: usize, segment: usize, content: &Panel) {
        let entries = self.entries.borrow();
        let start = entries.partition_point(|e| e.block < block);
        let mut matches = entries[start..]
            .iter()
            .take_while(|e| e.block == block)
            .filter(|e| !e.header && e.segment == segment);
        let mut child = content.first_child();
        while let Some(w) = child {
            if w.has_css_class("section-heading")
                && let Some(entry) = matches.next()
            {
                entry.anchor.set(Some(&w));
            }
            child = w.next_sibling();
        }
    }
    pub fn top(&self, k: usize, page: &Panel) -> Option<f64> {
        let anchor = self.entries.borrow().get(k)?.anchor.upgrade()?;
        Some(f64::from(anchor.compute_bounds(page)?.y()))
    }
    pub fn activate(&self, index: Option<usize>) {
        let old = self.active.replace(index);

        let entries = self.entries.borrow();
        if old != index
            && let Some(e) = old.and_then(|k| entries.get(k))
        {
            e.button.remove_css_class("active")
        }
        if let Some(e) = index.and_then(|k| entries.get(k)) {
            e.button.add_css_class("active");
            if let Some(r) = e.button.compute_bounds(&self.list) {
                let top = f64::from(r.y()) + f64::from(self.list.margin_top());
                self.scroll
                    .vadjustment()
                    .clamp_page(top, top + f64::from(r.height()));
            }
        }
    }
}
impl Ui {
    pub fn setup_outline(self: &App) {
        on(&self.outline.toggle, self, |u| {
            if u.chat.panel.is_visible() {
                u.show_chat_panel(false);
                u.cfg.borrow_mut().outline = true;
            } else {
                u.remember();
                let mut c = u.cfg.borrow_mut();
                c.outline = !c.outline;
            }
            u.show_outline();
            u.restore_position(None);
            u.save();
        });
        let drag = gtk::GestureDrag::new();
        let origin = Rc::new(Cell::new((0., 0)));
        let start = origin.clone();
        let w = Rc::downgrade(self);
        drag.connect_drag_begin(move |g, _, _| {
            if let Some(u) = w.upgrade()
                && let Some((x, _)) = g.current_event().and_then(|ev| ev.position())
            {
                u.remember();
                start.set((x, u.outline.panel.width()));
            }
        });
        let width = move |g: &gtk::GestureDrag, dx: f64| {
            let (x, w) = origin.get();
            let delta = g
                .current_event()
                .and_then(|ev| ev.position())
                .map_or(dx, |p| p.0 - x);
            w - delta.round() as i32
        };
        let resize = width.clone();
        let w = Rc::downgrade(self);
        drag.connect_drag_update(move |g, dx, _| {
            if let Some(u) = w.upgrade() {
                let n = resize(g, dx).clamp(11, u.max_outline());
                u.outline.scroll.set_opacity(if n < 120 { 0. } else { 1. });
                u.outline.scroll.set_width_request(n - 11);
            }
        });
        let w = Rc::downgrade(self);
        drag.connect_drag_end(move |g, dx, _| {
            if let Some(u) = w.upgrade() {
                let n = width(g, dx);
                let mut c = u.cfg.borrow_mut();
                if n < 55 {
                    c.outline = false
                } else {
                    c.outline_width = n.clamp(150, u.max_outline());
                }
                drop(c);
                u.show_outline();
                u.restore_position(None);
                u.save();
            }
        });
        self.outline.grip.add_controller(drag);
    }
    fn max_outline(&self) -> i32 {
        let w = self.win.width();
        if w <= 0 { 420 } else { (w / 3).clamp(150, 420) }
    }
    pub fn show_outline(self: &App) {
        let o = &self.outline;
        let cfg = self.cfg.borrow();
        let visible = cfg.file.is_some() && cfg.outline && !self.chat.panel.is_visible();
        o.toggle.set_sensitive(cfg.file.is_some());
        o.panel.set_visible(visible);
        o.scroll.set_opacity(1.);
        o.scroll
            .set_width_request(cfg.outline_width.clamp(150, self.max_outline()) - 11);
        if visible {
            if o.list.first_child().is_none() {
                self.populate_outline();
                for (i, section) in self.viewport.sections.borrow().iter().enumerate() {
                    for j in section.shown() {
                        if let Some(w) = section.part(j) {
                            o.attach(i, j, &w)
                        }
                    }
                }
            }
            o.toggle.add_css_class("active")
        } else {
            clear(&o.list);
            o.entries.borrow_mut().clear();
            o.active.set(None);
            o.toggle.remove_css_class("active")
        }
    }
    pub fn build_outline(self: &App) {
        let o = &self.outline;
        clear(&o.list);
        o.active.set(None);
        o.entries.borrow_mut().clear();
        self.show_outline();
    }
    fn populate_outline(self: &App) {
        let o = &self.outline;
        let mut entries = o.entries.borrow_mut();
        let doc = self.doc.borrow();
        let Some(doc) = doc.as_ref() else { return };
        let titles = headings(&doc.blocks, &self.viewport.sections.borrow());
        let title = label("本篇大纲", "outline-title");
        title.set_margin_start(8);
        title.set_margin_bottom(9);
        o.list.append(&title);
        if titles.is_empty() {
            let empty = label("本篇暂无标题", "quiet");
            empty.set_margin_start(8);
            o.list.append(&empty);
        }
        let mut parents = Vec::new();
        for (k, h) in titles.into_iter().enumerate() {
            while parents.last().is_some_and(|v| *v >= h.level) {
                parents.pop();
            }
            let button = Button::new();
            let l = label(&h.text, "");
            flexible(&l);
            l.set_lines(2);
            l.set_wrap(true);
            l.set_wrap_mode(pango::WrapMode::WordChar);
            l.set_margin_start(13 * parents.len() as i32);
            parents.push(h.level);
            button.set_tooltip_text(Some(&h.text));
            button.set_child(Some(&l));
            on(&button, self, move |u| u.jump_heading(k));
            o.list.append(&button);
            entries.push(Entry {
                block: h.block,
                header: h.header,
                segment: h.segment,
                button,
                anchor: glib::WeakRef::new(),
            })
        }
    }
    fn jump_heading(self: &App, k: usize) {
        let block = self.outline.entries.borrow()[k].block;
        if self.folded.borrow().contains(&block) {
            self.folded.borrow_mut().retain(|i| *i != block);
            self.rebuild(Some(block));
        }
        self.restore_target(Some(block), Some(k));
    }
    pub fn track_heading(&self) {
        let o = &self.outline;
        if !o.panel.is_visible() {
            return;
        }
        let entries = o.entries.borrow();
        if entries.is_empty() {
            return;
        }
        let adj = self.scroll.vadjustment();
        let (i, _) = self.point();
        let start = entries.partition_point(|e| e.block < i);
        let end = entries.partition_point(|e| e.block <= i);
        let segment = self.segment(i).map_or(0, |p| p.0);
        let visible = entries[start..end].partition_point(|e| {
            e.header
                || e.segment < segment
                || e.anchor
                    .upgrade()
                    .and_then(|w| w.compute_bounds(&self.page))
                    .is_some_and(|r| f64::from(r.y()) <= adj.value() + 36.)
        });
        let mut current = Some((start + visible).saturating_sub(1));
        if adj.value() > 0. && adj.value() + adj.page_size() >= adj.upper() - 1. {
            current = Some(entries.len() - 1);
        }
        if o.active.get() != current {
            o.activate(current)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outline_markdown() {
        let headings = |blocks: &[String]| {
            super::headings(
                blocks,
                &blocks
                    .iter()
                    .map(|s| viewport::Section::parse(s))
                    .collect::<Vec<_>>(),
            )
        };
        let title = headings(&[r"# [预测值](docs.md) $\hat y$".into()]);
        assert_eq!(title[0].text, "预测值 y\u{302}");
        let titles=headings(&["## **导读**\n\n### [第一节](https://example.org) 和 `代码`\n\n~~~\n# 不收录\n~~~\n\n重复\n----".into(),"# 重复\n\n> ### 重点".into()]);
        let actual: Vec<_> = titles
            .iter()
            .map(|h| (h.block, h.header, h.level, h.text.as_str()))
            .collect();
        assert_eq!(
            actual,
            [
                (0, true, 2, "导读"),
                (0, false, 3, "第一节 和 代码"),
                (0, false, 2, "重复"),
                (1, true, 1, "重复"),
                (1, false, 3, "重点")
            ]
        )
    }
}
