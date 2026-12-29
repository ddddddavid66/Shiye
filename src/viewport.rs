//! A logical answer can span many screens. Keep parsed Markdown, not GTK
//! widgets, for distant content. Never cut through a Markdown container.
use super::*;
use pulldown_cmark::{Event, Parser, Tag};
use std::ops::Range;

#[derive(Default)]
pub struct Viewport {
    pub sections: RefCell<Vec<Section>>,
    queued: Cell<bool>,
    pub end_before_resize: Cell<Option<f64>>,
    pub anchor: RefCell<Option<(glib::WeakRef<Panel>, f64)>>,
}

pub struct Section {
    pub events: Vec<Event<'static>>,
    pub pieces: Vec<Piece>,
    tops: Vec<i32>,
    host: glib::WeakRef<Panel>,
    visible: Range<usize>,
}

pub struct Piece {
    pub events: Range<usize>,
    height: i32,
    widget: glib::WeakRef<Panel>,
}

impl Section {
    pub fn parse(src: &str) -> Self {
        let (_, body) = reading::split_heading(src);
        let (text, opts) = render::markdown(body);
        // Resolve reference links in the context of the whole answer, once.
        let events: Vec<_> = Parser::new_ext(&text, opts)
            .map(Event::into_static)
            .collect();
        let mut depth = 0;
        let mut start = 0;
        let mut h = 0;
        let mut pieces = vec![];
        for (idx, e) in events.iter().enumerate() {
            match e {
                Event::Start(t) => {
                    depth += 1;
                    h += match t {
                        Tag::Heading { .. } => 50,
                        Tag::TableHead | Tag::TableRow => 46,
                        Tag::Item | Tag::Paragraph => 40,
                        Tag::CodeBlock(_) => 65,
                        _ => 0,
                    }
                }
                Event::End(_) => depth -= 1,
                Event::Text(t) => {
                    h += 26 * (t.chars().count() / 47 + t.matches('\n').count()) as i32
                }
                Event::SoftBreak | Event::HardBreak => h += 27,
                Event::Rule => h += 14,
                Event::DisplayMath(_) => h += 32,
                _ => {}
            }
            // Aim for half-screen chunks at the default size. Height is only
            // a prediction until the first allocation at the current width.
            if depth == 0 && (h >= 310 || idx + 1 == events.len()) {
                pieces.push(Piece {
                    events: start..idx + 1,
                    height: h.max(24),
                    widget: Default::default(),
                });
                start = idx + 1;
                h = 0;
            }
        }
        let total = pieces.iter().map(|p| p.height).sum::<i32>();
        // Keep short answers as a single widget tree (roughly 3 screens).
        if total < 1800 || pieces.len() < 2 {
            pieces = vec![Piece {
                events: 0..events.len(),
                height: total,
                widget: Default::default(),
            }];
        }
        let mut result = Self {
            events,
            pieces,
            tops: vec![],
            host: Default::default(),
            visible: 0..0,
        };
        result.reindex();
        result
    }
    pub fn height(&self) -> i32 {
        self.tops[self.pieces.len()]
    }
    fn reindex(&mut self) {
        self.tops.clear();
        self.tops.push(0);
        for p in &self.pieces {
            self.tops.push(self.tops.last().unwrap() + p.height)
        }
    }
    pub fn draw(&self, j: usize, style: Style, dir: &Path) -> Panel {
        render::events(&self.events[self.pieces[j].events.clone()], style, dir)
    }
    pub fn single(&self, w: &Panel) {
        self.pieces[0].widget.set(Some(w));
    }
    pub fn mount(&mut self) -> Panel {
        let host = panel(Vertical, 0, "");
        self.host = host.downgrade();
        self.visible = 0..0;
        host.append(&panel(Vertical, 0, ""));
        host.append(&panel(Vertical, 0, ""));
        self.pad(&host);
        host
    }
    fn pad(&self, host: &Panel) {
        let before = self.tops[self.visible.start];
        let after = self.height() - self.tops[self.visible.end];
        host.first_child().unwrap().set_height_request(before);
        host.last_child().unwrap().set_height_request(after);
    }
    fn measure(&mut self) {
        let mut dirty = false;
        for j in self.visible.clone() {
            let p = &mut self.pieces[j];
            if let Some(w) = p.widget.upgrade()
                && w.height() > 0
            {
                let h = w.height() + w.margin_bottom();
                if h != p.height {
                    p.height = h;
                    dirty = true
                }
            }
        }
        if dirty {
            self.reindex()
        }
    }
    pub fn estimate(&self, frac: f64) -> usize {
        self.at(f64::from(self.height()) * frac)
    }
    fn at(&self, y: f64) -> usize {
        self.tops
            .partition_point(|v| f64::from(*v) <= y)
            .saturating_sub(1)
            .min(self.pieces.len() - 1)
    }
    pub fn part(&self, j: usize) -> Option<Panel> {
        self.pieces.get(j)?.widget.upgrade()
    }
    pub fn position(&self, page: &Panel, y: f64) -> Option<(usize, f64)> {
        for j in self.visible.clone() {
            let w = self.part(j)?;
            let r = w.compute_bounds(page)?;
            let delta = y - f64::from(r.y());
            if delta < 0. {
                break;
            }
            if delta < f64::from(r.height()) + 12. {
                return Some((j, delta));
            }
        }
        None
    }
    pub fn shown(&self) -> Range<usize> {
        if self.pieces.len() == 1 {
            0..1
        } else {
            self.visible.clone()
        }
    }
    pub fn detach(&mut self) {
        self.measure();
        self.visible = 0..0;
        self.host.set(None);
    }
    pub fn is_long(&self) -> bool {
        self.pieces.len() > 1
    }
    // The two spacers occupy exactly the sum of the unloaded segment heights.
    // Children in the overlap stay mounted, preserving GTK focus and selection.
    fn update(&mut self, u: &Ui, block: usize, y: f64, screen: f64, focus: Option<usize>) -> bool {
        let Some(host) = self.host.upgrade() else {
            return false;
        };
        self.measure();
        let origin = host
            .compute_bounds(&u.page)
            .map_or(0., |r| f64::from(r.y()));
        let local = focus
            .and_then(|j| self.tops.get(j))
            .map_or(y - origin, |t| f64::from(*t));
        let wanted = self.at(local - screen)..self.at(local + screen * 2.) + 1;
        if self.visible == wanted {
            return false;
        }
        let doc = u.doc.borrow();
        let dir = doc.as_ref().unwrap().path.parent().unwrap();
        for j in self.visible.clone() {
            if !wanted.contains(&j)
                && let Some(w) = self.part(j)
            {
                host.remove(&w);
                self.pieces[j].widget.set(None);
            }
        }
        let mut prior = host.first_child();
        for j in wanted.clone() {
            let w = if self.visible.contains(&j) {
                self.part(j).unwrap()
            } else {
                let w = self.draw(j, u.style(), dir);
                u.outline.attach(block, j, &w);
                if j + 1 < self.pieces.len() {
                    w.set_margin_bottom(12)
                }
                host.insert_child_after(&w, prior.as_ref());
                self.pieces[j].widget.set(Some(&w));
                w
            };
            prior = Some(w.upcast());
        }
        self.visible = wanted;
        self.pad(&host);
        true
    }
}

