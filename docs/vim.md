# Vim motions

Vim motions are off until you want them. Turn them on in **Preferences → Editor**, or with *Vim Motions* in the main menu. They work in every view where you can type.

![Source view with vim motions on, and the vim command line in the status bar](assets/vim.webp)

The corner of the window shows the mode you are in, and the command as you type it.

## What works

The keys come from GtkSourceView's vim emulation, the one GNOME Text Editor uses. It has normal, insert, replace, visual and visual line modes, with counts, text objects, registers and marks.

| Keys | Action |
| --- | --- |
| `dd`, `yy`, `p` | Delete, copy and paste lines |
| `ciw` | Change the word under the cursor |
| `V` | Select whole lines |
| `.` | Repeat the last change |
| `u`, ++ctrl+r++ | Undo, redo |
| `/word` | Search |
| `ma`, then `` `a `` | Set a mark, then go back to it |
| `:%s/old/new/g` | Replace everywhere |
| `:12` | Go to line 12 |

And these are CrowMD's:

| Command | Action |
| --- | --- |
| `:w` | Save |
| `:w name.md` | Save under another name |
| `:q` | Close the tab; asks about unsaved changes |
| `:q!` | Close without saving |
| `:wq`, `:x` | Save and close |
| `:qa` | Close the window |
| `:e name.md`, `:tabe name.md` | Open a file in a tab |
| `:tabnew` | Open an empty tab |
| `gt`, `gT` | Next or previous tab |

## The clipboard

As in vim, `y` and `p` stay inside CrowMD. For the system clipboard, put `"+` first: `"+y` copies and `"+p` pastes text. ++ctrl+shift+v++ pastes text and [images](write.md#images), in normal and insert mode.

## Wrapped lines

A paragraph is often one long line in the file, wrapped over several on screen. The arrow keys move by what you see, one wrapped line at a time. `j` and `k` move by lines in the file, as in vim, and so do arrows with a count: ++3++ then ++down++ goes three lines of the file down.

++home++ and ++end++ go to the start and end of the wrapped line too, while `0` and `$` go to the ends of the line in the file. To have ++home++ and ++end++ do the same as `0` and `$`, turn off *Home and End follow wrapped lines* in **Preferences → Editor**.

## Backspace and Delete

In normal mode ++backspace++ moves one character left without deleting anything, as in vim. ++delete++ deletes the character under the cursor, like `x`. In insert mode both delete as usual.
