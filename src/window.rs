//! A window and the tabs in it. Each tab is a document; the preview, the
//! sidebar and the search bar show the selected one.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::{gdk, gio};
use webkit::prelude::WebViewExt;

use crate::disk;
use crate::editor::{Editor, VimAsk, VimMode};
use crate::images;
use crate::markdown::{self, Doc, Heading};
use crate::preview::Preview;
use crate::render::Renderer;
use crate::search;
use crate::settings::{self, Settings};
use crate::tab::Tab;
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
    // The registry owns the windows; a window leaves it when it closes. GTK
    // only destroys a window once nothing holds it, so that would be too late.
    static WINDOWS: RefCell<Vec<Rc<Window>>> = const { RefCell::new(Vec::new()) };
    // Tabs between two windows: GTK takes one out before it puts it in.
    static MOVING: RefCell<Vec<Rc<Tab>>> = const { RefCell::new(Vec::new()) };
}

/// The window that holds `tab`, which changes when it is dragged to another.
fn window_of(tab: &Rc<Tab>) -> Option<Rc<Window>> {
    all().into_iter().find(|w| w.tabs.borrow().iter().any(|t| Rc::ptr_eq(t, tab)))
}

/// After tabs left their windows. A dragged tab is in no window until it is
/// dropped, with its text only here: nothing may be let go before that.
fn settle() {
    let windows = all();
    if windows.iter().any(|w| w.tab_view.is_transferring_page()) {
        return;
    }
    // Nobody took these in: they were closed.
    for tab in MOVING.with(|m| m.take()) {
        // While its text still exists: vim keeps marks in it.
        tab.editor.set_vim(false);
    }
    for w in windows {
        if w.tab_view.n_pages() == 0 {
            w.closing.set(true);
            w.win.close();
        } else if w.win.is_active() {
            w.remember_session();
        }
    }
}

/// The window to open something in: the one in front.
pub fn active(app: &adw::Application) -> Option<Rc<Window>> {
    let front = app.active_window();
    let all = all();
    all.iter().find(|w| front.as_ref().is_some_and(|f| f == w.win.upcast_ref::<gtk::Window>())).or(all.first()).cloned()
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
    tab_view: adw::TabView,
    tabs: RefCell<Vec<Rc<Tab>>>,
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
    mode: Cell<Mode>,
    render_timer: RefCell<Option<glib::SourceId>>,
    guard_editor: Cell<i64>,
    guard_preview: Cell<i64>,
    headings: RefCell<Vec<Heading>>,
    closing: Cell<bool>,
    /// Asking about unsaved changes before closing.
    asking: Cell<bool>,
    /// Reopening the last session, which must not overwrite it halfway.
    restoring: Cell<bool>,
    header: adw::HeaderBar,
    tab_bar: adw::TabBar,
    chip: gtk::Box,
    /// Zen mode: full screen with nothing but the text.
    zen: Cell<bool>,
    /// What zen mode hid, put back on the way out.
    before_zen: Cell<BeforeZen>,
    zen_toast: RefCell<Option<adw::Toast>>,
}

#[derive(Clone, Copy)]
struct BeforeZen {
    sidebar: bool,
    mode: Mode,
    fullscreen: bool,
    /// Where the split divider was, as a share of the width.
    split_at: f64,
}

impl Window {
    /// A window with an empty document.
    pub fn new(app: &adw::Application) -> Rc<Window> {
        let w = Window::without_tabs(app);
        w.new_tab();
        w
    }

    /// A window for a tab on its way from another.
    fn without_tabs(app: &adw::Application) -> Rc<Window> {
        let s = settings::get();
        let preview = Preview::new();

        // ── editor stage with the floating status chip ──
        let tab_view = adw::TabView::new();
        // Ctrl+Home and Ctrl+End belong to the text.
        tab_view.remove_shortcuts(
            adw::TabViewShortcuts::CONTROL_HOME
                | adw::TabViewShortcuts::CONTROL_END
                | adw::TabViewShortcuts::CONTROL_SHIFT_HOME
                | adw::TabViewShortcuts::CONTROL_SHIFT_END,
        );
        let stage = gtk::Overlay::new();
        stage.add_css_class("crowmd-stage");
        stage.set_child(Some(&tab_view));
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

        let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
        paned.add_css_class("crowmd-paned");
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
        s1.append(Some("New Tab"), Some("win.new-tab"));
        s1.append(Some("New Window"), Some("app.new-window"));
        s1.append(Some("Open…"), Some("win.open"));
        s1.append(Some("Save As…"), Some("win.save-as"));
        s1.append(Some("Print…"), Some("win.print"));
        menu.append_section(None, &s1);
        let s2 = gio::Menu::new();
        s2.append(Some("Find and Replace"), Some("win.find"));
        s2.append(Some("Vim Motions"), Some("win.vim"));
        s2.append(Some("Zen Mode"), Some("win.zen"));
        menu.append_section(None, &s2);
        let s3 = gio::Menu::new();
        s3.append(Some("Preferences"), Some("app.preferences"));
        s3.append(Some("Keyboard Shortcuts"), Some("app.shortcuts"));
        s3.append(Some("Welcome Guide"), Some("app.welcome"));
        s3.append(Some("About CrowMD"), Some("app.about"));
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
            ("write", "crowmd-write-symbolic", "Write (Ctrl+1)"),
            ("source", "crowmd-source-symbolic", "Source (Ctrl+2)"),
            ("split", "crowmd-split-symbolic", "Split (Ctrl+3)"),
            ("preview", "crowmd-preview-symbolic", "Preview (Ctrl+4)"),
        ] {
            let t = adw::Toggle::builder().name(name).icon_name(icon).tooltip(tip).build();
            modes.add(t);
        }
        header.pack_end(&modes);

        let banner = adw::Banner::new("Another program changed the lines you are editing");
        banner.set_button_label(Some("Resolve…"));

        // Hidden while there is a single document.
        let tab_bar = adw::TabBar::new();
        tab_bar.set_view(Some(&tab_view));
        let tab_btn = gtk::Button::from_icon_name("tab-new-symbolic");
        tab_btn.set_tooltip_text(Some("New tab (Ctrl+T)"));
        tab_btn.set_action_name(Some("win.new-tab"));
        tab_btn.add_css_class("flat");
        tab_bar.set_end_action_widget(Some(&tab_btn));

