---
title: Lucent
description: An extremely simple, fast, lightweight and beautiful Markdown editor. For GNOME, with LaTeX, Mermaid and vim motions.
hide:
  - navigation
  - toc
---

<div class="lc-hero" markdown>

<img src="assets/logo.svg" alt="" class="lc-hero__logo" width="96" height="96">

# Lucent { .lc-hero__title }

<p class="lc-hero__tagline">An extremely simple, fast, lightweight and beautiful Markdown editor.</p>

<p class="lc-hero__lede">For GNOME, with LaTeX, Mermaid and vim motions. The Markdown marks step aside while you write, math and diagrams are drawn in place, and your desktop shows through the window.</p>

<p class="lc-hero__actions" markdown>
[Get started](start.md){ .md-button .md-button--primary }
[View on GitHub](https://github.com/sergio-gimenez/lucent){ .md-button }
</p>

<figure class="lc-hero__window" markdown>
<div class="lc-lights" aria-hidden="true"><i></i><i></i><i></i><i></i></div>

![Lucent in Write mode: a note with inline and display math, a callout and a flowchart, its window translucent over the page](assets/hero-dark.webp#only-dark){ width="1302" height="1082" }
![Lucent in Write mode: a note with inline and display math, a callout and a flowchart, its window translucent over the page](assets/hero-light.webp#only-light){ width="1302" height="1082" }
</figure>

</div>

## What you get

<div class="grid cards lc-features" markdown>

-   :lucide-pen-line: **Write what you read**

    ---

    In Write mode `**bold**` reads as **bold** and `# Title` as a title. The marks come back on the line your cursor is on, so you can still edit them.

-   :lucide-sigma: **Math, drawn**

    ---

    LaTeX between `$…$` and `$$…$$` is typeset by MathJax and drawn as vector shapes inside the editor, sharp at any zoom.

-   :lucide-workflow: **Diagrams in place**

    ---

    A fenced `mermaid` block becomes a flowchart, sequence or state diagram, in the colors of your scheme. Click it to edit the source.

-   :lucide-columns-2: **Four views**

    ---

    Write, Source, Split and Preview, one keystroke apart. In Split the two panes scroll together, and a double-click on the page finds its line.

-   :lucide-palette: **Glass, six ways**

    ---

    The window is translucent. Six color schemes, each in light and dark, tint the glass and color the code: Adwaita, Catppuccin, Rosé Pine, Tokyo Night, Gruvbox and Solarized.

-   :lucide-keyboard: **Vim motions, if you want them**

    ---

    Normal, insert, visual and replace modes, counts and operators. `:w` saves and `:q` closes. Off by default.

</div>

## Four ways to look at a page

=== "Split"

    ![Split view: the Markdown source on the left, the rendered page on the right](assets/split-dark.webp#only-dark)
    ![Split view: the Markdown source on the left, the rendered page on the right](assets/split-light.webp#only-light)

=== "Write"

    ![Write view: headings, math and a diagram rendered in the editor itself](assets/readme-dark.webp#only-dark)
    ![Write view: headings, math and a diagram rendered in the editor itself](assets/readme-light.webp#only-light)

=== "Preview"

    ![Preview: the page alone, set in a serif for reading](assets/preview.webp)

=== "Source"

    ![Source view with vim motions on: every character in the code font, and the vim command line in the status bar](assets/vim.webp)

[Take the tour](write.md){ .md-button }

## Six color schemes

<div class="lc-schemes" markdown>

<figure markdown>![Adwaita](assets/schemes/adwaita.webp)<figcaption>Adwaita</figcaption></figure>
<figure markdown>![Catppuccin](assets/schemes/catppuccin.webp)<figcaption>Catppuccin</figcaption></figure>
<figure markdown>![Rosé Pine](assets/schemes/rose-pine.webp)<figcaption>Rosé Pine</figcaption></figure>
<figure markdown>![Tokyo Night](assets/schemes/tokyo-night.webp)<figcaption>Tokyo Night</figcaption></figure>
<figure markdown>![Gruvbox](assets/schemes/gruvbox.webp)<figcaption>Gruvbox</figcaption></figure>
<figure markdown>![Solarized](assets/schemes/solarized.webp)<figcaption>Solarized</figcaption></figure>

</div>

Each one comes in light and dark and follows your GNOME style. [Glass and color schemes](look.md) shows how to tune the glass.

## Small and quick

Lucent is one 7.5 MB program, or 5.8 MB without diagrams. It draws with your system's GTK and WebKitGTK instead of shipping a browser of its own, and as you type it restyles only the lines you changed, so a long document stays as responsive as a short one.

```sh
git clone https://github.com/sergio-gimenez/lucent.git
cd lucent
make install
```

[Get started](start.md){ .md-button .md-button--primary }
