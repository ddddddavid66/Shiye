use super::*;

#[derive(Clone)]
struct Row {
    button: Button,
    path: PathBuf,
    folder: bool,
}
pub struct Workspace {
    scroll: gtk::ScrolledWindow,
    rows: RefCell<Vec<Row>>,
    source: RefCell<Option<Row>>,
    target: RefCell<Option<Row>>,
    dragging: Cell<bool>,
}

impl Workspace {
    pub fn new(scroll: gtk::ScrolledWindow) -> Self {
        Self {
            scroll,
            rows: RefCell::default(),
            source: RefCell::default(),
            target: RefCell::default(),
            dragging: Cell::default(),
        }
    }
    pub fn clear(&self) {
        self.cancel();
        self.rows.borrow_mut().clear();
    }
    pub fn register(&self, button: &Button, path: &Path, folder: bool) {
        self.rows.borrow_mut().push(Row {
            button: button.clone(),
            path: path.into(),
            folder,
        });
    }
    fn inside(&self, x: f64, y: f64) -> bool {
        x >= 0.
            && y >= 0.
            && x < f64::from(self.scroll.width())
            && y < f64::from(self.scroll.height())
    }
    fn hit(&self, x: f64, y: f64) -> Option<Row> {
        if !self.inside(x, y) {
            return None;
        }
        let w = self.scroll.pick(x, y, gtk::PickFlags::DEFAULT)?;
        self.rows
            .borrow()
            .iter()
            .find(|r| r.button == w || w.is_ancestor(&r.button))
            .cloned()
    }
    fn highlight(&self, row: Option<Row>) {
        if let Some(old) = self.target.replace(row.clone()) {
            old.button.remove_css_class("drop-here")
        }
        if let Some(row) = row {
            row.button.add_css_class("drop-here")
        }
    }
    pub fn cancel(&self) -> bool {
        self.highlight(None);
        if let Some(row) = self.source.take() {
            row.button.remove_css_class("moving")
        }
        self.scroll.set_cursor_from_name(None);
        self.dragging.replace(false)
    }
    fn update(&self, drag: &gtk::GestureDrag, dx: f64, dy: f64) {
        let Some((x, y)) = drag.start_point() else {
            return;
        };
        let Some(row) = self.source.borrow().clone() else {
            return;
        };
        if !self.dragging.get() {
            if dx.abs().max(dy.abs()) < 7. {
                return;
            }
            if !drag.set_state(gtk::EventSequenceState::Claimed) {
                self.cancel();
                return;
            }
            self.dragging.set(true);
            row.button.add_css_class("moving");
            self.scroll.set_cursor_from_name(Some("grabbing"));
        }
        if !self.inside(x + dx, y + dy) {
            self.cancel();
            return;
        }
        self.highlight(
            self.hit(x + dx, y + dy)
                .filter(|r| r.folder && row.path.parent() != Some(&r.path)),
        );
    }
}
impl Ui {
    pub fn setup_workspace(self: &App) {
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |g, _, x, y| {
            if let Some(u) = weak.upgrade()
                && let Some(row) = u.workspace.hit(x, y).filter(|r| !r.folder)
            {
                g.set_state(gtk::EventSequenceState::Claimed);
                u.file_menu(row, x, y)
            }
        });
        self.workspace.scroll.add_controller(click);
        // Private gesture: never publish a file or URI to the desktop drag service.
        let drag = gtk::GestureDrag::new();
        drag.set_button(gdk::BUTTON_PRIMARY);
        drag.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        drag.connect_drag_begin(move |g, x, y| {
            if let Some(u) = weak.upgrade() {
                let w = &u.workspace;
                w.cancel();
                if let Some(src) = w.hit(x, y).filter(|r| !r.folder) {
                    w.source.replace(Some(src));
                } else {
                    g.set_state(gtk::EventSequenceState::Denied);
                }
            }
        });
        let weak = Rc::downgrade(self);
        drag.connect_drag_update(move |g, dx, dy| {
            if let Some(u) = weak.upgrade() {
                u.workspace.update(g, dx, dy)
            }
        });
        let weak = Rc::downgrade(self);
        drag.connect_cancel(move |_, _| {
            if let Some(u) = weak.upgrade() {
                u.workspace.cancel();
            }
        });
        let weak = Rc::downgrade(self);
        drag.connect_drag_end(move |g, dx, dy| {
            let Some(u) = weak.upgrade() else { return };
            let w = &u.workspace;
            let src = w.source.take();
            let dest = g
                .start_point()
                .and_then(|(x, y)| w.hit(x + dx, y + dy))
                .filter(|r| r.folder);
            if let Some(r) = &src {
                r.button.remove_css_class("moving")
            }
            if w.cancel()
                && let (Some(src), Some(dest)) = (src, dest)
                && let Err(e) = u.relocate(&src.path, &dest.path)
            {
                u.error(&format!("未移动：{e}"))
            }
        });
        self.workspace.scroll.add_controller(drag);
    }
    fn file_menu(self: &App, row: Row, x: f64, y: f64) {
        let pop = gtk::Popover::new();
        pop.set_has_arrow(false);
        pop.set_halign(Align::Start);
        pop.set_parent(&row.button);
        if let Some(pt) = self
            .workspace
            .scroll
            .compute_point(&row.button, &gtk::graphene::Point::new(x as f32, y as f32))
        {
            pop.set_pointing_to(Some(&gdk::Rectangle::new(
                pt.x() as i32,
                pt.y() as i32,
                1,
                1,
            )));
        }
        let commands = panel(Vertical, 4, "");
        type Action = fn(&App, PathBuf);
        let items: [(_, _, Action); 3] = [
            ("document-edit-symbolic", "重命名…", Ui::rename),
            ("folder-symbolic", "移动到文件夹…", Ui::move_file),
            ("user-trash-symbolic", "移到回收站…", Ui::trash),
        ];
        for (image, text, action) in items {
            let button = row_button(image, text);
            let pop = pop.downgrade();
            let path = row.path.clone();
            on(&button, self, move |u| {
                if let Some(p) = pop.upgrade() {
                    p.popdown()
                }
                action(u, path.clone());
            });
            commands.append(&button);
        }
        pop.set_child(Some(&commands));
        pop.connect_closed(|p| p.unparent());
        pop.popup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::smoke::{snapshot, wait};
    fn mouse(action: &str, (x, y): (i32, i32), (dx, dy): (i32, i32)) {
        let mut worker = std::process::Command::new("python3")
            .arg("tests/workspace.py")
            .arg(action)
            .args([x, y, dx, dy].map(|n| n.to_string()))
            .spawn()
            .unwrap();
        while worker.try_wait().unwrap().is_none() {
            wait()
        }
        assert!(worker.wait().unwrap().success());
        wait();
    }
    fn center(u: &App, w: &impl IsA<gtk::Widget>) -> (i32, i32) {
        let r = w.compute_bounds(&u.win).unwrap();
        (
            (r.x() + r.width() / 2.) as i32,
            (r.y() + r.height() / 2.) as i32,
        )
    }
    #[test]
    #[ignore = "Run with bash tests/workspace.sh on an isolated X11 display"]
    fn workspace_ui() {
        assert_eq!(
            std::env::var("DISPLAY").unwrap(),
            std::env::var("SHIYE_ISOLATED_DISPLAY").unwrap()
        );
        let shots = PathBuf::from(std::env::var_os("SHIYE_SHOTS").unwrap());
        assert_eq!(
            PathBuf::from(std::env::var_os("XDG_DATA_HOME").unwrap()),
            shots.join("data")
        );
        gtk::init().unwrap();
        let app = gtk::Application::builder()
            .application_id("io.local.Shiye.WorkspaceTest")
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gio::Cancellable>).unwrap();
        let root = shots.join("学习资料");
        let folder = root.join("算法分析与设计");
        fs::create_dir_all(&folder).unwrap();
        let a = root.join("从一组测量值到最小二乘.md");
        let b = root.join("第1章 基础知识.md");
        fs::write(&a, include_str!("../examples/mixed.md")).unwrap();
        fs::write(&b, "# 测试\n\n原始内容").unwrap();
        let prefs = shots.join("config.json");
        let u = Ui::build(
            &app,
            Config {
                root: root.clone(),
                dir: root.clone(),
                file: Some(a.clone()),
                width: 1290,
                ..Default::default()
            },
            prefs.clone(),
        );
        wait();
        snapshot(&u, "outline.png");
        let button = |path: &Path| {
            u.workspace
                .rows
                .borrow()
                .iter()
                .find(|r| r.path == path)
                .unwrap()
                .button
                .clone()
        };
        let file = button(&b);
        let from = center(&u, &file);
        mouse("menu", from, (0, 0));
        let pop = file
            .last_child()
            .unwrap()
            .downcast::<gtk::Popover>()
            .expect("right click");
        assert!(
            pop.is_visible() && pop.width() > 110,
            "menu width {}",
            pop.width()
        );
        let commands = pop.child().unwrap();
        assert_eq!(commands.observe_children().n_items(), 3);
        let rename = commands
            .first_child()
            .unwrap()
            .downcast::<Button>()
            .unwrap();
        rename.emit_clicked();
        wait();
        let dialog = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .find(|w| w.title().as_deref() == Some("重命名对话"))
            .expect("rename dialog");
        let entry = dialog
            .child()
            .unwrap()
            .first_child()
            .unwrap()
            .first_child()
            .unwrap()
            .next_sibling()
            .unwrap()
            .downcast::<gtk::Entry>()
            .unwrap();
        assert_eq!(entry.text(), "第1章 基础知识");
        entry.set_text("基础知识");
        dialog
            .default_widget()
            .unwrap()
            .downcast::<Button>()
            .unwrap()
            .emit_clicked();
        wait();
        let b = root.join("基础知识.md");
        assert_eq!(fs::read_to_string(&b).unwrap(), "# 测试\n\n原始内容");
        assert_eq!(u.cfg.borrow().file.as_ref(), Some(&a));
        let from = center(&u, &button(&b));
        let to = center(&u, &button(&folder));
        let delta = (to.0 - from.0, to.1 - from.1);
        for action in ["leave", "escape"] {
            mouse(action, from, delta);
            assert!(b.exists(), "{action} should cancel");
            assert_eq!(u.cfg.borrow().file.as_ref(), Some(&a));
        }
        let dest = folder.join("基础知识.md");
        fs::write(&dest, "已存在").unwrap();
        assert!(u.relocate(&b, &folder).is_err());
        assert!(u.relocate(&b, &shots).is_err());
        assert_eq!(fs::read_to_string(&dest).unwrap(), "已存在");
        fs::remove_file(&dest).unwrap();
        mouse("move", from, delta);
        assert!(
            dest.exists() && !b.exists(),
            "mouse move: {}",
            u.status.text()
        );
        assert_eq!(u.cfg.borrow().file.as_ref(), Some(&a));
        let grip = u.outline.panel.first_child().unwrap();
        let before = u.outline.panel.width();
        mouse("resize", center(&u, &grip), (-66, 0));
        let after = u.outline.panel.width();
        assert!((after - before - 66).abs() < 6, "{before} -> {after}");
        mouse("resize", center(&u, &grip), (after - 14, 0));
        assert!(!u.outline.panel.is_visible());
        let config = Config::read(&prefs).unwrap();
        assert!(!config.outline);
        assert_eq!(config.outline_width, after);
        let reopened = Ui::build(&app, config, prefs.clone());
        wait();
        assert!(!reopened.outline.panel.is_visible());
        reopened.outline.toggle.emit_clicked();
        wait();
        assert_eq!(reopened.outline.panel.width(), after);
        reopened.win.close();
        drop(reopened);
        wait();
        u.outline.toggle.emit_clicked();
        wait();
        assert_eq!(u.outline.panel.width(), after);
        let mut blocks = vec![];
        for k in 1..=36 {
            blocks.push(format!(
                "# 第 {k} 章\n\n前言\n\n## 示例\n\n第一段\n\n## 示例\n\n第二段\n\n{}",
                "例题分析。\n\n".repeat(16)
            ))
        }
        u.commit(blocks, Some(0)).unwrap();
        u.folded.borrow_mut().push(26);
        u.rebuild(Some(0));
        wait();
        assert!(u.rows.borrow()[26].first_child().is_none());
        let list = u
            .outline
            .panel
            .last_child()
            .unwrap()
            .downcast::<gtk::ScrolledWindow>()
            .unwrap()
            .child()
            .unwrap()
            .first_child()
            .unwrap();
        let link = list
            .observe_children()
            .item(1 + 26 * 3 + 2)
            .unwrap()
            .downcast::<Button>()
            .unwrap();
        link.emit_clicked();
        wait();
        assert!(!u.folded.borrow().contains(&26));
        assert_eq!(u.point().0, 26);
        let body = u.rows.borrow()[26]
            .first_child()
            .unwrap()
            .last_child()
            .unwrap();
        let second = body
            .observe_children()
            .item(3)
            .unwrap()
            .downcast::<gtk::Widget>()
            .unwrap();
        assert!(second.has_css_class("section-heading"));
        let offset =
            f64::from(second.compute_bounds(&u.page).unwrap().y()) - u.scroll.vadjustment().value();
        assert!((offset - 18.).abs() < 3., "jump position {offset}");
        let list = u
            .outline
            .panel
            .last_child()
            .unwrap()
            .downcast::<gtk::ScrolledWindow>()
            .unwrap();
        let active = list
            .child()
            .unwrap()
            .first_child()
            .unwrap()
            .observe_children()
            .item(1 + 26 * 3 + 2)
            .unwrap()
            .downcast::<Button>()
            .unwrap();
        assert!(active.has_css_class("active"));
        let rect = active.compute_bounds(&list).unwrap();
        assert!(
            rect.y() >= -1. && rect.y() + rect.height() <= list.height() as f32 + 1.,
            "active heading out of view: {rect:?}"
        );
        snapshot(&u, "jump.png");
        u.scroll
            .vadjustment()
            .set_value(u.scroll.vadjustment().value() - 110.);
        wait();
        assert!(!active.has_css_class("active"));
        let extra = root.join("回收测试.md");
        fs::write(&extra, "# 临时文件").unwrap();
        let before = u.scroll.vadjustment().value();
        u.trash_file(&extra).unwrap();
        wait();
        assert!(!extra.exists() && a.exists());
        assert!(shots.join("data/Trash/files/回收测试.md").is_file());
        assert_eq!(u.scroll.vadjustment().value(), before);
        assert_eq!(u.cfg.borrow().file.as_ref(), Some(&a));
        mouse("click", center(&u, &button(&dest)), (0, 0));
        assert_eq!(u.cfg.borrow().file.as_ref(), Some(&dest));
        u.trash_file(&dest).unwrap();
        wait();
        assert!(u.cfg.borrow().file.is_none() && u.doc.borrow().is_none());
        assert!(!dest.exists() && a.exists());
        u.win.close();
    }
}
