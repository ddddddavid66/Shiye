//! GTK owns single-widget selections. For a cross-widget drag, collect
//! intervening runs in document order, including embedded math and links.
use super::*;
use gtk::{Widget, graphene::Point};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Quote {
    pub text: String,
    pub block: usize,
    fingerprint: u64,
    item: usize,
    #[serde(default)]
    segment: Option<usize>,
}
fn fingerprint(s: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}
// A drag can cross the lifetime of the widgets at its starting point.
struct DragOrigin {
    position: (usize, usize, usize),
    offset: usize,
    revision: u64,
}
pub struct Selection {
    origin: Cell<Option<DragOrigin>>,
    pub bar: Panel,
    add: Button,
    new: Button,
    start: Cell<Option<Point>>,
    copied: RefCell<Option<String>>,
    current: RefCell<Option<Quote>>,
    highlights: RefCell<Vec<glib::WeakRef<Widget>>>,
}
impl Selection {
    pub fn new(overlay: &gtk::Overlay) -> Self {
        let bar = panel(Horizontal, 1, "select-menu");
        let add = Button::with_label("添加到对话");
        let new = Button::with_label("在侧边聊天中提问");
        new.add_css_class("ask");
        bar.append(&add);
        bar.append(&new);
        bar.set_halign(Align::Start);
        bar.set_valign(Align::Start);
        bar.set_visible(false);
        overlay.add_overlay(&bar);
        Self {
            bar,
            add,
            new,
            start: Cell::default(),
            origin: Cell::default(),
            copied: RefCell::default(),
            current: RefCell::default(),
            highlights: RefCell::default(),
        }
    }
    pub fn hide(&self) {
        self.bar.set_visible(false);
        self.current.take();
        self.copied.take();
        for w in self.highlights.take() {
            if let Some(w) = w.upgrade() {
                w.remove_css_class("referenced")
            }
        }
    }
    fn light(&self, w: &Widget) {
        w.add_css_class("referenced");
        self.highlights.borrow_mut().push(w.downgrade());
    }
}
fn leaves(w: &Widget, out: &mut Vec<Widget>) {
    if w.has_css_class("formula")
        || w.is::<gtk::TextView>()
        || w.downcast_ref::<Label>().is_some_and(|l| l.is_selectable())
    {
        out.push(w.clone());
        return;
    }
    if w.is::<Button>() || w.has_css_class("meta") {
        return;
    }
    let mut v = Vec::new();
    let mut child = w.first_child();
    while let Some(c) = child {
        child = c.next_sibling();
        if c.is_visible() {
            v.push(c)
        }
    }
    if let Some(grid) = w.downcast_ref::<gtk::Grid>() {
        v.sort_by_key(|c| {
            let (x, y, ..) = grid.query_child(c);
            (y, x)
        });
    }
    for c in v {
        leaves(&c, out)
    }
}
fn raw(w: &Widget, a: usize, b: usize) -> String {
    if w.has_css_class("formula")
        && let Some(t) = w.tooltip_text()
    {
        return format!("{}{}{}", "$$", t, "$$");
    }
    if let Some(l) = w.downcast_ref::<Label>() {
        return l.text().chars().skip(a).take(b.saturating_sub(a)).collect();
    }
    let Some(v) = w.downcast_ref::<gtk::TextView>() else {
        return String::new();
    };
    let buf = v.buffer();
    let mut i = buf.iter_at_offset(a as i32);
    let mut s = String::new();
    while !i.is_end() && (i.offset() as usize) < b {
        if let Some(anchor) = i.child_anchor() {
            for w in anchor.widgets() {
                if let Some(src) = w.tooltip_text() {
                    s.push_str(&format!("{}{}{}", "$", src, "$"))
                } else if let Some(l) = w.downcast_ref::<Label>() {
                    s.push_str(&l.text())
                }
            }
        } else if i.paintable().is_some() {
            for tag in i.tags() {
                if let Some(name) = tag.name()
                    && let Some(tex) = name.strip_prefix("shiye-tex:")
                {
                    s.push_str(tex)
                }
            }
        } else {
            s.push(i.char())
        }
        i.forward_char();
    }
    s
}
fn offsets(w: &Widget) -> Option<(usize, usize)> {
    if let Some(l) = w.downcast_ref::<Label>() {
        return l
            .selection_bounds()
            .map(|(a, b)| (a.min(b) as usize, a.max(b) as usize));
    }
    w.downcast_ref::<gtk::TextView>()?
        .buffer()
        .selection_bounds()
        .map(|(a, b)| (a.offset() as usize, b.offset() as usize))
}
fn offset(w: &Widget, p: Point) -> usize {
    if let Some(l) = w.downcast_ref::<Label>() {
        let (x, y) = l.layout_offsets();
        let (_, idx, tail) = l.layout().xy_to_index(
            (p.x() as i32 - x) * pango::SCALE,
            (p.y() as i32 - y) * pango::SCALE,
        );
        return l.text().get(..idx as usize).unwrap_or("").chars().count() + tail.max(0) as usize;
    }
    if let Some(v) = w.downcast_ref::<gtk::TextView>() {
        let (x, y) =
            v.window_to_buffer_coords(gtk::TextWindowType::Widget, p.x() as i32, p.y() as i32);
        if let Some((it, t)) = v.iter_at_position(x, y) {
            return (it.offset() + t) as usize;
        }
    }
    0
}
fn range(
    root: &Panel,
    items: &[Widget],
    start: Point,
    end: Point,
) -> Option<(usize, usize, String)> {
    let hit = |p: Point| {
        items.iter().enumerate().find_map(|(i, w)| {
            let xy = root.compute_point(w, &p)?;
            w.compute_bounds(root)?
                .contains_point(&p)
                .then(|| (i, offset(w, xy)))
        })
    };
    let (mut a, mut left) = hit(start)?;
    let (mut b, mut right) = hit(end).unwrap_or((a, left));
    if b < a {
        std::mem::swap(&mut a, &mut b);
        std::mem::swap(&mut left, &mut right)
    }
    if a == b && !items[a].has_css_class("formula") {
        if let Some((x, y)) = offsets(&items[a]) {
            left = x;
            right = y
        } else if items[a].is::<gtk::TextView>() && left == right {
            right = left + 1;
            if !raw(&items[a], left, right).starts_with('$') {
                return None;
            }
        } else {
            return None;
        }
    }
    let s = collect(items, a, b, left, right);
    (!s.trim().is_empty()).then_some((a, b, s))
}
fn collect(items: &[Widget], a: usize, b: usize, left: usize, right: usize) -> String {
    let mut s = String::new();
    for i in a..=b {
        let w = &items[i];
        if i > a {
            let same_row = w.parent().and_downcast::<gtk::Grid>().is_some_and(|g| {
                items[i - 1].parent().as_ref() == Some(g.upcast_ref())
                    && g.query_child(w).1 == g.query_child(&items[i - 1]).1
            });
            s.push(if same_row { '\t' } else { '\n' });
        }
        s.push_str(&raw(
            w,
            if i == a { left } else { 0 },
            if i == b { right } else { usize::MAX },
        ));
    }
    s
}
impl Ui {
    pub fn copy_key(&self, key: gdk::Key) -> bool {
        let focus = gtk::prelude::GtkWindowExt::focus(&self.win);
        if focus.as_ref().is_some_and(|w| {
            w.is::<gtk::Text>()
                || w.downcast_ref::<gtk::TextView>()
                    .is_some_and(|v| v.is_editable())
        }) {
            return false;
        }
        if key == gdk::Key::a {
            self.selection.hide();
            let mut items = vec![];
            let text = if self.editing_chat() && self.chat_active() {
                leaves(self.chat.body.upcast_ref(), &mut items);
                self.chat.transcript()
            } else if !self.editing_chat() {
                leaves(self.page.upcast_ref(), &mut items);
                self.doc
                    .borrow()
                    .as_ref()
                    .map(|d| d.blocks.join("\n\n"))
                    .unwrap_or_default()
            } else {
                return false;
            };
            if text.is_empty() {
                return false;
            }
            for w in &items {
                self.selection.light(w);
            }
            self.selection.copied.replace(Some(text));
            return true;
        }
        if let Some(s) = self.selection.copied.borrow().as_ref() {
            WidgetExt::clipboard(&self.win).set_text(s);
            return true;
        }
        if let Some(q) = self.selection.current.borrow().as_ref() {
            WidgetExt::clipboard(&self.win).set_text(&q.text);
            return true;
        }
        false
    }
    fn chat_selection(self: &App) {
        let ev = gtk::EventControllerLegacy::new();
        ev.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        let start = Cell::new(None);
        ev.connect_event(move |_, e| {
            if let Some(u) = weak.upgrade()
                && let Some(button) = e.downcast_ref::<gdk::ButtonEvent>()
                && button.button() == 1
                && let Some((x, y)) = e.position()
                && let Some(p) = u
                    .win
                    .compute_point(&u.chat.body, &Point::new(x as f32, y as f32))
            {
                if e.event_type() == gdk::EventType::ButtonPress {
                    u.selection.hide();
                    start.set(Some(p));
                } else if e.event_type() == gdk::EventType::ButtonRelease
                    && let Some(from) = start.take()
                    && (from.x() - p.x()).abs() + (from.y() - p.y()).abs() > 3.
                {
                    let mut items = vec![];
                    leaves(u.chat.body.upcast_ref(), &mut items);
                    if let Some((a, b, text)) = range(&u.chat.body, &items, from, p)
                        && a != b
                    {
                        for w in &items[a..=b] {
                            u.selection.light(w);
                        }
                        u.selection.copied.replace(Some(text));
                    }
                }
            }
            glib::Propagation::Proceed
        });
        self.chat.body.add_controller(ev);
    }

