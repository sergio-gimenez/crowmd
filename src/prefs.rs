//! Preferences dialog.

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::pango;

use crate::palette::{self, Role, PALETTES};
use crate::settings;

fn switch_row(title: &str, subtitle: Option<&str>, value: bool, set: fn(&mut settings::Settings, bool)) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder().title(title).active(value).build();
    if let Some(s) = subtitle {
        row.set_subtitle(s);
    }
    row.connect_active_notify(move |r| {
        let v = r.is_active();
        settings::update(|s| set(s, v));
    });
    row
}

/// A small painting of the scheme: its glass and a few lines of code.
fn scheme_card(p: &'static palette::Palette, dark: bool) -> gtk::Widget {
    let c = p.colors(dark);
    let area = gtk::DrawingArea::new();
    area.set_content_width(132);
    area.set_content_height(78);
    area.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        let r = 10.0;
        let set = |hex: &str, a: f64| {
            let (r, g, b) = palette::rgb(hex);
            cr.set_source_rgba(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0, a);
        };
        cr.new_sub_path();
        cr.arc(w - r, r, r, -std::f64::consts::FRAC_PI_2, 0.0);
        cr.arc(w - r, h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
        cr.arc(r, h - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
        cr.arc(r, r, r, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
        cr.close_path();
        set(c.bg, 1.0);
        let _ = cr.fill_preserve();
        set(c.fg, 0.12);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
        // Four lines of "code": each a run of colored tokens.
        let lines: [&[(Role, f64)]; 4] = [
            &[(Role::Keyword, 16.0), (Role::Function, 30.0), (Role::Punct, 6.0)],
            &[(Role::Keyword, 12.0), (Role::Property, 18.0), (Role::Operator, 6.0), (Role::String, 34.0)],
            &[(Role::Type, 22.0), (Role::Punct, 4.0), (Role::Number, 12.0), (Role::Punct, 4.0)],
            &[(Role::Comment, 52.0)],
        ];
        for (i, line) in lines.iter().enumerate() {
            let mut x = 14.0 + if i == 1 || i == 2 { 10.0 } else { 0.0 };
            let y = 14.0 + i as f64 * 14.0;
            for (role, len) in line.iter() {
                set(c.role(*role), 1.0);
                cr.rectangle(x, y, *len, 6.0);
                let _ = cr.fill();
                x += len + 4.0;
            }
        }
        let accent = c.accent.unwrap_or(c.function);
        set(accent, 1.0);
        cr.arc(w - 16.0, h - 16.0, 5.0, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
    });
    let label = gtk::Label::new(Some(p.name));
    let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
    b.append(&area);
    b.append(&label);
    b.upcast()
}

pub fn show(parent: &impl IsA<gtk::Widget>) {
    let s = settings::get();
    let dialog = adw::PreferencesDialog::new();
    dialog.set_search_enabled(false);

    // ───────────── Appearance ─────────────
    let page = adw::PreferencesPage::builder().title("Appearance").icon_name("applications-graphics-symbolic").build();

    let style_group = adw::PreferencesGroup::new();
    let style = adw::ToggleGroup::new();
    for (name, label) in [("system", "Follow System"), ("light", "Light"), ("dark", "Dark")] {
        style.add(adw::Toggle::builder().name(name).label(label).build());
    }
    style.set_active_name(Some(&s.style));
    style.set_valign(gtk::Align::Center);
    style.connect_active_name_notify(|g| {
        if let Some(n) = g.active_name() {
            settings::update(|s| s.style = n.to_string());
        }
    });
    let style_row = adw::ActionRow::builder().title("Style").build();
    style_row.add_suffix(&style);
    style_group.add(&style_row);
    page.add(&style_group);

    let scheme_group = adw::PreferencesGroup::builder()
        .title("Color scheme")
        .description("Colors the code, the Markdown marks and the glass itself")
        .build();
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .homogeneous(true)
        .min_children_per_line(2)
        .max_children_per_line(3)
        .column_spacing(6)
        .row_spacing(6)
        .build();
    let dark = adw::StyleManager::default().is_dark();
    for p in PALETTES.iter() {
        let child = gtk::FlowBoxChild::new();
        child.add_css_class("scheme-slot");
        child.set_child(Some(&scheme_card(p, dark)));
        child.set_widget_name(p.id);
        child.set_tooltip_text(Some(p.name));
        flow.append(&child);
        if p.id == s.palette {
            flow.select_child(&child);
        }
    }
    flow.connect_child_activated(|_, child| {
        let id = child.widget_name().to_string();
        settings::update(|s| s.palette = id);
    });
    scheme_group.add(&flow);
    page.add(&scheme_group);

    let glass = adw::PreferencesGroup::builder().title("Glass").build();
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.5, 1.0, 0.01);
    scale.set_value(s.opacity);
    scale.set_hexpand(true);
    scale.set_width_request(220);
    scale.set_valign(gtk::Align::Center);
    scale.set_draw_value(false);
    scale.add_mark(0.86, gtk::PositionType::Bottom, None);
    scale.connect_value_changed(|sc| {
        let v = (sc.value() * 100.0).round() / 100.0;
        settings::update(|s| s.opacity = v);
    });
    let opacity_row = adw::ActionRow::builder()
        .title("Opacity")
        .subtitle("Lower lets more of the desktop through")
        .build();
    opacity_row.add_suffix(&scale);
    glass.add(&opacity_row);
    glass.add(&switch_row(
        "Tint with the color scheme",
        Some("Off uses the plain Adwaita surface"),
        s.tint,
        |s, v| s.tint = v,
    ));
    page.add(&glass);

    let type_group = adw::PreferencesGroup::builder().title("Type").build();
    let font_row = |title: &str, subtitle: &str, value: &str, mono: bool, set: fn(&mut settings::Settings, String)| {
        let dialog = gtk::FontDialog::new();
        if mono {
            let filter = gtk::CustomFilter::new(|o| {
                o.downcast_ref::<pango::FontFamily>().map(|f| f.is_monospace()).unwrap_or(true)
            });
            dialog.set_filter(Some(&filter));
        }
        let btn = gtk::FontDialogButton::new(Some(dialog));
        btn.set_font_desc(&pango::FontDescription::from_string(value));
        btn.set_valign(gtk::Align::Center);
        btn.set_use_size(true);
        btn.connect_font_desc_notify(move |b| {
            if let Some(d) = b.font_desc() {
                let v = d.to_string();
                settings::update(|s| set(s, v));
            }
        });
        let row = adw::ActionRow::builder().title(title).subtitle(subtitle).build();
        row.add_suffix(&btn);
        row
    };
    type_group.add(&font_row("Writing font", "Used in Write mode", &s.writing_font, false, |s, v| s.writing_font = v));
    type_group.add(&font_row("Code font", "Used in Source mode and code blocks", &s.code_font, true, |s, v| s.code_font = v));
    let face = adw::ComboRow::builder()
        .title("Preview typeface")
        .model(&gtk::StringList::new(&["Serif", "Sans"]))
        .selected(if s.preview_serif { 0 } else { 1 })
        .build();
    face.connect_selected_notify(|r| {
        let serif = r.selected() == 0;
        settings::update(|s| s.preview_serif = serif);
    });
    type_group.add(&face);
    page.add(&type_group);
    dialog.add(&page);

    // ───────────── Editor ─────────────
    let page = adw::PreferencesPage::builder().title("Editor").icon_name("document-edit-symbolic").build();
    let keys = adw::PreferencesGroup::builder().title("Keys").build();
    keys.add(&switch_row(
        "Vim motions",
        Some("Normal, insert and visual modes; :w saves and :q closes"),
        s.vim,
        |s, v| s.vim = v,
    ));
    let tab = adw::SpinRow::with_range(1.0, 8.0, 1.0);
    tab.set_title("Tab width");
    tab.set_value(s.tab_width as f64);
    tab.connect_value_notify(|r| {
        let v = r.value() as u32;
        settings::update(|s| s.tab_width = v);
    });
    keys.add(&tab);
    page.add(&keys);

    let view = adw::PreferencesGroup::builder().title("View").build();
    view.add(&switch_row("Line numbers", None, s.line_numbers, |s, v| s.line_numbers = v));
    view.add(&switch_row("Highlight current line", None, s.highlight_line, |s, v| s.highlight_line = v));
    view.add(&switch_row("Wrap long lines", None, s.wrap, |s, v| s.wrap = v));
    view.add(&switch_row(
        "Scroll panes together",
        Some("In Split view, the source and the page follow each other"),
        s.sync_scroll,
        |s, v| s.sync_scroll = v,
    ));
    page.add(&view);

    let files = adw::PreferencesGroup::builder().title("Files").build();
    files.add(&switch_row(
        "Save automatically",
        Some("A moment after you stop typing, for files that already have a name"),
        s.autosave,
        |s, v| s.autosave = v,
    ));
    page.add(&files);
    dialog.add(&page);

    // Keep the scheme cards in step with light/dark.
    let sm = adw::StyleManager::default();
    let handler = sm.connect_dark_notify(clone!(
        #[weak]
        flow,
        move |sm| {
            let mut child = flow.first_child();
            while let Some(c) = child {
                if let Some(fc) = c.downcast_ref::<gtk::FlowBoxChild>() {
                    let p = palette::get(&fc.widget_name());
                    fc.set_child(Some(&scheme_card(p, sm.is_dark())));
                }
                child = c.next_sibling();
            }
        }
    ));
    let handler = std::cell::RefCell::new(Some(handler));
    dialog.connect_closed(move |_| {
        if let Some(h) = handler.borrow_mut().take() {
            adw::StyleManager::default().disconnect(h);
        }
    });

    dialog.present(Some(parent));
}

pub fn shortcuts(parent: &impl IsA<gtk::Widget>) {
    let dialog = adw::PreferencesDialog::new();
    dialog.set_title("Keyboard Shortcuts");
    let page = adw::PreferencesPage::new();
    let groups: [(&str, &[(&str, &str)]); 4] = [
        (
            "Files",
            &[
                ("New window", "<Control>n"),
                ("Open", "<Control>o"),
                ("Save", "<Control>s"),
                ("Save as", "<Control><Shift>s"),
                ("Print or export PDF", "<Control>p"),
                ("Close window", "<Control>w"),
            ],
        ),
        (
            "View",
            &[
                ("Write", "<Control>1"),
                ("Source", "<Control>2"),
                ("Split", "<Control>3"),
                ("Preview", "<Control>4"),
                ("Outline and files", "F9"),
                ("Bigger text", "<Control>plus"),
                ("Smaller text", "<Control>minus"),
            ],
        ),
        (
            "Editing",
            &[
                ("Bold", "<Control>b"),
                ("Italic", "<Control>i"),
                ("Inline code", "<Control>e"),
                ("Link", "<Control>k"),
                ("Heading 1–3", "<Control><Alt>1"),
                ("Find", "<Control>f"),
                ("Find and replace", "<Control>h"),
            ],
        ),
        ("App", &[("Preferences", "<Control>comma"), ("Shortcuts", "<Control>question"), ("Quit", "<Control>q")]),
    ];
    for (title, items) in groups {
        let g = adw::PreferencesGroup::builder().title(title).build();
        for (name, accel) in items {
            let row = adw::ActionRow::builder().title(*name).build();
            let text = gtk::accelerator_parse(*accel)
                .map(|(key, mods)| gtk::accelerator_get_label(key, mods).to_string())
                .unwrap_or_else(|| accel.to_string());
            let label = gtk::Label::new(Some(&text));
            label.add_css_class("dim-label");
            label.set_valign(gtk::Align::Center);
            row.add_suffix(&label);
            g.add(&row);
        }
        page.add(&g);
    }
    dialog.add(&page);
    dialog.present(Some(parent));
}
