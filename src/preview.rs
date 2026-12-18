//! The rendered side: a transparent WebKit view fed with HTML rendered in Rust.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;

use gtk::glib::{self, clone};
use gtk::{gdk, gio};
use gtk::prelude::*;
use webkit::prelude::*;

mod gen {
    include!(concat!(env!("OUT_DIR"), "/assets_gen.rs"));
}

/// Unpack the preview's files (MathJax, Mermaid, CSS, JS) once per build.
pub fn assets_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = glib::user_cache_dir().join("crowmd").join(format!("web-{}", gen::HASH));
        if !dir.join(".complete").exists() {
            for (rel, packed, bytes) in gen::FILES {
                let p = dir.join(rel);
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let data = if *packed {
                    miniz_oxide::inflate::decompress_to_vec(bytes).unwrap_or_default()
                } else {
                    bytes.to_vec()
                };
                let _ = std::fs::write(&p, data);
            }
            let _ = std::fs::write(dir.join(".complete"), gen::HASH);
        }
        dir
    })
}

fn file_url(p: &Path) -> String {
    gio::File::for_path(p).uri().to_string()
}

fn shell(base: &str, nonce: &str) -> String {
    let assets = file_url(assets_dir());
    format!(
        r#"<!DOCTYPE html>
<html data-assets="{assets}">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'nonce-{nonce}' file:; style-src 'unsafe-inline' file:; img-src file: data: https: http:; font-src file: data:; media-src file: https:">
<base href="{base}">
<link rel="stylesheet" href="{assets}/preview.css">
<script nonce="{nonce}">
  window.MathJax = {{
    svg: {{ fontCache: "local" }},
    options: {{ enableMenu: false, enableAssistiveMml: false }},
    startup: {{ typeset: false }},
  }};
</script>
<script nonce="{nonce}" src="{assets}/mathjax/tex-svg-full.js"></script>
</head>
<body class="serif">
<main id="Page"></main>
<div id="Empty">Nothing to preview yet</div>
<script nonce="{nonce}" src="{assets}/preview.js"></script>
</body>
</html>"#
    )
}

type Cb<T> = RefCell<Option<Box<dyn Fn(T)>>>;

pub struct Preview {
    pub webview: webkit::WebView,
    pub frame: gtk::Box,
    ready: Cell<bool>,
    base: RefCell<String>,
    pending_html: RefCell<Option<String>>,
    pending_theme: RefCell<Option<String>>,
    pending_line: Cell<Option<f64>>,
    on_scroll: Cb<f64>,
    on_task: Cb<usize>,
    on_jump: Cb<usize>,
    on_link: Cb<String>,
}

impl Preview {
    pub fn new() -> Rc<Preview> {
        let ucm = webkit::UserContentManager::new();
        ucm.register_script_message_handler("crowmd", None);
        let settings = webkit::Settings::new();
        settings.set_enable_javascript(true);
        settings.set_allow_file_access_from_file_urls(true);
        settings.set_enable_developer_extras(cfg!(debug_assertions));
        settings.set_enable_back_forward_navigation_gestures(false);
        settings.set_enable_smooth_scrolling(true);
        settings.set_default_font_family("Inter");
        settings.set_monospace_font_family("monospace");
        settings.set_enable_write_console_messages_to_stdout(cfg!(debug_assertions));

        let webview = webkit::WebView::builder()
            .user_content_manager(&ucm)
            .settings(&settings)
            .hexpand(true)
            .vexpand(true)
            .build();
        webview.set_background_color(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.0));

        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        frame.add_css_class("crowmd-preview-frame");
        frame.append(&webview);

        let p = Rc::new(Preview {
            webview,
            frame,
            ready: Cell::new(false),
            base: RefCell::new("file:///".into()),
            pending_html: RefCell::new(None),
            pending_theme: RefCell::new(None),
            pending_line: Cell::new(None),
            on_scroll: RefCell::new(None),
            on_task: RefCell::new(None),
            on_jump: RefCell::new(None),
            on_link: RefCell::new(None),
        });

        ucm.connect_script_message_received(
            Some("crowmd"),
            clone!(
                #[weak]
                p,
                move |_, value| {
                    let raw = value.to_str();
                    let Ok(msg) = serde_json::from_str::<serde_json::Value>(raw.as_str()) else { return };
                    p.message(&msg);
                }
            ),
        );

        p.webview.connect_decide_policy(clone!(
            #[weak]
            p,
            #[upgrade_or]
            false,
            move |_, decision, kind| p.decide(decision, kind)
        ));

        p.webview.connect_context_menu(|_, menu, _| {
            use webkit::ContextMenuAction as A;
            let keep = [A::Copy, A::CopyLinkToClipboard, A::CopyImageToClipboard, A::CopyImageUrlToClipboard, A::InspectElement];
            for item in menu.items() {
                if !keep.contains(&item.stock_action()) {
                    menu.remove(&item);
                }
            }
            menu.n_items() == 0
        });

