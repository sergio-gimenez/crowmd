//! Turns settings + system appearance into the app's look: GTK CSS for the
//! glass, a GtkSourceView scheme for cursor/selection, and the variables the
//! preview stylesheet consumes.

use std::cell::RefCell;
use std::path::PathBuf;

use gtk::{gdk, pango};

use crate::palette::{self, mix, rgba, Colors, Palette, Role};
use crate::settings::{self, Settings};

#[derive(Clone)]
pub struct Theme {
    pub dark: bool,
    pub palette: &'static Palette,
    pub accent: String,
    pub opacity: f64,
    pub tint: bool,
    pub serif: bool,
    pub writing_font: String,
    pub code_font: String,
}

impl Theme {
    pub fn current() -> Theme {
        let s = settings::get();
        let sm = adw::StyleManager::default();
        let palette = palette::get(&s.palette);
        let dark = sm.is_dark();
        let accent = palette
            .colors(dark)
            .accent
            .map(str::to_string)
            .unwrap_or_else(|| palette::hex_of(&sm.accent_color_rgba()));
        Theme {
            dark,
            palette,
            accent,
            opacity: s.opacity.clamp(0.4, 1.0),
            tint: s.tint,
            serif: s.preview_serif,
            writing_font: s.writing_font.clone(),
            code_font: s.code_font.clone(),
        }
    }

    pub fn colors(&self) -> &'static Colors {
        self.palette.colors(self.dark)
    }

    fn base(&self) -> &'static Colors {
        if self.tint {
            self.colors()
        } else {
            palette::get("adwaita").colors(self.dark)
        }
    }

    pub fn bg(&self) -> &'static str {
        self.base().bg
    }

    pub fn surface(&self) -> &'static str {
        self.base().surface
    }

    pub fn code_family(&self) -> String {
        pango::FontDescription::from_string(&self.code_font)
            .family()
            .map(|f| f.to_string())
            .unwrap_or_else(|| "Monospace".into())
    }
}

pub fn apply_style_choice(s: &Settings) {
    let scheme = match s.style.as_str() {
        "light" => adw::ColorScheme::ForceLight,
        "dark" => adw::ColorScheme::ForceDark,
        _ => adw::ColorScheme::Default,
    };
    adw::StyleManager::default().set_color_scheme(scheme);
}

fn font_css(desc: &str) -> String {
    let d = pango::FontDescription::from_string(desc);
    let family = d.family().map(|f| f.to_string()).unwrap_or_else(|| "Sans".into());
    let size = if d.size() > 0 { d.size() as f64 / pango::SCALE as f64 } else { 11.0 };
    let weight = match d.weight() {
        pango::Weight::Thin => 100,
        pango::Weight::Ultralight => 200,
        pango::Weight::Light | pango::Weight::Semilight => 300,
        pango::Weight::Medium => 500,
        pango::Weight::Semibold => 600,
        pango::Weight::Bold => 700,
        pango::Weight::Ultrabold => 800,
        pango::Weight::Heavy | pango::Weight::Ultraheavy => 900,
        _ => 400,
    };
    format!("font-family: \"{family}\"; font-size: {size}pt; font-weight: {weight};")
}