impl Ui {
    pub fn setup_viewport(self: &App) {
        let a = self.scroll.vadjustment();
        let weak = Rc::downgrade(self);
        a.connect_value_changed(move |_| {
            if let Some(u) = weak.upgrade() {
                u.queue_view()
            }
        });
        let weak = Rc::downgrade(self);
        a.connect_changed(move |_| {
            if let Some(u) = weak.upgrade() {
                u.queue_view()
            }
        });
    }
    pub fn queue_view(self: &App) {
        if self.restoring.get() || self.viewport.queued.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        self.page.add_tick_callback(move |_, _| {
            if let Some(u) = weak.upgrade() {
                u.viewport.queued.set(false);
                if !u.restoring.get() {
                    u.scrolled();
                }
            }
            glib::ControlFlow::Break
        });
    }
    pub fn init_view(&self) {
        self.viewport.anchor.take();
        self.viewport.end_before_resize.take();
        let doc = self.doc.borrow();
        let mut sections = self.viewport.sections.borrow_mut();
        if doc.is_some() && !sections.is_empty() {
            for s in sections.iter_mut() {
                s.detach()
            }
            return;
        }
        sections.clear();
        if let Some(d) = doc.as_ref() {
            sections.extend(d.blocks.iter().map(|s| Section::parse(s)))
        }
    }
    pub fn segment(&self, block: usize) -> Option<(usize, f64)> {
        self.viewport
            .sections
            .borrow()
            .get(block)?
            .position(&self.page, self.scroll.vadjustment().value())
    }
    pub fn update_view(self: &App, focus: Option<(usize, usize)>) {
        let a = self.scroll.vadjustment();
        let screen = if a.page_size() > 1. {
            a.page_size()
        } else {
            700.
        };
        let y = a.value();
        let mut anchor = None;
        if focus.is_none() {
            let i = self.point().0;
            if let Some(row) = self.rows.borrow().get(i) {
                let w = self
                    .segment(i)
                    .and_then(|(j, _)| self.viewport.sections.borrow()[i].part(j))
                    .unwrap_or_else(|| row.clone());
                if let Some(r) = w.compute_bounds(&self.page) {
                    anchor = Some((w.downgrade(), f64::from(r.y())))
                }
            }
        }
        let rows = self.rows.borrow();
        let small = focus.is_some()
            && rows.len() <= 8
            && self
                .viewport
                .sections
                .borrow()
                .iter()
                .map(|s| s.height() + 95)
                .sum::<i32>()
                <= (screen * 3.) as i32;
        let mut changed = false;
        for (i, p) in rows.iter().enumerate() {
            let rect = p.compute_bounds(&self.page);
            let top = rect.as_ref().map_or(0., |r| f64::from(r.y()));
            let end = top + f64::from(p.height());
            let near = if let Some((k, _)) = focus {
                i == k || small
            } else {
                end >= y - screen && top <= y + 2. * screen
            };
            if near {
                let new = p.first_child().is_none();
                if new {
                    p.set_height_request(-1);
                    p.append(&self.answer(i, rows.len()));
                    changed = true;
                }
                let mut sections = self.viewport.sections.borrow_mut();
                let section = &mut sections[i];
                if section.is_long() {
                    let j = focus
                        .map(|(_, j)| j)
                        .or_else(|| new.then(|| section.at(y - top)));
                    changed |= section.update(self, i, y, screen, j);
                }
            } else if p.first_child().is_some()
                && (focus.is_some() || end < y - screen * 1.25 || top > y + screen * 2.25)
            {
                let mut sections = self.viewport.sections.borrow_mut();
                let section = &mut sections[i];
                section.detach();
                let h = if p.height() > 0 {
                    p.height()
                } else {
                    section.height() + 95
                };
                p.set_height_request(h);
                clear(p);
                changed = true;
            }
        }
        if changed && focus.is_none() {
            if y > 0. && (a.upper() - y - screen).abs() < 1. {
                self.viewport.end_before_resize.set(Some(y));
                anchor = None;
            }
            self.viewport.anchor.replace(anchor);
            self.queue_view();
        }
    }
    pub fn scrolled(self: &App) {
        if self.rows.borrow().is_empty() {
            return;
        }
        let a = self.scroll.vadjustment();
        if self
            .viewport
            .end_before_resize
            .get()
            .is_some_and(|y| (a.value() - y).abs() < 1.)
        {
            a.set_value(a.upper());
        }
        // Tables and TextViews can receive their final height several frames
        // after a jump. Keep the bottom pinned until the user moves away.
        let at_end = a.value() > 0. && a.value() + a.page_size() >= a.upper() - 1.;
        self.viewport
            .end_before_resize
            .set(at_end.then(|| a.value()));
        if let Some((weak, top)) = self.viewport.anchor.take()
            && let Some(w) = weak.upgrade()
            && let Some(r) = w.compute_bounds(&self.page)
        {
            let delta = f64::from(r.y()) - top;
            let a = self.scroll.vadjustment();
            if delta.abs() >= 1. && delta.abs() < a.page_size() * 2. {
                a.set_value(a.value() + delta)
            }
        }
        self.update_view(None);
        self.track_heading();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::smoke::{snapshot, wait};

    #[test]
    fn split_only_balanced_blocks() {
        let source = format!(
            "# title\n\n[link][ref]\n\n{}\n\n[ref]: https://example.org",
            "paragraph\n\n> quote\n>\n> - one\n> - two\n\n|x|y|\n|---|---|\n|1|2|\n\n".repeat(90)
        );
        let section = Section::parse(&source);
        assert!(section.pieces.len() > 20);
        let mut start = 0;
        for piece in &section.pieces {
            assert_eq!(start, piece.events.start);
            let mut depth = 0;
            for event in &section.events[piece.events.clone()] {
                match event {
                    Event::Start(_) => depth += 1,
                    Event::End(_) => depth -= 1,
                    _ => {}
                }
                assert!(depth >= 0);
            }
            assert_eq!(depth, 0);
            start = piece.events.end;
        }
        assert_eq!(start, section.events.len());
        assert!(section.events.iter().any(
            |e| matches!(e,Event::Start(Tag::Link{dest_url,..}) if dest_url.as_ref()=="https://example.org")
        ));
    }

    #[test]
    #[ignore = "Requires isolated GTK"]
    fn long_answer() {
        assert_eq!(
            std::env::var("DISPLAY").unwrap(),
            std::env::var("SHIYE_ISOLATED_DISPLAY").unwrap()
        );
        gtk::init().unwrap();
        let app = gtk::Application::builder()
            .application_id("io.local.Shiye.Long")
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gio::Cancellable>).unwrap();
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("long.md");
        let mut src = String::from("# 长文测量\n\n");
        for i in 1..=150 {
            src.push_str(&format!("## 第 {i} 节\n\n第 {i} 步推导的行内公式 $x_{i}^2$。\n\n$$\\frac{{1}}{{{i}}}$$\n\n回看前一屏时应复用刚看过的内容。\n\n"))
        }
        fs::write(&path, &src).unwrap();
        let cfg = Config {
            root: root.path().into(),
            dir: root.path().into(),
            file: Some(path.clone()),
            ..Default::default()
        };
        let u = Ui::build(&app, cfg, root.path().join("config.json"));
        wait();
        wait();
        let a = u.scroll.vadjustment();
        let count = u.viewport.sections.borrow()[0].pieces.len();
        assert!(count > 25);
        assert!(render::RENDERS.get() < 40);
        let old = u.viewport.sections.borrow()[0].part(0).unwrap().downgrade();
        let text = old
            .upgrade()
            .unwrap()
            .first_child()
            .unwrap()
            .next_sibling()
            .unwrap()
            .downcast::<gtk::TextView>()
            .unwrap();
        let buffer = text.buffer().downgrade();
        let view = text.downgrade();
        let picture = text
            .next_sibling()
            .unwrap()
            .first_child()
            .unwrap()
            .first_child()
            .unwrap()
            .downcast::<gtk::Picture>()
            .unwrap();
        let texture = picture.paintable().unwrap().downgrade();
        let picture_ref = picture.downgrade();
        drop(picture);
        drop(text);
        u.begin_test_drag();
        let link = |k: u32| {
            u.outline
                .panel
                .last_child()
                .unwrap()
                .downcast::<gtk::ScrolledWindow>()
                .unwrap()
                .child()
                .unwrap()
                .first_child()
                .unwrap()
                .observe_children()
                .item(k + 1)
                .unwrap()
                .downcast::<Button>()
                .unwrap()
        };
        link(103).emit_clicked();
        wait();
        wait();
        let top = u.outline.top(103, &u.page).unwrap();
        assert!(
            (top - a.value() - 18.).abs() < 3.,
            "target {top}, scroll {}",
            a.value()
        );
        assert!(old.upgrade().is_none());
        assert!(
            view.upgrade().is_none() && buffer.upgrade().is_none() && texture.upgrade().is_none(),
            "offscreen held view={} buffer={} texture={} picture={}",
            view.upgrade().is_some(),
            buffer.upgrade().is_some(),
            texture.upgrade().is_some(),
            picture_ref.upgrade().is_some()
        );
        let quote = u.end_test_drag();
        u.locate(&quote);
        wait();
        wait();
        assert!(a.value() < 120., "quote jump {}", a.value());
        link(103).emit_clicked();
        wait();
        wait();
        assert!(render::RENDERS.get() < 110);
        snapshot(&u, "long-jump.png");
        let spot = u.segment(0).unwrap();
        u.remember();
        u.rebuild(None);
        wait();
        wait();
        let restored = u.segment(0).unwrap();
        assert_eq!(spot.0, restored.0);
        assert!((spot.1 - restored.1).abs() < 3.);
        u.outline.toggle.emit_clicked();
        wait();
        u.outline.toggle.emit_clicked();
        wait();
        link(73).emit_clicked();
        wait();
        wait();
        assert!((u.outline.top(73, &u.page).unwrap() - a.value() - 18.).abs() < 3.);
        let before = render::RENDERS.get();
        let original = a.value();
        a.set_value(original + 240.);
        wait();
        a.set_value(original);
        wait();
        assert!(render::RENDERS.get() <= before + 8);
        for n in [0.0, 0.2, 0.78, 0.45, 1.0] {
            a.set_value((a.upper() - a.page_size()) * n);
            wait();
            wait();
            let sections = u.viewport.sections.borrow();
            let s = &sections[0];
            let shown = s.shown();
            println!(
                "seen {shown:?} of {count}, y={} upper={}",
                a.value(),
                a.upper()
            );
            assert!(shown.len() < 15);
            assert!(
                shown.clone().any(|j| {
                    let w = s.part(j).unwrap();
                    let r = w.compute_bounds(&u.page).unwrap();
                    let mid = a.value() + a.page_size() / 2.;
                    f64::from(r.y()) <= mid && f64::from(r.y() + r.height()) + 12. >= mid
                }),
                "empty at {n}"
            );
        }
        assert!(u.viewport.sections.borrow()[0].part(count - 1).is_some());
        assert!(
            (a.upper() - a.value() - a.page_size()).abs() < 2.,
            "bottom gap {}",
            a.upper() - a.value() - a.page_size()
        );
        snapshot(&u, "long-end.png");
        assert_eq!(fs::read_to_string(path).unwrap(), src);
        u.win.close();
    }
}