        p.reload();
        p
    }

    fn reload(&self) {
        self.ready.set(false);
        let nonce = format!("{:x}", glib::random_int() as u64 * 0x9e3779b9 ^ glib::monotonic_time() as u64);
        let base = self.base.borrow().clone();
        self.webview.load_html(&shell(&base, &nonce), Some(&base));
    }

    fn js(&self, script: &str) {
        self.webview.evaluate_javascript(script, None, None, None::<&gio::Cancellable>, |r| {
            if let Err(e) = r {
                if cfg!(debug_assertions) {
                    eprintln!("preview js: {e}");
                }
            }
        });
    }

    fn message(&self, msg: &serde_json::Value) {
        match msg.get("t").and_then(|t| t.as_str()) {
            Some("ready") => {
                self.ready.set(true);
                // The folder may have changed while the page was loading.
                self.push_base();
                if let Some(t) = self.pending_theme.borrow_mut().take() {
                    self.js(&format!("crowmd.setTheme({t})"));
                }
                if let Some(h) = self.pending_html.borrow_mut().take() {
                    self.push_html(&h);
                }
                if let Some(l) = self.pending_line.take() {
                    self.scroll_to_line(l);
                }
            }
            Some("scroll") => {
                if let (Some(line), Some(cb)) = (msg.get("line").and_then(|l| l.as_f64()), self.on_scroll.borrow().as_ref()) {
                    cb(line - 1.0);
                }
            }
            Some("task") => {
                if let (Some(line), Some(cb)) = (msg.get("line").and_then(|l| l.as_u64()), self.on_task.borrow().as_ref()) {
                    cb(line.saturating_sub(1) as usize);
                }
            }
            Some("jump") => {
                if let (Some(line), Some(cb)) = (msg.get("line").and_then(|l| l.as_u64()), self.on_jump.borrow().as_ref()) {
                    cb(line.saturating_sub(1) as usize);
                }
            }
            Some("copy") => {
                if let (Some(text), Some(display)) = (msg.get("text").and_then(|t| t.as_str()), gdk::Display::default()) {
                    display.clipboard().set_text(text);
                }
            }
            _ => {}
        }
    }

    fn decide(&self, decision: &webkit::PolicyDecision, kind: webkit::PolicyDecisionType) -> bool {
        use webkit::PolicyDecisionType as K;
        if !matches!(kind, K::NavigationAction | K::NewWindowAction) {
            return false;
        }
        let Some(nav) = decision.downcast_ref::<webkit::NavigationPolicyDecision>() else { return false };
        let Some(mut action) = nav.navigation_action() else { return false };
        let Some(uri) = action.request().and_then(|r| r.uri()) else { return false };
        let uri = uri.to_string();
        let current = self.webview.uri().map(|u| u.to_string()).unwrap_or_default();
        let strip = |u: &str| u.split('#').next().unwrap_or("").to_string();
        let user = action.navigation_type() == webkit::NavigationType::LinkClicked || kind == K::NewWindowAction;
        if !user {
            // Our own load_html(): let it through. Anything else a page tries is blocked.
            if !self.ready.get() || strip(&uri) == strip(&current) {
                return false;
            }
            decision.ignore();
            return true;
        }
        if uri.contains('#') && strip(&uri) == strip(&current) {
            return false;
        }
        decision.ignore();
        if let Some(cb) = self.on_link.borrow().as_ref() {
            cb(uri);
        }
        true
    }

    fn push_html(&self, html: &str) {
        let json = serde_json::to_string(html).unwrap_or_else(|_| "\"\"".into());
        self.js(&format!("crowmd.update({json})"));
    }

    pub fn set_html(&self, html: String) {
        if self.ready.get() {
            self.push_html(&html);
        } else {
            *self.pending_html.borrow_mut() = Some(html);
        }
    }

    pub fn set_theme(&self, json: String) {
        if self.ready.get() {
            self.js(&format!("crowmd.setTheme({json})"));
        } else {
            *self.pending_theme.borrow_mut() = Some(json);
        }
    }

    pub fn set_base_dir(&self, dir: Option<&Path>) {
        let url = match dir {
            Some(d) => {
                let mut u = file_url(d);
                if !u.ends_with('/') {
                    u.push('/');
                }
                u
            }
            None => "file:///".to_string(),
        };
        if *self.base.borrow() == url {
            return;
        }
        *self.base.borrow_mut() = url;
        if self.ready.get() {
            self.push_base();
        }
    }

    fn push_base(&self) {
        let json = serde_json::to_string(&*self.base.borrow()).unwrap_or_default();
        self.js(&format!("crowmd.setBase({json})"));
    }

    /// 0-based, fractional source line.
    pub fn scroll_to_line(&self, line: f64) {
        if self.ready.get() {
            self.js(&format!("crowmd.scrollToLine({})", line + 1.0));
        } else {
            self.pending_line.set(Some(line));
        }
    }

    pub fn connect_scroll(&self, f: impl Fn(f64) + 'static) {
        *self.on_scroll.borrow_mut() = Some(Box::new(f));
    }
    pub fn connect_task(&self, f: impl Fn(usize) + 'static) {
        *self.on_task.borrow_mut() = Some(Box::new(f));
    }
    pub fn connect_jump(&self, f: impl Fn(usize) + 'static) {
        *self.on_jump.borrow_mut() = Some(Box::new(f));
    }
    pub fn connect_link(&self, f: impl Fn(String) + 'static) {
        *self.on_link.borrow_mut() = Some(Box::new(f));
    }

    pub fn print(&self, parent: &impl IsA<gtk::Window>) {
        let op = webkit::PrintOperation::new(&self.webview);
        op.run_dialog(Some(parent));
    }
}
