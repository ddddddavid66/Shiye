use super::*;
pub(crate) fn wait() {
    let end = std::time::Instant::now() + std::time::Duration::from_millis(320);
    while std::time::Instant::now() < end {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(2))
    }
}
pub(crate) fn snapshot(u: &App, n: &str) {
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
    table_regression(&u);
    fs::write(dir.join("第3章动态规划.pptx"), "").unwrap();
    let example = r#"## 0-1 背包

~~~text
这个物品我要不要拿？
~~~

$$\max\{不拿的价值,拿了之后的价值}$$

课件来源：:codex-file-citation{path="第3章动态规划.pptx" purpose="source"}"#;
    let example = example.replace(
        "第3章动态规划.pptx",
        dir.join("第3章动态规划.pptx").to_str().unwrap(),
    );
    u.insert(example, true);
    wait();
    snapshot(&u, "knapsack.png");
    {
        let row = u.rows.borrow()[0].first_child().unwrap();
        let body = row.last_child().unwrap();
        let link = body.last_child().unwrap().downcast::<Label>().unwrap();
        assert!(
            link.label().contains("href=\"file:///")
                && link.text().matches("🅟").count() == 1
                && !link.text().contains("codex-file")
                && link.text().contains("第3章动态规划.pptx"),
            "{}",
            link.label()
        );
        let equation = link.prev_sibling().unwrap().downcast::<Label>().unwrap();
        assert_eq!(equation.text(), "max{不拿的价值, 拿了之后的价值}");
    }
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
    u.paste(true);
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

fn table_regression(u: &App) {
    fs::write(u.cfg.borrow().dir.join("第6章线性规划.pptx"), "").unwrap();
    let md = r#"## 一、这一章到底在学什么？

|PPT 页码|内容|需要掌握的知识|
|---|---|---|
|1～3|动态规划基本思想|为什么要动态规划|
|4～15|矩阵连乘问题|如何划分子问题、寻找最小值|
|16～18|动态规划基本要素|最优子结构、重叠子问题、备忘录|
|19～24|最长公共子序列|如何根据两个序列建立二维表|
|25～34|0-1 背包问题|如何进行选择、填表和回溯|
|35～38|资源分配问题|如何分配有限资源|
|39|作业|课后练习|

我把你的 [第6章线性规划.pptx](<./第6章线性规划.pptx>) 全部看了一遍，共 29 页。

只有文件名时：第7章动态规划.pptx，也能看出文件类型。"#;
    u.insert(md.into(), true);
    wait();
    snapshot(u, "table.png");
    let row = u.rows.borrow()[0].first_child().unwrap();
    let body = row.last_child().unwrap();
    let table = body.first_child().unwrap();
    let next = table.next_sibling().unwrap();
    let grid = table
        .clone()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap()
        .child()
        .unwrap()
        .first_child()
        .unwrap();
    let gap = next.compute_bounds(&body).unwrap().y() as i32
        - grid.measure(gtk::Orientation::Vertical, grid.width()).0;
    println!(
        "TABLE {}x{} grid {}x{} gap {}",
        table.width(),
        table.height(),
        grid.width(),
        grid.height(),
        gap
    );
    assert!((10..=14).contains(&gap), "unexpected gap {gap}");

    let text = next.clone().downcast::<Label>().unwrap();
    assert!(text.label().contains("href=\"file:///"));
    let fallback = next.next_sibling().unwrap().downcast::<Label>().unwrap();
    for l in [&text, &fallback] {
        assert_eq!(l.text().matches('🅟').count(), 1);
    }
    assert!(fallback.label().contains("foreground=") && !fallback.label().contains("href="));
    for width in [790, 1110] {
        u.win.set_default_size(width, 790);
        wait();
        let gap = next.compute_bounds(&body).unwrap().y() as i32
            - grid.measure(gtk::Orientation::Vertical, grid.width()).0;
        println!("TABLE resized width {} gap {}", grid.width(), gap);
        assert!((10..=14).contains(&gap), "resize gap {gap}");
    }
}

#[test]
#[ignore = "Read a local Markdown sample in an isolated GTK display"]
fn sample_ui() {
    gtk::init().unwrap();
    let app = gtk::Application::builder()
        .application_id("io.local.Shiye.Sample")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gio::Cancellable>).unwrap();
    let base = tempfile::tempdir().unwrap();
    let temp = tempfile::Builder::new()
        .prefix("学习笔记")
        .rand_bytes(0)
        .tempdir_in(base.path())
        .unwrap();
    let u = Ui::build(&app, Config::default(), temp.path().join("config.json"));
    u.cfg.borrow_mut().root = temp.path().into();
    u.cfg.borrow_mut().dir = temp.path().into();
    let src = fs::read_to_string(std::env::var_os("SHIYE_SAMPLE").unwrap()).unwrap();
    assert_eq!(
        std::env::var("DISPLAY").unwrap(),
        std::env::var("SHIYE_ISOLATED_DISPLAY").unwrap()
    );
    let cb = WidgetExt::clipboard(&u.win);
    cb.set_text(&src);
    u.paste(true);
    wait();
    assert_eq!(u.blocks()[0].trim(), src.trim());
    u.save();
    let cfg = Config::read(&temp.path().join("config.json")).unwrap();
    u.win.close();
    drop(u);
    wait();
    let u = Ui::build(&app, cfg, temp.path().join("config.json"));
    wait();
    assert_eq!(u.blocks()[0].trim(), src.trim());
    wait();
    wait();
    snapshot(&u, "sample.png");
    fn inspect(w: &gtk::Widget, counts: &mut [usize; 5]) {
        if w.has_css_class("sheet") {
            counts[0] += 1;
            let sw = w.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
            assert!(
                (sw.height() - w.height()).abs() <= 2,
                "height of table {}",
                counts[0]
            );
        }
        if w.has_css_class("codebox") {
            counts[1] += 1;
            return;
        }
        if w.is::<gtk::Picture>() {
            counts[2] += 1;
        }
        if let Some(v) = w.downcast_ref::<gtk::TextView>() {
            let b = v.buffer();
            let mut it = b.start_iter();
            while !it.is_end() {
                if it.paintable().is_some() {
                    counts[3] += 1;
                }
                it.forward_char();
            }
            let visible = b.text(&b.start_iter(), &b.end_iter(), true);
            assert!(
                !visible.contains(['\u{fdd0}', '\u{fffc}', '$']),
                "{visible}"
            );
        }
        if let Some(l) = w.downcast_ref::<Label>() {
            assert!(!l.text().replace("$HOME", "").contains('$'), "{}", l.text());
        }
        if (w.is::<Label>() || w.is::<gtk::Grid>()) && w.tooltip_text().is_some() {
            counts[4] += 1;
        }
        let mut child = w.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            inspect(&c, counts);
        }
    }
    let mut counts = [0; 5];
    let mut table = 0;
    let count = u.viewport.sections.borrow()[0].pieces.len();
    for j in 0..count {
        u.restore_segment(Some(0), None, Some(j));
        wait();
        let body = u.viewport.sections.borrow()[0]
            .part(j)
            .expect("requested sample segment");
        inspect(body.upcast_ref(), &mut counts);
        let mut item = body.first_child();
        while let Some(w) = item {
            item = w.next_sibling();
            let inner = w.first_child().and_then(|c| c.first_child());
            let tooltip = w.tooltip_text().or_else(|| inner.as_ref()?.tooltip_text());
            let name = if inner.is_some_and(|g| g.has_css_class("sheet")) {
                table += 1;
                format!("table{table}")
            } else if let Some(t) = tooltip {
                if t.contains("bmatrix") {
                    "matrix".into()
                } else if t.contains("infty") {
                    "integral".into()
                } else if t.contains("cases") {
                    "cases".into()
                } else if t.contains("均值") || t.contains("时间复杂度") {
                    "boxed".into()
                } else if t.contains("需要") {
                    "times".into()
                } else {
                    continue;
                }
            } else {
                continue;
            };
            if table > 4 {
                continue;
            }
            let y = w.compute_bounds(&u.page).unwrap().y();
            u.scroll.vadjustment().set_value(y as f64 - 100.);
            wait();
            snapshot(&u, &format!("{name}.png"));
        }
    }
    println!("tables, code, display pictures, inline pictures, mixed formulas = {counts:?}");
    if src.trim() == include_str!("../examples/mixed.md").trim() {
        assert_eq!(counts[0], 4);
        assert_eq!(counts[3], 21);
        let html = r#"<h2>网页复制</h2><p><a href="https://example.org/">示例</a> 的均值 <span class="katex"><math><annotation encoding="application/x-tex">\bar x=\frac83</annotation></math><span>重复内容</span></span></p><table><thead><tr><th>指标</th><th>公式</th></tr></thead><tbody><tr><td>误差</td><td><math><annotation encoding="application/x-tex">|r_i|</annotation></math></td></tr></tbody></table>"#;
        let provider = gdk::ContentProvider::for_bytes(
            "text/html",
            &glib::Bytes::from_static(html.as_bytes()),
        );
        cb.set_content(Some(&provider)).unwrap();
        u.paste(false);
        wait();
        let blocks = u.blocks();
        assert_eq!(blocks.len(), 2);
        println!("HTML paste {}", blocks[1]);
        assert!(!blocks[1].contains("重复内容"));
        assert!(blocks[1].contains(r"$\vert r_i\vert$"));
        u.scroll
            .vadjustment()
            .set_value(u.scroll.vadjustment().upper());
        wait();
        snapshot(&u, "html.png");
        u.appearance(2, Some(2));
        wait();
        u.scroll.vadjustment().set_value(0.);
        wait();
        snapshot(&u, "night-test.png");
    }
}
