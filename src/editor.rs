//! The Markdown editor: buffer, styling tags, Write-mode concealment, vim
//! motions and formatting commands.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib::{self, clone};
use gtk::{gdk, pango};
use gtk::prelude::*;
use sourceview::prelude::*;

use crate::markdown::{self, Alert, BlockKind, Conceal, Doc, Span, Style};
use std::ops::Range;
use crate::render::Renderer;
use crate::vector::MathShape;
use crate::palette::{self, Role};
use crate::settings::Settings;
use crate::theme::Theme;
use crate::view::{Item, ItemKind, MdView, Paint, LINE_GAP};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VimMode {
    Off,
    Normal,
    Insert,
    Visual,
    Replace,
    Command,
}

impl VimMode {
    pub fn label(self) -> &'static str {
        match self {
            VimMode::Off => "",
            VimMode::Normal => "Normal",
            VimMode::Insert => "Insert",
            VimMode::Visual => "Visual",
            VimMode::Replace => "Replace",
            VimMode::Command => "Command",
        }
    }
    pub fn css(self) -> &'static str {
        match self {
            VimMode::Off | VimMode::Normal => "normal",
            VimMode::Insert => "insert",
            VimMode::Visual => "visual",
            VimMode::Replace => "replace",
            VimMode::Command => "command",
        }
    }
}

struct Tags {
    h: Vec<gtk::TextTag>,
    strong: gtk::TextTag,
    emph: gtk::TextTag,
    strike: gtk::TextTag,
    code: gtk::TextTag,
    link: gtk::TextTag,
    url: gtk::TextTag,
    image: gtk::TextTag,
    list: gtk::TextTag,
    task: gtk::TextTag,
    task_done: gtk::TextTag,
    done: gtk::TextTag,
    math: gtk::TextTag,
    html: gtk::TextTag,
    table: gtk::TextTag,
    meta: gtk::TextTag,
    footnote: gtk::TextTag,
    rule: gtk::TextTag,
    codeblock: gtk::TextTag,
    fence: gtk::TextTag,
    quote: gtk::TextTag,
    alert: Vec<(Alert, gtk::TextTag)>,
    tok: Vec<(Role, gtk::TextTag)>,
    marker: gtk::TextTag,
    hidden: gtk::TextTag,
}

impl Tags {
    fn new(buffer: &sourceview::Buffer) -> Tags {
        let table = buffer.tag_table();
        let mk = |name: &str| {
            let t = gtk::TextTag::new(Some(&format!("crowmd-{name}")));
            table.add(&t);
            t
        };
        // Creation order is priority order: later tags win.
        let quote = mk("quote");
        let codeblock = mk("codeblock");
        let table_t = mk("table");
        let meta = mk("meta");
        let h = (1..=6).map(|i| mk(&format!("h{i}"))).collect();
        let strong = mk("strong");
        let emph = mk("emph");
        let strike = mk("strike");
        let link = mk("link");
        let code = mk("code");
        let math = mk("math");
        let html = mk("html");
        let footnote = mk("footnote");
        let list = mk("list");
        let done = mk("done");
        let task = mk("task");
        let task_done = mk("task-done");
        let image = mk("image");
        let rule = mk("rule");
        let fence = mk("fence");
        let alert = [Alert::Note, Alert::Tip, Alert::Important, Alert::Warning, Alert::Caution]
            .into_iter()
            .map(|a| (a, mk(&format!("alert-{a:?}"))))
            .collect();
        let tok = Role::ALL.iter().map(|&r| (r, mk(&format!("tok-{}", r.class())))).collect();
        let url = mk("url");
        let marker = mk("marker");
        let hidden = mk("hidden");
        hidden.set_invisible(true);
        Tags {
            h,
            strong,
            emph,
            strike,
            code,
            link,
            url,
            image,
            list,
            task,
            task_done,
            done,
            math,
            html,
            table: table_t,
            meta,
            footnote,
            rule,
            codeblock,
            fence,
            quote,
            alert,
            tok,
            marker,
            hidden,
        }
    }

    fn all(&self) -> Vec<&gtk::TextTag> {
        let mut v: Vec<&gtk::TextTag> = self.h.iter().collect();
        v.extend([
            &self.strong,
            &self.emph,
            &self.strike,
            &self.code,
            &self.link,
            &self.url,
            &self.image,
            &self.list,
            &self.task,
            &self.task_done,
            &self.done,
            &self.math,
            &self.html,
            &self.table,
            &self.meta,
            &self.footnote,
            &self.rule,
            &self.codeblock,
            &self.fence,
            &self.quote,
            &self.marker,
            &self.hidden,
        ]);
        v.extend(self.alert.iter().map(|(_, t)| t));
        v.extend(self.tok.iter().map(|(_, t)| t));
        v
    }

    fn for_style(&self, s: Style) -> Option<&gtk::TextTag> {
        Some(match s {
            Style::H(l) => &self.h[(l.clamp(1, 6) - 1) as usize],
            Style::Strong => &self.strong,
            Style::Emph => &self.emph,
            Style::Strike => &self.strike,
            Style::Code => &self.code,
            Style::Link => &self.link,
            Style::Url => &self.url,
            Style::Image => &self.image,
            Style::ListMarker => &self.list,
            Style::Task => &self.task,
            Style::TaskDone => &self.task_done,
            Style::Done => &self.done,
            Style::Math => &self.math,
            Style::Html => &self.html,
            Style::Table => &self.table,
            Style::Meta => &self.meta,
            Style::Footnote => &self.footnote,
            Style::Rule => &self.rule,
            Style::Fence => &self.fence,
            Style::CodeBlock => &self.codeblock,
            Style::Marker => &self.marker,
            Style::Tok(r) => &self.tok.iter().find(|(x, _)| *x == r)?.1,
            Style::AlertLabel(a) => &self.alert.iter().find(|(x, _)| *x == a)?.1,
        })
    }
}

type Cb<T> = RefCell<Vec<Box<dyn Fn(T)>>>;

/// What a vim command wants from the window.
#[derive(Clone, Debug, PartialEq)]
pub enum VimAsk {
    Write(Option<String>),
    Close { save: bool, force: bool },
    CloseAll { force: bool },
    /// A file, or an empty tab.
    Open(Option<String>),
    /// This many tabs to the right.
    Turn(i32),
}

/// A text property of the vim emulation. Its getters in the bindings abort
/// on null, which is what these are once it has no view.
fn vim_text(ctx: &sourceview::VimIMContext, property: &str) -> String {
    ctx.property::<Option<String>>(property).unwrap_or_default()
}

/// The commands vim emulation leaves to the app.
fn vim_command(line: &str) -> Option<VimAsk> {
    let line = line.trim().trim_start_matches(':');
    let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
    let arg = Some(arg.trim()).filter(|a| !a.is_empty()).map(str::to_string);
    let force = cmd.ends_with('!');
    Some(match (cmd.trim_end_matches('!'), arg) {
        ("q" | "quit" | "tabc" | "tabclose", None) => VimAsk::Close { save: false, force },
        ("wq" | "x" | "xit", None) => VimAsk::Close { save: true, force: false },
        ("qa" | "qall", None) => VimAsk::CloseAll { force },
        ("tabnew" | "tabe" | "tabedit", arg) => VimAsk::Open(arg),
        ("e" | "edit", Some(arg)) => VimAsk::Open(Some(arg)),
        ("tabn" | "tabnext", None) => VimAsk::Turn(1),
        ("tabp" | "tabprevious" | "tabN" | "tabNext", None) => VimAsk::Turn(-1),
        _ => return None,
    })
}

pub struct Editor {
    pub view: MdView,
    pub buffer: sourceview::Buffer,
    pub scroller: gtk::ScrolledWindow,
    tags: Tags,
    doc: RefCell<Rc<Doc>>,
    pending: Cell<bool>,
    rich: Cell<bool>,
    active: Cell<(usize, usize)>,
    theme: RefCell<Option<Theme>>,
    base_dir: RefCell<Option<PathBuf>>,
    images: RefCell<HashMap<PathBuf, Option<gdk::Texture>>>,
    dyn_tags: RefCell<Vec<gtk::TextTag>>,
    /// Markup hidden in Write mode: the parser's plus collapsed math/diagram blocks.
    conceals: RefCell<Vec<Conceal>>,
    /// Blocks shown as a picture: their lines, the spacer tag that makes room
    /// for it, and the room it needs.
    collapses: RefCell<Vec<((usize, usize), gtk::TextTag, i32)>>,
    renderer: RefCell<Option<Rc<Renderer>>>,
    /// Drawings arrived while the editor was out of sight.
    stale: Cell<bool>,
    /// Home and End stop at the ends of the wrapped line on screen.
    wrapped_ends: Cell<bool>,
    /// Marks, for a moment, the lines another program just changed.
    flash: gtk::TextTag,
    flash_timer: Rc<RefCell<Option<glib::SourceId>>>,
    /// Where the search bar's text is found.
    found: gtk::TextTag,
    /// What the buffer's tags currently show, to diff the next pass against.
    applied: RefCell<Option<Applied>>,
    /// Characters edited since the last restyle, as (start, end).
    dirty: Cell<Option<(i32, i32)>>,
    /// Invisible, sized stand-ins for inline formulas, by formula.
    slots: RefCell<Slots>,
    /// Font measures for laying formulas into the text, per writing font.
    math_font: RefCell<Option<MathFont>>,
    vim: RefCell<Option<(sourceview::VimIMContext, gtk::EventControllerKey)>>,
    vim_mode: Cell<VimMode>,
    on_analyzed: Cb<Rc<Doc>>,
    on_cursor: Cb<(i32, i32)>,
    on_vim: Cb<(VimMode, String)>,
    on_vim_ask: Cb<VimAsk>,
    on_link: Cb<String>,
}