    pub fn selection_setup(self: &App) {
        self.chat_selection();
        for (button, add) in [(&self.selection.add, true), (&self.selection.new, false)] {
            on(button, self, move |u| {
                let quote = u.selection.current.take();
                u.selection.hide();
                if let Some(q) = quote {
                    u.quote(q, add)
                }
            })
        }
        let ev = gtk::EventControllerLegacy::new();
        ev.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        ev.connect_event(move |_, e| {
            if let Some(u) = weak.upgrade() {
                if e.event_type() == gdk::EventType::Scroll {
                    u.selection.hide()
                }
                if let Some(button) = e.downcast_ref::<gdk::ButtonEvent>()
                    && button.button() == 1
                    && let Some((x, y)) = e.position()
                    && let Some(p) = u
                        .win
                        .compute_point(&u.page, &Point::new(x as f32, y as f32))
                {
                    if e.event_type() == gdk::EventType::ButtonPress {
                        u.selection.hide();
                        u.selection.start.set(Some(p));
                        u.selection.origin.set(u.drag_origin(p));
                    } else if e.event_type() == gdk::EventType::ButtonRelease
                        && let Some(a) = u.selection.start.take()
                    {
                        let weak = weak.clone();
                        let rev = u.revision.get();
                        glib::idle_add_local_once(move || {
                            if let Some(u) = weak.upgrade()
                                && u.revision.get() == rev
                            {
                                u.selected(a, p)
                            }
                        });
                    }
                }
            }
            glib::Propagation::Proceed
        });
        self.scroll.add_controller(ev);
    }
    fn drag_origin(&self, p: Point) -> Option<DragOrigin> {
        for (block, section) in self.viewport.sections.borrow().iter().enumerate() {
            for segment in section.shown() {
                let Some(row) = section.part(segment) else {
                    continue;
                };
                if !row.compute_bounds(&self.page)?.contains_point(&p) {
                    continue;
                }
                let mut items = vec![];
                leaves(row.upcast_ref(), &mut items);
                for (item, w) in items.iter().enumerate() {
                    if w.compute_bounds(&self.page)?.contains_point(&p) {
                        return Some(DragOrigin {
                            position: (block, segment, item),
                            offset: offset(w, self.page.compute_point(w, &p)?),
                            revision: self.revision.get(),
                        });
                    }
                }
            }
        }
        None
    }

