# Get started

## Install on Debian

On Debian 13 or newer, with a 64-bit PC:

```sh
curl -fsSL https://crowmd.sergiogimenez.com/install.sh | sh
```

The [script](install.sh) downloads the latest package, checks it and installs it with `apt`, so it asks for your password. Run it again to update. If you have Lucent, as CrowMD was called up to 0.1.1, this replaces it and keeps your settings.

If you'd rather do it by hand, download `crowmd_amd64.deb` from the [latest release](https://github.com/sergio-gimenez/crowmd/releases/latest) and run:

```sh
sudo apt install ./crowmd_amd64.deb
```

Either way, `sudo apt remove crowmd` takes it away again.

## Build it yourself

CrowMD needs Rust 1.85 or newer and the GNOME 48 libraries: GTK 4.18, libadwaita 1.7, GtkSourceView 5.16 and WebKitGTK 6.0 (2.50 or newer). It is tested on Debian 13.

Get the libraries and Rust:

=== "Debian 13"

    ```sh
    sudo apt install cargo libgtk-4-dev libadwaita-1-dev \
      libgtksourceview-5-dev libwebkitgtk-6.0-dev
    ```

=== "Fedora"

    ```sh
    sudo dnf install cargo gtk4-devel libadwaita-devel \
      gtksourceview5-devel webkitgtk6.0-devel
    ```

=== "Arch"

    ```sh
    sudo pacman -S rust gtk4 libadwaita gtksourceview5 webkitgtk-6.0
    ```

Then build CrowMD and install it:

```sh
git clone https://github.com/sergio-gimenez/crowmd.git
cd crowmd
make install
```

That puts the program, its icon and its desktop file under `~/.local`, so CrowMD shows up among your applications. Nothing needs root. If the `crowmd` command isn't found in a terminal, add `~/.local/bin` to your `PATH`. `make uninstall` takes them away again.

On Debian, `make deb` builds the package instead, in `target/deb`.

!!! tip "A smaller build"
    Diagrams need Mermaid, which is 1.7 MB of the program's 7.5 MB. To leave it out, build with `cargo build --release --no-default-features`; the program is then `target/release/crowmd`, and `mermaid` blocks stay code blocks.

## Open a file

```sh
crowmd notes.md
```

Or press ++ctrl+o++, drop a file on the window, or choose CrowMD under *Open With* in Files. The first time you open CrowMD it shows a short welcome guide; after that it opens the files you had open.

A new document has no name until you save it with ++ctrl+s++. CrowMD suggests its first heading as the file name.

## First five minutes

1. **Type some Markdown.** In Write mode the marks hide as soon as your cursor leaves the line.
2. **Try the four views** with ++ctrl+1++ to ++ctrl+4++: [Write, Source, Split and Preview](write.md).
3. **Press ++f9++** for the outline of your document and the other notes in its folder.
4. **Open Preferences** with ++ctrl+comma++ to pick a [color scheme](look.md), your fonts, or [vim motions](vim.md).

## Where things are kept

| What | Where |
| --- | --- |
| Your preferences | `~/.config/crowmd/settings.json` |
| Unpacked MathJax and Mermaid | `~/.cache/crowmd` (safe to delete) |
| Your documents | Wherever you save them, as plain Markdown |