struct Applied {
    len: usize,
    lines: usize,
    spans: Vec<Span>,
    conceals: Vec<Conceal>,
    rich: bool,
}

/// Eases mouse-wheel scrolling instead of jumping a step per notch, the way
/// browsers do. Touchpads and high-resolution scrolling keep GTK's own,
/// already smooth, kinetic handling.
fn smooth_wheel(scroller: &gtk::ScrolledWindow) {
    use adw::prelude::AnimationExt;
    let ctrl = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    ctrl.set_propagation_phase(gtk::PropagationPhase::Capture);
    let anim: Rc<RefCell<Option<adw::TimedAnimation>>> = Rc::new(RefCell::new(None));
    let goal = Rc::new(Cell::new(0.0f64));
    let weak = scroller.downgrade();
    ctrl.connect_scroll(move |c, _dx, dy| {
        let Some(scroller) = weak.upgrade() else { return glib::Propagation::Proceed };
        if c.unit() != gdk::ScrollUnit::Wheel || c.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
            return glib::Propagation::Proceed;
        }
        let adj = scroller.vadjustment();
        let running = anim.borrow().as_ref().is_some_and(|a| a.state() == adw::AnimationState::Playing);
        let from = if running { goal.get() } else { adj.value() };
        // GTK's own step for one notch.
        let step = adj.page_size().powf(2.0 / 3.0);
        let to = (from + dy * step).clamp(adj.lower(), (adj.upper() - adj.page_size()).max(adj.lower()));
        goal.set(to);
        if let Some(a) = anim.borrow_mut().take() {
            a.pause();
        }
        let target = adw::CallbackAnimationTarget::new(glib::clone!(
            #[weak]
            adj,
            move |v| adj.set_value(v)
        ));
        let a = adw::TimedAnimation::new(&scroller, adj.value(), to, 220, target);
        a.set_easing(adw::Easing::EaseOutCubic);
        a.play();
        *anim.borrow_mut() = Some(a);
        glib::Propagation::Stop
    });
    scroller.add_controller(ctrl);
}

#[derive(Default)]
struct Slots {
    by_key: HashMap<u64, u32>,
    /// Slot n is `tags[n - 1]`, with the metrics it was last sized for.
    tags: Vec<(gtk::TextTag, [i32; 4])>,
}

/// The writing font, measured once: TeX's em in pixels for body text, and
/// the shape of the `$` that holds an inline formula's place, per pixel of
/// font size.
#[derive(Clone)]
struct MathFont {
    key: String,
    family: String,
    em: f32,
    ascent: f32,
    descent: f32,
    advance: f32,
}

/// MathJax's TeX fonts have an x-height of 0.442 em; formulas are scaled so
/// theirs matches the writing font's.
const TEX_X_HEIGHT: f32 = 0.442;

/// Space above the first line, in pixels.
const TOP_MARGIN: i32 = 28;

fn touches(lines: (usize, usize), active: (usize, usize)) -> bool {
    lines.0 <= active.1 && active.0 <= lines.1
}

impl Editor {
    pub fn new() -> Rc<Editor> {
        let buffer = sourceview::Buffer::new(None::<&gtk::TextTagTable>);
        buffer.set_highlight_syntax(false);
        buffer.set_highlight_matching_brackets(false);
        if let Some(lang) = sourceview::LanguageManager::default().language("markdown") {
            buffer.set_language(Some(&lang));
        }
        let view = MdView::new();
        view.set_buffer(Some(&buffer));
        view.add_css_class("crowmd-editor");
        view.set_wrap_mode(gtk::WrapMode::WordChar);
        view.set_top_margin(TOP_MARGIN);
        view.set_bottom_margin(240);
        view.set_auto_indent(true);
        view.set_indent_on_tab(true);
        view.set_smart_backspace(true);
        view.set_insert_spaces_instead_of_tabs(true);
        view.set_enable_snippets(false);

        let scroller = gtk::ScrolledWindow::builder()
            .child(&view)
            .hexpand(true)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();

        let tags = Tags::new(&buffer);
        let flash = gtk::TextTag::new(Some("crowmd-disk-change"));
        buffer.tag_table().add(&flash);
        let found = gtk::TextTag::new(Some("crowmd-search-match"));
        buffer.tag_table().add(&found);
        let ed = Rc::new(Editor {
            view,
            buffer,
            scroller,
            tags,
            doc: RefCell::new(Rc::new(Doc::default())),
            pending: Cell::new(false),
            rich: Cell::new(true),
            active: Cell::new((usize::MAX, usize::MAX)),
            theme: RefCell::new(None),
            base_dir: RefCell::new(None),
            images: RefCell::new(HashMap::new()),
            dyn_tags: RefCell::new(Vec::new()),
            conceals: RefCell::new(Vec::new()),
            collapses: RefCell::new(Vec::new()),
            renderer: RefCell::new(None),
            stale: Cell::new(false),
            wrapped_ends: Cell::new(true),
            flash,
            found,
            flash_timer: Rc::new(RefCell::new(None)),
            applied: RefCell::new(None),
            dirty: Cell::new(None),
            slots: RefCell::new(Slots::default()),
            math_font: RefCell::new(None),
            vim: RefCell::new(None),
            vim_mode: Cell::new(VimMode::Off),
            on_analyzed: RefCell::new(Vec::new()),
            on_cursor: RefCell::new(Vec::new()),
            on_vim: RefCell::new(Vec::new()),
            on_vim_ask: RefCell::new(Vec::new()),
            on_link: RefCell::new(Vec::new()),
        });

        smooth_wheel(&ed.scroller);
        // On the scroller: capture runs parent first, so this sees arrow
        // keys before the vim controller on the view does.
        let arrows = gtk::EventControllerKey::new();
        arrows.set_propagation_phase(gtk::PropagationPhase::Capture);
        arrows.connect_key_pressed(clone!(
            #[weak(rename_to = ed)]
            ed,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, state| ed.vim_key(key, state)
        ));
        ed.scroller.add_controller(arrows);
        ed.buffer.connect_changed(clone!(
            #[weak(rename_to = ed)]
            ed,
            move |_| ed.schedule()
        ));
        // Where the text changed, in characters of the current buffer: the
        // next restyle starts from here. Only read iters: these run before
        // the default handler.
        ed.buffer.connect_insert_text(clone!(
            #[weak(rename_to = ed)]
            ed,
            move |_, at, text| {
                let (o, n) = (at.offset(), text.chars().count() as i32);
                ed.dirty.set(Some(match ed.dirty.get() {
                    None => (o, o + n),
                    Some((a, b)) if o < a => (o, b + n),
                    Some((a, b)) if o <= b => (a, b + n),
                    Some((a, _)) => (a, o + n),
                }));
            }
        ));
        ed.buffer.connect_delete_range(clone!(
            #[weak(rename_to = ed)]
            ed,
            move |_, start, end| {
                let (o, d) = (start.offset(), end.offset() - start.offset());
                let map = |x: i32| if x <= o { x } else if x >= o + d { x - d } else { o };
                ed.dirty.set(Some(match ed.dirty.get() {
                    None => (o, o),
                    Some((a, b)) => (map(a).min(o), map(b).max(o)),
                }));
            }
        ));
        ed.buffer.connect_cursor_position_notify(clone!(
            #[weak(rename_to = ed)]
            ed,
            move |_| ed.cursor_moved()
        ));
        ed.buffer.connect_mark_set(clone!(
            #[weak(rename_to = ed)]
            ed,
            move |_, _, mark| {
                if mark.name().as_deref() == Some("selection_bound") {
                    ed.cursor_moved();
                }
            }
        ));
        ed.view.connect_map(clone!(
            #[weak(rename_to = ed)]
            ed,
            move |_| {
                if ed.stale.take() {
                    ed.schedule();
                }
            }
        ));
        ed.view.connect_left_margin_notify(clone!(
            #[weak(rename_to = ed)]
            ed,
            move |_| ed.update_quote_margin()
        ));

        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        click.connect_released(clone!(
            #[weak(rename_to = ed)]
            ed,
            move |g, n, x, y| {
                if n != 1 {
                    return;
                }
                let ctrl = g.current_event_state().contains(gdk::ModifierType::CONTROL_MASK);
                ed.clicked(x, y, ctrl);
            }
        ));
        ed.view.add_controller(click);
        ed
    }

