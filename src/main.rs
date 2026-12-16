//! Lucent: a translucent Markdown editor for GNOME.

#[cfg(debug_assertions)]
mod devtools;
mod editor;
mod highlight;
mod images;
mod markdown;
mod palette;
mod prefs;
mod preview;
mod render;
mod vector;
mod settings;
mod theme;
mod view;
mod window;

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use window::Window;

const APP_ID: &str = "com.sergiogimenez.Lucent";

const ICONS: &[(&str, &str)] = &[
    ("lucent-write-symbolic", include_str!("../data/icons/lucent-write-symbolic.svg")),
    ("lucent-source-symbolic", include_str!("../data/icons/lucent-source-symbolic.svg")),
    ("lucent-split-symbolic", include_str!("../data/icons/lucent-split-symbolic.svg")),
    ("lucent-preview-symbolic", include_str!("../data/icons/lucent-preview-symbolic.svg")),
    ("com.sergiogimenez.Lucent", include_str!("../data/com.sergiogimenez.Lucent.svg")),
];

fn install_icons() {
    // In a theme's layout: loose in a search path, GTK wouldn't recolor them
    // to the text color, and they'd stay near-black on dark.
    let root = glib::user_cache_dir().join("lucent").join("icons");
    let dir = root.join("hicolor/scalable/actions");
    let _ = std::fs::create_dir_all(&dir);
    for (name, svg) in ICONS {
        let p = dir.join(format!("{name}.svg"));
        if std::fs::read_to_string(&p).ok().as_deref() != Some(*svg) {
            let _ = std::fs::write(&p, svg);
        }
    }
    if let Some(display) = gdk::Display::default() {
        gtk::IconTheme::for_display(&display).add_search_path(&root);
    }
}

fn refresh_theme() {
    let t = theme::Theme::current();
    theme::apply_gtk_css(&t);
    for w in window::all() {
        w.apply_theme(&t);
    }
}

fn new_window(app: &adw::Application) -> Rc<Window> {
    let w = Window::new(app);
    w.win.present();
    w
}

fn add_app_actions(app: &adw::Application) {
    let action = |name: &str, f: fn(&adw::Application)| {
        let a = gio::SimpleAction::new(name, None);
        let target = app.clone();
        a.connect_activate(move |_, _| f(&target));
        app.add_action(&a);
    };
    action("new-window", |app| {
        new_window(app);
    });
    action("quit", |app| {
        for w in window::all() {
            w.win.close();
        }
        if window::all().is_empty() {
            app.quit();
        }
    });
    action("preferences", |app| {
        if let Some(win) = app.active_window() {
            prefs::show(&win);
        }
    });
    action("shortcuts", |app| {
        if let Some(win) = app.active_window() {
            prefs::shortcuts(&win);
        }
    });
    action("welcome", |app| {
        let target = window::all().into_iter().find(|w| w.is_pristine());
        let w = target.unwrap_or_else(|| new_window(app));
        w.show_welcome();
        w.win.present();
    });
    action("about", |app| {
        let about = adw::AboutDialog::builder()
            .application_name("Lucent")
            .application_icon(APP_ID)
            .version(env!("CARGO_PKG_VERSION"))
            .comments("An extremely simple, fast, lightweight and beautiful Markdown editor.")
            .developer_name("Sergio Gimenez")
            .website("https://lucent.sergiogimenez.com")
            .issue_url("https://github.com/sergio-gimenez/lucent/issues")
            .copyright("© 2026 Sergio Gimenez")
            .license_type(gtk::License::MitX11)
            .build();
        about.add_legal_section("MathJax", Some("© The MathJax Consortium"), gtk::License::Apache20, None);
        if cfg!(feature = "mermaid") {
            about.add_legal_section("Mermaid", Some("© Knut Sveidqvist and contributors"), gtk::License::MitX11, None);
        }
        about.add_legal_section("syntect and two-face", None, gtk::License::MitX11, None);
        about.add_legal_section("comrak", Some("© Asherah Connor and contributors"), gtk::License::Bsd, None);
        about.add_legal_section("pulldown-cmark", None, gtk::License::MitX11, None);
        if let Some(win) = app.active_window() {
            about.present(Some(&win));
        }
    });

    let accels: &[(&str, &[&str])] = &[
        ("app.new-window", &["<Control>n"]),
        ("app.quit", &["<Control>q"]),
        ("app.preferences", &["<Control>comma"]),
        ("app.shortcuts", &["<Control>question"]),
        ("win.open", &["<Control>o"]),
        ("win.save", &["<Control>s"]),
        ("win.save-as", &["<Control><Shift>s"]),
        ("win.print", &["<Control>p"]),
        ("win.close", &["<Control>w"]),
        ("win.find", &["<Control>f"]),
        ("win.replace", &["<Control>h"]),
        ("win.toggle-sidebar", &["F9"]),
        ("win.bold", &["<Control>b"]),
        ("win.italic", &["<Control>i"]),
        ("win.code", &["<Control>e"]),
        ("win.link", &["<Control>k"]),
        ("win.heading-1", &["<Control><Alt>1"]),
        ("win.heading-2", &["<Control><Alt>2"]),
        ("win.heading-3", &["<Control><Alt>3"]),
        ("win.heading-0", &["<Control><Alt>0"]),
        ("win.zoom-in", &["<Control>plus", "<Control>equal", "<Control>KP_Add"]),
        ("win.zoom-out", &["<Control>minus", "<Control>KP_Subtract"]),
        ("win.zoom-reset", &["<Control>0"]),
        ("win.mode-1", &["<Control>1"]),
        ("win.mode-2", &["<Control>2"]),
        ("win.mode-3", &["<Control>3"]),
        ("win.mode-4", &["<Control>4"]),
    ];
    for (action, keys) in accels {
        app.set_accels_for_action(action, keys);
    }
}

fn main() -> glib::ExitCode {
    highlight::warm_up();
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();

    app.connect_startup(|app| {
        gtk::Window::set_default_icon_name(APP_ID);
        install_icons();
        theme::install_static_css();
        let s = settings::get();
        theme::apply_style_choice(&s);
        theme::apply_gtk_css(&theme::Theme::current());
        let _ = preview::assets_dir();
        add_app_actions(app);

        let sm = adw::StyleManager::default();
        sm.connect_dark_notify(|_| refresh_theme());
        sm.connect_accent_color_notify(|_| refresh_theme());

        settings::connect(|s| {
            theme::apply_style_choice(s);
            refresh_theme();
            for w in window::all() {
                w.apply_settings(s);
            }
        });
    });

    app.connect_activate(|app| {
        #[cfg(debug_assertions)]
        devtools::start(app);
        if let Some(w) = window::all().first() {
            w.win.present();
            return;
        }
        let w = new_window(app);
        let s = settings::get();
        if !s.welcomed {
            w.show_welcome();
            settings::update_quiet(|s| s.welcomed = true);
        } else if let Some(path) = s.last_file.filter(|p| std::path::Path::new(p).is_file()) {
            let file = gio::File::for_path(path);
            glib::spawn_future_local(async move {
                w.open_file(file).await;
            });
        }
    });

    app.connect_open(|app, files, _| {
        for file in files {
            let target = window::all().into_iter().find(|w| w.is_pristine());
            let w = target.unwrap_or_else(|| new_window(app));
            w.win.present();
            let file = file.clone();
            glib::spawn_future_local(async move {
                w.open_file(file).await;
            });
        }
    });

    app.run()
}
