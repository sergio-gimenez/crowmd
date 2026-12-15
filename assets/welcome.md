# Welcome to Lucent

Lucent is a Markdown editor made of glass. You write on the left, the page
renders on the right, and the desktop shows through both. This guide is a
normal document: edit it, break it, then close it without saving.

## Four ways to look at a page

Switch with the buttons in the header bar or with **Ctrl+1** to **Ctrl+4**.

- **Write** hides the Markdown marks until your cursor reaches them, so
  `**bold**` reads as **bold** and `# Title` reads as a title.
- **Source** shows every character, in your code font.
- **Split** puts the source next to the rendered page. Both sides scroll
  together; double-click the page to jump to that line in the source.
- **Preview** is the rendered page alone, for reading.

> [!TIP]
> Turn on vim motions in Preferences, or in the main menu. `:w` saves,
> `:q` closes the window and `:wq` does both.

## Math

Inline math sits in the sentence: the identity $e^{i\pi} + 1 = 0$ ties five
constants together. Display math gets its own line; click it to edit the TeX:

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

Code blocks are highlighted in both panes. Pick the colors in
**Preferences → Color scheme**; the whole window takes the scheme's tint.

```rust
fn main() {
    let words = ["glass", "ink", "light"];
    for (i, w) in words.iter().enumerate() {
        println!("{i}: {w}");
    }
}
```

```python
def fib(n: int) -> list[int]:
    a, b = 0, 1
    out = []
    for _ in range(n):
        out.append(a)
        a, b = b, a + b
    return out
```

## Lists, tables and the rest

- [x] Open this guide
- [ ] Try each view
- [ ] Pick a color scheme

| Shortcut       | Action               |
| -------------- | -------------------- |
| Ctrl+S         | Save                 |
| Ctrl+F         | Find and replace     |
| Ctrl+B, Ctrl+I | Bold, italic         |
| Ctrl+K         | Insert a link        |
| F9             | Show the outline     |

Click a checkbox in Write mode or in the preview to tick it.[^ticks]

---

Open a file with **Ctrl+O**, or drop one on the window.

[^ticks]: Ticking a box in the preview edits the source, so the change is saved with the file.