/// The color-dependent part of the GTK stylesheet.
pub fn gtk_css(t: &Theme) -> String {
    let c = t.colors();
    let bg = t.bg();
    let surface = t.surface();
    let a = t.opacity;
    let fg = if t.tint { c.fg } else { if t.dark { "#ffffff" } else { "#000006" } };
    let popover = if t.dark { mix(bg, "#ffffff", 0.07) } else { mix(bg, "#ffffff", 0.6) };
    let accent = &t.accent;
    let accent_vars = if c.accent.is_some() {
        format!("--accent-bg-color: {accent}; --accent-color: {accent}; --accent-fg-color: {};", if t.dark { "rgba(0,0,0,0.85)" } else { "#ffffff" })
    } else {
        String::new()
    };
    let window_fg = if t.tint {
        format!("--window-fg-color: {}; --view-fg-color: {}; --headerbar-fg-color: {}; --sidebar-fg-color: {}; --popover-fg-color: {}; --dialog-fg-color: {};",
            rgba(fg, 0.92), rgba(fg, 0.92), rgba(fg, 0.92), rgba(fg, 0.92), rgba(fg, 0.92), rgba(fg, 0.92))
    } else {
        String::new()
    };
    let (vim_normal, vim_insert, vim_visual, vim_replace) = (accent.as_str(), c.green, c.purple, c.red);

    format!(
        r#"
:root {{
  --window-bg-color: {bg};
  --view-bg-color: {bg};
  --headerbar-bg-color: {bg};
  --sidebar-bg-color: {surface};
  --secondary-sidebar-bg-color: {surface};
  --popover-bg-color: {popover};
  --dialog-bg-color: {popover};
  {accent_vars}
  {window_fg}
}}
window.lucent, window.lucent.background {{
  background-color: {win};
}}
window.lucent .lucent-sidebar {{
  background-color: {side};
}}
window.lucent .lucent-sidebar .navigation-sidebar {{ background: none; }}
window.lucent paned.lucent-paned > separator {{
  background: linear-gradient(to bottom, {seam0} 0%, {seam1} 18%, {seam1} 82%, {seam0} 100%);
}}
window.lucent .lucent-preview-frame {{
  background-color: {sheet};
}}
window.lucent .vim-pill.normal {{ color: {vim_normal}; background-color: {vim_normal_bg}; }}
window.lucent .vim-pill.insert {{ color: {vim_insert}; background-color: {vim_insert_bg}; }}
window.lucent .vim-pill.visual {{ color: {vim_visual}; background-color: {vim_visual_bg}; }}
window.lucent .vim-pill.replace {{ color: {vim_replace}; background-color: {vim_replace_bg}; }}
window.lucent .vim-pill.command {{ color: {fgc}; background-color: {cmd_bg}; }}
window.lucent .outline-row.level-1 label {{ color: {heading}; }}
window.lucent .status-chip {{ background-color: {chip}; box-shadow: 0 0 0 1px {chip_edge}; }}
textview.lucent-editor.rich {{ {writing} }}
textview.lucent-editor.source {{ {code} }}
textview.lucent-editor > text selection {{ background-color: {sel}; }}
.scheme-card.selected {{ box-shadow: 0 0 0 2px {accent}; }}
"#,
        win = rgba(bg, a),
        side = rgba(surface, (a * 0.9 + 0.05).min(1.0) * 0.55),
        seam0 = rgba(fg, 0.0),
        seam1 = rgba(fg, if t.dark { 0.16 } else { 0.14 }),
        sheet = rgba(surface, (a + 0.06).min(1.0) * 0.5),
        vim_normal_bg = rgba(vim_normal, 0.16),
        vim_insert_bg = rgba(vim_insert, 0.16),
        vim_visual_bg = rgba(vim_visual, 0.18),
        vim_replace_bg = rgba(vim_replace, 0.16),
        cmd_bg = rgba(fg, 0.08),
        fgc = rgba(fg, 0.9),
        heading = rgba(fg, 0.95),
        writing = font_css(&t.writing_font),
        code = font_css(&t.code_font),
        sel = rgba(accent, 0.3),
        chip = rgba(bg, (a + 0.08).min(0.96)),
        chip_edge = rgba(fg, 0.07),
    )
}

