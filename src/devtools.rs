//! Debug builds only: `CROWMD_SCRIPT="sleep 1200; shot /tmp/a.png; action win.mode-3; ..."`
//! drives the first window and saves screenshots, for
//! checking the look without a human at the keyboard.

use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use gtk::gio;

use crate::settings;
use crate::window;

fn shot(path: &str) {
    let Some(w) = window::all().into_iter().next() else { return };
    let win = &w.win;
    let (width, height) = (win.width(), win.height());
    let paintable = gtk::WidgetPaintable::new(Some(win));
    let snap = gtk::Snapshot::new();
    // At the display's scale, so GDK_SCALE=2 gives a sharp 2x image.
    let scale = win.scale_factor() as f32;
    snap.scale(scale, scale);
    paintable.snapshot(&snap, width as f64, height as f64);
    let Some(node) = snap.to_node() else { return };
    let Some(renderer) = win.native().and_then(|n| n.renderer()) else { return };
    let texture = renderer.render_texture(&node, None);
    if let Err(e) = texture.save_to_png(path) {
        eprintln!("shot {path}: {e}");
    } else {
        eprintln!("shot {path} {width}x{height}");
    }
}

fn run(steps: Vec<String>, app: adw::Application) {
    let mut steps = steps;
    if steps.is_empty() {
        return;
    }
    let step = steps.remove(0);
    if !step.starts_with("wait") {
        eprintln!("script: {step} (windows: {})", window::all().len());
    }
    let (cmd, arg) = step.split_once(' ').map(|(a, b)| (a, b.trim())).unwrap_or((step.as_str(), ""));
    let mut delay = 30u64;
    let w = window::all().into_iter().next();
    let tab = w.as_ref().and_then(|w| w.tab());
    match cmd {
        "sleep" => delay = arg.parse().unwrap_or(500),
        "shot" => shot(arg),
        "action" => {
            if let Some(w) = &w {
                let (scope, name) = arg.split_once('.').unwrap_or(("win", arg));
                let group: Option<gio::ActionGroup> = if scope == "app" {
                    Some(app.clone().upcast())
                } else {
                    Some(w.win.clone().upcast())
                };
                if let Some(g) = group {
                    g.activate_action(name, None);
                }
            }
        }
        "type" => {
            if let Some(tab) = &tab {
                let text = arg.replace("\\n", "\n");
                tab.editor.buffer.insert_at_cursor(&text);
            }
        }
        "text" => {
            if let Some(tab) = &tab {
                let buf = &tab.editor.buffer;
                let it = buf.iter_at_mark(&buf.get_insert());
                let (start, end) = buf.bounds();
                let sel = buf.selection_bounds().map(|(a, b)| buf.text(&a, &b, true).to_string());
                eprintln!("text {arg}: {:?} caret={} selection={sel:?}", buf.text(&start, &end, true).as_str(), it.offset());
            }
        }
        "pos" => {
            if let Some(tab) = &tab {
                let buf = &tab.editor.buffer;
                let it = buf.iter_at_mark(&buf.get_insert());
                let (caret, _) = tab.editor.view.cursor_locations(Some(&it));
                eprintln!("pos {arg}: line={} col={} y={}", it.line(), it.line_offset(), caret.y());
            }
        }
        "key" => {
            let _ = std::process::Command::new("xdotool").args(["key", "--delay", "60"]).args(arg.split_whitespace()).status();
        }
        "sh" => {
            let _ = std::process::Command::new("sh").arg("-c").arg(arg).spawn();
        }
        "trace" => {
            if let Some(tab) = &tab {
                let adj = tab.editor.scroller.vadjustment();
                let start = std::time::Instant::now();
                let until = arg.parse::<u64>().unwrap_or(500);
                tab.editor.scroller.add_tick_callback(move |_, _| {
                    let t = start.elapsed().as_millis() as u64;
                    eprintln!("trace {t:4} ms  y={:.1}", adj.value());
                    if t < until { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
                });
            }
        }
        "erase" => {
            if let Some(tab) = &tab {
                let buf = &tab.editor.buffer;
                let mut end = buf.iter_at_mark(&buf.get_insert());
                let mut start = end;
                start.backward_chars(arg.parse().unwrap_or(1));
                buf.delete(&mut start, &mut end);
            }
        }
        "verify" => {
            if let Some(tab) = &tab {
                match tab.editor.verify_retag() {
                    Ok(()) => eprintln!("verify: ok"),
                    Err(e) => eprintln!("verify: MISMATCH {e}"),
                }
            }
        }
        "goto" => {
            if let Some(tab) = &tab {
                tab.editor.goto_line(arg.parse().unwrap_or(0));
            }
        }
        "scroll" => {
            if let Some(tab) = &tab {
                tab.editor.scroll_to_line(arg.parse().unwrap_or(0.0));
            }
        }
        "open" => {
            if let Some(w) = w.clone() {
                let f = gio::File::for_path(arg);
                glib::spawn_future_local(async move { w.open_file(f).await });
            }
        }
        "js" => {
            if let Some(w) = &w {
                use webkit::prelude::*;
                w.preview.webview.evaluate_javascript(arg, None, None, None::<&gio::Cancellable>, |r| match r {
                    Ok(v) => eprintln!("js => {}", v.to_json(0).map(|s| s.to_string()).unwrap_or_default()),
                    Err(e) => eprintln!("js error: {e}"),
                });
            }
        }
        "tabs" => {
            for (i, w) in window::all().iter().enumerate() {
                let current = w.tab();
                for t in w.all_tabs() {
                    let on = current.as_ref().is_some_and(|c| std::rc::Rc::ptr_eq(c, &t));
                    let dirty = if t.is_modified() { " modified" } else { "" };
                    let (line, col) = t.pos.get();
                    eprintln!("tabs {arg}: window {i} {}{}{dirty} at {line}:{col}", if on { "> " } else { "  " }, t.name());
                }
            }
        }
        "detach" => {
            if let Some(w) = &w {
                w.detach();
            }
        }
        "attach" => {
            if let [first, .., last] = window::all().as_slice() {
                first.attach_from(last);
            }
        }
        "find" => {
            if let Some(w) = &w {
                w.find_text(arg);
            }
        }
        // Until that many tabs are open, in all windows, or until the document
        // of that name is on show; gives up after 10 s.
        "wait" => {
            let (want, tries) = arg.split_once(' ').unwrap_or((arg, "0"));
            let tries: u32 = tries.parse().unwrap_or(0);
            let open: usize = window::all().iter().map(|w| w.all_tabs().len()).sum();
            let there = match want.parse::<usize>() {
                Ok(n) => open == n,
                Err(_) => tab.as_ref().is_some_and(|t| t.name() == want),
            };
            if !there && tries < 200 {
                steps.insert(0, format!("wait {want} {}", tries + 1));
                delay = 50;
            } else if !there {
                eprintln!("wait: gave up on {want} ({open} tabs)");
            }
        }
        "palette" => settings::update(|s| s.palette = arg.to_string()),
        "style" => settings::update(|s| s.style = arg.to_string()),
        "vim" => settings::update(|s| s.vim = arg == "on"),
        "size" => {
            if let (Some(w), Some((a, b))) = (&w, arg.split_once('x')) {
                w.win.set_default_size(a.parse().unwrap_or(1200), b.parse().unwrap_or(800));
            }
        }
        "quit" => {
            for tab in window::all().iter().flat_map(|w| w.all_tabs()) {
                tab.editor.buffer.set_modified(false);
            }
            app.quit();
            return;
        }
        other => eprintln!("script: unknown step {other}"),
    }
    glib::timeout_add_local_once(Duration::from_millis(delay), move || run(steps, app));
}

pub fn start(app: &adw::Application) {
    let Ok(script) = std::env::var("CROWMD_SCRIPT") else { return };
    let steps: Vec<String> = script.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let app = app.clone();
    glib::timeout_add_local_once(Duration::from_millis(300), move || run(steps, app));
}
