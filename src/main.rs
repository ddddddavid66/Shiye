mod chat;
mod cjk;
mod clipboard;
mod files;
mod history;
mod outline;
mod pi;
mod reading;
mod refs;
mod render;
mod select;
mod store;
mod style;
mod viewport;
mod workspace;
use gtk::{Align, Box as Panel, Button, Label, Orientation::*, gdk, gio, glib, pango, prelude::*};
use render::Style;
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
};
use store::{Config, Document, Position};

type App = Rc<Ui>;
struct Ui {
    win: gtk::ApplicationWindow,
    chat: chat::Side,
    selection: select::Selection,
    config_path: PathBuf,
    cfg: RefCell<Config>,
    doc: RefCell<Option<Document>>,
    css: gtk::CssProvider,
    sidebar: Panel,
    brand: Panel,
    open_sidebar: Button,
    tree: Panel,
    workspace: workspace::Workspace,
    outline: outline::Outline,
    expanded: RefCell<HashSet<PathBuf>>,
    rootname: Label,
    file: Label,
    folder: Label,
    count: Label,
    status: Label,
    zoom: Label,
    themes: Vec<Button>,
    page: Panel,
    scroll: gtk::ScrolledWindow,
    rows: RefCell<Vec<Panel>>,
    viewport: viewport::Viewport,
    folded: RefCell<Vec<usize>>,
    revision: Cell<u64>,
    restoring: Cell<bool>,
    restore_id: Cell<u64>,
}
fn panel(o: gtk::Orientation, n: i32, class: &str) -> Panel {
    let p = Panel::new(o, n);
    if !class.is_empty() {
        p.add_css_class(class)
    }
    p
}
fn clear(p: &Panel) {
    while let Some(w) = p.first_child() {
        p.remove(&w)
    }
}
fn label(s: &str, class: &str) -> Label {
    let l = Label::new(Some(s));
    l.set_xalign(0.);
    if !class.is_empty() {
        l.add_css_class(class)
    }
    l
}
fn flexible(l: &Label) {
    l.set_hexpand(true);
    l.set_ellipsize(pango::EllipsizeMode::End);
    l.set_max_width_chars(24)
}
fn icon(name: &str, hint: &str) -> Button {
    let b = Button::from_icon_name(name);
    b.set_tooltip_text(Some(hint));
    b
}
fn on(b: &Button, u: &App, f: impl Fn(&App) + 'static) {
    let weak = Rc::downgrade(u);
    b.connect_clicked(move |_| {
        if let Some(u) = weak.upgrade() {
            f(&u)
        }
    });
}
fn name(p: &Path) -> String {
    p.file_name()
        .unwrap_or(p.as_os_str())
        .to_string_lossy()
        .into_owned()
}
fn row_button(image: &str, text: &str) -> Button {
    let b = Button::new();
    let row = panel(Horizontal, 8, "");
    row.append(&gtk::Image::from_icon_name(image));
    let l = label(text, "");
    flexible(&l);
    row.append(&l);
    b.set_child(Some(&row));
    b.set_tooltip_text(Some(text));
    b
}
impl Ui {
    fn build(app: &gtk::Application, c: Config, path: PathBuf) -> App {
        let win = gtk::ApplicationWindow::builder()
            .application(app)
            .title("拾页")
            .default_width(c.width.max(620))
            .default_height(c.height.max(480))
            .build();
        win.add_css_class("reader");
        let css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &WidgetExt::display(&win),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let title = panel(Horizontal, 0, "");
        let handle = gtk::WindowHandle::new();
        handle.set_child(Some(&title));
        win.set_titlebar(Some(&handle));
        let brand = panel(Horizontal, 8, "brand");
        brand.set_width_request(226);
        brand.set_hexpand(false);
        let mark = gtk::Image::from_icon_name("accessories-dictionary-symbolic");
        mark.set_pixel_size(23);
        mark.add_css_class("logo");
        brand.append(&mark);
        let logo = label("拾页", "logo");
        logo.set_hexpand(true);
        brand.append(&logo);
        let hide = icon("sidebar-show-symbolic", "收起侧栏  Ctrl+B");
        brand.append(&hide);
        title.append(&brand);
        let head = panel(Horizontal, 6, "head");
        head.set_hexpand(true);
        title.append(&head);
        let open_sidebar = icon("sidebar-show-symbolic", "展开侧栏  Ctrl+B");
        head.append(&open_sidebar);
        let folder = label("", "quiet");
        folder.set_ellipsize(pango::EllipsizeMode::End);
        folder.set_max_width_chars(12);
        let file = label("", "");
        flexible(&file);
        head.append(&folder);
        head.append(&file);
        let minus = Button::with_label("A−");
        let plus = Button::with_label("A+");
        let zoom = label("16", "quiet");
        head.append(&minus);
        head.append(&zoom);
        head.append(&plus);
        let themes: Vec<_> = [("warm", "暖白"), ("cool", "冷白"), ("night", "夜间")]
            .iter()
            .map(|(class, hint)| {
                let b = Button::new();
                b.set_valign(Align::Center);
                b.add_css_class("swatch");
                b.add_css_class(class);
                b.set_tooltip_text(Some(hint));
                head.append(&b);
                b
            })
            .collect();
        let outline = outline::Outline::new();
        outline.toggle.set_valign(Align::Center);
        head.append(&outline.toggle);
        let history = Button::with_label("侧边聊天");
        history.set_valign(Align::Center);
        head.append(&history);
        let controls = gtk::WindowControls::new(gtk::PackType::End);
        head.append(&controls);
        let shell = panel(Horizontal, 0, "");
        win.set_child(Some(&shell));
        let sidebar = panel(Vertical, 4, "sidebar");
        sidebar.set_width_request(226);
        sidebar.set_hexpand(false);
        shell.append(&sidebar);
        let group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        group.add_widget(&brand);
        group.add_widget(&sidebar);
        let nav = panel(Vertical, 6, "nav");
        sidebar.append(&nav);
        let tools = panel(Horizontal, 0, "");
        nav.append(&tools);
        let choose = icon("folder-open-symbolic", "选择本地资料目录  Ctrl+O");
        let rootname = label("本地文件", "quiet");
        flexible(&rootname);
        rootname.set_max_width_chars(9);
        let refresh = icon("view-refresh-symbolic", "刷新文件树");
        let add_folder = icon("folder-new-symbolic", "在选定目录下新建文件夹");
        tools.append(&choose);
        tools.append(&rootname);
        tools.append(&refresh);
        tools.append(&add_folder);
        let tree = panel(Vertical, 2, "");
        let tree_scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&tree)
            .build();
        nav.append(&tree_scroll);
        let hints = panel(Vertical, 7, "hint");
        sidebar.append(&hints);
        let new = Button::with_label("新建并粘贴");
        new.add_css_class("primary");
        hints.append(&new);
        for (action, key) in [("追加回答", "Ctrl + V"), ("新建并粘贴", "Ctrl + Shift + V")]
        {
            let row = panel(Horizontal, 4, "quiet");
            let text = label(action, "");
            text.set_hexpand(true);
            row.append(&text);
            row.append(&label(key, ""));
            hints.append(&row)
        }
        let main = panel(Vertical, 0, "");
        main.set_hexpand(true);
        shell.append(&main);
        let page = panel(Vertical, 0, "");
        page.set_valign(Align::Start);
        page.set_margin_bottom(30);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&page)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        if let Some(v) = scroll.child().and_downcast::<gtk::Viewport>() {
            v.set_scroll_to_focus(false)
        }
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&scroll));
        let selection = select::Selection::new(&overlay);
        main.append(&overlay);
        let chat = chat::Side::new(history, &path);
        shell.append(&outline.panel);
        shell.append(&chat.panel);
        let foot = panel(Horizontal, 8, "foot");
        let count = label("", "");
        let status = label("", "status");
        status.set_hexpand(true);
        status.set_xalign(1.);
        status.set_ellipsize(pango::EllipsizeMode::End);
        status.set_max_width_chars(40);
        foot.append(&count);
        foot.append(&status);
        main.append(&foot);
        let u = Rc::new(Self {
            win,
            config_path: path,
            chat,
            selection,
            cfg: RefCell::new(c),
            doc: RefCell::new(None),
            css,
            sidebar,
            brand,
            open_sidebar,
            tree,
            workspace: workspace::Workspace::new(tree_scroll),
            outline,
            expanded: RefCell::new(HashSet::new()),
            rootname,
            file,
            folder,
            count,
            status,
            zoom,
            themes,
            page,
            scroll,
            rows: RefCell::new(vec![]),
            viewport: Default::default(),
            folded: RefCell::new(vec![]),
            revision: Cell::new(0),
            restoring: Cell::new(false),
            restore_id: Cell::default(),
        });
        u.selection_setup();
        u.chat_setup();
        on(&hide, &u, |u| u.toggle_side());
        on(&u.open_sidebar, &u, |u| u.toggle_side());
        on(&choose, &u, |u| u.choose(None));
        on(&refresh, &u, |u| u.refresh());
        u.setup_workspace();
        u.setup_outline();
        on(&add_folder, &u, |u| u.mkdir());
        on(&new, &u, |u| u.paste(true));
        on(&minus, &u, |u| u.appearance(-1, None));
        on(&plus, &u, |u| u.appearance(1, None));
        for (i, b) in u.themes.iter().enumerate() {
            on(b, &u, move |u| u.appearance(0, Some(i)))
        }
        let key = gtk::EventControllerKey::new();
        key.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(&u);
        key.connect_key_pressed(move |_, key, _, mods| {
            if key == gdk::Key::Escape && weak.upgrade().is_some_and(|u| u.workspace.cancel()) {
                return glib::Propagation::Stop;
            }
            if mods.contains(gdk::ModifierType::CONTROL_MASK)
                && let Some(u) = weak.upgrade()
            {
                match key.to_lower() {
                    gdk::Key::a | gdk::Key::c if u.copy_key(key.to_lower()) => {}
                    gdk::Key::v if u.editing_chat() => return glib::Propagation::Proceed,
                    gdk::Key::v => u.paste(mods.contains(gdk::ModifierType::SHIFT_MASK)),
                    gdk::Key::q => u.win.close(),
                    gdk::Key::o => u.choose(None),
                    gdk::Key::b => u.toggle_side(),
                    gdk::Key::equal | gdk::Key::plus => u.appearance(1, None),
                    gdk::Key::minus => u.appearance(-1, None),
                    _ => return glib::Propagation::Proceed,
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        u.win.add_controller(key);
        let weak = Rc::downgrade(&u);
        u.win.connect_close_request(move |_| {
            if let Some(u) = weak.upgrade() {
                u.close_chat();
                u.remember();
                u.save();
            }
            glib::Propagation::Proceed
        });
        u.setup_viewport();
        let weak = Rc::downgrade(&u);
        u.scroll.hadjustment().connect_page_size_notify(move |adj| {
            if let Some(u) = weak.upgrade() {
                let gap = ((adj.page_size() as i32 - 690) / 2).max(24);
                if u.page.margin_start() != gap {
                    u.page.set_margin_start(gap);
                    u.page.set_margin_end(gap)
                }
            }
        });
        u.apply_style();
        u.show_side();
        let (root, file) = {
            let c = u.cfg.borrow();
            (c.root.clone(), c.file.clone())
        };
        if root.is_dir() {
            u.expand_current();
            if let Some(p) = file.filter(|p| p.starts_with(&root)) {
                u.open(p);
            } else {
                u.refresh();
                u.rebuild(None)
            }
        } else {
            u.cfg.borrow_mut().file = None;
            u.rebuild(None);
            if !root.as_os_str().is_empty() {
                u.error("上次目录不可用，请重新选择文件夹")
            }
        }
        u.win.present();
        u
    }
    fn style(&self) -> Style {
        let c = self.cfg.borrow();
        Style {
            size: c.size,
            theme: c.theme,
        }
    }
    fn apply_style(&self) {
        let s = self.style();
        self.css.load_from_string(&style::css(s));
        self.zoom.set_text(&s.size.to_string());
        for (i, b) in self.themes.iter().enumerate() {
            if i == s.theme {
                b.set_icon_name("object-select-symbolic");
                b.add_css_class("chosen")
            } else {
                b.set_child(None::<&gtk::Widget>);
                b.remove_css_class("chosen")
            }
        }
    }
    fn appearance(self: &App, delta: i32, theme: Option<usize>) {
        self.remember();
        {
            let mut c = self.cfg.borrow_mut();
            c.size = (c.size + delta).clamp(14, 24);
            if let Some(t) = theme {
                c.theme = t
            }
        }
        self.apply_style();
        self.rebuild(None);
        self.draw_chat();
        self.save()
    }
    fn show_side(&self) {
        let yes = self.cfg.borrow().sidebar && !self.chat.collapsed.get();
        self.sidebar.set_visible(yes);
        self.brand.set_visible(yes);
        self.open_sidebar.set_visible(!yes)
    }
    fn toggle_side(self: &App) {
        self.remember();
        let side = self.sidebar.is_visible();
        self.chat.collapsed.set(false);
        self.cfg.borrow_mut().sidebar = !side;
        self.show_side();
        self.restore_position(None);
        self.save()
    }
    fn save(&self) {
        let mut c = self.cfg.borrow_mut();
        if self.win.is_mapped() && !self.win.is_maximized() {
            (c.width, c.height) = self.win.default_size()
        }
        if let Err(e) = c.save(&self.config_path) {
            self.error(&format!("偏好未保存：{e}"))
        }
    }
    fn status(&self, text: &str) {
        self.status.set_text(text);
        self.status.set_tooltip_text(Some(text));
        self.status.remove_css_class("problem")
    }
    fn error(&self, text: &str) {
        self.status(text);
        self.status.add_css_class("problem")
    }
}
fn main() -> glib::ExitCode {
    // Set before GTK or any worker thread starts. Respect explicit user overrides.
    if std::env::var_os("GSK_RENDERER").is_none() {
        // SAFETY: this is the single-threaded entry point, before initializing GTK.
        unsafe {
            std::env::set_var("GSK_RENDERER", "cairo");
            if std::env::var_os("GDK_DISABLE").is_none() {
                std::env::set_var("GDK_DISABLE", "gl,vulkan")
            }
        }
    }
    let app = gtk::Application::builder()
        .application_id("io.local.Shiye")
        .build();
    let holder: Rc<RefCell<Option<App>>> = Rc::default();
    app.connect_activate(move |app| {
        if let Some(u) = holder.borrow().as_ref() {
            u.win.present();
            return;
        }
        let path = glib::user_config_dir().join("shiye/preferences.json");
        let cfg = match Config::read(&path) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("无法读取配置：{e}");
                if path.exists() {
                    let _ = fs::copy(&path, path.with_extension("json.bak"));
                }
                Config::default()
            }
        };
        let u = Ui::build(app, cfg, path);
        *holder.borrow_mut() = Some(u)
    });
    app.run()
}
#[cfg(test)]
mod performance;
#[cfg(test)]
mod smoke;