thread_local! {
    static PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

pub fn install_static_css() {
    let display = gdk::Display::default().expect("display");
    let provider = gtk::CssProvider::new();
    provider.load_from_string(include_str!("style.css"));
    gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
}

pub fn apply_gtk_css(t: &Theme) {
    PROVIDER.with(|p| {
        let mut p = p.borrow_mut();
        let provider = p.get_or_insert_with(|| {
            let provider = gtk::CssProvider::new();
            if let Some(display) = gdk::Display::default() {
                gtk::style_context_add_provider_for_display(
                    &display,
                    &provider,
                    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
                );
            }
            provider
        });
        provider.load_from_string(&gtk_css(t));
    });
}

fn styles_dir() -> PathBuf {
    gtk::glib::user_cache_dir().join("lucent").join("styles")
}

fn src_color(hex: &str, a: f64) -> String {
    let (r, g, b) = palette::rgb(hex);
    format!("#rgba({r},{g},{b},{a})")
}

/// A GtkSourceView scheme for the non-syntax parts (cursor, selection,
/// current line, gutter). Syntax colors are text tags managed by the editor.
pub fn source_scheme(t: &Theme) -> Option<sourceview::StyleScheme> {
    let c = t.colors();
    let fg = c.fg;
    let id = format!(
        "lucent-{}-{}-{}",
        t.palette.id,
        if t.dark { "dark" } else { "light" },
        t.accent.trim_start_matches('#')
    );
    let manager = sourceview::StyleSchemeManager::default();
    if let Some(s) = manager.scheme(&id) {
        return Some(s);
    }
    let dir = styles_dir();
    let _ = std::fs::create_dir_all(&dir);
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<style-scheme id="{id}" name="Lucent {name}" version="1.0">
  <style name="text" foreground="{fg}"/>
  <style name="selection" background="{sel}"/>
  <style name="selection-unfocused" background="{sel2}"/>
  <style name="cursor" foreground="{accent}"/>
  <style name="current-line" background="{cur}"/>
  <style name="current-line-number" foreground="{fg}" bold="true"/>
  <style name="line-numbers" foreground="{ln}"/>
  <style name="search-match" background="{search}"/>
  <style name="bracket-match" bold="true" background="{bm}"/>
  <style name="right-margin" foreground="{rm}" background="{rm2}"/>
  <style name="draw-spaces" foreground="{ln}"/>
</style-scheme>
"#,
        name = t.palette.name,
        sel = src_color(&t.accent, 0.32),
        sel2 = src_color(&t.accent, 0.18),
        accent = t.accent,
        cur = src_color(fg, if t.dark { 0.05 } else { 0.045 }),
        ln = src_color(fg, 0.32),
        search = src_color(c.yellow, 0.38),
        bm = src_color(&t.accent, 0.22),
        rm = src_color(fg, 0.12),
        rm2 = src_color(fg, 0.025),
    );
    let path = dir.join(format!("{id}.xml"));
    std::fs::write(&path, xml).ok()?;
    let dir_s = dir.to_string_lossy().to_string();
    if !manager.search_path().iter().any(|p| p.as_str() == dir_s) {
        manager.append_search_path(&dir_s);
    }
    manager.force_rescan();
    manager.scheme(&id)
}

/// JSON consumed by `lucent.setTheme()` in the preview.
pub fn preview_json(t: &Theme) -> String {
    let c = t.colors();
    let mut vars = serde_json::Map::new();
    let mut put = |k: &str, v: String| {
        vars.insert(k.to_string(), serde_json::Value::String(v));
    };
    put("--bg", t.bg().to_string());
    put("--surface", t.surface().to_string());
    put("--fg", c.fg.to_string());
    put("--heading", c.heading.to_string());
    put("--accent", t.accent.clone());
    put("--code-inline", c.code_inline.to_string());
    put("--quote", c.quote.to_string());
    put("--green", c.green.to_string());
    put("--red", c.red.to_string());
    put("--yellow", c.yellow.to_string());
    put("--blue", c.blue.to_string());
    put("--purple", c.purple.to_string());
    put("--sheet", rgba(t.surface(), (t.opacity + 0.06).min(1.0) * 0.5));
    put("--code-font", format!("\"{}\"", t.code_family()));
    for r in Role::ALL {
        put(&format!("--tk-{}", r.class()), c.role(r).to_string());
    }
    serde_json::json!({
        "dark": t.dark,
        "serif": t.serif,
        "vars": vars,
        "mermaid": {
            "background": "transparent",
            "primaryColor": mix(t.surface(), &t.accent, 0.22),
            "primaryBorderColor": t.accent,
            "primaryTextColor": c.fg,
            "secondaryColor": mix(t.surface(), c.green, 0.2),
            "tertiaryColor": mix(t.surface(), c.purple, 0.18),
            "lineColor": rgba(c.fg, 0.55),
            "textColor": c.fg,
            "mainBkg": mix(t.surface(), &t.accent, 0.2),
            "nodeBorder": t.accent,
            "clusterBkg": rgba(c.fg, 0.04),
            "clusterBorder": rgba(c.fg, 0.2),
            "noteBkgColor": mix(t.surface(), c.yellow, 0.22),
            "noteTextColor": c.fg,
            "noteBorderColor": c.yellow,
            "actorBkg": mix(t.surface(), &t.accent, 0.2),
            "actorBorder": t.accent,
            "actorTextColor": c.fg,
            "signalColor": c.fg,
            "signalTextColor": c.fg,
            "labelBoxBkgColor": mix(t.surface(), &t.accent, 0.2),
            "edgeLabelBackground": t.surface(),
            "fontFamily": "Inter, Cantarell, sans-serif",
            "fontSize": "15px",
            "darkMode": t.dark,
        }
    })
    .to_string()
}
