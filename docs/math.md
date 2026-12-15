# Math and diagrams

## Math

Write LaTeX between dollar signs. One pair keeps the formula in the sentence, two pairs give it a line of its own:

```markdown
The node is busy a fraction $\rho = \lambda / \mu$ of the time.

$$
W = \frac{1}{\mu - \lambda}
$$
```

In Write mode the formula takes the place of its source. Put the cursor on its line, or click a formula on its own line, and the LaTeX comes back for editing.

[MathJax](https://www.mathjax.org) does the typesetting, in the editor and in the preview, so a formula looks the same in both. The editor draws its outlines as vector shapes: they stay sharp at any zoom, take your scheme's text color and grow with the heading they are in.

If MathJax can't read a formula, Write mode leaves its source as it is. A formula inside a table stays as source in Write mode too, and shows typeset in Split and Preview.

!!! note
    A dollar sign can be just a dollar sign. `\$5` is always five dollars.

## Diagrams

Fence a block as `mermaid` and it becomes a diagram, in the colors of your scheme:

````markdown
```mermaid
flowchart LR
    UE([Phone]) -->|radio| RAN[Cell]
    RAN --> UPF{{Edge UPF}}
```
````

Click the diagram in Write mode to edit its source. [Mermaid's documentation](https://mermaid.js.org/intro/) covers every kind it draws: flowcharts, sequence diagrams, state machines, timelines and more.

In Split and Preview, a diagram much wider than the page scrolls sideways, so its labels stay readable.

## Offline

MathJax and Mermaid are part of the program. Math and diagrams need no network.
