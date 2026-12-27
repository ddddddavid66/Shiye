use super::*;
fn wait() {
    let end = std::time::Instant::now() + std::time::Duration::from_millis(320);
    while std::time::Instant::now() < end {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(2))
    }
}
fn snapshot(u: &App, n: &str) {
    let Some(dir) = std::env::var_os("SHIYE_SHOTS") else {
        return;
    };
    let paint = gtk::WidgetPaintable::new(Some(&u.win));
    let snap = gtk::Snapshot::new();
    paint.snapshot(&snap, u.win.width().into(), u.win.height().into());
    let Some(node) = snap.to_node() else {
        println!("skipped {n}");
        return;
    };
    let renderer = u.win.renderer().unwrap();
    let tex = renderer.render_texture(node, None);
    tex.save_to_png(PathBuf::from(dir).join(n)).unwrap()
}
fn pss(step: &str) {
    let s = fs::read_to_string("/proc/self/smaps_rollup").unwrap();
    println!(
        "{} {}",
        step,
        s.lines().find(|l| l.starts_with("Pss:")).unwrap()
    )
}
#[test]
#[ignore = "Requires an isolated GTK display and clipboard"]
fn roundtrip() {
    assert_eq!(
        std::env::var("DISPLAY").unwrap(),
        std::env::var("SHIYE_ISOLATED_DISPLAY").unwrap()
    );
    gtk::init().unwrap();
    let app = gtk::Application::builder()
        .application_id("io.local.Shiye.Smoke")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gio::Cancellable>).unwrap();
    let sandbox = tempfile::tempdir().unwrap();
    let temp = tempfile::Builder::new()
        .prefix("我的对话")
        .rand_bytes(0)
        .tempdir_in(sandbox.path())
        .unwrap();
    let path = temp.path().join("config.json");
    let u = Ui::build(&app, Config::default(), path.clone());
    wait();
    snapshot(&u, "empty.png");
    pss("idle");
    let dir = temp.path().join("编程学习");
    fs::create_dir(&dir).unwrap();
    fs::create_dir(temp.path().join("数学笔记")).unwrap();
    fs::write(
        dir.join("Rust 所有权.md"),
        "## 关于借用\n\n借用不转移所有权。",
    )
    .unwrap();
    fs::write(dir.join("Linux 常用命令.md"), "## 查看磁盘用量").unwrap();
    fs::create_dir(temp.path().join("阅读摘录")).unwrap();
    u.cfg.borrow_mut().root = temp.path().into();
    u.cfg.borrow_mut().dir = dir.clone();
    u.expand_current();
    u.refresh();
    let sample = r#"## 为什么要用异步编程？

假设你要同时下载三张图片。同步程序会等第一张下载完成，再开始第二张。**异步程序可以利用等待的时间**，先把另外两个请求也发出去。

```python
import asyncio

async def main():
    await asyncio.gather(
        download("山.jpg"),
        download("海.jpg"),
        download("云.jpg"),
    )
```"#;
    let math = r#"## 这样能节省多少时间？

如果三次下载分别需要 2 秒、3 秒和 5 秒，依次执行要 **10 秒**。假设带宽足够，三次下载可以同时进行，总耗时就接近最慢的那一次。

$$ T \approx \max(2,3,5) = 5\,s $$

这里的 `await` 只暂停当前协程，事件循环仍可以运行其他任务。

行内公式 $x^2+1$ 可以正常阅读。还有一个分式 $\frac{1}{2}$ 。

|语言|用法|
|---|---|
|Rust|借用|
|Python|异步|

> 一条引用

- 文字一
- 文字二

$$\begin{pmatrix} 1&2\\3&4\end{pmatrix}$$

