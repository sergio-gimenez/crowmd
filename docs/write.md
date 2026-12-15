# Write, split and preview

A document has four views. Switch with the buttons in the header bar or the keyboard. Lucent opens in the one you used last, or in Write if that was Preview.

| View | Keys | What you see |
| --- | --- | --- |
| Write | ++ctrl+1++ | The page itself, in the editor |
| Source | ++ctrl+2++ | Every character, in your code font |
| Split | ++ctrl+3++ | The source beside the rendered page |
| Preview | ++ctrl+4++ | The rendered page alone, for reading |

## Write

![Lucent in Write mode: a note with math, a callout and a flowchart](assets/readme-dark.webp#only-dark)
![Lucent in Write mode: a note with math, a callout and a flowchart](assets/readme-light.webp#only-light)

`**bold**` reads as **bold** and `# Title` as a title. Put the cursor on a line and its marks come back, so you always edit the real Markdown.

- **Math and diagrams** are drawn in place. [More about them](math.md).
- **Images** on your disk show under their line. Web images show in Split and Preview.
- **Checkboxes** tick with a click.
- **Links** open with ++ctrl++ and a click: web links in your browser, links to other Markdown files in Lucent.

Tables keep their source form in Write mode. Split and Preview show them laid out.

## Split

![Split view: the Markdown source on the left, the rendered page on the right](assets/split-dark.webp#only-dark)
![Split view: the Markdown source on the left, the rendered page on the right](assets/split-light.webp#only-light)

The two sides scroll together. Double-click anything on the page to jump to its line in the source. To scroll them apart, turn off *Scroll panes together* in Preferences.

## Preview

![Preview: the page alone, set in a serif for reading](assets/preview.webp)

The page is set in a serif for reading; Preferences has a sans too. Checkboxes work here as well, and ticking one changes the source. ++ctrl+p++ prints the page or saves it as a PDF, from any view.

## Find your way

![The sidebar, with the document's outline beside the page](assets/sidebar.webp)

++f9++ opens the sidebar. *Outline* lists the headings, and *Files* the other notes in the same folder. Click one to go there.

++ctrl+f++ finds text and ++ctrl+h++ replaces it.

## Saving

++ctrl+s++ saves. Turn on *Save automatically* in Preferences and Lucent saves a moment after you stop typing, once the file has a name.

When another program changes the open file, Lucent reloads it. If you have unsaved changes, it asks first.

## What Markdown it reads

GitHub's Markdown, and a little more:

| Write | Get |
| --- | --- |
| `- [ ] task` | A checkbox |
| `~~gone~~` | Struck-through text |
| `[^1]` and `[^1]: note` | A footnote |
| `> [!NOTE]`, `TIP`, `IMPORTANT`, `WARNING`, `CAUTION` | A colored callout |
| `$x^2$` and `$$x^2$$` | [Math](math.md) |
| ```` ```mermaid ```` | [A diagram](math.md#diagrams) |
| ```` ```rust ````, and many other languages | Highlighted code |
| `:tada:` | An emoji, in Split and Preview |
| `==marked==` | Highlighted text, in Split and Preview |
| `---` around YAML at the top | Front matter, left out of the page |
