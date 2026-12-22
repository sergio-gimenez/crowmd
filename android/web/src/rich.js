// The look of the Markdown in the editor. In Write mode the marks step aside
// except on the lines the cursor is on, and math, diagrams and pictures are
// drawn in place. In Source mode the same text is only colored.
import { syntaxTree } from "@codemirror/language";
import { Facet, StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, WidgetType } from "@codemirror/view";
import { alertOf, drawnBlocks, frontMatterEnd, linkUrl, texOf } from "./analysis.js";
import { diagramTheme, drawDiagram, drawMath } from "./drawing.js";
import { toggleTask } from "./format.js";

/** Folder of the note, as a URL, for relative pictures. */
export const baseUrl = Facet.define({ combine: (v) => v[0] ?? null });

export const setFocused = StateEffect.define();
const redraw = StateEffect.define();

/** Marks show around the cursor only while the editor has the focus. */
const focused = StateField.define({
  create: () => false,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setFocused)) value = e.value;
    return value;
  },
  provide: () => EditorView.focusChangeEffect.of((_, on) => setFocused.of(on)),
});

function touched(state, from, to) {
  if (!state.field(focused, false)) return false;
  const a = state.doc.lineAt(from).from;
  const b = state.doc.lineAt(Math.min(to, state.doc.length)).to;
  return state.selection.ranges.some((r) => r.from <= b && r.to >= a);
}

// ───────────── widgets ─────────────

/** Puts the cursor in the source of what was tapped. */
function editAt(view, pos) {
  view.dispatch({ selection: { anchor: Math.min(pos, view.state.doc.length) }, scrollIntoView: true });
  view.focus();
}

class InlineMath extends WidgetType {
  constructor(tex) {
    super();
    this.tex = tex;
  }
  eq(o) {
    return o.tex === this.tex;
  }
  toDOM(view) {
    const el = document.createElement("span");
    el.className = "w-math";
    drawMath(el, this.tex, false, () => view.requestMeasure());
    el.addEventListener("click", () => editAt(view, view.posAtDOM(el) + 1));
    return el;
  }
  ignoreEvent() {
    return true;
  }
}

class Block extends WidgetType {
  constructor(block, extra) {
    super();
    this.block = block;
    this.extra = extra; // what else the drawing depends on
  }
  eq(o) {
    return o.block.kind === this.block.kind && o.block.src === this.block.src && o.extra === this.extra;
  }
  get estimatedHeight() {
    return { math: 80, mermaid: 240, image: 240 }[this.block.kind];
  }
  toDOM(view) {
    const { kind, src } = this.block;
    const el = document.createElement("div");
    el.className = `w-block w-${kind}`;
    const done = () => view.requestMeasure();
    if (kind === "math") {
      drawMath(el, src, true, done);
    } else if (kind === "mermaid") {
      const card = el.appendChild(document.createElement("div"));
      card.className = "mermaid-block";
      drawDiagram(card, src, done);
    } else {
      const img = el.appendChild(document.createElement("img"));
      img.decoding = "async";
      img.onload = done;
      img.onerror = () => {
        el.classList.add("missing");
        el.textContent = decodeURIComponentSafe(src);
        done();
      };
      img.src = resolve(src, this.extra);
    }
    el.addEventListener("click", () => {
      // The widget is reused while the text above it changes: look it up.
      const from = view.state.doc.lineAt(view.posAtDOM(el)).from;
      const now = drawnBlocks(view.state).find((b) => b.from <= from && b.to >= from);
      editAt(view, now ? now.edit : from);
    });
    return el;
  }
  ignoreEvent() {
    return true;
  }
}

class Checkbox extends WidgetType {
  constructor(checked) {
    super();
    this.checked = checked;
  }
  eq(o) {
    return o.checked === this.checked;
  }
  toDOM(view) {
    const el = document.createElement("span");
    el.className = "w-check" + (this.checked ? " on" : "");
    el.setAttribute("role", "checkbox");
    el.setAttribute("aria-checked", this.checked);
    // Before the editor sees it: a tick shouldn't bring up the keyboard.
    el.addEventListener("mousedown", (ev) => ev.preventDefault());
    el.addEventListener("click", (ev) => {
      ev.preventDefault();
      const line = view.state.doc.lineAt(view.posAtDOM(el)).number;
      const spec = toggleTask(view.state, line);
      if (spec) view.dispatch(spec);
    });
    return el;
  }
  ignoreEvent() {
    return true;
  }
}

