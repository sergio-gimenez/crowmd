//! One document window.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::{gdk, gio};
use sourceview::prelude::*;

use crate::editor::{Editor, VimMode};
use crate::images;
use crate::markdown::{self, Doc, Heading};
use crate::preview::Preview;
use crate::render::Renderer;
use crate::settings::{self, Settings};
use crate::theme::Theme;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Write,
    Source,
    Split,
    Preview,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Write => "write",
            Mode::Source => "source",
            Mode::Split => "split",
            Mode::Preview => "preview",
        }
    }
    pub fn from_name(s: &str) -> Mode {
        match s {
            "source" => Mode::Source,
            "split" => Mode::Split,
            "preview" => Mode::Preview,
            _ => Mode::Write,
        }
    }
    fn shows_preview(self) -> bool {
        matches!(self, Mode::Split | Mode::Preview)
    }
}

thread_local! {
    // The registry owns the windows; a window leaves it when GTK destroys it.
    static WINDOWS: RefCell<Vec<Rc<Window>>> = const { RefCell::new(Vec::new()) };
}

pub fn all() -> Vec<Rc<Window>> {
    WINDOWS.with(|w| w.borrow().clone())
}

pub const WELCOME: &str = include_str!("../assets/welcome.md");

fn now_ms() -> i64 {
    glib::monotonic_time() / 1000
}

fn tilde(p: &Path) -> String {
    let home = glib::home_dir();
    match p.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => p.display().to_string(),
    }
}

fn is_markdown(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("md" | "markdown" | "mdown" | "mkd" | "mkdn" | "mdx" | "txt")
    )
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub struct Window {
    pub win: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    split: adw::OverlaySplitView,
    title: adw::WindowTitle,
    modes: adw::ToggleGroup,
    banner: adw::Banner,
    pub editor: Rc<Editor>,
    pub preview: Rc<Preview>,
    renderer: Rc<Renderer>,
    paned: gtk::Paned,
    stage: gtk::Overlay,
    vim_pill: gtk::Label,
    vim_keys: gtk::Label,
    pos_label: gtk::Label,
    words_label: gtk::Label,
    outline: gtk::ListBox,
    outline_stack: gtk::Stack,
    files: gtk::ListBox,
    files_stack: gtk::Stack,
    search_bar: gtk::SearchBar,
    search_entry: gtk::SearchEntry,
    replace_entry: gtk::Entry,
    replace_row: gtk::Box,
    search_count: gtk::Label,
    search: sourceview::SearchContext,
    file: RefCell<Option<gio::File>>,
    welcome: Cell<bool>,
    mode: Cell<Mode>,
    render_timer: RefCell<Option<glib::SourceId>>,
    autosave_timer: RefCell<Option<glib::SourceId>>,
    guard_editor: Cell<i64>,
    guard_preview: Cell<i64>,
    preview_line: Cell<f64>,
    headings: RefCell<Vec<Heading>>,
    monitor: RefCell<Option<gio::FileMonitor>>,
    ignore_disk_until: Cell<i64>,
    closing: Cell<bool>,
}

