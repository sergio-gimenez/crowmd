# Develop

CrowMD is written in Rust, on GTK 4, libadwaita, GtkSourceView and WebKitGTK. [Get started](start.md#build-it-yourself) lists what to install first.

```sh
make run FILE=notes.md   # build and open a file
make test                # unit tests
make docs                # build this site into public/
make docs-serve          # preview this site while you edit it
make shots               # retake every screenshot
make deb                 # Debian package, in target/deb
```

## How it fits together

| File | What it does |
| --- | --- |
| `src/window.rs` | The window: tabs, views, sidebar, search, opening and saving |
| `src/tab.rs` | One open document, its file and its state |
| `src/editor.rs` | The editor: styling, hidden marks, vim, formatting |
| `src/images.rs` | Stores pasted and dropped images |
| `src/view.rs` | Draws math, diagrams, images and code blocks behind the text |
| `src/markdown.rs` | Parses Markdown for the editor, and makes the preview's HTML |
| `src/render.rs` | A hidden web view that runs MathJax and Mermaid for Write mode |
| `src/vector.rs` | Turns MathJax's SVG into GTK paths |
| `src/preview.rs` | The preview, with its page in `assets/web` |
| `src/palette.rs` | The six color schemes |
| `src/theme.rs` | The styles made from a scheme |

When you type, the editor parses the whole document, which is quick, and compares the result with the last one. Only the lines that changed get new styling, which is the slow part.

`build.rs` compresses MathJax and Mermaid into the program. They unpack once, into `~/.cache/crowmd`.

## Drive it with a script

Debug builds read a list of steps from `CROWMD_SCRIPT`, so you can test the window without touching it:

```sh
CROWMD_SCRIPT="sleep 1500; open $PWD/README.md; sleep 2000; action win.mode-3; \
  sleep 1500; shot /tmp/split.png; quit" cargo run
```

| Step | What it does |
| --- | --- |
| `sleep MS` | Wait |
| `open PATH`, `type TEXT`, `erase N` | Open a file, type at the cursor, delete before it |
| `goto LINE`, `scroll LINE` | Move the cursor or the view; lines count from 0 |
| `action NAME` | Run an action, such as `win.bold` or `app.preferences` |
| `key KEYS` | Press real keys, with `xdotool` |
| `palette ID`, `style NAME`, `vim on` | Change a setting |
| `size WxH` | Resize the window |
| `shot PATH` | Save a PNG of the window |
| `tabs LABEL` | List the open tabs |
| `wait N`, `wait NAME` | Wait until N tabs are open, or that document is on show |
| `detach`, `attach` | Move the current tab to a new window, or back to the first |
| `find TEXT` | Search, and print the number of matches |
| `verify` | Check the styling against a full restyle |
| `js CODE` | Run JavaScript in the preview |
| `quit` | Close without saving |

`tools/shots/shots.sh` uses it to take every screenshot on this site, on a virtual display. Run your own scripts under `dbus-run-session` if you have CrowMD open, or they go to that window.

`CROWMD_TIMING=1` prints how long each restyle takes.

## Release

1. Raise the version in `Cargo.toml`, and add it to `data/com.sergiogimenez.CrowMD.metainfo.xml`.
2. Run `make deb` on Debian 13.
3. Publish `crowmd_amd64.deb` and `crowmd_amd64.deb.sha256` from `target/deb` in a GitHub release. The [installer](install.sh) always takes them from the latest one.

## This site

The pages are Markdown in `docs/`, built with [Zensical](https://zensical.org). A push to `main` that changes them publishes the site. Follow the [brand guidelines](brand.md) for anything you add.
