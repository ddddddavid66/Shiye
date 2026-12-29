//! Opt-in Linux GTK benchmark. All writes are confined to a temporary library.
use super::*;
use std::time::{Duration, Instant};

fn pause(ms: u64) {
    let l = glib::MainLoop::new(None, false);
    let stop = l.clone();
    glib::timeout_add_local_once(Duration::from_millis(ms), move || stop.quit());
    l.run();
}
fn cpu() -> u64 {
    let s = fs::read_to_string("/proc/self/stat").unwrap();
    s.rsplit_once(") ")
        .unwrap()
        .1
        .split_whitespace()
        .skip(11)
        .take(2)
        .map(|v| v.parse::<u64>().unwrap())
        .sum()
}
fn sample(u: &App, stage: &str) {
    let s = fs::read_to_string("/proc/self/smaps_rollup").unwrap();
    let kb = |k: &str| {
        s.lines()
            .find(|l| l.starts_with(k))
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u64>()
            .unwrap()
    };
    fn walk(w: &gtk::Widget, c: &mut [usize; 3]) {
        c[0] += 1;
        c[1] += usize::from(w.is::<gtk::TextView>());
        c[2] += usize::from(w.is::<gtk::Picture>());
        let mut next = w.first_child();
        while let Some(v) = next {
            next = v.next_sibling();
            walk(&v, c)
        }
    }
    let mut counts = [0; 3];
    walk(u.page.upcast_ref(), &mut counts);
    println!(
        "mem {stage} rss={} pss={} private={} widgets={} views={} pictures={} formulas={} upper={}",
        kb("Rss:"),
        kb("Pss:"),
        kb("Private_Clean:") + kb("Private_Dirty:"),
        counts[0],
        counts[1],
        counts[2],
        render::RENDERS.get(),
        u.scroll.vadjustment().upper()
    );
}
#[test]
#[ignore = "needs isolated display, SHIYE_BENCH_FILE and Linux procfs"]
fn memory_profile() {
    assert_eq!(
        std::env::var("DISPLAY").unwrap(),
        std::env::var("SHIYE_ISOLATED_DISPLAY").unwrap()
    );
    gtk::init().unwrap();
    let app = gtk::Application::builder()
        .application_id("io.local.Shiye.Benchmark")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gio::Cancellable>).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let file = root.join("long.md");
    let short = root.join("short.md");
    fs::copy(std::env::var_os("SHIYE_BENCH_FILE").unwrap(), &file).unwrap();
    fs::write(&short, "# short\n\nexample").unwrap();
    let cfg = Config {
        root: root.into(),
        dir: root.into(),
        outline: std::env::var_os("SHIYE_HIDE_OUTLINE").is_none(),
        ..Default::default()
    };
    let u = Ui::build(&app, cfg, root.join("prefs.json"));
    pause(400);
    println!("renderer {:?}", u.win.renderer().unwrap().type_());
    sample(&u, "idle");
    let cpu0 = cpu();
    let t = Instant::now();
    u.open(file.clone());
    let build = t.elapsed().as_millis();
    let first = Rc::new(Cell::new(0));
    let time = first.clone();
    let frames = Cell::new(0);
    u.page.add_tick_callback(move |_, _| {
        frames.set(frames.get() + 1);
        if frames.get() == 2 {
            time.set(t.elapsed().as_millis());
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
    pause(800);
    println!(
        "open build_ms={build} first_frame_ms={} cpu_ticks={}",
        first.get(),
        cpu() - cpu0
    );
    sample(&u, "open");
    let delay = std::env::var("SHIYE_BENCH_MS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30000);
    let cpu0 = cpu();
    let clock = u.win.frame_clock().unwrap();
    let counter = clock.frame_counter();
    pause(delay);
    println!("idle_frames={}", clock.frame_counter() - counter);
    println!("rest ms={delay} cpu_ticks={}", cpu() - cpu0);
    sample(&u, "rest");
    let a = u.scroll.vadjustment();
    let mut frames = vec![];
    let cpu0 = cpu();
    for i in 0..90 {
        let now = Instant::now();
        a.set_value(a.value() + if i < 70 { 42. } else { -35. });
        pause(17);
        frames.push(now.elapsed().as_micros())
    }
    pause(280);
    frames.sort_unstable();
    println!(
        "scroll cpu_ticks={} p95_step_us={} max_step_us={}",
        cpu() - cpu0,
        frames[85],
        frames[89]
    );
    sample(&u, "scroll");
    a.set_value(a.upper());
    pause(480);
    sample(&u, "bottom");
    let old = u
        .rows
        .borrow()
        .iter()
        .find_map(|r| r.first_child())
        .unwrap()
        .downgrade();
    u.open(short.clone());
    pause(400);
    sample(&u, "short");
    assert!(old.upgrade().is_none(), "old row retained");
    if std::env::var_os("SHIYE_SWITCH").is_some() {
        for i in 0..10 {
            u.open(file.clone());
            pause(380);
            u.open(short.clone());
            pause(380);
            if [0, 4, 9].contains(&i) {
                sample(&u, &format!("cycle{}", i + 1))
            }
        }
    }
    u.win.close();
}
