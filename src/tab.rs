//! One open document: its text, its file and what belongs to them. The
//! window around it (header, sidebar, search bar, preview and the renderer)
//! is shared, so a tab costs little more than its text.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use sourceview::prelude::*;
use gtk::{gio, glib};

use crate::editor::{Editor, VimMode};

pub struct Tab {
    pub editor: Rc<Editor>,
    pub search: sourceview::SearchContext,
    pub page: RefCell<Option<adw::TabPage>>,
    pub file: RefCell<Option<gio::File>>,
    /// Shows the welcome guide, which has no file.
    pub welcome: Cell<bool>,
    /// The file changed on disk in the same lines as unsaved changes here.
    pub conflict: Cell<bool>,
    /// The file as CrowMD last read or wrote it: what changed since, on disk
    /// and here, is merged. `None` until the document has a file.
    pub base: RefCell<Option<String>>,
    /// The file's text while it clashes with the changes here.
    pub disk: RefCell<Option<String>>,
    pub autosave_timer: RefCell<Option<glib::SourceId>>,
    pub monitor: RefCell<Option<gio::FileMonitor>>,
    /// Waits for a burst of file events to end before reading the file.
    pub check_timer: RefCell<Option<glib::SourceId>>,
    /// Writing the file: its own events are checked once that is done.
    pub saving: Cell<bool>,
    pub recheck: Cell<bool>,
    /// Where the cursor is, as (line, column) from 1.
    pub pos: Cell<(i32, i32)>,
    pub vim: RefCell<(VimMode, String)>,
    /// The line at the top of the preview when this tab last had it.
    pub preview_line: Cell<f64>,
}

impl Tab {
    pub fn new() -> Rc<Tab> {
        let editor = Editor::new();
        let search = sourceview::SearchContext::new(&editor.buffer, None::<&sourceview::SearchSettings>);
        search.settings().set_wrap_around(true);
        search.set_highlight(false);
        Rc::new(Tab {
            editor,
            search,
            page: RefCell::new(None),
            file: RefCell::new(None),
            welcome: Cell::new(false),
            conflict: Cell::new(false),
            base: RefCell::new(None),
            disk: RefCell::new(None),
            autosave_timer: RefCell::new(None),
            monitor: RefCell::new(None),
            check_timer: RefCell::new(None),
            saving: Cell::new(false),
            recheck: Cell::new(false),
            pos: Cell::new((1, 1)),
            vim: RefCell::new((VimMode::Off, String::new())),
            preview_line: Cell::new(0.0),
        })
    }

    pub fn file(&self) -> Option<gio::File> {
        self.file.borrow().clone()
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.file.borrow().as_ref().and_then(|f| f.path())
    }

    pub fn has_file(&self, file: &gio::File) -> bool {
        self.file.borrow().as_ref().is_some_and(|f| f.equal(file))
    }

    pub fn base_dir(&self) -> Option<PathBuf> {
        self.path().and_then(|p| p.parent().map(Path::to_path_buf))
    }

    pub fn is_modified(&self) -> bool {
        self.editor.buffer.is_modified()
    }

    /// Empty and unnamed: another document can take its place.
    pub fn is_pristine(&self) -> bool {
        self.file.borrow().is_none() && !self.is_modified() && self.editor.buffer.char_count() == 0
    }

    pub fn name(&self) -> String {
        match self.file.borrow().as_ref() {
            Some(f) => f.basename().map(|b| b.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled".into()),
            None if self.welcome.get() => "Welcome".into(),
            None => "Untitled".into(),
        }
    }
}
