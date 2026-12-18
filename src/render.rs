//! Write-mode renderings, made by a hidden WebKit view that runs the same
//! MathJax and Mermaid as the preview. Formulas come back as vector shapes;
//! diagrams as pictures.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use gtk::glib::{self, clone};
use gtk::{gdk, gio};
use gtk::prelude::*;
use webkit::prelude::*;

use crate::vector::{self, MathShape};

pub struct Rendered {
    pub texture: gdk::Texture,
    /// Size in CSS pixels of the drawing inside the texture.
    pub w: f32,
    pub h: f32,
    /// Texture pixels per CSS pixel.
    pub scale: f32,
}

enum Job {
    Math { key: u64, tex: String, display: bool },
    Diagram { key: u64, src: String, theme: String },
}

pub struct Renderer {
    pub webview: webkit::WebView,
    ready: Cell<bool>,
    busy: Cell<bool>,
    queue: RefCell<VecDeque<Job>>,
    queued: RefCell<HashSet<u64>>,
    maths: RefCell<HashMap<u64, Option<Rc<MathShape>>>>,
    diagrams: RefCell<HashMap<u64, Option<Rc<Rendered>>>>,
    theme: RefCell<String>,
    on_done: RefCell<Vec<Box<dyn Fn() -> bool>>>,
}

const WIDTH: i32 = 760;
/// Formulas converted per round trip.
const BATCH: usize = 48;