class Label extends WidgetType {
  constructor(text) {
    super();
    this.text = text;
  }
  eq(o) {
    return o.text === this.text;
  }
  toDOM() {
    const el = document.createElement("span");
    el.className = "w-lang";
    el.textContent = this.text;
    return el;
  }
}

function decodeURIComponentSafe(s) {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
}

function resolve(src, base) {
  try {
    return new URL(src, base || location.href).href;
  } catch {
    return src;
  }
}

// ───────────── blocks drawn in place ─────────────

function blockDecorations(state, blocks) {
  const base = state.facet(baseUrl);
  const set = [];
  for (const b of blocks) {
    const widget = new Block(b, b.kind === "image" ? base : b.kind === "mermaid" ? diagramTheme() : null);
    // While its source is edited, the drawing stays below it.
    set.push(
      touched(state, b.from, b.to)
        ? Decoration.widget({ widget, block: true, side: 1 }).range(b.to)
        : Decoration.replace({ widget, block: true }).range(b.from, b.to)
    );
  }
  return Decoration.set(set, true);
}

const drawn = StateField.define({
  create(state) {
    const blocks = drawnBlocks(state);
    return { blocks, deco: blockDecorations(state, blocks) };
  },
  update(value, tr) {
    const tree = syntaxTree(tr.state) !== syntaxTree(tr.startState);
    const blocks = tr.docChanged || tree ? drawnBlocks(tr.state) : value.blocks;
    const same =
      blocks === value.blocks &&
      !tr.selection &&
      !tr.reconfigured &&
      !tr.effects.some((e) => e.is(setFocused) || e.is(redraw));
    return same ? value : { blocks, deco: blockDecorations(tr.state, blocks) };
  },
  provide: (f) => EditorView.decorations.from(f, (v) => v.deco),
});

/** Draw the diagrams again, in new colors. */
export const redrawAll = () => redraw.of(null);

// ───────────── text ─────────────

const cls = (() => {
  const cache = new Map();
  return (name) => {
    if (!cache.has(name)) cache.set(name, Decoration.mark({ class: name }));
    return cache.get(name);
  };
})();
const line = (() => {
  const cache = new Map();
  return (name) => {
    if (!cache.has(name)) cache.set(name, Decoration.line({ class: name }));
    return cache.get(name);
  };
})();
const hidden = Decoration.replace({});