        let content = adw::ToolbarView::new();
        content.set_top_bar_style(adw::ToolbarStyle::Flat);
        content.add_top_bar(&header);
        content.add_top_bar(&tab_bar);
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
        side.add_css_class("crowmd-sidebar");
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
            .title("CrowMD")
            .build();
        win.add_css_class("crowmd");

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
            tab_view,
            tabs: RefCell::new(Vec::new()),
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
            // A new window starts somewhere you can type, never in Preview.
            mode: Cell::new(match Mode::from_name(&s.mode) {
                Mode::Preview => Mode::Write,
                m => m,
            }),
            render_timer: RefCell::new(None),
            guard_editor: Cell::new(0),
            guard_preview: Cell::new(0),
            headings: RefCell::new(Vec::new()),
            closing: Cell::new(false),
            asking: Cell::new(false),
            restoring: Cell::new(false),
            header,
            tab_bar,
            chip,
            zen: Cell::new(false),
            before_zen: Cell::new(BeforeZen { sidebar: false, mode: Mode::Write, fullscreen: false, split_at: 0.5 }),
            zen_toast: RefCell::new(None),
        });
        WINDOWS.with(|ws| ws.borrow_mut().push(w.clone()));

        w.wire(&prev_btn, &next_btn, &replace_btn, &replace_all_btn);
        w.add_actions();
        w.apply_settings(&s);
        w.apply_theme(&Theme::current());
        w.set_mode(w.mode.get(), false);
        w.modes.set_active_name(Some(w.mode.get().name()));
        w
    }

    // ───────────────────────── tabs ─────────────────────────

    /// The document on show. `None` only while a window opens or closes.
    pub fn tab(&self) -> Option<Rc<Tab>> {
        let page = self.tab_view.selected_page()?;
        self.tab_of(&page)
    }

    fn tab_of(&self, page: &adw::TabPage) -> Option<Rc<Tab>> {
        let child = page.child();
        self.tabs.borrow().iter().find(|t| t.editor.scroller.upcast_ref::<gtk::Widget>() == &child).cloned()
    }

    fn is_current(&self, tab: &Rc<Tab>) -> bool {
        self.tab().is_some_and(|t| Rc::ptr_eq(&t, tab))
    }

    /// The open documents, in the order of the tab bar.
    pub fn all_tabs(&self) -> Vec<Rc<Tab>> {
        (0..self.tab_view.n_pages()).filter_map(|i| self.tab_of(&self.tab_view.nth_page(i))).collect()
    }

    /// An empty document beside the current one, selected.
    pub fn new_tab(self: &Rc<Self>) -> Rc<Tab> {
        let tab = Tab::new();
        wire_tab(&tab);
        tab.editor.apply_settings(&settings::get());
        tab.editor.apply_theme(&Theme::current());
        let before = self.tab_view.selected_page();
        self.tabs.borrow_mut().push(tab.clone());
        let page = self.tab_view.add_page(&tab.editor.scroller, before.as_ref());
        self.tab_view.set_selected_page(&page);
        tab
    }

    pub fn select(&self, tab: &Tab) {
        if let Some(page) = tab.page.borrow().as_ref() {
            self.tab_view.set_selected_page(page);
        }
    }

    /// A tab arrived: a new one, or one dragged from another window.
    fn attached(self: &Rc<Self>, page: &adw::TabPage) {
        let child = page.child();
        let moved = MOVING.with(|m| {
            let mut m = m.borrow_mut();
            let i = m.iter().position(|t| t.editor.scroller.upcast_ref::<gtk::Widget>() == &child)?;
            Some(m.remove(i))
        });
        if let Some(tab) = moved {
            self.tabs.borrow_mut().push(tab.clone());
            // Its turn may have come while it was in no window.
            if tab.is_modified() {
                schedule_autosave(&tab);
            }
            let w = self.clone();
            glib::idle_add_local_once(move || w.switched());
        }
        let Some(tab) = self.tab_of(page) else { return };
        *tab.page.borrow_mut() = Some(page.clone());
        tab.editor.set_renderer(self.renderer.clone());
        self.update_title(&tab);
    }

    /// A tab left: closed, or on its way to another window.
    fn detached(self: &Rc<Self>, page: &adw::TabPage) {
        if let Some(tab) = self.tab_of(page) {
            self.tabs.borrow_mut().retain(|t| !Rc::ptr_eq(t, &tab));
            MOVING.with(|m| m.borrow_mut().push(tab));
        }
        glib::idle_add_local_once(settle);
    }

    /// What dragging the current tab out of the bar does.
    #[cfg(debug_assertions)]
    pub fn detach(self: &Rc<Self>) {
        let (Some(app), Some(page)) = (self.win.application().and_downcast(), self.tab_view.selected_page()) else { return };
        let new = Window::without_tabs(&app);
        new.win.present();
        self.tab_view.transfer_page(&page, &new.tab_view, 0);
    }

    /// Puts the current tab of the other window at the end of this one.
    #[cfg(debug_assertions)]
    pub fn attach_from(self: &Rc<Self>, other: &Rc<Window>) {
        if let Some(page) = other.tab_view.selected_page() {
            other.tab_view.transfer_page(&page, &self.tab_view, self.tab_view.n_pages());
        }
    }

    /// Another tab is on show: bring the shared parts of the window to it.
    fn switched(self: &Rc<Self>) {
        let Some(tab) = self.tab() else { return };
        // The page still shows the other document; what it reports is not ours.
        let until = now_ms() + 400;
        self.guard_preview.set(until);
        self.guard_editor.set(until);
        let mode = self.mode.get();
        let line = if mode == Mode::Preview { tab.preview_line.get() } else { tab.editor.top_line() };

        tab.editor.set_mode(mode == Mode::Write, mode != Mode::Split);
        self.preview.set_base_dir(tab.base_dir().as_deref());
        if mode.shows_preview() {
            self.render_now();
            let w = self.clone();
            let tab = tab.clone();
            glib::timeout_add_local_once(Duration::from_millis(60), move || {
                if w.is_current(&tab) {
                    w.guard_preview.set(now_ms() + 300);
                    w.preview.scroll_to_line(line);
                }
            });
        }
        *self.headings.borrow_mut() = tab.editor.doc().headings.clone();
        self.rebuild_outline();
        self.rebuild_files();
        self.show_words(tab.editor.doc().words);
        self.show_position(tab.pos.get());
        let (vim, keys) = tab.vim.borrow().clone();
        self.show_vim(vim, &keys);
        self.banner.set_revealed(tab.conflict.get());
        self.search_here();
        self.update_search_count();
        self.update_title(&tab);
        self.remember_session();

        if !self.search_bar.is_search_mode() {
            // Once GTK is done moving the focus itself.
            let w = self.clone();
            glib::idle_add_local_once(move || w.focus_document());
        }
    }

    /// Lets go of the window as it closes.
    fn closed(self: &Rc<Self>) {
        self.closing.set(true);
        for tab in self.all_tabs() {
            tab.editor.set_vim(false);
        }
        WINDOWS.with(|ws| ws.borrow_mut().retain(|x| !Rc::ptr_eq(x, self)));
    }

    fn focus_document(&self) {
        if self.mode.get() == Mode::Preview {
            self.preview.webview.grab_focus();
        } else if let Some(tab) = self.tab() {
            tab.editor.view.grab_focus();
        }
    }

    /// Remembers which files are open, to bring them back next time.
    fn remember_session(&self) {
        if self.restoring.get() || self.closing.get() {
            return;
        }
        let name = |t: &Rc<Tab>| t.path().map(|p| p.to_string_lossy().to_string());
        let open: Vec<String> = self.all_tabs().iter().filter_map(name).collect();
        if open.is_empty() {
            return;
        }
        let s = settings::get();
        let last = self.tab().as_ref().and_then(name).or(s.last_file.clone());
        if open != s.open_files || last != s.last_file {
            settings::update_quiet(|s| {
                s.open_files = open;
                s.last_file = last;
            });
        }
    }

    /// Opens the files of the last session, with the same one on show.
    pub async fn restore_session(self: &Rc<Self>, files: Vec<String>, last: Option<String>) {
        self.restoring.set(true);
        let exists = |p: &String| Path::new(p).is_file();
        for f in files.iter().filter(|p| exists(p)) {
            self.open_file(gio::File::for_path(f)).await;
        }
        if let Some(f) = last.filter(exists) {
            self.open_file(gio::File::for_path(f)).await;
        }
        self.restoring.set(false);
        self.remember_session();
    }

    /// Closes a tab, asking about unsaved changes. The last one takes the
    /// window with it.
    fn close_tab(self: &Rc<Self>) {
        if self.tab_view.n_pages() <= 1 {
            self.win.close();
        } else if let Some(page) = self.tab_view.selected_page() {
            self.tab_view.close_page(&page);
        }
    }

    fn vim_ask(self: &Rc<Self>, tab: &Rc<Tab>, ask: VimAsk) {
        match ask {
            VimAsk::Write(path) => {
                let (w, tab) = (self.clone(), tab.clone());
                glib::spawn_future_local(async move { w.save_named(&tab, path).await });
            }
            VimAsk::Close { save, force } => {
                let (w, tab) = (self.clone(), tab.clone());
                glib::spawn_future_local(async move {
                    if save && !w.save(&tab).await {
                        return;
                    }
                    if force {
                        tab.editor.buffer.set_modified(false);
                    }
                    w.select(&tab);
                    w.close_tab();
                });
            }
            VimAsk::CloseAll { force } => {
                // Closing takes vim down, so not while it runs this command.
                let w = self.clone();
                glib::idle_add_local_once(move || {
                    if force {
                        w.closing.set(true);
                    }
                    w.win.close();
                });
            }
            VimAsk::Open(None) => {
                self.new_tab();
            }
            VimAsk::Open(Some(name)) => {
                let file = gio::File::for_path(self.base_dir().unwrap_or_else(glib::home_dir).join(name));
                let w = self.clone();
                glib::spawn_future_local(async move { w.open_file(file).await });
            }
            VimAsk::Turn(by) => {
                let n = self.tab_view.n_pages();
                if let Some(page) = self.tab_view.selected_page() {
                    let i = (self.tab_view.page_position(&page) + by).rem_euclid(n);
                    self.tab_view.set_selected_page(&self.tab_view.nth_page(i));
                }
            }
        }
    }

    // ───────────────────────── wiring ─────────────────────────

    fn wire(self: &Rc<Self>, prev_btn: &gtk::Button, next_btn: &gtk::Button, replace_btn: &gtk::Button, replace_all_btn: &gtk::Button) {
        self.tab_view.connect_page_attached(clone!(
            #[weak(rename_to = w)]
            self,
            move |_, page, _| w.attached(page)
        ));
        self.tab_view.connect_page_detached(clone!(
            #[weak(rename_to = w)]
            self,
            move |_, page, _| w.detached(page)
        ));
        self.tab_view.connect_is_transferring_page_notify(|view| {
            if !view.is_transferring_page() {
                glib::idle_add_local_once(settle);
            }
        });
        self.tab_view.connect_page_reordered(clone!(
            #[weak(rename_to = w)]
            self,
            move |_, _, _| w.remember_session()
        ));
        self.tab_view.connect_selected_page_notify(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| w.switched()
        ));
        self.tab_view.connect_close_page(clone!(
            #[weak(rename_to = w)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |view, page| {
                let Some(tab) = w.tab_of(page).filter(|t| t.is_modified()) else { return glib::Propagation::Proceed };
                let (view, page) = (view.clone(), page.clone());
                glib::spawn_future_local(async move {
                    let go = w.confirm_discard(&tab).await;
                    view.close_page_finish(&page, go);
                });
                glib::Propagation::Stop
            }
        ));
        // A tab dragged out of the bar gets a window of its own.
        self.tab_view.connect_create_window(clone!(
            #[weak(rename_to = w)]
            self,
            #[upgrade_or]
            None,
            move |_| {
                let app = w.win.application().and_downcast::<adw::Application>()?;
                let new = Window::without_tabs(&app);
                new.win.present();
                Some(new.tab_view.clone())
            }
        ));
        self.win.connect_is_active_notify(clone!(
            #[weak(rename_to = w)]
            self,
            move |win| {
                if win.is_active() {
                    w.remember_session();
                }
            }
        ));

        // Scroll sync from the page; wire_tab() has the other direction.
        self.preview.connect_scroll(clone!(
            #[weak(rename_to = w)]
            self,
            move |line| {
                let Some(tab) = w.tab() else { return };
                if now_ms() >= w.guard_preview.get() || w.mode.get() == Mode::Preview {
                    tab.preview_line.set(line);
                }
                if w.mode.get() != Mode::Split || !settings::get().sync_scroll || now_ms() < w.guard_preview.get() {
                    return;
                }
                w.guard_editor.set(now_ms() + 160);
                tab.editor.scroll_to_line(line);
            }
        ));
        self.preview.connect_task(clone!(
            #[weak(rename_to = w)]
            self,
            move |line| {
                if let Some(tab) = w.tab() {
                    tab.editor.toggle_task_on_line(line);
                }
            }
        ));
        self.preview.connect_jump(clone!(
            #[weak(rename_to = w)]
            self,
            move |line| {
                if w.mode.get() == Mode::Preview {
                    w.modes.set_active_name(Some("split"));
                }
                if let Some(tab) = w.tab() {
                    tab.editor.goto_line(line);
                }
            }
        ));
        self.preview.connect_link(clone!(
            #[weak(rename_to = w)]
            self,
            move |uri| w.open_link(&uri)
        ));

        // Leaving full screen some other way leaves zen mode too.
        self.win.connect_fullscreened_notify(clone!(
            #[weak(rename_to = w)]
            self,
            move |win| {
                if w.zen.get() && !win.is_fullscreen() {
                    w.before_zen.set(BeforeZen { fullscreen: false, ..w.before_zen.get() });
                    w.set_zen(false);
                }
            }
        ));
        // Esc leaves zen mode, unless Vim needs it or something else took it first.
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(clone!(
            #[weak(rename_to = w)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, mods| {
                if key == gdk::Key::Escape
                    && !mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::ALT_MASK)
                    && w.zen.get()
                    && !settings::get().vim
                    && !w.search_bar.is_search_mode()
                {
                    w.set_zen(false);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        ));
        self.win.add_controller(keys);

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
                    } else if let Some(tab) = w.tab() {
                        tab.editor.goto_line(line);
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
            move |_| {
                let Some(tab) = w.tab() else { return };
                glib::spawn_future_local(async move { w.resolve(&tab).await });
            }
        ));

        // Search
        if let Some(fc) = self.preview.webview.find_controller() {
            fc.connect_counted_matches(clone!(
                #[weak(rename_to = w)]
                self,
                move |_, n| {
                    if w.mode.get() == Mode::Preview && !w.search_entry.text().is_empty() {
                        w.search_count.set_label(&match n {
                            0 => "No matches".to_string(),
                            1 => "1 match".to_string(),
                            n => format!("{n} matches"),
                        });
                    }
                }
            ));
        }
        self.search_entry.connect_search_changed(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| {
                w.search_here();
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
                w.focus_document();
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
        // Esc closes the bar from any of its fields and buttons, not only
        // from the search field.
        let esc = gtk::EventControllerKey::new();
        esc.connect_key_pressed(clone!(
            #[weak(rename_to = w)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                if key != gdk::Key::Escape {
                    return glib::Propagation::Proceed;
                }
                w.search_bar.set_search_mode(false);
                w.focus_document();
                glib::Propagation::Stop
            }
        ));
        self.search_bar.add_controller(esc);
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
        replace_btn.connect_clicked(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| w.replace_one()
        ));
        replace_all_btn.connect_clicked(clone!(
            #[weak(rename_to = w)]
            self,
            move |_| {
                w.replace_all();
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
                w.search_here();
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

        self.win.connect_close_request(clone!(
            #[weak(rename_to = w)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                let unsaved: Vec<Rc<Tab>> = w.all_tabs().into_iter().filter(|t| t.is_modified()).collect();
                if w.closing.get() || unsaved.is_empty() {
                    w.remember_session();
                    w.remember_geometry();
                    w.closed();
                    return glib::Propagation::Proceed;
                }
                if w.asking.replace(true) {
                    return glib::Propagation::Stop;
                }
                glib::spawn_future_local(clone!(
                    #[weak]
                    w,
                    async move {
                        for tab in unsaved {
                            w.select(&tab);
                            if !w.confirm_discard(&tab).await {
                                w.asking.set(false);
                                return;
                            }
                        }
                        w.asking.set(false);
                        // Saving may have given a file to a new note.
                        w.remember_session();
                        w.closing.set(true);
                        w.win.close();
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
                if let Some(tab) = w.tab() {
                    w.save(&tab).await;
                }
            });
        }));
        add("save-as", Box::new(|w| {
            let w = w.clone();
            glib::spawn_future_local(async move {
                if let Some(tab) = w.tab() {
                    w.save_as(&tab).await;
                }
            });
        }));
        add("print", Box::new(|w| {
            if !w.mode.get().shows_preview() {
                w.render_now();
            }
            w.preview.print(&w.win);
        }));
        add("new-tab", Box::new(|w| {
            w.new_tab();
        }));
        add("close", Box::new(|w| w.close_tab()));
        add("close-window", Box::new(|w| w.win.close()));
        add("find", Box::new(|w| w.open_search(false)));
        add("replace", Box::new(|w| w.open_search(true)));
        add("toggle-sidebar", Box::new(|w| w.split.set_show_sidebar(!w.split.shows_sidebar())));
        let edit = |name: &str, f: Box<dyn Fn(&Editor)>| {
            add(name, Box::new(move |w| {
                if let Some(tab) = w.tab() {
                    f(&tab.editor);
                }
            }));
        };
        edit("bold", Box::new(|e| e.wrap("**", "**")));
        edit("italic", Box::new(|e| e.wrap("*", "*")));
        edit("code", Box::new(|e| e.wrap("`", "`")));
        edit("strike", Box::new(|e| e.wrap("~~", "~~")));
        edit("link", Box::new(|e| e.insert_link()));
        for lvl in 0..=3usize {
            edit(&format!("heading-{lvl}"), Box::new(move |e| e.set_heading(lvl)));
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

        let zen = gio::SimpleAction::new_stateful("zen", None, &false.to_variant());
        let weak = Rc::downgrade(self);
        zen.connect_activate(move |_, _| {
            if let Some(w) = weak.upgrade() {
                w.set_zen(!w.zen.get());
            }
        });
        self.win.add_action(&zen);
    }

    // ───────────────────────── zen mode ─────────────────────────

    /// Full screen with only the text: no header, tabs, sidebar or status chip.
    fn set_zen(self: &Rc<Self>, on: bool) {
        if self.zen.get() == on {
            return;
        }
        if on {
            self.before_zen.set(BeforeZen {
                sidebar: self.split.shows_sidebar(),
                mode: self.mode.get(),
                fullscreen: self.win.is_fullscreen(),
                split_at: match self.paned.width() {
                    w if w > 0 => self.paned.position() as f64 / w as f64,
                    _ => 0.5,
                },
            });
        }
        self.zen.set(on);
        self.header.set_visible(!on);
        self.tab_bar.set_visible(!on);
        self.chip.set_visible(!on);
        if let Some(a) = self.win.lookup_action("zen").and_downcast::<gio::SimpleAction>() {
            a.set_state(&on.to_variant());
        }
        if on {
            self.win.add_css_class("zen");
            self.split.set_show_sidebar(false);
            // Split shows two panes; zen shows one.
            if self.mode.get() == Mode::Split {
                self.modes.set_active_name(Some(Mode::Write.name()));
            }
            self.win.fullscreen();
            let how = if settings::get().vim { "F11" } else { "F11 or Esc" };
            let t = adw::Toast::new(&format!("Press {how} to leave zen mode"));
            t.set_timeout(3);
            self.toasts.add_toast(t.clone());
            self.zen_toast.replace(Some(t));
        } else {
            let b = self.before_zen.get();
            self.win.remove_css_class("zen");
            self.split.set_show_sidebar(b.sidebar);
            if self.mode.get() != b.mode {
                self.modes.set_active_name(Some(b.mode.name()));
            }
            if !b.fullscreen {
                self.win.unfullscreen();
            }
            if let Some(t) = self.zen_toast.take() {
                t.dismiss();
            }
            // Put the divider back once the window and sidebar have their size again.
            if b.mode == Mode::Split {
                let p = self.paned.clone();
                glib::timeout_add_local_once(Duration::from_millis(400), move || {
                    p.set_position((p.width() as f64 * b.split_at).round() as i32);
                });
            }
        }
        self.focus_document();
    }

    // ───────────────────────── modes & looks ─────────────────────────

    fn set_mode(self: &Rc<Self>, mode: Mode, user: bool) {
        let prev = self.mode.replace(mode);
        let shows_editor = mode != Mode::Preview;
        self.stage.set_visible(shows_editor);
        self.preview.frame.set_visible(mode.shows_preview());
        let tab = self.tab();
        // The other tabs follow when they are shown.
        if let Some(tab) = &tab {
            tab.editor.set_mode(mode == Mode::Write, mode != Mode::Split);
        }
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
        if self.search_bar.is_search_mode() {
            self.search_here();
            if mode != Mode::Preview {
                self.update_search_count();
            }
        }
        if let Some(tab) = tab.filter(|_| user) {
            // Carry the reading position across views.
            let line = if prev == Mode::Preview { tab.preview_line.get() } else { tab.editor.top_line() };
            let w = self.clone();
            glib::timeout_add_local_once(Duration::from_millis(60), move || {
                if mode.shows_preview() {
                    w.guard_preview.set(now_ms() + 300);
                    w.preview.scroll_to_line(line);
                }
                if shows_editor && prev == Mode::Preview {
                    w.guard_editor.set(now_ms() + 300);
                    tab.editor.scroll_to_line(line);
                }
            });
            self.focus_document();
        }
    }

    pub fn apply_settings(self: &Rc<Self>, s: &Settings) {
        for tab in self.all_tabs() {
            tab.editor.apply_settings(s);
        }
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
        for tab in self.all_tabs() {
            tab.editor.apply_theme(t);
        }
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

    fn show_words(&self, words: usize) {
        self.words_label.set_label(&match words {
            1 => "1 word".to_string(),
            n => format!("{} words", thousands(n)),
        });
    }

    fn show_position(&self, (line, col): (i32, i32)) {
        self.pos_label.set_label(&format!("Ln {line}, Col {col}"));
        self.highlight_outline(line as usize - 1);
    }

    /// The document on show was parsed again.
    fn analyzed(self: &Rc<Self>, doc: Rc<Doc>) {
        self.show_words(doc.words);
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
        if let Some(tab) = self.tab() {
            self.preview.set_html(markdown::to_html(&tab.editor.text()));
        }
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
        let current = self.tab().and_then(|t| t.path());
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
        let Some(tab) = self.tab() else { return };
        let buf = &tab.editor.buffer;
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

    /// The search bar's text, searched in the document on show: in its
    /// text, or in Preview in the page itself.
    fn search_here(&self) {
        let Some(tab) = self.tab() else { return };
        let on = self.search_bar.is_search_mode();
        let text = self.search_entry.text();
        if on {
            let found = search::find_all(&tab.editor.text(), &text);
            tab.editor.mark_matches(&found);
            *tab.matches.borrow_mut() = found;
        } else {
            for t in self.all_tabs() {
                t.editor.mark_matches(&[]);
                t.matches.borrow_mut().clear();
            }
        }
        if let Some(fc) = self.preview.webview.find_controller() {
            if on && self.mode.get() == Mode::Preview && !text.is_empty() {
                let opts = (webkit::FindOptions::CASE_INSENSITIVE | webkit::FindOptions::WRAP_AROUND).bits();
                fc.count_matches(&text, opts, 9999);
                fc.search(&text, opts, 9999);
            } else {
                fc.search_finish();
                if on && self.mode.get() == Mode::Preview {
                    self.search_count.set_label("");
                }
            }
        }
        if self.mode.get() != Mode::Preview {
            self.update_search_count();
        }
    }

    #[cfg(debug_assertions)]
    pub fn find_text(&self, text: &str) {
        self.search_bar.set_search_mode(true);
        self.search_entry.set_text(text);
        let w = all().into_iter().next();
        glib::timeout_add_local_once(Duration::from_millis(400), move || {
            if let Some(w) = w {
                eprintln!("found: {}", w.search_count.label());
            }
        });
    }

    /// Goes to the next match, or the one before. Without `step`, a match
    /// already selected stays.
    fn find(&self, forward: bool, step: bool) {
        if self.mode.get() == Mode::Preview {
            if let Some(fc) = self.preview.webview.find_controller().filter(|_| step) {
                if forward {
                    fc.search_next();
                } else {
                    fc.search_previous();
                }
            }
            return;
        }
        let Some(tab) = self.tab() else { return };
        let buf = &tab.editor.buffer;
        let (sel_start, sel_end) = selection(buf);
        let next = {
            let matches = tab.matches.borrow();
            let from = if forward && step { sel_end } else { sel_start };
            let i = if forward {
                matches.iter().position(|m| m.0 >= from).or((!matches.is_empty()).then_some(0))
            } else {
                matches.iter().rposition(|m| m.0 < from).or(matches.len().checked_sub(1))
            };
            i.map(|i| matches[i])
        };
        if let Some((a, b)) = next {
            buf.select_range(&buf.iter_at_offset(a), &buf.iter_at_offset(b));
            tab.editor.view.scroll_to_mark(&buf.get_insert(), 0.15, false, 0.0, 0.5);
        }
        self.update_search_count();
    }

    fn update_search_count(&self) {
        let Some(tab) = self.tab() else { return };
        if self.search_entry.text().is_empty() {
            self.search_count.set_label("");
            return;
        }
        let matches = tab.matches.borrow();
        let sel = selection(&tab.editor.buffer);
        self.search_count.set_label(&match (matches.len(), matches.iter().position(|m| *m == sel)) {
            (0, _) => "No matches".to_string(),
            (n, Some(i)) => format!("{} of {n}", i + 1),
            (1, None) => "1 match".to_string(),
            (n, None) => format!("{n} matches"),
        });
    }

    fn replace_one(&self) {
        let Some(tab) = self.tab() else { return };
        let buf = &tab.editor.buffer;
        let sel = selection(buf);
        if tab.matches.borrow().contains(&sel) {
            let (mut a, mut b) = (buf.iter_at_offset(sel.0), buf.iter_at_offset(sel.1));
            buf.begin_user_action();
            buf.delete(&mut a, &mut b);
            buf.insert(&mut a, &self.replace_entry.text());
            buf.end_user_action();
            self.search_here();
        }
        self.find(true, true);
    }

    fn replace_all(&self) {
        let Some(tab) = self.tab() else { return };
        let buf = &tab.editor.buffer;
        let with = self.replace_entry.text();
        let matches = tab.matches.borrow().clone();
        buf.begin_user_action();
        for (a, b) in matches.into_iter().rev() {
            let (mut a, mut b) = (buf.iter_at_offset(a), buf.iter_at_offset(b));
            buf.delete(&mut a, &mut b);
            buf.insert(&mut a, &with);
        }
        buf.end_user_action();
        self.search_here();
    }

    // ───────────────────────── files ─────────────────────────

    fn base_dir(&self) -> Option<PathBuf> {
        self.tab().and_then(|t| t.base_dir())
    }

    fn update_title(&self, tab: &Rc<Tab>) {
        let name = tab.name();
        let shown = if tab.is_modified() { format!("• {name}") } else { name.clone() };
        let folder = tab.base_dir().map(|d| tilde(&d)).unwrap_or_default();
        if let Some(page) = tab.page.borrow().as_ref() {
            page.set_title(&shown);
            page.set_tooltip(&glib::markup_escape_text(&tab.path().map(|p| tilde(&p)).unwrap_or_else(|| name.clone())));
        }
        if self.is_current(tab) {
            self.title.set_title(&shown);
            self.title.set_subtitle(if tab.welcome.get() { "Not saved" } else { &folder });
            self.win.set_title(Some(&format!("{name} — CrowMD")));
        }
    }

    pub fn show_welcome(self: &Rc<Self>) {
        if let Some(open) = self.all_tabs().into_iter().find(|t| t.welcome.get()) {
            self.select(&open);
            return;
        }
        let tab = self.tab().filter(|t| t.is_pristine()).unwrap_or_else(|| self.new_tab());
        tab.welcome.set(true);
        tab.editor.load_text(WELCOME);
        self.update_title(&tab);
    }

    fn toast(&self, msg: &str) {
        let t = adw::Toast::new(msg);
        t.set_timeout(4);
        self.toasts.add_toast(t);
    }

    /// Shows `file`: in the tab that has it already, in any window, or in a
    /// tab of its own.
    pub async fn open_file(self: &Rc<Self>, file: gio::File) {
        if show_if_open(&file) {
            return;
        }
        let Some(text) = self.read(&file).await else { return };
        // It may have been opened twice in a row.
        if show_if_open(&file) {
            return;
        }
        let tab = self.tab().filter(|t| t.is_pristine()).unwrap_or_else(|| self.new_tab());
        self.fill(&tab, file, &text, false);
    }

    /// The text of `file`, or `None` after telling why there is none.
    async fn read(&self, file: &gio::File) -> Option<String> {
        let name = || file.basename().map(|b| b.to_string_lossy().to_string()).unwrap_or_default();
        match read_text(file).await {
            Ok((text, _)) => Some(text),
            Err(None) => {
                self.toast(&format!("{} isn't a UTF-8 text file", name()));
                None
            }
            Err(Some(e)) => {
                self.toast(&format!("Couldn't open {}: {}", name(), e.message()));
                None
            }
        }
    }

    // ───────────── another program writes the file ─────────────

    /// Brings `tab` in step with its file: what changed on disk goes into the
    /// text, next to what changed here. `Err` when both changed the same
    /// lines; the banner then asks which to keep. `Ok` has the etag of the
    /// file as read, for writing it only if it is still that.
    async fn sync_from_disk(self: &Rc<Self>, tab: &Rc<Tab>) -> Result<Option<glib::GString>, ()> {
        let Some(file) = tab.file() else { return Ok(None) };
        // Gone, or not text any more: saving writes it anew.
        let Ok((theirs, etag)) = read_text(&file).await else { return Ok(None) };
        // Read after the wait, so that a sync that finished meanwhile counts.
        let Some(base) = tab.base.borrow().clone().filter(|_| tab.has_file(&file)) else { return Ok(None) };
        let ours = tab.editor.text();
        match disk::reconcile(&base, &ours, &theirs) {
            disk::Outcome::Same => {}
            disk::Outcome::Apply { text, clean } => {
                if text != ours {
                    tab.editor.apply_changes(&text);
                }
                *tab.base.borrow_mut() = Some(theirs);
                if clean {
                    tab.editor.buffer.set_modified(false);
                } else {
                    self.toast("Merged the changes made on disk with yours");
                }
                self.settle_conflict(tab);
                if self.is_current(tab) && self.mode.get().shows_preview() {
                    self.schedule_render();
                }
            }
            disk::Outcome::Conflict => {
                *tab.disk.borrow_mut() = Some(theirs);
                tab.conflict.set(true);
                if self.is_current(tab) {
                    self.banner.set_revealed(true);
                }
                return Err(());
            }
        }
        Ok(etag)
    }

    fn settle_conflict(&self, tab: &Rc<Tab>) {
        tab.disk.borrow_mut().take();
        tab.conflict.set(false);
        if self.is_current(tab) {
            self.banner.set_revealed(false);
        }
    }

    /// Both changed the same lines: keep this version, or take the file's.
    async fn resolve(self: &Rc<Self>, tab: &Rc<Tab>) {
        let dialog = adw::AlertDialog::new(
            Some("Keep your changes?"),
            Some(
                "Another program changed this file in the same lines you edited. \
                 Keep yours and save them over its changes, or take its version. \
                 Taking its version can be undone with Ctrl+Z.",
            ),
        );
        dialog.add_responses(&[("cancel", "Cancel"), ("theirs", "Take Theirs"), ("mine", "Keep Mine")]);
        dialog.set_response_appearance("mine", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("mine"));
        dialog.set_close_response("cancel");
        let response = dialog.choose_future(Some(&self.win)).await;
        let Some(theirs) = tab.disk.borrow().clone() else { return };
        match response.as_str() {
            "mine" => {
                *tab.base.borrow_mut() = Some(theirs);
                self.settle_conflict(tab);
                self.save(tab).await;
            }
            "theirs" => {
                tab.editor.apply_changes(&theirs);
                *tab.base.borrow_mut() = Some(theirs);
                tab.editor.buffer.set_modified(false);
                self.settle_conflict(tab);
            }
            _ => {}
        }
    }

    fn fill(self: &Rc<Self>, tab: &Rc<Tab>, file: gio::File, text: &str, keep_cursor: bool) {
        let ed = &tab.editor;
        let cursor = ed.buffer.cursor_position();
        let scroll = ed.scroller.vadjustment().value();
        // Before the text, so that its pictures are looked for in the right place.
        self.set_file(tab, &file);
        *tab.base.borrow_mut() = Some(text.to_string());
        ed.load_text(text);
        if keep_cursor {
            let it = ed.buffer.iter_at_offset(cursor);
            ed.buffer.place_cursor(&it);
            let adj = ed.scroller.vadjustment();
            glib::idle_add_local_once(move || adj.set_value(scroll));
        }
        self.update_title(tab);
        if self.is_current(tab) && self.mode.get().shows_preview() {
            self.render_now();
        }
    }

    /// `tab` is now the document in `file`.
    fn set_file(self: &Rc<Self>, tab: &Rc<Tab>, file: &gio::File) {
        *tab.file.borrow_mut() = Some(file.clone());
        tab.welcome.set(false);
        tab.disk.borrow_mut().take();
        tab.conflict.set(false);
        tab.editor.set_base_dir(tab.base_dir());
        watch(tab, file);
        self.update_title(tab);
        if self.is_current(tab) {
            self.banner.set_revealed(false);
            self.preview.set_base_dir(tab.base_dir().as_deref());
            self.rebuild_files();
        }
        self.remember_session();
        gtk::RecentManager::default().add_item(&file.uri());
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
            self.open_file(file).await;
        }
    }

    fn suggested_name(tab: &Tab) -> String {
        let doc = tab.editor.doc();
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

    async fn save(self: &Rc<Self>, tab: &Rc<Tab>) -> bool {
        match tab.file() {
            Some(f) => self.write_to(tab, &f).await,
            None => self.save_as(tab).await,
        }
    }

    async fn save_as(self: &Rc<Self>, tab: &Rc<Tab>) -> bool {
        let dialog = gtk::FileDialog::builder()
            .title("Save As")
            .modal(true)
            .initial_name(Window::suggested_name(tab))
            .build();
        let folder = tab
            .base_dir()
            .or_else(|| self.all_tabs().iter().find_map(|t| t.base_dir()))
            .or_else(|| glib::user_special_dir(glib::UserDirectory::Documents));
        if let Some(dir) = folder {
            dialog.set_initial_folder(Some(&gio::File::for_path(dir)));
        }
        let Ok(file) = dialog.save_future(Some(&self.win)).await else { return false };
        self.save_to(tab, &file).await
    }

    /// Saves as `file` from now on.
    async fn save_to(self: &Rc<Self>, tab: &Rc<Tab>, file: &gio::File) -> bool {
        if !self.write_to(tab, file).await {
            return false;
        }
        self.set_file(tab, file);
        if self.is_current(tab) && self.mode.get().shows_preview() {
            self.render_now();
        }
        true
    }

    /// Vim's `:w` and `:w name`.
    async fn save_named(self: &Rc<Self>, tab: &Rc<Tab>, name: Option<String>) {
        match name.filter(|n| !n.is_empty()) {
            Some(n) => {
                let base = tab.base_dir().unwrap_or_else(glib::home_dir);
                self.save_to(tab, &gio::File::for_path(base.join(n))).await;
            }
            None => {
                self.save(tab).await;
            }
        }
    }

    async fn write_to(self: &Rc<Self>, tab: &Rc<Tab>, file: &gio::File) -> bool {
        let same = tab.has_file(file);
        // A few tries: another program may write the file between our
        // reading and our writing it.
        for _ in 0..3 {
            // Never over what another program wrote: merge it in first.
            let etag = if same {
                match self.sync_from_disk(tab).await {
                    Ok(etag) if !tab.conflict.get() => etag,
                    _ => {
                        self.toast("Not saved: another program changed the lines you edited");
                        return false;
                    }
                }
            } else {
                None
            };
            let text = tab.editor.text();
            tab.saving.set(true);
            let res = file
                .replace_contents_future(text.clone().into_bytes(), etag.as_deref(), false, gio::FileCreateFlags::NONE)
                .await;
            tab.saving.set(false);
            if tab.recheck.take() {
                schedule_check(tab);
            }
            match res {
                Ok(_) => {
                    *tab.base.borrow_mut() = Some(text.clone());
                    // What was typed while it was being written isn't saved yet.
                    if tab.editor.text() == text {
                        tab.editor.buffer.set_modified(false);
                    }
                    self.settle_conflict(tab);
                    return true;
                }
                Err((_, e)) if e.matches(gio::IOErrorEnum::WrongEtag) => continue,
                Err((_, e)) => {
                    self.toast(&format!("Couldn't save: {}", e.message()));
                    return false;
                }
            }
        }
        self.toast("Not saved: the file keeps changing on disk");
        false
    }

    /// Ask what to do with unsaved changes. `true` means go ahead.
    async fn confirm_discard(self: &Rc<Self>, tab: &Rc<Tab>) -> bool {
        // Its turn to be saved would have come in a moment.
        if settings::get().autosave && tab.file().is_some() && !tab.conflict.get() && self.save(tab).await {
            return true;
        }
        let name = tab.name();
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
            "save" => self.save(tab).await,
            "discard" => {
                tab.editor.buffer.set_modified(false);
                true
            }
            _ => false,
        }
    }

    // ───────────── pictures ─────────────

    /// Files dropped at `x`, `y` of the window.
    fn dropped(self: &Rc<Self>, files: Vec<gio::File>, x: f64, y: f64) -> bool {
        let pictures: Vec<PathBuf> = files.iter().filter_map(|f| f.path()).filter(|p| images::is_image(p)).collect();
        let Some(tab) = self.tab() else { return false };
        let view = &tab.editor.view;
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
            self.add_images(&tab, at, move |dir| {
                let links: std::io::Result<Vec<String>> = pictures.iter().map(|p| images::add_file(dir, p)).collect();
                links.map(|l| l.join("\n"))
            });
            return true;
        }
        let Some(file) = files.first() else { return false };
        if file.path().is_none() {
            // A link dragged from a browser: its address, as text.
            let mark = mark(&tab, at);
            tab.editor.insert_at_mark(&mark, &file.uri());
            tab.editor.buffer.delete_mark(&mark);
            return true;
        }
        let w = self.clone();
        glib::spawn_future_local(async move {
            for file in files {
                w.open_file(file).await;
            }
        });
        true
    }

    /// Pastes the clipboard if it holds pictures. `false`: it is for GTK to
    /// paste as text.
    fn paste_image(self: &Rc<Self>, tab: &Rc<Tab>) -> bool {
        let tab = tab.clone();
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
                    w.add_images(&tab, None, move |dir| {
                        let links: std::io::Result<Vec<String>> = paths.iter().map(|p| images::add_file(dir, p)).collect();
                        links.map(|l| l.join("\n"))
                    });
                } else {
                    tab.editor.buffer.paste_clipboard(&clipboard, None, true);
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
                    w.add_images(&tab, None, move |dir| images::add_bytes(dir, &name, &texture.save_to_png_bytes()));
                }
                Ok(None) => {}
                Err(e) => w.toast(&format!("Couldn't paste the image: {}", e.message())),
            }
        });
        true
    }

    /// Runs `store` with the note's folder, off the main thread, and puts the
    /// Markdown it returns at `at` (if `None`, over the selection or at the
    /// cursor). A note without a folder is saved first.
    fn add_images(
        self: &Rc<Self>,
        tab: &Rc<Tab>,
        at: Option<gtk::TextIter>,
        store: impl FnOnce(&Path) -> std::io::Result<String> + Send + 'static,
    ) {
        let replace = at.is_none();
        let mark = mark(tab, at);
        let (w, tab) = (self.clone(), tab.clone());
        glib::spawn_future_local(async move {
            if tab.base_dir().is_some() || w.save_for_images(&tab).await {
                if let Some(dir) = tab.base_dir() {
                    match gio::spawn_blocking(move || store(&dir)).await {
                        Ok(Ok(text)) => {
                            let buf = &tab.editor.buffer;
                            buf.begin_user_action();
                            if replace {
                                buf.delete_selection(true, true);
                            }
                            tab.editor.insert_at_mark(&mark, &text);
                            buf.end_user_action();
                        }
                        Ok(Err(e)) => w.toast(&format!("Couldn't add the image: {e}")),
                        Err(_) => w.toast("Couldn't add the image"),
                    }
                }
            }
            tab.editor.buffer.delete_mark(&mark);
        });
    }

    async fn save_for_images(self: &Rc<Self>, tab: &Rc<Tab>) -> bool {
        let dialog = adw::AlertDialog::new(
            Some("Save the note first?"),
            Some("CrowMD keeps images in an “assets” folder next to the note, so the note needs a place."),
        );
        dialog.add_responses(&[("cancel", "Cancel"), ("save", "Save…")]);
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        dialog.choose_future(Some(&self.win)).await == "save" && self.save_as(tab).await
    }

    fn open_link(self: &Rc<Self>, url: &str) {
        let target = if url.starts_with('#') {
            if self.mode.get().shows_preview() {
                let slug = url.trim_start_matches('#');
                let Some(tab) = self.tab() else { return };
                let doc = tab.editor.doc();
                if let Some(h) = doc.headings.iter().find(|h| slugify(&h.text) == slug) {
                    self.preview.scroll_to_line(h.line as f64);
                    tab.editor.goto_line(h.line);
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
        let full = self.win.is_fullscreen();
        let zen = self.zen.get().then(|| self.before_zen.get());
        let sidebar = zen.map_or(self.split.shows_sidebar(), |b| b.sidebar);
        settings::update_quiet(|s| {
            if !max && !full {
                s.width = w;
                s.height = h;
            }
            s.maximized = max;
            s.sidebar = sidebar;
            if let Some(b) = zen {
                s.mode = b.mode.name().into();
            }
        });
    }
}

/// Connects a document to the window it is in, whichever that is at the time.
fn wire_tab(tab: &Rc<Tab>) {
    let ed = &tab.editor;
    // Calls back with the window and the tab while the tab is on show.
    fn shown(tab: &Rc<Tab>) -> Option<Rc<Window>> {
        window_of(tab).filter(|w| w.is_current(tab))
    }
    ed.connect_analyzed(clone!(
        #[weak]
        tab,
        move |doc| {
            if let Some(w) = shown(&tab) {
                w.analyzed(doc);
            }
        }
    ));
    ed.connect_cursor(clone!(
        #[weak]
        tab,
        move |pos| {
            tab.pos.set(pos);
            if let Some(w) = shown(&tab) {
                w.show_position(pos);
            }
        }
    ));
    ed.connect_vim(clone!(
        #[weak]
        tab,
        move |(mode, keys)| {
            *tab.vim.borrow_mut() = (mode, keys.clone());
            if let Some(w) = shown(&tab) {
                w.show_vim(mode, &keys);
            }
        }
    ));
    ed.connect_vim_ask(clone!(
        #[weak]
        tab,
        move |ask| {
            if let Some(w) = window_of(&tab) {
                w.vim_ask(&tab, ask);
            }
        }
    ));
    ed.connect_link(clone!(
        #[weak]
        tab,
        move |url| {
            if let Some(w) = window_of(&tab) {
                w.open_link(&url);
            }
        }
    ));
    ed.buffer.connect_modified_changed(clone!(
        #[weak]
        tab,
        move |_| {
            if let Some(w) = window_of(&tab) {
                w.update_title(&tab);
            }
        }
    ));
    ed.buffer.connect_changed(clone!(
        #[weak]
        tab,
        move |_| schedule_autosave(&tab)
    ));
    ed.view.connect_paste_clipboard(clone!(
        #[weak]
        tab,
        move |view| {
            if window_of(&tab).is_some_and(|w| w.paste_image(&tab)) {
                view.stop_signal_emission_by_name("paste-clipboard");
            }
        }
    ));
    ed.scroller.vadjustment().connect_value_changed(clone!(
        #[weak]
        tab,
        move |_| {
            let Some(w) = shown(&tab) else { return };
            if w.mode.get() != Mode::Split || !settings::get().sync_scroll || now_ms() < w.guard_editor.get() {
                return;
            }
            w.guard_preview.set(now_ms() + 160);
            let line = tab.editor.top_line();
            tab.preview_line.set(line);
            w.preview.scroll_to_line(line);
        }
    ));
    // The matches follow the text while the search bar is open.
    ed.buffer.connect_changed(clone!(
        #[weak]
        tab,
        move |_| {
            if shown(&tab).is_none_or(|w| !w.search_bar.is_search_mode()) {
                return;
            }
            if let Some(id) = tab.search_timer.borrow_mut().take() {
                id.remove();
            }
            let weak = Rc::downgrade(&tab);
            let id = glib::timeout_add_local_once(Duration::from_millis(120), move || {
                let Some(tab) = weak.upgrade() else { return };
                tab.search_timer.borrow_mut().take();
                if let Some(w) = shown(&tab) {
                    w.search_here();
                }
            });
            *tab.search_timer.borrow_mut() = Some(id);
        }
    ));
}

/// The selection, or the cursor, as character offsets.
fn selection(buf: &sourceview::Buffer) -> (i32, i32) {
    buf.selection_bounds().map(|(a, b)| (a.offset(), b.offset())).unwrap_or_else(|| {
        let at = buf.cursor_position();
        (at, at)
    })
}

/// Goes to the tab that has `file`, in any window.
fn show_if_open(file: &gio::File) -> bool {
    for w in all() {
        if let Some(tab) = w.all_tabs().into_iter().find(|t| t.has_file(file)) {
            w.select(&tab);
            w.win.present();
            return true;
        }
    }
    false
}

/// A mark at `at`, or at the cursor.
fn mark(tab: &Tab, at: Option<gtk::TextIter>) -> gtk::TextMark {
    let buf = &tab.editor.buffer;
    let at = at.unwrap_or_else(|| buf.iter_at_mark(&buf.get_insert()));
    buf.create_mark(None, &at, false)
}

fn schedule_autosave(tab: &Rc<Tab>) {
    if !settings::get().autosave || tab.file.borrow().is_none() {
        return;
    }
    if let Some(id) = tab.autosave_timer.borrow_mut().take() {
        id.remove();
    }
    let weak = Rc::downgrade(tab);
    let id = glib::timeout_add_local_once(Duration::from_millis(1500), move || {
        let Some(tab) = weak.upgrade() else { return };
        tab.autosave_timer.borrow_mut().take();
        // While a clash waits for an answer, saving could only refuse.
        if let Some(w) = window_of(&tab).filter(|_| tab.is_modified() && !tab.conflict.get()) {
            glib::spawn_future_local(async move {
                w.save(&tab).await;
            });
        }
    });
    *tab.autosave_timer.borrow_mut() = Some(id);
}

/// Notices when another program changes the file.
fn watch(tab: &Rc<Tab>, file: &gio::File) {
    *tab.monitor.borrow_mut() = None;
    let Ok(mon) = file.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, None::<&gio::Cancellable>) else { return };
    mon.connect_changed(clone!(
        #[weak]
        tab,
        move |_, _, _, event| {
            // Written in place, or replaced by a new file renamed over it, as
            // editors and agents often save. Not Changed: that comes while
            // the writing is still going on.
            use gio::FileMonitorEvent as E;
            if matches!(event, E::ChangesDoneHint | E::Created | E::Renamed | E::MovedIn) {
                schedule_check(&tab);
            }
        }
    ));
    *tab.monitor.borrow_mut() = Some(mon);
}

/// Reads the file once its events stop coming, and merges what changed.
fn schedule_check(tab: &Rc<Tab>) {
    if tab.saving.get() {
        tab.recheck.set(true);
        return;
    }
    if let Some(id) = tab.check_timer.borrow_mut().take() {
        id.remove();
    }
    let weak = Rc::downgrade(tab);
    let id = glib::timeout_add_local_once(Duration::from_millis(150), move || {
        let Some(tab) = weak.upgrade() else { return };
        tab.check_timer.borrow_mut().take();
        if let Some(w) = window_of(&tab) {
            glib::spawn_future_local(async move {
                let _ = w.sync_from_disk(&tab).await;
            });
        }
    });
    *tab.check_timer.borrow_mut() = Some(id);
}

/// A file's text, with Windows line ends made plain, and its etag. `Err(None)`
/// when it isn't UTF-8 text: saving would destroy a picture or the like.
async fn read_text(file: &gio::File) -> Result<(String, Option<glib::GString>), Option<glib::Error>> {
    let (bytes, etag) = file.load_contents_future().await.map_err(Some)?;
    match std::str::from_utf8(&bytes) {
        Ok(t) if !t.contains('\0') => Ok((t.replace("\r\n", "\n"), etag)),
        _ => Err(None),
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