fn shell(nonce: &str) -> String {
    let assets = gio::File::for_path(crate::preview::assets_dir()).uri();
    format!(
        r#"<!DOCTYPE html>
<html data-assets="{assets}">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'nonce-{nonce}' file:; style-src 'unsafe-inline' file:; font-src file: data:; img-src data: file:">
<style>
  html, body {{ margin: 0; background: transparent; }}
  body {{ color: var(--fg, #deddda); font: 16px "Inter", "Cantarell", sans-serif; }}
  #out {{ display: inline-block; padding: 6px 8px; }}
</style>
<script nonce="{nonce}">
  window.MathJax = {{
    svg: {{ fontCache: "none" }},
    options: {{ enableMenu: false, enableAssistiveMml: false }},
    startup: {{ typeset: false }},
  }};
</script>
<script nonce="{nonce}" src="{assets}/mathjax/tex-svg-full.js"></script>
</head>
<body><div id="out"></div>
<script nonce="{nonce}" src="{assets}/render.js"></script>
</body>
</html>"#
    )
}

fn hash_of(parts: &[&dyn HashPart]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in parts {
        p.feed(&mut h);
    }
    h.finish()
}

trait HashPart {
    fn feed(&self, h: &mut std::collections::hash_map::DefaultHasher);
}
impl<T: Hash> HashPart for T {
    fn feed(&self, h: &mut std::collections::hash_map::DefaultHasher) {
        self.hash(h)
    }
}

impl Renderer {
    pub fn new() -> Rc<Renderer> {
        let settings = webkit::Settings::new();
        settings.set_enable_javascript(true);
        settings.set_allow_file_access_from_file_urls(true);
        let webview = webkit::WebView::builder().settings(&settings).build();
        webview.set_background_color(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.0));
        webview.set_size_request(WIDTH, 240);
        webview.set_halign(gtk::Align::Start);
        webview.set_valign(gtk::Align::Start);
        webview.set_can_target(false);
        webview.set_can_focus(false);
        webview.set_opacity(0.0);

        let r = Rc::new(Renderer {
            webview,
            ready: Cell::new(false),
            busy: Cell::new(false),
            queue: RefCell::new(VecDeque::new()),
            queued: RefCell::new(HashSet::new()),
            maths: RefCell::new(HashMap::new()),
            diagrams: RefCell::new(HashMap::new()),
            theme: RefCell::new(String::new()),
            on_done: RefCell::new(Vec::new()),
        });
        r.webview.connect_load_changed(clone!(
            #[weak]
            r,
            move |_, ev| {
                if ev == webkit::LoadEvent::Finished {
                    r.ready.set(true);
                    r.pump();
                }
            }
        ));
        let nonce = format!("{:x}", glib::random_int());
        r.webview.load_html(&shell(&nonce), Some("file:///"));
        r
    }

    /// `f` runs after each batch, until it returns `false`.
    pub fn connect_done(&self, f: impl Fn() -> bool + 'static) {
        self.on_done.borrow_mut().push(Box::new(f));
    }

    /// Diagrams take the theme's colors; formulas are colored when drawn.
    pub fn set_theme(&self, json: String) {
        if *self.theme.borrow() != json {
            *self.theme.borrow_mut() = json;
            self.diagrams.borrow_mut().clear();
        }
    }

    fn enqueue(self: &Rc<Self>, key: u64, job: impl FnOnce() -> Job) {
        if self.queued.borrow_mut().insert(key) {
            self.queue.borrow_mut().push_back(job());
            let r = self.clone();
            glib::idle_add_local_once(move || r.pump());
        }
    }

    /// The formula as vector shapes, or `None` while it is being laid out or
    /// if TeX rejected it: the editor then shows the source.
    pub fn math(self: &Rc<Self>, tex: &str, display: bool) -> Option<Rc<MathShape>> {
        let key = hash_of(&[&0u8, &tex, &display]);
        if let Some(hit) = self.maths.borrow().get(&key) {
            return hit.clone();
        }
        self.enqueue(key, || Job::Math { key, tex: tex.to_string(), display });
        None
    }

    /// The diagram as a picture, or `None` while drawing or on error.
    pub fn diagram(self: &Rc<Self>, src: &str) -> Option<Rc<Rendered>> {
        if self.theme.borrow().is_empty() {
            return None;
        }
        let theme = self.theme.borrow().clone();
        let key = hash_of(&[&1u8, &src, &theme]);
        if let Some(hit) = self.diagrams.borrow().get(&key) {
            return hit.clone();
        }
        self.enqueue(key, || Job::Diagram { key, src: src.to_string(), theme });
        None
    }

    fn done(self: &Rc<Self>) {
        self.busy.set(false);
        self.on_done.borrow_mut().retain(|cb| cb());
        self.pump();
    }

    fn pump(self: &Rc<Self>) {
        if !self.ready.get() || self.busy.get() {
            return;
        }
        let Some(job) = self.queue.borrow_mut().pop_front() else { return };
        match job {
            Job::Math { key, tex, display } => {
                // Gather the other queued formulas into the same call.
                let mut batch = vec![(key, tex, display)];
                let mut queue = self.queue.borrow_mut();
                let mut rest = VecDeque::new();
                while let Some(j) = queue.pop_front() {
                    match j {
                        Job::Math { key, tex, display } if batch.len() < BATCH => batch.push((key, tex, display)),
                        other => rest.push_back(other),
                    }
                }
                *queue = rest;
                drop(queue);
                self.run_math(batch);
            }
            Job::Diagram { key, src, theme } => {
                if theme != *self.theme.borrow() {
                    self.queued.borrow_mut().remove(&key);
                    let r = self.clone();
                    glib::idle_add_local_once(move || r.pump());
                    return;
                }
                self.run_diagram(key, src, theme);
            }
        }
    }

    fn run_math(self: &Rc<Self>, batch: Vec<(u64, String, bool)>) {
        self.busy.set(true);
        let items: Vec<(String, bool)> = batch.iter().map(|(_, t, d)| (t.clone(), *d)).collect();
        let args = glib::VariantDict::new(None);
        args.insert("json", serde_json::to_string(&items).unwrap_or_default().as_str());
        self.webview.call_async_javascript_function(
            "return await crowmdMath(JSON.parse(json));",
            Some(&args.end()),
            None,
            None,
            None::<&gio::Cancellable>,
            clone!(
                #[weak(rename_to = r)]
                self,
                move |res| {
                    let answers: Vec<serde_json::Value> = res
                        .ok()
                        .and_then(|v| serde_json::from_str(&v.to_str()).ok())
                        .unwrap_or_default();
                    for (i, (key, _, _)) in batch.iter().enumerate() {
                        let shape = answers
                            .get(i)
                            .and_then(|a| a.get("svg"))
                            .and_then(|s| s.as_str())
                            .and_then(|s| vector::math_from_svg(s).ok())
                            .map(Rc::new);
                        r.queued.borrow_mut().remove(key);
                        r.maths.borrow_mut().insert(*key, shape);
                    }
                    if r.maths.borrow().len() > 4000 {
                        r.maths.borrow_mut().clear();
                    }
                    r.done();
                }
            ),
        );
    }

    fn run_diagram(self: &Rc<Self>, key: u64, src: String, theme: String) {
        self.busy.set(true);
        let args = glib::VariantDict::new(None);
        args.insert("src", src.as_str());
        args.insert("theme", theme.as_str());
        args.insert("maxWidth", (WIDTH - 24) as f64);
        let finish = move |r: &Rc<Renderer>, out: Option<Rc<Rendered>>| {
            r.queued.borrow_mut().remove(&key);
            if r.diagrams.borrow().len() > 200 {
                r.diagrams.borrow_mut().clear();
            }
            r.diagrams.borrow_mut().insert(key, out);
            r.done();
        };
        self.webview.call_async_javascript_function(
            "return await crowmdDiagram(src, theme, maxWidth);",
            Some(&args.end()),
            None,
            None,
            None::<&gio::Cancellable>,
            clone!(
                #[weak(rename_to = r)]
                self,
                move |res| {
                    let size = res
                        .ok()
                        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v.to_str()).ok())
                        .and_then(|v| Some((v.get("w")?.as_f64()? as f32, v.get("h")?.as_f64()? as f32)));
                    let Some((w, h)) = size.filter(|(w, h)| *w > 1.0 && *h > 1.0) else {
                        finish(&r, None);
                        return;
                    };
                    r.webview.snapshot(
                        webkit::SnapshotRegion::FullDocument,
                        webkit::SnapshotOptions::TRANSPARENT_BACKGROUND,
                        None::<&gio::Cancellable>,
                        clone!(
                            #[weak]
                            r,
                            move |tex| {
                                let out = tex.ok().map(|texture| {
                                    let css_w = r.webview.width().max(1) as f32;
                                    let scale = (texture.width() as f32 / css_w).max(1.0);
                                    Rc::new(Rendered { texture, w, h, scale })
                                });
                                finish(&r, out);
                            }
                        ),
                    );
                }
            ),
        );
    }
}
