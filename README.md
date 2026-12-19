<div align="center">

<img src="docs/assets/logo.svg" alt="CrowMD logo" width="112" height="112">

# CrowMD

**An extremely simple, fast, lightweight and beautiful Markdown editor.**

<p>
<a href="https://crowmd.sergiogimenez.com"><img alt="Docs" src="https://img.shields.io/badge/docs-crowmd.sergiogimenez.com-3a5bd0?style=for-the-badge&logo=readthedocs&logoColor=white"></a>
<a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-1e2b47?style=for-the-badge"></a>
<br>
<img alt="GNOME, libadwaita" src="https://img.shields.io/badge/GNOME-libadwaita-4a6fa8?style=for-the-badge&logo=gnome&logoColor=white">
<img alt="GTK 4" src="https://img.shields.io/badge/GTK-4.18%2B-4a6fa8?style=for-the-badge&logo=gtk&logoColor=white">
<img alt="Rust 1.85+" src="https://img.shields.io/badge/Rust-1.85%2B-1e2b47?style=for-the-badge&logo=rust&logoColor=white">
<img alt="Markdown" src="https://img.shields.io/badge/Markdown-WYSIWYG-0c1322?style=for-the-badge&logo=markdown&logoColor=white">
<a href="https://ko-fi.com/sergiogimenez"><img alt="Buy me a coffee on Ko-fi" src="https://img.shields.io/badge/Ko--fi-buy%20me%20a%20coffee-FF6433?style=for-the-badge&logo=kofi&logoColor=white"></a>
</p>

For GNOME, with LaTeX, Mermaid and vim motions. The Markdown marks step aside<br>
while you write, and math and diagrams are drawn in place.

[**Documentation**](https://crowmd.sergiogimenez.com) ·
[Get started](https://crowmd.sergiogimenez.com/start/) ·
[Brand guidelines](docs/brand.md)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/hero-dark.webp">
  <img src="docs/assets/hero-light.webp" alt="CrowMD in Write mode: a note with inline and display math, a callout and a flowchart">
</picture>

</div>

## Highlights

- **Write what you read.** In Write mode `**bold**` reads as **bold** and `# Title` as a title. The marks come back on the line your cursor is on.
- **Math, drawn.** LaTeX between `$…$` and `$$…$$` is typeset by MathJax and drawn as vector shapes inside the editor, inline and on its own line.
- **Diagrams in place.** A fenced `mermaid` block becomes a diagram in the colors of your scheme, in the editor and in the preview.
- **Four views.** Write, Source, Split and Preview (<kbd>Ctrl</kbd>+<kbd>1</kbd> to <kbd>4</kbd>). In Split the panes scroll together, and a double-click on the page finds its line.
- **Six color schemes.** Adwaita, Catppuccin, Rosé Pine, Tokyo Night, Gruvbox and Solarized, each in light and dark. They color the window, the code and the diagrams.
- **Tabs.** Each file has its own, and they come back the next time. Drag one out for a second window.
- **Vim motions, if you want them.** Normal, insert, visual and replace modes; `:w` saves and `:q` closes.
- **GitHub Markdown and more.** Tables, task lists you can tick, footnotes, alerts (`> [!NOTE]`), front matter, emoji shortcodes and images. <kbd>Ctrl</kbd>+click follows a link.
- **Small and quick.** One 7.5 MB program (5.8 MB without diagrams) on your system's GTK and WebKitGTK, no bundled browser. As you type it restyles only the lines you changed.

## Install

On Debian 13 or newer (amd64), this downloads the latest [package](https://github.com/sergio-gimenez/crowmd/releases/latest), checks it and installs it with `apt`. Run it again to update.

```sh
curl -fsSL https://crowmd.sergiogimenez.com/install.sh | sh
```

`sudo apt remove crowmd` removes it.

### From source

It needs Rust 1.85 or newer and the GNOME 48 libraries: GTK 4.18, libadwaita 1.7, GtkSourceView 5.16 and WebKitGTK 6.0 (2.50 or newer). It is tested on Debian 13.

```sh
# Debian 13
sudo apt install cargo libgtk-4-dev libadwaita-1-dev libgtksourceview-5-dev libwebkitgtk-6.0-dev
# Fedora
sudo dnf install cargo gtk4-devel libadwaita-devel gtksourceview5-devel webkitgtk6.0-devel
# Arch
sudo pacman -S rust gtk4 libadwaita gtksourceview5 webkitgtk-6.0
```

```sh
git clone https://github.com/sergio-gimenez/crowmd.git
cd crowmd
make install        # the program, its icon and desktop file, under ~/.local
crowmd notes.md
```

`make uninstall` removes them again, and `make deb` builds the Debian package. For a smaller build without Mermaid, run `cargo build --release --no-default-features`.

## Develop

`cargo test` runs the unit tests. Debug builds read a `CROWMD_SCRIPT` of steps (open, type, shot, verify…) that drives the app headless, and `tools/shots/shots.sh` uses it to take every screenshot in [docs/assets](docs/assets) under Xvfb. See [Develop](https://crowmd.sergiogimenez.com/develop/).

## Credits

CrowMD stands on [GTK](https://gtk.org), [libadwaita](https://gnome.pages.gitlab.gnome.org/libadwaita/), [GtkSourceView](https://wiki.gnome.org/Projects/GtkSourceView) and [WebKitGTK](https://webkitgtk.org). It bundles [MathJax](https://www.mathjax.org) (Apache 2.0) and [Mermaid](https://mermaid.js.org) (MIT), and parses Markdown with [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark) and [comrak](https://github.com/kivikakk/comrak).

## License

MIT. See [LICENSE](LICENSE).