/** Decorations of the ranges on screen. */
function decorate(view, rich) {
  const { state } = view;
  const { doc } = state;
  const out = [];
  const add = (deco, from, to) => {
    if (from < to) out.push(deco.range(from, to));
  };
  const front = frontMatterEnd(doc);
  const blocks = rich ? state.field(drawn).blocks : [];
  const drawnAt = (from) => blocks.some((b) => b.from <= from && b.to >= from);
  const hide = (from, to, active) => {
    if (rich && !active) add(hidden, from, to);
  };
  const eachLine = (from, to, f) => {
    const last = doc.lineAt(to).number;
    for (let n = doc.lineAt(from).number; n <= last; n++) f(doc.line(n), n);
  };
  /** Hides the marks that are children of `node`. */
  const hideMarks = (node, name, active) => {
    for (const m of node.getChildren(name)) hide(m.from, m.to, active);
  };
  const seen = new Set();

  for (const { from, to } of view.visibleRanges) {
    if (front && from <= front) {
      eachLine(0, front, (l) => {
        if (!seen.has("f" + l.from)) out.push(line("l-meta").range(l.from));
        seen.add("f" + l.from);
      });
    }
    syntaxTree(state).iterate({
      from,
      to,
      enter(ref) {
        if (ref.name === "Document") return;
        if (ref.to <= front) return false;
        const id = ref.name + ref.from;
        // A node over two visible ranges is met twice.
        if (seen.has(id)) return !/Heading|Blockquote|^List|^BulletList|^OrderedList|Item$/.test(ref.name) ? false : undefined;
        seen.add(id);
        const { name } = ref;
        const node = ref.node;

        const h = /^(ATX|Setext)Heading(\d)$/.exec(name);
        if (h) {
          const active = touched(state, ref.from, ref.to);
          eachLine(ref.from, ref.to, (l) => out.push(line(`l-h l-h${h[2]}`).range(l.from)));
          for (const m of node.getChildren("HeaderMark")) {
            if (h[1] === "Setext") {
              hide(m.from, m.to, active);
              continue;
            }
            // `# ` with its spaces, or a closing ` #`.
            const l = doc.lineAt(m.from);
            const opening = m.from === ref.from;
            const a = opening ? m.from : m.from - /\s*$/.exec(l.text.slice(0, m.from - l.from))[0].length;
            const b = opening ? m.to + /^\s*/.exec(l.text.slice(m.to - l.from))[0].length : m.to;
            hide(a, b, active);
          }
          return;
        }

        switch (name) {
          case "StrongEmphasis":
          case "Emphasis":
            hideMarks(node, "EmphasisMark", touched(state, ref.from, ref.to));
            return;
          case "Strikethrough":
            hideMarks(node, "StrikethroughMark", touched(state, ref.from, ref.to));
            return;
          case "Mark":
            hideMarks(node, "MarkMark", touched(state, ref.from, ref.to));
            return;
          case "InlineCode":
            add(cls("md-code"), ref.from, ref.to);
            hideMarks(node, "CodeMark", touched(state, ref.from, ref.to));
            return;

          case "InlineMath":
          case "DisplayMath": {
            if (drawnAt(ref.from)) return false;
            const oneLine = doc.lineAt(ref.from).to >= ref.to;
            if (rich && oneLine && !touched(state, ref.from, ref.to)) {
              const tex = texOf(doc.sliceString(ref.from, ref.to));
              if (tex) add(Decoration.replace({ widget: new InlineMath(tex) }), ref.from, ref.to);
            }
            return false;
          }

          case "Link": {
            const text = doc.sliceString(ref.from, Math.min(ref.to, ref.from + 2));
            if (text === "[^") {
              add(cls("md-footnote"), ref.from, ref.to);
              return false;
            }
            const label = node.getChild("LinkLabel");
            const url = node.getChild("URL");
            const marks = node.getChildren("LinkMark");
            // `[word]` alone is only text in brackets.
            if ((!url && !label) || marks.length < 2) return;
            const active = touched(state, ref.from, ref.to);
            add(cls("md-link"), marks[0].to, marks[1].from);
            add(cls("md-url"), marks[1].from, ref.to);
            hide(ref.from, marks[0].to, active);
            hide(marks[1].from, ref.to, active);
            return;
          }
          case "Autolink":
            add(cls("md-link"), ref.from, ref.to);
            hideMarks(node, "LinkMark", touched(state, ref.from, ref.to));
            return false;
          case "URL":
            if (!/^(Link|Image|LinkReference)$/.test(node.parent?.name)) add(cls("md-link"), ref.from, ref.to);
            return false;
          case "LinkReference":
            add(cls("md-url"), ref.from, ref.to);
            return false;

          case "Image": {
            add(cls("md-image"), ref.from, ref.to);
            if (drawnAt(ref.from)) return false;
            const active = touched(state, ref.from, ref.to);
            if (rich && !active && linkUrl(node, doc)) {
              const block = { kind: "image", src: linkUrl(node, doc) };
              add(Decoration.replace({ widget: new Block(block, state.facet(baseUrl)) }), ref.from, ref.to);
            }
            return false;
          }

          case "Blockquote": {
            if (node.parent?.name === "Blockquote") return;
            const alert = alertOf(doc.lineAt(ref.from).text);
            const first = doc.lineAt(ref.from).number;
            const last = doc.lineAt(ref.to).number;
            eachLine(ref.from, ref.to, (l, n) => {
              const c = ["l-quote"];
              if (alert) c.push(`l-alert l-${alert}`);
              if (n === first) c.push("l-first");
              if (n === last) c.push("l-last");
              out.push(line(c.join(" ")).range(l.from));
            });
            if (alert) {
              const l = doc.lineAt(ref.from);
              const a = l.from + l.text.indexOf("[!");
              const b = l.from + l.text.indexOf("]") + 1;
              add(cls("md-alert"), a, b);
              const active = touched(state, l.from, l.to);
              hide(a, a + 2, active);
              hide(b - 1, b, active);
            }
            return;
          }
          case "QuoteMark": {
            const l = doc.lineAt(ref.from);
            const after = doc.sliceString(ref.to, ref.to + 1) === " " ? 1 : 0;
            hide(ref.from, ref.to + after, touched(state, l.from, l.to));
            return false;
          }

          case "ListItem": {
            const depth = (() => {
              let d = 0;
              for (let p = node.parent; p; p = p.parent) if (p.name === "ListItem") d++;
              return d;
            })();
            // Its own lines, not those of the lists inside it.
            const inner = node.getChild("BulletList") || node.getChild("OrderedList");
            const kind = node.getChild("Task") ? "l-task" : node.parent?.name === "OrderedList" ? "l-number" : "l-bullet";
            if (rich) {
              const end = inner ? Math.max(ref.from, inner.from - 1) : ref.to;
              eachLine(ref.from, end, (l) => {
                const code = /^(FencedCode|CodeBlock)$/.test(syntaxTree(state).resolveInner(l.to, -1).name);
                if (l.text.trim() && !code) out.push(line(`l-item ${kind} l-deep${Math.min(depth, 5)}`).range(l.from));
              });
            }
            return;
          }
          case "ListMark":
            add(cls("md-list"), ref.from, ref.to);
            return false;
          case "TaskMarker": {
            const checked = /x/i.test(doc.sliceString(ref.from, ref.to));
            const l = doc.lineAt(ref.from);
            add(cls(checked ? "md-task-done" : "md-task"), ref.from, ref.to);
            if (checked) add(cls("md-done"), ref.to, l.to);
            const list = node.parent?.parent?.getChild("ListMark");
            const start = list && l.from <= list.from ? list.from : ref.from;
            const inside =
              state.field(focused, false) && state.selection.ranges.some((r) => r.from <= ref.to && r.to >= start);
            if (rich && !inside) {
              // The bullet goes too, but a number stays.
              const at = /^[-*+]/.test(doc.sliceString(start, start + 1)) ? start : ref.from;
              add(Decoration.replace({ widget: new Checkbox(checked) }), at, ref.to);
            }
            return false;
          }

          case "HorizontalRule": {
            const active = touched(state, ref.from, ref.to);
            if (rich && !active) out.push(line("l-rule").range(doc.lineAt(ref.from).from));
            hide(ref.from, ref.to, active);
            return false;
          }

          case "FencedCode": {
            const first = doc.lineAt(ref.from);
            const last = doc.lineAt(ref.to);
            if (drawnAt(first.from) && !touched(state, first.from, last.to)) return false;
            const closed = last.number > first.number && node.lastChild?.name === "CodeMark" && node.lastChild.from > first.to;
            const active = touched(state, ref.from, ref.to);
            const flush = first.from === ref.from; // not inside a list or quote
            // Only the lines on screen: code can be long.
            eachLine(Math.max(ref.from, Math.min(from, ref.to)), Math.min(ref.to, to), (l, n) => {
              const fence = n === first.number || (closed && n === last.number);
              const c = [fence ? "l-code l-fence" : "l-code"];
              if (n === first.number) c.push("l-first");
              if (n === last.number) c.push("l-last");
              if (fence && rich && !active && flush) c.push("l-shut");
              if (!seen.has("c" + l.from)) out.push(line(c.join(" ")).range(l.from));
              seen.add("c" + l.from);
            });
            // The rest of the block is met again in the next visible range.
            if (ref.to > to) seen.delete(id);
            if (rich && !active && flush) {
              const info = node.getChild("CodeInfo");
              const lang = info ? doc.sliceString(info.from, info.to).split(/\s+/)[0] : "";
              add(Decoration.replace(lang ? { widget: new Label(lang) } : {}), first.from, first.to);
              if (closed) hide(last.from, last.to, false);
            }
            return;
          }
          case "CodeBlock":
            eachLine(ref.from, ref.to, (l) => out.push(line("l-code l-indented").range(l.from)));
            return false;
          case "Table":
            eachLine(ref.from, ref.to, (l) => out.push(line("l-table").range(l.from)));
            return;
          case "TableDelimiter":
            add(cls("md-mark"), ref.from, ref.to);
            return false;
          case "HTMLBlock":
          case "CommentBlock":
          case "HTMLTag":
          case "Comment":
            add(cls("md-html"), ref.from, ref.to);
            return false;
        }
      },
    });
  }
  return Decoration.set(out, true);
}

const text = (rich) =>
  ViewPlugin.fromClass(
    class {
      constructor(view) {
        this.decorations = decorate(view, rich);
      }
      update(u) {
        if (
          u.docChanged ||
          u.viewportChanged ||
          syntaxTree(u.state) !== syntaxTree(u.startState) ||
          (rich && (u.selectionSet || u.focusChanged || u.transactions.some((t) => t.reconfigured || t.effects.some((e) => e.is(setFocused)))))
        ) {
          this.decorations = decorate(u.view, rich);
        }
      }
    },
    { decorations: (v) => v.decorations }
  );

export const writeLook = [focused, drawn, text(true), EditorView.editorAttributes.of({ class: "rich" })];
export const sourceLook = [text(false), EditorView.editorAttributes.of({ class: "source" })];