    // ───────────── callbacks ─────────────

    pub fn connect_analyzed(&self, f: impl Fn(Rc<Doc>) + 'static) {
        self.on_analyzed.borrow_mut().push(Box::new(f));
    }
    pub fn connect_cursor(&self, f: impl Fn((i32, i32)) + 'static) {
        self.on_cursor.borrow_mut().push(Box::new(f));
    }
    pub fn connect_vim(&self, f: impl Fn((VimMode, String)) + 'static) {
        self.on_vim.borrow_mut().push(Box::new(f));
    }
    pub fn connect_vim_ask(&self, f: impl Fn(VimAsk) + 'static) {
        self.on_vim_ask.borrow_mut().push(Box::new(f));
    }
    pub fn connect_link(&self, f: impl Fn(String) + 'static) {
        self.on_link.borrow_mut().push(Box::new(f));
    }

    pub fn doc(&self) -> Rc<Doc> {
        self.doc.borrow().clone()
    }

    pub fn text(&self) -> String {
        let (s, e) = self.buffer.bounds();
        self.buffer.text(&s, &e, true).to_string()
    }

    /// Replace the whole text without an undo step (opening a file).
    pub fn load_text(&self, text: &str) {
        self.buffer.begin_irreversible_action();
        self.buffer.set_text(text);
        self.buffer.end_irreversible_action();
        self.buffer.place_cursor(&self.buffer.start_iter());
        self.buffer.set_modified(false);
        self.refresh();
        self.scroller.vadjustment().set_value(0.0);
    }