$$\bogus{1}$$"#;
    let cb = WidgetExt::clipboard(&u.win);
    cb.set_text(sample);
    u.paste(false);
    wait();
    assert_eq!(u.blocks().len(), 1);
    cb.set_text(math);
    u.paste(false);
    wait();
    assert_eq!(u.blocks().len(), 2);
    pss("two");
    u.scroll.vadjustment().set_value(0.);
    wait();
    snapshot(&u, "day.png");
    u.appearance(0, Some(1));
    wait();
    snapshot(&u, "cool.png");
    u.appearance(2, Some(2));
    wait();
    u.toggle_side();
    wait();
    let adj = u.scroll.vadjustment();
    adj.set_value(adj.upper());
    wait();
    snapshot(&u, "night.png");
    assert!(adj.value() > 0.);
    let pos = adj.value();
    u.remember();
    u.save();
    let restored = Config::read(&path).unwrap();
    let file = restored.file.clone().unwrap();
    assert_eq!(restored.size, 18);
    assert_eq!(restored.theme, 2);
    assert!(!restored.sidebar);
    u.win.close();
    drop(u);
    wait();
    let u = Ui::build(&app, restored, path.clone());
    wait();
    println!(
        "mapped {} restoring {} upper {}",
        u.win.is_mapped(),
        u.restoring.get(),
        u.scroll.vadjustment().upper()
    );
    let current = u.scroll.vadjustment().value();
    println!("scroll {} => {}", pos, current);
    assert!((current - pos).abs() < 30.);
    assert_eq!(u.blocks().len(), 2);
    // Exercise actual buttons, including their weak callbacks and redraws.
    let click = |tip: &str| {
        fn find(w: gtk::Widget, tip: &str) -> Option<Button> {
            if w.tooltip_text().as_deref() == Some(tip) {
                return w.downcast().ok();
            }
            let mut child = w.first_child();
            while let Some(c) = child {
                child = c.next_sibling();
                if let Some(b) = find(c, tip) {
                    return Some(b);
                }
            }
            None
        }
        let button = find(u.page.clone().upcast(), tip).unwrap_or_else(|| panic!("{tip}"));
        button.emit_clicked();
        wait()
    };
    click("折叠或展开回答");
    assert_eq!(u.folded.borrow().as_slice(), [0]);
    click("折叠或展开回答");
    assert!(u.folded.borrow().is_empty());
    click("下移");
    assert_eq!(u.blocks()[1], sample);
    click("上移");
    assert_eq!(u.blocks()[0], sample);
    click("复制这条回答的 Markdown");
    let copy = glib::MainContext::default()
        .block_on(crate::clipboard::read(cb.clone()))
        .unwrap();
    assert_eq!(copy, sample);
    click("编辑回答");
    let editor = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.title().as_deref() == Some("编辑回答"))
        .unwrap();
    let txt = editor
        .child()
        .unwrap()
        .first_child()
        .unwrap()
        .first_child()
        .unwrap()
        .next_sibling()
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap()
        .child()
        .unwrap()
        .downcast::<gtk::TextView>()
        .unwrap();
    txt.buffer().set_text("## 已编辑\n\n保存后生效");
    editor
        .default_widget()
        .unwrap()
        .downcast::<Button>()
        .unwrap()
        .emit_clicked();
    wait();
    assert!(Document::open(file.clone()).unwrap().blocks[0].starts_with("## 已编辑"));
    let provider = gdk::ContentProvider::for_bytes(
        "text/html",
        &glib::Bytes::from_static(b"<h2>Paste</h2><p><strong>Bold</strong></p>"),
    );
    cb.set_content(Some(&provider)).unwrap();
    u.paste(false);
    wait();
    assert!(u.blocks().last().unwrap().contains("**Bold**"));
    let mut blocks = u.blocks();
    for _ in 0..160 {
        blocks.push(sample.to_string())
    }
    u.commit(blocks, Some(75)).unwrap();
    wait();
    pss("long");
    assert!(u.rows.borrow()[75].first_child().is_some());
    assert!(u.rows.borrow()[10].first_child().is_none());
    for _ in 0..10 {
        u.open(dir.join("Rust 所有权.md"));
        u.open(file.clone());
    }
    wait();
    pss("switch");
    u.open(dir.join("Rust 所有权.md"));
    wait();
    pss("short again");
    cb.set_text(sample);
    u.paste(true);
    wait();
    assert_ne!(u.cfg.borrow().file.as_ref().unwrap(), &file);
    let before = u.cfg.borrow().file.clone().unwrap();
    let dest = temp.path().join("数学笔记");
    u.relocate(&before, &dest).unwrap();
    wait();
    assert!(!before.exists());
    assert_eq!(
        u.cfg.borrow().file.as_ref().unwrap().parent().unwrap(),
        dest
    );
    let last = u.cfg.borrow().file.clone().unwrap();
    u.win.close();
    drop(u);
    wait();
    fs::remove_file(last).unwrap();
    let u = Ui::build(&app, Config::read(&path).unwrap(), path);
    wait();
    assert!(u.doc.borrow().is_none());
    assert!(u.cfg.borrow().file.is_none());
    u.win.close();
}
