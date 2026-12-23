# Write, split and preview

A document has four views. Switch with the buttons in the header bar or the keyboard. CrowMD opens in the one you used last, or in Write if that was Preview.

| View | Keys | What you see |
| --- | --- | --- |
| Write | ++ctrl+1++ | The page itself, in the editor |
| Source | ++ctrl+2++ | Every character, in your code font |
| Split | ++ctrl+3++ | The source beside the rendered page |
| Preview | ++ctrl+4++ | The rendered page alone, for reading |

## Write

![CrowMD in Write mode: a note with math, a callout and a flowchart](assets/hero-dark.webp#only-dark)
![CrowMD in Write mode: a note with math, a callout and a flowchart](assets/hero-light.webp#only-light)

`**bold**` reads as **bold** and `# Title` as a title. Put the cursor on a line and its marks come back, so you always edit the real Markdown.

- **Math and diagrams** are drawn in place. [More about them](math.md).
- **Images** on your disk show in place. Web images show in Split and Preview. [Adding images](#images).
- **Checkboxes** tick with a click.
- **Links** open with ++ctrl++ and a click: web links in your browser, links to other Markdown files in CrowMD.

Tables keep their source form in Write mode. Split and Preview show them laid out.

## Split

![Split view: the Markdown source on the left, the rendered page on the right](assets/split-dark.webp#only-dark)
![Split view: the Markdown source on the left, the rendered page on the right](assets/split-light.webp#only-light)

The two sides scroll together. Double-click anything on the page to jump to its line in the source. To scroll them apart, turn off *Scroll panes together* in Preferences.

## Preview

![Preview: the page alone, set in a serif for reading](assets/preview.webp)

The page is set in a serif for reading; Preferences has a sans too. Checkboxes work here as well, and ticking one changes the source. ++ctrl+p++ prints the page or saves it as a PDF, from any view.

## Images

Paste a screenshot with ++ctrl+v++, or drop an image file where you want it. CrowMD puts it in an `assets` folder next to the note and links it:

```markdown
![shot](assets/shot.png)
```

- The link is relative, so the note and its `assets` folder can move together.
- An image already in the note's folder, or in one inside it, is linked where it is.
- Nothing is overwritten: a second `shot.png` becomes `shot-2.png`.
- Removing the link leaves the file, since another note may use it.

A new note has no folder yet, so CrowMD asks you to save it first.

## Find your way

![The sidebar, with the document's outline beside the page](assets/sidebar.webp)

++f9++ opens the sidebar. *Outline* lists the headings, and *Files* the other notes in the same folder. Click one to go there.

++ctrl+f++ finds text and ++ctrl+h++ replaces it. Find looks for the words as you read them:

- Case and accents don't matter: `cancion` finds *Canción*.
- Markdown marks between words don't get in the way: `con negrita` finds `con **negrita**`, and `Precio 10` finds the table row `| Precio | 10 € |`.
- A phrase is found across a line break in the file.

A mark you type in the search, such as the `#` in `C#`, is matched as it is. In Preview, the search runs on the page as shown.

## Zen mode

++f11++ fills the screen with the text and nothing else: no header, tabs, sidebar or word count. Split turns into Write while you are there. ++f11++ or ++esc++ brings everything back as it was. With Vim motions on, ++esc++ stays with Vim, so use ++f11++.

## Tabs

Each file opens in its own tab, and ++ctrl+t++ starts an empty one. The tab bar shows up with the second tab. A file that is already open isn't opened twice: CrowMD takes you to its tab.

Every tab keeps its own cursor, scroll position and undo history. The view is the same for all of them. Drag a tab out of the bar to give it a window of its own, or onto another window to move it there.

When you open CrowMD again, the files you had open come back.

## Saving

++ctrl+s++ saves. Turn on *Save automatically* in Preferences and CrowMD saves a moment after you stop typing, once the file has a name.

## Editing alongside an agent

You can keep a note open while another program, such as a coding agent, edits the same file. Nothing either of you writes is lost:

- What the other program changes shows up in the note straight away, and the changed lines light up for a moment. Your cursor and scroll position stay where they were, and ++ctrl+z++ undoes the change.
- If you have unsaved changes in other lines, CrowMD merges both. Saving writes the merged note.
- If you both changed the same lines, a bar at the top says so, and saving waits. Click *Resolve…* to keep your version or take the other one. Taking theirs can be undone with ++ctrl+z++.

Saving never writes over changes CrowMD hasn't seen: it reads the file first and merges what is new.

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