    /// Turn the text into `new` with as few edits as it takes, as one undo
    /// step, so the cursor, the scroll position and the history stay. The
    /// lines that changed light up for a moment.
    pub fn apply_changes(&self, new: &str) {
        let edits = crate::disk::line_edits(&self.text(), new);
        if edits.is_empty() {
            return;
        }
        let buf = &self.buffer;
        let line_start = |n: usize| match i32::try_from(n) {
            Ok(n) if n < buf.line_count() => buf.iter_at_line(n).unwrap_or_else(|| buf.end_iter()),
            _ => buf.end_iter(),
        };
        let moved = {
            let it = buf.iter_at_mark(&buf.get_insert());
            let (line, col) = (it.line() as usize, it.line_offset());
            let mut shift: isize = 0;
            let mut found = None;
            for e in &edits {
                let new_len = e.text.split_inclusive('\n').count();
                // Lines that went away leave the cursor where they were.
                if e.lines.contains(&line) && new_len > 0 && !buf.has_selection() {
                    let within = (line - e.lines.start).min(new_len.saturating_sub(1));
                    found = Some(((e.lines.start as isize + shift) as usize + within, col));
                    break;
                }
                if e.lines.end > line {
                    break;
                }
                shift += new_len as isize - e.lines.len() as isize;
            }
            found.and_then(|(l, c)| Some((i32::try_from(l).ok()?, c)))
        };
        // Text that arrives where the cursor is goes after it, not before.
        let pin = |m: gtk::TextMark| buf.create_mark(None, &buf.iter_at_mark(&m), true);
        let (cursor, bound) = (pin(buf.get_insert()), pin(buf.selection_bound()));
        buf.begin_user_action();
        // From the end, so the line numbers still to come stay right.
        for e in edits.iter().rev() {
            let (mut a, mut b) = (line_start(e.lines.start), line_start(e.lines.end));
            buf.delete(&mut a, &mut b);
            let from = a.offset();
            buf.insert(&mut a, &e.text);
            buf.apply_tag(&self.flash, &buf.iter_at_offset(from), &a);
        }
        buf.end_user_action();
        buf.select_range(&buf.iter_at_mark(&cursor), &buf.iter_at_mark(&bound));
        // A cursor on a line that changed keeps its line and column, as far
        // as the new lines go, instead of falling to where the change starts.
        if let Some((line, col)) = moved {
            if let Some(mut it) = buf.iter_at_line(line) {
                if !it.ends_line() {
                    it.forward_to_line_end();
                }
                let end = it.line_offset();
                if let Some(it) = buf.iter_at_line_offset(line, col.min(end)) {
                    buf.place_cursor(&it);
                }
            }
        }
        buf.delete_mark(&cursor);
        buf.delete_mark(&bound);
        if let Some(id) = self.flash_timer.borrow_mut().take() {
            id.remove();
        }
        let (buf, tag) = (buf.clone(), self.flash.clone());
        let timer = self.flash_timer.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(1800), move || {
            timer.borrow_mut().take();
            let (s, e) = buf.bounds();
            buf.remove_tag(&tag, &s, &e);
        });
        *self.flash_timer.borrow_mut() = Some(id);
    }

    /// Marks these character ranges as search matches, and only these.
    pub fn mark_matches(&self, ranges: &[(i32, i32)]) {
        let buf = &self.buffer;
        let (s, e) = buf.bounds();
        buf.remove_tag(&self.found, &s, &e);
        for &(a, b) in ranges {
            buf.apply_tag(&self.found, &buf.iter_at_offset(a), &buf.iter_at_offset(b));
        }
    }

    pub fn set_base_dir(self: &Rc<Self>, dir: Option<PathBuf>) {
        *self.base_dir.borrow_mut() = dir;
        self.images.borrow_mut().clear();
        self.schedule();
    }

    // ───────────── analysis & tagging ─────────────

    fn schedule(self: &Rc<Self>) {
        if self.pending.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local_full(glib::Priority::DEFAULT, move || {
            if let Some(ed) = weak.upgrade() {
                if ed.pending.get() {
                    ed.refresh();
                }
            }
            glib::ControlFlow::Break
        });
    }

    fn iter_at(&self, doc: &Doc, byte: usize) -> gtk::TextIter {
        let l = doc.line_of(byte);
        let idx = byte - doc.line_starts.get(l).copied().unwrap_or(0);
        self.buffer
            .iter_at_line_index(l as i32, idx as i32)
            .unwrap_or_else(|| self.buffer.end_iter())
    }

    fn cursor_lines(&self) -> (usize, usize) {
        let a = self.buffer.iter_at_mark(&self.buffer.get_insert()).line() as usize;
        let b = self.buffer.iter_at_mark(&self.buffer.selection_bound()).line() as usize;
        (a.min(b), a.max(b))
    }

    /// Re-reads the buffer and restyles it. Only the stretch that changed
    /// since the last pass is retagged: GTK tag edits dominate the cost.
    pub fn refresh(&self) {
        let t0 = std::time::Instant::now();
        self.pending.set(false);
        let text = self.text();
        let doc = Rc::new(markdown::analyze(&text));
        let rich = self.rich.get();
        let active = self.cursor_lines();

        let table = self.buffer.tag_table();
        for t in self.dyn_tags.borrow_mut().drain(..) {
            table.remove(&t);
        }
        let mut conceals = doc.conceals.clone();
        conceals.extend(self.update_items(&doc, &text, active));
        conceals.sort_by_key(|c| (c.range.start, c.range.end));
        let mut spans: Vec<Span> =
            doc.spans.iter().filter(|s| self.tags.for_style(s.style).is_some() && !s.range.is_empty()).cloned().collect();
        spans.sort_by_key(|s| (s.range.start, s.range.end));

        let prev = self.applied.borrow_mut().take();
        let old_active = self.active.replace(active);
        let dirty = self.dirty.take().map(|(a, b)| {
            let byte = |off: i32| {
                let it = self.buffer.iter_at_offset(off);
                (doc.line_starts.get(it.line() as usize).copied().unwrap_or(text.len()) + it.line_index() as usize).min(text.len())
            };
            (byte(a), byte(b))
        });
        let region = match &prev {
            Some(p) if p.rich == rich => self.retag_changes(p, old_active, dirty, &text, &doc, &spans, &conceals, active),
            _ => {
                self.retag_region(&doc, 0..text.len(), &spans, &conceals, active);
                0..text.len()
            }
        };
        if cfg!(debug_assertions) && std::env::var_os("CROWMD_TIMING").is_some() {
            eprintln!("refresh: {:?} (retagged {} of {} bytes)", t0.elapsed(), region.len(), text.len());
        }

        *self.applied.borrow_mut() = Some(Applied { len: text.len(), lines: doc.line_starts.len(), spans, conceals: conceals.clone(), rich });
        *self.conceals.borrow_mut() = conceals;
        *self.doc.borrow_mut() = doc.clone();
        self.view.set_active((active.0 as i32, active.1 as i32));
        for cb in self.on_analyzed.borrow().iter() {
            cb(doc.clone());
        }
    }

    /// Every tag range in the buffer, for checking the incremental restyle.
    #[cfg(debug_assertions)]
    pub fn tag_dump(&self) -> Vec<(usize, i32, i32)> {
        let mut out = Vec::new();
        let slots: Vec<gtk::TextTag> = self.slots.borrow().tags.iter().map(|t| t.0.clone()).collect();
        let mut all: Vec<&gtk::TextTag> = self.tags.all();
        all.extend(slots.iter());
        for (i, tag) in all.into_iter().enumerate() {
            let mut it = self.buffer.start_iter();
            loop {
                if it.starts_tag(Some(tag)) || (it.offset() == 0 && it.has_tag(tag)) {
                    let a = it.offset();
                    it.forward_to_tag_toggle(Some(tag));
                    out.push((i, a, it.offset()));
                }
                if !it.forward_to_tag_toggle(Some(tag)) {
                    break;
                }
            }
        }
        out.sort();
        out
    }

    /// Forgets what was applied, so the next refresh retags everything.
    #[cfg(debug_assertions)]
    pub fn verify_retag(&self) -> Result<(), String> {
        if self.pending.get() {
            self.refresh();
        }
        let fast = self.tag_dump();
        self.applied.borrow_mut().take();
        self.dirty.set(None);
        self.refresh();
        let full = self.tag_dump();
        if fast == full {
            return Ok(());
        }
        let only_fast: Vec<_> = fast.iter().filter(|x| !full.contains(x)).take(6).collect();
        let only_full: Vec<_> = full.iter().filter(|x| !fast.contains(x)).take(6).collect();
        Err(format!("incremental {only_fast:?} vs full {only_full:?}"))
    }

    /// The tag a conceal applies while its lines are not being edited.
    fn conceal_tag(&self, c: &Conceal) -> gtk::TextTag {
        match c.slot {
            0 => self.tags.hidden.clone(),
            n => self.slots.borrow().tags.get(n as usize - 1).map(|t| t.0.clone()).unwrap_or_else(|| self.tags.hidden.clone()),
        }
    }

    fn math_font(&self) -> Option<MathFont> {
        let theme = self.theme.borrow().clone()?;
        let key = theme.writing_font.clone();
        if let Some(f) = self.math_font.borrow().as_ref().filter(|f| f.key == key) {
            return Some(f.clone());
        }
        let ctx = self.view.pango_context();
        let mut desc = pango::FontDescription::from_string(&key);
        if desc.size() <= 0 {
            desc.set_size(12 * pango::SCALE);
        }
        let layout = pango::Layout::new(&ctx);
        layout.set_font_description(Some(&desc));
        layout.set_text("x");
        let (ink, _) = layout.pixel_extents();
        let x_height = ink.height().max(1) as f32;
        // The `$` at 100 px, to scale from.
        let family = desc.family().map(|f| f.to_string()).unwrap_or_else(|| "Sans".into());
        let mut probe = pango::FontDescription::new();
        probe.set_family(&family);
        probe.set_absolute_size(100.0 * pango::SCALE as f64);
        let metrics = ctx.metrics(Some(&probe), None);
        layout.set_font_description(Some(&probe));
        layout.set_text("$");
        let (_, logical) = layout.extents();
        let f = MathFont {
            key,
            family,
            em: x_height / TEX_X_HEIGHT,
            ascent: metrics.ascent() as f32 / pango::SCALE as f32 / 100.0,
            descent: metrics.descent() as f32 / pango::SCALE as f32 / 100.0,
            advance: logical.width() as f32 / pango::SCALE as f32 / 100.0,
        };
        *self.math_font.borrow_mut() = Some(f.clone());
        Some(f)
    }

    /// The slot for an inline formula drawn `em` pixels to the em: a `$`
    /// made invisible, spaced out to the formula's width, and sized and
    /// raised so its line makes room for the formula's height and depth.
    fn slot_for(&self, key: u64, shape: &MathShape, em: f32, font: &MathFont) -> u32 {
        let (a, d) = (shape.ascent.max(0.0) * em, shape.depth.max(0.0) * em);
        let w = shape.width * em;
        let size = ((a + d) / (font.ascent + font.descent)).max(1.0);
        let rise = a - font.ascent * size;
        let spacing = w - font.advance * size;
        let scale = pango::SCALE as f32;
        let sig = [(size * scale) as i32, (rise * scale) as i32, (spacing * scale) as i32, font.family.len() as i32];
        let mut slots = self.slots.borrow_mut();
        let id = match slots.by_key.get(&key) {
            Some(&id) => id,
            None => {
                let tag = gtk::TextTag::new(None);
                // GTK's text renderer reads an alpha of exactly 0 as "unset"
                // and paints opaque; the smallest step above it is invisible.
                tag.set_foreground_rgba(Some(&gdk::RGBA::new(0.0, 0.0, 0.0, 1.0 / 65535.0)));
                tag.set_scale(1.0);
                self.buffer.tag_table().add(&tag);
                slots.tags.push((tag, [0; 4]));
                let id = slots.tags.len() as u32;
                slots.by_key.insert(key, id);
                id
            }
        };
        let (tag, applied) = &mut slots.tags[id as usize - 1];
        if *applied != sig {
            let mut desc = pango::FontDescription::new();
            desc.set_family(&font.family);
            desc.set_absolute_size(sig[0] as f64);
            tag.set_font_desc(Some(&desc));
            tag.set_rise(sig[1]);
            tag.set_letter_spacing(sig[2]);
            *applied = sig;
        }
        id
    }

    /// Clears `region` and applies every span and conceal that touches it.
    fn retag_region(&self, doc: &Doc, region: Range<usize>, spans: &[Span], conceals: &[Conceal], active: (usize, usize)) {
        if region.is_empty() {
            return;
        }
        let buf = &self.buffer;
        let (a, b) = (self.iter_at(doc, region.start), self.iter_at(doc, region.end));
        for t in self.tags.all() {
            buf.remove_tag(t, &a, &b);
        }
        for (t, _) in self.slots.borrow().tags.iter() {
            buf.remove_tag(t, &a, &b);
        }
        let clip = |r: &Range<usize>| r.start.max(region.start)..r.end.min(region.end);
        for span in spans.iter().filter(|s| s.range.start < region.end && s.range.end > region.start) {
            if let Some(tag) = self.tags.for_style(span.style) {
                let r = clip(&span.range);
                buf.apply_tag(tag, &self.iter_at(doc, r.start), &self.iter_at(doc, r.end));
            }
        }
        if self.rich.get() {
            for c in conceals.iter().filter(|c| c.range.start < region.end && c.range.end > region.start) {
                if !touches(c.lines, active) {
                    let r = clip(&c.range);
                    buf.apply_tag(&self.conceal_tag(c), &self.iter_at(doc, r.start), &self.iter_at(doc, r.end));
                }
            }
        }
    }

    /// Diffs the last pass against this one and retags only what moved.
    /// Returns the retagged byte range of the new text.
    #[allow(clippy::too_many_arguments)]
    fn retag_changes(
        &self,
        prev: &Applied,
        old_active: (usize, usize),
        dirty: Option<(usize, usize)>,
        text: &str,
        doc: &Doc,
        spans: &[Span],
        conceals: &[Conceal],
        active: (usize, usize),
    ) -> Range<usize> {
        // The edit, from the buffer's own signals: [pre, new_end) of the new
        // text was [pre, old_end) of the old; the rest only moved.
        let grow = text.len() as isize - prev.len as isize;
        let (pre, new_end) = dirty.unwrap_or((text.len(), text.len()));
        let old_end = (new_end as isize - grow).max(pre as isize) as usize;
        let shift = |x: usize| (x as isize + grow) as usize;
        let line_grow = doc.line_starts.len() as isize - prev.lines as isize;
        let shift_lines = |l: (usize, usize)| ((l.0 as isize + line_grow) as usize, (l.1 as isize + line_grow) as usize);

        // Edited text is always restyled; so is anything whose markup changed.
        let edited = dirty.is_some();
        let mut lo = if edited { pre } else { usize::MAX };
        let mut hi = if edited { new_end } else { 0 };
        let mut widen = |r: Range<usize>| {
            lo = lo.min(r.start);
            hi = hi.max(r.end);
        };
        // Where an old range sits in the new text (clamped to the edit).
        let map = |r: &Range<usize>| -> Range<usize> {
            let start = if r.start < pre { r.start } else if r.start >= old_end { shift(r.start) } else { pre };
            let end = if r.end <= pre { r.end } else if r.end >= old_end { shift(r.end) } else { new_end };
            start..end.max(start)
        };
        let before = |r: &Range<usize>| r.end <= pre;
        let after = |r: &Range<usize>| r.start >= old_end;

        // Spans: matched prefix and suffix are already right in the buffer.
        let os = &prev.spans;
        let k = os.iter().zip(spans).take_while(|(o, n)| o == n && before(&o.range)).count();
        let m = os[k..]
            .iter()
            .rev()
            .zip(spans[k..].iter().rev())
            .take_while(|(o, n)| after(&o.range) && o.style == n.style && (shift(o.range.start)..shift(o.range.end)) == n.range)
            .count();
        for o in &os[k..os.len() - m] {
            widen(map(&o.range));
        }
        for n in &spans[k..spans.len() - m] {
            widen(n.range.clone());
        }

        // Conceals: same matching; matched ones only flip with the cursor.
        let oc = &prev.conceals;
        let k = oc.iter().zip(conceals).take_while(|(o, n)| o == n && before(&o.range)).count();
        let m = oc[k..]
            .iter()
            .rev()
            .zip(conceals[k..].iter().rev())
            .take_while(|(o, n)| {
                after(&o.range) && (shift(o.range.start)..shift(o.range.end)) == n.range && shift_lines(o.lines) == n.lines
            })
            .count();
        for o in &oc[k..oc.len() - m] {
            widen(map(&o.range));
        }
        for n in &conceals[k..conceals.len() - m] {
            widen(n.range.clone());
        }
        if self.rich.get() {
            let matched = oc[..k].iter().zip(&conceals[..k]).chain(oc[oc.len() - m..].iter().zip(&conceals[conceals.len() - m..]));
            for (o, n) in matched {
                let (was, is) = (!touches(o.lines, old_active), !touches(n.lines, active));
                if was != is {
                    let (a, b) = (self.iter_at(doc, n.range.start), self.iter_at(doc, n.range.end));
                    if is {
                        self.buffer.apply_tag(&self.conceal_tag(n), &a, &b);
                    } else {
                        self.buffer.remove_tag(&self.conceal_tag(n), &a, &b);
                    }
                }
            }
        }

        if lo == usize::MAX {
            return 0..0;
        }
        // Whole lines, so a tag that leaked into typed text is cleared too.
        let lo = doc.line_starts[doc.line_of(lo.min(text.len()))];
        let hi = doc.line_starts.get(doc.line_of(hi.min(text.len())) + 1).copied().unwrap_or(text.len());
        self.retag_region(doc, lo..hi, spans, conceals, active);
        lo..hi
    }

    fn cursor_moved(&self) {
        let it = self.buffer.iter_at_mark(&self.buffer.get_insert());
        let pos = (it.line() + 1, it.line_offset() + 1);
        for cb in self.on_cursor.borrow().iter() {
            cb(pos);
        }
        if self.pending.get() {
            return;
        }
        let new = self.cursor_lines();
        let old = self.active.replace(new);
        if old == new {
            return;
        }
        self.view.set_active((new.0 as i32, new.1 as i32));
        if !self.rich.get() {
            return;
        }
        let doc = self.doc.borrow().clone();
        let hit = |l: (usize, usize), a: (usize, usize)| l.0 <= a.1 && a.0 <= l.1;
        for (lines, tag, room) in self.collapses.borrow().iter() {
            tag.set_pixels_above_lines(if hit(*lines, new) { LINE_GAP } else { *room });
        }
        for c in self.conceals.borrow().iter() {
            let was = hit(c.lines, old);
            let is = hit(c.lines, new);
            if was == is {
                continue;
            }
            let a = self.iter_at(&doc, c.range.start);
            let b = self.iter_at(&doc, c.range.end);
            if is {
                self.buffer.remove_tag(&self.conceal_tag(c), &a, &b);
            } else {
                self.buffer.apply_tag(&self.conceal_tag(c), &a, &b);
            }
        }
    }

    fn texture_for(&self, src: &str) -> Option<gdk::Texture> {
        if src.starts_with("http://") || src.starts_with("https://") || src.starts_with("data:") {
            return None;
        }
        let raw = src.strip_prefix("file://").unwrap_or(src);
        let raw = percent_decode(raw);
        let path = if Path::new(&raw).is_absolute() {
            PathBuf::from(&raw)
        } else {
            self.base_dir.borrow().as_ref()?.join(&raw)
        };
        let mut cache = self.images.borrow_mut();
        cache
            .entry(path.clone())
            .or_insert_with(|| gdk::Texture::from_filename(&path).ok())
            .clone()
    }

    fn update_items(&self, doc: &Doc, text: &str, active: (usize, usize)) -> Vec<Conceal> {
        let mut extra = Vec::new();
        self.collapses.borrow_mut().clear();
        let Some(theme) = self.theme.borrow().clone() else { return extra };
        let renderer = self.renderer.borrow().clone();
        let line_end = |l: usize| -> usize {
            let next = doc.line_starts.get(l + 1).copied().unwrap_or(text.len());
            let s = doc.line_starts.get(l).copied().unwrap_or(text.len());
            s + text[s..next].trim_end_matches(['\n', '\r']).len()
        };
        let c = theme.colors();
        let rich = self.rich.get();
        let mut items = Vec::new();
        let col = {
            let vis = self.view.visible_rect();
            (vis.width() - self.view.left_margin() - self.view.right_margin()).max(200) as f32
        };
        let font = if rich { self.math_font() } else { None };
        let mut table_lines: Vec<(usize, usize)> = Vec::new();
        for b in &doc.blocks {
            let lines = (b.lines.0 as i32, b.lines.1 as i32);
            if matches!(b.kind, BlockKind::Table) {
                table_lines.push(b.lines);
            }
            // Display math and diagrams are drawn in place in Write mode;
            // the block's text collapses to make room.
            let drawn: Option<(ItemKind, f32)> = match (&b.kind, &renderer, &font) {
                (BlockKind::Math { tex }, Some(r), Some(f)) => r.math(tex.trim(), true).map(|shape| {
                    let e = if shape.width * f.em > col { col / shape.width } else { f.em };
                    let h = (shape.ascent + shape.depth) * e + 2.0 * crate::view::MATH_PAD;
                    (ItemKind::Math { shape, em: f.em, at: None }, h)
                }),
                (BlockKind::Code { lang, fenced: true }, Some(r), Some(_)) if cfg!(feature = "mermaid") && lang == "mermaid" => {
                    r.diagram(&text[b.content.clone()]).map(|pic| {
                        let k = if pic.w > col { col / pic.w } else { 1.0 };
                        let h = pic.h * k + 10.0;
                        (ItemKind::Rendered { texture: pic.texture.clone(), w: pic.w, h: pic.h, scale: pic.scale }, h)
                    })
                }
                _ => None,
            };
            let collapsed = drawn.is_some();
            if let Some((kind, h)) = drawn {
                let room = h.round() as i32;
                let start = doc.line_starts.get(b.lines.0).copied().unwrap_or(0);
                extra.push(Conceal { range: start..line_end(b.lines.1), lines: b.lines, slot: 0 });
                let tag = gtk::TextTag::new(None);
                let is_active = b.lines.0 <= active.1 && active.0 <= b.lines.1;
                tag.set_pixels_above_lines(if is_active { LINE_GAP } else { room });
                self.buffer.tag_table().add(&tag);
                let last = doc.line_starts.get(b.lines.1).copied().unwrap_or(0);
                let next = doc.line_starts.get(b.lines.1 + 1).copied().unwrap_or(text.len());
                self.buffer.apply_tag(&tag, &self.iter_at(doc, last), &self.iter_at(doc, next));
                self.dyn_tags.borrow_mut().push(tag.clone());
                self.collapses.borrow_mut().push((b.lines, tag, room));
                items.push(Item { kind, lines });
            }
            let kind = match &b.kind {
                BlockKind::Code { lang, fenced } => ItemKind::Code {
                    label: if *fenced { lang.clone() } else { String::new() },
                    inline_render: collapsed,
                },
                BlockKind::Front => ItemKind::Front,
                BlockKind::Quote(alert) => {
                    let color = match alert {
                        None => palette::gdk(&theme.accent, 0.55),
                        Some(Alert::Note) => palette::gdk(c.blue, 1.0),
                        Some(Alert::Tip) => palette::gdk(c.green, 1.0),
                        Some(Alert::Important) => palette::gdk(c.purple, 1.0),
                        Some(Alert::Warning) => palette::gdk(c.yellow, 1.0),
                        Some(Alert::Caution) => palette::gdk(c.red, 1.0),
                    };
                    ItemKind::Quote { color, fill: alert.is_some() }
                }
                BlockKind::Rule => ItemKind::Rule,
                BlockKind::Image { src } if rich => {
                    let Some(texture) = self.texture_for(src) else { continue };
                    let (tw, th) = (texture.width() as f32, texture.height() as f32);
                    if tw <= 0.0 || th <= 0.0 {
                        continue;
                    }
                    let scale = (col.min(620.0) / tw).min(340.0 / th).min(1.0);
                    let (w, h) = ((tw * scale).round(), (th * scale).round());
                    let tag = gtk::TextTag::new(None);
                    tag.set_pixels_above_lines(LINE_GAP + h as i32 + 16);
                    self.buffer.tag_table().add(&tag);
                    let line_start = self.buffer.iter_at_line(lines.1).unwrap_or_else(|| self.buffer.end_iter());
                    let mut line_end = line_start;
                    if !line_end.ends_line() {
                        line_end.forward_to_line_end();
                    }
                    self.buffer.apply_tag(&tag, &line_start, &line_end);
                    self.dyn_tags.borrow_mut().push(tag);
                    ItemKind::Image { texture, w, h }
                }
                _ => continue,
            };
            items.push(Item { kind, lines });
        }

        // Inline formulas: the `$` stays as a sized, invisible slot and the
        // rest of the source hides; the view draws the formula on the slot.
        if let (Some(r), Some(f)) = (&renderer, &font) {
            let heading_level: HashMap<usize, u8> = doc.headings.iter().map(|h| (h.line, h.level)).collect();
            let scales = [1.95f32, 1.55, 1.28, 1.12, 1.0, 1.0];
            for m in &doc.inline_math {
                if table_lines.iter().any(|t| t.0 <= m.line && m.line <= t.1) {
                    continue;
                }
                let Some(shape) = r.math(m.tex.trim(), false) else { continue };
                let level = heading_level.get(&m.line).copied().unwrap_or(0);
                let em = f.em * if level >= 1 { scales[(level as usize - 1).min(5)] } else { 1.0 };
                let key = {
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    std::hash::Hash::hash(&(m.tex.trim(), level), &mut h);
                    std::hash::Hasher::finish(&h)
                };
                let id = self.slot_for(key, &shape, em, f);
                let lines = (m.line, m.line);
                extra.push(Conceal { range: m.range.start..m.range.start + 1, lines, slot: id });
                extra.push(Conceal { range: m.range.start + 1..m.range.end, lines, slot: 0 });
                let index = (m.range.start - doc.line_starts[m.line]) as i32;
                items.push(Item {
                    kind: ItemKind::Math { shape, em, at: Some((m.line as i32, index)) },
                    lines: (m.line as i32, m.line as i32),
                });
            }
        }
        self.view.set_items(items);
        extra
    }

    fn update_quote_margin(&self) {
        let m = self.view.left_margin();
        let indent = if self.rich.get() { 4 } else { 0 };
        self.tags.quote.set_left_margin(m + indent);
    }

    // ───────────── modes & looks ─────────────

    /// `rich`: Write mode (concealed markup, prose font). `centered`: keep a
    /// readable column instead of filling the pane.
    pub fn set_mode(&self, rich: bool, centered: bool) {
        let changed = self.rich.replace(rich) != rich;
        self.view.set_rich(rich);
        if rich {
            self.view.remove_css_class("source");
            self.view.add_css_class("rich");
            // All spacing goes above the lines: see LINE_GAP.
            self.view.set_pixels_above_lines(LINE_GAP);
            self.view.set_pixels_below_lines(0);
            self.view.set_top_margin(TOP_MARGIN - LINE_GAP);
            self.view.set_pixels_inside_wrap(3);
        } else {
            self.view.remove_css_class("rich");
            self.view.add_css_class("source");
            self.view.set_pixels_above_lines(0);
            self.view.set_pixels_below_lines(2);
            self.view.set_top_margin(TOP_MARGIN);
            self.view.set_pixels_inside_wrap(1);
        }
        self.view.set_column(if centered { if rich { 720 } else { 860 } } else { 0 }, if centered { 40 } else { 28 });
        self.style_tags();
        if changed {
            self.refresh();
        }
    }

    pub fn apply_settings(self: &Rc<Self>, s: &Settings) {
        self.view.set_show_line_numbers(s.line_numbers);
        self.view.set_highlight_current_line(s.highlight_line);
        self.view.set_wrap_mode(if s.wrap { gtk::WrapMode::WordChar } else { gtk::WrapMode::None });
        self.scroller.set_hscrollbar_policy(if s.wrap { gtk::PolicyType::Never } else { gtk::PolicyType::Automatic });
        self.view.set_tab_width(s.tab_width.max(1));
        self.view.set_indent_width(s.tab_width.max(1) as i32);
        self.wrapped_ends.set(s.wrapped_home_end);
        self.set_vim(s.vim);
    }

    pub fn apply_theme(&self, theme: &Theme) {
        *self.theme.borrow_mut() = Some(theme.clone());
        if let Some(scheme) = crate::theme::source_scheme(theme) {
            self.buffer.set_style_scheme(Some(&scheme));
        }
        self.style_tags();
        self.refresh();
    }

    pub fn set_renderer(self: &Rc<Self>, r: Rc<Renderer>) {
        // The renderer is shared by a window's tabs, and outlives them. A tab
        // out of sight waits until it is shown again.
        let (weak, from) = (Rc::downgrade(self), Rc::downgrade(&r));
        r.connect_done(move || {
            let Some(ed) = weak.upgrade() else { return false };
            let ours = ed.renderer.borrow().as_ref().is_some_and(|r| std::ptr::eq(Rc::as_ptr(r), from.as_ptr()));
            if ours && ed.rich.get() {
                if ed.view.is_mapped() {
                    ed.schedule();
                } else {
                    ed.stale.set(true);
                }
            }
            ours
        });
        *self.renderer.borrow_mut() = Some(r);
    }

    fn style_tags(&self) {
        let Some(theme) = self.theme.borrow().clone() else { return };
        let c = theme.colors();
        let rich = self.rich.get();
        let fg = c.fg;
        let dim = |a: f32| palette::gdk(fg, a);
        self.flash.set_paragraph_background_rgba(Some(&palette::gdk(&theme.accent, 0.16)));
        self.found.set_background_rgba(Some(&palette::gdk(c.yellow, 0.38)));
        let t = &self.tags;
        let mono = theme.code_family();

        let scales = [1.95, 1.55, 1.28, 1.12, 1.0, 1.0];
        let weights = [800, 760, 720, 700, 680, 650];
        let above = [22, 18, 12, 8, 6, 6];
        for (i, tag) in t.h.iter().enumerate() {
            tag.set_foreground_rgba(Some(&palette::gdk(c.heading, if i == 5 { 0.75 } else { 1.0 })));
            tag.set_weight(weights[i]);
            tag.set_scale(if rich { scales[i] } else { 1.0 });
            tag.set_pixels_above_lines(if rich { above[i] + LINE_GAP } else { 0 });
            tag.set_pixels_below_lines(0);
        }
        t.strong.set_weight(700);
        t.emph.set_style(pango::Style::Italic);
        t.strike.set_strikethrough(true);
        t.strike.set_foreground_rgba(Some(&dim(0.55)));

        t.code.set_family(Some(&mono));
        t.code.set_foreground_rgba(Some(&palette::gdk(c.code_inline, 1.0)));
        t.code.set_background_rgba(Some(&dim(0.07)));
        t.code.set_scale(if rich { 0.9 } else { 1.0 });

        let accent = palette::gdk(&theme.accent, 1.0);
        t.link.set_foreground_rgba(Some(&accent));
        t.link.set_underline(pango::Underline::Single);
        t.link.set_underline_rgba(Some(&palette::gdk(&theme.accent, 0.4)));
        t.url.set_foreground_rgba(Some(&dim(0.45)));
        t.url.set_underline(pango::Underline::None);
        t.image.set_foreground_rgba(Some(&dim(0.5)));

        t.list.set_foreground_rgba(Some(&accent));
        t.list.set_weight(700);
        t.task.set_foreground_rgba(Some(&accent));
        t.task.set_family(Some(&mono));
        t.task.set_weight(700);
        t.task_done.set_foreground_rgba(Some(&palette::gdk(c.green, 1.0)));
        t.task_done.set_family(Some(&mono));
        t.task_done.set_weight(700);
        t.done.set_strikethrough(true);
        t.done.set_foreground_rgba(Some(&dim(0.5)));

        t.math.set_family(Some(&mono));
        t.math.set_foreground_rgba(Some(&palette::gdk(c.purple, 1.0)));
        t.math.set_scale(if rich { 0.92 } else { 1.0 });
        t.html.set_foreground_rgba(Some(&palette::gdk(c.tag, 0.8)));
        t.table.set_family(Some(&mono));
        t.table.set_scale(if rich { 0.9 } else { 1.0 });
        t.meta.set_family(Some(&mono));
        t.meta.set_foreground_rgba(Some(&dim(0.55)));
        t.meta.set_scale(if rich { 0.88 } else { 1.0 });
        t.footnote.set_foreground_rgba(Some(&accent));
        t.footnote.set_scale(0.85);
        t.rule.set_foreground_rgba(Some(&dim(0.35)));

        t.codeblock.set_family(Some(&mono));
        t.codeblock.set_foreground_rgba(Some(&palette::gdk(fg, 0.92)));
        t.codeblock.set_scale(if rich { 0.9 } else { 1.0 });
        t.fence.set_family(Some(&mono));
        t.fence.set_foreground_rgba(Some(&dim(0.4)));
        t.fence.set_scale(if rich { 0.78 } else { 1.0 });

        t.quote.set_foreground_rgba(Some(&palette::gdk(c.quote, 1.0)));
        t.quote.set_style(if rich { pango::Style::Italic } else { pango::Style::Normal });
        for (a, tag) in &t.alert {
            let col = match a {
                Alert::Note => c.blue,
                Alert::Tip => c.green,
                Alert::Important => c.purple,
                Alert::Warning => c.yellow,
                Alert::Caution => c.red,
            };
            tag.set_foreground_rgba(Some(&palette::gdk(col, 1.0)));
            tag.set_weight(700);
            tag.set_style(pango::Style::Normal);
        }
        for (r, tag) in &t.tok {
            tag.set_foreground_rgba(Some(&palette::gdk(c.role(*r), 1.0)));
            tag.set_style(if *r == Role::Comment { pango::Style::Italic } else { pango::Style::Normal });
        }
        t.marker.set_foreground_rgba(Some(&dim(0.36)));
        self.update_quote_margin();

        self.view.set_paint(Paint {
            card: dim(if theme.dark { 0.055 } else { 0.045 }),
            card_border: dim(if theme.dark { 0.08 } else { 0.07 }),
            label: dim(0.45),
            rule: dim(0.28),
            quote: palette::gdk(&theme.accent, 0.55),
            text: palette::gdk(c.fg, 1.0),
        });
    }

    // ───────────── vim ─────────────

    fn ask(&self, ask: VimAsk) {
        for cb in self.on_vim_ask.borrow().iter() {
            cb(ask.clone());
        }
    }

    fn emit_vim(&self, mode: VimMode, keys: String) {
        for cb in self.on_vim.borrow().iter() {
            cb((mode, keys.clone()));
        }
    }

    /// Up and Down move through a wrapped paragraph one visual line at a
    /// time, as they do without vim; vim itself would jump over the whole
    /// paragraph. A pending count or operator (`3`, `d`) keeps vim's meaning.
    ///
    /// Also Ctrl+Shift+V, which vim only takes as paste while inserting.
    fn vim_key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
        let ctrl_shift = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK;
        if key == gdk::Key::V && state.contains(ctrl_shift) && self.vim_mode.get() == VimMode::Normal {
            self.view.emit_paste_clipboard();
            return glib::Propagation::Stop;
        }
        // gt and gT go through the tabs; vim emulation has neither.
        if matches!(key, gdk::Key::t | gdk::Key::T) && self.vim_mode.get() == VimMode::Normal {
            let ctx = self.vim.borrow().as_ref().map(|(ctx, _)| ctx.clone());
            if let Some(ctx) = ctx.filter(|c| vim_text(c, "command-text") == "g") {
                ctx.reset();
                self.ask(VimAsk::Turn(if key == gdk::Key::t { 1 } else { -1 }));
                return glib::Propagation::Stop;
            }
        }
        if let Some(stop) = self.home_end(key, state) {
            return stop;
        }
        if let Some(stop) = self.vim_delete(key, state) {
            return stop;
        }
        let down = match key {
            gdk::Key::Down | gdk::Key::KP_Down => true,
            gdk::Key::Up | gdk::Key::KP_Up => false,
            _ => return glib::Propagation::Proceed,
        };
        let mods = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK;
        if state.intersects(mods) || self.view.wrap_mode() == gtk::WrapMode::None {
            return glib::Propagation::Proceed;
        }
        let mode = self.vim_mode.get();
        if self.vim.borrow().is_none()
            || self.vim_pending()
            || !matches!(mode, VimMode::Normal | VimMode::Insert | VimMode::Replace)
        {
            return glib::Propagation::Proceed;
        }
        self.view.emit_move_cursor(gtk::MovementStep::DisplayLines, if down { 1 } else { -1 }, false);
        if mode == VimMode::Normal {
            self.onto_char();
        }
        glib::Propagation::Stop
    }

    /// A count or an operator typed in vim, waiting for its motion.
    fn vim_pending(&self) -> bool {
        self.vim.borrow().as_ref().is_some_and(|(ctx, _)| !vim_text(ctx, "command-text").is_empty())
    }

    /// Normal mode sits on a character, never past the end of a line.
    fn onto_char(&self) {
        let it = self.buffer.iter_at_mark(&self.buffer.get_insert());
        if it.ends_line() && !it.starts_line() {
            let mut back = it;
            back.backward_char();
            self.buffer.place_cursor(&back);
        }
    }

    /// Home and End go to the ends of the wrapped line on screen, or of the
    /// whole paragraph, as the setting says, with or without vim.
    fn home_end(&self, key: gdk::Key, state: gdk::ModifierType) -> Option<glib::Propagation> {
        let forward = match key {
            gdk::Key::End | gdk::Key::KP_End => true,
            gdk::Key::Home | gdk::Key::KP_Home => false,
            _ => return None,
        };
        // Ctrl+Home and Ctrl+End go to the ends of the document.
        if state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
            return None;
        }
        let mode = self.vim_mode.get();
        // Visual mode keeps its own selection; leave it to vim.
        if !matches!(mode, VimMode::Off | VimMode::Normal | VimMode::Insert | VimMode::Replace) || self.vim_pending() {
            return None;
        }
        let wrapped = self.wrapped_ends.get() && self.view.wrap_mode() != gtk::WrapMode::None;
        let step = if wrapped { gtk::MovementStep::DisplayLineEnds } else { gtk::MovementStep::ParagraphEnds };
        let extend = state.contains(gdk::ModifierType::SHIFT_MASK) && mode != VimMode::Normal;
        self.view.emit_move_cursor(step, if forward { 1 } else { -1 }, extend);
        if mode == VimMode::Normal && forward {
            let it = self.buffer.iter_at_mark(&self.buffer.get_insert());
            // The end of a wrapped row is where the next one starts: step
            // back onto the row's last character.
            if !it.ends_line() {
                let mut back = it;
                back.backward_char();
                self.buffer.place_cursor(&back);
            }
            self.onto_char();
        }
        Some(glib::Propagation::Stop)
    }

    /// Delete in Normal mode deletes the character under the cursor, as in
    /// vim; the emulation leaves the key alone.
    fn vim_delete(&self, key: gdk::Key, state: gdk::ModifierType) -> Option<glib::Propagation> {
        if !matches!(key, gdk::Key::Delete | gdk::Key::KP_Delete)
            || self.vim_mode.get() != VimMode::Normal
            || self.vim_pending()
            || state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK)
        {
            return None;
        }
        let mut start = self.buffer.iter_at_mark(&self.buffer.get_insert());
        if !start.ends_line() {
            let mut end = start;
            end.forward_char();
            self.buffer.begin_user_action();
            self.buffer.delete(&mut start, &mut end);
            self.buffer.end_user_action();
            self.onto_char();
        }
        Some(glib::Propagation::Stop)
    }

    pub fn set_vim(self: &Rc<Self>, on: bool) {
        let has = self.vim.borrow().is_some();
        if on == has {
            return;
        }
        if on {
            let ctx = sourceview::VimIMContext::new();
            let key = gtk::EventControllerKey::new();
            key.set_im_context(Some(&ctx));
            key.set_propagation_phase(gtk::PropagationPhase::Capture);
            self.view.add_controller(key.clone());
            ctx.set_client_widget(Some(&self.view));
            self.vim_mode.set(VimMode::Normal);

            let update = clone!(
                #[weak(rename_to = ed)]
                self,
                move |ctx: &sourceview::VimIMContext| {
                    let bar = vim_text(ctx, "command-bar-text");
                    let keys = vim_text(ctx, "command-text");
                    let mode = if bar.starts_with("-- INSERT") {
                        VimMode::Insert
                    } else if bar.starts_with("-- VISUAL") {
                        VimMode::Visual
                    } else if bar.starts_with("-- REPLACE") {
                        VimMode::Replace
                    } else if bar.starts_with(':') || bar.starts_with('/') || bar.starts_with('?') {
                        VimMode::Command
                    } else {
                        VimMode::Normal
                    };
                    ed.vim_mode.set(mode);
                    let shown = if mode == VimMode::Command { bar } else { keys };
                    ed.emit_vim(mode, shown);
                }
            );
            ctx.connect_command_bar_text_notify(update.clone());
            ctx.connect_command_text_notify(update);
            ctx.connect_write(clone!(
                #[weak(rename_to = ed)]
                self,
                move |_, _, path| ed.ask(VimAsk::Write(path.map(str::to_string)))
            ));
            ctx.connect_execute_command(clone!(
                #[weak(rename_to = ed)]
                self,
                #[upgrade_or]
                false,
                move |_, cmd| {
                    let Some(ask) = vim_command(cmd) else { return false };
                    ed.ask(ask);
                    true
                }
            ));
            *self.vim.borrow_mut() = Some((ctx, key));
            self.emit_vim(VimMode::Normal, String::new());
        } else if let Some((ctx, key)) = self.vim.borrow_mut().take() {
            self.view.remove_controller(&key);
            ctx.set_client_widget(None::<&gtk::Widget>);
            self.view.set_overwrite(false);
            self.vim_mode.set(VimMode::Off);
            self.emit_vim(VimMode::Off, String::new());
        }
    }

    // ───────────── navigation ─────────────

    /// Top visible source line, fractional, 0-based.
    pub fn top_line(&self) -> f64 {
        let vis = self.view.visible_rect();
        let (iter, _) = self.view.line_at_y(vis.y());
        let (y, h) = self.view.line_yrange(&iter);
        let frac = if h > 0 { ((vis.y() - y) as f64 / h as f64).clamp(0.0, 1.0) } else { 0.0 };
        iter.line() as f64 + frac
    }

    pub fn scroll_to_line(&self, line: f64) {
        let l = line.max(0.0);
        let Some(iter) = self.buffer.iter_at_line(l.floor() as i32) else { return };
        let (y, h) = self.view.line_yrange(&iter);
        let target = y as f64 + (l.fract() * h as f64);
        let adj = self.scroller.vadjustment();
        adj.set_value(target.clamp(adj.lower(), (adj.upper() - adj.page_size()).max(adj.lower())));
    }

    pub fn goto_line(&self, line: usize) {
        if let Some(iter) = self.buffer.iter_at_line(line as i32) {
            self.buffer.place_cursor(&iter);
            let mark = self.buffer.get_insert();
            self.view.scroll_to_mark(&mark, 0.0, true, 0.0, 0.18);
        }
        self.view.grab_focus();
    }

    pub fn toggle_task_on_line(&self, line: usize) {
        let doc = self.doc();
        if let Some(task) = doc.tasks.iter().find(|t| doc.line_of(t.marker.start) == line) {
            self.toggle_task(&doc, task.marker.start, task.checked);
        }
    }

    fn toggle_task(&self, doc: &Doc, marker_start: usize, checked: bool) {
        let mut a = self.iter_at(doc, marker_start + 1);
        let mut b = a;
        b.forward_char();
        self.buffer.begin_user_action();
        self.buffer.delete(&mut a, &mut b);
        self.buffer.insert(&mut a, if checked { " " } else { "x" });
        self.buffer.end_user_action();
    }

    fn clicked(&self, x: f64, y: f64, ctrl: bool) {
        let (bx, by) = self.view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let Some(iter) = self.view.iter_at_location(bx, by) else { return };
        let doc = self.doc();
        let off = iter.offset();
        let byte_of = |it: &gtk::TextIter| -> usize {
            let l = it.line() as usize;
            doc.line_starts.get(l).copied().unwrap_or(0) + it.line_index() as usize
        };
        let pos = byte_of(&iter);
        let _ = off;
        if ctrl {
            if let Some(link) = doc.links.iter().find(|l| l.range.start <= pos && pos < l.range.end) {
                for cb in self.on_link.borrow().iter() {
                    cb(link.url.clone());
                }
            }
            return;
        }
        if self.rich.get() && !self.buffer.has_selection() {
            if let Some(task) = doc.tasks.iter().find(|t| t.marker.start <= pos && pos < t.marker.end) {
                self.toggle_task(&doc, task.marker.start, task.checked);
            }
        }
    }

    // ───────────── formatting ─────────────

    /// Wrap the selection (or the word at the cursor) in `pre`/`post`, or
    /// unwrap it when it is already wrapped.
    pub fn wrap(&self, pre: &str, post: &str) {
        let buf = &self.buffer;
        let (mut s, mut e) = match buf.selection_bounds() {
            Some(b) => b,
            None => {
                let it = buf.iter_at_mark(&buf.get_insert());
                let (mut a, mut b) = (it, it);
                if it.inside_word() || it.ends_word() {
                    if !a.starts_word() {
                        a.backward_word_start();
                    }
                    if !b.ends_word() {
                        b.forward_word_end();
                    }
                }
                (a, b)
            }
        };
        let inner = buf.text(&s, &e, true).to_string();
        let mut before = s;
        let mut after = e;
        before.backward_chars(pre.chars().count() as i32);
        after.forward_chars(post.chars().count() as i32);
        buf.begin_user_action();
        if buf.text(&before, &s, true) == pre && buf.text(&e, &after, true) == post {
            let so = before.offset();
            buf.delete(&mut e, &mut after);
            let mut s2 = buf.iter_at_offset(s.offset());
            let mut b2 = buf.iter_at_offset(so);
            buf.delete(&mut b2, &mut s2);
            let a = buf.iter_at_offset(so);
            let b = buf.iter_at_offset(so + inner.chars().count() as i32);
            buf.select_range(&a, &b);
        } else {
            let so = s.offset();
            buf.insert(&mut e, post);
            s = buf.iter_at_offset(so);
            buf.insert(&mut s, pre);
            let a = buf.iter_at_offset(so + pre.chars().count() as i32);
            let b = buf.iter_at_offset(so + (pre.chars().count() + inner.chars().count()) as i32);
            buf.select_range(&a, &b);
        }
        buf.end_user_action();
        self.view.grab_focus();
    }

    /// Inserts at a mark, as one undo step, and leaves the cursor after it.
    pub fn insert_at_mark(&self, mark: &gtk::TextMark, text: &str) {
        let buf = &self.buffer;
        buf.begin_user_action();
        let mut it = buf.iter_at_mark(mark);
        buf.insert(&mut it, text);
        buf.place_cursor(&it);
        buf.end_user_action();
        self.view.grab_focus();
    }

    pub fn insert_link(&self) {
        let buf = &self.buffer;
        buf.begin_user_action();
        if let Some((mut s, mut e)) = buf.selection_bounds() {
            let text = buf.text(&s, &e, true).to_string();
            let so = s.offset();
            buf.delete(&mut s, &mut e);
            let mut it = buf.iter_at_offset(so);
            let is_url = text.starts_with("http://") || text.starts_with("https://");
            let inserted = if is_url { format!("[]({text})") } else { format!("[{text}]()") };
            buf.insert(&mut it, &inserted);
            let cursor = if is_url { so + 1 } else { so + text.chars().count() as i32 + 3 };
            buf.place_cursor(&buf.iter_at_offset(cursor));
        } else {
            let mut it = buf.iter_at_mark(&buf.get_insert());
            let so = it.offset();
            buf.insert(&mut it, "[](https://)");
            buf.place_cursor(&buf.iter_at_offset(so + 1));
        }
        buf.end_user_action();
        self.view.grab_focus();
    }

    /// Toggle a heading level on the current line (0 removes it).
    pub fn set_heading(&self, level: usize) {
        let buf = &self.buffer;
        let it = buf.iter_at_mark(&buf.get_insert());
        let mut start = it;
        start.set_line_offset(0);
        let mut end = start;
        if !end.ends_line() {
            end.forward_to_line_end();
        }
        let line = buf.text(&start, &end, true).to_string();
        let hashes = line.chars().take_while(|&c| c == '#').count();
        let rest = line[hashes..].trim_start();
        let new = if level == 0 || hashes == level {
            rest.to_string()
        } else {
            format!("{} {}", "#".repeat(level), rest)
        };
        buf.begin_user_action();
        let mut s = start;
        buf.delete(&mut s, &mut end);
        buf.insert(&mut s, &new);
        buf.end_user_action();
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() + 0 && i + 2 <= b.len() - 1 {
            // `get`: the two bytes may cut a character in half.
            if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::percent_decode;

    #[test]
    fn reads_vim_commands() {
        use super::{vim_command, VimAsk};
        assert_eq!(vim_command(":q"), Some(VimAsk::Close { save: false, force: false }));
        assert_eq!(vim_command("q!"), Some(VimAsk::Close { save: false, force: true }));
        assert_eq!(vim_command(":wq"), Some(VimAsk::Close { save: true, force: false }));
        assert_eq!(vim_command(":qa!"), Some(VimAsk::CloseAll { force: true }));
        assert_eq!(vim_command(":tabnew"), Some(VimAsk::Open(None)));
        assert_eq!(vim_command(":e my notes.md"), Some(VimAsk::Open(Some("my notes.md".into()))));
        assert_eq!(vim_command(":e"), None);
        assert_eq!(vim_command(":s/q/x/"), None);
    }

    #[test]
    fn decodes_image_paths() {
        assert_eq!(percent_decode("My%20photo%20%281%29.png"), "My photo (1).png");
        assert_eq!(percent_decode("100%é.png"), "100%é.png");
        assert_eq!(percent_decode("a%2"), "a%2");
    }
}
