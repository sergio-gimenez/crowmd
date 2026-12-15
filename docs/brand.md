# Brand guidelines

Lucent should look like what it is: a quiet, quick editor whose window is glass. These rules cover the name, the tagline, the logo, colors, type, voice and screenshots, for the app, this site, the README and anything else that talks about Lucent.

## Name and tagline

**Lucent** is one word with a capital L. Not LUCENT or lucent in prose; `lucent` is only the command.

The tagline is **An extremely simple, fast, lightweight and beautiful Markdown editor.** Use it whole, with its full stop. When there is room for one more line, add: *For GNOME, with LaTeX, Mermaid and vim motions.*

The app ID is `com.sergiogimenez.Lucent` and the website is [lucent.sergiogimenez.com](https://lucent.sergiogimenez.com).

## Logo

<div class="lc-logo-row" markdown>
<img src="../assets/logo.svg" alt="The Lucent logo" width="128" height="128">
<img src="../assets/logo.svg" alt="" width="64" height="64">
<img src="../assets/logo.svg" alt="" width="32" height="32">
<img src="../assets/logo.svg" alt="" width="16" height="16">
</div>

The logo is a navy tile in GNOME's icon style with two sheets of glass over it. The back sheet is faint; the front one is frosted, with a `#` and three lines of text on it.

- Use the SVG in [`data/com.sergiogimenez.Lucent.svg`](https://github.com/sergio-gimenez/lucent/blob/main/data/com.sergiogimenez.Lucent.svg). Don't redraw, recolor, rotate or add effects to it.
- Leave clear space around it of at least a fifth of its width.
- The smallest size is 16 px. Below 32 px the lines on the front sheet drop out, but the shape still reads.
- It works on light and dark backgrounds as it is, so there is no separate dark version.

## Colors

The palette comes from the logo: a navy tile under sheets of glass, lit from behind.

<div class="lc-swatches" markdown>

<div class="lc-swatch" style="--swatch:#0c1322"><strong>Night</strong><code>#0c1322</code><span>Dark backgrounds</span></div>
<div class="lc-swatch" style="--swatch:#1e2b47"><strong>Ink</strong><code>#1e2b47</code><span>Text on light; the logo's tile</span></div>
<div class="lc-swatch" style="--swatch:#4a6fa8"><strong>Slate</strong><code>#4a6fa8</code><span>Quiet accents and borders</span></div>
<div class="lc-swatch" style="--swatch:#eef2fb"><strong>Frost</strong><code>#eef2fb</code><span>Light backgrounds</span></div>
<div class="lc-swatch" style="--swatch:#8aa8ff"><strong>Lumen</strong><code>#8aa8ff</code><span>Links and the main action, on dark</span></div>
<div class="lc-swatch" style="--swatch:#3a5bd0"><strong>Deep Lumen</strong><code>#3a5bd0</code><span>Links and the main action, on light</span></div>
<div class="lc-swatch" style="--swatch:linear-gradient(90deg,#3d63e0 0 25%,#7b4fd6 25% 50%,#1f9e9a 50% 75%,#d0628f 75%)"><strong>The four lights</strong><code>#3d63e0 #7b4fd6 #1f9e9a #d0628f</code><span>Backdrops, behind glass only</span></div>
<div class="lc-swatch" style="--swatch:rgba(255,255,255,0.14)"><strong>Glass</strong><code>white at 14%</code><span>Cards and buttons over a backdrop</span></div>

</div>

Lumen is for one thing per view: the main action, the current item, or the link. Everything else is Ink on Frost, or white on Night. The four lights only ever sit behind glass, never directly under text.

## Type

| Use | Typeface | Weight |
| --- | --- | --- |
| Headings | Newsreader | 500 |
| Text and interface | Inter | 400, 600 for emphasis |
| Markdown, code and commands | JetBrains Mono | 400 |

Newsreader is the serif Lucent's preview asks for first, so headings on the web read like the page you are writing. Inter is Lucent's default writing font. In the app the interface takes your desktop's font (Adwaita Sans or Cantarell on GNOME); Inter stands in for it on the web.

## Voice

- Plain and short. Say what it does, then show it.
- Show the page: a screenshot or a snippet beats a paragraph about it.
- Credit what it stands on: GTK, libadwaita, GtkSourceView, WebKitGTK, MathJax and Mermaid.
- Glass is the one flourish. Everything around it stays quiet.

## Screenshots

- Show real documents captured from the app, never mock-ups. `make shots` takes every screenshot on this site from [`tools/shots/notes`](https://github.com/sergio-gimenez/lucent/tree/main/tools/shots/notes).
- Offer both GNOME styles where you can: dark and light.
- Round the corners to libadwaita's 15 px and add a soft shadow; [`tools/shots/frame.py`](https://github.com/sergio-gimenez/lucent/blob/main/tools/shots/frame.py) does both.
- On this site the window keeps its translucency over the page's own backdrop, so the page shows through it the way a desktop does. Everywhere else it sits on the same four lights.