    // Reconstruct the two cut edges exactly. In between, read text from the
    // parsed document, without creating any GTK objects or rendering formulas.
    fn drag_text(&self, start: &DragOrigin, end: &DragOrigin) -> Option<String> {
        let (left, right) = if start.position < end.position {
            (start, end)
        } else {
            (end, start)
        };
        let (a, j, first) = left.position;
        let (b, k, last) = right.position;
        let sections = self.viewport.sections.borrow();
        let doc = self.doc.borrow();
        let dir = doc.as_ref()?.path.parent()?;
        let mut out = String::new();
        for block in a..=b {
            if self.folded.borrow().contains(&block) {
                continue;
            }
            let sec = &sections[block];
            for segment in
                (if block == a { j } else { 0 })..=if block == b { k } else { sec.pieces.len() - 1 }
            {
                let head = (block, segment) == (a, j);
                let tail = (block, segment) == (b, k);
                if head || tail {
                    let row = sec
                        .part(segment)
                        .unwrap_or_else(|| sec.draw(segment, self.style(), dir));
                    let mut items = vec![];
                    leaves(row.upcast_ref(), &mut items);
                    let from = if head { first } else { 0 };
                    let to = if tail {
                        last
                    } else {
                        items.len().checked_sub(1)?
                    };
                    if to >= items.len() || from > to {
                        return None;
                    }
                    out.push_str(&collect(
                        &items,
                        from,
                        to,
                        if head { left.offset } else { 0 },
                        if tail { right.offset } else { usize::MAX },
                    ));
                } else {
                    use pulldown_cmark::{Event::*, TagEnd};
                    for event in &sec.events[sec.pieces[segment].events.clone()] {
                        match event {
                            Text(t) | Code(t) => out.push_str(t),
                            InlineMath(t) => out.push_str(&format!("${t}$")),
                            DisplayMath(t) => out.push_str(&format!("$${t}$$")),
                            SoftBreak
                            | HardBreak
                            | End(
                                TagEnd::Heading(_)
                                | TagEnd::Item
                                | TagEnd::Paragraph
                                | TagEnd::TableRow
                                | TagEnd::TableHead
                                | TagEnd::CodeBlock,
                            ) => out.push('\n'),
                            End(TagEnd::TableCell) => out.push('\t'),
                            _ => {}
                        }
                    }
                }
                if !out.ends_with('\n') {
                    out.push('\n')
                }
            }
        }
        Some(out)
    }
    pub(crate) fn selected(&self, start: Point, end: Point) {
        let mut items = Vec::new();
        let mut positions = Vec::new();
        for (block, section) in self.viewport.sections.borrow().iter().enumerate() {
            for j in section.shown() {
                let Some(row) = section.part(j) else { continue };
                let index = items.len();
                leaves(row.upcast_ref(), &mut items);
                positions.extend((0..items.len() - index).map(|i| (block, j, i)));
            }
        }
        let origin = self
            .selection
            .origin
            .take()
            .filter(|p| p.revision == self.revision.get());
        let mut anchor = if start.y() < end.y() { start } else { end };
        let ((block, segment, item), s) = if let Some(from) = origin
            && let Some(to) = self.drag_origin(end)
            && (from.position.0, from.position.1) != (to.position.0, to.position.1)
            && !positions.contains(&from.position)
        {
            let Some(text) = self.drag_text(&from, &to) else {
                return;
            };
            anchor = end;
            let lo = from.position.min(to.position);
            let hi = from.position.max(to.position);
            for (idx, pos) in positions.iter().enumerate() {
                if (lo..=hi).contains(pos) {
                    self.selection.light(&items[idx]);
                }
            }
            (lo, text)
        } else {
            let Some((a, b, text)) = range(&self.page, &items, start, end) else {
                return;
            };
            if a != b || items[a].has_css_class("formula") {
                for w in &items[a..=b] {
                    self.selection.light(w)
                }
            }
            (positions[a], text)
        };
        if s.trim().is_empty() {
            return;
        }
        let doc = self.doc.borrow();
        let Some(src) = doc.as_ref().and_then(|d| d.blocks.get(block)) else {
            return;
        };
        let menu = &self.selection;
        menu.current.replace(Some(Quote {
            text: s.trim().to_owned(),
            block,
            item,
            segment: Some(segment),
            fingerprint: fingerprint(src),
        }));
        menu.add.set_visible(self.chat_active());
        let bar = &menu.bar;
        bar.set_margin_top(0);
        bar.set_margin_start(0);
        bar.set_visible(true);
        let parent = bar.parent().unwrap();
        let pos = self.page.compute_point(&parent, &anchor).unwrap_or(start);
        let width = bar.measure(Horizontal, -1).1;
        let height = bar.measure(Vertical, -1).1;
        let top = pos.y() as i32 - height - 10;
        bar.set_margin_start((pos.x() as i32 - 24).clamp(0, (parent.width() - width).max(0)));
        bar.set_margin_top(if top < 0 { pos.y() as i32 + 23 } else { top });
    }
    pub fn locate(self: &App, q: &Quote) {
        self.selection.hide();
        let i = {
            let doc = self.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let same = |s: &String| fingerprint(s) == q.fingerprint;
            if doc.blocks.get(q.block).is_some_and(same) {
                q.block
            } else if let Some(idx) = doc.blocks.iter().position(same) {
                idx
            } else {
                self.error("原文已变化，保留了当时的引文");
                return;
            }
        };
        self.remember();
        if self.folded.borrow().contains(&i) {
            self.folded.borrow_mut().retain(|v| *v != i);
            self.rebuild(Some(i));
        }
        // Older quotes counted leaves from the beginning of the whole answer.
        // Resolve them one segment at a time, never attaching the whole document.
        let (segment, item) = if let Some(j) = q.segment {
            (j, q.item)
        } else {
            let sections = self.viewport.sections.borrow();
            let section = &sections[i];
            let mut remaining = q.item;
            let mut j = 0;
            while j + 1 < section.pieces.len() {
                let mut items = vec![];
                let doc = self.doc.borrow();
                let tmp = section.draw(
                    j,
                    self.style(),
                    doc.as_ref().unwrap().path.parent().unwrap(),
                );
                leaves(tmp.upcast_ref(), &mut items);
                if remaining < items.len() {
                    break;
                }
                remaining -= items.len();
                j += 1;
            }
            (j, remaining)
        };
        self.restore_segment(Some(i), None, Some(segment));
        let weak = Rc::downgrade(self);
        let rev = self.revision.get();
        let frames = Cell::new(0);
        self.page.add_tick_callback(move |_, _| {
            frames.set(frames.get() + 1);
            if frames.get() < 10 {
                return glib::ControlFlow::Continue;
            }
            if let Some(u) = weak.upgrade()
                && u.revision.get() == rev
            {
                let mut items = vec![];
                let Some(piece) = u.viewport.sections.borrow()[i].part(segment) else {
                    return glib::ControlFlow::Break;
                };
                leaves(piece.upcast_ref(), &mut items);
                if let Some(w) = items.get(item)
                    && let Some(bounds) = w.compute_bounds(&u.page)
                {
                    u.scroll.vadjustment().set_value(bounds.y() as f64 - 70.);
                    u.selection.light(w);
                }
            }
            glib::ControlFlow::Break
        });
    }
}

#[cfg(test)]
impl Ui {
    pub(crate) fn begin_test_drag(&self) {
        let w = self.viewport.sections.borrow()[0]
            .part(0)
            .unwrap()
            .first_child()
            .unwrap();
        let r = w.compute_bounds(&self.page).unwrap();
        let p = Point::new(r.x() + 1., r.y() + 10.);
        self.selection
            .origin
            .set(Some(self.drag_origin(p).unwrap()));
        self.selection.start.set(Some(p));
    }
    pub(crate) fn end_test_drag(&self) -> Quote {
        let (j, _) = self.segment(0).unwrap();
        let w = self.viewport.sections.borrow()[0]
            .part(j)
            .unwrap()
            .first_child()
            .unwrap();
        let r = w.compute_bounds(&self.page).unwrap();
        self.selected(
            self.selection.start.take().unwrap(),
            Point::new(r.x() + 10., r.y() + 10.),
        );
        let q = self.selection.current.borrow().clone().unwrap();
        assert!(q.text.contains("第 88 节") && q.text.contains("$x_88^2$"));
        q
    }
}
