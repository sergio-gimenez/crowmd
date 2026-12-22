# Welcome to CrowMD

An extremely simple, fast, lightweight and beautiful Markdown editor. This guide is a normal note: edit it, break it, then close it.

## Ways to look at a page

Switch with the buttons at the top.

- **Write** hides the Markdown marks until your cursor reaches them, so `**bold**` reads as **bold** and `# Title` reads as a title.
- **Source** shows every character, in a code font.
- **Split**, on a tablet, puts the source next to the page. Both sides scroll together, and the bar between them moves.
- **Preview** is the page alone, for reading.

> [!TIP]
> Open the folder where you keep your notes, from the sidebar. Pictures show from then on, and links lead from one note to the next.

## Math

Inline math sits in the sentence: the identity $e^{i\pi} + 1 = 0$ ties five constants together. Display math gets its own line; tap it to edit the TeX:

$$
\int_{-\infty}^{\infty} e^{-x^2}\,dx = \sqrt{\pi}
\qquad
\nabla \cdot \mathbf{E} = \frac{\rho}{\varepsilon_0}
$$

## Diagrams

Fenced blocks tagged `mermaid` become diagrams, here and in the preview.

```mermaid
flowchart LR
    Draft([Draft]) --> Edit{Ready?}
    Edit -- not yet --> Draft
    Edit -- yes --> Publish([Publish])
```

## Code

```rust
fn main() {
    let words = ["feather", "ink", "paper"];
    for (i, w) in words.iter().enumerate() {
        println!("{i}: {w}");
    }
}
```

## Lists, tables and the rest

- [x] Open this guide
- [ ] Try each view
- [ ] Pick a color scheme in Preferences

| With a keyboard | Action           |
| --------------- | ---------------- |
| Ctrl+1 to 4     | Change the view  |
| Ctrl+F          | Find and replace |
| Ctrl+B, Ctrl+I  | Bold, italic     |
| F9              | Show the outline |

Tap a checkbox here or in the preview to tick it.[^ticks]

[^ticks]: Ticking a box in the preview edits the source, so the change is saved with the file.