impl Window {
    pub fn new(app: &adw::Application) -> Rc<Window> {
        let s = settings::get();
        let editor = Editor::new();
        let preview = Preview::new();

        // ── editor stage with the floating status chip ──
        editor.scroller.add_css_class("lucent-editor-scroller");
        let stage = gtk::Overlay::new();
        stage.add_css_class("lucent-stage");
        stage.set_child(Some(&editor.scroller));
        let chip = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        chip.add_css_class("status-chip");
        chip.set_halign(gtk::Align::End);
        chip.set_valign(gtk::Align::End);
        chip.set_margin_end(14);
        chip.set_margin_bottom(10);
        chip.set_can_target(false);
        let vim_keys = gtk::Label::new(None);
        vim_keys.add_css_class("vim-keys");
        let pos_label = gtk::Label::new(Some("Ln 1, Col 1"));
        pos_label.add_css_class("dim");
        let words_label = gtk::Label::new(Some("0 words"));
        words_label.add_css_class("dim");
        let vim_pill = gtk::Label::new(Some("Normal"));
        vim_pill.add_css_class("vim-pill");
        vim_pill.add_css_class("normal");
        vim_pill.set_visible(false);
        chip.append(&vim_keys);
        chip.append(&pos_label);
        chip.append(&words_label);
        chip.append(&vim_pill);
        stage.add_overlay(&chip);
        // Draws math and diagrams for Write mode; never seen, never clicked.
        let renderer = Renderer::new();
        stage.add_overlay(&renderer.webview);
        editor.set_renderer(renderer.clone());

        let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
        paned.add_css_class("lucent-paned");
        paned.set_start_child(Some(&stage));
        paned.set_end_child(Some(&preview.frame));
        paned.set_shrink_start_child(false);
        paned.set_shrink_end_child(false);
        stage.set_size_request(280, -1);
        preview.frame.set_size_request(280, -1);

        // ── find & replace ──
        let search_entry = gtk::SearchEntry::new();
        search_entry.set_placeholder_text(Some("Find"));
        search_entry.set_hexpand(true);
        let search_count = gtk::Label::new(None);
        search_count.add_css_class("search-count");
        let prev_btn = gtk::Button::from_icon_name("go-up-symbolic");
        prev_btn.set_tooltip_text(Some("Previous match (Shift+Enter)"));
        let next_btn = gtk::Button::from_icon_name("go-down-symbolic");
        next_btn.set_tooltip_text(Some("Next match (Enter)"));
        let nav = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        nav.add_css_class("linked");
        nav.append(&prev_btn);
        nav.append(&next_btn);
        let replace_toggle = gtk::ToggleButton::new();
        replace_toggle.set_icon_name("edit-find-replace-symbolic");
        replace_toggle.set_tooltip_text(Some("Replace (Ctrl+H)"));
        replace_toggle.add_css_class("flat");
        let find_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        find_row.append(&search_entry);
        find_row.append(&search_count);
        find_row.append(&nav);
        find_row.append(&replace_toggle);
        let replace_entry = gtk::Entry::new();
        replace_entry.set_placeholder_text(Some("Replace with"));
        replace_entry.set_hexpand(true);
        let replace_btn = gtk::Button::with_label("Replace");
        let replace_all_btn = gtk::Button::with_label("Replace All");
        let replace_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        replace_row.append(&replace_entry);
        replace_row.append(&replace_btn);
        replace_row.append(&replace_all_btn);
        replace_row.set_visible(false);
        replace_toggle.bind_property("active", &replace_row, "visible").sync_create().build();
        let search_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        search_box.set_width_request(420);
        search_box.set_halign(gtk::Align::Center);
        search_box.append(&find_row);
        search_box.append(&replace_row);
        let search_bar = gtk::SearchBar::new();
        search_bar.set_child(Some(&search_box));
        search_bar.connect_entry(&search_entry);
        search_bar.set_show_close_button(true);
        let search = sourceview::SearchContext::new(&editor.buffer, None::<&sourceview::SearchSettings>);
        search.set_highlight(true);
        search.settings().set_wrap_around(true);

        // ── header ──
        let title = adw::WindowTitle::new("Untitled", "");
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&title));
        let sidebar_btn = gtk::ToggleButton::new();
        sidebar_btn.set_icon_name("sidebar-show-symbolic");
        sidebar_btn.set_tooltip_text(Some("Outline and files (F9)"));
        header.pack_start(&sidebar_btn);
        let open_btn = gtk::Button::from_icon_name("document-open-symbolic");
        open_btn.set_tooltip_text(Some("Open a file (Ctrl+O)"));
        open_btn.set_action_name(Some("win.open"));
        header.pack_start(&open_btn);

        let menu = gio::Menu::new();
        let s1 = gio::Menu::new();
        s1.append(Some("New Window"), Some("app.new-window"));
        s1.append(Some("Open…"), Some("win.open"));
        s1.append(Some("Save As…"), Some("win.save-as"));
        s1.append(Some("Print…"), Some("win.print"));
        menu.append_section(None, &s1);
        let s2 = gio::Menu::new();
        s2.append(Some("Find and Replace"), Some("win.find"));
        s2.append(Some("Vim Motions"), Some("win.vim"));
        menu.append_section(None, &s2);
        let s3 = gio::Menu::new();
        s3.append(Some("Preferences"), Some("app.preferences"));
        s3.append(Some("Keyboard Shortcuts"), Some("app.shortcuts"));
        s3.append(Some("Welcome Guide"), Some("app.welcome"));
        s3.append(Some("About Lucent"), Some("app.about"));
        menu.append_section(None, &s3);
        let menu_btn = gtk::MenuButton::new();
        menu_btn.set_icon_name("open-menu-symbolic");
        menu_btn.set_menu_model(Some(&menu));
        menu_btn.set_primary(true);
        menu_btn.set_tooltip_text(Some("Main menu"));
        header.pack_end(&menu_btn);

        let modes = adw::ToggleGroup::new();
        modes.add_css_class("mode-switch");
        for (name, icon, tip) in [
            ("write", "lucent-write-symbolic", "Write (Ctrl+1)"),
            ("source", "lucent-source-symbolic", "Source (Ctrl+2)"),
            ("split", "lucent-split-symbolic", "Split (Ctrl+3)"),
            ("preview", "lucent-preview-symbolic", "Preview (Ctrl+4)"),
        ] {
            let t = adw::Toggle::builder().name(name).icon_name(icon).tooltip(tip).build();
            modes.add(t);
        }
        header.pack_end(&modes);

        let banner = adw::Banner::new("This file changed on disk");
        banner.set_button_label(Some("Reload"));

        let content = adw::ToolbarView::new();
        content.set_top_bar_style(adw::ToolbarStyle::Flat);
        content.add_top_bar(&header);
        content.add_top_bar(&banner);
        content.add_top_bar(&search_bar);
        content.set_content(Some(&paned));

        // ── sidebar ──
        let outline = gtk::ListBox::new();
        outline.add_css_class("navigation-sidebar");
        outline.set_selection_mode(gtk::SelectionMode::Single);
        let outline_empty = adw::StatusPage::builder()
            .icon_name("view-list-bullet-symbolic")
            .title("No headings")
            .description("Start a line with # to add one")
            .build();
        outline_empty.add_css_class("compact");
        let outline_stack = gtk::Stack::new();
        outline_stack.add_named(&gtk::ScrolledWindow::builder().child(&outline).vexpand(true).build(), Some("list"));
        outline_stack.add_named(&outline_empty, Some("empty"));
        outline_stack.set_visible_child_name("empty");

        let files = gtk::ListBox::new();
        files.add_css_class("navigation-sidebar");
        let files_empty = adw::StatusPage::builder()
            .icon_name("folder-symbolic")
            .title("No folder")
            .description("Save or open a file to see the documents next to it")
            .build();
        files_empty.add_css_class("compact");
        let files_stack = gtk::Stack::new();
        files_stack.add_named(&gtk::ScrolledWindow::builder().child(&files).vexpand(true).build(), Some("list"));
        files_stack.add_named(&files_empty, Some("empty"));
        files_stack.set_visible_child_name("empty");

        let side_stack = adw::ViewStack::new();
        side_stack.add_titled_with_icon(&outline_stack, Some("outline"), "Outline", "view-list-bullet-symbolic");
        side_stack.add_titled_with_icon(&files_stack, Some("files"), "Files", "folder-symbolic");
        let switcher = adw::InlineViewSwitcher::new();
        switcher.set_stack(Some(&side_stack));
        switcher.set_display_mode(adw::InlineViewSwitcherDisplayMode::Labels);
        switcher.add_css_class("flat");
        let side_header = adw::HeaderBar::new();
        side_header.set_title_widget(Some(&switcher));
        side_header.set_show_end_title_buttons(false);
        let side = adw::ToolbarView::new();
        side.add_css_class("lucent-sidebar");
        side.add_top_bar(&side_header);
        side.set_content(Some(&side_stack));

        let split = adw::OverlaySplitView::new();
        split.set_sidebar(Some(&side));
        split.set_content(Some(&content));
        split.set_min_sidebar_width(210.0);
        split.set_max_sidebar_width(300.0);
        split.set_show_sidebar(s.sidebar);
        split.bind_property("show-sidebar", &sidebar_btn, "active").bidirectional().sync_create().build();

        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&split));

        let win = adw::ApplicationWindow::builder()
            .application(app)
            .default_width(s.width.max(480))
            .default_height(s.height.max(360))
            .maximized(s.maximized)
            .content(&toasts)
            .title("Lucent")
            .build();
        win.add_css_class("lucent");

        let bp = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            820.0,
            adw::LengthUnit::Sp,
        ));
        bp.add_setter(&split, "collapsed", Some(&true.to_value()));
        win.add_breakpoint(bp);

        let w = Rc::new(Window {
            win,
            toasts,
            split,
            title,
            modes,
            banner,
            editor,
            preview,
            renderer,
            paned,
            stage,
            vim_pill,
            vim_keys,
            pos_label,
            words_label,
            outline,
            outline_stack,
            files,
            files_stack,
            search_bar,
            search_entry,
            replace_entry,
            replace_row,
            search_count,
            search,
            file: RefCell::new(None),
            welcome: Cell::new(false),
            // A new window starts somewhere you can type, never in Preview.
            mode: Cell::new(match Mode::from_name(&s.mode) {
                Mode::Preview => Mode::Write,
                m => m,
            }),
            render_timer: RefCell::new(None),
            autosave_timer: RefCell::new(None),
            guard_editor: Cell::new(0),
            guard_preview: Cell::new(0),
            preview_line: Cell::new(0.0),
            headings: RefCell::new(Vec::new()),
            monitor: RefCell::new(None),
            ignore_disk_until: Cell::new(0),
            closing: Cell::new(false),
        });
        WINDOWS.with(|ws| ws.borrow_mut().push(w.clone()));
        w.win.connect_destroy(|win| {
            WINDOWS.with(|ws| ws.borrow_mut().retain(|x| &x.win != win));
        });

        w.wire(&prev_btn, &next_btn, &replace_btn, &replace_all_btn);
        w.add_actions();
        w.apply_settings(&s);
        w.apply_theme(&Theme::current());
        w.set_mode(w.mode.get(), false);
        w.modes.set_active_name(Some(w.mode.get().name()));
        w.update_title();
        w
    }

    // ───────────────────────── wiring ─────────────────────────

    fn wire(self: &Rc<Self>, prev_btn: &gtk::Button, next_btn: &gtk::Button, replace_btn: &gtk::Button, replace_all_btn: &gtk::Button) {
        let ed = &self.editor;

        ed.connect_analyzed(clone!(
            #[weak(rename_to = w)]
            self,
            move |doc| w.analyzed(doc)
        ));
        ed.connect_cursor(clone!(
            #[weak(rename_to = w)]
            self,
            move |(line, col)| {
                w.pos_label.set_label(&format!("Ln {line}, Col {col}"));
                w.highlight_outline(line as usize - 1);
            }
        ));
        ed.connect_vim(clone!(
            #[weak(rename_to = w)]
            self,
            move |(mode, keys)| w.show_vim(mode, &keys)
        ));
        ed.connect_vim_write(clone!(
            #[weak(rename_to = w)]
            self,
            move |path| {
                glib::spawn_future_local(clone!(
                    #[weak]
                    w,
                    async move {
                        if let Some(p) = path.filter(|p| !p.is_empty()) {
                            let base = w.base_dir().unwrap_or_else(glib::home_dir);
                            let target = base.join(p);
                            *w.file.borrow_mut() = Some(gio::File::for_path(&target));
                            w.welcome.set(false);
                        }
                        w.save().await;
                    }
                ));
            }
        ));
        ed.connect_vim_quit(clone!(
            #[weak(rename_to = w)]
            self,
            move |force| {
                if force {
                    w.closing.set(true);
                }
                w.win.close();
            }
        ));
        ed.connect_link(clone!(
            #[weak(rename_to = w)]
            self,
            move |url| w.open_link(&url)
        ));

        self.editor.buffer.connect_modified_changed(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| w.update_title()
        ));
        self.editor.buffer.connect_changed(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| w.schedule_autosave()
        ));

        // Scroll sync, both directions.
        self.editor.scroller.vadjustment().connect_value_changed(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| {
                if w.mode.get() != Mode::Split || !settings::get().sync_scroll || now_ms() < w.guard_editor.get() {
                    return;
                }
                w.guard_preview.set(now_ms() + 160);
                let line = w.editor.top_line();
                w.preview_line.set(line);
                w.preview.scroll_to_line(line);
            }
        ));
        self.preview.connect_scroll(clone!(
            #[weak(rename_to = w)]
            self,
            move |line| {
                w.preview_line.set(line);
                if w.mode.get() != Mode::Split || !settings::get().sync_scroll || now_ms() < w.guard_preview.get() {
                    return;
                }
                w.guard_editor.set(now_ms() + 160);
                w.editor.scroll_to_line(line);
            }
        ));
        self.preview.connect_task(clone!(
            #[weak(rename_to = w)]
            self,
            move |line| w.editor.toggle_task_on_line(line)
        ));
        self.preview.connect_jump(clone!(
            #[weak(rename_to = w)]
            self,
            move |line| {
                if w.mode.get() == Mode::Preview {
                    w.modes.set_active_name(Some("split"));
                }
                w.editor.goto_line(line);
            }
        ));
        self.preview.connect_link(clone!(
            #[weak(rename_to = w)]
            self,
            move |uri| w.open_link(&uri)
        ));

        self.modes.connect_active_name_notify(clone!(
            #[weak(rename_to = w)]
            self,
            move |g| {
                if let Some(name) = g.active_name() {
                    let m = Mode::from_name(&name);
                    if m != w.mode.get() {
                        w.set_mode(m, true);
                        settings::update_quiet(|s| s.mode = m.name().into());
                    }
                }
            }
        ));

        self.outline.connect_row_activated(clone!(
            #[weak(rename_to = w)]
            self,
            move |_, row| {
                let idx = row.index() as usize;
                let line = w.headings.borrow().get(idx).map(|h| h.line);
                if let Some(line) = line {
                    if w.mode.get() == Mode::Preview {
                        w.preview.scroll_to_line(line as f64);
                    } else {
                        w.editor.goto_line(line);
                        if w.mode.get() == Mode::Split {
                            w.preview.scroll_to_line(line as f64);
                        }
                    }
                    if w.split.is_collapsed() {
                        w.split.set_show_sidebar(false);
                    }
                }
            }
        ));
        self.files.connect_row_activated(clone!(
            #[weak(rename_to = w)]
            self,
            move |_, row| {
                let name = row.widget_name();
                let path = PathBuf::from(name.as_str());
                let file = gio::File::for_path(&path);
                if w.file.borrow().as_ref().map(|f| f.equal(&file)).unwrap_or(false) {
                    return;
                }
                glib::spawn_future_local(clone!(
                    #[weak]
                    w,
                    async move {
                        w.open_file(file).await;
                    }
                ));
            }
        ));

        self.banner.connect_button_clicked(clone!(
            #[weak(rename_to = w)]
            self,
            move |b| {
                b.set_revealed(false);
                let file = w.file.borrow().clone();
                if let Some(f) = file {
                    glib::spawn_future_local(async move {
                        w.load(f, true).await;
                    });
                }
            }
        ));

        // Search
        let search = self.search.clone();
        self.search_entry.connect_search_changed(clone!(
            #[weak(rename_to = w)]
            self,
            move |e| {
                w.search.settings().set_search_text(Some(e.text().as_str()).filter(|t| !t.is_empty()));
                w.find(true, false);
            }
        ));
        self.search_entry.connect_activate(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| w.find(true, true)
        ));
        self.search_entry.connect_previous_match(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| w.find(false, true)
        ));
        self.search_entry.connect_next_match(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| w.find(true, true)
        ));
        self.search_entry.connect_stop_search(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| {
                w.search_bar.set_search_mode(false);
                w.editor.view.grab_focus();
            }
        ));
        let shift_enter = gtk::EventControllerKey::new();
        shift_enter.connect_key_pressed(clone!(
            #[weak(rename_to = w)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, state| {
                if key == gdk::Key::Return && state.contains(gdk::ModifierType::SHIFT_MASK) {
                    w.find(false, true);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        ));
        self.search_entry.add_controller(shift_enter);
        prev_btn.connect_clicked(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| w.find(false, true)
        ));
        next_btn.connect_clicked(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| w.find(true, true)
        ));
        search.connect_occurrences_count_notify(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| w.update_search_count()
        ));
        replace_btn.connect_clicked(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| w.replace_one()
        ));
        replace_all_btn.connect_clicked(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| {
                let with = w.replace_entry.text();
                let _ = w.search.replace_all(with.as_str());
            }
        ));
        self.replace_entry.connect_activate(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| w.replace_one()
        ));
        self.search_bar.connect_search_mode_enabled_notify(clone!(
            #[weak(rename_to = w)]
            self,
            move |b| {
                w.search.set_highlight(b.is_search_mode());
                if !b.is_search_mode() {
                    w.replace_row.set_visible(false);
                }
            }
        ));

        // Drop files anywhere on the window: pictures go into the note, at the
        // pointer; another file opens. Captured, so the editor and the page
        // don't take the drop first.
        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        drop.set_propagation_phase(gtk::PropagationPhase::Capture);
        drop.connect_drop(clone!(
            #[weak(rename_to = w)]
            self,
            #[upgrade_or]
            false,
            move |_, value, x, y| {
                let Ok(list) = value.get::<gdk::FileList>() else { return false };
                w.dropped(list.files(), x, y)
            }
        ));
        self.win.add_controller(drop);

        self.editor.view.connect_paste_clipboard(clone!(
            #[weak(rename_to = w)]
            self,
            move |view| {
                if w.paste_image() {
                    view.stop_signal_emission_by_name("paste-clipboard");
                }
            }
        ));

        self.win.connect_close_request(clone!(
            #[weak(rename_to = w)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                if w.closing.get() || !w.editor.buffer.is_modified() {
                    w.remember_geometry();
                    return glib::Propagation::Proceed;
                }
                glib::spawn_future_local(clone!(
                    #[weak]
                    w,
                    async move {
                        if w.confirm_discard().await {
                            w.closing.set(true);
                            w.win.close();
                        }
                    }
                ));
                glib::Propagation::Stop
            }
        ));
    }

    fn add_actions(self: &Rc<Self>) {
        let add = |name: &str, f: Box<dyn Fn(&Rc<Window>)>| {
            let a = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            a.connect_activate(move |_, _| {
                if let Some(w) = weak.upgrade() {
                    f(&w);
                }
            });
            self.win.add_action(&a);
        };
        add("open", Box::new(|w| {
            let w = w.clone();
            glib::spawn_future_local(async move { w.open_dialog().await });
        }));
        add("save", Box::new(|w| {
            let w = w.clone();
            glib::spawn_future_local(async move {
                w.save().await;
            });
        }));
        add("save-as", Box::new(|w| {
            let w = w.clone();
            glib::spawn_future_local(async move {
                w.save_as().await;
            });
        }));
        add("print", Box::new(|w| {
            if !w.mode.get().shows_preview() {
                w.render_now();
            }
            w.preview.print(&w.win);
        }));
        add("close", Box::new(|w| w.win.close()));
        add("find", Box::new(|w| w.open_search(false)));
        add("replace", Box::new(|w| w.open_search(true)));
        add("toggle-sidebar", Box::new(|w| w.split.set_show_sidebar(!w.split.shows_sidebar())));
        add("bold", Box::new(|w| w.editor.wrap("**", "**")));
        add("italic", Box::new(|w| w.editor.wrap("*", "*")));
        add("code", Box::new(|w| w.editor.wrap("`", "`")));
        add("strike", Box::new(|w| w.editor.wrap("~~", "~~")));
        add("link", Box::new(|w| w.editor.insert_link()));
        for lvl in 0..=3usize {
            add(&format!("heading-{lvl}"), Box::new(move |w| w.editor.set_heading(lvl)));
        }
        add("zoom-in", Box::new(|_| zoom(1)));
        add("zoom-out", Box::new(|_| zoom(-1)));
        add("zoom-reset", Box::new(|_| zoom(0)));
        for (i, m) in [Mode::Write, Mode::Source, Mode::Split, Mode::Preview].into_iter().enumerate() {
            add(&format!("mode-{}", i + 1), Box::new(move |w| w.modes.set_active_name(Some(m.name()))));
        }

        let vim = gio::SimpleAction::new_stateful("vim", None, &settings::get().vim.to_variant());
        vim.connect_activate(|a, _| {
            let on = !a.state().and_then(|v| v.get::<bool>()).unwrap_or(false);
            settings::update(|s| s.vim = on);
        });
        self.win.add_action(&vim);
    }

    // ───────────────────────── modes & looks ─────────────────────────

    fn set_mode(self: &Rc<Self>, mode: Mode, user: bool) {
        let prev = self.mode.replace(mode);
        let shows_editor = mode != Mode::Preview;
        self.stage.set_visible(shows_editor);
        self.preview.frame.set_visible(mode.shows_preview());
        self.editor.set_mode(mode == Mode::Write, mode != Mode::Split);
        if mode == Mode::Split {
            let width = self.paned.width();
            if width > 0 {
                self.paned.set_position(width / 2);
            } else {
                let p = self.paned.clone();
                glib::idle_add_local_once(move || p.set_position(p.width() / 2));
            }
        }
        if mode.shows_preview() {
            self.render_now();
        }
        if user {
            // Carry the reading position across views.
            let line = if prev == Mode::Preview { self.preview_line.get() } else { self.editor.top_line() };
            let w = self.clone();
            glib::timeout_add_local_once(Duration::from_millis(60), move || {
                if mode.shows_preview() {
                    w.guard_preview.set(now_ms() + 300);
                    w.preview.scroll_to_line(line);
                }
                if shows_editor && prev == Mode::Preview {
                    w.guard_editor.set(now_ms() + 300);
                    w.editor.scroll_to_line(line);
                }
            });
            if shows_editor {
                self.editor.view.grab_focus();
            } else {
                self.preview.webview.grab_focus();
            }
        }
    }

    pub fn apply_settings(self: &Rc<Self>, s: &Settings) {
        self.editor.apply_settings(s);
        if let Some(a) = self.win.lookup_action("vim").and_downcast::<gio::SimpleAction>() {
            a.set_state(&s.vim.to_variant());
        }
        self.vim_pill.set_visible(s.vim);
        if !s.vim {
            self.vim_keys.set_label("");
        }
    }

    pub fn apply_theme(&self, t: &Theme) {
        let json = crate::theme::preview_json(t);
        self.renderer.set_theme(json.clone());
        self.editor.apply_theme(t);
        self.preview.set_theme(json);
    }

    fn show_vim(&self, mode: VimMode, keys: &str) {
        if mode == VimMode::Off {
            self.vim_pill.set_visible(false);
            self.vim_keys.set_label("");
            return;
        }
        self.vim_pill.set_visible(true);
        self.vim_pill.set_label(mode.label());
        for c in ["normal", "insert", "visual", "replace", "command"] {
            self.vim_pill.remove_css_class(c);
        }
        self.vim_pill.add_css_class(mode.css());
        self.vim_keys.set_label(keys);
    }

    fn analyzed(self: &Rc<Self>, doc: Rc<Doc>) {
        self.words_label.set_label(&match doc.words {
            1 => "1 word".to_string(),
            n => format!("{} words", thousands(n)),
        });
        // Rows only change with a heading's level or text; lines just move.
        let same_rows = {
            let old = self.headings.borrow();
            old.len() == doc.headings.len()
                && old.iter().zip(&doc.headings).all(|(a, b)| a.level == b.level && a.text == b.text)
        };
        *self.headings.borrow_mut() = doc.headings.clone();
        if !same_rows {
            self.rebuild_outline();
        }
        if self.mode.get().shows_preview() {
            self.schedule_render();
        }
    }

    fn schedule_render(self: &Rc<Self>) {
        if let Some(id) = self.render_timer.borrow_mut().take() {
            id.remove();
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(Duration::from_millis(90), move || {
            if let Some(w) = weak.upgrade() {
                w.render_timer.borrow_mut().take();
                w.render_now();
            }
        });
        *self.render_timer.borrow_mut() = Some(id);
    }

    fn render_now(&self) {
        let html = markdown::to_html(&self.editor.text());
        self.preview.set_html(html);
    }

    // ───────────────────────── sidebar ─────────────────────────

    fn rebuild_outline(&self) {
        while let Some(row) = self.outline.first_child() {
            self.outline.remove(&row);
        }
        let headings = self.headings.borrow();
        let min = headings.iter().map(|h| h.level).min().unwrap_or(1);
        for h in headings.iter() {
            let label = gtk::Label::builder()
                .label(if h.text.is_empty() { "Untitled section" } else { h.text.as_str() })
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .margin_start(((h.level - min) as i32) * 14)
                .build();
            let row = gtk::ListBoxRow::new();
            row.set_child(Some(&label));
            row.add_css_class("outline-row");
            row.add_css_class(&format!("level-{}", h.level - min + 1));
            row.set_tooltip_text(Some(&h.text));
            self.outline.append(&row);
        }
        self.outline_stack.set_visible_child_name(if headings.is_empty() { "empty" } else { "list" });
    }

    fn highlight_outline(&self, line: usize) {
        let headings = self.headings.borrow();
        let idx = headings.iter().rposition(|h| h.line <= line);
        match idx.and_then(|i| self.outline.row_at_index(i as i32)) {
            Some(row) => self.outline.select_row(Some(&row)),
            None => self.outline.unselect_all(),
        }
    }

    fn rebuild_files(&self) {
        while let Some(row) = self.files.first_child() {
            self.files.remove(&row);
        }
        let Some(dir) = self.base_dir() else {
            self.files_stack.set_visible_child_name("empty");
            return;
        };
        let current = self.file.borrow().as_ref().and_then(|f| f.path());
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && is_markdown(p)).collect())
            .unwrap_or_default();
        entries.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        for p in &entries {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            b.append(&gtk::Image::from_icon_name("text-x-generic-symbolic"));
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            b.append(&gtk::Label::builder().label(&name).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).build());
            let row = gtk::ListBoxRow::new();
            row.set_child(Some(&b));
            row.add_css_class("file-row");
            row.set_widget_name(&p.to_string_lossy());
            self.files.append(&row);
            if current.as_deref() == Some(p.as_path()) {
                self.files.select_row(Some(&row));
            }
        }
        self.files_stack.set_visible_child_name(if entries.is_empty() { "empty" } else { "list" });
    }

    // ───────────────────────── search ─────────────────────────

    fn open_search(&self, replace: bool) {
        let buf = &self.editor.buffer;
        if let Some((s, e)) = buf.selection_bounds() {
            if s.line() == e.line() {
                self.search_entry.set_text(&buf.text(&s, &e, true));
            }
        }
        self.search_bar.set_search_mode(true);
        self.replace_row.set_visible(replace);
        if replace && !self.search_entry.text().is_empty() {
            self.replace_entry.grab_focus();
        } else {
            self.search_entry.grab_focus();
        }
        self.search_entry.select_region(0, -1);
    }

    fn find(&self, forward: bool, step: bool) {
        let buf = &self.editor.buffer;
        let (mut from, sel_end) = buf.selection_bounds().unwrap_or_else(|| {
            let i = buf.iter_at_mark(&buf.get_insert());
            (i, i)
        });
        if forward && step {
            from = sel_end;
        }
        let found = if forward { self.search.forward(&from) } else { self.search.backward(&from) };
        if let Some((s, e, _)) = found {
            buf.select_range(&s, &e);
            self.editor.view.scroll_to_mark(&buf.get_insert(), 0.15, false, 0.0, 0.5);
        }
        self.update_search_count();
    }

    fn update_search_count(&self) {
        let total = self.search.occurrences_count();
        let text = self.search_entry.text();
        if text.is_empty() {
            self.search_count.set_label("");
            return;
        }
        if total <= 0 {
            self.search_count.set_label(if total == 0 { "No matches" } else { "" });
            return;
        }
        let buf = &self.editor.buffer;
        let pos = buf
            .selection_bounds()
            .map(|(s, e)| self.search.occurrence_position(&s, &e))
            .unwrap_or(0);
        if pos > 0 {
            self.search_count.set_label(&format!("{pos} of {total}"));
        } else {
            self.search_count.set_label(&format!("{total} matches"));
        }
    }

    fn replace_one(&self) {
        let buf = &self.editor.buffer;
        let with = self.replace_entry.text();
        if let Some((mut s, mut e)) = buf.selection_bounds() {
            if self.search.occurrence_position(&s, &e) > 0 {
                let _ = self.search.replace(&mut s, &mut e, with.as_str());
            }
        }
        self.find(true, true);
    }

    // ───────────────────────── files ─────────────────────────

    pub fn base_dir(&self) -> Option<PathBuf> {
        self.file.borrow().as_ref().and_then(|f| f.path()).and_then(|p| p.parent().map(Path::to_path_buf))
    }

    pub fn is_pristine(&self) -> bool {
        self.file.borrow().is_none() && !self.editor.buffer.is_modified() && self.editor.text().is_empty()
    }

    fn update_title(&self) {
        let modified = self.editor.buffer.is_modified();
        let (name, sub) = match self.file.borrow().as_ref() {
            Some(f) => (
                f.basename().map(|b| b.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled".into()),
                f.path().and_then(|p| p.parent().map(tilde)).unwrap_or_default(),
            ),
            None if self.welcome.get() => ("Welcome".into(), "Not saved".to_string()),
            None => ("Untitled".into(), String::new()),
        };
        self.title.set_title(&if modified { format!("• {name}") } else { name.clone() });
        self.title.set_subtitle(&sub);
        self.win.set_title(Some(&format!("{name} — Lucent")));
    }

    pub fn show_welcome(&self) {
        self.welcome.set(true);
        self.editor.load_text(WELCOME);
        self.update_title();
    }

    fn toast(&self, msg: &str) {
        let t = adw::Toast::new(msg);
        t.set_timeout(4);
        self.toasts.add_toast(t);
    }

    pub async fn open_file(self: &Rc<Self>, file: gio::File) {
        if self.editor.buffer.is_modified() && !self.confirm_discard().await {
            return;
        }
        self.load(file, false).await;
    }

    async fn load(self: &Rc<Self>, file: gio::File, keep_cursor: bool) {
        match file.load_contents_future().await {
            Ok((bytes, _)) => {
                // Saving would destroy a picture or any other file that isn't text.
                let text = match std::str::from_utf8(&bytes) {
                    Ok(t) if !t.contains('\0') => t.replace("\r\n", "\n"),
                    _ => {
                        let name = file.basename().map(|b| b.to_string_lossy().to_string()).unwrap_or_default();
                        self.toast(&format!("{name} isn't a UTF-8 text file"));
                        return;
                    }
                };
                let cursor = self.editor.buffer.cursor_position();
                let scroll = self.editor.scroller.vadjustment().value();
                let path = file.path();
                *self.file.borrow_mut() = Some(file.clone());
                self.welcome.set(false);
                let dir = path.as_ref().and_then(|p| p.parent().map(Path::to_path_buf));
                self.editor.set_base_dir(dir.clone());
                self.preview.set_base_dir(dir.as_deref());
                self.editor.load_text(&text);
                if keep_cursor {
                    let it = self.editor.buffer.iter_at_offset(cursor);
                    self.editor.buffer.place_cursor(&it);
                    let adj = self.editor.scroller.vadjustment();
                    glib::idle_add_local_once(move || adj.set_value(scroll));
                }
                self.update_title();
                self.rebuild_files();
                self.watch(&file);
                self.banner.set_revealed(false);
                if let Some(p) = &path {
                    settings::update_quiet(|s| s.last_file = Some(p.to_string_lossy().to_string()));
                }
                gtk::RecentManager::default().add_item(&file.uri());
                if self.mode.get().shows_preview() {
                    self.render_now();
                }
            }
            Err(e) => {
                let name = file.basename().map(|b| b.to_string_lossy().to_string()).unwrap_or_default();
                self.toast(&format!("Couldn't open {name}: {}", e.message()));
            }
        }
    }

    async fn open_dialog(self: &Rc<Self>) {
        let dialog = gtk::FileDialog::builder().title("Open").modal(true).build();
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        let md = gtk::FileFilter::new();
        md.set_name(Some("Markdown"));
        md.add_mime_type("text/markdown");
        for ext in ["md", "markdown", "mdown", "mkd", "mdx"] {
            md.add_suffix(ext);
        }
        let txt = gtk::FileFilter::new();
        txt.set_name(Some("All text files"));
        txt.add_mime_type("text/*");
        filters.append(&md);
        filters.append(&txt);
        dialog.set_filters(Some(&filters));
        dialog.set_default_filter(Some(&md));
        if let Some(dir) = self.base_dir() {
            dialog.set_initial_folder(Some(&gio::File::for_path(dir)));
        }
        if let Ok(file) = dialog.open_future(Some(&self.win)).await {
            if self.is_pristine() || self.file.borrow().as_ref().map(|f| f.equal(&file)).unwrap_or(false) {
                self.load(file, false).await;
            } else {
                // Keep this document; open the other one beside it.
                let app = self.win.application().and_downcast::<adw::Application>();
                if let Some(app) = app {
                    let w = Window::new(&app);
                    w.win.present();
                    w.load(file, false).await;
                }
            }
        }
    }

    fn suggested_name(&self) -> String {
        let doc = self.editor.doc();
        let base = doc
            .headings
            .first()
            .map(|h| h.text.clone())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| "Untitled".into());
        let clean: String = base
            .chars()
            .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { ' ' })
            .collect();
        let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        format!("{}.md", if clean.is_empty() { "Untitled".into() } else { clean })
    }

    pub async fn save(self: &Rc<Self>) -> bool {
        let file = self.file.borrow().clone();
        match file {
            Some(f) => self.write_to(&f).await,
            None => self.save_as().await,
        }
    }

    async fn save_as(self: &Rc<Self>) -> bool {
        let dialog = gtk::FileDialog::builder()
            .title("Save As")
            .modal(true)
            .initial_name(self.suggested_name())
            .build();
        let folder = self.base_dir().or_else(|| glib::user_special_dir(glib::UserDirectory::Documents));
        if let Some(dir) = folder {
            dialog.set_initial_folder(Some(&gio::File::for_path(dir)));
        }
        let Ok(file) = dialog.save_future(Some(&self.win)).await else { return false };
        if self.write_to(&file).await {
            *self.file.borrow_mut() = Some(file.clone());
            self.welcome.set(false);
            let dir = file.path().and_then(|p| p.parent().map(Path::to_path_buf));
            self.editor.set_base_dir(dir.clone());
            self.preview.set_base_dir(dir.as_deref());
            self.update_title();
            self.rebuild_files();
            self.watch(&file);
            if let Some(p) = file.path() {
                settings::update_quiet(|s| s.last_file = Some(p.to_string_lossy().to_string()));
            }
            gtk::RecentManager::default().add_item(&file.uri());
            true
        } else {
            false
        }
    }

    async fn write_to(self: &Rc<Self>, file: &gio::File) -> bool {
        let text = self.editor.text();
        self.ignore_disk_until.set(now_ms() + 1500);
        let res = file
            .replace_contents_future(text.into_bytes(), None, false, gio::FileCreateFlags::NONE)
            .await;
        self.ignore_disk_until.set(now_ms() + 800);
        match res {
            Ok(_) => {
                self.editor.buffer.set_modified(false);
                self.banner.set_revealed(false);
                true
            }
            Err((_, e)) => {
                self.toast(&format!("Couldn't save: {}", e.message()));
                false
            }
        }
    }

    fn schedule_autosave(self: &Rc<Self>) {
        if !settings::get().autosave || self.file.borrow().is_none() {
            return;
        }
        if let Some(id) = self.autosave_timer.borrow_mut().take() {
            id.remove();
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            if let Some(w) = weak.upgrade() {
                w.autosave_timer.borrow_mut().take();
                if w.editor.buffer.is_modified() {
                    glib::spawn_future_local(async move {
                        w.save().await;
                    });
                }
            }
        });
        *self.autosave_timer.borrow_mut() = Some(id);
    }

    fn watch(self: &Rc<Self>, file: &gio::File) {
        *self.monitor.borrow_mut() = None;
        let Ok(mon) = file.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, None::<&gio::Cancellable>) else { return };
        mon.connect_changed(clone!(
            #[weak(rename_to = w)]
            self,
            move |_, _, _, event| {
                if !matches!(event, gio::FileMonitorEvent::ChangesDoneHint | gio::FileMonitorEvent::Created) {
                    return;
                }
                if now_ms() < w.ignore_disk_until.get() {
                    return;
                }
                let Some(f) = w.file.borrow().clone() else { return };
                if w.editor.buffer.is_modified() {
                    w.banner.set_revealed(true);
                } else {
                    let w2 = w.clone();
                    glib::spawn_future_local(async move {
                        w2.load(f, true).await;
                    });
                }
            }
        ));
        *self.monitor.borrow_mut() = Some(mon);
    }

    /// Ask what to do with unsaved changes. `true` means go ahead.
    async fn confirm_discard(self: &Rc<Self>) -> bool {
        let name = self
            .file
            .borrow()
            .as_ref()
            .and_then(|f| f.basename())
            .map(|b| b.to_string_lossy().to_string())
            .unwrap_or_else(|| if self.welcome.get() { "Welcome".into() } else { "Untitled".into() });
        let dialog = adw::AlertDialog::new(
            Some("Save changes?"),
            Some(&format!("“{name}” has changes you haven't saved. If you close it now, they're lost.")),
        );
        dialog.add_responses(&[("cancel", "Cancel"), ("discard", "Discard"), ("save", "Save")]);
        dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        let response = dialog.choose_future(Some(&self.win)).await;
        match response.as_str() {
            "save" => self.save().await,
            "discard" => {
                self.editor.buffer.set_modified(false);
                true
            }
            _ => false,
        }
    }

    // ───────────── pictures ─────────────

    /// Files dropped at `x`, `y` of the window.
    fn dropped(self: &Rc<Self>, files: Vec<gio::File>, x: f64, y: f64) -> bool {
        let pictures: Vec<PathBuf> = files.iter().filter_map(|f| f.path()).filter(|p| images::is_image(p)).collect();
        let view = &self.editor.view;
        let at = self
            .win
            .compute_point(view, &gtk::graphene::Point::new(x as f32, y as f32))
            .filter(|p| view.is_mapped() && view.contains(p.x() as f64, p.y() as f64))
            .map(|p| {
                let (bx, by) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, p.x() as i32, p.y() as i32);
                view.iter_at_location(bx, by).unwrap_or_else(|| {
                    // Beside the text: the start or the end of that line.
                    let (mut it, _) = view.line_at_y(by);
                    if bx > view.left_margin() && !it.ends_line() {
                        it.forward_to_line_end();
                    }
                    it
                })
            });
        if !pictures.is_empty() {
            self.add_images(at, move |dir| {
                let links: std::io::Result<Vec<String>> = pictures.iter().map(|p| images::add_file(dir, p)).collect();
                links.map(|l| l.join("\n"))
            });
            return true;
        }
        let Some(file) = files.into_iter().next() else { return false };
        if file.path().is_none() {
            // A link dragged from a browser: its address, as text.
            let mark = self.mark(at);
            self.editor.insert_at_mark(&mark, &file.uri());
            self.editor.buffer.delete_mark(&mark);
            return true;
        }
        let w = self.clone();
        glib::spawn_future_local(async move { w.open_file(file).await });
        true
    }

    /// Pastes the clipboard if it holds pictures. `false`: it is for GTK to
    /// paste as text.
    fn paste_image(self: &Rc<Self>) -> bool {
        let clipboard = self.win.clipboard();
        let formats = clipboard.formats().union_deserialize_types();
        if formats.contains_type(gdk::FileList::static_type()) {
            // Files copied in a file manager. What they are is known only once
            // read, so text has to be pasted from here too.
            let w = self.clone();
            glib::spawn_future_local(async move {
                let read = clipboard.read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT).await;
                let files = read.ok().and_then(|v| v.get::<gdk::FileList>().ok()).map(|l| l.files()).unwrap_or_default();
                let paths: Vec<PathBuf> = files.iter().filter_map(|f| f.path()).collect();
                if !paths.is_empty() && paths.len() == files.len() && paths.iter().all(|p| images::is_image(p)) {
                    w.add_images(None, move |dir| {
                        let links: std::io::Result<Vec<String>> = paths.iter().map(|p| images::add_file(dir, p)).collect();
                        links.map(|l| l.join("\n"))
                    });
                } else {
                    w.editor.buffer.paste_clipboard(&clipboard, None, true);
                }
            });
            return true;
        }
        // Office programs offer a picture of copied text: the text wins.
        if formats.contains_type(String::static_type()) || !formats.contains_type(gdk::Texture::static_type()) {
            return false;
        }
        let w = self.clone();
        glib::spawn_future_local(async move {
            match clipboard.read_texture_future().await {
                Ok(Some(texture)) => {
                    let name = glib::DateTime::now_local()
                        .and_then(|t| t.format("%Y-%m-%d-%H%M%S"))
                        .map(|t| format!("{t}.png"))
                        .unwrap_or_else(|_| "image.png".into());
                    w.add_images(None, move |dir| images::add_bytes(dir, &name, &texture.save_to_png_bytes()));
                }
                Ok(None) => {}
                Err(e) => w.toast(&format!("Couldn't paste the image: {}", e.message())),
            }
        });
        true
    }

    /// A mark at `at`, or at the cursor.
    fn mark(&self, at: Option<gtk::TextIter>) -> gtk::TextMark {
        let buf = &self.editor.buffer;
        let at = at.unwrap_or_else(|| buf.iter_at_mark(&buf.get_insert()));
        buf.create_mark(None, &at, false)
    }

    /// Runs `store` with the note's folder, off the main thread, and puts the
    /// Markdown it returns at `at` (if `None`, over the selection or at the
    /// cursor). A note without a folder is saved first.
    fn add_images(
        self: &Rc<Self>,
        at: Option<gtk::TextIter>,
        store: impl FnOnce(&Path) -> std::io::Result<String> + Send + 'static,
    ) {
        let replace = at.is_none();
        let mark = self.mark(at);
        let w = self.clone();
        glib::spawn_future_local(async move {
            if w.base_dir().is_some() || w.save_for_images().await {
                if let Some(dir) = w.base_dir() {
                    match gio::spawn_blocking(move || store(&dir)).await {
                        Ok(Ok(text)) => {
                            let buf = &w.editor.buffer;
                            buf.begin_user_action();
                            if replace {
                                buf.delete_selection(true, true);
                            }
                            w.editor.insert_at_mark(&mark, &text);
                            buf.end_user_action();
                        }
                        Ok(Err(e)) => w.toast(&format!("Couldn't add the image: {e}")),
                        Err(_) => w.toast("Couldn't add the image"),
                    }
                }
            }
            w.editor.buffer.delete_mark(&mark);
        });
    }

    async fn save_for_images(self: &Rc<Self>) -> bool {
        let dialog = adw::AlertDialog::new(
            Some("Save the note first?"),
            Some("Lucent keeps images in an “assets” folder next to the note, so the note needs a place."),
        );
        dialog.add_responses(&[("cancel", "Cancel"), ("save", "Save…")]);
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        dialog.choose_future(Some(&self.win)).await == "save" && self.save_as().await
    }

    fn open_link(self: &Rc<Self>, url: &str) {
        let target = if url.starts_with('#') {
            if self.mode.get().shows_preview() {
                let slug = url.trim_start_matches('#');
                let doc = self.editor.doc();
                if let Some(h) = doc.headings.iter().find(|h| slugify(&h.text) == slug) {
                    self.preview.scroll_to_line(h.line as f64);
                    self.editor.goto_line(h.line);
                }
            }
            return;
        } else if url.contains("://") || url.starts_with("mailto:") {
            url.to_string()
        } else {
            let base = self.base_dir().unwrap_or_else(glib::home_dir);
            let p = base.join(url.split('#').next().unwrap_or(url));
            gio::File::for_path(p).uri().to_string()
        };
        let file = gio::File::for_uri(&target);
        if file.uri_scheme().as_deref() == Some("file") {
            if let Some(p) = file.path().filter(|p| is_markdown(p) && p.is_file()) {
                let f = gio::File::for_path(p);
                let w = self.clone();
                glib::spawn_future_local(async move {
                    w.open_file(f).await;
                });
                return;
            }
        }
        gtk::UriLauncher::new(&target).launch(Some(&self.win), None::<&gio::Cancellable>, |_| {});
    }

    fn remember_geometry(&self) {
        let (w, h) = (self.win.default_width(), self.win.default_height());
        let max = self.win.is_maximized();
        let sidebar = self.split.shows_sidebar();
        settings::update_quiet(|s| {
            if !max {
                s.width = w;
                s.height = h;
            }
            s.maximized = max;
            s.sidebar = sidebar;
        });
    }
}

fn slugify(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter_map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                Some(c)
            } else if c == ' ' {
                Some('-')
            } else {
                None
            }
        })
        .collect()
}

fn zoom(step: i32) {
    use gtk::pango::FontDescription;
    settings::update(|s| {
        let bump = |desc: &str, default: f64| {
            let mut d = FontDescription::from_string(desc);
            let size = if d.size() > 0 { d.size() as f64 / gtk::pango::SCALE as f64 } else { default };
            let new = if step == 0 { default } else { (size + step as f64).clamp(7.0, 40.0) };
            d.set_size((new * gtk::pango::SCALE as f64) as i32);
            d.to_string()
        };
        s.writing_font = bump(&s.writing_font, 12.0);
        s.code_font = bump(&s.code_font, 11.0);
    });
}
