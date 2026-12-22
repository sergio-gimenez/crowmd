# CrowMD for Android

The Android version of [CrowMD](../README.md), made for tablets first. It also fits phones. It has the same views, color schemes, math, diagrams and vim motions as the desktop app, and it opens the same files.

It is not published yet: build it from here.

## Build

It needs JDK 21, the Android SDK (platform 36) and Node 22 or newer.

```sh
cd android
./gradlew :app:installDebug     # build and install on the connected device
./gradlew check                 # unit tests of both halves, and lint
./gradlew :app:assembleRelease  # the small one, for release
```

The debug version installs next to a release version, as `com.sergiogimenez.crowmd.debug`.

The release APK is unsigned unless these are set: `ANDROID_KEYSTORE_PATH`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD`.

On the device it needs Android 8 and Android System WebView 111 or newer. With an older WebView it says so instead of opening.

### Releases

Tag them `android-v0.1.0`, and publish them with `gh release create --latest=false`. The desktop app's `install.sh` downloads its package from the latest release, so that one always has to be a desktop release.

## How it fits together

Kotlin has the window and the files. The text lives in one web page: [CodeMirror](https://codemirror.net) to edit, and the desktop app's own preview to read.

```mermaid
flowchart LR
    subgraph repo["Desktop app, in this repository"]
        Assets["assets/web<br>preview, MathJax, Mermaid"]
        Palette["src/palette.rs"]
    end
    subgraph kotlin["app/ (Kotlin, Compose)"]
        Window["Window, Sidebar,<br>Preferences"]
        Notes["Notes<br>tabs, saving, drafts"]
        Page["Page"]
    end
    subgraph web["web/ (JavaScript, in a WebView)"]
        Editor["Editor<br>CodeMirror"]
        Preview["Preview<br>iframe"]
    end
    Files[("Files and folders<br>Storage Access Framework")]

    Assets -- "copied at build" --> Preview
    Palette -- "palettes.json at build" --> Window
    Window -- "open, close, save" --> Notes
    Notes -- "read, write" --> Files
    Notes -- "text to show" --> Page
    Page -- "crow.show(), crow.run()…" --> Editor
    Editor -- "text, cursor, outline" --> Page
    Editor -- "HTML with line numbers" --> Preview
    Page -- "/doc/… pictures" --> Preview
```

| File | What it does |
| --- | --- |
| `app/…/MainActivity.kt` | Intents, pickers, shortcuts, sharing, printing |
| `app/…/Window.kt`, `Sidebar.kt`, `Preferences.kt` | What is around the text |
| `app/…/Notes.kt` | Tabs, saving, drafts, and changes made by other apps |
| `app/…/Folder.kt`, `Paths.kt` | The open folder, links and picture paths |
| `app/…/Page.kt` | The WebView, and the messages to and from it |
| `web/src/main.js` | The page: tabs, views, scrolling, messages |
| `web/src/rich.js`, `drawing.js` | Write mode: hidden marks, math and diagrams in place |
| `web/src/syntax.js`, `html.js` | Markdown for the editor, and for the preview |
| `web/build.mjs` | Bundles the page, and takes what it shares with the desktop app |

A change to `assets/web` or to the schemes in `src/palette.rs` reaches this app with its next build.

## Good to know

- Android gives access to one file or one folder at a time. Pictures next to a note, and links to other notes, need its folder open in the sidebar.
- Pictures you add go to `assets/` next to the note, as on the desktop.
- Unsaved notes are kept as drafts inside the app, and come back after a restart.

## Credits

[CodeMirror](https://codemirror.net), [codemirror-vim](https://github.com/replit/codemirror-vim) and [markdown-it](https://github.com/markdown-it/markdown-it) (MIT), [Lucide](https://lucide.dev) icons (ISC), and the typefaces [Inter](https://rsms.me/inter/), [Newsreader](https://github.com/productiontype/Newsreader) and [JetBrains Mono](https://www.jetbrains.com/lp/mono/) (OFL 1.1), besides [MathJax and Mermaid](../README.md#credits). Their licenses are in the APK, in `assets/web/licenses.txt` and `assets/web/fonts`.
