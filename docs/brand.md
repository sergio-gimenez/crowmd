# Brand guidelines

CrowMD should look like what it is: a quiet, quick editor. These rules cover the name, the tagline, the logo, colors, type, voice and screenshots, for the app, this site, the README and anything else that talks about CrowMD.

## Name and tagline

**CrowMD** is one word: a crow, and Markdown's own file extension. Capital C, M and D. Not CROWMD, Crowmd or Crow MD; `crowmd` in lower case is only the command. It was called Lucent up to version 0.1.1.

The tagline is **An extremely simple, fast, lightweight and beautiful Markdown editor.** Use it whole, with its full stop. When there is room for one more line, add: *For GNOME, with LaTeX, Mermaid and vim motions.*

The app ID is `com.sergiogimenez.CrowMD` and the website is [crowmd.sergiogimenez.com](https://crowmd.sergiogimenez.com).

## Logo

<div class="cm-logo-row" markdown>
<img src="assets/logo.svg" alt="The CrowMD logo" width="128" height="128">
<img src="assets/logo.svg" alt="" width="64" height="64">
<img src="assets/logo.svg" alt="" width="32" height="32">
<img src="assets/logo.svg" alt="" width="16" height="16">
</div>

The logo is a crow in profile on a pale tile in GNOME's icon style, looking right, the way text runs. The `#` on its chest is Markdown's heading mark.

- Use the SVG in [`data/com.sergiogimenez.CrowMD.svg`](https://github.com/sergio-gimenez/crowmd/blob/main/data/com.sergiogimenez.CrowMD.svg). Don't redraw, recolor, rotate or add effects to it.
- Leave clear space around it of at least a fifth of its width.
- The smallest size is 16 px. Below 32 px the `#` blurs, but the crow still reads.
- It works on light and dark backgrounds as it is, so there is no separate dark version.

## Colors

The palette comes from the logo: a navy crow against a pale sky, with blue light on its feathers.

<div class="cm-swatches" markdown>

<div class="cm-swatch" style="--swatch:#0c1322"><strong>Night</strong><code>#0c1322</code><span>Dark backgrounds</span></div>
<div class="cm-swatch" style="--swatch:#1e2b47"><strong>Ink</strong><code>#1e2b47</code><span>Text on light; the crow</span></div>
<div class="cm-swatch" style="--swatch:#4a6fa8"><strong>Slate</strong><code>#4a6fa8</code><span>Quiet accents and borders; the beak</span></div>
<div class="cm-swatch" style="--swatch:#eef2fb"><strong>Frost</strong><code>#eef2fb</code><span>Light backgrounds; the sky</span></div>
<div class="cm-swatch" style="--swatch:#8aa8ff"><strong>Sheen</strong><code>#8aa8ff</code><span>Links and the main action, on dark</span></div>
<div class="cm-swatch" style="--swatch:#3a5bd0"><strong>Deep Sheen</strong><code>#3a5bd0</code><span>Links and the main action, on light</span></div>

</div>

Sheen is for one thing per view: the main action, the current item, or the link. Everything else is Ink on Frost, or white on Night. Backgrounds are solid: no gradients or glows behind the page.

## Type

| Use | Typeface | Weight |
| --- | --- | --- |
| Headings | Newsreader | 500 |
| Text and interface | Inter | 400, 600 for emphasis |
| Markdown, code and commands | JetBrains Mono | 400 |

Newsreader is the serif CrowMD's preview asks for first, so headings on the web read like the page you are writing. Inter is CrowMD's default writing font. In the app the interface takes your desktop's font (Adwaita Sans or Cantarell on GNOME); Inter stands in for it on the web.

## Voice

- Plain and short. Say what it does, then show it.
- Show the page: a screenshot or a snippet beats a paragraph about it.
- Credit what it stands on: GTK, libadwaita, GtkSourceView, WebKitGTK, MathJax and Mermaid.
- The crow is the one flourish. Everything around it stays quiet, and the writing doesn't make bird jokes.

## Screenshots

- Show real documents captured from the app, never mock-ups. `make shots` takes every screenshot on this site from [`tools/shots/notes`](https://github.com/sergio-gimenez/crowmd/tree/main/tools/shots/notes).
- Offer both GNOME styles where you can: dark and light.
- Round the corners to libadwaita's 15 px and add a soft shadow; [`tools/shots/frame.py`](https://github.com/sergio-gimenez/crowmd/blob/main/tools/shots/frame.py) does both.
- Leave the window on the plain page. Its shadow is the only effect it needs.
